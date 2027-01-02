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
use crate::device::{BlockDevice, Device, FileDevice};
use crate::error::{Error, Result};
use crate::fatx::{FatxVolume, NodeId, NodeInfo};
use crate::overlay::{BLOCK, DriveIdentity, OverlayDevice, UndoPlan};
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

/// The blocks a changes file has, and where on the drive the two volumes being compared start,
/// which is what it takes to tell that a file can't differ without reading it.
#[derive(Debug, Clone)]
pub struct Touched {
    /// Numbers of the blocks of the drive that the changes file keeps.
    pub blocks: HashSet<u64>,
    pub before_starts_at: u64,
    pub after_starts_at: u64,
}

impl Touched {
    fn covers(&self, (offset, length): (u64, u64)) -> bool {
        length > 0 && (offset / BLOCK..=(offset + length - 1) / BLOCK).any(|b| self.blocks.contains(&b))
    }
}

/// The paths, in small letters, of the files that are on both sides and can't differ in what is
/// in them. Where the changes file keeps no block, what would be read is what is on the drive.
/// So a file that takes up the same places on both sides, none of them in a block it keeps, has
/// the same contents. Anything that can't be told for certain is left to be read.
fn same_for_certain(
    before: &mut FatxVolume,
    old: &BTreeMap<String, Snapshot>,
    after: &mut FatxVolume,
    new: &BTreeMap<String, Snapshot>,
    touched: &Touched,
    cancel: &Cancel,
) -> Result<HashSet<String>> {
    let on_drive = |pieces: Vec<(u64, u64)>, start: u64| -> Vec<(u64, u64)> {
        pieces.into_iter().map(|(at, length)| (at + start, length)).collect()
    };
    let mut same = HashSet::new();
    for (key, current) in new {
        cancel.check()?;
        let Some(previous) = old.get(key) else {
            continue;
        };
        if current.info.is_directory || previous.info.is_directory || current.info.size != previous.info.size {
            continue;
        }
        // a chain that is damaged is read like any other, so that it is reported the same way
        let (Ok(Some(was)), Ok(Some(is))) = (before.extents(previous.info.id), after.extents(current.info.id)) else {
            continue;
        };
        let was = on_drive(was, touched.before_starts_at);
        let is = on_drive(is, touched.after_starts_at);
        if was == is && !is.iter().any(|&piece| touched.covers(piece)) {
            same.insert(key.clone());
        }
    }
    Ok(same)
}

