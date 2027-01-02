use std::path::{Path, PathBuf};

use fx_core::extract::{self, Step};
use fx_core::fatx::{Deleted, DeletedEntry, FindOptions, Recoverability, RestoreOptions};
use fx_core::size;

use crate::args::Args;
use crate::target::{Session, TargetOptions, split_partition};
use crate::{CliError, Context, Outcome, say};

/// How deleted files are to be guessed, from the options `recover` and `mount --deleted` share.
pub(crate) fn find_options(a: &Args) -> Result<FindOptions, CliError> {
    if a.has("leaked-as-free") && a.has("no-leaked-chains") {
        return Err(CliError::Usage(
            "--leaked-as-free counts leaked clusters as free and --no-leaked-chains keeps them apart, choose one"
                .into(),
        ));
    }
    Ok(FindOptions {
        adopt_leaked_chains: !a.has("no-leaked-chains"),
        leaked_are_free: a.has("leaked-as-free"),
        newer_first: a.has("by-date"),
    })
}

/// Looks for what was deleted on a partition, and says how sure it is of each, gets it out to a
/// folder of this computer, or puts it back where it was. Only `--restore` writes to the drive.
pub fn recover(args: &[String], ctx: &mut Context) -> Outcome {
    let a = Args::parse(args, &TargetOptions::values(&["extract", "path"]))?;
    a.reject_unknown(&TargetOptions::known(&[
        "extract",
        "path",
        "only-intact",
        "all",
        "no-leaked-chains",
        "leaked-as-free",
        "by-date",
        "restore",
        "uncertain",
        "allow-pc-disk",
    ]))?;
    let spec = a.require(0, "target")?;
    let opts = TargetOptions::from_args(&a)?;
    let (partition, _) = split_partition(a.positional.get(1..).unwrap_or_default());
    let extract = match a.get("extract") {
        Some(folder) => Some(PathBuf::from(folder)),
        None if a.has("extract") => return Err(CliError::Usage("--extract needs a folder".into())),
        None => None,
    };
    let only = a.get("path").map(str::to_lowercase);
    if only.is_none() && a.has("path") {
        return Err(CliError::Usage("--path needs some text to look for in the path".into()));
    }

    let how = find_options(&a)?;
    let restoring = a.has("restore");
    let uncertain = a.has("uncertain");
    if restoring && extract.is_some() {
        return Err(CliError::Usage(
            "--restore puts files back on the drive and --extract copies them to this computer, choose one".into(),
        ));
    }
    if uncertain && !restoring {
        return Err(CliError::Usage("--uncertain only goes with --restore".into()));
    }

    let mut session = Session::open_with(spec, partition.as_deref(), restoring, a.has("allow-pc-disk"), &opts)?;
    opts.announce(ctx, restoring);
    say!(
        ctx,
        "looking for deleted files in {} ({})...",
        session.partition.name(),
        size::format(session.partition.length())
    );
    let found = session.volume.find_deleted(how)?;
    say!(
        ctx,
        "  note    this is worked out from what the deleted entries still say, the intact ones too: check what comes out"
    );
    for note in &found.notes {
        say!(ctx, "  note    {note}");
    }

    let shown: Vec<&DeletedEntry> = found
        .entries
        .iter()
        .filter(|e| only.as_ref().is_none_or(|text| e.path.to_lowercase().contains(text)))
        .filter(|e| a.has("all") || e.chances.can_be_read())
        .filter(|e| !a.has("only-intact") || e.chances == Recoverability::Intact)
        .collect();

    let totals = |which: Recoverability| found.entries.iter().filter(|e| e.chances == which).count();
    if found.entries.is_empty() {
        say!(ctx, "No deleted files were found.");
        return Ok(0);
    }
    say!(
        ctx,
        "{} deleted: {} intact, {} scattered, {} contested, {} lost",
        found.entries.len(),
        totals(Recoverability::Intact),
        totals(Recoverability::Scattered),
        totals(Recoverability::Contested),
        totals(Recoverability::Lost)
    );

    if let Some(folder) = extract {
        return extract_to(ctx, &session, &found, &shown, &folder);
    }
    if restoring {
        return restore_in_place(ctx, &mut session, &found, &shown, uncertain);
    }

    for entry in &shown {
        list_entry(ctx, entry);
    }
    let hidden = found.entries.len() - found.entries.iter().filter(|e| e.chances.can_be_read()).count();
    if hidden > 0 && !a.has("all") {
        say!(ctx, "({hidden} more can't be recovered, --all lists them)");
    }
    if shown
        .iter()
        .any(|e| e.chances != Recoverability::Intact && e.chances.can_be_read())
    {
        say!(
            ctx,
            "What is scattered or contested may be partly wrong. --extract FOLDER gets them out to look at."
        );
    }
    Ok(0)
}

