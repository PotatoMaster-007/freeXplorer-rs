//! Finding files that were deleted, and what was in them.
//!
//! Deleting a file only changes one byte of its entry in the directory, the one with the length
//! of the name. The name, the first cluster, the size and the dates stay where they were. What
//! doesn't stay is the chain of clusters, because the FAT entries of the file are made free. So
//! the clusters a deleted file had have to be guessed, and that is what this does, the way
//! `fatx` does it: from the first cluster on, the clusters that are free are taken, in order,
//! and the ones that aren't are skipped, until there are as many as the size needs.
//!
//! Nothing here is certain, and nothing here writes to the volume (putting what was found back
//! on it is `restore.rs`). What the guess is worth is said for each file:
//!
//! - **Intact**: its clusters are all free and one after the other from the first one. If it was
//!   written like that and nothing wrote over it since, it is as it was.
//! - **Scattered**: clusters that are in use had to be skipped to find enough, or a chain of leaked
//!   clusters was taken in. The file may have been in pieces, or it may be partly written over.
//! - **Contested**: another deleted file's guess has some of the same clusters. One of the two
//!   wrote over the other, or one of the guesses is wrong, and there's no telling which. Both can
//!   still be read, and neither is called intact.
//! - **Lost**: the first cluster is in use again, or there aren't enough free ones. There's nothing
//!   to read.
//!
//! Every file is guessed on its own, without looking at the others, and only then are the guesses
//! compared. Taking clusters away from one file to give them to another, as `fatx` does when the
//! second is newer, can take them from a file that was never touched, and that one would then
//! be lost for no reason. Keeping both guesses only costs that one of them is partly wrong, and
//! it says so.

use std::collections::{HashMap, HashSet};
use std::io::Write;

use super::time::DateTime;

use super::name::{self, MAX_LENGTH};
use super::time;
use super::volume::{ENTRY_SIZE, FatxVolume};
use crate::error::{Error, ErrorKind, Result};

/// More than this is a volume that isn't one, or one that is all garbage.
const MOST_CANDIDATES: usize = 200_000;

/// How deep a deleted folder can be inside a deleted folder before it's taken for garbage.
const MOST_DEPTH: usize = 64;

/// What to do while looking.
#[derive(Debug, Clone, Copy)]
pub struct FindOptions {
    /// Let a file take in a chain of clusters that belong to nothing, if it begins where the file
    /// is looking and fits in what it still needs.
    pub adopt_leaked_chains: bool,
    /// Count the clusters that belong to nothing as free, which is `fatx --nolost`: what they
    /// hold isn't kept apart for anyone and a deleted file can be guessed to have had them.
    pub leaked_are_free: bool,
    /// When two deleted files want the same clusters, the one changed last gets them and the
    /// other looks further on, which `fatx` does unless given `--nodate`. Off, both keep their
    /// guess and are called contested.
    pub newer_first: bool,
}

impl Default for FindOptions {
    fn default() -> Self {
        FindOptions {
            adopt_leaked_chains: true,
            leaked_are_free: false,
            newer_first: false,
        }
    }
}

/// How far to trust what a guess for a deleted file says it was made of.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Recoverability {
    Intact,
    Scattered,
    Contested,
    Lost,
}

impl Recoverability {
    pub fn name(self) -> &'static str {
        match self {
            Recoverability::Intact => "intact",
            Recoverability::Scattered => "scattered",
            Recoverability::Contested => "contested",
            Recoverability::Lost => "lost",
        }
    }

    /// Whether there are clusters to read.
    pub fn can_be_read(self) -> bool {
        self != Recoverability::Lost
    }
}

/// A file or folder that was deleted.
#[derive(Debug, Clone)]
pub struct DeletedEntry {
    pub path: String,
    pub name: String,
    pub is_folder: bool,
    pub size: u64,
    pub first_cluster: u32,
    pub modified: DateTime,
    /// The folder it was in was deleted too.
    pub in_deleted_folder: bool,
    pub chances: Recoverability,
    /// Why it isn't intact, or why it is lost. Empty for one that is intact.
    pub why: String,
    /// The clusters it is believed to have had, in order. Empty for a file with nothing in it, for
    /// a folder, and for what is lost.
    pub clusters: Vec<u32>,
    /// The 64 bytes of the entry as they were found, for putting it back.
    pub(super) raw: [u8; ENTRY_SIZE],
    /// The first cluster of the folder the entry is in, which tells that folder from another one
    /// that has been made since with the same name.
    pub(super) parent_cluster: u32,
    /// Which of the entries of that folder it is.
    pub(super) slot: usize,
}

