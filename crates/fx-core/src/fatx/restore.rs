//! Putting deleted files and folders back where they were, on the volume itself.
//!
//! This is the only part of recovering that writes, and it writes little: the FAT entries of
//! clusters that nothing owns, and the directory entry of each thing put back. The data clusters
//! are left as they are. So it can't damage a file that is there. What it can do is give a file
//! back with the wrong contents, if the guess for it was wrong, and that is why only what is
//! intact is put back unless the rest is asked for.
//!
//! Everything is looked at again here, against the volume as it is now, so that a list of what
//! was found some time ago can't make it take a cluster that has been used since.

use std::collections::BTreeSet;

use super::name::{self, MAX_PATH_LENGTH};
use super::node::NodeId;
use super::undelete::{Deleted, DeletedEntry, Recoverability, has, name_length_of};
use super::volume::{ENTRY_SIZE, FatxVolume, MAX_ENTRIES_PER_DIRECTORY};
use crate::error::{Error, ErrorKind, Result};

/// The byte that stands where the length of the name was in an entry that was deleted.
const DELETED: u8 = 0xE5;

#[derive(Debug, Clone, Copy, Default)]
pub struct RestoreOptions {
    /// Also put back what is scattered or contested, which may be partly somebody else's data.
    pub uncertain: bool,
}

/// What became of one of the things that were to be put back.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RestoreItem {
    pub path: String,
    pub is_folder: bool,
    pub size: u64,
    /// Why it was left as it was, or None if it is back.
    pub skipped: Option<String>,
    /// Something to know about one that is back.
    pub note: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct Restored {
    /// In the order they were tried: folders before what is in them.
    pub items: Vec<RestoreItem>,
}

impl Restored {
    pub fn restored(&self) -> usize {
        self.items.iter().filter(|i| i.skipped.is_none()).count()
    }

    pub fn skipped(&self) -> usize {
        self.items.len() - self.restored()
    }
}

fn parent_path(path: &str) -> &str {
    match path.rfind('\\') {
        Some(0) | None => "\\",
        Some(at) => &path[..at],
    }
}

/// The deleted folders that have to come back for what is in `wanted` to have somewhere to go.
fn with_folders(found: &Deleted, wanted: &[usize]) -> Vec<usize> {
    let mut chosen: BTreeSet<usize> = wanted.iter().copied().filter(|&i| i < found.entries.len()).collect();
    for &start in wanted {
        let mut at = start;
        while let Some(entry) = found.entries.get(at).filter(|e| e.in_deleted_folder) {
            let folder = found.entries.iter().position(|f| {
                f.is_folder && f.first_cluster == entry.parent_cluster && f.path == parent_path(&entry.path)
            });
            match folder {
                Some(next) if chosen.insert(next) => at = next,
                _ => break,
            }
        }
    }
    let mut order: Vec<usize> = chosen.into_iter().collect();
    // a folder before what is in it, and among the rest the order they were listed in
    order.sort_by_key(|&i| {
        let e = &found.entries[i];
        (e.path.matches('\\').count(), !e.is_folder, i)
    });
    order
}

impl FatxVolume {
    /// Puts back the entries of `found` that `wanted` has the numbers of, together with the
    /// deleted folders they are in. `found` has to come from `find_deleted` on this volume.
    /// One that can't be put back is said to be skipped, with why, and the others go on.
    ///
    /// Refuses a volume that has errors, where which clusters are free isn't certain. Like
    /// `find_deleted`, handles handed out before may be stale afterwards.
    pub fn restore_deleted(
        &mut self,
        found: &Deleted,
        wanted: &[usize],
        options: RestoreOptions,
        mut progress: impl FnMut(usize, usize),
    ) -> Result<Restored> {
        self.require_writable()?;
        self.flush()?;
        let analysis = self.analyse(&mut |_| {})?;
        if analysis.report.errors() > 0 {
            return Err(Error::fatx(
                ErrorKind::InvalidOperation,
                "the volume has errors, so which clusters are free isn't certain. Run fsck first",
            ));
        }
        // clusters that the FAT calls used and that belong to nothing, which a guess may have taken in
        let (mut leaked, _) = self.orphan_bitmap(&analysis.owned)?;

        let order = with_folders(found, wanted);
        let total = order.len();
        let mut report = Restored::default();
        for (done, index) in order.into_iter().enumerate() {
            let entry = &found.entries[index];
            let (skipped, note) = match self.restore_one(entry, options, &mut leaked)? {
                Ok(note) => (None, note),
                Err(why) => (Some(why), None),
            };
            report.items.push(RestoreItem {
                path: entry.path.clone(),
                is_folder: entry.is_folder,
                size: entry.size,
                skipped,
                note,
            });
            progress(done + 1, total);
        }
        self.flush()?;
        Ok(report)
    }