fn when(entry: &DeletedEntry) -> String {
    entry.modified.to_string().chars().take(16).collect()
}

fn list_entry(ctx: &mut Context, entry: &DeletedEntry) {
    let size = if entry.is_folder {
        "<folder>".to_string()
    } else {
        size::format(entry.size)
    };
    say!(
        ctx,
        "  {:<9} {:>9}  {}  {}{}",
        entry.chances.name(),
        size,
        when(entry),
        entry.path,
        if entry.is_folder { "\\" } else { "" }
    );
    if !entry.why.is_empty() {
        say!(ctx, "              {}", entry.why);
    }
}

fn extract_to(
    ctx: &mut Context,
    session: &Session,
    found: &Deleted,
    shown: &[&DeletedEntry],
    folder: &Path,
) -> Outcome {
    let cancel = ctx.cancel.clone();
    let done = extract::deleted(
        &session.volume,
        &found.notes,
        shown,
        folder,
        &cancel,
        |step| match step {
            Step::Written { entry, target, bytes } => say!(
                ctx,
                "  {:<9} {}  ({})",
                entry.chances.name(),
                target.display(),
                size::format(bytes)
            ),
            Step::Failed { entry, error } => say!(ctx, "  failed  {}: {error}", entry.path),
        },
    )?;
    say!(
        ctx,
        "{} file{} recovered ({}), {} failed. The list of what each one is worth is in {}",
        done.files,
        if done.files == 1 { "" } else { "s" },
        size::format(done.bytes),
        done.failed,
        done.report.display()
    );
    if shown
        .iter()
        .any(|e| e.chances.can_be_read() && e.chances != Recoverability::Intact)
    {
        say!(
            ctx,
            "Check the ones that aren't intact before relying on them: they may be partly somebody else's data."
        );
    }
    Ok(if done.failed > 0 { 1 } else { 0 })
}

/// Puts what is in `shown` back where it was, and then reads the volume through to see that
/// nothing is wrong with it.
fn restore_in_place(
    ctx: &mut Context,
    session: &mut Session,
    found: &Deleted,
    shown: &[&DeletedEntry],
    uncertain: bool,
) -> Outcome {
    let good_enough = |e: &DeletedEntry| e.chances.can_be_read() && (uncertain || e.chances == Recoverability::Intact);
    let wanted: Vec<usize> = found
        .entries
        .iter()
        .enumerate()
        .filter(|(_, e)| good_enough(e) && shown.iter().any(|s| std::ptr::eq(*s, *e)))
        .map(|(i, _)| i)
        .collect();
    let left_for_asking = shown
        .iter()
        .filter(|e| e.chances.can_be_read() && !good_enough(e))
        .count();
    let unsure = || format!("{left_for_asking} more are scattered or contested, --uncertain puts those back too");
    if wanted.is_empty() {
        say!(ctx, "There is nothing to put back.");
        if left_for_asking > 0 {
            say!(ctx, "({})", unsure());
        }
        return Ok(0);
    }

    let done = session
        .volume
        .restore_deleted(found, &wanted, RestoreOptions { uncertain }, |_, _| {});
    let done = session.volume.finish_writes(done)?;
    for item in &done.items {
        let slash = if item.is_folder { "\\" } else { "" };
        match &item.skipped {
            None => say!(ctx, "  restored  {}{slash}", item.path),
            Some(why) => say!(ctx, "  skipped   {}{slash}: {why}", item.path),
        }
        if let Some(note) = &item.note {
            say!(ctx, "            {note}");
        }
    }
    say!(ctx, "{} put back, {} skipped", done.restored(), done.skipped());
    if left_for_asking > 0 {
        say!(ctx, "({})", unsure());
    }

    let report = session.volume.check(false, |_| {})?;
    if report.errors() > 0 {
        say!(
            ctx,
            "The check afterwards found {} error(s). Run fsck to see them before writing anything else.",
            report.errors()
        );
        return Ok(1);
    }
    say!(ctx, "The volume checks without errors.");
    Ok(if done.skipped() > 0 { 1 } else { 0 })
}
