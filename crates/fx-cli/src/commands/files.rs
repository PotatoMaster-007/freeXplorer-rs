use std::collections::HashMap;
use std::fs;
use std::path::Path;
use std::time::Instant;

use fx_core::fatx::{self, Attributes, FatxVolume, NodeId, NodeInfo, name};
use fx_core::size;
use fx_core::transfer::{self, Observer, Problem, ReadIssues, Transfer};
use fx_core::xbox360::scanner;

use crate::args::Args;
use crate::target::{Session, TargetOptions, split_partition};
use crate::{CliError, Context, Outcome, say, say_err};

fn not_found(path: &str) -> CliError {
    CliError::Failed(format!("{path} doesn't exist"))
}

pub fn ls(args: &[String], ctx: &mut Context) -> Outcome {
    let a = Args::parse(args, &TargetOptions::values(&[]))?;
    a.reject_unknown(&TargetOptions::known(&["long"]))?;
    let spec = a.require(0, "target")?;
    let opts = TargetOptions::from_args(&a)?;
    let (partition, rest) = split_partition(a.positional.get(1..).unwrap_or_default());
    let path = rest.first().map_or("\\", String::as_str);

    let mut session = Session::open_with(spec, partition.as_deref(), false, false, &opts)?;
    let vol = &mut session.volume;
    let node = vol.find(path)?.ok_or_else(|| not_found(path))?;
    let info = vol.info(node);

    if !info.is_directory {
        print_entry(ctx, &info, a.has("long"));
        return Ok(0);
    }
    let mut children = vol.children(node)?;
    children.sort_by_key(|c| (!c.is_directory, c.name.to_lowercase()));
    for child in &children {
        print_entry(ctx, child, a.has("long"));
    }
    Ok(0)
}

fn print_entry(ctx: &mut Context, node: &NodeInfo, detailed: bool) {
    let name = if node.is_directory {
        format!("{}\\", node.name)
    } else {
        node.name.clone()
    };
    if !detailed {
        say!(ctx, "{name}");
        return;
    }
    let size = if node.is_directory {
        "<dir>".to_string()
    } else {
        node.size.to_string()
    };
    let flag = |attr: Attributes, on: char| if node.attributes.contains(attr) { on } else { '-' };
    say!(
        ctx,
        "{}{}{} {:>12} {}  {name}",
        flag(Attributes::READ_ONLY, 'r'),
        flag(Attributes::HIDDEN, 'h'),
        flag(Attributes::SYSTEM, 's'),
        size,
        node.modified.strftime("%Y-%m-%d %H:%M")
    );
}

// ---- copying ----

/// Prints what a copy says as it goes. The hint is what to add to something that was left out
/// only because it is there already.
struct Printer<'a, 'b> {
    ctx: &'a mut Context<'b>,
    quiet: bool,
    exists_hint: &'static str,
}

impl Observer for Printer<'_, '_> {
    fn note(&mut self, message: String) {
        if !self.quiet {
            say!(self.ctx, "{message}");
        }
    }

    fn failed(&mut self, problem: Problem) {
        let hint = if problem.exists { self.exists_hint } else { "" };
        say_err!(self.ctx, "{}{hint}", problem.message);
    }
}

fn finish(ctx: &mut Context, started: Instant, files: u64, bytes: u64, failures: u64, what: &str) {
    let seconds = started.elapsed().as_secs_f64().max(0.001);
    let failed = if failures > 0 {
        format!(", {failures} failed")
    } else {
        String::new()
    };
    say!(
        ctx,
        "{files} file{}, {} {what} ({}/s){failed}",
        if files == 1 { "" } else { "s" },
        size::format(bytes),
        size::format((bytes as f64 / seconds) as u64)
    );
}

