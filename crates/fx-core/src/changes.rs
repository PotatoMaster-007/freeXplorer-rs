//! Looking through the changes kept in try-out mode, writing them to the drive and throwing
//! them away, with what comes of it as values and not as lines of text.
//!
//! Nothing here asks questions or decides whether a disk may be written to: the caller opens
//! the target, confirms, and checks where the backup goes.

use std::collections::{BTreeMap, HashSet};
use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use sha2::{Digest, Sha256};

use crate::backup::{self, BackupOptions, BackupResult};
use crate::copy::{Cancel, Progress};
use crate::device::Device;
use crate::error::{Error, Result};
use crate::fatx::{FatxVolume, NodeId, NodeInfo};
use crate::overlay::{DriveIdentity, OverlayDevice};
use crate::xbox360::scanner;

fn failed(message: String) -> Error {
    Error::Backup(message)
}

/// Opens a changes file over the drive or image it belongs to, without writing to either.
pub fn open(base: Device, path: &Path, identity: &DriveIdentity) -> Result<OverlayDevice> {
    OverlayDevice::open_read_only_with_drive(base, path, identity)
        .map_err(|e| failed(format!("can't use {} for the changes: {e}", path.display())))
}

/// What a changes file is, next to the drive it was opened over.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Info {
    pub made_for: Option<String>,
    pub connected_as: String,
    /// The same drive on another port, a copy of it or an image that was moved.
    pub connected_differently: bool,
    /// Blocks that are on the drive already, from an attempt to apply that was interrupted.
    pub applied_blocks: usize,
    pub total_blocks: usize,
    pub fully_applied: bool,
    pub changed_blocks: usize,
    /// At most this much of the drive is touched.
    pub changed_bytes: u64,
}

impl Info {
    /// Reads the drive under the changes to see that it is still the one they were made on.
    pub fn of(overlay: &OverlayDevice) -> std::io::Result<Info> {
        let state = overlay.verify_base_for_apply()?;
        Ok(Info {
            made_for: overlay.made_for().map(str::to_string),
            connected_as: overlay.connected_as().to_string(),
            connected_differently: overlay.connected_differently(),
            applied_blocks: state.applied,
            total_blocks: state.total,
            fully_applied: state.is_fully_applied(),
            changed_blocks: overlay.changed_count(),
            changed_bytes: overlay.changed_bytes(),
        })
    }

    /// What is worth saying about which drive this is and how far applying got.
    pub fn lines(&self) -> Vec<String> {
        let mut lines = match &self.made_for {
            Some(made_for) if self.connected_differently => vec![
                format!("Made for: {made_for}"),
                format!("Used with: {}", self.connected_as),
                "Described differently (another port or adapter, a copy of the drive, or an image that was moved), but what is stored on it matches. Every block is checked again before anything is written.".to_string(),
            ],
            Some(made_for) => vec![format!("Made for: {made_for}")],
            None => Vec::new(),
        };
        if self.applied_blocks > 0 {
            lines.push(format!(
                "{} of {} blocks are already written to the drive: an earlier attempt to apply these changes was interrupted. `diff apply` goes on from there.",
                self.applied_blocks, self.total_blocks
            ));
        }
        lines
    }
}

