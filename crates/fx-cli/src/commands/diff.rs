use std::path::Path;

use fx_core::backup;
use fx_core::changes::{self, ApplyRequest, ApplyStep, ChangeKind, Comparison, Info, Pending, Touched, UndoStep};
use fx_core::copy::ProgressSink;
use fx_core::device::{Device, SliceDevice};
use fx_core::fatx::FatxVolume;
use fx_core::size;
use fx_core::xbox360::scanner;

use super::{ConsoleProgress, confirm};
use crate::args::Args;
use crate::json::Json;
use crate::target::{Target, TargetOptions, pick};
use crate::{CliError, Context, Outcome, say};

pub fn run(args: &[String], ctx: &mut Context) -> Outcome {
    let Some(action) = args.first().map(String::as_str) else {
        return Err(CliError::Usage(
            "usage: diff list <target> --diff FILE [partition] | diff apply <target> FILE BACKUP | diff undo <target> FILE BACKUP | diff discard FILE [--yes]".into(),
        ));
    };
    match action {
        "list" | "show" => list(&args[1..], ctx),
        "apply" => apply(&args[1..], ctx),
        "undo" => undo(&args[1..], ctx),
        "discard" | "drop" => discard(&args[1..], ctx),
        _ => Err(CliError::Usage(format!("unknown diff action \"{action}\""))),
    }
}

fn list(args: &[String], ctx: &mut Context) -> Outcome {
    let a = Args::parse(args, &TargetOptions::values(&[]))?;
    a.reject_unknown(&TargetOptions::known(&["json", "full"]))?;
    let spec = a.require(0, "target")?;
    let options = TargetOptions::from_args(&a)?;
    let diff_path = options
        .diff
        .as_deref()
        .ok_or_else(|| CliError::Usage("diff list needs --diff FILE".into()))?;
    let (partition_name, _) = crate::target::split_partition(a.positional.get(1..).unwrap_or_default());

    // FXDIFF files are bound to the whole raw device. Build the overlay before applying an
    // optional --offset/--size slice, mirroring Target::open_with without wrapping it twice.
    let mut target = Target::open(spec, false, false)?;
    let base_full: Device = target.device.clone();
    let overlay = changes::open(base_full.clone(), diff_path, &target.identity())?;
    // a drive that an interrupted attempt to apply these changes left half way is fine here
    let info = Info::of(&overlay).map_err(|e| CliError::Failed(format!("changes file is stale: {e}")))?;
    let blocks = overlay.changed_chunks().into_iter().collect();
    let overlay_full: Device = std::sync::Arc::new(overlay);
    let (base_device, overlay_device) = device_views(base_full, overlay_full, &options, &mut target.description)?;
    target.device = base_device;
    let overlay_scan = scanner::scan(overlay_device.as_ref())?;
    let partition = pick(&overlay_scan, partition_name.as_deref())?;

    let base_scan = scanner::scan(target.device.as_ref())?;
    let base_partition = pick(&base_scan, Some(partition.id()))?;
    let mut before = scanner::open_partition(&target.device, &base_partition, false)?;
    let mut after = scanner::open_partition(&overlay_device, &partition, false)?;
    // the views may be a slice of the drive, and the blocks are numbered on the whole of it
    let slice = options.offset.unwrap_or(0);
    let touched = Touched {
        blocks,
        before_starts_at: slice + base_partition.offset(),
        after_starts_at: slice + partition.offset(),
    };
    let touched = (!a.has("full")).then_some(&touched);
    // the files that could differ are read on both sides, which can take a while and be stopped
    let compared = changes::compare(&mut before, &mut after, touched, &ctx.cancel, |_, _| {})?;
    let changes = &compared.changes;

    if a.has("json") {
        let json = list_json(diff_path, partition.id(), partition.name(), &info, &compared);
        say!(ctx, "{}", json.pretty());
        return Ok(0);
    }

    say!(ctx, "Changes in {} for {}:", diff_path.display(), partition.name());
    for line in info.lines() {
        say!(ctx, "  {line}");
    }
    if changes.is_empty() {
        say!(ctx, "  No file or folder changes found.");
    } else {
        for change in changes {
            let mark = match change.kind {
                ChangeKind::Added => "+",
                ChangeKind::Changed => "~",
                ChangeKind::Removed => "-",
            };
            let slash = if change.is_directory { "\\" } else { "" };
            say!(ctx, "  {mark} {}{slash}", change.path);
        }
        say!(ctx, "{} changed entries.", changes.len());
    }
    say!(
        ctx,
        "{} overlay blocks (about {} touched bytes).",
        info.changed_blocks,
        size::format(info.changed_bytes)
    );
    if compared.files_skipped > 0 {
        say!(
            ctx,
            "{} file(s) weren't read, as nothing was changed where they are. --full reads every file.",
            compared.files_skipped
        );
    }
    Ok(0)
}

