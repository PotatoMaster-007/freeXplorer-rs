//! Copying files and folders between a volume and this computer, and deleting them. What
//! happens is told as it happens to an [`Observer`], so that the command line can print it and
//! the window can show how far along it is.

use std::collections::HashSet;
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use sha2::{Digest, Sha256};

use crate::copy::Cancel;
use crate::error::{Error, ErrorKind, Result};
use crate::fatx::{self, FatxVolume, NodeId, NodeInfo, name, time};
use crate::size;

const CHUNK: usize = 1 << 20;

/// A name from the drive as one piece of a path on this computer. The names FATX itself stores
/// stay as they are, except where this computer can't take them. Anything else comes from a
/// damaged or made-up drive, and must not be able to lead out of the folder being copied into.
pub fn local_name(name: &str) -> String {
    let safe = name.replace(['/', '\\', ':', '\0'], "_");
    if cfg!(windows) || matches!(safe.as_str(), "" | "." | "..") {
        crate::extract::host_component(&safe)
    } else {
        safe
    }
}

/// A new file in the folder of `destination` to copy into, under a name that says what it is if
/// it is ever left behind.
fn create_partial(destination: &Path) -> std::io::Result<(PathBuf, File)> {
    static SERIAL: AtomicU64 = AtomicU64::new(0);
    loop {
        let name = format!(
            ".freexplorer-{}-{}.part",
            std::process::id(),
            SERIAL.fetch_add(1, Ordering::Relaxed)
        );
        let path = destination.with_file_name(name);
        match OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(file) => return Ok((path, file)),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(e),
        }
    }
}

