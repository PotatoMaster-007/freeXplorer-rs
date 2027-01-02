use std::collections::BTreeMap;
use std::num::NonZeroUsize;

use lru::LruCache;

use super::geometry::Geometry;
use crate::device::Device;
use crate::error::{Error, ErrorKind, Result};

const PAGE_SIZE: usize = 4096;
const READ_AHEAD: u64 = 16;
const MAX_RUN: u64 = 256;
/// How many entries are held back before they are written on their own. Freeing this many 16K
/// clusters is deleting 2 GB.
const MAX_HELD: usize = 1 << 17;

struct Page {
    data: Box<[u8]>,
    dirty: bool,
}

/// The allocation table, read in 4K pages as needed. On a big drive the FAT is hundreds of
/// MB so it can't just be loaded. Writes stay in memory until `flush`, except that a changed page
/// that has to leave the cache is written when it does.
///
/// Some changes must not reach the drive before others have: the link from a chain that is there
/// to clusters just added to it, and the freeing of clusters that an entry on the drive may still
/// name. Those go through `set_after_barrier`, which keeps them apart from the pages until
/// `flush` has had the drive make everything before them permanent.
pub(crate) struct FatTable {
    device: Device,
    start: u64,
    entry_size: usize,
    big_endian: bool,
    page_count: u64,
    cache: LruCache<u64, Page>,
    capacity: u64,
    /// The last cluster of the volume. What the table holds past it is padding.
    last: u32,
    /// Entries waiting for a barrier. None of them is in a page yet.
    held: BTreeMap<u32, u32>,
    /// How many of those free a cluster.
    held_frees: usize,
}

impl FatTable {
    pub fn new(device: Device, geometry: &Geometry, big_endian: bool) -> Self {
        Self::with_cache(device, geometry, big_endian, 16384)
    }

    pub fn with_cache(device: Device, geometry: &Geometry, big_endian: bool, max_pages: usize) -> Self {
        let entry_size = geometry.fat_entry_size as usize;
        FatTable {
            device,
            start: geometry.fat_offset(),
            entry_size,
            big_endian,
            page_count: geometry.fat_size / PAGE_SIZE as u64,
            cache: LruCache::new(NonZeroUsize::new(max_pages.max(2)).unwrap()),
            capacity: geometry.fat_size / entry_size as u64,
            last: geometry.cluster_count,
            held: BTreeMap::new(),
            held_frees: 0,
        }
    }

    #[cfg(test)]
    pub fn capacity(&self) -> u64 {
        self.capacity
    }

