//! Copying files and folders between a volume and this computer, and deleting them. What
//! happens is told as it happens to an [`Observer`], so that the command line can print it and
//! the window can show how far along it is.

use std::collections::HashSet;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

use crate::copy::Cancel;
use crate::error::{Error, ErrorKind, Result};
use crate::fatx::{self, FatxVolume, NodeId, NodeInfo, name, time};
use crate::size;

const CHUNK: usize = 1 << 20;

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
    /// A file that is there is only written over with `force`. With `tolerant`, sectors that
    /// can't be read are filled with zeros and listed in `issues`.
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
            fs::create_dir_all(destination)?;
            for child in vol.children(node)? {
                self.copy_out(vol, child.id, &destination.join(&child.name), force, tolerant, issues)?;
            }
            return Ok(());
        }

        if destination.exists() && !force {
            self.fail_because_it_exists(format!("skipped {}, it already exists", destination.display()));
            return Ok(());
        }
        match self.write_local(vol, &info, destination, tolerant, issues) {
            Ok(()) => {
                self.files += 1;
                self.bytes += info.size;
                self.observer.note(format!("  {}", info.path));
            }
            Err(CopyError::Cancelled) => {
                // half a file would pass for a whole one
                let _ = fs::remove_file(destination);
                return Err(Error::Cancelled);
            }
            Err(CopyError::Local(err)) => self.fail(format!("couldn't copy {}: {err}", info.path)),
            Err(CopyError::Volume(err)) => return Err(err),
            Err(CopyError::Verify(message)) => self.fail(format!("verification failed for {}: {message}", info.path)),
        }
        Ok(())
    }

    fn write_local(
        &mut self,
        vol: &mut FatxVolume,
        info: &NodeInfo,
        destination: &Path,
        tolerant: bool,
        issues: &mut ReadIssues,
    ) -> std::result::Result<(), CopyError> {
        let mut output = File::create(destination).map_err(CopyError::Local)?;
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

/// Deletes a file, or a folder with everything in it, and says how many things that were.
/// Nothing is deleted of a folder that leads back into itself.
pub fn delete_tree(vol: &mut FatxVolume, node: NodeId) -> Result<u64> {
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
}