/// What is at `path` itself, a link being looked at and not followed.
fn what_is_there(path: &Path) -> std::io::Result<Option<fs::Metadata>> {
    match fs::symlink_metadata(path) {
        Ok(found) => Ok(Some(found)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

pub trait Observer {
    /// Something to say that isn't a problem, such as a file that went through.
    fn note(&mut self, message: String);
    /// Something that was left out, and why. The rest goes on.
    fn failed(&mut self, problem: Problem);
    /// Bytes of file contents moved since the last call.
    fn advanced(&mut self, _bytes: u64) {}
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Problem {
    pub message: String,
    /// It was left out only because something is there already, so asking to replace it would
    /// get it copied.
    pub exists: bool,
}

/// One copy, of as many things as are given to it, with the count of what went through.
pub struct Transfer<'a> {
    observer: &'a mut dyn Observer,
    cancel: Cancel,
    pub files: u64,
    pub failures: u64,
    pub bytes: u64,
    /// The cluster of every folder that has been gone into, so that one whose entry points at
    /// the cluster of one of them (damage) is not gone into again.
    folders_seen: HashSet<u32>,
}

impl<'a> Transfer<'a> {
    pub fn new(observer: &'a mut dyn Observer, cancel: Cancel) -> Self {
        Transfer {
            observer,
            cancel,
            files: 0,
            failures: 0,
            bytes: 0,
            folders_seen: HashSet::new(),
        }
    }

    fn fail(&mut self, message: String) {
        self.failures += 1;
        self.observer.failed(Problem { message, exists: false });
    }

    fn fail_because_it_exists(&mut self, message: String) {
        self.failures += 1;
        self.observer.failed(Problem { message, exists: true });
    }

    /// Copies a file, or a folder with everything in it, to `destination` on this computer.
    /// A file that is there is only written over with `force`, and then only once its
    /// replacement is complete: a copy that is cancelled or fails leaves it as it was. Links
    /// on this computer are not followed. With `tolerant`, sectors that can't be read are
    /// filled with zeros and listed in `issues`.
    pub fn copy_out(
        &mut self,
        vol: &mut FatxVolume,
        node: NodeId,
        destination: &Path,
        force: bool,
        tolerant: bool,
        issues: &mut ReadIssues,
    ) -> Result<()> {
        self.cancel.check()?;
        let info = vol.info(node);
        if info.is_directory {
            // Copying a folder that leads back to one that was already copied would go on until
            // the name is too long for the PC, with the files in them copied again at every level.
            if info.first_cluster != 0 && !self.folders_seen.insert(info.first_cluster) {
                self.fail(format!(
                    "skipped {}, its entry leads back to a folder that was already copied. The volume is damaged, run fsck on it",
                    info.path
                ));
                return Ok(());
            }
            // The whole volume is copied into a folder that was chosen as it is. Anything else
            // goes under one, where a link would take the files somewhere that wasn't chosen.
            if !info.is_root && what_is_there(destination)?.is_some_and(|m| m.file_type().is_symlink()) {
                self.fail(format!(
                    "skipped {}, {} is a symbolic link and isn't followed",
                    info.path,
                    destination.display()
                ));
                return Ok(());
            }
            fs::create_dir_all(destination)?;
            for child in vol.children(node)? {
                let name = local_name(&child.name);
                if name != child.name {
                    self.observer
                        .note(format!("  \"{}\" is saved as \"{name}\"", child.name));
                }
                self.copy_out(vol, child.id, &destination.join(name), force, tolerant, issues)?;
            }
            return Ok(());
        }

        match what_is_there(destination)? {
            Some(there) if there.file_type().is_symlink() => {
                self.fail(format!(
                    "skipped {}, {} is a symbolic link and isn't followed or replaced",
                    info.path,
                    destination.display()
                ));
                return Ok(());
            }
            Some(there) if there.is_dir() => {
                self.fail(format!(
                    "skipped {}, a folder is where it would go: {}",
                    info.path,
                    destination.display()
                ));
                return Ok(());
            }
            Some(_) if !force => {
                self.fail_because_it_exists(format!("skipped {}, it already exists", destination.display()));
                return Ok(());
            }
            _ => {}
        }
        match self.write_local(vol, &info, destination, force, tolerant, issues) {
            Ok(()) => {
                self.files += 1;
                self.bytes += info.size;
                self.observer.note(format!("  {}", info.path));
            }
            Err(CopyError::Cancelled) => return Err(Error::Cancelled),
            Err(CopyError::Local(err)) => self.fail(format!("couldn't copy {}: {err}", info.path)),
            Err(CopyError::Volume(err)) => return Err(err),
            Err(CopyError::Verify(message)) => self.fail(format!("verification failed for {}: {message}", info.path)),
        }
        Ok(())
    }

    /// Writes the file beside where it goes and puts it in place only once it is whole.
    fn write_local(
        &mut self,
        vol: &mut FatxVolume,
        info: &NodeInfo,
        destination: &Path,
        force: bool,
        tolerant: bool,
        issues: &mut ReadIssues,
    ) -> std::result::Result<(), CopyError> {
        let replaced = what_is_there(destination).map_err(CopyError::Local)?;
        // putting another file in its place would get round a protection that writing into it
        // would have run into
        if replaced.as_ref().is_some_and(|m| m.permissions().readonly()) {
            return Err(CopyError::Local(std::io::Error::new(
                std::io::ErrorKind::PermissionDenied,
                format!("{} is read-only", destination.display()),
            )));
        }
        let (partial, output) = create_partial(destination).map_err(CopyError::Local)?;
        let done = self.fill(vol, info, output, tolerant, issues).and_then(|()| {
            let now = what_is_there(destination).map_err(CopyError::Local)?;
            // something that turned up while the copy was going on was not asked about
            if now.is_some() && !force {
                return Err(CopyError::Local(std::io::Error::new(
                    std::io::ErrorKind::AlreadyExists,
                    format!("{} appeared while it was being copied", destination.display()),
                )));
            }
            if let Some(replaced) = &replaced {
                // a new file would otherwise lose what the old one let others do with it
                let _ = fs::set_permissions(&partial, replaced.permissions());
            }
            fs::rename(&partial, destination).map_err(CopyError::Local)
        });
        if done.is_err() {
            // half a file would pass for a whole one
            let _ = fs::remove_file(&partial);
        }
        done
    }

    fn fill(
        &mut self,
        vol: &mut FatxVolume,
        info: &NodeInfo,
        mut output: File,
        tolerant: bool,
        issues: &mut ReadIssues,
    ) -> std::result::Result<(), CopyError> {
        let mut buffer = vec![0u8; CHUNK];
        let mut offset = 0u64;
        while offset < info.size {
            if self.cancel.is_cancelled() {
                return Err(CopyError::Cancelled);
            }
            let count = (buffer.len() as u64).min(info.size - offset) as usize;
            match vol.read(info.id, offset, &mut buffer[..count]) {
                Ok(n) if n == count => {
                    issues.readable();
                    output.write_all(&buffer[..count]).map_err(CopyError::Local)?
                }
                Ok(n) if !tolerant => {
                    return Err(CopyError::Volume(Error::Backup(format!(
                        "short read from {} at byte {} ({n} of {count} bytes)",
                        info.path, offset
                    ))));
                }
                Err(err) if !tolerant => return Err(CopyError::Volume(err)),
                Ok(_) | Err(_) => {
                    // a piece is a sector of the drive, and not 512 bytes whatever it has: on a
                    // drive with 4096-byte sectors a bad sector would be asked for eight times,
                    // each one a try at a drive that is already failing
                    let sector = (vol.sector_size() as usize).max(512);
                    let mut within = 0usize;
                    while within < count {
                        let n = sector.min(count - within);
                        let mut sector_buf = vec![0u8; n];
                        match vol.read(info.id, offset + within as u64, &mut sector_buf) {
                            Ok(read) if read == n => {
                                issues.readable();
                                output.write_all(&sector_buf).map_err(CopyError::Local)?
                            }
                            Ok(read) => {
                                if read > 0 {
                                    output.write_all(&sector_buf[..read]).map_err(CopyError::Local)?;
                                }
                                let missing = n - read;
                                output.write_all(&vec![0u8; missing]).map_err(CopyError::Local)?;
                                issues
                                    .unreadable(
                                        &info.path,
                                        offset + within as u64 + read as u64,
                                        missing as u64,
                                        format!("short read: {read} of {n} bytes"),
                                    )
                                    .map_err(CopyError::Volume)?;
                            }
                            Err(err) => {
                                output.write_all(&vec![0u8; n]).map_err(CopyError::Local)?;
                                issues
                                    .unreadable(&info.path, offset + within as u64, n as u64, err.to_string())
                                    .map_err(CopyError::Volume)?;
                            }
                        }
                        within += n;
                    }
                }
            }
            offset += count as u64;
            self.observer.advanced(count as u64);
        }
        output
            .set_modified(time::to_system_time(info.modified))
            .map_err(CopyError::Local)?;
        output.sync_all().map_err(CopyError::Local)?;
        Ok(())
    }

    /// Copies a file, or a folder with everything in it, from this computer into `parent` under
    /// `name`. A file that is there is only written over with `force`. With `verify`, each file
    /// is read back from the drive and compared with what was copied, by its SHA-256.
    pub fn copy_in(
        &mut self,
        vol: &mut FatxVolume,
        parent: NodeId,
        source: &Path,
        name: &str,
        force: bool,
        verify: bool,
    ) -> Result<()> {
        self.cancel.check()?;
        let metadata = fs::symlink_metadata(source)?;
        if metadata.file_type().is_symlink() {
            self.fail(format!("skipped {}, symbolic links are not copied", source.display()));
            return Ok(());
        }
        let adjusted = vol.adjusted_name(name).into_owned();
        if adjusted != name {
            self.observer.note(format!(
                "  \"{name}\" is longer than 42 characters, stored as \"{adjusted}\""
            ));
        }
        let name = adjusted.as_str();
        if metadata.is_dir() {
            if !name::is_valid(name) {
                self.fail(format!(
                    "skipped folder {}, \"{name}\" isn't a name FATX can store",
                    source.display()
                ));
                return Ok(());
            }
            let dir = match vol.find_child(parent, name)? {
                Some(existing) => existing,
                None => match vol.create_directory(parent, name) {
                    Ok(created) => created,
                    Err(err) if is_space_problem(&err) => {
                        self.fail(format!("couldn't copy {}: {err}", source.display()));
                        return Ok(());
                    }
                    Err(err) => return Err(err),
                },
            };
            if !vol.info(dir).is_directory {
                self.fail(format!(
                    "skipped {}, a file with that name is in the way",
                    source.display()
                ));
                return Ok(());
            }
            let mut entries: Vec<_> = fs::read_dir(source)?.collect::<std::result::Result<_, _>>()?;
            entries.sort_by_key(|e| e.file_name());
            for entry in entries {
                let child_name = entry.file_name().to_string_lossy().into_owned();
                self.copy_in(vol, dir, &entry.path(), &child_name, force, verify)?;
            }
            return Ok(());
        }

        if !name::is_valid(name) {
            self.fail(format!(
                "skipped {}, \"{name}\" isn't a name FATX can store (42 characters, letters, digits and basic punctuation)",
                source.display()
            ));
            return Ok(());
        }
        if metadata.len() > fatx::MAX_FILE_SIZE {
            self.fail(format!(
                "skipped {}, FATX files can't be bigger than 4 GB",
                source.display()
            ));
            return Ok(());
        }

        match self.store_file(vol, parent, source, name, &metadata, force, verify) {
            Ok(Stored::Done(path)) => {
                self.files += 1;
                self.bytes += metadata.len();
                self.observer.note(format!("  {path}"));
            }
            Ok(Stored::Exists(path)) => {
                self.fail_because_it_exists(format!("skipped {}, {path} already exists", source.display()));
            }
            Err(CopyError::Cancelled) => return Err(Error::Cancelled),
            Err(CopyError::Volume(err)) if is_space_problem(&err) => {
                self.fail(format!("couldn't copy {}: {err}", source.display()));
            }
            Err(CopyError::Volume(err)) => return Err(err),
            Err(CopyError::Local(err)) => self.fail(format!("couldn't read {}: {err}", source.display())),
            Err(CopyError::Verify(message)) => {
                self.fail(format!("verification failed for {}: {message}", source.display()))
            }
        }
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    fn store_file(
        &mut self,
        vol: &mut FatxVolume,
        parent: NodeId,
        source: &Path,
        name: &str,
        meta: &fs::Metadata,
        force: bool,
        verify: bool,
    ) -> std::result::Result<Stored, CopyError> {
        let volume = CopyError::Volume;
        let node = match vol.find_child(parent, name).map_err(volume)? {
            Some(existing) => {
                let info = vol.info(existing);
                if info.is_directory || !force {
                    return Ok(Stored::Exists(info.path));
                }
                vol.set_length(existing, 0).map_err(CopyError::Volume)?;
                existing
            }
            None => vol.create_file(parent, name).map_err(CopyError::Volume)?,
        };

        let mut input = File::open(source).map_err(CopyError::Local)?;
        let mut buffer = vec![0u8; CHUNK];
        let mut offset = 0u64;
        let mut source_hash = Sha256::new();
        while offset < meta.len() {
            if self.cancel.is_cancelled() {
                // half a file would pass for a whole one
                vol.delete(node).map_err(CopyError::Volume)?;
                vol.flush().map_err(CopyError::Volume)?;
                return Err(CopyError::Cancelled);
            }
            let count = (buffer.len() as u64).min(meta.len() - offset) as usize;
            let n = input.read(&mut buffer[..count]).map_err(CopyError::Local)?;
            if n == 0 {
                return Err(CopyError::Local(std::io::Error::new(
                    std::io::ErrorKind::UnexpectedEof,
                    "source file became shorter while it was copied",
                )));
            }
            source_hash.update(&buffer[..n]);
            vol.write(node, offset, &buffer[..n]).map_err(CopyError::Volume)?;
            offset += n as u64;
            self.observer.advanced(n as u64);
        }
        let mut extra = [0u8; 1];
        if input.read(&mut extra).map_err(CopyError::Local)? != 0 {
            return Err(CopyError::Local(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                "source file grew while it was copied",
            )));
        }
        if let Ok(modified) = meta.modified() {
            vol.set_times(node, None, Some(time::from_system_time(modified)), None)
                .map_err(CopyError::Volume)?;
        }
        vol.flush_node(node).map_err(CopyError::Volume)?;
        if verify {
            vol.flush().map_err(CopyError::Volume)?;
            // so that what is read next comes from the drive and not from the system's memory;
            // where that can't be done the check still runs, and the caller says so
            let _ = vol.drop_device_cache();
            let expected: [u8; 32] = source_hash.finalize().into();
            let actual = hash_volume_file(vol, node, meta.len()).map_err(CopyError::Volume)?;
            if actual != expected {
                return Err(CopyError::Verify(format!(
                    "SHA-256 differs (source {}, drive {})",
                    hex_hash(&expected),
                    hex_hash(&actual)
                )));
            }
        }
        Ok(Stored::Done(vol.info(node).path))
    }
}

/// What `delete_tree` would delete, in the order it would: children before their folder. All of
/// it is looked at before any of it is touched, so that a folder that leads back to one above it,
/// which deleting would free the clusters of, is found while nothing has changed.
pub fn delete_plan(vol: &mut FatxVolume, node: NodeId) -> Result<Vec<NodeId>> {
    fn collect(vol: &mut FatxVolume, node: NodeId, order: &mut Vec<NodeId>, seen: &mut HashSet<u32>) -> Result<()> {
        let info = vol.info(node);
        if info.is_directory {
            if info.first_cluster != 0 && !seen.insert(info.first_cluster) {
                return Err(Error::Backup(format!(
                    "{} leads back to a folder that is being deleted, so the volume is damaged. Nothing was deleted, run fsck on it",
                    info.path
                )));
            }
            for child in vol.children(node)? {
                collect(vol, child.id, order, seen)?;
            }
        }
        order.push(node);
        Ok(())
    }
    let mut order = Vec::new();
    collect(vol, node, &mut order, &mut HashSet::new())?;
    Ok(order)
}

/// Deletes a file, or a folder with everything in it, and says how many things that were.
/// Nothing is deleted of a folder that leads back into itself.
pub fn delete_tree(vol: &mut FatxVolume, node: NodeId) -> Result<u64> {
    let order = delete_plan(vol, node)?;
    for id in &order {
        vol.delete(*id)?;
    }
    Ok(order.len() as u64)
}

enum CopyError {
    Local(std::io::Error),
    Volume(Error),
    Verify(String),
    Cancelled,
}

enum Stored {
    Done(String),
    Exists(String),
}

fn is_space_problem(err: &Error) -> bool {
    matches!(
        err.kind(),
        Some(ErrorKind::DiskFull | ErrorKind::DirectoryFull | ErrorKind::PathTooLong)
    )
}

fn hash_volume_file(vol: &mut FatxVolume, node: NodeId, length: u64) -> Result<[u8; 32]> {
    let mut hasher = Sha256::new();
    let mut buffer = vec![0u8; CHUNK];
    let mut offset = 0u64;
    while offset < length {
        let count = (buffer.len() as u64).min(length - offset) as usize;
        let read = vol.read(node, offset, &mut buffer[..count])?;
        if read == 0 {
            return Err(Error::Backup("short read while verifying the copied file".into()));
        }
        hasher.update(&buffer[..read]);
        offset += read as u64;
    }
    Ok(hasher.finalize().into())
}

fn hex_hash(hash: &[u8; 32]) -> String {
    use std::fmt::Write;
    hash.iter().fold(String::with_capacity(64), |mut text, byte| {
        let _ = write!(text, "{byte:02x}");
        text
    })
}

#[derive(Debug, Clone)]
pub struct ReadIssue {
    pub path: String,
    pub offset: u64,
    pub length: u64,
    pub detail: String,
}

/// What couldn't be read while copying tolerantly. Sectors that follow each other are one entry,
/// and a long unreadable stretch in a row ends the copy: it is a cable that came out or a drive
/// that stopped answering, and going on asks for every sector of it.
#[derive(Debug)]
pub struct ReadIssues {
    pub list: Vec<ReadIssue>,
    /// unreadable bytes in a row, across files
    run: u64,
    max_run: u64,
}

impl ReadIssues {
    pub fn new(max_run: u64) -> ReadIssues {
        ReadIssues {
            list: Vec::new(),
            run: 0,
            max_run,
        }
    }

    fn readable(&mut self) {
        self.run = 0;
    }

    fn unreadable(&mut self, path: &str, offset: u64, length: u64, detail: String) -> Result<()> {
        match self.list.last_mut() {
            Some(last) if last.path == path && last.offset + last.length == offset && last.detail == detail => {
                last.length += length;
            }
            _ => self.list.push(ReadIssue {
                path: path.to_string(),
                offset,
                length,
                detail,
            }),
        }
        self.run += length;
        if self.run >= self.max_run {
            return Err(Error::Backup(format!(
                "{} in a row couldn't be read, up to byte {} of {path}. The drive has probably stopped answering (a loose cable or no power) or is badly damaged. Check the connection and try again. What was copied so far was left where it is, and is incomplete.",
                size::format(self.run),
                offset + length
            )));
        }
        Ok(())
    }
}

/// Where the list of what couldn't be read goes, next to what was copied.
pub fn bad_read_manifest_path(destination: &Path) -> PathBuf {
    PathBuf::from(format!("{}.bad-sectors.txt", destination.display()))
}

pub fn write_read_manifest(path: &Path, issues: &[ReadIssue]) -> Result<()> {
    let mut file = std::fs::OpenOptions::new().write(true).create_new(true).open(path)?;
    writeln!(
        file,
        "INCOMPLETE COPY: unreadable FATX file ranges were replaced with zero bytes."
    )?;
    writeln!(
        file,
        "Do not treat this copy as complete. Check the original disk before restoring or reusing it."
    )?;
    for issue in issues {
        writeln!(
            file,
            "{}\t0x{:X}\t{}\t{}",
            issue.path,
            issue.offset,
            issue.length,
            issue.detail.replace(['\r', '\n', '\t'], " ")
        )?;
    }
    file.sync_all()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sectors_that_follow_each_other_are_one_issue() {
        let mut issues = ReadIssues::new(u64::MAX);
        for i in 0..4 {
            issues.unreadable("\\a.bin", 512 * i, 512, "i/o error".into()).unwrap();
        }
        // another file, another place in the file, another reason: separate entries
        issues.unreadable("\\b.bin", 2048, 512, "i/o error".into()).unwrap();
        issues.unreadable("\\b.bin", 8192, 512, "i/o error".into()).unwrap();
        issues.unreadable("\\b.bin", 8704, 512, "short read".into()).unwrap();
        let found: Vec<_> = issues
            .list
            .iter()
            .map(|i| (i.path.as_str(), i.offset, i.length))
            .collect();
        assert_eq!(
            found,
            [
                ("\\a.bin", 0, 2048),
                ("\\b.bin", 2048, 512),
                ("\\b.bin", 8192, 512),
                ("\\b.bin", 8704, 512)
            ]
        );
    }

    #[test]
    fn a_long_unreadable_stretch_in_a_row_ends_the_copy_and_a_readable_sector_starts_it_over() {
        let mut issues = ReadIssues::new(2048);
        issues.unreadable("\\a.bin", 0, 1024, "x".into()).unwrap();
        issues.readable();
        issues.unreadable("\\a.bin", 2048, 1024, "x".into()).unwrap();
        // across the next file as well, nothing readable in between
        let err = issues
            .unreadable("\\b.bin", 0, 1024, "x".into())
            .unwrap_err()
            .to_string();
        assert!(err.contains("in a row") && err.contains("\\b.bin"), "{err}");
    }

    // ---- folders that lead back to ones above them ----

    use crate::testing::looped_volume;

    #[test]
    fn deleting_a_folder_that_leads_back_to_one_above_it_deletes_nothing() {
        let mut volume = looped_volume();
        let a = volume.find("\\A").unwrap().unwrap();
        let err = delete_tree(&mut volume, a).unwrap_err();
        assert!(format!("{err}").contains("leads back"), "{err}");
        assert!(volume.find("\\A").unwrap().is_some());
        assert!(volume.find("\\A\\f.txt").unwrap().is_some());
    }

    #[test]
    fn a_folder_that_leads_nowhere_back_is_deleted_with_what_is_in_it() {
        let mut volume = looped_volume();
        let root = volume.root();
        let x = volume.create_directory(root, "X").unwrap();
        let y = volume.create_directory(x, "Y").unwrap();
        let file = volume.create_file(y, "z.txt").unwrap();
        volume.write(file, 0, b"z").unwrap();
        assert_eq!(delete_tree(&mut volume, x).unwrap(), 3);
        assert!(volume.find("\\X").unwrap().is_none());
    }

    // ---- what a copy to the computer may touch there ----

    use std::sync::Arc;

    use crate::device::{BlockDevice, Device, MemoryDevice};
    use crate::fatx::FormatOptions;

    /// Keeps what was said and can cancel as soon as something has been moved.
    #[derive(Default)]
    struct Watcher {
        stop_at_once: Option<Cancel>,
        problems: Vec<String>,
        notes: Vec<String>,
    }

    impl Observer for Watcher {
        fn note(&mut self, message: String) {
            self.notes.push(message);
        }
        fn failed(&mut self, problem: Problem) {
            self.problems.push(problem.message);
        }
        fn advanced(&mut self, _bytes: u64) {
            if let Some(cancel) = &self.stop_at_once {
                cancel.cancel();
            }
        }
    }

    fn blank_volume() -> (Arc<MemoryDevice>, FatxVolume) {
        let memory = Arc::new(MemoryDevice::new(32 << 20));
        let shared: Device = memory.clone();
        fatx::format(&shared, 0, memory.len(), &FormatOptions::default(), |_| {}).unwrap();
        let volume = FatxVolume::open(shared, true).unwrap();
        (memory, volume)
    }

    fn put(volume: &mut FatxVolume, parent: NodeId, name: &str, data: &[u8]) -> NodeId {
        let file = volume.create_file(parent, name).unwrap();
        volume.write(file, 0, data).unwrap();
        file
    }

    fn copy(volume: &mut FatxVolume, node: NodeId, to: &Path, watcher: &mut Watcher) -> Result<()> {
        let cancel = watcher.stop_at_once.clone().unwrap_or_default();
        let mut transfer = Transfer::new(watcher, cancel);
        let mut issues = ReadIssues::new(0);
        transfer.copy_out(volume, node, to, true, false, &mut issues)
    }

    fn names_in(folder: &Path) -> Vec<String> {
        let mut names: Vec<String> = fs::read_dir(folder)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    }

    #[test]
    fn a_cancelled_replacement_leaves_the_file_that_was_there() {
        let (_, mut volume) = blank_volume();
        let root = volume.root();
        let file = put(&mut volume, root, "big.bin", &vec![9u8; 3 * CHUNK]);
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("big.bin");
        fs::write(&target, b"the only copy").unwrap();

        let mut watcher = Watcher {
            stop_at_once: Some(Cancel::new()),
            ..Default::default()
        };
        let stopped = copy(&mut volume, file, &target, &mut watcher);
        assert!(matches!(stopped, Err(Error::Cancelled)));
        assert_eq!(fs::read(&target).unwrap(), b"the only copy");
        assert_eq!(names_in(dir.path()), ["big.bin"], "no half file is left behind");

        // and one that isn't cancelled does replace it
        copy(&mut volume, file, &target, &mut Watcher::default()).unwrap();
        assert_eq!(fs::read(&target).unwrap(), vec![9u8; 3 * CHUNK]);
        assert_eq!(names_in(dir.path()), ["big.bin"]);
    }

    /// A drive where everything from `bad_from` to `bad_to` can't be read.
    struct Unreadable {
        inner: Arc<MemoryDevice>,
        bad: std::ops::Range<u64>,
    }

    impl BlockDevice for Unreadable {
        fn name(&self) -> &str {
            "unreadable"
        }
        fn len(&self) -> u64 {
            self.inner.len()
        }
        fn can_write(&self) -> bool {
            false
        }
        fn read_at(&self, offset: u64, buf: &mut [u8]) -> std::io::Result<()> {
            if offset < self.bad.end && offset + buf.len() as u64 > self.bad.start {
                return Err(std::io::Error::other("unreadable sector"));
            }
            self.inner.read_at(offset, buf)
        }
        fn write_at(&self, _: u64, _: &[u8]) -> std::io::Result<()> {
            Err(std::io::Error::other("read only"))
        }
        fn flush(&self) -> std::io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn a_read_that_fails_leaves_the_file_that_was_there() {
        let (memory, mut volume) = blank_volume();
        let root = volume.root();
        let file = put(&mut volume, root, "big.bin", &vec![9u8; 3 * CHUNK]);
        volume.flush().unwrap();
        // well inside the file, so part of it has been copied when the drive fails
        let first = volume.info(file).first_cluster;
        let at = volume.geometry().cluster_offset(first).unwrap() + 2 * CHUNK as u64;
        drop(volume);

        let shared: Device = Arc::new(Unreadable {
            inner: memory,
            bad: at..at + 512,
        });
        let mut volume = FatxVolume::open(shared, false).unwrap();
        let file = volume.resolve("big.bin").unwrap();
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("big.bin");
        fs::write(&target, b"the only copy").unwrap();

        let mut watcher = Watcher::default();
        let _ = copy(&mut volume, file, &target, &mut watcher);
        assert_eq!(fs::read(&target).unwrap(), b"the only copy");
        assert_eq!(names_in(dir.path()), ["big.bin"], "no half file is left behind");
    }

    #[cfg(unix)]
    #[test]
    fn links_on_the_computer_are_neither_followed_nor_replaced() {
        use std::os::unix::fs::symlink;

        let (_, mut volume) = blank_volume();
        let root = volume.root();
        let top = volume.create_directory(root, "top").unwrap();
        let inner = volume.create_directory(top, "inner").unwrap();
        put(&mut volume, inner, "deep.txt", b"from the drive");
        put(&mut volume, top, "a.txt", b"from the drive");
        put(&mut volume, top, "b.txt", b"from the drive");

        let dir = tempfile::tempdir().unwrap();
        let outside = dir.path().join("outside");
        let dest = dir.path().join("dest");
        fs::create_dir_all(&outside).unwrap();
        fs::create_dir_all(&dest).unwrap();
        fs::write(outside.join("precious"), b"mine").unwrap();
        symlink(outside.join("precious"), dest.join("a.txt")).unwrap();
        // one that leads nowhere would be followed too, and make its target
        symlink(outside.join("made"), dest.join("b.txt")).unwrap();
        symlink(&outside, dest.join("inner")).unwrap();

        let mut watcher = Watcher::default();
        copy(&mut volume, top, &dest, &mut watcher).unwrap();
        assert_eq!(watcher.problems.len(), 3, "{:?}", watcher.problems);
        assert_eq!(fs::read(outside.join("precious")).unwrap(), b"mine");
        assert_eq!(names_in(&outside), ["precious"]);
    }

    #[test]
    fn a_made_up_name_cannot_lead_out_of_the_folder() {
        let (memory, mut volume) = blank_volume();
        let root = volume.root();
        let folder = volume.create_directory(root, "top").unwrap();
        put(&mut volume, folder, "XXXXXXXX", b"escaped?");
        volume.flush().unwrap();
        drop(volume);

        // no program would write this name, so it is written over the entry by hand
        let mut all = vec![0u8; 1 << 20];
        memory.read_at(0, &mut all).unwrap();
        let at = all.windows(8).position(|w| w == b"XXXXXXXX").unwrap();
        memory.write_at(at as u64, b"../../gg").unwrap();

        let shared: Device = memory.clone();
        let mut volume = FatxVolume::open(shared, false).unwrap();
        let root = volume.root();
        let dir = tempfile::tempdir().unwrap();
        let dest = dir.path().join("one").join("two");
        let mut watcher = Watcher::default();
        copy(&mut volume, root, &dest, &mut watcher).unwrap();

        assert_eq!(names_in(&dest.join("top")), [".._.._gg"]);
        assert_eq!(names_in(dir.path()), ["one"]);
        assert_eq!(names_in(&dir.path().join("one")), ["two"]);
        assert!(watcher.notes.iter().any(|n| n.contains("is saved as")));
    }

    #[test]
    fn names_fatx_stores_stay_as_they_are() {
        for name in ["save.dat", "My Game", "a.b.c", "...", "{x}~1"] {
            if !cfg!(windows) {
                assert_eq!(local_name(name), name);
            }
        }
        assert_eq!(local_name(".."), "_.._");
        assert_eq!(local_name("a/b"), "a_b");
    }
}