// ---- reviewing ----

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChangeKind {
    Added,
    Changed,
    Removed,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Change {
    pub kind: ChangeKind,
    pub path: String,
    pub is_directory: bool,
    /// What it is now, or what it was if it was removed.
    pub size: u64,
}

struct Snapshot {
    info: NodeInfo,
    content_hash: Option<[u8; 32]>,
}

/// Every file and folder of a volume, by its path in small letters.
fn list_tree(volume: &mut FatxVolume, cancel: &Cancel) -> Result<BTreeMap<String, Snapshot>> {
    fn descend(
        volume: &mut FatxVolume,
        parent: NodeId,
        result: &mut BTreeMap<String, Snapshot>,
        depth: usize,
        seen: &mut HashSet<u32>,
        cancel: &Cancel,
    ) -> Result<()> {
        if depth > 256 {
            return Err(failed("directory nesting exceeds the supported limit".into()));
        }
        for info in volume.children(parent)? {
            cancel.check()?;
            // a folder whose entry points at the cluster of one that was already looked at is
            // damage, and going into it would hash the same files again at every level
            if info.is_directory && info.first_cluster != 0 && !seen.insert(info.first_cluster) {
                return Err(failed(format!(
                    "{} leads back to a folder that was already looked at, so the volume is damaged. Run fsck on it first",
                    info.path
                )));
            }
            let key = info.path.to_lowercase();
            let (id, is_dir) = (info.id, info.is_directory);
            result.insert(
                key,
                Snapshot {
                    info,
                    content_hash: None,
                },
            );
            if is_dir {
                descend(volume, id, result, depth + 1, seen, cancel)?;
            }
        }
        Ok(())
    }
    let mut result = BTreeMap::new();
    let mut seen = HashSet::new();
    seen.insert(volume.info(volume.root()).first_cluster);
    descend(volume, volume.root(), &mut result, 0, &mut seen, cancel)?;
    Ok(result)
}

fn hash_contents(
    volume: &mut FatxVolume,
    tree: &mut BTreeMap<String, Snapshot>,
    cancel: &Cancel,
    mut advanced: impl FnMut(u64),
) -> Result<()> {
    let mut buffer = vec![0u8; 1 << 20];
    for snapshot in tree.values_mut().filter(|s| !s.info.is_directory) {
        let info = &snapshot.info;
        let mut hasher = Sha256::new();
        let mut offset = 0u64;
        while offset < info.size {
            cancel.check()?;
            let count = (buffer.len() as u64).min(info.size - offset) as usize;
            let read = volume.read(info.id, offset, &mut buffer[..count])?;
            if read == 0 {
                return Err(failed(format!("short read while comparing {}", info.path)));
            }
            hasher.update(&buffer[..read]);
            offset += read as u64;
            advanced(read as u64);
        }
        snapshot.content_hash = Some(hasher.finalize().into());
    }
    Ok(())
}

fn differ(a: &Snapshot, b: &Snapshot) -> bool {
    a.info.path != b.info.path
        || a.info.name != b.info.name
        || a.info.is_directory != b.info.is_directory
        || a.info.size != b.info.size
        || a.info.attributes != b.info.attributes
        || a.info.modified != b.info.modified
        || a.content_hash != b.content_hash
}

/// What differs between a volume as it is on the drive and as it would be, ordered by path.
/// Every file is read on both sides, which is the only way to be sure, so a big drive takes a
/// while. `progress` is told how many bytes have been read and how many there are.
pub fn compare(
    before: &mut FatxVolume,
    after: &mut FatxVolume,
    cancel: &Cancel,
    mut progress: impl FnMut(u64, u64),
) -> Result<Vec<Change>> {
    let mut old = list_tree(before, cancel)?;
    let mut new = list_tree(after, cancel)?;
    let total: u64 = old
        .values()
        .chain(new.values())
        .filter(|s| !s.info.is_directory)
        .map(|s| s.info.size)
        .sum();
    let mut done = 0;
    let mut advanced = |bytes| {
        done += bytes;
        progress(done, total);
    };
    hash_contents(before, &mut old, cancel, &mut advanced)?;
    hash_contents(after, &mut new, cancel, &mut advanced)?;

    let change = |kind, s: &Snapshot| Change {
        kind,
        path: s.info.path.clone(),
        is_directory: s.info.is_directory,
        size: s.info.size,
    };
    let mut changes = Vec::new();
    for (key, current) in &new {
        match old.get(key) {
            None => changes.push(change(ChangeKind::Added, current)),
            Some(previous) if differ(previous, current) => changes.push(change(ChangeKind::Changed, current)),
            Some(_) => {}
        }
    }
    for (key, previous) in &old {
        if !new.contains_key(key) {
            changes.push(change(ChangeKind::Removed, previous));
        }
    }
    changes.sort_by_key(|c| c.path.to_lowercase());
    Ok(changes)
}

// ---- applying ----

/// Why the backup asked for before applying can't be where it is said to go, if it can't.
/// Otherwise the full path of the changes file.
pub fn check_paths(changes: &Path, backup_path: &Path) -> std::result::Result<PathBuf, String> {
    if !changes.is_file() {
        return Err(format!("can't find changes file {}", changes.display()));
    }
    if backup_path.exists() {
        return Err(format!("backup destination {} already exists", backup_path.display()));
    }
    for sidecar in [
        backup::checksum_path(backup_path),
        backup::bad_sectors_path(backup_path),
    ] {
        if sidecar.exists() {
            return Err(format!("backup sidecar {} already exists", sidecar.display()));
        }
    }
    let io = |err: std::io::Error| err.to_string();
    let changes_full = fs::canonicalize(changes).map_err(io)?;
    let backup_absolute = std::path::absolute(backup_path).map_err(io)?;
    let checksum_absolute = std::path::absolute(backup::checksum_path(backup_path)).map_err(io)?;
    if changes_full == backup_absolute || changes_full == checksum_absolute {
        return Err("the backup path or its checksum cannot be the changes file".into());
    }
    Ok(changes_full)
}

/// What there is to apply.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Pending {
    /// The changes file has nothing in it.
    Empty,
    /// All of it is on the drive already.
    AlreadyApplied(Info),
    Ready(Info),
}

