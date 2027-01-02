//! Everything that touches a drive happens on a thread of its own and reports back with messages,
//! so the window never stops responding while a backup runs.

use std::collections::{HashMap, HashSet};

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;

use fx_core::Error;
use fx_core::backup::{self, BackupOptions, MAX_UNREADABLE_RUN, RestoreOptions};
use fx_core::changes::{self, ApplyRequest, ApplyStep, ChangeKind, Pending, Touched};
use fx_core::copy::{Cancel, Progress};
use fx_core::device::{Device, FileDevice};
use fx_core::fatx::{self, FatxVolume, FormatOptions, NodeId, Proposal, Repairs};
use fx_core::overlay::{DriveIdentity, OverlayDevice};
use fx_core::size;
use fx_core::transfer::{self, Observer, Problem, ReadIssues, Transfer, bad_read_manifest_path, write_read_manifest};
use fx_core::usb::UsbDataDevice;
use fx_core::xbox360::formatter::{self, HddFormatOptions};
use fx_core::xbox360::scanner::{self, DetectedPartition, DriveKind};
use fx_core::xbox360::security::{self, SecuritySector};
use fx_platform::{DiskInfo, KeepAwake, safety};

use crate::explorer::{ExplorerRow, Listing};
use crate::model::{
    BackupRequest, ChangesForm, FormatRequest, LabelInfo, Loaded, MountChoices, MountState, PartRow, RecoverForm,
    RecoverInfo, RestoreInfo, RestoreRequest, SourceKind, SourceRow, drive_summary,
};

/// What a worker tells the window.
pub enum Msg {
    Progress {
        fraction: f64,
        status: Option<String>,
    },
    Log(String),
    Status(String),
    Disks(Vec<DiskInfo>),
    Polled(Vec<DiskInfo>),
    Loaded {
        key: String,
        result: Result<Loaded, String>,
    },
    Mounted {
        key: String,
        part_id: String,
        result: Result<(fx_mount::Mounted, String), String>,
    },
    Unmounted {
        key: String,
        part_id: String,
        result: Result<(), String>,
    },
    Text {
        title: String,
        text: String,
    },
    /// What a check found. `repairable` is whether there is anything to go through.
    Checked {
        key: String,
        part_id: String,
        title: String,
        text: String,
        repairable: bool,
    },
    /// A repair asks about one fix, and waits for the answer.
    Ask {
        proposal: Box<Proposal>,
        reply: Sender<Answer>,
    },
    Error(String),
    Reload(String),
    OpenRestore(RestoreInfo),
    OpenLabel(LabelInfo),
    OpenRecover(RecoverInfo),
    Explored {
        key: String,
        part_id: String,
        result: Result<Listing, String>,
    },
    DriverInstalled {
        restart_needed: bool,
    },
    /// the job is over, successfully or not
    Done,
}

/// What a worker uses to talk back.
#[derive(Clone)]
pub struct Reporter {
    tx: Sender<Msg>,
    egui: eframe::egui::Context,
    pub cancel: Cancel,
}

impl Reporter {
    pub fn new(tx: Sender<Msg>, egui: eframe::egui::Context, cancel: Cancel) -> Reporter {
        Reporter { tx, egui, cancel }
    }

    pub fn send(&self, msg: Msg) {
        let _ = self.tx.send(msg);
        self.egui.request_repaint();
    }

    pub fn log(&self, text: impl Into<String>) {
        self.send(Msg::Log(text.into()));
    }

    pub fn progress(&self, fraction: f64, status: Option<String>) {
        self.send(Msg::Progress { fraction, status });
    }

    /// For `copy` and `backup`, which report as they go.
    pub fn copy_progress(&self) -> impl FnMut(&Progress) + use<> {
        let me = self.clone();
        move |p: &Progress| me.progress(p.fraction(), Some(format!("{} ({})", p.phase, p.summary())))
    }
}

/// Runs work on its own thread. A panic in it becomes an error message instead of a frozen window.
pub fn spawn(reporter: &Reporter, work: impl FnOnce(&Reporter) + Send + 'static) {
    let reporter = reporter.clone();
    std::thread::spawn(move || {
        if let Err(panic) = catch_unwind(AssertUnwindSafe(|| work(&reporter))) {
            let what = panic
                .downcast_ref::<&str>()
                .map(|s| s.to_string())
                .or_else(|| panic.downcast_ref::<String>().cloned())
                .unwrap_or_else(|| "something unexpected".into());
            reporter.send(Msg::Error(format!("freeXplorer-rs hit a bug: {what}")));
        }
        reporter.send(Msg::Done);
    });
}

fn describe(err: impl std::fmt::Display) -> String {
    err.to_string()
}

pub fn open(source: &SourceRow, writable: bool) -> Result<Device, String> {
    match source.kind {
        SourceKind::Disk => {
            let disk = source.disk.as_ref().ok_or("that disk is gone")?;
            fx_platform::open_disk_asking(disk, writable).map_err(describe)
        }
        SourceKind::Image => {
            let path = source.image.as_ref().ok_or("that file is gone")?;
            Ok(Arc::new(FileDevice::open(path, writable).map_err(describe)?))
        }
        SourceKind::Usb => {
            let folder = source.usb.as_ref().ok_or("that folder is gone")?;
            Ok(Arc::new(UsbDataDevice::open(folder, writable).map_err(describe)?))
        }
    }
}

/// What a changes file remembers of the drive it was made on.
fn identity_of(source: &SourceRow, base: &Device) -> Result<DriveIdentity, String> {
    Ok(match source.kind {
        SourceKind::Disk => source.disk.as_ref().ok_or("that disk is gone")?.drive_identity(),
        SourceKind::Image => fx_platform::image_drive_identity(
            source.image.as_ref().ok_or("that image is gone")?,
            base.len(),
            base.sector_size(),
        ),
        SourceKind::Usb => {
            fx_platform::usb_drive_identity(source.usb.as_ref().ok_or("that folder is gone")?, base.len())
        }
    })
}

/// Like `open`, but with the changes file on top when there is one. The drive underneath is only
/// ever read then, even when `writable` is true, which is the whole point of try-out mode.
pub fn open_with_changes(
    r: &Reporter,
    source: &SourceRow,
    writable: bool,
    changes: Option<&Path>,
) -> Result<Device, String> {
    let Some(path) = changes else {
        return open(source, writable);
    };
    if !writable && !path.exists() {
        return Err(format!(
            "{} doesn't exist yet. Mount once with \"Allow writing\" ticked to make it.",
            path.display()
        ));
    }
    if let Some(image) = &source.image
        && let (Ok(a), Ok(b)) = (std::fs::canonicalize(image), std::fs::canonicalize(path))
        && a == b
    {
        return Err("The changes file can't be the backup file itself, give it another name.".into());
    }
    let base = open(source, false)?;
    let identity = identity_of(source, &base)?;
    let overlay = if writable {
        OverlayDevice::open_with_drive(base, path, &identity)
    } else {
        OverlayDevice::open_read_only_with_drive(base, path, &identity)
    }
    .map_err(|e| format!("Can't use {} for the changes: {e}", path.display()))?;
    // the same drive on another port, a copy of it or an image that was moved: it fits, and it
    // is worth knowing before something is changed in it
    if overlay.connected_differently()
        && let Some(made_for) = overlay.made_for()
    {
        r.log(format!(
            "{} was made for {made_for}. This is {}, and what is stored on it matches, so the changes are used.",
            path.file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default(),
            overlay.connected_as()
        ));
    }
    Ok(Arc::new(overlay))
}

// ---- looking ----

pub fn list_disks(r: &Reporter) {
    r.progress(0.0, Some("Looking for drives...".into()));
    fx_platform::forget_opened_disks();
    let disks = fx_platform::list_disks();
    r.log(if disks.is_empty() {
        "No physical disks found.".to_string()
    } else {
        format!("Found {} disk{}.", disks.len(), if disks.len() == 1 { "" } else { "s" })
    });
    r.send(Msg::Disks(disks));
}

pub fn read_source(r: &Reporter, source: SourceRow) {
    r.progress(0.0, Some(format!("Reading {}...", source.title)));
    let result = (|| -> Result<Loaded, String> {
        let device = open(&source, false)?;
        let scan = scanner::scan(device.as_ref()).map_err(describe)?;
        let partitions = scan
            .partitions
            .iter()
            .map(|p| describe_partition(&device, p))
            .collect::<Vec<_>>();
        Ok(Loaded { scan, partitions })
    })();
    if let Ok(loaded) = &result {
        let usable = loaded.partitions.iter().filter(|p| p.can_mount()).count();
        // "you can format it" is no advice for a USB drive, that isn't formatted here
        let summary = if source.kind == SourceKind::Usb && loaded.scan.kind == DriveKind::Unknown {
            format!(
                "{}: no Xbox 360 partition is where a console puts one on a USB drive. \"info --find-volumes\" in the command line tool shows where its volumes are.",
                source.title
            )
        } else {
            drive_summary(&source.title, &loaded.scan, usable)
        };
        r.send(Msg::Status(summary.clone()));
        r.log(summary);
    }
    r.send(Msg::Loaded {
        key: source.key.clone(),
        result,
    });
}

fn describe_partition(device: &Device, p: &DetectedPartition) -> PartRow {
    let mut format = String::new();
    if p.can_mount() {
        match scanner::open_partition(device, p, false).map(|v| {
            let kind = if v.flavor() == fatx::Flavor::Xbox360 {
                "XTAF"
            } else {
                "FATX"
            };
            format!(
                "{kind}, {} KB clusters, FAT{}",
                v.cluster_size() / 1024,
                v.geometry().fat_entry_size * 8
            )
        }) {
            Ok(text) => format = text,
            Err(err) => format = format!("Looks damaged: {err}"),
        }
    }
    PartRow {
        detected: p.clone(),
        format,
        mount: None,
    }
}

// ---- mounting ----

