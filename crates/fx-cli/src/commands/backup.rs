use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use fx_core::Error;
use fx_core::backup::{self, BackupOptions, RestoreOptions};
use fx_core::device::{Device, FileDevice};
use fx_core::rescue::{self, Phase, RescueOptions};
use fx_core::size;
use fx_core::xbox360::{scanner, security};
use fx_platform::KeepAwake;

use super::{ConsoleProgress, confirm};
use crate::args::Args;
use crate::target::Target;
use crate::{CliError, Context, Outcome, say};

// backup <disk:N | image> <file> [--no-verify] [--no-sparse] [--tolerate-read-errors [--max-unreadable SIZE]]
pub fn backup(args: &[String], ctx: &mut Context) -> Outcome {
    let a = Args::parse(args, &["max-unreadable"])?;
    a.reject_unknown(&["no-verify", "no-sparse", "tolerate-read-errors", "max-unreadable"])?;
    let max_unreadable_run = max_unreadable(&a)?;
    let spec = a.require(0, "drive to back up (disk:N or an image file)")?;
    let file = Path::new(a.require(1, "file to save the backup in")?);

    let source = Target::open(spec, false, false)?;
    let length = source.device.len();

    let check = backup::check_destination(file, length, fx_platform::destination_info);
    if let Some(problem) = check.problem {
        return Err(CliError::Usage(problem));
    }

    say!(ctx, "{}, {}", source.description, size::format(length));
    say!(ctx, "saving to {}", std::path::absolute(file)?.display());
    if let Some(warning) = check.warning {
        say!(ctx, "{warning}");
    }

    let options = BackupOptions {
        verify: !a.has("no-verify"),
        sparse: !a.has("no-sparse"),
        tolerate_read_errors: a.has("tolerate-read-errors"),
        max_unreadable_run,
    };
    let _awake = KeepAwake::new("Backing up a drive");
    let cancel = ctx.cancel.clone();
    let outcome = backup::create(
        source.device.as_ref(),
        file,
        &options,
        &mut ConsoleProgress::new(ctx),
        &cancel,
    );
    match outcome {
        Ok(result) => {
            say!(
                ctx,
                "Done. {} saved, taking {} on disk{}.",
                size::format(result.length),
                size::format(result.size_on_disk),
                if result.verified { ", read back and checked" } else { "" }
            );
            say!(ctx, "SHA-256 {}", result.sha256);
            if result.verified && !result.read_back_uncached {
                say!(ctx, "{CACHE_NOTE}");
            }
            if result.unreadable_ranges > 0 {
                say!(
                    ctx,
                    "WARNING: incomplete backup. {} unreadable range(s), {} replaced with zeroes. Report: {}",
                    result.unreadable_ranges,
                    size::format(result.unreadable_bytes),
                    fx_core::backup::bad_sectors_path(&result.path).display()
                );
                say!(
                    ctx,
                    "Do not restore this image unless you accept the missing data. Restore refuses it by default."
                );
            }
            Ok(0)
        }
        Err(Error::Cancelled) => {
            say!(ctx, "Stopped, the partly written backup was deleted.");
            Ok(1)
        }
        Err(other) => Err(other.into()),
    }
}

// restore <file> <disk:N | image> [--keep-header] [--no-verify] [--confirm "disk 4"] [--yes] [--allow-pc-disk]
pub fn restore(args: &[String], ctx: &mut Context) -> Outcome {
    let a = Args::parse(args, &["confirm"])?;
    a.reject_unknown(&[
        "no-verify",
        "yes",
        "confirm",
        "allow-pc-disk",
        "keep-header",
        "allow-incomplete",
    ])?;
    let file = Path::new(a.require(0, "backup file")?);
    let spec = a.require(1, "drive to restore to (disk:N or an image file)")?;
    if !file.is_file() {
        return Err(CliError::Usage(format!("can't find the backup \"{}\"", file.display())));
    }
    let length = fs::metadata(file)?.len();

    // restoring into an image file that isn't there yet just makes it
    let fresh = fx_platform::parse_disk_spec(spec).is_none() && !Path::new(spec).exists();
    let keep = a.has("keep-header");
    if keep && fresh {
        return Err(CliError::Usage(
            "a new file has no security sector of its own to keep".into(),
        ));
    }
    if fresh {
        FileDevice::create_image(spec, length, true)?;
    }

    let target = match Target::open(spec, true, a.has("allow-pc-disk")) {
        Ok(target) => target,
        Err(err) => {
            if fresh {
                let _ = fs::remove_file(spec);
            }
            return Err(err);
        }
    };

    if target.usb {
        return Err(CliError::Failed(
            "a backup can't be restored onto the files of a USB drive. Restore it to a disk or an image file.".into(),
        ));
    }

    let started = Arc::new(AtomicBool::new(false));
    let outcome = restore_into(&a, ctx, &target, file, length, fresh, keep, &started);
    drop(target);

    match outcome {
        Err(CliError::Cancelled) => {
            if fresh {
                let _ = fs::remove_file(spec);
            }
            say!(
                ctx,
                "{}",
                if fresh {
                    "Stopped, the partly written image was deleted."
                } else if started.load(Ordering::Relaxed) {
                    "Stopped part way. The drive now holds a partial copy and won't work until it is restored again."
                } else {
                    "Stopped before anything was written."
                }
            );
            Ok(1)
        }
        Err(other) => {
            if fresh {
                let _ = fs::remove_file(spec);
            }
            Err(other)
        }
        Ok(code) => Ok(code),
    }
}