// get <target> [partition] <path> <dest>
pub fn get(args: &[String], ctx: &mut Context) -> Outcome {
    let a = Args::parse(args, &TargetOptions::values(&["max-unreadable"]))?;
    a.reject_unknown(&TargetOptions::known(&[
        "force",
        "quiet",
        "tolerate-read-errors",
        "max-unreadable",
    ]))?;
    let max_unreadable_run = super::backup::max_unreadable(&a)?;
    let spec = a.require(0, "target")?;
    let opts = TargetOptions::from_args(&a)?;
    let (partition, rest) = split_partition(a.positional.get(1..).unwrap_or_default());
    let [path, dest] = rest.as_slice() else {
        return Err(CliError::Usage(
            "usage: get <target> [partition] <path on drive> <destination> [--tolerate-read-errors [--max-unreadable SIZE]]".into(),
        ));
    };

    let mut session = Session::open_with(spec, partition.as_deref(), false, false, &opts)?;
    let vol = &mut session.volume;
    let source = vol.find(path)?.ok_or_else(|| not_found(path))?;
    let info = vol.info(source);
    let mut destination = Path::new(dest).to_path_buf();
    if destination.is_dir() && !info.is_root {
        destination.push(transfer::local_name(&info.name));
    }

    let tolerant = a.has("tolerate-read-errors");
    let manifest = transfer::bad_read_manifest_path(&destination);
    if tolerant && manifest.exists() {
        return Err(CliError::Usage(format!(
            "read-error report already exists: {}",
            manifest.display()
        )));
    }
    let mut issues = ReadIssues::new(max_unreadable_run);
    let started = Instant::now();
    let cancel = ctx.cancel.clone();
    let mut printer = Printer {
        ctx,
        quiet: a.has("quiet"),
        exists_hint: " (use --force to overwrite)",
    };
    let mut copy = Transfer::new(&mut printer, cancel);
    copy.copy_out(vol, source, &destination, a.has("force"), tolerant, &mut issues)?;
    let (files, bytes, failures) = (copy.files, copy.bytes, copy.failures);
    finish(ctx, started, files, bytes, failures, "copied to this computer");
    if !issues.list.is_empty() {
        transfer::write_read_manifest(&manifest, &issues.list)?;
        say!(
            ctx,
            "WARNING: {} unreadable range(s) were replaced with zeroes. Details: {}",
            issues.list.len(),
            manifest.display()
        );
    }
    Ok(i32::from(failures > 0 || !issues.list.is_empty()))
}

// put <target> [partition] <source> <path>
pub fn put(args: &[String], ctx: &mut Context) -> Outcome {
    let a = Args::parse(args, &TargetOptions::values(&[]))?;
    a.reject_unknown(&TargetOptions::known(&[
        "force",
        "quiet",
        "allow-pc-disk",
        "verify",
        "dry-run",
    ]))?;
    let spec = a.require(0, "target")?;
    let mut opts = TargetOptions::from_args(&a)?;
    let (partition, rest) = split_partition(a.positional.get(1..).unwrap_or_default());
    let [source, path] = rest.as_slice() else {
        return Err(CliError::Usage(
            "usage: put <target> [partition] <source> <folder on drive> [--verify] [--dry-run]".into(),
        ));
    };
    if !Path::new(source).exists() {
        return Err(CliError::Failed(format!("can't find \"{source}\"")));
    }

    if a.has("dry-run") {
        // A missing overlay is harmless for a dry run: it means the current base drive state.
        if opts.diff.as_ref().is_some_and(|p| !p.exists()) {
            opts.diff = None;
        }
        let mut session = Session::open_with(spec, partition.as_deref(), false, false, &opts)?;
        let mut report = PreflightReport::default();
        preflight_put(
            &mut session.volume,
            Path::new(source),
            path,
            a.has("force"),
            &mut report,
        )?;
        say!(ctx, "Dry run only: the target and changes file were not modified.");
        for line in &report.lines {
            say!(ctx, "  {line}");
        }
        say!(
            ctx,
            "{} planned item(s), {} warning(s), {} rejected/skipped item(s).",
            report.planned,
            report.warnings,
            report.failures
        );
        return Ok(i32::from(report.failures > 0));
    }

    let mut session = Session::open_with(spec, partition.as_deref(), true, a.has("allow-pc-disk"), &opts)?;
    opts.announce(ctx, true);
    let vol = &mut session.volume;

    let existing = vol.find(path)?.filter(|&id| vol.info(id).is_directory);
    let (parent, name) = match existing {
        Some(dir) => {
            let trimmed = source.trim_end_matches(['\\', '/']);
            let name = Path::new(trimmed)
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            (dir, name)
        }
        None => {
            let parts = name::split_path(path);
            let Some((last, folders)) = parts.split_last() else {
                return Err(CliError::Usage("give a destination folder on the drive".into()));
            };
            (vol.create_directories(&folders.join("\\"))?, (*last).to_string())
        }
    };

    let started = Instant::now();
    let cancel = ctx.cancel.clone();
    let mut printer = Printer {
        ctx,
        quiet: a.has("quiet"),
        exists_hint: " (use --force to overwrite files)",
    };
    let mut copy = Transfer::new(&mut printer, cancel);
    let copied = copy.copy_in(vol, parent, Path::new(source), &name, a.has("force"), a.has("verify"));
    let (files, bytes, failures) = (copy.files, copy.bytes, copy.failures);
    vol.finish_writes(copied)?;
    finish(ctx, started, files, bytes, failures, "copied to the drive");
    let mut damaged = false;
    if a.has("verify") {
        // look at the drive again from scratch: a new volume that reads its FAT and folders
        // from the drive, after the system was asked to forget what it remembers of it
        let from_drive = session.device.drop_cache().unwrap_or(false);
        if from_drive {
            say!(
                ctx,
                "Every successfully copied file was read back from the drive and checked with SHA-256."
            );
        } else {
            say!(
                ctx,
                "Every successfully copied file was read back and checked with SHA-256. This system can't be told to forget what it remembers of the drive, so the read back may have come from memory and not from the drive itself."
            );
        }
        let mut fresh = scanner::open_partition(&session.device, &session.partition, false)?;
        let report = fresh.check(false, |_| {})?;
        say!(
            ctx,
            "Checked the drive's structure again after copying: {} error(s), {} warning(s).",
            report.errors(),
            report.warnings()
        );
        if report.errors() > 0 {
            say_err!(
                ctx,
                "The drive has structural errors after the copy. Run fsck on it before using it."
            );
            damaged = true;
        }
    }
    Ok(i32::from(failures > 0 || damaged))
}