pub fn mount_one(r: &Reporter, source: SourceRow, part: DetectedPartition, write: bool, choices: MountChoices) {
    r.progress(0.0, Some(format!("Mounting {}...", part.name())));
    let key = source.key.clone();
    let part_id = part.id().to_string();
    let changes = choices.changes_path();
    let result = (|| -> Result<(fx_mount::Mounted, String), String> {
        if write && choices.mount_options().show_deleted {
            return Err(
                "Deleted files can only be shown on a read-only mount. Untick \"Allow writing when mounting\", or \"Show deleted files\" in Mount options."
                    .into(),
            );
        }
        let device = open_with_changes(r, &source, write, changes.as_deref())?;
        let mut volume = scanner::open_partition(&device, &part, write).map_err(describe)?;
        volume.set_shorten_names(choices.cut_names);
        if write {
            let report = volume.check(false, |_| {}).map_err(describe)?;
            if report.errors() > 0 {
                return Err(format!(
                    "Refusing to mount {} read/write: fsck found {} structural error(s). Mount it read-only and copy your data off first.",
                    part.name(),
                    report.errors()
                ));
            }
        }
        volume.scan_free_space(|_| {}).map_err(describe)?;
        let label = volume
            .label()
            .map_err(describe)?
            .filter(|l| !l.is_empty())
            .unwrap_or_else(|| part.name().to_string());
        let mut usage = format!(
            "{} used of {}",
            size::format(volume.total_bytes() - volume.free_bytes()),
            size::format(volume.total_bytes())
        );
        if let Some(path) = &changes {
            usage += &format!(", changes go to {} and the drive isn't touched", path.display());
        }
        if choices.cut_names {
            usage += ", long names are shortened";
        }
        let folder = choices.mount_folder();
        let mounted =
            fx_mount::mount_with(volume, &label, folder.as_deref(), &choices.mount_options()).map_err(describe)?;
        if let Some((count, notes)) = mounted.deleted() {
            usage += &format!(", {count} deleted file(s) and folder(s) shown");
            for note in notes {
                r.log(note.clone());
            }
        }
        Ok((mounted, usage))
    })();
    r.send(Msg::Mounted { key, part_id, result });
}

pub fn unmount(r: &Reporter, entries: Vec<(String, String, fx_mount::Mounted)>) {
    for (key, part_id, mounted) in entries {
        let point = mounted.mount_point().to_string();
        r.progress(0.0, Some(format!("Unmounting {point}...")));
        let result = mounted.unmount().map_err(describe);
        if result.is_ok() {
            r.send(Msg::Status(format!("Unmounted {point}")));
            r.log(format!("Unmounted {point}"));
        }
        r.send(Msg::Unmounted { key, part_id, result });
    }
}

// ---- the label ----

/// Reads the label the partition has now, for the window that changes it.
pub fn prepare_label(r: &Reporter, source: SourceRow, part: DetectedPartition, changes: Option<PathBuf>) {
    r.progress(0.0, Some(format!("Reading the label of {}...", part.name())));
    let result = (|| -> Result<LabelInfo, String> {
        // with try-out mode on but no changes file yet, the drive's own label is the current one
        let existing = changes.as_deref().filter(|p| p.exists());
        let device = open_with_changes(r, &source, false, existing)?;
        let mut volume = scanner::open_partition(&device, &part, false).map_err(describe)?;
        let current = volume.label().map_err(describe)?.filter(|l| !l.is_empty());
        Ok(LabelInfo {
            key: source.key.clone(),
            part_id: part.id().to_string(),
            part_name: part.name().to_string(),
            current,
            changes_file: changes.clone(),
            is_image_file: source.kind == SourceKind::Image,
        })
    })();
    match result {
        Ok(info) => {
            r.send(Msg::Status("Ready.".into()));
            r.send(Msg::OpenLabel(info));
        }
        Err(err) => r.send(Msg::Error(err)),
    }
}

/// Writes the new label, into the changes file when there is one and into the drive otherwise.
/// An empty label removes it.
pub fn set_label(r: &Reporter, source: SourceRow, part: DetectedPartition, label: String, changes: Option<PathBuf>) {
    r.progress(0.0, Some(format!("Changing the label of {}...", part.name())));
    let result = (|| -> Result<(), String> {
        let device = open_with_changes(r, &source, true, changes.as_deref())?;
        let mut volume = scanner::open_partition(&device, &part, true).map_err(describe)?;
        let report = volume.check(false, |_| {}).map_err(describe)?;
        if report.errors() > 0 {
            return Err(format!(
                "Refusing to change the label of {}: fsck found {} structural error(s).",
                part.name(),
                report.errors()
            ));
        }
        let named = volume.set_label(&label);
        volume.finish_writes(named).map_err(describe)?;
        drop(volume);
        device.flush().map_err(describe)
    })();
    match result {
        Ok(()) => {
            let words = if label.is_empty() {
                format!("Removed the label of {}.", part.name())
            } else {
                format!("The label of {} is now \"{label}\".", part.name())
            };
            let words = match &changes {
                Some(path) => format!("{words} It was kept in {}, the drive isn't touched.", path.display()),
                None => words,
            };
            r.send(Msg::Status(words.clone()));
            r.log(words);
        }
        Err(err) => r.send(Msg::Error(err)),
    }
}

// ---- deleted files ----

/// Looks for what was deleted on a partition, for the window that recovers it. Only reads.
pub fn prepare_recover(r: &Reporter, source: SourceRow, part: DetectedPartition, changes: Option<PathBuf>) {
    r.progress(0.0, Some(format!("Looking for deleted files on {}...", part.name())));
    let result = (|| -> Result<RecoverInfo, String> {
        // with try-out mode on but no changes file yet, the drive is what there is to look at
        let existing = changes.as_deref().filter(|p| p.exists());
        let device = open_with_changes(r, &source, false, existing)?;
        let mut volume = scanner::open_partition(&device, &part, false).map_err(describe)?;
        let found = volume.find_deleted(fatx::FindOptions::default()).map_err(describe)?;
        Ok(RecoverInfo {
            key: source.key.clone(),
            part_id: part.id().to_string(),
            part_name: part.name().to_string(),
            found: Arc::new(found),
            changes_file: changes.clone(),
            is_image_file: source.kind == SourceKind::Image,
        })
    })();
    match result {
        Ok(info) if info.found.entries.is_empty() => {
            let mut text = format!("No deleted files were found on {}.", info.part_name);
            for note in &info.found.notes {
                text.push_str(&format!("\n\n{note}"));
            }
            r.send(Msg::Text {
                title: "Deleted files".into(),
                text,
            });
        }
        Ok(info) => r.send(Msg::OpenRecover(info)),
        Err(err) => r.send(Msg::Error(err)),
    }
}

/// Copies what is ticked into a folder of this computer. The drive is only read.
pub fn extract_deleted(r: &Reporter, source: SourceRow, part: DetectedPartition, form: RecoverForm, folder: PathBuf) {
    r.progress(0.0, Some(format!("Copying deleted files from {}...", part.name())));
    let _awake = KeepAwake::new("Copying deleted files");
    let result = (|| -> Result<String, String> {
        let existing = form.info.changes_file.as_deref().filter(|p| p.exists());
        let device = open_with_changes(r, &source, false, existing)?;
        let volume = scanner::open_partition(&device, &part, false).map_err(describe)?;
        let found = &form.info.found;
        let entries: Vec<_> = form.chosen_numbers().into_iter().map(|i| &found.entries[i]).collect();
        let total = entries.len().max(1) as f64;
        let mut done = 0.0;
        let out = fx_core::extract::deleted(&volume, &found.notes, &entries, &folder, &r.cancel, |step| {
            done += 1.0;
            if let fx_core::extract::Step::Failed { entry, error } = &step {
                r.log(format!("Couldn't copy {}: {error}", entry.path));
            }
            r.progress(done / total, None);
        })
        .map_err(describe)?;
        Ok(format!(
            "{} file(s) copied to {} ({}), {} failed.\n\nHow much each one can be trusted is listed in {}.",
            out.files,
            folder.display(),
            size::format(out.bytes),
            out.failed,
            out.report.display()
        ))
    })();
    match result {
        Ok(text) => {
            r.log(text.clone());
            r.send(Msg::Text {
                title: "Copied".into(),
                text,
            });
        }
        Err(err) => r.send(Msg::Error(err)),
    }
}

/// Puts what is ticked back where it was, on the drive or in the changes file.
pub fn put_back(r: &Reporter, source: SourceRow, part: DetectedPartition, form: RecoverForm) {
    r.progress(0.0, Some(format!("Putting files back on {}...", part.name())));
    let _awake = KeepAwake::new("Putting deleted files back");
    let changes = form.info.changes_file.clone();
    let result = (|| -> Result<(String, usize), String> {
        let device = open_with_changes(r, &source, true, changes.as_deref())?;
        let mut volume = scanner::open_partition(&device, &part, true).map_err(describe)?;
        volume.scan_free_space(|_| {}).map_err(describe)?;
        let options = fatx::RestoreOptions {
            uncertain: form.uncertain,
        };
        // it refuses a volume that has errors, before anything is written
        let done = volume.restore_deleted(&form.info.found, &form.chosen_numbers(), options, |done, total| {
            r.progress(done as f64 / total.max(1) as f64, None);
        });
        let done = volume.finish_writes(done).map_err(describe)?;
        let report = volume.check(false, |_| {}).map_err(describe)?;
        drop(volume);
        device.flush().map_err(describe)?;

        let mut text = format!("{} put back, {} left as they were.\n", done.restored(), done.skipped());
        for item in &done.items {
            match &item.skipped {
                None => text.push_str(&format!("\nPut back: {}", item.path)),
                Some(why) => text.push_str(&format!("\nLeft: {} ({why})", item.path)),
            }
            if let Some(note) = &item.note {
                text.push_str(&format!("\n    {note}"));
            }
        }
        if report.errors() > 0 {
            text.push_str(&format!(
                "\n\nThe check afterwards found {} error(s). Run Check before writing anything else.",
                report.errors()
            ));
        } else {
            text.push_str("\n\nThe volume checks without errors.");
        }
        if let Some(path) = &changes {
            text.push_str(&format!(
                "\nIt was kept in {}, the drive isn't touched.",
                path.display()
            ));
        }
        Ok((text, done.restored()))
    })();
    match result {
        Ok((text, restored)) => {
            r.log(text.clone());
            r.send(Msg::Text {
                title: "Put back".into(),
                text,
            });
            if restored > 0 {
                r.send(Msg::Reload(source.key));
            }
        }
        Err(err) => r.send(Msg::Error(err)),
    }
}