/// Sees that the changes fit the target. Blocks an interrupted attempt already wrote are fine,
/// anything else that differs from what the changes were made on is not.
pub fn inspect(target: &Device, changes: &Path, identity: &DriveIdentity) -> Result<Pending> {
    let overlay = open(target.clone(), changes, identity)?;
    if overlay.changed_count() == 0 {
        return Ok(Pending::Empty);
    }
    let info = Info::of(&overlay).map_err(|e| failed(format!("refusing to apply stale changes: {e}")))?;
    Ok(if info.fully_applied {
        Pending::AlreadyApplied(info)
    } else {
        Pending::Ready(info)
    })
}

/// Checks every volume as it would be with the changes on the drive, and refuses them if one
/// would have errors.
pub fn check_through(target: &Device, changes: &Path, identity: &DriveIdentity) -> Result<()> {
    let view: Device = Arc::new(open(target.clone(), changes, identity)?);
    let scan = scanner::scan(view.as_ref())?;
    let mut usable = 0usize;
    for partition in scan.partitions.iter().filter(|p| p.can_mount()) {
        usable += 1;
        let mut volume = scanner::open_partition(&view, partition, false)?;
        let report = volume.check(false, |_| {})?;
        if report.errors() > 0 {
            return Err(failed(format!(
                "refusing to apply: fsck found {} structural error(s) in {} as seen through the changes file",
                report.errors(),
                partition.name()
            )));
        }
    }
    if usable == 0 {
        return Err(failed(
            "no valid FATX partitions were found in the target/changes file".into(),
        ));
    }
    Ok(())
}

#[derive(Debug)]
pub struct ApplyRequest<'a> {
    pub changes: &'a Path,
    pub backup: &'a Path,
    pub identity: &'a DriveIdentity,
    /// How the target is called in what is said if something goes wrong.
    pub target_name: &'a str,
    /// Leave the empty parts out of the backup.
    pub sparse: bool,
}

