//! Opening a raw disk through polkit, so that the window never has to run as root.
//!
//! The window starts `freexplorer-rs-helper` with `pkexec`, with one end of a socket as its
//! standard input. The helper, which is root for as long as this takes, checks that what it is
//! asked for is the disk the window means and one that may be touched, opens it, sends the open
//! file back over the socket and ends. It reads and writes nothing itself, and the window gets
//! nothing more than that one open disk.

use std::fs::{File, OpenOptions};
use std::io::{self, IoSlice, IoSliceMut};
use std::mem::MaybeUninit;
use std::os::fd::{AsFd, BorrowedFd, OwnedFd};
use std::os::unix::fs::{FileTypeExt, OpenOptionsExt};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Mutex;

use fx_core::device::Device;
use rustix::fs::OFlags;
use rustix::net::{
    RecvAncillaryBuffer, RecvAncillaryMessage, RecvFlags, SendAncillaryBuffer, SendAncillaryMessage, SendFlags,
    recvmsg, sendmsg,
};

use crate::{DiskInfo, raw, safety};

/// The name of the helper program.
pub const HELPER: &str = "freexplorer-rs-helper";

/// The first argument that makes the AppImage run the helper. `packaging/appimage/AppRun` has it
/// too.
pub const APPIMAGE_ARGUMENT: &str = "--freexplorer-helper";

/// The first byte of the helper's answer: the open disk comes with it, or why not follows it.
const SENT: u8 = b'F';
const REFUSED: u8 = b'E';

/// What is asked for. Besides the name, which another drive can have a moment later, it says what
/// the drive the window means looks like.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Request {
    writable: bool,
    /// The drive as the window saw it. What is mounted from it isn't part of what tells it apart.
    selected: DiskInfo,
    /// The number the system gave it when it showed up, new for every disk that does. It covers
    /// the time a password is being typed in.
    sequence: Option<String>,
}

impl Request {
    fn of(disk: &DiskInfo, writable: bool) -> Request {
        Request {
            writable,
            selected: DiskInfo {
                has_volumes: false,
                is_system: false,
                ..disk.clone()
            },
            sequence: sequence(&disk.id),
        }
    }

    fn args(&self) -> [String; 11] {
        let disk = &self.selected;
        [
            disk.id.clone(),
            if self.writable { "rw" } else { "ro" }.to_string(),
            disk.path.clone(),
            disk.length.to_string(),
            disk.sector_size.to_string(),
            disk.physical_sector_size.to_string(),
            disk.model.clone(),
            disk.serial.clone(),
            disk.bus.clone(),
            if disk.removable { "removable" } else { "fixed" }.to_string(),
            self.sequence.clone().unwrap_or_default(),
        ]
    }

    fn parse(args: &[String]) -> Result<Request, String> {
        let [
            id,
            mode,
            path,
            length,
            sector_size,
            physical,
            model,
            serial,
            bus,
            removable,
            sequence,
        ] = args
        else {
            return Err("this program is started by the freeXplorer-rs window, not by hand".into());
        };
        let writable = match mode.as_str() {
            "ro" => false,
            "rw" => true,
            _ => return Err(format!("{mode} is neither ro nor rw")),
        };
        Ok(Request {
            writable,
            selected: DiskInfo {
                id: id.clone(),
                path: path.clone(),
                length: length.parse().map_err(|_| "the size isn't a number")?,
                sector_size: sector_size.parse().map_err(|_| "the sector size isn't a number")?,
                physical_sector_size: physical
                    .parse()
                    .map_err(|_| "the physical sector size isn't a number")?,
                model: model.clone(),
                serial: serial.clone(),
                bus: bus.clone(),
                removable: removable == "removable",
                has_volumes: false,
                is_system: false,
            },
            sequence: (!sequence.is_empty()).then(|| sequence.clone()),
        })
    }