// ---- the file explorer ----

/// Everything a job of the explorer needs to open the folder it is about.
pub struct Where {
    pub source: SourceRow,
    pub part: DetectedPartition,
    /// Try-out mode: what is written goes to this file.
    pub changes: Option<PathBuf>,
    pub path: String,
}

fn folder_of(volume: &mut FatxVolume, path: &str) -> Result<NodeId, Failure> {
    match volume.find(path)? {
        Some(id) if volume.info(id).is_directory => Ok(id),
        _ => Err(Failure::Said(format!("The folder {path} isn't there any more."))),
    }
}

/// What is in a folder, the folders first and each lot by name.
fn rows_of(volume: &mut FatxVolume, path: &str) -> Result<Vec<ExplorerRow>, Failure> {
    let folder = folder_of(volume, path)?;
    let mut rows: Vec<ExplorerRow> = volume
        .children(folder)?
        .into_iter()
        .map(|info| ExplorerRow {
            name: info.name,
            is_directory: info.is_directory,
            size: info.size,
            modified: info.modified.to_string().replace('T', " ").chars().take(16).collect(),
        })
        .collect();
    rows.sort_by_key(|r| (!r.is_directory, r.name.to_lowercase()));
    Ok(rows)
}

/// Reads a folder without writing anything, through the changes file if there is one by now.
fn listing(r: &Reporter, at: &Where) -> Result<Listing, Failure> {
    let existing = at.changes.as_deref().filter(|p| p.exists());
    let device = open_with_changes(r, &at.source, false, existing)?;
    let mut volume = scanner::open_partition(&device, &at.part, false)?;
    Ok(Listing {
        path: at.path.clone(),
        rows: rows_of(&mut volume, &at.path)?,
    })
}

fn send_listing(r: &Reporter, at: &Where) {
    let result = match listing(r, at) {
        Ok(listing) => Ok(listing),
        Err(Failure::Stopped) => Err("Stopped reading the folder.".into()),
        Err(Failure::Said(err)) => Err(err),
    };
    r.send(Msg::Explored {
        key: at.source.key.clone(),
        part_id: at.part.id().to_string(),
        result,
    });
}

pub fn explore(r: &Reporter, at: Where) {
    r.progress(0.0, Some(format!("Reading {}...", at.path)));
    send_listing(r, &at);
    r.send(Msg::Status(format!("Showing {} of {}.", at.path, at.part.name())));
}

/// The window's side of a copy: the progress bar, and what was left out.
struct Watch<'a> {
    r: &'a Reporter,
    doing: &'static str,
    done: u64,
    total: u64,
    shown: u64,
    problems: Vec<String>,
}

impl<'a> Watch<'a> {
    fn new(r: &'a Reporter, doing: &'static str, total: u64) -> Watch<'a> {
        Watch {
            r,
            doing,
            done: 0,
            total,
            shown: 0,
            problems: Vec::new(),
        }
    }
}

impl Observer for Watch<'_> {
    fn note(&mut self, message: String) {
        // every file that goes through would drown the log, a name that was changed matters
        if message.contains("stored as") {
            self.r.log(message.trim().to_string());
        }
    }

    fn failed(&mut self, problem: Problem) {
        let hint = if problem.exists {
            " (tick \"Replace existing\" to write over it)"
        } else {
            ""
        };
        let message = format!("{}{hint}", problem.message);
        self.r.log(message.clone());
        self.problems.push(message);
    }

    fn advanced(&mut self, bytes: u64) {
        self.done += bytes;
        if self.done - self.shown >= self.total / 200 || self.done >= self.total {
            self.shown = self.done;
            self.r.progress(
                self.done as f64 / self.total.max(1) as f64,
                Some(format!(
                    "{}: {} of {}",
                    self.doing,
                    size::format(self.done),
                    size::format(self.total)
                )),
            );
        }
    }
}

/// How much is in the files under `node`, going into each folder once.
fn volume_bytes(volume: &mut FatxVolume, node: NodeId, seen: &mut HashSet<u32>) -> Result<u64, Failure> {
    let info = volume.info(node);
    if !info.is_directory {
        return Ok(info.size);
    }
    if info.first_cluster != 0 && !seen.insert(info.first_cluster) {
        return Ok(0);
    }
    let mut total = 0;
    for child in volume.children(node)? {
        total += volume_bytes(volume, child.id, seen)?;
    }
    Ok(total)
}

fn local_bytes(path: &Path) -> u64 {
    match std::fs::symlink_metadata(path) {
        Ok(data) if data.is_dir() => std::fs::read_dir(path)
            .map(|entries| entries.flatten().map(|e| local_bytes(&e.path())).sum())
            .unwrap_or(0),
        Ok(data) if data.is_file() => data.len(),
        _ => 0,
    }
}

/// Says how a job of the explorer went: the status line, and a window when there is more to read.
fn report(r: &Reporter, title: &str, summary: String, problems: &[String], always_show: bool) {
    r.send(Msg::Status(summary.lines().next().unwrap_or_default().to_string()));
    r.log(summary.clone());
    if problems.is_empty() && !always_show {
        return;
    }
    let mut text = summary;
    if !problems.is_empty() {
        text.push_str(&format!("\n\n{} left out:\n", problems.len()));
        for problem in problems.iter().take(100) {
            text.push_str(&format!("{problem}\n"));
        }
        if problems.len() > 100 {
            text.push_str("The rest are in the log.");
        }
    }
    r.send(Msg::Text {
        title: title.into(),
        text,
    });
}

/// A name in `folder` for the list of what couldn't be read that nothing has yet.
fn free_manifest(folder: &Path) -> PathBuf {
    let mut path = bad_read_manifest_path(&folder.join("unreadable"));
    let mut n = 2;
    while path.exists() {
        path = bad_read_manifest_path(&folder.join(format!("unreadable ({n})")));
        n += 1;
    }
    path
}

/// Copies what is ticked to a folder of this computer. The drive is only read. With `tolerate`,
/// what the drive can't read comes out as zeros and is listed in a file in that folder.
pub fn explorer_copy_out(r: &Reporter, at: Where, paths: Vec<String>, folder: PathBuf, replace: bool, tolerate: bool) {
    r.progress(0.0, Some("Copying to the computer...".into()));
    let _awake = KeepAwake::new("Copying files from a drive");
    let result = (|| -> Result<(String, Vec<String>, bool), Failure> {
        let existing = at.changes.as_deref().filter(|p| p.exists());
        let device = open_with_changes(r, &at.source, false, existing)?;
        let mut volume = scanner::open_partition(&device, &at.part, false)?;
        let mut nodes = Vec::new();
        let (mut total, mut seen) = (0, HashSet::new());
        for path in &paths {
            let node = volume
                .find(path)?
                .ok_or_else(|| Failure::Said(format!("{path} isn't there any more.")))?;
            total += volume_bytes(&mut volume, node, &mut seen)?;
            nodes.push(node);
        }
        let mut watch = Watch::new(r, "Copying to the computer", total);
        let mut issues = ReadIssues::new(if tolerate { MAX_UNREADABLE_RUN } else { 0 });
        let mut copy = Transfer::new(&mut watch, r.cancel.clone());
        let mut outcome = Ok(());
        for node in nodes {
            let name = fx_core::transfer::local_name(&volume.info(node).name);
            outcome = copy.copy_out(&mut volume, node, &folder.join(name), replace, tolerate, &mut issues);
            if outcome.is_err() {
                break;
            }
        }
        let (files, bytes) = (copy.files, copy.bytes);
        let mut summary = format!(
            "{files} file(s) copied to {} ({}).",
            folder.display(),
            size::format(bytes)
        );
        // the list is written even when the copy stopped, it says what is wrong with what is there
        if !issues.list.is_empty() {
            let manifest = free_manifest(&folder);
            write_read_manifest(&manifest, &issues.list)?;
            summary.push_str(&format!(
                "\n\nWARNING: {} part(s) couldn't be read and are zeros in the copy. They are listed in {}.",
                issues.list.len(),
                manifest.display()
            ));
            r.log(format!("Unreadable parts are listed in {}.", manifest.display()));
        }
        let incomplete = !issues.list.is_empty();
        outcome?;
        Ok((summary, watch.problems, incomplete))
    })();
    match result {
        Ok((summary, problems, incomplete)) => report(r, "Copied to the computer", summary, &problems, incomplete),
        Err(Failure::Stopped) => r.send(Msg::Status(
            "Stopped. The files copied before are in the folder.".into(),
        )),
        Err(Failure::Said(err)) => r.send(Msg::Error(err)),
    }
}

/// Opens the partition for writing, behind the same check the command line makes: nothing is
/// written to a volume that has errors.
fn open_for_writing(r: &Reporter, at: &Where) -> Result<(Device, FatxVolume), Failure> {
    let device = open_with_changes(r, &at.source, true, at.changes.as_deref())?;
    let mut volume = scanner::open_partition(&device, &at.part, true)?;
    r.progress(0.0, Some("Checking the volume before writing...".into()));
    volume.scan_free_space(|_| {})?;
    let errors = volume.check(false, |_| {})?.errors();
    if errors > 0 {
        return Err(Failure::Said(format!(
            "Nothing was written: the volume has {errors} error(s). Run Check on it first."
        )));
    }
    Ok((device, volume))
}