impl DeletedEntry {
    /// The first cluster of the folder it was found in, which tells what was in one folder from
    /// what was in another that had the same name.
    pub fn parent_cluster(&self) -> u32 {
        self.parent_cluster
    }
}

/// What was found. It goes with the volume it was found on.
#[derive(Debug, Default)]
pub struct Deleted {
    pub entries: Vec<DeletedEntry>,
    /// Things that make what is found less certain, or that couldn't be looked at.
    pub notes: Vec<String>,
    pub(super) origin: Origin,
}

/// What tells the volume a list was made from apart from another: its serial number, the shape
/// of its table and its length.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub(super) struct Origin {
    volume_id: u32,
    cluster_size: u32,
    cluster_count: u32,
    length: u64,
}

/// A deleted entry, before its clusters are guessed.
struct Candidate {
    path: String,
    name: String,
    is_folder: bool,
    size: u64,
    first_cluster: u32,
    modified: DateTime,
    in_deleted_folder: bool,
    raw: [u8; ENTRY_SIZE],
    parent_cluster: u32,
    slot: usize,
}

/// Where an entry was found: the folder that holds it and which of its entries it is.
#[derive(Clone, Copy)]
struct Place {
    parent_cluster: u32,
    slot: usize,
}

struct Guess {
    chances: Recoverability,
    why: String,
    clusters: Vec<u32>,
}

/// What a guess for one file is made of, before the guesses are compared.
struct Solo {
    clusters: Vec<u32>,
    skipped: u64,
    adopted: bool,
    /// Some of them are marked used and belong to nothing, and were counted as free.
    took_leaked: bool,
    /// Why there is nothing to read, if there isn't.
    lost: Option<&'static str>,
}

/// How long the name in an entry is. One that has its length is read with it, and one that was
/// deleted has to be read to where it ends.
pub(super) fn name_length_of(raw: &[u8]) -> usize {
    let marked = raw[0] as usize;
    if (1..=MAX_LENGTH).contains(&marked) {
        marked
    } else {
        raw[2..2 + MAX_LENGTH]
            .iter()
            .position(|&b| b == 0 || b == 0xFF)
            .unwrap_or(MAX_LENGTH)
    }
}

pub(super) fn has(set: &[u64], c: u32) -> bool {
    set.get((c >> 6) as usize)
        .is_some_and(|word| word & (1u64 << (c & 63)) != 0)
}

fn put(set: &mut [u64], c: u32) {
    set[(c >> 6) as usize] |= 1u64 << (c & 63);
}

/// The end of the entries in a directory: the first two bytes are both 0xFF or both 0.
fn is_end(raw: &[u8]) -> bool {
    (raw[0] == 0xFF && raw[1] == 0xFF) || (raw[0] == 0 && raw[1] == 0)
}

fn child_path(parent: &str, name: &str) -> String {
    if parent == "\\" {
        format!("\\{name}")
    } else {
        format!("{parent}\\{name}")
    }
}