#[derive(Default)]
struct PreflightReport {
    lines: Vec<String>,
    planned: usize,
    warnings: usize,
    failures: usize,
}

fn preflight_put(
    vol: &mut FatxVolume,
    source: &Path,
    destination: &str,
    force: bool,
    report: &mut PreflightReport,
) -> Result<(), CliError> {
    let existing = vol.find(destination)?.filter(|&id| vol.info(id).is_directory);
    let (parent, name, parent_path) = if let Some(dir) = existing {
        let name = source
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        (Some(dir), name, destination.trim_end_matches('\\').to_string())
    } else {
        let parts = name::split_path(destination);
        let Some((last, folders)) = parts.split_last() else {
            return Err(CliError::Usage("give a destination folder on the drive".into()));
        };
        let mut current = Some(vol.root());
        let mut path = String::new();
        for part in folders {
            path.push('\\');
            path.push_str(part);
            if let Some(parent_id) = current {
                match vol.find_child(parent_id, part)? {
                    Some(child) if vol.info(child).is_directory => current = Some(child),
                    Some(_) => {
                        report.failures += 1;
                        report
                            .lines
                            .push(format!("REJECT  destination parent {path} is a file"));
                        return Ok(());
                    }
                    None => {
                        report.warnings += 1;
                        report.lines.push(format!("CREATE  destination folder {path}"));
                        current = None;
                    }
                }
            } else {
                report.warnings += 1;
                report.lines.push(format!("CREATE  destination folder {path}"));
            }
        }
        (
            current,
            (*last).to_string(),
            if path.is_empty() { "\\".to_string() } else { path },
        )
    };
    preflight_entry(vol, parent, source, &name, &parent_path, force, report)
}