/// Copies files and folders of this computer into the folder shown.
pub fn explorer_add(r: &Reporter, at: Where, sources: Vec<PathBuf>, replace: bool, verify: bool) {
    r.progress(0.0, Some("Copying to the drive...".into()));
    let _awake = KeepAwake::new("Copying files to a drive");
    let result = (|| -> Result<(String, Vec<String>), Failure> {
        let (device, mut volume) = open_for_writing(r, &at)?;
        let folder = folder_of(&mut volume, &at.path)?;
        let total = sources.iter().map(|s| local_bytes(s)).sum();
        let mut watch = Watch::new(r, "Copying to the drive", total);
        let mut copy = Transfer::new(&mut watch, r.cancel.clone());
        let mut outcome = Ok(());
        for source in &sources {
            let Some(name) = source.file_name().map(|n| n.to_string_lossy().into_owned()) else {
                continue;
            };
            outcome = copy.copy_in(&mut volume, folder, source, &name, replace, verify);
            if outcome.is_err() {
                break;
            }
        }
        let (files, bytes) = (copy.files, copy.bytes);
        // what did go through is kept, whatever stopped the rest
        volume.flush()?;
        drop(volume);
        device.flush().map_err(|e| Failure::Said(e.to_string()))?;
        outcome?;

        let mut summary = format!("{files} file(s) added to {} ({}).", at.path, size::format(bytes));
        if verify {
            let from_drive = device.drop_cache().unwrap_or(false);
            let mut fresh = scanner::open_partition(&device, &at.part, false)?;
            let checked = fresh.check(false, |_| {})?;
            summary.push_str(if from_drive {
                "\nEach one was read back from the drive and checked with SHA-256."
            } else {
                "\nEach one was read back and checked with SHA-256. This system can't be told to forget what it remembers of the drive, so that may have come from memory."
            });
            summary.push_str(&format!(
                "\nChecked the volume afterwards: {} error(s), {} warning(s).",
                checked.errors(),
                checked.warnings()
            ));
            if checked.errors() > 0 {
                summary.push_str("\nRun Check on it before using it.");
            }
        }
        Ok((summary, watch.problems))
    })();
    match result {
        Ok((summary, problems)) => report(r, "Added", summary, &problems, verify),
        Err(Failure::Stopped) => r.send(Msg::Status(
            "Stopped. The files added before stay, the one that was half way was removed.".into(),
        )),
        Err(Failure::Said(err)) => r.send(Msg::Error(err)),
    }
    send_listing(r, &at);
}

/// Deletes what is ticked, folders with everything in them.
pub fn explorer_delete(r: &Reporter, at: Where, paths: Vec<String>) {
    r.progress(0.0, Some("Deleting...".into()));
    let _awake = KeepAwake::new("Deleting files on a drive");
    let result = (|| -> Result<String, Failure> {
        let (device, mut volume) = open_for_writing(r, &at)?;
        let mut count = 0;
        let mut deleting = || -> Result<(), Failure> {
            for (i, path) in paths.iter().enumerate() {
                let node = volume
                    .find(path)?
                    .ok_or_else(|| Failure::Said(format!("{path} isn't there any more.")))?;
                count += transfer::delete_tree(&mut volume, node)?;
                r.progress((i + 1) as f64 / paths.len() as f64, None);
            }
            Ok(())
        };
        let outcome = deleting();
        // what did go is saved, whatever stopped the rest
        volume.flush()?;
        outcome?;
        drop(volume);
        device.flush().map_err(|e| Failure::Said(e.to_string()))?;
        Ok(format!(
            "{count} item(s) deleted from {}. Recover... can look for them as long as nothing has been written over them.",
            at.path
        ))
    })();
    match result {
        Ok(summary) => report(r, "Deleted", summary, &[], false),
        Err(Failure::Stopped) => r.send(Msg::Status("Stopped.".into())),
        Err(Failure::Said(err)) => r.send(Msg::Error(err)),
    }
    send_listing(r, &at);
}

/// Makes a folder in the folder shown.
pub fn explorer_new_folder(r: &Reporter, at: Where, name: String) {
    r.progress(0.0, Some(format!("Making {name}...")));
    let result = (|| -> Result<(), Failure> {
        let (device, mut volume) = open_for_writing(r, &at)?;
        let folder = folder_of(&mut volume, &at.path)?;
        let made = volume.create_directory(folder, &name);
        volume.finish_writes(made)?;
        drop(volume);
        device.flush().map_err(|e| Failure::Said(e.to_string()))
    })();
    finished(r, &at, format!("Made the folder {name} in {}.", at.path), result);
}

/// Gives something in the folder shown another name. Nothing is ever replaced by this.
pub fn explorer_rename(r: &Reporter, at: Where, old: String, new: String) {
    r.progress(0.0, Some(format!("Renaming {old}...")));
    let result = (|| -> Result<(), Failure> {
        let (device, mut volume) = open_for_writing(r, &at)?;
        let folder = folder_of(&mut volume, &at.path)?;
        let node = volume
            .find_child(folder, &old)?
            .ok_or_else(|| Failure::Said(format!("{old} isn't there any more.")))?;
        let renamed = volume.rename(node, folder, &new, false);
        volume.finish_writes(renamed)?;
        drop(volume);
        device.flush().map_err(|e| Failure::Said(e.to_string()))
    })();
    finished(r, &at, format!("Renamed {old} to {new}."), result);
}

/// Moves what was ticked elsewhere into the folder shown. What can't be moved stays where it is
/// and is listed.
pub fn explorer_move(r: &Reporter, at: Where, paths: Vec<String>, replace: bool) {
    r.progress(0.0, Some(format!("Moving to {}...", at.path)));
    let _awake = KeepAwake::new("Moving files on a drive");
    let result = (|| -> Result<(usize, Vec<String>), Failure> {
        let (device, mut volume) = open_for_writing(r, &at)?;
        let folder = folder_of(&mut volume, &at.path)?;
        let (mut moved, mut problems) = (0, Vec::new());
        for (i, path) in paths.iter().enumerate() {
            match volume.find(path)? {
                Some(node) => {
                    let name = volume.info(node).name;
                    match volume.rename(node, folder, &name, replace) {
                        Ok(()) => moved += 1,
                        Err(err) => problems.push(format!("{path}: {err}")),
                    }
                }
                None => problems.push(format!("{path}: isn't there any more")),
            }
            r.progress((i + 1) as f64 / paths.len() as f64, None);
        }
        volume.flush()?;
        drop(volume);
        device.flush().map_err(|e| Failure::Said(e.to_string()))?;
        Ok((moved, problems))
    })();
    match result {
        Ok((moved, problems)) => report(
            r,
            "Moved",
            format!("{moved} item(s) moved to {}.", at.path),
            &problems,
            false,
        ),
        Err(Failure::Stopped) => r.send(Msg::Status("Stopped.".into())),
        Err(Failure::Said(err)) => r.send(Msg::Error(err)),
    }
    send_listing(r, &at);
}

/// The end of a small change in the explorer: say it, or why not, and read the folder again.
fn finished(r: &Reporter, at: &Where, done: String, result: Result<(), Failure>) {
    match result {
        Ok(()) => report(r, "Done", done, &[], false),
        Err(Failure::Stopped) => r.send(Msg::Status("Stopped.".into())),
        Err(Failure::Said(err)) => r.send(Msg::Error(err)),
    }
    send_listing(r, at);
}

// ---- repairing ----

/// The answers to the question about one fix.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Answer {
    Yes,
    No,
    /// From here on, yes to what loses nothing and no to the rest, without asking.
    Safe,
    /// No to this and to everything after it.
    Stop,
}

/// Goes through what a check finds wrong, asking about each fix like `fsck --fix` does. Each
/// question is sent to the window and waited for. A window that goes away without answering
/// counts as `Stop`.
pub fn repair(r: &Reporter, source: SourceRow, part: DetectedPartition, changes: Option<PathBuf>) {
    r.progress(0.0, Some(format!("Checking {} before repairing...", part.name())));
    let _awake = KeepAwake::new("Repairing a volume");
    let result = (|| -> Result<String, Failure> {
        let device = open_with_changes(r, &source, true, changes.as_deref())?;
        let mut volume = scanner::open_partition(&device, &part, true)?;
        volume.scan_free_space(|_| {})?;
        let mut from_here_on = None;
        let repairs = volume.repair(
            |proposal| {
                let answer = from_here_on.unwrap_or_else(|| {
                    let (reply, answer) = std::sync::mpsc::channel();
                    r.send(Msg::Ask {
                        proposal: Box::new(proposal.clone()),
                        reply,
                    });
                    answer.recv().unwrap_or(Answer::Stop)
                });
                match answer {
                    Answer::Yes => true,
                    Answer::No => false,
                    Answer::Safe => {
                        from_here_on = Some(Answer::Safe);
                        // the other ways out of a problem are only taken when asked for
                        proposal.safe && !proposal.alternative
                    }
                    Answer::Stop => {
                        from_here_on = Some(Answer::Stop);
                        false
                    }
                }
            },
            |status| r.progress(0.5, Some(status.to_string())),
        );
        let repairs = volume.finish_writes(repairs)?;
        drop(volume);
        device.flush().map_err(|e| Failure::Said(e.to_string()))?;
        let mut text = repair_summary(&repairs);
        if let Some(path) = &changes {
            text = format!(
                "Try-out mode: the repairs are in {} and the drive isn't touched.\n\n{text}",
                path.display()
            );
        }
        Ok(text)
    })();
    match result {
        Ok(text) => {
            r.send(Msg::Status(format!("Finished repairing {}.", part.name())));
            r.log(format!("Repaired {}.", part.name()));
            r.send(Msg::Text {
                title: format!("Repair of {}", part.name()),
                text,
            });
            r.send(Msg::Reload(source.key));
        }
        Err(Failure::Stopped) => r.send(Msg::Status("Stopped.".into())),
        Err(Failure::Said(err)) => r.send(Msg::Error(err)),
    }
}