fn list_json(diff_path: &Path, id: &str, name: &str, info: &Info, compared: &Comparison) -> Json {
    let listed = compared.changes.iter().map(|change| {
        let kind = match change.kind {
            ChangeKind::Added => "added",
            ChangeKind::Changed => "changed",
            ChangeKind::Removed => "removed",
        };
        Json::Object(vec![
            ("change", kind.into()),
            ("path", change.path.as_str().into()),
            ("folder", change.is_directory.into()),
            ("size_bytes", change.size.into()),
        ])
    });
    Json::Object(vec![
        ("changes_file", diff_path.display().to_string().into()),
        (
            "partition",
            Json::Object(vec![("id", id.into()), ("name", name.into())]),
        ),
        ("made_for", info.made_for.clone().into()),
        ("connected_differently", info.connected_differently.into()),
        ("applied_blocks", info.applied_blocks.into()),
        ("total_blocks", info.total_blocks.into()),
        ("changes", Json::Array(listed.collect())),
        ("files_read", compared.files_read.into()),
        ("files_skipped", compared.files_skipped.into()),
        ("changed_blocks", info.changed_blocks.into()),
        ("changed_bytes", info.changed_bytes.into()),
    ])
}

fn device_views(
    base_full: Device,
    overlay_full: Device,
    options: &TargetOptions,
    description: &mut String,
) -> Result<(Device, Device), CliError> {
    if options.offset.is_none() && options.size.is_none() {
        return Ok((base_full, overlay_full));
    }
    let total = base_full.len();
    let start = options.offset.unwrap_or(0);
    if start >= total {
        return Err(CliError::Usage(format!(
            "--offset 0x{start:X} is past the end of {description} ({total} bytes)"
        )));
    }
    let length = options.size.unwrap_or(total - start);
    if start.checked_add(length).is_none_or(|end| end > total) {
        return Err(CliError::Usage(format!(
            "--offset 0x{start:X} and --size {length} don't fit in {description} ({total} bytes)"
        )));
    }
    let slice_length = length / 512 * 512;
    let base_slice: Device = std::sync::Arc::new(SliceDevice::new(base_full, start, slice_length, false)?);
    let overlay_slice: Device = std::sync::Arc::new(SliceDevice::new(overlay_full, start, slice_length, false)?);
    if !FatxVolume::has_signature(base_slice.as_ref()) {
        return Err(CliError::Failed(format!(
            "there's no XTAF or FATX signature at 0x{start:X}"
        )));
    }
    *description = format!("{} (partition at 0x{start:X})", description.as_str());
    Ok((base_slice, overlay_slice))
}