impl FatxVolume {
    /// Looks for deleted files and folders and guesses what they were made of. It only reads.
    /// Like `check`, it re-reads every directory, so handles handed out before are stale after.
    pub fn find_deleted(&mut self, options: FindOptions) -> Result<Deleted> {
        let count = self.geometry.cluster_count;
        let cluster_size = self.geometry.cluster_size as usize;
        let mut notes = Vec::new();

        let analysis = self.analyse(&mut |_| {})?;
        if analysis.report.errors() > 0 {
            notes.push(
                "the volume has errors, so which clusters are free isn't certain. Run fsck first if you can".into(),
            );
        }
        let (leaked, _) = self.orphan_bitmap(&analysis.owned)?;
        let chains = if options.adopt_leaked_chains && !options.leaked_are_free {
            self.lost_chains(&leaked)?
        } else {
            HashMap::new()
        };

        let mut used = vec![0u64; (count as usize + 64) / 64];
        for c in 1..=count {
            if self.fat.get(c)? != 0 {
                put(&mut used, c);
            }
        }
        if options.leaked_are_free {
            for (word, leak) in used.iter_mut().zip(&leaked) {
                *word &= !leak;
            }
        }

        // the entries that are deleted, in the folders that are there
        let mut candidates: Vec<Candidate> = Vec::new();
        let mut live: HashSet<(u32, u64)> = HashSet::new();
        let mut buffer = vec![0u8; cluster_size];
        let mut stack = vec![(self.root, "\\".to_string())];
        // A folder whose entry points at the cluster of one that has been looked at is the same
        // folder again. Following it would go on for ever, which a damaged volume can have.
        let mut looked_at: HashSet<u32> = HashSet::new();
        while let Some((dir, dir_path)) = stack.pop() {
            let first = self.nodes[dir.0].first_cluster;
            if !looked_at.insert(first) {
                notes.push(format!(
                    "{dir_path} is the same folder as one that was already looked at, so it was skipped"
                ));
                continue;
            }
            let kids = match self.child_ids(dir) {
                Ok(kids) => kids,
                Err(Error::Fatx { .. }) => {
                    notes.push(format!(
                        "{dir_path} couldn't be read, what was deleted in it isn't listed"
                    ));
                    continue;
                }
                Err(other) => return Err(other),
            };
            for kid in kids {
                let node = &self.nodes[kid.0];
                live.insert((node.first_cluster, node.size));
                if node.is_directory() {
                    stack.push((kid, self.path_of(kid)));
                }
            }
            let mut ended = false;
            for (n, cluster) in self.listing(dir).clusters.clone().into_iter().enumerate() {
                self.device
                    .read_at(self.geometry.cluster_offset(cluster)?, &mut buffer)?;
                for (i, raw) in buffer.as_chunks::<ENTRY_SIZE>().0.iter().enumerate() {
                    if is_end(raw) {
                        ended = true;
                        continue;
                    }
                    // before the end, an entry with a real length for its name is one that is there. One
                    // without, which is what 0xE5 is, and what is left when the end was moved back over
                    // it, was deleted. So is anything after the end.
                    if (1..=MAX_LENGTH).contains(&(raw[0] as usize)) && !ended {
                        continue;
                    }
                    let place = Place {
                        parent_cluster: first,
                        slot: n * self.entries_per_cluster + i,
                    };
                    if let Some(found) = self.candidate_from(raw, &dir_path, false, place) {
                        candidates.push(found);
                    }
                }
            }
            if candidates.len() > MOST_CANDIDATES {
                notes.push("there are too many deleted entries to go through, the rest weren't looked at".into());
                break;
            }
        }

        // the entries inside the folders that were deleted, if what was in their cluster is still there
        let mut opened: HashSet<u32> = HashSet::new();
        let mut index = 0;
        while index < candidates.len() && candidates.len() <= MOST_CANDIDATES {
            let (is_folder, first, path) = {
                let c = &candidates[index];
                (c.is_folder, c.first_cluster, c.path.clone())
            };
            index += 1;
            if !is_folder
                || !(1..=count).contains(&first)
                // unless it is what an interrupted restore left, see `guess_alone`
                || (has(&used, first) && chains.get(&first).is_none_or(|chain| chain.len() != 1))
                || path.matches('\\').count() > MOST_DEPTH
                || !opened.insert(first)
            {
                continue;
            }
            self.device.read_at(self.geometry.cluster_offset(first)?, &mut buffer)?;
            for (slot, raw) in buffer.as_chunks::<ENTRY_SIZE>().0.iter().enumerate() {
                if is_end(raw) {
                    continue;
                }
                let place = Place {
                    parent_cluster: first,
                    slot,
                };
                if let Some(found) = self.candidate_from(raw, &path, true, place) {
                    candidates.push(found);
                }
            }
        }

        // an entry that was moved or renamed leaves the old one behind, for a file that is still there
        let before = candidates.len();
        candidates.retain(|c| c.first_cluster == 0 || !live.contains(&(c.first_cluster, c.size)));
        let mut seen = HashSet::new();
        candidates.retain(|c| seen.insert((c.path.clone(), c.first_cluster, c.size)));
        let stale = before - candidates.len();
        if stale > 0 {
            notes.push(format!(
                "{stale} deleted entries were left out, they are copies of files that were moved or renamed and are still there"
            ));
        }

        // each one on its own (or in the order of their dates), and then the guesses side by side
        let mut solos: Vec<Solo> = if options.newer_first {
            notes.push("where two deleted files wanted the same clusters, their dates decided".into());
            self.guess_newest_first(&candidates, &used, chains)
        } else {
            candidates.iter().map(|c| self.guess_alone(c, &used, &chains)).collect()
        };
        if options.leaked_are_free {
            for solo in &mut solos {
                solo.took_leaked = solo.clusters.iter().any(|&c| has(&leaked, c));
            }
        }
        let mut wanted_by: HashMap<u32, Vec<usize>> = HashMap::new();
        for (i, solo) in solos.iter().enumerate() {
            for &c in &solo.clusters {
                wanted_by.entry(c).or_default().push(i);
            }
        }
        let guesses: Vec<Guess> = solos
            .into_iter()
            .enumerate()
            .map(|(i, solo)| label(i, solo, &candidates, &wanted_by, options.newer_first))
            .collect();

        // What was in a folder that is lost can't be believed
        let lost_folders: HashSet<String> = candidates
            .iter()
            .zip(&guesses)
            .filter(|(c, g)| c.is_folder && g.chances == Recoverability::Lost)
            .map(|(c, _)| format!("{}\\", c.path))
            .collect();
        let mut entries = Vec::new();
        let mut dropped = 0;
        for (candidate, guess) in candidates.into_iter().zip(guesses) {
            let prefix = format!("{}\\", candidate.path);
            if candidate.in_deleted_folder && lost_folders.iter().any(|lost| prefix.starts_with(lost)) {
                dropped += 1;
                continue;
            }
            entries.push(DeletedEntry {
                path: candidate.path,
                name: candidate.name,
                is_folder: candidate.is_folder,
                size: candidate.size,
                first_cluster: candidate.first_cluster,
                modified: candidate.modified,
                in_deleted_folder: candidate.in_deleted_folder,
                chances: guess.chances,
                why: guess.why,
                clusters: guess.clusters,
                raw: candidate.raw,
                parent_cluster: candidate.parent_cluster,
                slot: candidate.slot,
            });
        }
        if dropped > 0 {
            notes.push(format!(
                "{dropped} entries that were in folders that can't be read any more were left out"
            ));
        }
        entries.sort_by(|a, b| {
            a.path
                .to_lowercase()
                .cmp(&b.path.to_lowercase())
                .then_with(|| b.modified.cmp(&a.modified))
        });
        Ok(Deleted {
            entries,
            notes,
            origin: self.origin(),
        })
    }