/// What a repair did, in the words the command line uses.
fn repair_summary(repairs: &Repairs) -> String {
    let mut text = if repairs.fixed == 0 && repairs.declined == 0 && repairs.notes.is_empty() {
        "Nothing was found that can be repaired.\n".to_string()
    } else {
        format!(
            "Problems put right: {}. Left as they were: {}.\n",
            repairs.fixed, repairs.declined
        )
    };
    if let Some(folder) = &repairs.moved_to
        && repairs.moved_files > 0
    {
        text += &format!(
            "Leaked clusters moved: {}, as {} file(s) in {folder}.\n",
            repairs.moved_clusters, repairs.moved_files
        );
    }
    if !repairs.taken_out.is_empty() {
        text += "Folders that couldn't be read and were taken out:\n";
        for taken in &repairs.taken_out {
            text += &format!("  {}\n", taken.path);
        }
        if let Some(note) = &repairs.note {
            text += &format!("What they held is in files next to a note that says which was which: {note}\n");
        }
    }
    if repairs.freed_clusters > 0 {
        text += &format!("Clusters released: {}.\n", repairs.freed_clusters);
    }
    for note in &repairs.notes {
        text += &format!("Note: {note}\n");
    }
    let after = &repairs.after;
    text += &format!(
        "\nChecked again: {} error(s), {} warning(s).\n",
        after.errors(),
        after.warnings()
    );
    if after.errors() > 0 {
        text += "The volume still has damage. Copy your files off before doing anything else to it.\n";
    }
    text
}

// ---- checking and formatting ----

pub fn check(r: &Reporter, source: SourceRow, part: DetectedPartition, changes: Option<PathBuf>) {
    r.progress(0.0, Some(format!("Checking {}...", part.name())));
    // in try-out mode, what is checked includes the changes made so far, if there are any
    let changes = changes.filter(|p| p.exists());
    // a mounted volume is being modified through its own copy of the directory tree, so check it read-only
    let result = (|| -> Result<(String, bool), String> {
        let device = open_with_changes(r, &source, false, changes.as_deref())?;
        let mut volume = scanner::open_partition(&device, &part, false).map_err(describe)?;
        let report = volume.check(false, |_| {}).map_err(describe)?;
        let mut text = report.to_text(part.name());
        if let Some(path) = &changes {
            text = format!("This includes the changes kept in {}.\n\n{text}", path.display());
        }
        Ok((text, !part.read_only() && report.errors() + report.warnings() > 0))
    })();
    match result {
        Ok((text, repairable)) => {
            r.send(Msg::Checked {
                key: source.key.clone(),
                part_id: part.id().to_string(),
                title: format!("Check of {}", part.name()),
                text,
                repairable,
            });
            r.send(Msg::Status(format!("Checked {}.", part.name())));
            r.log(format!("Checked {}.", part.name()));
        }
        Err(err) => r.send(Msg::Error(err)),
    }
}

pub fn format(r: &Reporter, source: SourceRow, request: FormatRequest) {
    r.progress(0.0, Some(format!("Formatting {}...", source.title)));
    let _awake = KeepAwake::new("Formatting a drive");
    let result = (|| -> Result<(), String> {
        let device = open(&source, true)?;
        let progress = |p: f64| r.progress(p, None);
        if request.whole_image {
            let length = device.len() / 512 * 512;
            let options = FormatOptions {
                sectors_per_cluster: request.content_sectors_per_cluster,
                label: request.label.clone(),
                ..FormatOptions::default()
            };
            fatx::format(&device, 0, length, &options, progress).map_err(describe)?;
        } else {
            let options = HddFormatOptions {
                content_sectors_per_cluster: request.content_sectors_per_cluster,
                content_label: request.label.clone(),
                compat_flavor: request.compat_flavor,
            };
            formatter::format(&device, &request.partition_ids, &options, |_, p| progress(p)).map_err(describe)?;
        }
        device.flush().map_err(describe)
    })();
    match result {
        Ok(()) => {
            r.log(format!("Formatted {}.", source.title));
            r.send(Msg::Reload(source.key));
        }
        Err(err) => r.send(Msg::Error(err)),
    }
}

// ---- backups ----

pub fn backup(r: &Reporter, source: SourceRow, disk: DiskInfo, request: BackupRequest) {
    r.progress(0.0, Some(format!("Backing up {}...", source.title)));
    let _awake = KeepAwake::new("Backing up a drive");
    let result = (|| -> Result<backup::BackupResult, Error> {
        let device = fx_platform::open_disk_asking(&disk, false)?;
        backup::create(
            device.as_ref(),
            &request.path,
            &BackupOptions {
                verify: request.verify,
                sparse: true,
                tolerate_read_errors: request.tolerate_read_errors,
                ..BackupOptions::default()
            },
            &mut r.copy_progress(),
            &r.cancel,
        )
    })();
    match result {
        Ok(done) => {
            r.send(Msg::Status(format!("Backup of {} is done.", source.title)));
            r.log(format!("Backed up {} to {}.", disk.display(), done.path.display()));
            if done.verified && !done.read_back_uncached {
                r.log(CACHE_NOTE);
            }
            if done.unreadable_ranges > 0 {
                r.log(format!(
                    "{} of the drive couldn't be read ({} place{}) and was saved as zeros.",
                    size::format(done.unreadable_bytes),
                    done.unreadable_ranges,
                    if done.unreadable_ranges == 1 { "" } else { "s" }
                ));
            }
            r.send(Msg::Text {
                title: "Backup finished".into(),
                text: backup_summary(&disk, &done),
            });
        }
        Err(Error::Cancelled) => {
            r.send(Msg::Status("Backup stopped.".into()));
            r.log(format!(
                "Backup of {} stopped, the partly written file was deleted.",
                source.title
            ));
        }
        Err(err) => r.send(Msg::Error(err.to_string())),
    }
}

fn backup_summary(disk: &DiskInfo, result: &backup::BackupResult) -> String {
    let sums = backup::checksum_path(&result.path);
    let sums_name = sums
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let unreadable = if result.unreadable_ranges > 0 {
        let report = backup::bad_sectors_path(&result.path);
        let report_name = report
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        format!(
            "\nIncomplete: {} of the drive ({} place{}) couldn't be read and was saved as zeros. {report_name} beside the backup lists where. Restore asks you to confirm before it writes an incomplete backup to a drive.\n",
            size::format(result.unreadable_bytes),
            result.unreadable_ranges,
            if result.unreadable_ranges == 1 { "" } else { "s" }
        )
    } else {
        String::new()
    };
    format!(
        "{}\n\nDrive: {}\nSize: {}, taking {} on disk (the empty parts of the drive aren't stored)\n{}\nSHA-256: {}\n{unreadable}\nA small file called {sums_name} was saved beside it. Keep the two together: Restore uses it to spot a damaged backup before anything is written to a drive.\n",
        result.path.display(),
        disk.display(),
        size::format(result.length),
        size::format(result.size_on_disk),
        if result.verified {
            "Checked: the file was read back and matches the drive."
        } else {
            "Checked: no, the file wasn't read back."
        },
        result.sha256
    )
}

/// Reads what the restore window needs to know about the drives it could write to.
pub fn prepare_restore(r: &Reporter, backup: Option<PathBuf>, in_use: std::collections::HashSet<String>) {
    r.progress(0.0, Some("Looking at the drives...".into()));
    let disks = fx_platform::list_disks();
    let mut sectors: HashMap<String, SecuritySector> = HashMap::new();
    // A drive that won't be read just has no answer.
    for disk in disks.iter().filter(|d| !d.is_system && !d.has_volumes) {
        if let Ok(device) = fx_platform::open_disk_quietly(disk)
            && let Ok(Some(sector)) = security::read(device.as_ref())
        {
            sectors.insert(disk.id.clone(), sector);
        }
    }
    r.send(Msg::Status("Ready.".into()));
    r.send(Msg::OpenRestore(RestoreInfo {
        disks,
        backup,
        in_use,
        sectors,
    }));
}

pub fn restore(r: &Reporter, request: RestoreRequest, loaded_key: Option<String>) {
    let _ = loaded_key;
    r.progress(0.0, Some(format!("Restoring to {}...", request.target.display())));
    let _awake = KeepAwake::new("Restoring a backup to a drive");
    let wrote = Arc::new(AtomicBool::new(false));
    let flag = Arc::clone(&wrote);
    let result = (|| -> Result<backup::RestoreResult, String> {
        // the drive in the slot could have changed since the window looked at it
        safety::check_write(&request.target, false)?;
        let target = fx_platform::open_disk_asking(&request.target, true).map_err(describe)?;
        if request.keep_header {
            let image = FileDevice::open(&request.backup, false).map_err(describe)?;
            if let Some(problem) = security::keep_problem_for(&image, target.as_ref()).map_err(describe)? {
                return Err(problem);
            }
        }
        // where a volume's files start can depend on how big the drive is
        let image: Device = Arc::new(FileDevice::open(&request.backup, false).map_err(describe)?);
        if request.keep_header || image.len() != target.len() {
            let kept = request.keep_header.then_some(&target);
            if let Some(problem) = scanner::restore_problem(&image, kept, target.len()).map_err(describe)? {
                return Err(problem);
            }
        }
        let options = RestoreOptions {
            verify: request.verify,
            skip_first_bytes: if request.keep_header {
                security::HEADER_LENGTH
            } else {
                0
            },
            allow_incomplete: request.allow_incomplete,
            writing_started: Some(Box::new(move || flag.store(true, Ordering::Relaxed))),
        };
        backup::restore(
            &request.backup,
            target.as_ref(),
            options,
            &mut r.copy_progress(),
            &r.cancel,
        )
        .map_err(|e| match e {
            Error::Cancelled => "\u{0}cancelled".to_string(),
            other => other.to_string(),
        })
    })();

    let target = request.target.display();
    match result {
        Ok(done) => {
            r.send(Msg::Status(format!("{target} now matches the backup.")));
            let name = request
                .backup
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            r.log(format!(
                "Restored {name} to {target}{}{}",
                if done.skipped > 0 {
                    ", keeping the drive's own security sector"
                } else {
                    ""
                },
                if done.verified { ", read back and checked." } else { "." }
            ));
            if done.verified && !done.read_back_uncached {
                r.log(CACHE_NOTE);
            }
            if !done.checksum_file_used {
                r.log("There was no checksum file beside the backup, so the backup itself couldn't be checked for damage.");
            }
        }
        Err(text) if text == "\u{0}cancelled" => {
            r.send(Msg::Status("Restore stopped.".into()));
            if wrote.load(Ordering::Relaxed) {
                r.log(format!(
                    "Restore to {target} stopped part way. The drive holds a partial copy."
                ));
                r.send(Msg::Text {
                    title: "Restore stopped".into(),
                    text: "The drive was only partly written, so it won't work yet. Restore the backup to it again to finish the job.".into(),
                });
            } else {
                r.log(format!("Restore to {target} stopped before anything was written."));
            }
        }
        Err(text) => {
            if wrote.load(Ordering::Relaxed) {
                r.log(format!(
                    "{target} may hold a partial copy now, restore the backup to it again."
                ));
            }
            r.send(Msg::Error(text));
        }
    }
    // whatever happened, what the list knows about that drive is out of date now
    r.send(Msg::Reload("*".into()));
}