fn preflight_entry(
    vol: &mut FatxVolume,
    parent: Option<NodeId>,
    source: &Path,
    raw_name: &str,
    parent_path: &str,
    force: bool,
    report: &mut PreflightReport,
) -> Result<(), CliError> {
    let metadata = fs::symlink_metadata(source)?;
    if metadata.file_type().is_symlink() {
        report.failures += 1;
        report
            .lines
            .push(format!("REJECT  {} (symbolic links are not copied)", source.display()));
        return Ok(());
    }
    let adjusted = vol.adjusted_name(raw_name).into_owned();
    let dest_path = if parent_path == "\\" {
        format!("\\{adjusted}")
    } else {
        format!("{}\\{adjusted}", parent_path.trim_end_matches('\\'))
    };
    if adjusted != raw_name {
        report.warnings += 1;
        report
            .lines
            .push(format!("SHORTEN {dest_path} (\"{raw_name}\" -> \"{adjusted}\")"));
    }
    if !name::is_valid(&adjusted) {
        report.failures += 1;
        report
            .lines
            .push(format!("REJECT  {dest_path} (name is not valid FATX)"));
        return Ok(());
    }

    let existing = match parent {
        Some(id) => vol.find_child(id, &adjusted)?,
        None => None,
    };
    let mut recurse_parent = None;
    if metadata.is_dir() {
        match existing {
            Some(id) if vol.info(id).is_directory => {
                let old_name = vol.info(id).name;
                if old_name != adjusted {
                    report.warnings += 1;
                    report.lines.push(format!(
                        "CASE    {dest_path} collides with existing folder \"{old_name}\" (FATX ignores case)"
                    ));
                } else {
                    report.lines.push(format!("MERGE   {dest_path}"));
                }
                recurse_parent = Some(id);
            }
            Some(_) => {
                report.failures += 1;
                report
                    .lines
                    .push(format!("REJECT  {dest_path} (a file already has that name)"));
                return Ok(());
            }
            None => {
                report.planned += 1;
                report.lines.push(format!("CREATE  folder {dest_path}"));
            }
        }
        let mut entries: Vec<_> = fs::read_dir(source)?.collect::<Result<_, _>>()?;
        entries.sort_by_key(|e| e.file_name());
        let mut seen = HashMap::<String, String>::new();
        for entry in entries {
            let child_name = entry.file_name().to_string_lossy().into_owned();
            let adjusted_child = vol.adjusted_name(&child_name).into_owned();
            let key = adjusted_child.to_lowercase();
            if let Some(previous) = seen.insert(key, child_name.clone()) {
                report.failures += 1;
                report.lines.push(format!(
                    "REJECT  {} (case-insensitive collision with {previous})",
                    entry.path().display()
                ));
                continue;
            }
            preflight_entry(
                vol,
                recurse_parent,
                &entry.path(),
                &child_name,
                &dest_path,
                force,
                report,
            )?;
        }
    } else {
        if metadata.len() > fatx::MAX_FILE_SIZE {
            report.failures += 1;
            report
                .lines
                .push(format!("REJECT  {dest_path} (file exceeds the FATX 4 GB limit)"));
            return Ok(());
        }
        match existing {
            Some(id) if vol.info(id).is_directory => {
                report.failures += 1;
                report
                    .lines
                    .push(format!("REJECT  {dest_path} (a folder already has that name)"));
            }
            Some(_) if !force => {
                report.failures += 1;
                report.lines.push(format!(
                    "SKIP    {dest_path} (already exists; use --force to overwrite)"
                ));
            }
            Some(id) => {
                let old_name = vol.info(id).name;
                if old_name != adjusted {
                    report.warnings += 1;
                    report.lines.push(format!(
                        "CASE    {dest_path} collides with existing file \"{old_name}\" (FATX ignores case)"
                    ));
                }
                report.planned += 1;
                report.lines.push(format!("OVERWRITE {dest_path}"));
            }
            None => {
                report.planned += 1;
                report
                    .lines
                    .push(format!("COPY    {dest_path} ({} bytes)", metadata.len()));
            }
        }
    }
    Ok(())
}

pub fn mkdir(args: &[String], ctx: &mut Context) -> Outcome {
    let a = Args::parse(args, &TargetOptions::values(&[]))?;
    a.reject_unknown(&TargetOptions::known(&["allow-pc-disk"]))?;
    let spec = a.require(0, "target")?;
    let opts = TargetOptions::from_args(&a)?;
    let (partition, rest) = split_partition(a.positional.get(1..).unwrap_or_default());
    let [path] = rest.as_slice() else {
        return Err(CliError::Usage("usage: mkdir <target> [partition] <path>".into()));
    };

    let mut session = Session::open_with(spec, partition.as_deref(), true, a.has("allow-pc-disk"), &opts)?;
    opts.announce(ctx, true);
    let made = session.volume.create_directories(path);
    session.volume.finish_writes(made)?;
    Ok(0)
}