/// What `apply` has got to, as it gets there.
#[derive(Debug)]
pub enum ApplyStep<'a> {
    /// The backup being made or checked.
    Progress(&'a Progress),
    BackedUp(&'a BackupResult),
    /// The changes are on the drive, which is about to be checked.
    Written {
        bytes: u64,
    },
    /// The system can't be told to read the drive again, so the check may be answered from memory.
    CacheKept,
    Checked {
        partition: &'a str,
        errors: usize,
        warnings: usize,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Applied {
    pub backup: PathBuf,
    pub sha256: String,
    pub bytes: u64,
}

/// Makes a verified backup of the whole target, writes the changes to it and checks what is
/// there afterwards. The target has to be open for writing, and `inspect` and `check_through`
/// to have been passed. Cancelling stops it while the backup is being made; once the changes
/// are being written it goes on to the end.
pub fn apply(
    target: &Device,
    request: &ApplyRequest,
    cancel: &Cancel,
    mut on_step: impl FnMut(ApplyStep<'_>),
) -> Result<Applied> {
    let options = BackupOptions {
        verify: true,
        sparse: request.sparse,
        tolerate_read_errors: false,
        ..BackupOptions::default()
    };
    let result = backup::create(
        target.as_ref(),
        request.backup,
        &options,
        &mut |p: &Progress| on_step(ApplyStep::Progress(p)),
        cancel,
    )?;
    on_step(ApplyStep::BackedUp(&result));
    let saved = result.path.display().to_string();

    // don't trust the earlier look alone: read the baseline again after the backup
    let overlay = open(target.clone(), request.changes, request.identity)?;
    overlay.verify_base_for_apply().map_err(|e| {
        failed(format!(
            "the target changed while the backup was being made; nothing from the changes file was applied. Keep the backup at {saved}. {e}"
        ))
    })?;
    let bytes = overlay.apply_to(target.as_ref()).map_err(|err| {
        failed(format!(
            "applying the changes failed after a possible partial write. Do not use the drive until it has been checked. Applying the same changes file again goes on from where this stopped, and it is also safe to restore the verified pre-apply backup, which is {saved}. Error: {err}"
        ))
    })?;
    on_step(ApplyStep::Written { bytes });
    // look at the drive itself, not at what the system remembers of what was just written
    target.flush().map_err(|err| {
        failed(format!(
            "the changes were written but the target didn't confirm them reaching the drive. Do not use it. The verified pre-apply backup is {saved}. Error: {err}"
        ))
    })?;
    if !target.drop_cache().unwrap_or(false) {
        on_step(ApplyStep::CacheKept);
    }

    let scan = scanner::scan(target.as_ref()).map_err(|err| {
        failed(format!(
            "changes were written, but the target could not be scanned afterwards. Do not use it. The verified pre-apply backup is {saved}. Error: {err}"
        ))
    })?;
    let mut errors = 0usize;
    let mut usable = 0usize;
    for partition in scan.partitions.iter().filter(|p| p.can_mount()) {
        usable += 1;
        let mut volume = scanner::open_partition(target, partition, false).map_err(|err| {
            failed(format!(
                "changes were written, but {} could not be opened for post-apply fsck. Do not use the target. The verified pre-apply backup is {saved}. Error: {err}",
                partition.name()
            ))
        })?;
        let report = volume.check(false, |_| {}).map_err(|err| {
            failed(format!(
                "changes were written, but post-apply fsck could not finish for {}. Do not use the target. The verified pre-apply backup is {saved}. Error: {err}",
                partition.name()
            ))
        })?;
        errors += report.errors();
        on_step(ApplyStep::Checked {
            partition: partition.name(),
            errors: report.errors(),
            warnings: report.warnings(),
        });
    }
    let target_name = request.target_name;
    if usable == 0 {
        return Err(failed(format!(
            "changes were written, but no valid FATX partition was found afterwards. Do not use the target. Restore the verified pre-apply backup from {saved} to {target_name}."
        )));
    }
    if errors > 0 {
        return Err(failed(format!(
            "changes were written, but post-apply fsck found {errors} structural error(s). Do not use the drive. Restore the verified pre-apply backup with: freexplorer-rs restore \"{saved}\" \"{target_name}\""
        )));
    }
    Ok(Applied {
        backup: result.path.clone(),
        sha256: result.sha256.clone(),
        bytes,
    })
}

// ---- discarding ----

/// Why a file isn't one to throw away as a changes file, if it isn't.
pub fn check_discardable(path: &Path) -> std::result::Result<(), String> {
    let io = |err: std::io::Error| err.to_string();
    if !path.is_file() {
        return Err(format!("can't find changes file {}", path.display()));
    }
    if fs::metadata(path).map_err(io)?.len() < 4096 {
        return Err(format!(
            "{} is too small to be a freeXplorer changes file",
            path.display()
        ));
    }
    let mut header = [0u8; 8];
    File::open(path).map_err(io)?.read_exact(&mut header).map_err(io)?;
    if &header != b"FXDIFF01" && &header != b"FXDIFF02" {
        return Err(format!(
            "{} is not a recognized freeXplorer changes file; it was not deleted",
            path.display()
        ));
    }
    Ok(())
}

/// Deletes a changes file, after seeing that it is one. The drive is not touched.
pub fn discard(path: &Path) -> Result<()> {
    check_discardable(path).map_err(failed)?;
    fs::remove_file(path)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::looped_volume;

    #[test]
    fn a_folder_that_leads_back_to_one_above_it_ends_the_listing_with_an_error() {
        let mut volume = looped_volume();
        let err = list_tree(&mut volume, &Cancel::new()).err().unwrap();
        assert!(format!("{err}").contains("leads back"), "{err}");
    }

    #[test]
    fn a_file_that_isnt_a_changes_file_is_never_deleted() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("photo.jpg");
        fs::write(&file, vec![0xAB; 8192]).unwrap();
        let err = discard(&file).unwrap_err();
        assert!(err.to_string().contains("not a recognized"), "{err}");
        assert!(file.exists());
    }
}
