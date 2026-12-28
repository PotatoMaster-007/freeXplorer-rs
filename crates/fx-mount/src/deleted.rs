//! The deleted files and folders a mount can show next to the ones that are there, the way
//! `fusefatx -r` does. They are found once, when the volume is mounted, which is why such a mount
//! is read-only: writing could land on the very clusters that are being offered.

use std::collections::{HashMap, HashSet};

use fx_core::Result;
use fx_core::fatx::{DeletedEntry, FatxVolume, FindOptions, NodeId, name};

/// Inode numbers from here on are deleted entries. The real ones are places in the volume's
/// table, which never gets anywhere near.
pub const FIRST_DELETED_INO: u64 = 1 << 62;

struct Item {
    entry: DeletedEntry,
    /// The name it is shown under, which has " (deleted)" in it when the real one is taken.
    name: String,
    parent: u64,
}

#[derive(Default)]
pub struct DeletedView {
    items: Vec<Item>,
    /// What is shown in each folder, by the folder's inode number.
    folders: HashMap<u64, Vec<usize>>,
    pub notes: Vec<String>,
}

/// `name` if nothing in the folder has it, and otherwise the first of "a (deleted).bin",
/// "a (deleted 2).bin"... that is free. Names are told apart without regard to case.
fn free_name(name: &str, taken: &mut HashSet<String>) -> String {
    if taken.insert(name.to_lowercase()) {
        return name.to_string();
    }
    let (stem, ext) = match name.rfind('.') {
        Some(dot) if dot > 0 => name.split_at(dot),
        _ => (name, ""),
    };
    let mut n = 1;
    loop {
        let number = if n == 1 { String::new() } else { format!(" {n}") };
        let candidate = format!("{stem} (deleted{number}){ext}");
        if taken.insert(candidate.to_lowercase()) {
            return candidate;
        }
        n += 1;
    }
}

impl DeletedView {
    /// Looks for what was deleted. `ino_of` is how the mount numbers a real folder.
    pub fn build(volume: &mut FatxVolume, how: FindOptions, ino_of: impl Fn(NodeId) -> u64) -> Result<DeletedView> {
        let found = volume.find_deleted(how)?;
        let entries: Vec<DeletedEntry> = found
            .entries
            .into_iter()
            .filter(|e| e.chances.can_be_read() && e.name != "." && e.name != "..")
            .collect();
        // what was in a deleted folder hangs from the first one that started at that cluster, so
        // that two which did can't show the same things twice, or each other for ever
        let mut deleted_folders: HashMap<u32, u64> = HashMap::new();
        for (i, entry) in entries.iter().enumerate() {
            if entry.is_folder {
                deleted_folders
                    .entry(entry.first_cluster)
                    .or_insert(FIRST_DELETED_INO + i as u64);
            }
        }

        let mut view = DeletedView {
            notes: found.notes,
            ..DeletedView::default()
        };
        let mut taken: HashMap<u64, HashSet<String>> = HashMap::new();
        for (i, entry) in entries.into_iter().enumerate() {
            let parent = if entry.in_deleted_folder {
                deleted_folders.get(&entry.parent_cluster()).copied()
            } else {
                let mut parts = name::split_path(&entry.path);
                parts.pop();
                match volume.find(&parts.join("\\"))? {
                    Some(folder) => {
                        let ino = ino_of(folder);
                        if let std::collections::hash_map::Entry::Vacant(slot) = taken.entry(ino) {
                            let live = volume.children(folder)?;
                            slot.insert(live.iter().map(|c| c.name.to_lowercase()).collect());
                        }
                        Some(ino)
                    }
                    None => None,
                }
            };
            // one with nowhere to hang from keeps its number and is never listed
            let shown = match parent {
                Some(parent) => {
                    view.folders.entry(parent).or_default().push(i);
                    free_name(&entry.name, taken.entry(parent).or_default())
                }
                None => String::new(),
            };
            view.items.push(Item {
                entry,
                name: shown,
                parent: parent.unwrap_or(1),
            });
        }
        Ok(view)
    }

    /// How many deleted files and folders are shown.
    pub fn len(&self) -> usize {
        self.folders.values().map(Vec::len).sum()
    }