    /// The disk to open among those the system lists now, or why none may be. What makes it the
    /// same disk is what `check_same_device` says, as for a disk that is opened directly.
    fn find(&self, disks: Vec<DiskInfo>) -> Result<DiskInfo, String> {
        let id = &self.selected.id;
        let disk = disks
            .into_iter()
            .find(|d| d.id == *id)
            .ok_or_else(|| format!("there is no disk {id} any more, refresh the list"))?;
        safety::check_same_device(&self.selected, &disk)?;
        if self.sequence.is_some() && sequence(id) != self.sequence {
            return Err(format!("disk {id} has changed, refresh the list"));
        }
        // the drive the system runs from isn't a console's, and root shouldn't hand it out
        if disk.is_system {
            return Err(format!("disk {id} is the one the system runs from"));
        }
        if self.writable {
            safety::check_write(&disk, false)?;
        }
        Ok(disk)
    }
}

fn send_file(socket: BorrowedFd<'_>, file: BorrowedFd<'_>) -> io::Result<()> {
    let mut space = [MaybeUninit::uninit(); rustix::cmsg_space!(ScmRights(1))];
    let mut control = SendAncillaryBuffer::new(&mut space);
    let files = [file];
    if !control.push(SendAncillaryMessage::ScmRights(&files)) {
        return Err(io::Error::other("no room to send the open disk"));
    }
    sendmsg(socket, &[IoSlice::new(&[SENT])], &mut control, SendFlags::empty())?;
    Ok(())
}

fn send_refusal(socket: BorrowedFd<'_>, why: &str) -> io::Result<()> {
    let mut control = SendAncillaryBuffer::default();
    sendmsg(
        socket,
        &[IoSlice::new(&[REFUSED]), IoSlice::new(why.as_bytes())],
        &mut control,
        SendFlags::empty(),
    )?;
    Ok(())
}

/// What the helper answered. None if it went away without saying anything.
fn receive(socket: BorrowedFd<'_>) -> io::Result<Option<Result<File, String>>> {
    let mut space = [MaybeUninit::uninit(); rustix::cmsg_space!(ScmRights(1))];
    let mut control = RecvAncillaryBuffer::new(&mut space);
    let mut data = [0u8; 2048];
    let got = recvmsg(
        socket,
        &mut [IoSliceMut::new(&mut data)],
        &mut control,
        RecvFlags::CMSG_CLOEXEC,
    )?;
    let mut file: Option<OwnedFd> = None;
    for message in control.drain() {
        if let RecvAncillaryMessage::ScmRights(files) = message {
            for one in files {
                file.get_or_insert(one);
            }
        }
    }
    Ok(match (data[..got.bytes].split_first(), file) {
        (Some((&SENT, _)), Some(file)) => Some(Ok(File::from(file))),
        (Some((&REFUSED, why)), _) => Some(Err(String::from_utf8_lossy(why).into_owned())),
        _ => None,
    })
}

fn open_for(args: &[String]) -> Result<File, String> {
    let request = Request::parse(args)?;
    let disk = request.find(crate::list_disks())?;
    let mut options = OpenOptions::new();
    let mut flags = OFlags::NOFOLLOW;
    if request.writable {
        // on a block device this refuses one that has something mounted from it
        flags |= OFlags::EXCL;
    }
    options
        .read(true)
        .write(request.writable)
        .custom_flags(flags.bits() as i32);
    let file = options
        .open(&disk.path)
        .map_err(|e| format!("can't open {}: {e}", disk.path))?;
    let kind = file.metadata().map_err(|e| e.to_string())?.file_type();
    if !kind.is_block_device() {
        return Err(format!("{} isn't a disk", disk.path));
    }
    // the drive could have been swapped while it was being opened
    request.find(crate::list_disks())?;
    Ok(file)
}

/// The whole of the helper program. Its answer goes over standard input, which is a socket.
pub fn serve(args: &[String]) -> Result<(), String> {
    let socket = rustix::stdio::stdin();
    let result = open_for(args);
    let sent = match &result {
        Ok(file) => send_file(socket, file.as_fd()),
        Err(why) => send_refusal(socket, why),
    };
    result?;
    sent.map_err(|e| format!("couldn't answer the window: {e}"))
}