fn discard(args: &[String], ctx: &mut Context) -> Outcome {
    let a = Args::parse(args, &[])?;
    a.reject_unknown(&["yes"])?;
    let file = Path::new(a.require(0, "changes file")?);
    changes::check_discardable(file).map_err(CliError::Usage)?;
    if !a.has("yes") {
        say!(
            ctx,
            "Delete {} and all its simulated changes? Type yes to confirm:",
            file.display()
        );
        let mut line = String::new();
        if ctx.input.read_line(&mut line)? == 0 || !line.trim().eq_ignore_ascii_case("yes") {
            say!(ctx, "Not confirmed; the changes file was kept.");
            return Ok(1);
        }
    }
    changes::discard(file)?;
    say!(ctx, "Discarded {}.", file.display());
    Ok(0)
}

fn apply(args: &[String], ctx: &mut Context) -> Outcome {
    let a = Args::parse(args, &TargetOptions::values(&["confirm"]))?;
    a.reject_unknown(&TargetOptions::known(&["confirm", "yes"]))?;
    let target_options = TargetOptions::from_args(&a)?;
    if target_options.diff.is_some() || target_options.cutname {
        return Err(CliError::Usage(
            "diff apply uses the changes file as its input; --diff and --cutname are not applicable".into(),
        ));
    }
    if target_options.offset.is_some() || target_options.size.is_some() {
        return Err(CliError::Usage(
            "diff apply always targets the complete device recorded in the changes file; --offset and --size are not supported".into(),
        ));
    }
    let spec = a.require(0, "target disk or image")?;
    let changes_path = Path::new(a.require(1, "changes file")?);
    let backup_path = Path::new(a.require(2, "pre-apply backup file")?);
    let changes_full = changes::check_paths(changes_path, backup_path).map_err(CliError::Usage)?;
    let backup_absolute = std::path::absolute(backup_path)?;

    // Open writable first so system disks and disks with mounted volumes are rejected before
    // making a backup or writing anything. No --allow-pc-disk override exists for diff apply.
    let target = Target::open(spec, true, false)?;
    let identity = target.identity();
    let info = match changes::inspect(&target.device, changes_path, &identity)? {
        Pending::Empty => return Err(CliError::Usage("the changes file contains no modified blocks".into())),
        Pending::AlreadyApplied(info) => {
            for line in info.lines() {
                say!(ctx, "{line}");
            }
            say!(
                ctx,
                "Everything in this changes file is on the target already. There is nothing to apply, and the file can be discarded."
            );
            return Ok(0);
        }
        Pending::Ready(info) => info,
    };
    for line in info.lines() {
        say!(ctx, "{line}");
    }
    changes::check_through(&target.device, changes_path, &identity)?;

    say!(
        ctx,
        "Target: {}, {}",
        target.description,
        size::format(target.device.len())
    );
    say!(
        ctx,
        "Changes: {} blocks ({} max touched bytes).",
        info.changed_blocks,
        size::format(info.changed_bytes)
    );
    if info.applied_blocks > 0 {
        say!(
            ctx,
            "This continues where the interrupted attempt stopped. The backup below is of the target as it is now. If you still have the one from the first attempt, keep it too: it holds the drive as it was."
        );
    }
    say!(
        ctx,
        "A verified full-disk backup will be created at {}.",
        backup_absolute.display()
    );
    say!(
        ctx,
        "Keep that backup on a different physical drive. Do not unplug the Xbox drive during application or verification."
    );
    if !confirm(ctx, &target, a.get("confirm"), a.has("yes")) {
        say!(ctx, "Not confirmed; no backup or disk changes were made.");
        return Ok(1);
    }

    let backup_check = backup::check_destination(backup_path, target.device.len(), fx_platform::destination_info);
    if let Some(problem) = backup_check.problem {
        return Err(CliError::Usage(problem));
    }
    if let Some(warning) = backup_check.warning.as_deref() {
        say!(ctx, "Backup destination warning: {warning}");
    }
    let request = ApplyRequest {
        changes: changes_path,
        backup: backup_path,
        identity: &identity,
        target_name: spec,
        sparse: backup_check.sparse,
    };
    let cancel = ctx.cancel.clone();
    let mut printer = ConsoleProgress::new(ctx);
    let applied = changes::apply(&target.device, &request, &cancel, |step| match step {
        ApplyStep::Progress(progress) => printer.report(progress),
        ApplyStep::BackedUp(saved) => {
            say!(
                printer.ctx,
                "Pre-apply backup saved and verified: {}",
                saved.path.display()
            );
            say!(printer.ctx, "Backup SHA-256: {}", saved.sha256);
        }
        ApplyStep::Written { bytes } => say!(
            printer.ctx,
            "Applied {} to the target. Running fsck on the physical target...",
            size::format(bytes)
        ),
        ApplyStep::CacheKept => say!(
            printer.ctx,
            "This system can't be told to forget what it remembers of the drive, so the check below may be answered from memory."
        ),
        ApplyStep::Checked {
            partition,
            errors,
            warnings,
        } => say!(printer.ctx, "  {partition}: {errors} error(s), {warnings} warning(s)"),
    })?;
    say!(
        ctx,
        "Applied and checked successfully. The changes file was kept at {}.",
        changes_full.display()
    );
    say!(ctx, "Pre-apply backup: {}", applied.backup.display());
    Ok(0)
}