    fn item(&self, ino: u64) -> Option<&Item> {
        self.items
            .get(usize::try_from(ino.checked_sub(FIRST_DELETED_INO)?).ok()?)
    }

    pub fn get(&self, ino: u64) -> Option<&DeletedEntry> {
        self.item(ino).map(|item| &item.entry)
    }

    pub fn parent_of(&self, ino: u64) -> Option<u64> {
        self.item(ino).map(|item| item.parent)
    }

    /// The deleted entries shown in a folder: inode number, name and what it is.
    pub fn children(&self, parent: u64) -> impl Iterator<Item = (u64, &str, &DeletedEntry)> {
        self.folders.get(&parent).into_iter().flatten().map(|&i| {
            let item = &self.items[i];
            (FIRST_DELETED_INO + i as u64, item.name.as_str(), &item.entry)
        })
    }

    pub fn child(&self, parent: u64, leaf: &str) -> Option<(u64, &DeletedEntry)> {
        let wanted = leaf.to_lowercase();
        self.children(parent)
            .find(|(_, name, _)| name.to_lowercase() == wanted)
            .map(|(ino, _, entry)| (ino, entry))
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use fx_core::Device;
    use fx_core::device::MemoryDevice;

    use super::*;

    fn ino(id: NodeId) -> u64 {
        id.index() as u64 + 1
    }

    fn put(volume: &mut FatxVolume, folder: NodeId, name: &str, data: &[u8]) -> NodeId {
        let file = volume.create_file(folder, name).unwrap();
        volume.write(file, 0, data).unwrap();
        file
    }

    #[test]
    fn a_name_that_is_taken_gets_a_mark_before_the_extension() {
        let mut taken = HashSet::from(["save.dat".to_string()]);
        assert_eq!(free_name("Save.dat", &mut taken), "Save (deleted).dat");
        assert_eq!(free_name("save.dat", &mut taken), "save (deleted 2).dat");
        assert_eq!(free_name("other", &mut taken), "other");
        assert_eq!(free_name("other", &mut taken), "other (deleted)");
    }

    #[test]
    fn deleted_files_and_folders_are_shown_where_they_were_and_can_be_read() {
        let device: Device = Arc::new(MemoryDevice::new(64 << 20));
        fx_core::fatx::format(&device, 0, device.len(), &Default::default(), |_| {}).unwrap();
        let mut volume = FatxVolume::open(device, true).unwrap();
        let root = volume.root();
        // more than a cluster, so that reading in pieces crosses from one to the next
        let big: Vec<u8> = (0..40_000).map(|i| (i % 251) as u8).collect();
        // the new A.BIN below takes this one's place, not the old a.bin's
        let first = put(&mut volume, root, "first", b"x");
        let old = put(&mut volume, root, "a.bin", &big);
        let folder = volume.create_directory(root, "Saves").unwrap();
        let inside = put(&mut volume, folder, "slot1", b"progress");
        volume.delete(first).unwrap();
        volume.delete(old).unwrap();
        volume.delete(inside).unwrap();
        volume.delete(folder).unwrap();
        // a new file with the name of a deleted one
        put(&mut volume, root, "A.BIN", b"new");
        volume.flush().unwrap();

        let view = DeletedView::build(&mut volume, FindOptions::default(), ino).unwrap();
        assert_eq!(view.len(), 3);
        let root_ino = ino(volume.root());
        let (file, entry) = view.child(root_ino, "a (deleted).bin").expect("the old a.bin");
        assert_eq!(entry.size, big.len() as u64);
        let (saves, _) = view.child(root_ino, "saves").expect("the deleted folder");
        assert_eq!(view.parent_of(saves), Some(root_ino));
        let (slot, _) = view.child(saves, "slot1").expect("what was in it");

        let mut back = Vec::new();
        let mut piece = [0u8; 7_000];
        loop {
            let n = volume
                .read_deleted_at(view.get(file).unwrap(), back.len() as u64, &mut piece)
                .unwrap();
            if n == 0 {
                break;
            }
            back.extend_from_slice(&piece[..n]);
        }
        assert!(back == big);
        let n = volume.read_deleted_at(view.get(slot).unwrap(), 3, &mut piece).unwrap();
        assert_eq!(&piece[..n], b"gress");
    }
}