pub fn rm(args: &[String], ctx: &mut Context) -> Outcome {
    let a = Args::parse(args, &TargetOptions::values(&[]))?;
    a.reject_unknown(&TargetOptions::known(&["recursive", "allow-pc-disk", "dry-run"]))?;
    let spec = a.require(0, "target")?;
    let mut opts = TargetOptions::from_args(&a)?;
    // -r is what says a folder and all in it may go. There is no question on top of it, which
    // would stop the scripts that use it; --dry-run is the way to see first.
    let dry_run = a.has("dry-run");
    if dry_run && opts.diff.as_ref().is_some_and(|p| !p.exists()) {
        opts.diff = None;
    }
    let (partition, rest) = split_partition(a.positional.get(1..).unwrap_or_default());
    let [path] = rest.as_slice() else {
        return Err(CliError::Usage(
            "usage: rm <target> [partition] <path> [-r] [--dry-run]".into(),
        ));
    };

    let allow_pc_disk = !dry_run && a.has("allow-pc-disk");
    let mut session = Session::open_with(spec, partition.as_deref(), !dry_run, allow_pc_disk, &opts)?;
    opts.announce(ctx, !dry_run);
    let vol = &mut session.volume;
    let node = vol.find(path)?.ok_or_else(|| not_found(path))?;
    let info = vol.info(node);
    if info.is_root {
        return Err(CliError::Usage(
            "that's the whole partition, use format if you want to wipe it".into(),
        ));
    }
    if info.is_directory && !a.has("recursive") && !vol.children(node)?.is_empty() {
        return Err(CliError::Usage(format!(
            "{} isn't empty, add -r to remove it and everything in it",
            info.path
        )));
    }

    if dry_run {
        let plan = transfer::delete_plan(vol, node)?;
        for &item in &plan {
            say!(ctx, "  {}", vol.info(item).path);
        }
        let count = plan.len();
        say!(
            ctx,
            "would remove {count} item{}, nothing was changed",
            if count == 1 { "" } else { "s" }
        );
        return Ok(0);
    }

    let count = transfer::delete_tree(vol, node);
    let count = vol.finish_writes(count)?;
    say!(ctx, "removed {count} item{}", if count == 1 { "" } else { "s" });
    Ok(0)
}

/// Deletes a folder and everything in it, children first. What is to be deleted is all looked at
/// before any of it is, so that a folder that leads back to one above it, which deleting would
/// free the clusters of, is found while nothing has changed.
pub fn mv(args: &[String], ctx: &mut Context) -> Outcome {
    let a = Args::parse(args, &TargetOptions::values(&[]))?;
    a.reject_unknown(&TargetOptions::known(&["force", "allow-pc-disk"]))?;
    let spec = a.require(0, "target")?;
    let opts = TargetOptions::from_args(&a)?;
    let (partition, rest) = split_partition(a.positional.get(1..).unwrap_or_default());
    let [from, to] = rest.as_slice() else {
        return Err(CliError::Usage("usage: mv <target> [partition] <from> <to>".into()));
    };

    let mut session = Session::open_with(spec, partition.as_deref(), true, a.has("allow-pc-disk"), &opts)?;
    opts.announce(ctx, true);
    let vol = &mut session.volume;
    let node = vol.find(from)?.ok_or_else(|| not_found(from))?;
    let force = a.has("force");

    let moved = match vol.find(to)? {
        Some(target) if target != node && vol.info(target).is_directory => {
            let keep_name = vol.info(node).name;
            vol.rename(node, target, &keep_name, force)
        }
        _ => {
            let parts = name::split_path(to);
            let Some((last, folders)) = parts.split_last() else {
                return Err(CliError::Usage("give a new name or folder".into()));
            };
            let parent = vol
                .find(&folders.join("\\"))?
                .ok_or_else(|| CliError::Failed("the destination folder doesn't exist".into()))?;
            vol.rename(node, parent, last, force)
        }
    };
    vol.finish_writes(moved)?;
    Ok(0)
}
