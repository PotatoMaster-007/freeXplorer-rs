use std::collections::HashSet;

use super::name;
use super::node::{Listing, NodeId};
use super::repair::{Break, Broken, Finding, MAX_FINDINGS, Problem};
use super::volume::{FatxVolume, MAX_ENTRIES_PER_DIRECTORY};
use crate::error::Result;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Severity {
    Info,
    Warning,
    Error,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FsckIssue {
    pub severity: Severity,
    pub message: String,
}

#[derive(Debug, Default, Clone)]
pub struct FsckReport {
    pub issues: Vec<FsckIssue>,
    pub directories: u64,
    pub files: u64,
    pub file_bytes: u64,
    pub used_clusters: u64,
    pub orphan_clusters: u64,
    pub fixed_clusters: u64,
    /// The FAT was left alone (`check_without_fat`), so chains, sizes and leaked clusters
    /// weren't looked at.
    pub fat_skipped: bool,
    // Keep aggregate counts independently of the bounded issue list. Safety decisions such
    // as whether orphan clusters may be released must not depend on which issues were retained.
    error_count: usize,
    warning_count: usize,
}

impl FsckReport {
    pub fn errors(&self) -> usize {
        self.error_count
    }

    pub fn warnings(&self) -> usize {
        self.warning_count
    }

    pub fn is_clean(&self) -> bool {
        self.errors() == 0 && self.warnings() == 0
    }

    fn add(&mut self, severity: Severity, message: String) {
        // Keep exact totals even after truncating the human-readable issue list. Callers use
        // these counters to decide whether a repair is safe.
        match severity {
            Severity::Error => self.error_count += 1,
            Severity::Warning => self.warning_count += 1,
            Severity::Info => {}
        }
        // a damaged volume can produce millions of these, keep the report readable
        if self.issues.len() < 500 {
            self.issues.push(FsckIssue { severity, message });
        } else if self.issues.len() == 500 {
            self.issues.push(FsckIssue {
                severity: Severity::Info,
                message: "more problems found, not listing them all".into(),
            });
        }
    }
}

/// Which clusters some chain in the tree was found to own.
pub(super) struct Owned {
    pub(super) bits: Vec<u64>,
    count: u64,
}

impl Owned {
    fn new(cluster_count: u32) -> Owned {
        Owned {
            bits: vec![0u64; (cluster_count as usize + 64) / 64],
            count: 0,
        }
    }

    pub(super) fn test(&self, c: u32) -> bool {
        self.bits[(c >> 6) as usize] & (1u64 << (c & 63)) != 0
    }

    fn mark(&mut self, c: u32) {
        self.bits[(c >> 6) as usize] |= 1u64 << (c & 63);
        self.count += 1;
    }
}

/// What walking the whole tree found: the report, who owns which cluster, and the problems
/// that can be put right, with what a repair needs to know about each.
pub(super) struct Analysis {
    pub(super) report: FsckReport,
    pub(super) owned: Owned,
    pub(super) findings: Vec<Finding>,
    /// How many more there are than fit in `findings`.
    pub(super) omitted: u64,
}

/// How a walk along one chain ended.
pub(super) struct Walked {
    /// How many clusters were followed.
    length: i64,
    /// Why it stopped before the end of the chain, if it did.
    broken: Option<Broken>,
    /// The last cluster, when the chain ends there with a mark a console doesn't take.
    odd_end: Option<u32>,
}

impl Walked {
    fn broken(how: Break, last_good: Option<u32>, at: u32, length: i64) -> Walked {
        Walked {
            length,
            broken: Some(Broken { how, last_good, at }),
            odd_end: None,
        }
    }
}

impl FatxVolume {
    /// A quick look at the first root directory cluster. If the geometry is off, that read
    /// lands somewhere else entirely and you get zeros or file data instead of entries.
    pub(crate) fn root_looks_sane(&mut self) -> bool {
        let mut buffer = vec![0u8; self.geometry.cluster_size as usize];
        let root_cluster = self.nodes[self.root.0].first_cluster;
        let Ok(at) = self.geometry.cluster_offset(root_cluster) else {
            return false;
        };
        if self.device.read_at(at, &mut buffer).is_err() {
            return false;
        }
        for i in 0..self.entries_per_cluster {
            let e = &buffer[i * 64..(i + 1) * 64];
            match e[0] {
                0xFF => return true,  // blank, or the end of the entries
                0x00 => return i > 0, // zeros right at the start is what a misplaced read looks like
                0xE5 => continue,
                _ => {}
            }
            if !self.is_plausible_entry(e) {
                return false;
            }
        }
        true
    }

    /// Whether 64 bytes read as the entry of something that is there.
    fn is_plausible_entry(&self, e: &[u8]) -> bool {
        let len = e[0] as usize;
        (1..=name::MAX_LENGTH).contains(&len)
            && e[2..2 + len].iter().all(|b| (0x20..=0x7E).contains(b))
            && self.read_u32(&e[0x2C..]) <= self.geometry.cluster_count
    }

    /// Whether the root directory holds nothing that reads as one while the allocation table says
    /// there are files. A volume seen with another length than it was formatted for looks like
    /// this: its root is read from where there are zeros or file data. So does a volume formatted
    /// with its root in the wrong place that has been used since.
    ///
    /// One entry that reads well is enough to say no, so a damaged root can still be repaired. A
    /// blank volume says no too, whatever its root holds: there is nothing on it to lose.
    pub(crate) fn root_is_out_of_place(&mut self) -> Result<bool> {
        let root_cluster = self.nodes[self.root.0].first_cluster;
        let mut buffer = vec![0u8; self.geometry.cluster_size as usize];
        self.device
            .read_at(self.geometry.cluster_offset(root_cluster)?, &mut buffer)?;

        let mut garbage = false;
        for (i, e) in buffer.as_chunks::<64>().0.iter().enumerate() {
            match e[0] {
                0xFF => break,
                0x00 => {
                    garbage |= i == 0;
                    break;
                }
                0xE5 => {}
                _ if self.is_plausible_entry(e) => return Ok(false),
                _ => garbage = true,
            }
        }
        if !garbage {
            return Ok(false);
        }

        // is anything in use besides the root itself?
        let last = self.geometry.cluster_count;
        let (mut cluster, mut chain) = (root_cluster, 0u64);
        while (1..=last).contains(&cluster) && chain < MAX_ENTRIES_PER_DIRECTORY as u64 {
            chain += 1;
            cluster = self.fat.get(cluster)?;
        }
        let used = last as u64 - self.fat.count_free(last, |_| {})?;
        Ok(used > chain)
    }

    /// Whether the root directory starts with an entry, deleted or not. A volume opened with the
    /// wrong length reads its root from the wrong place, which can well be blank.
    pub(crate) fn root_has_entries(&mut self) -> bool {
        let root_cluster = self.nodes[self.root.0].first_cluster;
        let mut first = [0u8; 64];
        self.geometry
            .cluster_offset(root_cluster)
            .is_ok_and(|at| self.device.read_at(at, &mut first).is_ok())
            && matches!(first[0] as usize, 1..=name::MAX_LENGTH | 0xE5)
    }

    /// Walks the whole tree and the whole FAT and reports what doesn't add up. With
    /// `free_orphans` set, clusters that are marked used but that no file owns get released.
    /// It re-reads every directory from disk, so handles handed out earlier are stale afterwards.
    ///
    /// Releasing leaked clusters is all this does about damage, and it throws their data away.
    /// `repair` puts right what can be put right and can move leaked clusters into a folder
    /// instead.
    pub fn check(&mut self, free_orphans: bool, mut status: impl FnMut(&str)) -> Result<FsckReport> {
        let Analysis { mut report, owned, .. } = self.analyse(&mut status)?;

        // anything the FAT calls used that nobody owns
        // First discover every orphan without writing. Never free clusters when the walk
        // found structural errors: a directory that could not be read may hide files that
        // own apparently orphaned clusters. A separate discovery pass also means a FAT read
        // error cannot leave a partly-applied repair behind.
        // A bitset keeps memory bounded even if a badly damaged disk has millions of
        // orphaned clusters. Retaining the IDs also lets us finish discovery before writing.
        let (orphan_bits, orphans) = self.orphan_bitmap(&owned)?;
        let fix = free_orphans && !self.read_only && report.errors() == 0;
        if fix {
            for (word_index, &word) in orphan_bits.iter().enumerate() {
                let mut pending = word;
                while pending != 0 {
                    let bit = pending.trailing_zeros() as usize;
                    let c = (word_index * 64 + bit) as u32;
                    self.set_fat(c, 0)?;
                    report.fixed_clusters += 1;
                    pending &= pending - 1;
                }
            }
        }
        report.orphan_clusters = orphans;
        if orphans > 0 {
            let tail = if fix {
                " (released)"
            } else if free_orphans && !self.read_only {
                " (not released because other structural errors make ownership uncertain)"
            } else {
                ""
            };
            report.add(
                Severity::Warning,
                format!("{orphans} clusters are marked used but belong to nothing{tail}"),
            );
        }
        if fix {
            self.fat.flush()?;
        }
        Ok(report)
    }

    /// `check` without judging what the FAT says, for a volume whose FAT is what is damaged
    /// (`fatx`'s `--nofat`). What is left is what the directories say: names, folders and files
    /// with no cluster, clusters outside the volume and sizes no volume could hold. A folder's
    /// chain still has to be followed to list it; when that can't be done, its first cluster is
    /// read alone. Writes nothing.
    pub fn check_without_fat(&mut self, mut status: impl FnMut(&str)) -> Result<FsckReport> {
        let mut report = self.analyse_tree(&mut status, false, HashSet::new())?.report;
        // what was listed from one cluster only mustn't pass for the whole folder afterwards
        for node in &mut self.nodes {
            node.map = None;
            node.children = None;
        }
        report.fat_skipped = true;
        Ok(report)
    }

    /// Walks the whole tree, noting everything that doesn't add up and, for what can be put
    /// right, what a repair needs to know. Writes nothing.
    pub(super) fn analyse(&mut self, status: &mut impl FnMut(&str)) -> Result<Analysis> {
        self.analyse_tree(status, true, HashSet::new())
    }

    /// `analyse` for a repair that has been turned down on some problems: those don't take up
    /// room among the findings again, which lets the ones past the limit be reached.
    pub(super) fn analyse_skipping(
        &mut self,
        status: &mut impl FnMut(&str),
        skip: &HashSet<(String, &'static str)>,
    ) -> Result<Analysis> {
        self.analyse_tree(status, true, skip.clone())
    }

    fn analyse_tree(
        &mut self,
        status: &mut impl FnMut(&str),
        fat: bool,
        skip: HashSet<(String, &'static str)>,
    ) -> Result<Analysis> {
        // Folders are read again from the drive below, so whatever is waiting has to get there
        // first. Without this a file that grew would look like it had its old size, and its
        // clusters like they belonged to nothing.
        self.publish()?;
        self.fat.flush()?;
        let mut report = FsckReport::default();
        let mut owned = Owned::new(self.geometry.cluster_count);
        let mut findings = Findings {
            skip,
            ..Findings::default()
        };

        let root = self.root;
        let mut pending: Vec<NodeId> = vec![root];
        let first = self.nodes[root.0].first_cluster;
        // without walking the chains, this is what stops a folder that is inside itself
        let mut folders_seen = HashSet::from([first]);
        let walked = if fat {
            self.walk("\\", first, &mut owned, &mut report)?
        } else {
            Walked {
                length: 0,
                broken: None,
                odd_end: None,
            }
        };
        if let Some(cluster) = walked.odd_end {
            add_finding(
                &mut findings,
                Finding {
                    entry: root,
                    path: "\\".into(),
                    what: Problem::OddEnd { cluster },
                },
            );
        }
        if let Some(broken) = walked.broken {
            pending.clear();
            // the root has no entry to empty or take out, all that can be done is to cut its chain
            if broken.last_good.is_some() {
                add_finding(
                    &mut findings,
                    Finding {
                        entry: root,
                        path: "\\".into(),
                        what: Problem::BrokenChain {
                            broken,
                            is_folder: true,
                        },
                    },
                );
            }
        }

        while let Some(dir) = pending.pop() {
            let dir_path = self.path_of(dir);
            status(&dir_path);
            report.directories += 1;

            self.nodes[dir.0].map = None;
            self.nodes[dir.0].children = None;
            let listed = match self.child_ids(dir) {
                Ok(children) => Some(children),
                Err(err @ crate::Error::Fatx { .. }) => {
                    // with the FAT not to be trusted, what the first cluster holds is still worth seeing
                    let partial = if fat { None } else { self.list_first_cluster(dir)? };
                    if partial.is_some() {
                        report.add(
                            Severity::Warning,
                            format!("{dir_path}: can't follow it in the FAT ({err}), only its first cluster was read"),
                        );
                    } else {
                        report.add(Severity::Error, format!("{dir_path}: can't read the directory ({err})"));
                        // a folder that can't be read because of what its entries hold can be put right
                        if fat && let Some(why) = self.why_unreadable(dir)? {
                            add_finding(
                                &mut findings,
                                Finding {
                                    entry: dir,
                                    path: dir_path.clone(),
                                    what: Problem::UnreadableFolder {
                                        why,
                                        is_root: dir == root,
                                    },
                                },
                            );
                        }
                    }
                    partial
                }
                Err(other) => return Err(other),
            };
            let Some(children) = listed else { continue };

            let slots = self.listing(dir).slots.len();
            if slots > MAX_ENTRIES_PER_DIRECTORY {
                report.add(
                    Severity::Warning,
                    format!("{dir_path}: has {slots} entries, the console stops at {MAX_ENTRIES_PER_DIRECTORY}"),
                );
            }

            // names are looked up without regard to case, the first of two that match wins
            let mut names = HashSet::new();
            for child in children {
                let path = self.path_of(child);
                let (child_name, is_dir, first_cluster, size) = {
                    let n = &self.nodes[child.0];
                    (n.name.clone(), n.is_directory(), n.first_cluster, n.size)
                };

                if !names.insert(Listing::key(&child_name)) {
                    report.add(
                        Severity::Warning,
                        format!("{path}: another entry in this folder has the same name, only one can be opened by it"),
                    );
                    add_finding(
                        &mut findings,
                        Finding {
                            entry: child,
                            path: path.clone(),
                            what: Problem::DuplicateName,
                        },
                    );
                }

                if !name::is_valid(&child_name) {
                    report.add(
                        Severity::Warning,
                        format!("{path}: the name has characters the console may not like"),
                    );
                }

                if is_dir {
                    if first_cluster == 0 {
                        report.add(Severity::Error, format!("{path}: directory has no cluster"));
                        add_finding(
                            &mut findings,
                            Finding {
                                entry: child,
                                path,
                                what: Problem::FolderWithoutCluster,
                            },
                        );
                        continue;
                    }
                    if !fat {
                        if first_cluster > self.geometry.cluster_count {
                            report.add(
                                Severity::Error,
                                format!("{path}: starts at cluster {first_cluster}, which is outside the volume"),
                            );
                        } else if folders_seen.insert(first_cluster) {
                            pending.push(child);
                        } else {
                            report.add(
                                Severity::Error,
                                format!("{path}: is the same folder as one that was already looked at"),
                            );
                        }
                        continue;
                    }
                    let walked = self.walk(&path, first_cluster, &mut owned, &mut report)?;
                    if let Some(cluster) = walked.odd_end {
                        add_finding(
                            &mut findings,
                            Finding {
                                entry: child,
                                path: path.clone(),
                                what: Problem::OddEnd { cluster },
                            },
                        );
                    }
                    match walked.broken {
                        None => pending.push(child),
                        Some(broken) => add_finding(
                            &mut findings,
                            Finding {
                                entry: child,
                                path,
                                what: Problem::BrokenChain {
                                    broken,
                                    is_folder: true,
                                },
                            },
                        ),
                    }
                    continue;
                }

                report.files += 1;
                report.file_bytes += size;
                let cs = self.geometry.cluster_size as u64;
                let needed = size.div_ceil(cs) as i64;

                if first_cluster == 0 {
                    if size > 0 {
                        report.add(Severity::Error, format!("{path}: has {size} bytes but no clusters"));
                        add_finding(
                            &mut findings,
                            Finding {
                                entry: child,
                                path,
                                what: Problem::FileWithoutClusters { size },
                            },
                        );
                    }
                    continue;
                }

                if !fat {
                    // all that can be said without the chain
                    if first_cluster > self.geometry.cluster_count {
                        report.add(
                            Severity::Error,
                            format!("{path}: starts at cluster {first_cluster}, which is outside the volume"),
                        );
                    } else if needed > self.geometry.cluster_count as i64 {
                        report.add(
                            Severity::Error,
                            format!("{path}: has {size} bytes, more than the volume holds"),
                        );
                    }
                    continue;
                }

                let walked = self.walk(&path, first_cluster, &mut owned, &mut report)?;
                // noted before the sizes are compared, so it is put right before anything is cut
                if let Some(cluster) = walked.odd_end {
                    add_finding(
                        &mut findings,
                        Finding {
                            entry: child,
                            path: path.clone(),
                            what: Problem::OddEnd { cluster },
                        },
                    );
                }
                if let Some(broken) = walked.broken {
                    add_finding(
                        &mut findings,
                        Finding {
                            entry: child,
                            path,
                            what: Problem::BrokenChain {
                                broken,
                                is_folder: false,
                            },
                        },
                    );
                    continue;
                }
                let have = walked.length;
                if have < needed {
                    report.add(
                        Severity::Error,
                        format!("{path}: size needs {needed} clusters but the chain has {have}"),
                    );
                    add_finding(
                        &mut findings,
                        Finding {
                            entry: child,
                            path,
                            what: Problem::ShortChain {
                                have: have as u64,
                                needed: needed as u64,
                            },
                        },
                    );
                } else if have > needed {
                    report.add(
                        Severity::Warning,
                        format!("{path}: chain has {} more clusters than the size needs", have - needed),
                    );
                    add_finding(
                        &mut findings,
                        Finding {
                            entry: child,
                            path,
                            what: Problem::LongChain {
                                have: have as u64,
                                needed: needed as u64,
                            },
                        },
                    );
                }
            }
        }

        report.used_clusters = owned.count;
        Ok(Analysis {
            report,
            owned,
            findings: findings.list,
            omitted: findings.omitted,
        })
    }

    /// The clusters the FAT calls used that no chain in the tree owns, as a bitset, and how many.
    pub(super) fn orphan_bitmap(&mut self, owned: &Owned) -> Result<(Vec<u64>, u64)> {
        let count = self.geometry.cluster_count;
        let mut orphan_bits = vec![0u64; owned.bits.len()];
        let mut orphans = 0u64;
        for c in 1..=count {
            if !owned.test(c) && self.fat.get(c)? != 0 {
                orphan_bits[(c >> 6) as usize] |= 1u64 << (c & 63);
                orphans += 1;
            }
        }
        Ok((orphan_bits, orphans))
    }

    /// Follows a chain, marking what it owns. Says how many clusters it has, or where and why it
    /// stops being a chain.
    fn walk(&mut self, path: &str, first: u32, owned: &mut Owned, report: &mut FsckReport) -> Result<Walked> {
        let count = self.geometry.cluster_count;
        let mut length = 0i64;
        let mut c = first;
        let mut previous: Option<u32> = None;
        loop {
            if c < 1 || c > count {
                report.add(
                    Severity::Error,
                    format!("{path}: chain points at cluster {c}, which is outside the volume"),
                );
                return Ok(Walked::broken(Break::Outside, previous, c, length));
            }
            if owned.test(c) {
                report.add(
                    Severity::Error,
                    format!("{path}: cluster {c} is already used by another file or loops back"),
                );
                // either it came back to one of its own clusters, or it ran into somebody else's
                let how = if self.chain_passes_through(first, length, c)? {
                    Break::Loop
                } else {
                    Break::Shared
                };
                return Ok(Walked::broken(how, previous, c, length));
            }
            owned.mark(c);
            length += 1;
            let next = self.fat.get(c)?;
            if next >= self.geometry.end_threshold() {
                // A 360 only takes all ones for the end of a chain. The other values up here
                // still read as an end, so the file can be copied out, but they are damage.
                let odd = self.flavor.is_big_endian() && next != self.geometry.end_of_chain();
                if odd {
                    report.add(
                        Severity::Error,
                        format!(
                            "{path}: chain ends with 0x{next:X} at cluster {c}, not with 0x{:X}",
                            self.geometry.end_of_chain()
                        ),
                    );
                }
                return Ok(Walked {
                    length,
                    broken: None,
                    odd_end: odd.then_some(c),
                });
            }
            if next == 0 || next == self.geometry.bad_cluster() {
                report.add(
                    Severity::Error,
                    format!("{path}: chain runs into a free or bad cluster after {c}"),
                );
                // It's `c` that is free or bad: its own entry in the FAT says so. What is still
                // fine is the cluster that led to it.
                return Ok(Walked::broken(Break::Free, previous, c, length));
            }
            previous = Some(c);
            c = next;
        }
    }

    /// Whether `target` is one of the first `steps` clusters of the chain that starts at `first`.
    fn chain_passes_through(&mut self, first: u32, steps: i64, target: u32) -> Result<bool> {
        let mut c = first;
        for _ in 0..steps {
            if c == target {
                return Ok(true);
            }
            c = self.fat.get(c)?;
        }
        Ok(false)
    }
}

/// The findings of one look at the volume.
#[derive(Default)]
struct Findings {
    list: Vec<Finding>,
    omitted: u64,
    /// Path and kind of what was turned down before.
    skip: HashSet<(String, &'static str)>,
}

/// A damaged disk can have millions of problems, a repair works through them a few thousand at
/// a time and looks again.
fn add_finding(findings: &mut Findings, finding: Finding) {
    if !findings.skip.is_empty() && findings.skip.contains(&(finding.path.clone(), finding.what.tag())) {
        return;
    }
    if findings.list.len() < MAX_FINDINGS {
        findings.list.push(finding);
    } else {
        findings.omitted += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fsck_totals_remain_exact_after_issue_list_is_truncated() {
        let mut report = FsckReport::default();
        for _ in 0..600 {
            report.add(Severity::Warning, "warning".into());
        }
        report.add(Severity::Error, "structural damage".into());

        assert_eq!(report.errors(), 1);
        assert_eq!(report.warnings(), 600);
        assert_eq!(report.issues.len(), 501);
    }
}