    /// Writes what a deleted file held to `out`, from the clusters it was guessed to have had.
    /// It only reads the volume.
    pub fn read_deleted(&self, entry: &DeletedEntry, out: &mut dyn Write) -> Result<u64> {
        if entry.is_folder || !entry.chances.can_be_read() {
            return Err(Error::fatx(
                ErrorKind::InvalidOperation,
                format!("{} has nothing that can be read", entry.path),
            ));
        }
        let cluster_size = self.geometry.cluster_size as u64;
        let mut buffer = vec![0u8; cluster_size as usize];
        let mut left = entry.size;
        for &cluster in &entry.clusters {
            if left == 0 {
                break;
            }
            self.device
                .read_at(self.geometry.cluster_offset(cluster)?, &mut buffer)?;
            let count = left.min(cluster_size) as usize;
            out.write_all(&buffer[..count])?;
            left -= count as u64;
        }
        Ok(entry.size - left)
    }

    /// Like `read_deleted`, a piece at a time: fills `buffer` with what the file held from
    /// `offset` on and says how much that was. This is what a mount that shows deleted files
    /// reads them with.
    pub fn read_deleted_at(&self, entry: &DeletedEntry, offset: u64, buffer: &mut [u8]) -> Result<usize> {
        if entry.is_folder || !entry.chances.can_be_read() {
            return Err(Error::fatx(
                ErrorKind::InvalidOperation,
                format!("{} has nothing that can be read", entry.path),
            ));
        }
        let cluster_size = self.geometry.cluster_size as u64;
        let mut done = 0;
        while done < buffer.len() {
            let at = offset.saturating_add(done as u64);
            if at >= entry.size {
                break;
            }
            let Some(&cluster) = entry.clusters.get((at / cluster_size) as usize) else {
                break;
            };
            let within = at % cluster_size;
            let count = (cluster_size - within)
                .min(entry.size - at)
                .min((buffer.len() - done) as u64) as usize;
            self.device.read_at(
                self.geometry.cluster_offset(cluster)? + within,
                &mut buffer[done..done + count],
            )?;
            done += count;
        }
        Ok(done)
    }