#[allow(clippy::too_many_arguments)]
fn restore_into(
    a: &Args,
    ctx: &mut Context,
    target: &Target,
    file: &Path,
    length: u64,
    fresh: bool,
    keep: bool,
    started: &Arc<AtomicBool>,
) -> Outcome {
    let target_length = target.device.len();
    if length > target_length {
        return Err(CliError::Usage(format!(
            "the backup is {} and {} is only {}. A drive has to be at least as big as the one that was backed up.",
            size::format(length),
            target.description,
            size::format(target_length)
        )));
    }

    if keep {
        let image = FileDevice::open(file, false)?;
        if let Some(problem) = security::keep_problem_for(&image, target.device.as_ref())? {
            return Err(CliError::Usage(problem));
        }
    }

    // the same size and the whole image gives the same drive, anything else is looked at
    if keep || length != target_length {
        let image: Device = Arc::new(FileDevice::open(file, false)?);
        if let Some(problem) = scanner::restore_problem(&image, keep.then_some(&target.device), target_length)? {
            return Err(CliError::Usage(problem));
        }
    }

    say!(ctx, "{}, {}", target.description, size::format(target_length));
    let full = std::path::absolute(file)?;
    if !fresh {
        if keep {
            say!(
                ctx,
                "Everything on it except its own first {} (the security sector) will be overwritten with {} ({}).",
                size::format(security::HEADER_LENGTH),
                full.display(),
                size::format(length)
            );
        } else {
            say!(
                ctx,
                "Everything on it will be overwritten with {} ({}).",
                full.display(),
                size::format(length)
            );
        }
        if backup::read_checksum(&full).is_none() {
            say!(
                ctx,
                "WARNING: there is no checksum beside that file, so it can't be checked for damage, nor told whether it was ever finished."
            );
        }
        if !confirm(ctx, target, a.get("confirm"), a.has("yes")) {
            say!(ctx, "Not confirmed, nothing was changed.");
            return Ok(1);
        }
    }

    let flag = Arc::clone(started);
    let options = RestoreOptions {
        verify: !a.has("no-verify"),
        skip_first_bytes: if keep { security::HEADER_LENGTH } else { 0 },
        allow_incomplete: a.has("allow-incomplete"),
        writing_started: Some(Box::new(move || flag.store(true, Ordering::Relaxed))),
    };
    let _awake = KeepAwake::new("Restoring a drive");
    let cancel = ctx.cancel.clone();
    let result = backup::restore(
        file,
        target.device.as_ref(),
        options,
        &mut ConsoleProgress::new(ctx),
        &cancel,
    )?;

    say!(
        ctx,
        "Done. {} written{}.",
        size::format(result.length - result.skipped),
        if result.verified { ", read back and checked" } else { "" }
    );
    if result.verified && !result.read_back_uncached {
        say!(ctx, "{CACHE_NOTE}");
    }
    if result.skipped > 0 {
        say!(
            ctx,
            "The first {} of the drive, with its own security sector, was left as it was.",
            size::format(result.skipped)
        );
    }
    if fx_core::backup::is_incomplete_backup(file) {
        say!(
            ctx,
            "WARNING: this backup was marked incomplete and restored only because --allow-incomplete was specified. What was never copied or couldn't be read is zeros."
        );
    }
    if !result.checksum_file_used {
        say!(
            ctx,
            "There was no .sha256 file beside the backup, so the backup itself couldn't be checked for damage."
        );
    }
    Ok(0)
}