/// Where the helper is, for a program at `exe`: next to it, as cargo builds it, or in
/// `../lib/freexplorer-rs`, as the package puts it.
fn helper_beside(exe: &Path) -> Option<PathBuf> {
    let dir = exe.parent()?;
    let installed = dir.parent()?.join("lib").join("freexplorer-rs").join(HELPER);
    [dir.join(HELPER), installed].into_iter().find(|p| p.is_file())
}

/// `pkexec` with the helper, without what is asked of it. None if there is no helper.
fn command() -> Option<Command> {
    let exe = std::env::current_exe().ok()?;
    let mut command = Command::new("pkexec");
    // without a desktop to ask for the password, fail and say so instead of asking on a terminal
    command.arg("--disable-internal-agent");
    match (std::env::var_os("APPIMAGE"), std::env::var_os("APPDIR")) {
        // root can't look inside the running AppImage, so it runs the AppImage itself
        (Some(appimage), Some(appdir)) if exe.starts_with(&appdir) => {
            command.arg(appimage).arg(APPIMAGE_ARGUMENT);
        }
        _ => {
            command.arg(helper_beside(&exe)?);
        }
    }
    Some(command)
}

fn denied(text: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::PermissionDenied, text.into())
}

fn ask(request: &Request) -> Option<io::Result<File>> {
    let mut command = command()?;
    Some((|| {
        let (ours, theirs) = UnixStream::pair()?;
        command
            .args(request.args())
            .stdin(Stdio::from(OwnedFd::from(theirs)))
            .stdout(Stdio::null())
            .stderr(Stdio::piped());
        let child = command
            .spawn()
            .map_err(|e| denied(format!("couldn't run pkexec (is polkit installed?): {e}")))?;
        // closes this side's copy of the helper's end, so that a helper that dies is noticed
        drop(command);
        let answer = receive(ours.as_fd());
        let ended = child.wait_with_output()?;
        match answer? {
            Some(Ok(file)) => Ok(file),
            Some(Err(why)) => Err(denied(why)),
            None => Err(denied(match ended.status.code() {
                Some(126) => "the request for permission was closed".to_string(),
                Some(127) => "permission wasn't given. If no password window showed up, no polkit agent is \
                    running: start one (on Hyprland, hyprpolkitagent)"
                    .to_string(),
                _ => format!("the helper failed: {}", String::from_utf8_lossy(&ended.stderr).trim()),
            })),
        }
    })())
}

/// The disks opened for reading so far, so that the window asks for the password once and not at
/// every click. With each, the number the system gave it when it showed up.
static OPENED: Mutex<Vec<(Request, File)>> = Mutex::new(Vec::new());

/// A number that is new for every disk that shows up, so that one that was swapped is noticed.
pub(crate) fn sequence(id: &str) -> Option<String> {
    std::fs::read_to_string(Path::new("/sys/block").join(id).join("diskseq")).ok()
}

fn device(disk: &DiskInfo, file: File, writable: bool) -> Device {
    raw::from_file(file, disk.path.clone(), disk.length, disk.sector_size, writable)
}

/// A disk that was already opened for reading, without asking for anything.
pub(crate) fn opened_before(disk: &DiskInfo) -> Option<Device> {
    let wanted = Request::of(disk, false);
    let opened = OPENED.lock().unwrap_or_else(|e| e.into_inner());
    let (_, file) = opened.iter().find(|(request, _)| *request == wanted)?;
    Some(device(disk, file.try_clone().ok()?, false))
}

pub(crate) fn forget() {
    OPENED.lock().unwrap_or_else(|e| e.into_inner()).clear();
}

/// Opens a disk through the helper. None if the helper isn't there.
pub(crate) fn open_disk(disk: &DiskInfo, writable: bool) -> Option<io::Result<Device>> {
    if !writable && let Some(device) = opened_before(disk) {
        return Some(Ok(device));
    }
    let request = Request::of(disk, writable);
    let answer = ask(&request)?;
    Some(answer.and_then(|file| {
        if !file.metadata()?.file_type().is_block_device() {
            return Err(denied("the helper didn't send a disk"));
        }
        // a disk open for writing is held alone, so only the read-only ones are kept
        if !writable {
            let mut opened = OPENED.lock().unwrap_or_else(|e| e.into_inner());
            opened.retain(|(old, _)| old.selected.id != request.selected.id);
            opened.push((request.clone(), file.try_clone()?));
        }
        Ok(device(disk, file, writable))
    }))
}