    /// The outer error is a drive that failed, the inner one is this entry being left alone.
    fn restore_one(
        &mut self,
        entry: &DeletedEntry,
        options: RestoreOptions,
        leaked: &mut [u64],
    ) -> Result<std::result::Result<Option<String>, String>> {
        macro_rules! skip {
            ($($why:tt)*) => {
                return Ok(Err(format!($($why)*)))
            };
        }

        match entry.chances {
            Recoverability::Lost => skip!("there is nothing left to put back: {}", entry.why),
            Recoverability::Intact => {}
            _ if !options.uncertain => {
                skip!("it is {}, so it may be partly wrong", entry.chances.name())
            }
            _ => {}
        }

        // the folder it goes in has to be the very one it was in
        let folder = parent_path(&entry.path);
        let parent = match self.find(folder)? {
            Some(id) if self.nodes[id.0].is_directory() && self.nodes[id.0].first_cluster == entry.parent_cluster => id,
            _ => skip!("the folder it was in, {folder}, isn't there any more"),
        };
        self.ensure_listing(parent)?;
        if self.listing(parent).get(&entry.name).is_some() {
            skip!("there is something with that name there now");
        }
        if entry.path.len() > MAX_PATH_LENGTH {
            skip!("its path is longer than 240 characters");
        }

        // and its clusters still nobody's
        let clusters: Vec<u32> = if entry.is_folder {
            vec![entry.first_cluster]
        } else {
            entry.clusters.clone()
        };
        let cluster_size = self.geometry.cluster_size as u64;
        if !entry.is_folder && clusters.len() as u64 != entry.size.div_ceil(cluster_size) {
            skip!("the clusters found for it don't match its size");
        }
        let mut before = Vec::with_capacity(clusters.len());
        for &c in &clusters {
            if !(1..=self.geometry.cluster_count).contains(&c) {
                skip!("it points outside the volume");
            }
            let value = self.fat.get(c)?;
            if value != 0 && !has(leaked, c) {
                skip!("its clusters are in use again");
            }
            before.push((c, value));
        }

        let mut note = None;
        if entry.is_folder {
            match self.folder_as_it_would_be(entry.first_cluster)? {
                Some(full) => {
                    if full {
                        note = Some(
                            "only the first cluster of a deleted folder is known, anything past it isn't there".into(),
                        );
                    }
                }
                None => skip!("its cluster doesn't hold a folder any more"),
            }
        }

        // the chain first, so that a directory that has to grow can't be given one of these
        // clusters. If this is cut short here there are leaked clusters, which fsck finds.
        for (i, &c) in clusters.iter().enumerate() {
            let next = clusters.get(i + 1).copied().unwrap_or(self.geometry.end_of_chain());
            self.set_fat(c, next)?;
        }
        self.fat.flush()?;

        let end = self.listing(parent).slots.len();
        let capacity = self.listing(parent).clusters.len() * self.entries_per_cluster;
        let in_place = (entry.slot < end && self.listing(parent).slots[entry.slot].is_none())
            || (entry.slot == end && entry.slot < capacity.min(MAX_ENTRIES_PER_DIRECTORY));
        let slot = if in_place {
            entry.slot
        } else {
            match self.reserve_slot(parent) {
                Ok(slot) => slot,
                Err(Error::Fatx {
                    kind: ErrorKind::DirectoryFull | ErrorKind::DiskFull,
                    message,
                }) => {
                    for (c, value) in before {
                        self.set_fat(c, value)?;
                    }
                    self.fat.flush()?;
                    skip!("{message}");
                }
                Err(other) => return Err(other),
            }
        };

        if entry.is_folder {
            // what was in it stays deleted, to be put back one by one
            self.tidy_folder(entry.first_cluster)?;
        }

        let mut node = self.parse_entry(&entry.raw, name_length_of(&entry.raw));
        node.first_cluster = clusters.first().copied().unwrap_or(0);
        // an entry written where the end was must be followed by the end, or by entries that
        // are deleted, or what was left behind there would show up again
        let sealed = if slot == end { self.seal_after(parent, slot)? } else { 0 };
        let id = self.alloc(node);
        self.attach(parent, id, slot)?;
        let slots = &mut self.nodes[parent.0]
            .children
            .as_mut()
            .expect("the listing was loaded above")
            .slots;
        slots.resize(slots.len() + sealed, None);

        for c in clusters {
            leaked[(c >> 6) as usize] &= !(1u64 << (c & 63));
        }
        Ok(Ok(note))
    }