fn undo(args: &[String], ctx: &mut Context) -> Outcome {
    let a = Args::parse(args, &TargetOptions::values(&["confirm"]))?;
    a.reject_unknown(&TargetOptions::known(&["confirm", "yes"]))?;
    let options = TargetOptions::from_args(&a)?;
    if options.diff.is_some() || options.cutname || options.offset.is_some() || options.size.is_some() {
        return Err(CliError::Usage(
            "diff undo always works on the complete device recorded in the changes file; --diff, --cutname, --offset and --size don't apply".into(),
        ));
    }
    let spec = a.require(0, "target disk or image")?;
    let changes_path = Path::new(a.require(1, "changes file")?);
    let backup_path = Path::new(a.require(2, "backup made before applying")?);
    for path in [changes_path, backup_path] {
        if !path.is_file() {
            return Err(CliError::Usage(format!("can't find {}", path.display())));
        }
    }

    // the same rules as for applying: not a system disk, nor one with mounted volumes
    let target = Target::open(spec, true, false)?;
    let identity = target.identity();
    let plan = changes::inspect_undo(&target.device, changes_path, backup_path, &identity)?;
    if plan.restore.is_empty() {
        say!(
            ctx,
            "There is nothing to undo: every block these changes touch is as it was before them."
        );
        return Ok(0);
    }
    say!(
        ctx,
        "Target: {}, {}",
        target.description,
        size::format(target.device.len())
    );
    say!(
        ctx,
        "Copying back {} blocks ({} at most) from {}; {} are as they were already.",
        plan.restore.len(),
        size::format(plan.restore.len() as u64 * fx_core::overlay::BLOCK),
        backup_path.display(),
        plan.already_original
    );
    say!(
        ctx,
        "Do not unplug the Xbox drive while it is being written and checked."
    );
    if !confirm(ctx, &target, a.get("confirm"), a.has("yes")) {
        say!(ctx, "Not confirmed; nothing was written.");
        return Ok(1);
    }

    let mut with_errors = 0usize;
    let done = changes::undo(
        &target.device,
        changes_path,
        backup_path,
        &identity,
        |step| match step {
            UndoStep::Written { bytes } => say!(ctx, "Copied back {}. Checking the drive...", size::format(bytes)),
            UndoStep::CacheKept => say!(
                ctx,
                "This system can't be told to forget what it remembers of the drive, so the check below may be answered from memory."
            ),
            UndoStep::Checked {
                partition,
                errors,
                warnings,
            } => {
                with_errors += usize::from(errors > 0);
                say!(ctx, "  {partition}: {errors} error(s), {warnings} warning(s)");
            }
        },
    )?;
    say!(
        ctx,
        "Undone: {} blocks are as they were before the changes. The changes file and the backup were kept.",
        done.blocks
    );
    Ok(if with_errors > 0 { 1 } else { 0 })
}