// ---- the driver ----

pub fn install_driver(r: &Reporter) {
    r.progress(0.0, Some("Installing the driver...".into()));
    let result = fx_platform::install_driver_package();
    match result {
        Ok(()) => {
            let installed = fx_mount::driver_installed();
            r.send(Msg::DriverInstalled {
                restart_needed: !installed,
            });
        }
        Err(err) => r.send(Msg::Error(err)),
    }
}

/// A short report of what a check found, in plain words.
pub trait ReportText {
    fn to_text(&self, name: &str) -> String;
}

impl ReportText for fx_core::fatx::FsckReport {
    fn to_text(&self, name: &str) -> String {
        let mut text = format!(
            "{name}: {} folders, {} files, {} of data.\n\n",
            self.directories,
            self.files,
            size::format(self.file_bytes)
        );
        if self.issues.is_empty() {
            text += "No problems found.\n";
        } else {
            for issue in &self.issues {
                let severity = match issue.severity {
                    fx_core::fatx::Severity::Info => "Info",
                    fx_core::fatx::Severity::Warning => "Warning",
                    fx_core::fatx::Severity::Error => "Error",
                };
                text += &format!("{severity}: {}\n", issue.message);
            }
            text += "\n";
            text += if self.errors() > 0 {
                "There is real damage. Copy your files somewhere safe before changing anything.\n"
            } else {
                "Nothing is lost, there is just some unused space or a detail that Repair... can put right.\n"
            };
        }
        text
    }
}

/// Said when a check couldn't be made to read from the drive itself.
const CACHE_NOTE: &str = "This system can't be told to forget what it remembers of the drive, so the read back may have come from memory and not from the drive itself.";

// ---- the changes kept in try-out mode ----

/// Shows what the changes kept in try-out mode would do to the drive. Nothing is changed.
pub fn review_changes(r: &Reporter, source: SourceRow, form: ChangesForm) {
    r.progress(0.0, Some(format!("Comparing {} with the drive...", form.file_name())));
    match compare_changes(r, &source, &form) {
        Ok(text) => {
            r.send(Msg::Status(format!(
                "Looked through the changes in {}.",
                form.file_name()
            )));
            r.send(Msg::Text {
                title: format!("Changes kept in {}", form.file_name()),
                text: format!(
                    "{} isn't changed by these. + was added, ~ was changed, - was removed.\n\n{text}",
                    form.target_text()
                ),
            });
        }
        Err(Failure::Stopped) => r.send(Msg::Status(
            "Stopped looking through the changes. Nothing was changed.".into(),
        )),
        Err(Failure::Said(err)) => r.send(Msg::Error(err)),
    }
}

/// Why a job didn't finish: somebody stopped it, or there is something to tell them.
enum Failure {
    Stopped,
    Said(String),
}

impl From<String> for Failure {
    fn from(message: String) -> Failure {
        Failure::Said(message)
    }
}

impl From<fx_core::Error> for Failure {
    fn from(err: fx_core::Error) -> Failure {
        match err {
            fx_core::Error::Cancelled => Failure::Stopped,
            other => Failure::Said(describe(other)),
        }
    }
}

fn partition_called(device: &Device, id: &str) -> Result<DetectedPartition, Failure> {
    let scan = scanner::scan(device.as_ref())?;
    scan.partitions
        .into_iter()
        .find(|p| p.id() == id)
        .ok_or_else(|| Failure::Said(format!("There is no partition \"{id}\" on it any more.")))
}

fn compare_changes(r: &Reporter, source: &SourceRow, form: &ChangesForm) -> Result<String, Failure> {
    let base = open(source, false)?;
    let identity = identity_of(source, &base)?;
    let overlay = changes::open(base.clone(), &form.file, &identity)?;
    let info = changes::Info::of(&overlay).map_err(|e| Failure::Said(format!("The changes file is stale: {e}")))?;
    let blocks = overlay.changed_chunks().into_iter().collect();
    let view: Device = Arc::new(overlay);
    let after_part = partition_called(&view, &form.part_id)?;
    let before_part = partition_called(&base, &form.part_id)?;
    let mut before = scanner::open_partition(&base, &before_part, false)?;
    let mut after = scanner::open_partition(&view, &after_part, false)?;
    let touched = Touched {
        blocks,
        before_starts_at: before_part.offset(),
        after_starts_at: after_part.offset(),
    };
    let mut shown = 0.0;
    let compared = changes::compare(&mut before, &mut after, Some(&touched), &r.cancel, |done, total| {
        let fraction = done as f64 / total.max(1) as f64;
        // a message for every piece of a big drive would be far more than can be drawn
        if fraction - shown >= 0.005 || done == total {
            shown = fraction;
            r.progress(fraction, None);
        }
    })?;

    let found = &compared.changes;
    let mut text = String::new();
    for line in info.lines() {
        text.push_str(&format!("{line}\n"));
    }
    if found.is_empty() {
        text.push_str("No file or folder changes found.\n");
    } else {
        for change in found {
            let mark = match change.kind {
                ChangeKind::Added => "+",
                ChangeKind::Changed => "~",
                ChangeKind::Removed => "-",
            };
            let slash = if change.is_directory { "\\" } else { "" };
            text.push_str(&format!("{mark} {}{slash}\n", change.path));
        }
        text.push_str(&format!("{} changed entries.\n", found.len()));
    }
    text.push_str(&format!(
        "{} blocks in the changes file (about {} touched).",
        info.changed_blocks,
        size::format(info.changed_bytes)
    ));
    if compared.files_skipped > 0 {
        text.push_str(&format!(
            "\n{} file(s) weren't read, as nothing was changed where they are.",
            compared.files_skipped
        ));
    }
    Ok(text)
}

/// Makes a verified backup of the drive, writes the changes to it and checks it, and refuses a
/// changes file that doesn't fit the drive.
pub fn apply_changes(r: &Reporter, source: SourceRow, form: ChangesForm) {
    if !form.can_apply() {
        r.send(Msg::Error(
            "Something is missing before the changes can be applied.".into(),
        ));
        return;
    }
    r.progress(
        0.0,
        Some(format!("Applying {} to {}...", form.file_name(), form.target_text())),
    );
    let _awake = KeepAwake::new("Applying changes to a drive");
    match apply_to_drive(r, &source, &form) {
        Ok(text) => {
            r.send(Msg::Status(format!("Applied {}.", form.file_name())));
            r.log(format!("Applied {} to {}.", form.file_name(), form.target_text()));
            r.send(Msg::Text {
                title: "Changes applied".into(),
                text,
            });
        }
        // stopped while the backup was being made, which is before anything is written
        Err(Failure::Stopped) => {
            r.send(Msg::Status("Stopped. The drive was not written to.".into()));
            r.log("Applying the changes was stopped before anything was written to the drive.");
        }
        Err(Failure::Said(err)) => r.send(Msg::Error(err)),
    }
    // whatever happened, what is on the drive is worth looking at again
    r.send(Msg::Reload(form.key.clone()));
}

fn apply_to_drive(r: &Reporter, source: &SourceRow, form: &ChangesForm) -> Result<String, Failure> {
    let backup_path = std::path::absolute(form.backup.trim()).map_err(|e| Failure::Said(e.to_string()))?;
    changes::check_paths(&form.file, &backup_path)?;
    let target = open(source, true)?;
    let identity = identity_of(source, &target)?;
    let info = match changes::inspect(&target, &form.file, &identity)? {
        Pending::Empty => return Err(Failure::Said("The changes file has nothing in it.".into())),
        Pending::AlreadyApplied(_) => {
            return Ok(
                "Everything in this changes file is on the drive already. There is nothing to apply, and the file can be discarded."
                    .into(),
            );
        }
        Pending::Ready(info) => info,
    };
    changes::check_through(&target, &form.file, &identity)?;

    let place = backup::check_destination(&backup_path, target.len(), fx_platform::destination_info);
    if let Some(problem) = place.problem {
        return Err(Failure::Said(problem));
    }
    let mut text = String::new();
    for line in info.lines() {
        text.push_str(&format!("{line}\n"));
    }
    let request = ApplyRequest {
        changes: &form.file,
        backup: &backup_path,
        identity: &identity,
        target_name: &form.spec,
        sparse: place.sparse,
    };
    let mut progress = r.copy_progress();
    let applied = changes::apply(&target, &request, &r.cancel, |step| {
        match step {
        ApplyStep::Progress(p) => progress(p),
        ApplyStep::BackedUp(saved) => r.log(format!(
            "Backup saved and verified: {} (SHA-256 {})",
            saved.path.display(),
            saved.sha256
        )),
        ApplyStep::Written { bytes } => r.progress(
            1.0,
            Some(format!("{} written, checking the drive...", size::format(bytes))),
        ),
        ApplyStep::CacheKept => text.push_str(
            "This system can't be told to forget what it remembers of the drive, so the check below may have been answered from memory.\n",
        ),
        ApplyStep::Checked {
            partition,
            errors,
            warnings,
        } => text.push_str(&format!("{partition}: {errors} error(s), {warnings} warning(s)\n")),
    }
    })?;
    text.push_str(&format!(
        "\nApplied {} and checked successfully.\nBackup from before: {}\nSHA-256: {}\n\nThe changes file was kept. Discard it when you no longer want it.",
        size::format(applied.bytes),
        applied.backup.display(),
        applied.sha256
    ));
    Ok(text)
}