#[cfg(test)]
mod tests {
    use std::io::{Read, Seek};

    use super::*;

    fn disk() -> DiskInfo {
        DiskInfo {
            id: "sdz".into(),
            path: "/dev/sdz".into(),
            length: 250 << 30,
            sector_size: 512,
            physical_sector_size: 512,
            model: "ATA ST9250315AS".into(),
            serial: "5VP 1".into(),
            bus: "USB".into(),
            removable: true,
            has_volumes: false,
            is_system: false,
        }
    }

    #[test]
    fn what_is_asked_for_survives_the_command_line() {
        for writable in [false, true] {
            let request = Request::of(&disk(), writable);
            assert_eq!(Request::parse(&request.args()).unwrap(), request);
        }
        assert!(Request::parse(&[]).is_err());
        let mut args = Request::of(&disk(), false).args();
        args[1] = "append".into();
        assert!(Request::parse(&args).is_err());
    }

    #[test]
    fn only_the_disk_that_was_meant_and_may_be_touched_is_given() {
        let reading = Request::of(&disk(), false);
        let writing = Request::of(&disk(), true);
        assert!(writing.find(vec![disk()]).is_ok());

        assert!(reading.find(Vec::new()).unwrap_err().contains("no disk"));
        let swapped = DiskInfo {
            serial: "other".into(),
            ..disk()
        };
        assert!(reading.find(vec![swapped]).unwrap_err().contains("changed"));
        // every way of telling disks apart counts, not only the serial and the size
        let moved = DiskInfo {
            bus: "SATA".into(),
            ..disk()
        };
        assert!(reading.find(vec![moved]).unwrap_err().contains("changed"));
        let renamed = DiskInfo {
            path: "/dev/other".into(),
            ..disk()
        };
        assert!(reading.find(vec![renamed]).unwrap_err().contains("changed"));
        // the system's own disk isn't even read
        let system = DiskInfo {
            is_system: true,
            ..disk()
        };
        assert!(reading.find(vec![system]).unwrap_err().contains("runs from"));
        // one with something mounted can be read and not written
        let mounted = DiskInfo {
            has_volumes: true,
            ..disk()
        };
        assert!(reading.find(vec![mounted.clone()]).is_ok());
        assert!(writing.find(vec![mounted]).is_err());
    }

    #[test]
    fn the_open_file_and_a_refusal_both_cross_the_socket() {
        let mut file = tempfile::tempfile().unwrap();
        io::Write::write_all(&mut file, b"over the socket").unwrap();
        let (ours, theirs) = UnixStream::pair().unwrap();
        send_file(theirs.as_fd(), file.as_fd()).unwrap();
        let mut got = receive(ours.as_fd()).unwrap().unwrap().unwrap();
        got.rewind().unwrap();
        let mut text = String::new();
        got.read_to_string(&mut text).unwrap();
        assert_eq!(text, "over the socket");

        send_refusal(theirs.as_fd(), "not this one").unwrap();
        assert_eq!(receive(ours.as_fd()).unwrap().unwrap().unwrap_err(), "not this one");
        drop(theirs);
        assert!(receive(ours.as_fd()).unwrap().is_none());
    }

    #[test]
    fn the_helper_is_found_next_to_the_program_or_in_lib() {
        let root = tempfile::tempdir().unwrap();
        let bin = root.path().join("bin");
        let lib = root.path().join("lib").join("freexplorer-rs");
        std::fs::create_dir_all(&bin).unwrap();
        std::fs::create_dir_all(&lib).unwrap();
        let exe = bin.join("freexplorer-rs-gui");
        assert_eq!(helper_beside(&exe), None);
        std::fs::write(lib.join(HELPER), b"").unwrap();
        assert_eq!(helper_beside(&exe), Some(lib.join(HELPER)));
        std::fs::write(bin.join(HELPER), b"").unwrap();
        assert_eq!(helper_beside(&exe), Some(bin.join(HELPER)));
    }
}
