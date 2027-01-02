//! Getting deleted files out of a volume into a folder of this computer. Nothing here writes to
//! the volume.

use std::fs::{self, OpenOptions};
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};

use crate::copy::Cancel;
use crate::error::Result;
use crate::fatx::{DeletedEntry, FatxVolume};

/// What happened to one file, said as soon as it has happened.
#[derive(Debug)]
pub enum Step<'a> {
    Written {
        entry: &'a DeletedEntry,
        target: &'a Path,
        bytes: u64,
    },
    Failed {
        entry: &'a DeletedEntry,
        error: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Extracted {
    pub files: u64,
    pub failed: u64,
    pub bytes: u64,
    /// The list, written next to the files, of what each one is worth.
    pub report: PathBuf,
}

/// A piece of a path as a name on this computer. A name can be made of dots, which would climb
/// out of the folder, and Windows doesn't take names that end in a dot or a space, or ones that
/// are devices. FATX doesn't allow slashes or colons, but what is read from a damaged or made-up
/// drive may have them.
pub(crate) fn host_component(name: &str) -> String {
    let name = &name.replace(['/', '\\', ':', '\0'], "_");
    let trimmed = name.trim_end_matches(['.', ' ']);
    if trimmed.is_empty() {
        return format!("_{}_", name.replace(' ', "_"));
    }
    let stem = trimmed.split('.').next().unwrap_or("").to_ascii_uppercase();
    let reserved = matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || (stem.len() == 4
            && (stem.starts_with("COM") || stem.starts_with("LPT"))
            && stem.ends_with(|c: char| c.is_ascii_digit() && c != '0'));
    let mut safe = if reserved {
        format!("_{trimmed}")
    } else {
        trimmed.to_string()
    };
    if trimmed.len() != name.len() {
        safe.push('_');
    }
    safe
}

/// Where in `root` a path on the drive goes, and a name that isn't taken if the one it has is.
fn host_path(root: &Path, drive_path: &str, is_folder: bool) -> PathBuf {
    let mut path = root.to_path_buf();
    for part in drive_path.split('\\').filter(|p| !p.is_empty()) {
        path.push(host_component(part));
    }
    if is_folder {
        return path;
    }
    let mut candidate = path.clone();
    let mut n = 2;
    while candidate.exists() {
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let (stem, ext) = match name.rfind('.') {
            Some(dot) if dot > 0 => (&name[..dot], &name[dot..]),
            _ => (name.as_str(), ""),
        };
        candidate = path.with_file_name(format!("{stem} ({n}){ext}"));
        n += 1;
    }
    candidate
}

/// Writes what can be read of `entries` into `folder`, with the folders they were in, and a
/// report that says how sure the guess for each is. `notes` are the ones the search gave. No
/// file that is there is written over. One that can't be written is reported and the rest go on.
/// Cancelling stops between one file and the next, and what was written by then stays.
pub fn deleted(
    volume: &FatxVolume,
    notes: &[String],
    entries: &[&DeletedEntry],
    folder: &Path,
    cancel: &Cancel,
    mut on_step: impl FnMut(Step<'_>),
) -> Result<Extracted> {
    fs::create_dir_all(folder)?;
    let mut report = String::new();
    report.push_str("What was found as deleted, and how sure the guess for each is.\n");
    report.push_str("intact: its clusters are free and in one run. scattered and contested may be partly wrong.\n\n");
    for note in notes {
        report.push_str(&format!("note: {note}\n"));
    }

    let (mut done, mut failed, mut bytes) = (0u64, 0u64, 0u64);
    for &entry in entries.iter().filter(|e| e.chances.can_be_read()) {
        cancel.check()?;
        let line_start = format!(
            "{:<9} {:>10} {}  {}",
            entry.chances.name(),
            if entry.is_folder {
                "<folder>".into()
            } else {
                entry.size.to_string()
            },
            entry.modified.to_string().chars().take(16).collect::<String>(),
            entry.path
        );
        if entry.is_folder {
            let made = fs::create_dir_all(host_path(folder, &entry.path, true));
            report.push_str(&format!("{line_start}\\\n"));
            if let Err(err) = made {
                failed += 1;
                on_step(Step::Failed {
                    entry,
                    error: err.to_string(),
                });
            }
            continue;
        }

        let target = host_path(folder, &entry.path, false);
        let result = (|| -> Result<u64> {
            if let Some(parent) = target.parent() {
                fs::create_dir_all(parent)?;
            }
            let file = OpenOptions::new().write(true).create_new(true).open(&target)?;
            let mut out = BufWriter::new(file);
            let written = volume.read_deleted(entry, &mut out);
            let finished = written.and_then(|n| out.flush().map(|()| n).map_err(Into::into));
            match finished {
                Ok(n) => Ok(n),
                Err(err) => {
                    drop(out);
                    let _ = fs::remove_file(&target);
                    Err(err)
                }
            }
        })();
        match result {
            Ok(n) => {
                done += 1;
                bytes += n;
                on_step(Step::Written {
                    entry,
                    target: &target,
                    bytes: n,
                });
                report.push_str(&format!("{line_start}\n"));
                if !entry.why.is_empty() {
                    report.push_str(&format!("            {}\n", entry.why));
                }
                if let (Some(first), Some(last)) = (entry.clusters.first(), entry.clusters.last()) {
                    report.push_str(&format!(
                        "            {} clusters, from {first} to {last}\n",
                        entry.clusters.len()
                    ));
                }
            }
            Err(err) => {
                failed += 1;
                let error = err.to_string();
                report.push_str(&format!("{line_start}\n            not written: {error}\n"));
                on_step(Step::Failed { entry, error });
            }
        }
    }

    let report_path = unique_report(folder);
    fs::write(&report_path, report)?;
    Ok(Extracted {
        files: done,
        failed,
        bytes,
        report: report_path,
    })
}

fn unique_report(folder: &Path) -> PathBuf {
    let mut path = folder.join("recovery-report.txt");
    let mut n = 2;
    while path.exists() {
        path = folder.join(format!("recovery-report ({n}).txt"));
        n += 1;
    }
    path
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_that_would_climb_out_of_the_folder_or_that_windows_refuses_are_made_safe() {
        assert_eq!(host_component("save.dat"), "save.dat");
        assert_eq!(host_component("My Game"), "My Game");
        assert_eq!(host_component(".."), "_.._");
        assert_eq!(host_component("."), "_._");
        assert_eq!(host_component("trailing. "), "trailing_");
        assert_eq!(host_component("CON"), "_CON");
        assert_eq!(host_component("nul.txt"), "_nul.txt");
        assert_eq!(host_component("COM1"), "_COM1");
        // what only looks like a device is left as it is
        assert_eq!(host_component("COM0"), "COM0");
        assert_eq!(host_component("CONSOLE"), "CONSOLE");
        assert_eq!(host_component("COM10"), "COM10");
        assert_eq!(host_component("../../x"), ".._.._x");
        assert_eq!(host_component("C:\\x"), "C__x");
    }

    #[test]
    fn a_path_on_the_drive_goes_under_the_folder_and_never_over_a_file_that_is_there() {
        let dir = tempfile::tempdir().unwrap();
        let first = host_path(dir.path(), "\\Games\\save.dat", false);
        assert_eq!(first, dir.path().join("Games").join("save.dat"));
        fs::create_dir_all(first.parent().unwrap()).unwrap();
        fs::write(&first, b"x").unwrap();
        let second = host_path(dir.path(), "\\Games\\save.dat", false);
        assert_eq!(second, dir.path().join("Games").join("save (2).dat"));
        fs::write(&second, b"x").unwrap();
        assert_eq!(
            host_path(dir.path(), "\\Games\\save.dat", false),
            dir.path().join("Games").join("save (3).dat")
        );
        // a folder that is there is just used, and a name with no dot gets its number at the end
        assert_eq!(host_path(dir.path(), "\\Games", true), dir.path().join("Games"));
        fs::write(dir.path().join("README"), b"x").unwrap();
        assert_eq!(host_path(dir.path(), "\\README", false), dir.path().join("README (2)"));
        // and nothing can climb out
        assert_eq!(
            host_path(dir.path(), "\\..\\x", false),
            dir.path().join("_.._").join("x")
        );
    }
}