/// Said when a check couldn't be made to read from the drive itself.
const CACHE_NOTE: &str = "This system can't be told to forget what it remembers of the drive, so the read back may have come from memory and not from the drive itself.";

/// `--max-unreadable SIZE`: how much in a row may be unreadable before a tolerant copy gives up.
/// It only means something together with `--tolerate-read-errors`, so that is required.
// rescue <disk:N | image> <file> [--map FILE] [--retries N] [--reverse]
pub fn rescue(args: &[String], ctx: &mut Context) -> Outcome {
    let a = Args::parse(args, &["map", "retries"])?;
    a.reject_unknown(&["map", "retries", "reverse"])?;
    let spec = a.require(0, "drive to rescue (disk:N or an image file)")?;
    let file = Path::new(a.require(1, "image to copy it into")?);
    let map = match a.get("map") {
        Some(path) => PathBuf::from(path),
        None => {
            let mut name = file.as_os_str().to_os_string();
            name.push(".map");
            PathBuf::from(name)
        }
    };
    let retries = match a.get("retries") {
        Some(text) => text
            .parse::<u32>()
            .map_err(|_| CliError::Usage(format!("--retries takes a number of passes, not \"{text}\"")))?,
        None => 0,
    };

    // only ever read
    let source = Target::open(spec, false, false)?;
    let length = source.device.len();
    say!(ctx, "{}, {}", source.description, size::format(length));
    say!(
        ctx,
        "image {}, map {}",
        std::path::absolute(file)?.display(),
        map.display()
    );
    if map.exists() {
        say!(ctx, "going on with what the map says is left");
    } else {
        let check = backup::check_destination(file, length, fx_platform::destination_info);
        if let Some(problem) = check.problem {
            return Err(CliError::Usage(problem));
        }
        if let Some(warning) = check.warning {
            say!(ctx, "{warning}");
        }
    }

    let _awake = KeepAwake::new("Rescuing a drive");
    let cancel = ctx.cancel.clone();
    let mut last = None::<(Phase, u32, Instant)>;
    let options = RescueOptions {
        retries,
        reverse: a.has("reverse"),
    };
    let done = rescue::rescue(source.device.as_ref(), file, &map, options, &cancel, &mut |state| {
        // a line when something new starts, and otherwise every few seconds
        let due = last.is_none_or(|(phase, pass, at)| {
            phase != state.phase || pass != state.pass || at.elapsed() >= Duration::from_secs(5)
        });
        if due {
            last = Some((state.phase, state.pass, Instant::now()));
            let percent = |bytes: u64| 100.0 * bytes as f64 / state.size.max(1) as f64;
            if state.phase == Phase::Finished {
                say!(
                    ctx,
                    "computing the SHA-256 of the image: {:.0}%",
                    percent(state.position)
                );
            } else {
                say!(
                    ctx,
                    "{} (pass {}) at {:.1}%: {} rescued ({:.2}%), {} bad, {} still to look at",
                    state.phase.name(),
                    state.pass,
                    percent(state.position),
                    size::format(state.rescued),
                    percent(state.rescued),
                    size::format(state.bad),
                    size::format(state.pending)
                );
            }
        }
    });
    let done = match done {
        Ok(done) => done,
        Err(Error::Cancelled) => {
            say!(ctx, "Stopped. The map is saved; run the same command to go on.");
            return Err(CliError::Cancelled);
        }
        Err(err) => return Err(err.into()),
    };

    say!(ctx, "SHA-256 {}", done.sha256);
    if done.bad == 0 {
        say!(ctx, "Done. All of {} was rescued.", size::format(done.size));
        return Ok(0);
    }
    say!(
        ctx,
        "Done, but {} couldn't be read, in {} area(s), and is zeros in the image ({} rescued). List: {}",
        size::format(done.bad),
        done.bad_areas,
        size::format(done.rescued),
        backup::bad_sectors_path(file).display()
    );
    say!(
        ctx,
        "--retries N asks for the bad sectors again. restore refuses this image unless you accept the missing data."
    );
    Ok(1)
}

pub(crate) fn max_unreadable(a: &Args) -> Result<u64, CliError> {
    let Some(text) = a.get("max-unreadable") else {
        return Ok(fx_core::backup::MAX_UNREADABLE_RUN);
    };
    if !a.has("tolerate-read-errors") {
        return Err(CliError::Usage(
            "--max-unreadable only means something with --tolerate-read-errors".into(),
        ));
    }
    let size = crate::parse_size(text)?;
    if size < 512 {
        return Err(CliError::Usage("--max-unreadable has to be at least 512 bytes".into()));
    }
    Ok(size)
}