/// Deletes the changes file. The drive was never touched, so there is nothing else to undo.
pub fn discard_changes(r: &Reporter, form: ChangesForm) {
    r.progress(0.0, Some(format!("Discarding {}...", form.file_name())));
    match changes::discard(&form.file) {
        Ok(()) => {
            r.send(Msg::Status(format!("Discarded {}.", form.file_name())));
            r.log(format!("Discarded the changes in {}.", form.file.display()));
        }
        Err(err) => r.send(Msg::Error(describe(err))),
    }
}

pub fn mark_mounted(partitions: &mut [PartRow], part_id: &str, point: &str, read_only: bool) {
    if let Some(row) = partitions.iter_mut().find(|p| p.id() == part_id) {
        row.mount = Some(MountState {
            point: point.to_string(),
            read_only,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::ChangesStep;

    struct Ran {
        code: i32,
        out: String,
        err: String,
    }

    /// The command line tool, to make the images the tests work on and to look at them.
    fn cli(args: &[&str]) -> Ran {
        let args: Vec<String> = args.iter().map(|a| a.to_string()).collect();
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let mut input = std::io::empty();
        let code = freexplorer_rs::run(
            &args,
            &mut freexplorer_rs::Context {
                out: &mut out,
                err: &mut err,
                input: &mut input,
                cancel: Cancel::new(),
            },
        );
        Ran {
            code,
            out: String::from_utf8_lossy(&out).into_owned(),
            err: String::from_utf8_lossy(&err).into_owned(),
        }
    }

    fn s(path: &Path) -> &str {
        path.to_str().unwrap()
    }

    fn reporter() -> Reporter {
        let (tx, _rx) = std::sync::mpsc::channel();
        Reporter::new(tx, eframe::egui::Context::default(), Cancel::new())
    }

    /// A USB drive opens, is scanned and takes changes in a file like the other kinds of source,
    /// and the files of the stick aren't touched by it.
    #[test]
    fn a_usb_drive_opens_scans_and_keeps_its_changes_in_a_file() {
        let dir = tempfile::tempdir().unwrap();
        let stick = crate::model::fixtures::usb_stick(dir.path());
        let source = SourceRow::from_usb(&stick).unwrap();
        let device = open(&source, false).unwrap();
        let scan = scanner::scan(device.as_ref()).unwrap();
        assert_eq!(scan.kind, DriveKind::UsbDrive);
        assert!(scan.partitions.iter().any(|p| p.id() == "content" && p.can_mount()));
        assert_eq!(device.len(), 580 << 20);

        // written through a changes file, the files of the stick stay as they were
        let changes = dir.path().join("try.fxdiff");
        let at = 0x2000_0000u64 + 0x40_0000;
        let before = {
            let mut bytes = [0u8; 16];
            device.read_at(at, &mut bytes).unwrap();
            bytes
        };
        assert_eq!(before, [0u8; 16]);
        {
            let tryout = open_with_changes(&reporter(), &source, true, Some(&changes)).unwrap();
            tryout.write_at(at, b"written to try out").unwrap();
            tryout.flush().unwrap();
        }
        assert!(changes.exists());
        let mut plain = [0u8; 16];
        open(&source, false).unwrap().read_at(at, &mut plain).unwrap();
        assert_eq!(plain, [0u8; 16], "the stick's own files changed");
        let mut seen = [0u8; 16];
        open_with_changes(&reporter(), &source, false, Some(&changes))
            .unwrap()
            .read_at(at, &mut seen)
            .unwrap();
        assert_eq!(&seen, b"written to try o");
    }

    /// A changes file is made by one of the two programs and read by the other: both have to tell
    /// the same source apart the same way, whichever kind it is and however its path is written.
    #[test]
    fn a_changes_file_goes_from_the_command_line_to_the_window_and_back() {
        let dir = tempfile::tempdir().unwrap();
        let image = dir.path().join("drive.img");
        assert_eq!(cli(&["new-image", s(&image), "--size", "64M", "--partition"]).code, 0);
        let roundabout = dir.path().join(".").join("drive.img");
        let stick = crate::model::fixtures::usb_stick(dir.path());
        let sources = [
            (SourceRow::from_image(&image), roundabout),
            (SourceRow::from_usb(&stick).unwrap(), stick.clone()),
        ];

        for (n, (source, typed)) in sources.into_iter().enumerate() {
            let changes = dir.path().join(format!("{n}.fxdiff"));
            let partition: &[&str] = if source.kind == SourceKind::Usb {
                &["content"]
            } else {
                &[]
            };
            let run = |command: &str, rest: &[&str]| {
                let mut args = vec![command, s(&typed)];
                args.extend_from_slice(partition);
                args.extend_from_slice(rest);
                args.extend_from_slice(&["--diff", s(&changes)]);
                cli(&args)
            };
            let made = run("mkdir", &["\\FromTheCommandLine"]);
            assert_eq!(made.code, 0, "{}{}", made.out, made.err);

            let seen = open_with_changes(&reporter(), &source, true, Some(&changes)).unwrap();
            let found = scanner::scan(seen.as_ref()).unwrap();
            let part = found
                .partitions
                .iter()
                .find(|p| partition.is_empty() || p.id() == partition[0])
                .unwrap();
            let mut volume = scanner::open_partition(&seen, part, true).unwrap();
            assert!(volume.find("FromTheCommandLine").unwrap().is_some());
            let root = volume.root();
            volume.create_directory(root, "FromTheWindow").unwrap();
            volume.close().unwrap();
            drop(seen);

            let listed = run("ls", &[]);
            assert_eq!(listed.code, 0, "{}{}", listed.out, listed.err);
            assert!(listed.out.contains("FromTheWindow"), "{}", listed.out);
        }
    }

    /// The whole of try-out changes the way the window does it: the jobs behind its buttons look
    /// through the changes, apply them behind a backup and delete the file.
    #[test]
    fn changes_can_be_reviewed_applied_and_discarded_from_the_form() {
        let dir = tempfile::tempdir().unwrap();
        let image = dir.path().join("drive.img");
        let r = cli(&[
            "new-image",
            s(&image),
            "--size",
            "64M",
            "--partition",
            "--label",
            "Test",
        ]);
        assert_eq!(r.code, 0, "{}{}", r.out, r.err);

        // something changed in try-out mode: it goes to the changes file, not to the image
        let tree = dir.path().join("tree");
        std::fs::create_dir_all(&tree).unwrap();
        std::fs::write(tree.join("hello.txt"), b"from try-out").unwrap();
        let changes = dir.path().join("try.fxdiff");
        let r = cli(&["put", s(&image), s(&tree), "\\Added", "--diff", s(&changes)]);
        assert_eq!(r.code, 0, "{}{}", r.out, r.err);
        let untouched = std::fs::read(&image).unwrap();

        let source = SourceRow::from_image(&image);
        let device = open(&source, false).unwrap();
        let scan = scanner::scan(device.as_ref()).unwrap();
        let part = describe_partition(&device, &scan.partitions[0]);
        let mut form = ChangesForm::new(&source, &part, changes.clone(), dir.path());
        assert_eq!(form.step, ChangesStep::Overview);

        let (tx, rx) = std::sync::mpsc::channel();
        let reporter = Reporter::new(tx, eframe::egui::Context::default(), Cancel::new());
        // the text of the window a job opens, or what went wrong
        let shown = |rx: &std::sync::mpsc::Receiver<Msg>| {
            let mut shown = String::new();
            for msg in rx.try_iter() {
                match msg {
                    Msg::Text { text, .. } => shown = text,
                    Msg::Error(err) => panic!("{err}"),
                    _ => {}
                }
            }
            shown
        };

        // review: lists what changed and writes nothing
        review_changes(&reporter, source.clone(), form.clone());
        let text = shown(&rx);
        assert!(text.contains("+ \\Added\\hello.txt"), "{text}");
        assert_eq!(std::fs::read(&image).unwrap(), untouched);

        // apply: not until the backup place is fine and it was confirmed
        form.backup = dir.path().join("before.img").to_string_lossy().into_owned();
        form.refresh();
        assert!(form.backup_problem().is_none(), "{:?}", form.backup_problem());
        assert!(!form.can_apply());
        form.understood = true;
        assert!(form.can_apply(), "confirmed, so it can go ahead");
        apply_changes(&reporter, source.clone(), form.clone());
        let text = shown(&rx);
        assert!(text.contains("checked successfully"), "{text}");
        // the backup is the drive as it was, and the drive has the change now
        assert_eq!(std::fs::read(dir.path().join("before.img")).unwrap(), untouched);
        assert_ne!(std::fs::read(&image).unwrap(), untouched);
        let r = cli(&["ls", s(&image), "\\Added"]);
        assert!(r.out.contains("hello.txt"), "{}{}", r.out, r.err);

        // discard: the file goes, the drive keeps what was applied
        discard_changes(&reporter, form.clone());
        shown(&rx);
        assert!(!changes.exists());
        let r = cli(&["ls", s(&image), "\\Added"]);
        assert!(r.out.contains("hello.txt"), "{}{}", r.out, r.err);
    }

    #[test]
    fn a_backup_place_that_is_taken_or_missing_stops_the_apply() {
        let dir = tempfile::tempdir().unwrap();
        let image = dir.path().join("drive.img");
        assert_eq!(cli(&["new-image", s(&image), "--size", "64M", "--partition"]).code, 0);
        let source = SourceRow::from_image(&image);
        let device = open(&source, false).unwrap();
        let scan = scanner::scan(device.as_ref()).unwrap();
        let part = describe_partition(&device, &scan.partitions[0]);
        let mut form = ChangesForm::new(&source, &part, dir.path().join("none.fxdiff"), dir.path());
        form.understood = true;

        form.backup = String::new();
        form.refresh();
        assert!(form.backup_problem().is_some());
        assert!(!form.can_apply());

        // a file that is already there is never written over
        form.backup = image.to_string_lossy().into_owned();
        form.refresh();
        assert!(form.backup_problem().is_some());
        assert!(!form.can_apply());

        form.backup = dir
            .path()
            .join("elsewhere")
            .join("x.img")
            .to_string_lossy()
            .into_owned();
        form.refresh();
        assert!(form.backup_problem().is_some(), "the folder doesn't exist");
    }

    /// What the jobs of the explorer send: the last listing, the windows and the errors.
    #[derive(Default)]
    struct Heard {
        names: Vec<String>,
        text: String,
        errors: Vec<String>,
    }

    fn hear(rx: &std::sync::mpsc::Receiver<Msg>) -> Heard {
        let mut heard = Heard::default();
        for msg in rx.try_iter() {
            match msg {
                Msg::Explored { result, .. } => {
                    heard.names = result.unwrap().rows.into_iter().map(|r| r.name).collect();
                }
                Msg::Text { text, .. } => heard.text = text,
                Msg::Error(err) => heard.errors.push(err),
                _ => {}
            }
        }
        heard
    }

    #[test]
    fn the_explorer_adds_copies_out_and_deletes_without_mounting() {
        let dir = tempfile::tempdir().unwrap();
        let image = dir.path().join("drive.img");
        assert_eq!(cli(&["new-image", s(&image), "--size", "64M", "--partition"]).code, 0);
        let source = SourceRow::from_image(&image);
        let device = open(&source, false).unwrap();
        let part = scanner::scan(device.as_ref()).unwrap().partitions[0].clone();
        drop(device);
        let (tx, rx) = std::sync::mpsc::channel();
        let reporter = Reporter::new(tx, eframe::egui::Context::default(), Cancel::new());
        let at = |path: &str, changes: Option<PathBuf>| Where {
            source: source.clone(),
            part: part.clone(),
            changes,
            path: path.into(),
        };

        let tree = dir.path().join("saves");
        std::fs::create_dir_all(&tree).unwrap();
        let data: Vec<u8> = (0..100_000u32).map(|i| (i % 251) as u8).collect();
        std::fs::write(tree.join("game.sav"), &data).unwrap();

        // add a folder, read back and checked
        explorer_add(&reporter, at("\\", None), vec![tree.clone()], false, true);
        let heard = hear(&rx);
        assert!(heard.errors.is_empty(), "{:?}", heard.errors);
        assert_eq!(heard.names, ["saves"]);
        assert!(heard.text.contains("SHA-256"), "{}", heard.text);
        assert!(heard.text.contains("0 error(s)"), "{}", heard.text);

        // what is there already is left, and said, unless replacing was asked for
        explorer_add(&reporter, at("\\", None), vec![tree.clone()], false, false);
        let heard = hear(&rx);
        assert!(heard.text.contains("Replace existing"), "{}", heard.text);

        // copy it back out
        let back = dir.path().join("back");
        std::fs::create_dir(&back).unwrap();
        explorer_copy_out(
            &reporter,
            at("\\", None),
            vec!["\\saves".into()],
            back.clone(),
            false,
            false,
        );
        assert!(hear(&rx).errors.is_empty());
        assert_eq!(std::fs::read(back.join("saves").join("game.sav")).unwrap(), data);

        // in try-out mode the image isn't touched, and the folder is shown with the change
        let before = std::fs::read(&image).unwrap();
        let changes = dir.path().join("try.fxdiff");
        explorer_delete(&reporter, at("\\", Some(changes.clone())), vec!["\\saves".into()]);
        let heard = hear(&rx);
        assert!(heard.errors.is_empty(), "{:?}", heard.errors);
        assert!(heard.names.is_empty(), "{:?}", heard.names);
        assert_eq!(std::fs::read(&image).unwrap(), before);
        explore(&reporter, at("\\", None));
        assert_eq!(hear(&rx).names, ["saves"]);

        // and for real
        explorer_delete(&reporter, at("\\", None), vec!["\\saves".into()]);
        assert!(hear(&rx).names.is_empty());
        assert_eq!(cli(&["fsck", s(&image)]).code, 0);
    }

    #[test]
    fn the_explorer_makes_folders_renames_and_moves() {
        let dir = tempfile::tempdir().unwrap();
        let image = dir.path().join("drive.img");
        assert_eq!(cli(&["new-image", s(&image), "--size", "64M", "--partition"]).code, 0);
        let note = dir.path().join("note.txt");
        std::fs::write(&note, b"hello").unwrap();
        assert_eq!(cli(&["put", s(&image), s(&note), "\\note.txt"]).code, 0);
        let source = SourceRow::from_image(&image);
        let device = open(&source, false).unwrap();
        let part = scanner::scan(device.as_ref()).unwrap().partitions[0].clone();
        drop(device);
        let (tx, rx) = std::sync::mpsc::channel();
        let reporter = Reporter::new(tx, eframe::egui::Context::default(), Cancel::new());
        let at = |path: &str| Where {
            source: source.clone(),
            part: part.clone(),
            changes: None,
            path: path.into(),
        };

        explorer_new_folder(&reporter, at("\\"), "Saves".into());
        let heard = hear(&rx);
        assert!(heard.errors.is_empty(), "{:?}", heard.errors);
        assert_eq!(heard.names, ["Saves", "note.txt"]);
        // the same name twice is refused
        explorer_new_folder(&reporter, at("\\"), "saves".into());
        assert!(!hear(&rx).errors.is_empty());

        explorer_rename(&reporter, at("\\"), "note.txt".into(), "Note.txt".into());
        assert_eq!(hear(&rx).names, ["Saves", "Note.txt"]);
        explorer_rename(&reporter, at("\\"), "Note.txt".into(), "Saves".into());
        assert!(!hear(&rx).errors.is_empty(), "nothing is replaced by renaming");

        explorer_move(&reporter, at("\\Saves"), vec!["\\Note.txt".into()], false);
        let heard = hear(&rx);
        assert!(heard.errors.is_empty(), "{:?}", heard.errors);
        assert_eq!(heard.names, ["Note.txt"]);
        explore(&reporter, at("\\"));
        assert_eq!(hear(&rx).names, ["Saves"]);
        // a folder can't go into itself, which is said and not fatal
        explorer_move(&reporter, at("\\Saves"), vec!["\\Saves".into()], false);
        let heard = hear(&rx);
        assert!(heard.text.contains("into itself"), "{}", heard.text);
        assert_eq!(cli(&["fsck", s(&image)]).code, 0);
    }

    #[test]
    fn a_repair_asks_and_does_what_is_answered() {
        let dir = tempfile::tempdir().unwrap();
        let image = dir.path().join("drive.img");
        assert_eq!(cli(&["new-image", s(&image), "--size", "64M", "--partition"]).code, 0);
        let lost = dir.path().join("lost.bin");
        std::fs::write(&lost, vec![7u8; 100_000]).unwrap();
        assert_eq!(cli(&["put", s(&image), s(&lost), "\\lost.bin"]).code, 0);
        // the entry is marked deleted and its clusters stay taken: nobody owns them
        let mut bytes = std::fs::read(&image).unwrap();
        let at = bytes.windows(8).position(|w| w == b"lost.bin").unwrap();
        bytes[at - 2] = 0xE5;
        std::fs::write(&image, &bytes).unwrap();

        let source = SourceRow::from_image(&image);
        let device = open(&source, false).unwrap();
        let part = scanner::scan(device.as_ref()).unwrap().partitions[0].clone();
        drop(device);

        for (answer, changed) in [(Answer::Stop, false), (Answer::Safe, true)] {
            let (tx, rx) = std::sync::mpsc::channel();
            let reporter = Reporter::new(tx, eframe::egui::Context::default(), Cancel::new());
            let (source, part) = (source.clone(), part.clone());
            let job = std::thread::spawn(move || repair(&reporter, source, part, None));
            let mut asked = 0;
            let mut text = String::new();
            for msg in rx.iter() {
                match msg {
                    Msg::Ask { reply, .. } => {
                        asked += 1;
                        reply.send(answer).unwrap();
                    }
                    Msg::Text { text: shown, .. } => text = shown,
                    Msg::Error(err) => panic!("{err}"),
                    _ => {}
                }
            }
            job.join().unwrap();
            // after "stop" or "all the safe ones" nothing more is asked
            assert_eq!(asked, 1, "{text}");
            assert_eq!(std::fs::read(&image).unwrap() != bytes, changed, "{text}");
            assert!(text.contains("Checked again: 0 error(s)"), "{text}");
        }
        assert_eq!(cli(&["fsck", s(&image)]).code, 0);
    }

    #[test]
    fn the_explorer_writes_nothing_on_a_volume_that_has_errors() {
        let dir = tempfile::tempdir().unwrap();
        let image = dir.path().join("drive.img");
        assert_eq!(cli(&["new-image", s(&image), "--size", "64M", "--partition"]).code, 0);
        let file = dir.path().join("a.bin");
        std::fs::write(&file, vec![1; 50_000]).unwrap();
        assert_eq!(cli(&["put", s(&image), s(&file), "\\"]).code, 0);
        // the entry says the file is longer than the clusters it has
        let mut bytes = std::fs::read(&image).unwrap();
        let entry = bytes.windows(5).position(|w| w == b"a.bin").unwrap() - 2;
        bytes[entry + 0x30..entry + 0x34].copy_from_slice(&900_000u32.to_be_bytes());
        std::fs::write(&image, &bytes).unwrap();

        let source = SourceRow::from_image(&image);
        let part = scanner::scan(open(&source, false).unwrap().as_ref())
            .unwrap()
            .partitions[0]
            .clone();
        let (tx, rx) = std::sync::mpsc::channel();
        let reporter = Reporter::new(tx, eframe::egui::Context::default(), Cancel::new());
        let at = Where {
            source,
            part,
            changes: None,
            path: "\\".into(),
        };
        explorer_delete(&reporter, at, vec!["\\a.bin".into()]);
        let heard = hear(&rx);
        assert!(heard.errors[0].contains("Nothing was written"), "{:?}", heard.errors);
        assert_eq!(std::fs::read(&image).unwrap(), bytes);
    }
}