    /// Looks at whether a cluster still holds the entries of a folder. None if it doesn't. If it
    /// does, whether it is full to the end, which is when the folder may have had more.
    fn folder_as_it_would_be(&self, cluster: u32) -> Result<Option<bool>> {
        let mut buffer = vec![0u8; self.geometry.cluster_size as usize];
        self.device
            .read_at(self.geometry.cluster_offset(cluster), &mut buffer)?;
        for raw in buffer.as_chunks::<ENTRY_SIZE>().0.iter() {
            if raw[0] == 0 || raw[0] == 0xFF {
                return Ok(Some(false));
            }
            if !self.could_be_an_entry(raw) {
                return Ok(None);
            }
        }
        Ok(Some(true))
    }

    fn could_be_an_entry(&self, raw: &[u8]) -> bool {
        let marked = raw[0] as usize;
        if raw[0] != DELETED && !(1..=name::MAX_LENGTH).contains(&marked) {
            return false;
        }
        let length = name_length_of(raw);
        // the two top bits of the attributes mean nothing on FATX
        length > 0 && raw[1] & 0xC0 == 0 && name::is_valid(&self.parse_entry(raw, length).name)
    }

    /// Leaves a folder that is coming back with nothing in it that shows: every entry that could
    /// be one is marked deleted, and everything else is cleared, so that nothing without its
    /// clusters can turn up in it, now or when something is added to it.
    fn tidy_folder(&mut self, cluster: u32) -> Result<()> {
        let mut buffer = vec![0u8; self.geometry.cluster_size as usize];
        let offset = self.geometry.cluster_offset(cluster);
        self.device.read_at(offset, &mut buffer)?;
        for raw in buffer.as_chunks_mut::<ENTRY_SIZE>().0.iter_mut() {
            let length = name_length_of(raw);
            let keep = length > 0 && raw[1] & 0xC0 == 0 && name::is_valid(&self.parse_entry(raw, length).name);
            if keep {
                raw[0] = DELETED;
            } else {
                raw.fill(0xFF);
            }
        }
        self.device.write_at(offset, &buffer)?;
        Ok(())
    }

    /// Marks as deleted whatever follows `slot` in a directory up to the next end, and says how
    /// many entries that was. Their names, sizes and clusters stay, to be found again.
    fn seal_after(&mut self, directory: NodeId, slot: usize) -> Result<usize> {
        let capacity =
            (self.listing(directory).clusters.len() * self.entries_per_cluster).min(MAX_ENTRIES_PER_DIRECTORY);
        let mut sealed = 0;
        for next in slot + 1..capacity {
            let offset = self.slot_offset(directory, next);
            let mut marker = [0u8; 1];
            self.device.read_at(offset, &mut marker)?;
            match marker[0] {
                0 | 0xFF => break,
                DELETED => {}
                _ => self.device.write_at(offset, &[DELETED])?,
            }
            sealed += 1;
        }
        Ok(sealed)
    }
}