fn hash_contents(
    volume: &mut FatxVolume,
    tree: &mut BTreeMap<String, Snapshot>,
    skip: &HashSet<String>,
    cancel: &Cancel,
    mut advanced: impl FnMut(u64),
) -> Result<()> {
    let mut buffer = vec![0u8; 1 << 20];
    for (key, snapshot) in tree.iter_mut() {
        if snapshot.info.is_directory || skip.contains(key) {
            continue;
        }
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

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Comparison {
    /// Ordered by path.
    pub changes: Vec<Change>,
    /// Files, counting each side, whose contents were read to compare them.
    pub files_read: usize,
    /// Files on both sides that weren't read, as none of where they are was changed.
    pub files_skipped: usize,
}

/// What differs between a volume as it is on the drive and as it would be.
///
/// With `touched`, a file is only read if it could differ: see `Touched`. Without it every file
/// is read on both sides, which takes a while on a big drive. The answer is the same, except
/// that reading everything also finds files that can't be read. `progress` is told how many
/// bytes have been read and how many there are to read.
pub fn compare(
    before: &mut FatxVolume,
    after: &mut FatxVolume,
    touched: Option<&Touched>,
    cancel: &Cancel,
    mut progress: impl FnMut(u64, u64),
) -> Result<Comparison> {
    let mut old = list_tree(before, cancel)?;
    let mut new = list_tree(after, cancel)?;
    let skip = match touched {
        Some(touched) => same_for_certain(before, &old, after, &new, touched, cancel)?,
        None => HashSet::new(),
    };
    let to_read = |tree: &BTreeMap<String, Snapshot>| -> (usize, u64) {
        tree.iter()
            .filter(|(key, s)| !s.info.is_directory && !skip.contains(*key))
            .fold((0, 0), |(files, bytes), (_, s)| (files + 1, bytes + s.info.size))
    };
    let ((old_files, old_bytes), (new_files, new_bytes)) = (to_read(&old), to_read(&new));
    let total = old_bytes + new_bytes;
    let mut done = 0;
    let mut advanced = |bytes| {
        done += bytes;
        progress(done, total);
    };
    hash_contents(before, &mut old, &skip, cancel, &mut advanced)?;
    hash_contents(after, &mut new, &skip, cancel, &mut advanced)?;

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
    Ok(Comparison {
        changes,
        files_read: old_files + new_files,
        files_skipped: skip.len(),
    })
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
    for partition in scan.partitions.iter().filter(|p| p.can_mount() && !p.read_only()) {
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
    for partition in scan.partitions.iter().filter(|p| p.can_mount() && !p.read_only()) {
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

// ---- undoing ----

/// The drive as it would be with the old blocks back, to be looked at before any is written.
struct Restored {
    drive: Device,
    backup: Device,
    blocks: HashSet<u64>,
}

impl BlockDevice for Restored {
    fn name(&self) -> &str {
        self.drive.name()
    }

    fn len(&self) -> u64 {
        self.drive.len()
    }

    fn sector_size(&self) -> u32 {
        self.drive.sector_size()
    }

    fn can_write(&self) -> bool {
        false
    }

    fn read_at(&self, offset: u64, buf: &mut [u8]) -> std::io::Result<()> {
        let mut done = 0usize;
        while done < buf.len() {
            let at = offset + done as u64;
            let n = ((BLOCK - at % BLOCK) as usize).min(buf.len() - done);
            let from = if self.blocks.contains(&(at / BLOCK)) {
                &self.backup
            } else {
                &self.drive
            };
            from.read_at(at, &mut buf[done..done + n])?;
            done += n;
        }
        Ok(())
    }

    fn write_at(&self, _: u64, _: &[u8]) -> std::io::Result<()> {
        Err(std::io::ErrorKind::PermissionDenied.into())
    }

    fn flush(&self) -> std::io::Result<()> {
        Ok(())
    }
}

/// How many structural errors the volumes of a drive have between them.
fn errors_on(device: &Device) -> Result<usize> {
    let scan = scanner::scan(device.as_ref())?;
    let mut errors = 0;
    for partition in scan.partitions.iter().filter(|p| p.can_mount() && !p.read_only()) {
        let mut volume = scanner::open_partition(device, partition, false)?;
        errors += volume.check(false, |_| {})?.errors();
    }
    Ok(errors)
}

fn open_backup(path: &Path) -> Result<Device> {
    let file =
        FileDevice::open(path, false).map_err(|e| failed(format!("can't read the backup {}: {e}", path.display())))?;
    Ok(Arc::new(file))
}

/// Looks at what undoing would do, and refuses it if it can't be done safely: the backup isn't
/// of the drive as it was before the changes, the drive was written to since, or putting the
/// old blocks back would leave it with errors it didn't have then. Nothing is written.
pub fn inspect_undo(target: &Device, changes: &Path, backup: &Path, identity: &DriveIdentity) -> Result<UndoPlan> {
    let overlay = OverlayDevice::open_for_undo(target.clone(), changes, identity)
        .map_err(|e| failed(format!("can't use {} for the changes: {e}", changes.display())))?;
    let saved = open_backup(backup)?;
    let plan = overlay.plan_undo(target.as_ref(), saved.as_ref())?;
    if plan.restore.is_empty() {
        return Ok(plan);
    }
    let view: Device = Arc::new(Restored {
        drive: target.clone(),
        backup: saved.clone(),
        blocks: plan.restore.iter().copied().collect(),
    });
    let (then, would_be) = (errors_on(&saved)?, errors_on(&view)?);
    if would_be > then {
        return Err(failed(format!(
            "putting the old blocks back would leave the drive with {would_be} error(s), and before the changes it had {then}: something else on it was written since they were applied. Nothing was written. Restoring the whole backup is the way back"
        )));
    }
    Ok(plan)
}

#[derive(Debug)]
pub enum UndoStep<'a> {
    /// The old blocks are on the drive, which is about to be checked.
    Written {
        bytes: u64,
    },
    CacheKept,
    Checked {
        partition: &'a str,
        errors: usize,
        warnings: usize,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Undone {
    pub blocks: usize,
    pub bytes: u64,
}

/// Copies back from the backup the blocks that applying the changes wrote, and nothing else,
/// then reads them again and checks the volumes. The target has to be open for writing and
/// `inspect_undo` to have been passed. Interrupted, it can be run again.
pub fn undo(
    target: &Device,
    changes: &Path,
    backup: &Path,
    identity: &DriveIdentity,
    mut on_step: impl FnMut(UndoStep<'_>),
) -> Result<Undone> {
    let overlay = OverlayDevice::open_for_undo(target.clone(), changes, identity)
        .map_err(|e| failed(format!("can't use {} for the changes: {e}", changes.display())))?;
    let saved = open_backup(backup)?;
    let plan = overlay.plan_undo(target.as_ref(), saved.as_ref())?;
    let bytes = overlay.undo_on(target.as_ref(), saved.as_ref(), &plan).map_err(|err| {
        failed(format!(
            "undoing stopped after a possible partial write. Do not use the drive until it has been checked. Running the same command again goes on from where this stopped. Error: {err}"
        ))
    })?;
    on_step(UndoStep::Written { bytes });
    target.flush()?;
    if !target.drop_cache().unwrap_or(false) {
        on_step(UndoStep::CacheKept);
    }
    if !overlay.are_original(target.as_ref(), &plan.restore)? {
        return Err(failed(
            "what was read back from the drive isn't what was written to it. Do not use it, restore the whole backup"
                .into(),
        ));
    }
    let scan = scanner::scan(target.as_ref())?;
    for partition in scan.partitions.iter().filter(|p| p.can_mount() && !p.read_only()) {
        let mut volume = scanner::open_partition(target, partition, false)?;
        let report = volume.check(false, |_| {})?;
        on_step(UndoStep::Checked {
            partition: partition.name(),
            errors: report.errors(),
            warnings: report.warnings(),
        });
    }
    Ok(Undone {
        blocks: plan.restore.len(),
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
    match fs::remove_file(crate::overlay::journal_path(path)) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e.into()),
        _ => {}
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::device::MemoryDevice;
    use crate::testing::looped_volume;

    #[test]
    fn a_folder_that_leads_back_to_one_above_it_ends_the_listing_with_an_error() {
        let mut volume = looped_volume();
        let err = list_tree(&mut volume, &Cancel::new()).err().unwrap();
        assert!(format!("{err}").contains("leads back"), "{err}");
    }

    /// A small generator, so that a failing round can be run again from its number.
    struct Dice(u64);

    impl Dice {
        fn roll(&mut self, sides: usize) -> usize {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            (self.0 % sides.max(1) as u64) as usize
        }
    }

    const LENGTH: u64 = 24 << 20;

    fn files_of(volume: &mut FatxVolume) -> Vec<NodeInfo> {
        let tree = list_tree(volume, &Cancel::new()).unwrap();
        tree.into_values().map(|s| s.info).filter(|i| !i.is_directory).collect()
    }

    /// Where the 64 bytes of the entry of a name are, looking through the whole drive.
    fn entry_of(device: &Device, name: &str) -> Option<u64> {
        let bytes = crate::device::read_vec(device.as_ref(), 0, LENGTH as usize).unwrap();
        let at = bytes
            .windows(name.len())
            .enumerate()
            .find(|(at, w)| *w == name.as_bytes() && *at >= 2 && at % 64 == 2 && bytes[at - 2] as usize == name.len());
        at.map(|(at, _)| at as u64 - 2)
    }

    fn swap(device: &Device, a: u64, b: u64, length: usize) {
        let first = crate::device::read_vec(device.as_ref(), a, length).unwrap();
        let second = crate::device::read_vec(device.as_ref(), b, length).unwrap();
        device.write_at(a, &second).unwrap();
        device.write_at(b, &first).unwrap();
    }

    /// Does one thing to the volume that is kept in the changes file. What can't be done is let be.
    fn something_happens(volume: &mut FatxVolume, device: &Device, dice: &mut Dice, round: usize, step: usize) {
        let files = files_of(volume);
        if files.is_empty() {
            return;
        }
        let pick = files[dice.roll(files.len())].clone();
        let data = |dice: &mut Dice, length: usize| -> Vec<u8> { (0..length).map(|_| dice.roll(256) as u8).collect() };
        match dice.roll(8) {
            // written over in place, and the date put back as it was
            0 if pick.size > 0 => {
                let at = dice.roll(pick.size as usize) as u64;
                let length = (1 + dice.roll(6000)).min((pick.size - at) as usize);
                let bytes = data(dice, length);
                let _ = volume.write(pick.id, at, &bytes);
                let _ = volume.set_times(pick.id, None, Some(pick.modified), None);
            }
            1 => {
                let parent = volume.resolve("\\b").unwrap();
                if let Ok(file) = volume.create_file(parent, &format!("n{round}-{step}.bin")) {
                    let length = dice.roll(60_000);
                    let bytes = data(dice, length);
                    let _ = volume.write(file, 0, &bytes);
                }
            }
            2 => {
                let _ = volume.delete(pick.id);
            }
            3 => {
                let parent = volume.resolve(["\\a", "\\b"][dice.roll(2)]).unwrap();
                let _ = volume.rename(pick.id, parent, &format!("r{round}-{step}.bin"), false);
            }
            4 => {
                let _ = volume.set_length(pick.id, dice.roll(70_000) as u64);
            }
            // two files of one size trade entries: nothing but the folder is written
            5 => {
                let twins: Vec<&NodeInfo> = files
                    .iter()
                    .filter(|f| f.size == pick.size && f.name != pick.name)
                    .collect();
                if let Some(other) = twins.get(dice.roll(twins.len())) {
                    volume.flush().unwrap();
                    if let (Some(a), Some(b)) = (entry_of(device, &pick.name), entry_of(device, &other.name)) {
                        swap(device, a + 0x2C, b + 0x2C, 4);
                    }
                }
            }
            // the second halves of two chains trade places: nothing but the FAT is written
            6 => {
                let other = files[dice.roll(files.len())].clone();
                let cs = volume.cluster_size() as u64;
                if pick.size > cs && other.size > cs && pick.first_cluster != other.first_cluster {
                    volume.flush().unwrap();
                    let width = volume.geometry().fat_entry_size as u64;
                    let entry = |cluster: u32| 0x1000 + width * cluster as u64;
                    swap(
                        device,
                        entry(pick.first_cluster),
                        entry(other.first_cluster),
                        width as usize,
                    );
                }
            }
            _ => {}
        }
    }

    #[test]
    fn skipping_files_never_gives_another_answer_than_reading_them_all() {
        let memory = Arc::new(MemoryDevice::new(LENGTH));
        let base: Device = memory.clone();
        crate::fatx::format(&base, 0, LENGTH, &Default::default(), |_| {}).unwrap();
        let mut volume = FatxVolume::open(base.clone(), true).unwrap();
        volume.scan_free_space(|_| {}).unwrap();
        let mut dice = Dice(0x9E37_79B9_7F4A_7C15);
        for folder in ["\\a", "\\b"] {
            let parent = volume.create_directories(folder).unwrap();
            for i in 0..8 {
                let length = [0, 100, 16_384, 40_000][i % 4];
                let file = volume.create_file(parent, &format!("{}{i}.bin", &folder[1..])).unwrap();
                let bytes: Vec<u8> = (0..length).map(|_| dice.roll(256) as u8).collect();
                volume.write(file, 0, &bytes).unwrap();
            }
        }
        volume.flush().unwrap();
        drop(volume);

        let dir = tempfile::tempdir().unwrap();
        let (mut skipped, mut different) = (0, 0);
        for round in 0..300 {
            let path = dir.path().join(format!("{round}.fxdiff"));
            let overlay = OverlayDevice::open_with_identity(base.clone(), &path, "test").unwrap();
            let changed: Device = Arc::new(overlay);
            let mut volume = FatxVolume::open(changed.clone(), true).unwrap();
            volume.scan_free_space(|_| {}).unwrap();
            for step in 0..1 + dice.roll(4) {
                something_happens(&mut volume, &changed, &mut dice, round, step);
                // what was written behind the volume's back has to be read again
                volume.flush().unwrap();
                volume = FatxVolume::open(changed.clone(), true).unwrap();
                volume.scan_free_space(|_| {}).unwrap();
            }
            drop(volume);
            drop(changed);

            let overlay = OverlayDevice::open_read_only_with_identity(base.clone(), &path, "test").unwrap();
            let touched = Touched {
                blocks: overlay.changed_chunks().into_iter().collect(),
                before_starts_at: 0,
                after_starts_at: 0,
            };
            let view: Device = Arc::new(overlay);
            let run = |touched: Option<&Touched>| {
                let mut before = FatxVolume::open(base.clone(), false).unwrap();
                let mut after = FatxVolume::open(view.clone(), false).unwrap();
                compare(&mut before, &mut after, touched, &Cancel::new(), |_, _| {})
            };
            // a trade of chains can leave one damaged, which both ways have to say
            match (run(None), run(Some(&touched))) {
                (Ok(full), Ok(fast)) => {
                    assert_eq!(fast.changes, full.changes, "round {round}");
                    skipped += fast.files_skipped;
                    different += full.changes.len();
                }
                (Err(full), Err(fast)) => assert_eq!(full.to_string(), fast.to_string(), "round {round}"),
                (full, fast) => panic!(
                    "round {round}: {:?} / {:?}",
                    full.map(|c| c.changes),
                    fast.map(|c| c.changes)
                ),
            }
            std::fs::remove_file(&path).unwrap();
        }
        // or the test proves nothing
        assert!(
            skipped > 500 && different > 200,
            "{skipped} skipped, {different} differences"
        );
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