    /// An entry that is deleted and could be a real one, from the 64 bytes it is in.
    fn candidate_from(&self, raw: &[u8], parent: &str, in_deleted_folder: bool, place: Place) -> Option<Candidate> {
        let name_length = name_length_of(raw);
        if name_length == 0 {
            return None;
        }
        let node = self.parse_entry(raw, name_length);
        if !name::is_valid(&node.name) {
            return None;
        }
        let is_folder = node.is_directory();
        let in_volume = (1..=self.geometry.cluster_count).contains(&node.first_cluster);
        // a folder, or a file that has something in it, has to start somewhere on the volume, and one
        // with nothing in it may not have a cluster at all
        let fits = if is_folder || node.size > 0 {
            in_volume
        } else {
            node.first_cluster == 0 || in_volume
        };
        if !fits {
            return None;
        }
        Some(Candidate {
            path: child_path(parent, &node.name),
            name: node.name.clone(),
            is_folder,
            size: node.size,
            first_cluster: node.first_cluster,
            modified: time::decode(node.modified, self.flavor),
            in_deleted_folder,
            raw: raw.try_into().expect("an entry is 64 bytes"),
            parent_cluster: place.parent_cluster,
            slot: place.slot,
        })
    }

    /// The chains that belong to nothing, by the cluster they start at.
    fn lost_chains(&mut self, leaked: &[u64]) -> Result<HashMap<u32, Vec<u32>>> {
        let mut chains = HashMap::new();
        for piece in self.leaked_pieces(leaked, u64::MAX)? {
            let mut clusters = Vec::with_capacity(piece.length as usize);
            let mut c = piece.first;
            for _ in 0..piece.length {
                clusters.push(c);
                c = self.fat.get(c)?;
            }
            chains.insert(piece.first, clusters);
        }
        Ok(chains)
    }

    /// What clusters a deleted entry had, as far as can be told from the volume alone, without
    /// looking at what the other deleted entries had.
    fn guess_alone(&self, candidate: &Candidate, used: &[u64], chains: &HashMap<u32, Vec<u32>>) -> Solo {
        let count = self.geometry.cluster_count;
        let cluster_size = self.geometry.cluster_size as u64;
        let nothing = |lost: Option<&'static str>| Solo {
            clusters: Vec::new(),
            skipped: 0,
            adopted: false,
            took_leaked: false,
            lost,
        };

        if !candidate.is_folder && candidate.size == 0 {
            return nothing(None);
        }
        let needed = if candidate.is_folder {
            1
        } else {
            candidate.size.div_ceil(cluster_size)
        };
        let first = candidate.first_cluster;
        if needed > count as u64 {
            return nothing(Some("it is bigger than the whole volume"));
        }
        // A chain of just the length needed, starting where this did and belonging to nothing, is
        // what putting it back leaves when it is cut short before the entry is written.
        let left_behind = chains.get(&first).is_some_and(|chain| chain.len() as u64 == needed);
        if has(used, first) && !left_behind {
            return nothing(Some(if candidate.is_folder {
                "the folder's cluster is in use again"
            } else {
                "its first cluster is in use by something else now"
            }));
        }

        let needed = needed as usize;
        let mut taken: Vec<u32> = Vec::with_capacity(needed);
        let (mut skipped, mut adopted) = (0u64, false);
        let mut c = first;
        let mut steps = 0u32;
        while taken.len() < needed && steps < count {
            steps += 1;
            if !has(used, c) {
                taken.push(c);
            } else {
                // somebody else's, unless it is a chain that belongs to nobody and that fits
                match chains.get(&c).filter(|chain| taken.len() + chain.len() <= needed) {
                    Some(chain) => {
                        taken.extend_from_slice(chain);
                        adopted = true;
                        c = *chain.last().expect("a chain has clusters");
                    }
                    None => skipped += 1,
                }
            }
            c = if c < count { c + 1 } else { 1 };
        }
        if taken.len() < needed {
            return nothing(Some("there aren't enough free clusters left to hold it"));
        }
        Solo {
            clusters: taken,
            skipped,
            adopted,
            took_leaked: false,
            lost: None,
        }
    }

    /// `guess_alone` for all of them, the ones changed last first: what one takes, those changed
    /// before it can't have. Those of the same moment don't get in each other's way, and folders
    /// keep their cluster whatever their date, as in `fatx`.
    pub(super) fn origin(&self) -> Origin {
        Origin {
            volume_id: self.volume_id,
            cluster_size: self.geometry.cluster_size,
            cluster_count: self.geometry.cluster_count,
            length: self.device.len(),
        }
    }

    fn guess_newest_first(
        &self,
        candidates: &[Candidate],
        used: &[u64],
        mut chains: HashMap<u32, Vec<u32>>,
    ) -> Vec<Solo> {
        fn claim(solo: &Solo, taken: &mut [u64], chains: &mut HashMap<u32, Vec<u32>>) {
            for &c in &solo.clusters {
                put(taken, c);
                chains.remove(&c);
            }
        }
        let mut taken = used.to_vec();
        let mut solos: Vec<Option<Solo>> = candidates.iter().map(|_| None).collect();
        for (i, folder) in candidates.iter().enumerate().filter(|(_, c)| c.is_folder) {
            solos[i] = Some(self.guess_alone(folder, used, &chains));
        }
        for solo in solos.iter().flatten() {
            claim(solo, &mut taken, &mut chains);
        }

        let mut files: Vec<usize> = (0..candidates.len()).filter(|&i| !candidates[i].is_folder).collect();
        files.sort_by(|&a, &b| candidates[b].modified.cmp(&candidates[a].modified));
        for same_moment in files.chunk_by(|&a, &b| candidates[a].modified == candidates[b].modified) {
            for &i in same_moment {
                let mut solo = self.guess_alone(&candidates[i], &taken, &chains);
                let first = candidates[i].first_cluster;
                if solo.lost.is_some()
                    && (1..=self.geometry.cluster_count).contains(&first)
                    && has(&taken, first)
                    && !has(used, first)
                {
                    solo.lost = Some("its first cluster goes to something changed after it");
                }
                solos[i] = Some(solo);
            }
            for &i in same_moment {
                if let Some(solo) = &solos[i] {
                    claim(solo, &mut taken, &mut chains);
                }
            }
        }
        solos.into_iter().flatten().collect()
    }
}