    pub fn get(&mut self, index: u32) -> Result<u32> {
        self.check_index(index)?;
        if let Some(&value) = self.held.get(&index) {
            return Ok(value);
        }
        let (entry_size, big) = (self.entry_size, self.big_endian);
        let at = index as u64 * entry_size as u64;
        let page = self.page(at / PAGE_SIZE as u64)?;
        let within = (at % PAGE_SIZE as u64) as usize;
        let bytes = &page.data[within..within + entry_size];
        Ok(match (entry_size, big) {
            (2, true) => u16::from_be_bytes([bytes[0], bytes[1]]) as u32,
            (2, false) => u16::from_le_bytes([bytes[0], bytes[1]]) as u32,
            (_, true) => u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]),
            (_, false) => u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]),
        })
    }

    pub fn set(&mut self, index: u32, value: u32) -> Result<()> {
        self.check_index(index)?;
        self.check_value(value)?;
        self.store(index, value)?;
        self.forget(index);
        Ok(())
    }

    /// Like `set`, but the value reaches the drive only after everything written to it before
    /// is permanent there. `get` answers with it from now on.
    pub fn set_after_barrier(&mut self, index: u32, value: u32) -> Result<()> {
        self.check_index(index)?;
        self.check_value(value)?;
        // so that a table that can't be read says so here and not in the middle of a flush
        self.page(index as u64 * self.entry_size as u64 / PAGE_SIZE as u64)?;
        if self.held.insert(index, value) == Some(0) {
            self.held_frees -= 1;
        }
        if value == 0 {
            self.held_frees += 1;
        }
        if self.held.len() >= MAX_HELD {
            self.flush()?;
        }
        Ok(())
    }

    /// Whether clusters that `get` calls free are still in use as far as the drive knows.
    pub fn has_held_frees(&self) -> bool {
        self.held_frees > 0
    }

    pub fn flush(&mut self) -> Result<()> {
        self.write_dirty()?;
        if self.held.is_empty() {
            return Ok(());
        }
        self.device.flush()?;
        while let Some((&index, &value)) = self.held.first_key_value() {
            self.store(index, value)?;
            self.forget(index);
        }
        self.write_dirty()
    }

    fn check_index(&self, index: u32) -> Result<()> {
        if index > self.last {
            return Err(Error::fatx(
                ErrorKind::Corrupt,
                format!("cluster {index} is past the last one of the volume, {}", self.last),
            ));
        }
        Ok(())
    }

    fn check_value(&self, value: u32) -> Result<()> {
        if self.entry_size == 2 && value > u16::MAX as u32 {
            return Err(Error::fatx(
                ErrorKind::InvalidOperation,
                format!("0x{value:X} doesn't fit in a 16 bit table entry"),
            ));
        }
        Ok(())
    }

    /// Puts a value in its page. The index and the value have been checked.
    fn store(&mut self, index: u32, value: u32) -> Result<()> {
        let (entry_size, big) = (self.entry_size, self.big_endian);
        let at = index as u64 * entry_size as u64;
        let page = self.page(at / PAGE_SIZE as u64)?;
        let within = (at % PAGE_SIZE as u64) as usize;
        let target = &mut page.data[within..within + entry_size];
        match (entry_size, big) {
            (2, true) => target.copy_from_slice(&(value as u16).to_be_bytes()),
            (2, false) => target.copy_from_slice(&(value as u16).to_le_bytes()),
            (_, true) => target.copy_from_slice(&value.to_be_bytes()),
            (_, false) => target.copy_from_slice(&value.to_le_bytes()),
        }
        page.dirty = true;
        Ok(())
    }

    /// Drops what was held back for an entry.
    fn forget(&mut self, index: u32) {
        if self.held.remove(&index) == Some(0) {
            self.held_frees -= 1;
        }
    }

    fn write_dirty(&mut self) -> Result<()> {
        let mut dirty: Vec<u64> = self.cache.iter().filter(|(_, p)| p.dirty).map(|(n, _)| *n).collect();
        if dirty.is_empty() {
            return Ok(());
        }
        dirty.sort_unstable();

        // neighbouring pages go out in one write
        let mut i = 0;
        while i < dirty.len() {
            let mut j = i;
            while j + 1 < dirty.len() && dirty[j + 1] == dirty[j] + 1 && ((j - i) as u64) < MAX_RUN - 1 {
                j += 1;
            }
            let mut buffer = Vec::with_capacity((j - i + 1) * PAGE_SIZE);
            for number in &dirty[i..=j] {
                buffer.extend_from_slice(&self.cache.peek(number).unwrap().data);
            }
            self.device
                .write_at(self.start + dirty[i] * PAGE_SIZE as u64, &buffer)?;
            for number in &dirty[i..=j] {
                self.cache.peek_mut(number).unwrap().dirty = false;
            }
            i = j + 1;
        }
        Ok(())
    }

    /// Counts the entries that are zero for clusters 1..=last, reading the table straight
    /// off the device in big chunks.
    pub fn count_free(&mut self, last: u32, mut progress: impl FnMut(f64)) -> Result<u64> {
        self.flush()?;
        const CHUNK: usize = 1 << 20;
        let entry = self.entry_size;
        let total = ((last as u64 + 1).min(self.capacity)) * entry as u64;
        let mut free = 0u64;
        let mut buffer = vec![0u8; CHUNK];
        let mut pos = 0u64;
        while pos < total {
            let n = (CHUNK as u64).min(total - pos) as usize;
            self.device.read_at(self.start + pos, &mut buffer[..n])?;
            // entry 0 is the media byte, not a cluster
            let skip = if pos == 0 { entry } else { 0 };
            free += buffer[skip..n / entry * entry]
                .chunks_exact(entry)
                .filter(|e| e.iter().all(|&b| b == 0))
                .count() as u64;
            pos += n as u64;
            progress(pos as f64 / total as f64);
        }
        Ok(free)
    }

    fn page(&mut self, number: u64) -> Result<&mut Page> {
        if !self.cache.contains(&number) {
            self.load(number)?;
        }
        Ok(self.cache.get_mut(&number).unwrap())
    }

    fn load(&mut self, number: u64) -> Result<()> {
        if number >= self.page_count {
            return Err(Error::fatx(
                ErrorKind::Corrupt,
                format!("FAT page {number} is outside the table"),
            ));
        }
        let first = number - number % READ_AHEAD;
        let count = READ_AHEAD.min(self.page_count - first) as usize;
        let mut raw = vec![0u8; count * PAGE_SIZE];
        self.device.read_at(self.start + first * PAGE_SIZE as u64, &mut raw)?;

        // the wanted page goes in last so it's the newest. A page that's already cached
        // may hold edits that aren't on disk yet, so those are left alone.
        let order = (0..count as u64)
            .filter(|i| first + i != number)
            .chain(Some(number - first));
        for i in order {
            let n = first + i;
            if n != number && self.cache.contains(&n) {
                continue;
            }
            let from = i as usize * PAGE_SIZE;
            let page = Page {
                data: raw[from..from + PAGE_SIZE].to_vec().into_boxed_slice(),
                dirty: false,
            };
            if let Some((evicted, old)) = self.cache.push(n, page)
                && evicted != n
                && old.dirty
            {
                self.device
                    .write_at(self.start + evicted * PAGE_SIZE as u64, &old.data)?;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;
    use crate::device::MemoryDevice;

    fn table(max_pages: usize) -> (FatTable, Device) {
        table_for(512 << 20, max_pages)
    }

    fn table_for(length: u64, max_pages: usize) -> (FatTable, Device) {
        let g = Geometry::compute(length, 0x20).unwrap();
        let device: Device = Arc::new(MemoryDevice::new(length));
        (FatTable::with_cache(device.clone(), &g, true, max_pages), device)
    }

    #[test]
    fn what_was_set_reads_back() {
        let (mut fat, _) = table(64);
        for i in [1u32, 2, 100, 5000, 20000] {
            fat.set(i, i + 7).unwrap();
        }
        for i in [1u32, 2, 100, 5000, 20000] {
            assert_eq!(fat.get(i).unwrap(), i + 7);
        }
    }

    #[test]
    fn entries_are_stored_big_endian_when_asked() {
        let (mut fat, device) = table(64);
        fat.set(3, 0x1234).unwrap();
        fat.flush().unwrap();
        let g = Geometry::compute(512 << 20, 0x20).unwrap();
        let mut raw = [0u8; 2];
        device.read_at(g.fat_offset() + 6, &mut raw).unwrap();
        assert_eq!(raw, [0x12, 0x34]);
    }

    #[test]
    fn a_tiny_cache_still_keeps_every_edit() {
        // 4 GiB has a 32 bit FAT of 256 pages, a thousand entries each
        let (mut fat, _) = table_for(4 << 30, 4);
        // spread the edits over far more pages than the cache holds
        for i in 0..40u32 {
            fat.set(i * 3000 + 1, i + 1).unwrap();
        }
        for i in 0..40u32 {
            assert_eq!(fat.get(i * 3000 + 1).unwrap(), i + 1, "entry {i}");
        }
        fat.flush().unwrap();
        for i in 0..40u32 {
            assert_eq!(fat.get(i * 3000 + 1).unwrap(), i + 1);
        }
    }

    #[test]
    fn flushed_edits_survive_a_new_table_over_the_same_device() {
        let (mut fat, device) = table(64);
        fat.set(10, 11).unwrap();
        fat.flush().unwrap();
        let g = Geometry::compute(512 << 20, 0x20).unwrap();
        let mut again = FatTable::new(device, &g, true);
        assert_eq!(again.get(10).unwrap(), 11);
    }

    #[test]
    fn counting_free_entries_skips_the_media_entry() {
        let (mut fat, _) = table(64);
        fat.set(0, 0xFFF8).unwrap();
        fat.set(1, 0xFFFF).unwrap();
        fat.set(2, 3).unwrap();
        let free = fat.count_free(9, |_| {}).unwrap();
        assert_eq!(free, 7); // clusters 3..=9
    }

    #[test]
    fn nothing_past_the_last_cluster_is_read_or_written() {
        for length in [64 << 20, 4u64 << 30] {
            let g = Geometry::compute(length, 0x20).unwrap();
            let (mut fat, device) = table_for(length, 64);
            let last = g.cluster_count;
            // the table has room for more entries than the volume has clusters
            assert!((last as u64) + 1 < fat.capacity());
            fat.set(last, 1).unwrap();
            assert_eq!(fat.get(last).unwrap(), 1);
            assert!(fat.get(last + 1).is_err());
            assert!(fat.set(last + 1, 1).is_err());
            assert!(fat.set_after_barrier(last + 1, 1).is_err());
            fat.flush().unwrap();
            let past = g.fat_offset() + (last as u64 + 1) * g.fat_entry_size as u64;
            assert_eq!(crate::device::read_vec(device.as_ref(), past, 2).unwrap(), [0, 0]);
        }
    }

    #[test]
    fn a_value_that_does_not_fit_in_16_bits_is_refused() {
        let (mut fat, _) = table_for(64 << 20, 64);
        fat.set(5, 0xFFFF).unwrap();
        assert!(fat.set(5, 0x1_0000).is_err());
        assert!(fat.set_after_barrier(5, 0xFFFF_FFFF).is_err());
        assert_eq!(fat.get(5).unwrap(), 0xFFFF, "nothing was cut short and stored");

        let (mut wide, _) = table_for(4 << 30, 64);
        wide.set(5, 0xFFFF_FFFF).unwrap();
        assert_eq!(wide.get(5).unwrap(), 0xFFFF_FFFF);
    }

    #[test]
    fn what_is_held_back_is_written_after_the_rest_and_after_a_barrier() {
        let g = Geometry::compute(512 << 20, 0x20).unwrap();
        let memory: Device = Arc::new(MemoryDevice::new(512 << 20));
        let journal = Arc::new(crate::testing::JournalDevice::new(memory));
        let shared: Device = journal.clone();
        let mut fat = FatTable::with_cache(shared, &g, true, 64);

        // two entries in pages of their own
        fat.set_after_barrier(1, 3000).unwrap();
        fat.set(3000, 0xFFFF).unwrap();
        assert_eq!(fat.get(1).unwrap(), 3000, "it is already what the table says");
        assert!(journal.writes.lock().unwrap().is_empty());

        fat.flush().unwrap();
        let writes = journal.writes.lock().unwrap();
        assert_eq!(writes.len(), 2);
        assert_eq!(writes[0].0, g.fat_offset() + PAGE_SIZE as u64, "the new entry first");
        assert_eq!(writes[1].0, g.fat_offset(), "then what leads to it");
        assert_eq!(*journal.barriers.lock().unwrap(), [1]);
    }

    #[test]
    fn a_page_that_leaves_the_cache_takes_nothing_held_back_with_it() {
        let g = Geometry::compute(4 << 30, 0x20).unwrap();
        let memory: Device = Arc::new(MemoryDevice::new(4 << 30));
        let mut fat = FatTable::with_cache(memory.clone(), &g, true, 2);
        fat.set(5, 6).unwrap();
        fat.flush().unwrap();

        fat.set_after_barrier(5, 0).unwrap();
        assert!(fat.has_held_frees());
        // far more pages than the cache holds, so the one with entry 5 is pushed out
        for i in 1..40u32 {
            fat.set(i * 3000, 1).unwrap();
        }
        let on_drive = |at: u64| crate::device::read_vec(memory.as_ref(), g.fat_offset() + at, 4).unwrap();
        assert_eq!(on_drive(5 * 4), 6u32.to_be_bytes());
        assert_eq!(fat.get(5).unwrap(), 0);

        fat.flush().unwrap();
        assert!(!fat.has_held_frees());
        assert_eq!(on_drive(5 * 4), 0u32.to_be_bytes());
    }

    #[test]
    fn setting_an_entry_drops_what_was_held_back_for_it() {
        let (mut fat, _) = table(64);
        fat.set_after_barrier(9, 0).unwrap();
        fat.set(9, 10).unwrap();
        assert!(!fat.has_held_frees());
        fat.flush().unwrap();
        assert_eq!(fat.get(9).unwrap(), 10);
    }

    #[test]
    fn reading_outside_the_table_is_an_error() {
        let (mut fat, _) = table(64);
        let past = (fat.capacity() as u32) + 10;
        assert!(fat.get(past).is_err());
    }
}