/// How far to trust one guess, once it is known what the others want.
fn label(
    index: usize,
    solo: Solo,
    candidates: &[Candidate],
    wanted_by: &HashMap<u32, Vec<usize>>,
    by_date: bool,
) -> Guess {
    if let Some(reason) = solo.lost {
        return Guess {
            chances: Recoverability::Lost,
            why: reason.to_string(),
            clusters: Vec::new(),
        };
    }

    // the other deleted files that have their eye on some of the same clusters
    let mut shared = 0u64;
    let mut others: Vec<usize> = Vec::new();
    for c in &solo.clusters {
        if let Some(wanting) = wanted_by.get(c).filter(|w| w.len() > 1) {
            shared += 1;
            for &j in wanting.iter().filter(|&&j| j != index) {
                if !others.contains(&j) {
                    others.push(j);
                }
            }
        }
    }
    let plural = |n: u64| if n == 1 { "" } else { "s" };
    let one_after_another = solo.clusters.windows(2).all(|pair| pair[1] == pair[0] + 1);
    let mine = candidates[index].modified;

    let (chances, mut why) = if shared > 0 {
        let who: Vec<String> = others
            .iter()
            .take(3)
            .map(|&j| {
                let other = &candidates[j];
                let age = match other.modified.cmp(&mine) {
                    std::cmp::Ordering::Greater => "newer",
                    std::cmp::Ordering::Less => "older",
                    std::cmp::Ordering::Equal => "as old",
                };
                format!("{} ({age})", other.path)
            })
            .collect();
        let more = if others.len() > 3 {
            format!(" and {} more", others.len() - 3)
        } else {
            String::new()
        };
        (
            Recoverability::Contested,
            format!(
                "{shared} of its cluster{} {} also wanted by {}{more}, so some of what is there may be theirs",
                plural(shared),
                if shared == 1 { "is" } else { "are" },
                who.join(", ")
            ),
        )
    } else if solo.skipped > 0 || solo.adopted || solo.took_leaked || !one_after_another {
        let why = if solo.skipped > 0 {
            format!(
                "{} cluster{} in use{} had to be skipped, so it was in pieces or is partly written over",
                solo.skipped,
                plural(solo.skipped),
                if by_date { ", or given to something newer," } else { "" }
            )
        } else if solo.adopted || !one_after_another {
            "its clusters aren't one after the other".to_string()
        } else {
            "it may hold what somebody else lost".to_string()
        };
        (Recoverability::Scattered, why)
    } else {
        (Recoverability::Intact, String::new())
    };
    if chances == Recoverability::Contested {
        if solo.skipped > 0 {
            why.push_str(&format!(
                ", and {} cluster{} in use had to be skipped",
                solo.skipped,
                plural(solo.skipped)
            ));
        }
    } else if chances == Recoverability::Scattered && solo.adopted {
        why.push_str(", and a chain of leaked clusters was taken in");
    }
    if solo.took_leaked {
        why.push_str(", and it takes clusters that were marked used and belonged to nothing");
    }
    Guess {
        chances,
        why,
        clusters: solo.clusters,
    }
}
