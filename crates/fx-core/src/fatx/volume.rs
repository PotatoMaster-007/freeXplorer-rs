use std::borrow::Cow;
use std::collections::HashSet;

use super::Flavor;
use super::fat::FatTable;
use super::geometry::{Geometry, HEADER_SIZE, SECTOR_SIZE};
use super::node::{Attributes, Node, NodeId, NodeInfo};
use crate::device::{BlockDevice, Device};
use crate::error::{Error, ErrorKind, Result};

pub const MAX_ENTRIES_PER_DIRECTORY: usize = 0x1000;
pub const MAX_FILE_SIZE: u64 = u32::MAX as u64;
pub(super) const ENTRY_SIZE: usize = 64;
/// How much files may grow by before the entries waiting for it are written without being asked
/// to. It is what a power cut can cost a file that is still being copied.
const PUBLISH_AFTER: u64 = 32 << 20;

/// An open FATX partition.
///
/// # What is on the drive, and when
///
/// A drive with a write cache may make writes permanent in any order until it is asked to flush.
/// So wherever one write only makes sense once another is there, there is a flush between them:
///
/// - a file that grows has its contents and its table entries flushed before its directory entry
///   says so, and the chain that was there is only led on into the new clusters after those are;
/// - a new folder, or one that grows, has its cluster cleared and in the table before anything
///   leads to it or goes in it;
/// - clusters are only freed, or given out again, after the entry that named them is gone;
/// - a moved entry is written in its new place before it is retired from the old one.
///
/// Because of the first one, the entry of a file that grows is not written at once but at the
/// next `flush` or `flush_node`, or when enough is waiting. A power cut before that leaves the
/// file with its old size and some leaked clusters, which fsck finds. This relies on the drive
/// and whatever is between doing what a flush asks of them.
///
/// Nothing here is a transaction: a cut in the middle of a move can leave the entry in both
/// places, and in the middle of replacing a file can leave the old one already gone.
///
/// Everything takes `&mut self`. To share a volume between threads, put it in a mutex.
pub struct FatxVolume {
    pub(super) device: Device,
    pub(super) flavor: Flavor,
    pub(super) geometry: Geometry,
    pub(super) volume_id: u32,
    pub(super) read_only: bool,
    /// Why this volume is never written, when that has to do with the volume itself and not
    /// with how it was asked for.
    pub(super) read_only_reason: Option<&'static str>,
    pub(super) fat: FatTable,
    pub(super) entries_per_cluster: usize,
    pub(super) nodes: Vec<Node>,
    pub(super) dirty: HashSet<NodeId>,
    /// The ones whose entry can't be written until what it would name is on the drive.
    pub(super) unbarriered: HashSet<NodeId>,
    /// How much files have grown by since the last barrier.
    unbarriered_bytes: u64,
    pub(super) hint: u32,
    pub(super) free_clusters: u64,
    pub(super) free_known: bool,
    pub(super) root: NodeId,
    /// cut names longer than 42 characters instead of refusing them, see `name::shorten`
    pub(super) shorten_names: bool,
}

impl FatxVolume {
    /// True when the first bytes say XTAF or FATX.
    pub fn has_signature(device: &dyn BlockDevice) -> bool {
        if device.len() < HEADER_SIZE {
            return false;
        }
        let mut head = [0u8; 4];
        device.read_at(0, &mut head).is_ok() && Flavor::from_signature(&head).is_some()
    }

    pub fn open(device: Device, writable: bool) -> Result<FatxVolume> {
        Self::open_as(device, writable, false, false)
    }

    /// Opens the content partition of a drive formatted for Bad Storage, for reading. Its header
    /// says the root directory is at cluster 0, which keeps a console without the patch from
    /// mounting it; with the patch the console takes it to be at cluster 1.
    pub fn open_bad_storage(device: Device) -> Result<FatxVolume> {
        let mut volume = Self::open_as(device, false, false, true)?;
        volume
            .keep_read_only("it was formatted for Bad Storage, and writing to one hasn't been checked on a real drive");
        Ok(volume)
    }

    /// Opens the data partition of a USB drive. The console gives it a FAT of 4 byte entries
    /// whatever its size, so that is what is assumed unless the table shows 2 byte ones.
    pub fn open_usb_data(device: Device, writable: bool) -> Result<FatxVolume> {
        Self::open_as(device, writable, true, false)
    }

    fn open_as(device: Device, writable: bool, usb_data: bool, zero_root_is_one: bool) -> Result<FatxVolume> {
        if device.len() < HEADER_SIZE + SECTOR_SIZE {
            return Err(Error::fatx(ErrorKind::NotFatx, "too small to be a FATX partition"));
        }
        let mut head = [0u8; 16];
        device.read_at(0, &mut head)?;
        let flavor = Flavor::from_signature(&head).ok_or_else(|| {
            Error::fatx(
                ErrorKind::NotFatx,
                "no XTAF or FATX signature at the start of the partition",
            )
        })?;

        let word = |at: usize| {
            let bytes = [head[at], head[at + 1], head[at + 2], head[at + 3]];
            if flavor.is_big_endian() {
                u32::from_be_bytes(bytes)
            } else {
                u32::from_le_bytes(bytes)
            }
        };
        let (volume_id, spc, mut root_cluster) = (word(4), word(8), word(12));
        if zero_root_is_one && root_cluster == 0 {
            root_cluster = 1;
        }

        if !Geometry::is_readable_sectors_per_cluster(spc) {
            return Err(Error::fatx(
                ErrorKind::NotFatx,
                format!("header says {spc} sectors per cluster, that can't be right"),
            ));
        }
        let mut geometry = Geometry::compute(device.len(), spc)?;
        // Where the size alone would say 2 byte entries, the first bytes of the table settle it:
        // a 4 byte table starts with the media entry FFFFFFF8, a 2 byte one with FFF8.
        if geometry.fat_entry_size == 2 && flavor.is_big_endian() {
            let mut table = [0u8; 4];
            device.read_at(HEADER_SIZE, &mut table)?;
            let wide = if usb_data {
                table[..2] != [0xFF, 0xF8]
            } else {
                table == [0xFF, 0xFF, 0xFF, 0xF8]
            };
            if wide {
                geometry = Geometry::compute_wide(device.len(), spc)?;
            }
        }
        if root_cluster < 1 || root_cluster > geometry.cluster_count {
            return Err(Error::fatx(
                ErrorKind::Corrupt,
                format!("root directory cluster {root_cluster} is out of range"),
            ));
        }

        // a cluster size that is never written is only read
        let read_only_reason = (!Geometry::is_valid_sectors_per_cluster(spc))
            .then_some("its clusters are bigger than 64 KB, and it isn't known that a console takes those");
        let read_only = !(writable && device.can_write()) || read_only_reason.is_some();
        let mut root = Node::new("", Attributes::DIRECTORY);
        root.first_cluster = root_cluster;
        Ok(FatxVolume {
            fat: FatTable::new(device.clone(), &geometry, flavor.is_big_endian()),
            entries_per_cluster: geometry.cluster_size as usize / ENTRY_SIZE,
            free_clusters: geometry.cluster_count as u64,
            device,
            flavor,
            geometry,
            volume_id,
            read_only,
            read_only_reason,
            nodes: vec![root],
            dirty: HashSet::new(),
            unbarriered: HashSet::new(),
            unbarriered_bytes: 0,
            hint: 1,
            free_known: false,
            root: NodeId(0),
            shorten_names: false,
        })
    }

    /// When on, a name longer than 42 characters is cut down to a short one (see
    /// `name::shorten`) everywhere a name is looked up, created or renamed, so the long name
    /// keeps working for as long as it's used with this on.
    pub fn set_shorten_names(&mut self, on: bool) {
        self.shorten_names = on;
    }

    pub fn shortens_names(&self) -> bool {
        self.shorten_names
    }

    /// The name as this volume will use it: unchanged, unless cutting long names is on.
    pub fn adjusted_name<'a>(&self, name: &'a str) -> Cow<'a, str> {
        if self.shorten_names {
            super::name::shorten(name)
        } else {
            Cow::Borrowed(name)
        }
    }

    pub fn flavor(&self) -> Flavor {
        self.flavor
    }

    pub fn geometry(&self) -> &Geometry {
        &self.geometry
    }

    pub fn volume_id(&self) -> u32 {
        self.volume_id
    }

    pub fn is_read_only(&self) -> bool {
        self.read_only
    }

    /// Why the volume is never written, if it is one of those that never are.
    pub fn read_only_reason(&self) -> Option<&'static str> {
        self.read_only_reason
    }

    /// Stops anything from being written from here on. For a volume that was just opened.
    pub(crate) fn keep_read_only(&mut self, why: &'static str) {
        self.read_only = true;
        self.read_only_reason = Some(why);
    }

    pub fn root(&self) -> NodeId {
        self.root
    }

    pub fn cluster_size(&self) -> u32 {
        self.geometry.cluster_size
    }

    pub fn total_bytes(&self) -> u64 {
        self.geometry.cluster_count as u64 * self.geometry.cluster_size as u64
    }

    pub fn free_space_known(&self) -> bool {
        self.free_known
    }

    pub fn free_bytes(&self) -> u64 {
        self.free_clusters * self.geometry.cluster_size as u64
    }

    /// Walks the whole FAT once to count free clusters. Until this runs `free_bytes` is just
    /// the size of the volume. Cheap on small drives, a few seconds on a multi-TB one.
    pub fn scan_free_space(&mut self, progress: impl FnMut(f64)) -> Result<()> {
        self.free_clusters = self.fat.count_free(self.geometry.cluster_count, progress)?;
        self.free_known = true;
        Ok(())
    }

    /// Writes everything that is waiting and has the drive make it permanent. When this returns
    /// without an error, what was done before the call is on the drive.
    pub fn flush(&mut self) -> Result<()> {
        self.publish()?;
        self.fat.flush()?;
        self.device.flush()?;
        Ok(())
    }

    /// Saves what a change made, whether or not all of it went through, and says what didn't
    /// work: the change, the saving, or both. Dropping a volume saves too but can't report
    /// anything, so a change that matters ends here, with `flush` or with `close`.
    pub fn finish_writes<T>(&mut self, done: Result<T>) -> Result<T> {
        match (done, self.flush()) {
            (done, Ok(())) => done,
            (Ok(_), Err(saving)) => Err(saving),
            (Err(failure), Err(saving)) => Err(Error::Invalid(format!(
                "{failure}. What had been changed before that couldn't be saved either ({saving}), run fsck on the volume"
            ))),
        }
    }

    /// Makes what has been written so far permanent: file contents and table entries first, then
    /// what links or frees chains. Directory entries written after this may rely on all of it.
    pub(super) fn barrier(&mut self) -> Result<()> {
        self.fat.flush()?;
        self.device.flush()?;
        self.unbarriered.clear();
        self.unbarriered_bytes = 0;
        Ok(())
    }

    /// Writes every directory entry that is waiting, each after what it names. They are not
    /// flushed: `flush` does that. Call this before anything reads folders from the drive again.
    pub(super) fn publish(&mut self) -> Result<()> {
        if !self.unbarriered.is_empty() {
            self.barrier()?;
        }
        // one that fails stays on the list, to be tried again
        let pending: Vec<NodeId> = self.dirty.iter().copied().collect();
        for id in pending {
            self.write_entry(id)?;
        }
        Ok(())
    }

    /// Notes that a file has grown past what its entry on the drive says.
    pub(super) fn defer_entry(&mut self, file: NodeId, grown: u64) -> Result<()> {
        self.dirty.insert(file);
        self.unbarriered.insert(file);
        self.unbarriered_bytes = self.unbarriered_bytes.saturating_add(grown);
        if self.unbarriered_bytes >= PUBLISH_AFTER {
            self.publish()?;
        }
        Ok(())
    }

    /// The sector size of what the volume is on, which is the least that can be read in one go.
    pub fn sector_size(&self) -> u32 {
        self.device.sector_size()
    }

    /// Asks the system to forget what it has cached of the drive, so the next reads come from
    /// the drive itself. Flush first. False when this system can't do that.
    pub fn drop_device_cache(&self) -> Result<bool> {
        Ok(self.device.drop_cache()?)
    }

    /// Hands this node's directory entry to the drive if it has pending changes, after what the
    /// entry names. It is a write-back, not a durable one: the entry itself may still be in a
    /// cache when this returns. Use `flush` when it has to be permanent, as for `fsync`.
    pub fn flush_node(&mut self, id: NodeId) -> Result<()> {
        if self.dirty.contains(&id) {
            self.write_entry(id)?;
        }
        Ok(())
    }

    /// Flushes and hands back any error, which dropping the volume can only swallow.
    pub fn close(mut self) -> Result<()> {
        let result = if self.read_only { Ok(()) } else { self.flush() };
        self.read_only = true; // nothing left for Drop to do
        result
    }

    // ---- small helpers shared by the other files ----

    /// The node with this number (see `NodeId::index`), if there is one that hasn't been deleted.
    /// For anything that gets numbers back from outside, like FUSE.
    pub fn node_at(&self, index: usize) -> Option<NodeId> {
        self.nodes.get(index).filter(|n| !n.deleted).map(|_| NodeId(index))
    }

    /// The folder something is in, None for the root.
    pub fn parent_of(&self, id: NodeId) -> Option<NodeId> {
        self.nodes[id.0].parent
    }

    pub fn info(&self, id: NodeId) -> NodeInfo {
        NodeInfo::from_node(id, &self.nodes[id.0], self.path_of(id), self.flavor)
    }

    pub fn path_of(&self, id: NodeId) -> String {
        let mut parts = Vec::new();
        let mut at = id;
        while let Some(parent) = self.nodes[at.0].parent {
            parts.push(self.nodes[at.0].name.as_str());
            at = parent;
        }
        if parts.is_empty() {
            return "\\".to_string();
        }
        parts.reverse();
        format!("\\{}", parts.join("\\"))
    }

    pub(super) fn require_writable(&self) -> Result<()> {
        if self.read_only {
            let message = match self.read_only_reason {
                Some(why) => format!("the volume is only opened for reading: {why}"),
                None => "the volume is mounted read-only".to_string(),
            };
            return Err(Error::fatx(ErrorKind::ReadOnly, message));
        }
        Ok(())
    }

    pub(super) fn require_directory(&self, id: NodeId) -> Result<()> {
        if !self.nodes[id.0].is_directory() {
            return Err(Error::fatx(
                ErrorKind::NotADirectory,
                format!("{} is not a directory", self.path_of(id)),
            ));
        }
        Ok(())
    }

    pub(super) fn require_file(&self, id: NodeId) -> Result<()> {
        if self.nodes[id.0].is_directory() {
            return Err(Error::fatx(
                ErrorKind::IsADirectory,
                format!("{} is a directory", self.path_of(id)),
            ));
        }
        Ok(())
    }

    pub(super) fn require_live(&self, id: NodeId) -> Result<()> {
        if self.nodes[id.0].deleted {
            return Err(Error::fatx(
                ErrorKind::NotFound,
                format!("{} was deleted", self.nodes[id.0].name),
            ));
        }
        Ok(())
    }

    /// FATX's read-only attribute is separate from mounting the whole volume read-only, and is
    /// reported as its own kind of error. Every content-changing operation uses this guard;
    /// set_attributes intentionally does not, so a caller can remove the read-only bit again.
    pub(super) fn require_not_read_only(&self, id: NodeId) -> Result<()> {
        if self.nodes[id.0].attributes.contains(Attributes::READ_ONLY) {
            return Err(Error::fatx(
                ErrorKind::AttributeReadOnly,
                format!("{} is marked read-only", self.path_of(id)),
            ));
        }
        Ok(())
    }

    pub(super) fn read_u32(&self, bytes: &[u8]) -> u32 {
        let word = [bytes[0], bytes[1], bytes[2], bytes[3]];
        if self.flavor.is_big_endian() {
            u32::from_be_bytes(word)
        } else {
            u32::from_le_bytes(word)
        }
    }

    pub(super) fn write_u32(&self, bytes: &mut [u8], value: u32) {
        let word = if self.flavor.is_big_endian() {
            value.to_be_bytes()
        } else {
            value.to_le_bytes()
        };
        bytes[..4].copy_from_slice(&word);
    }

    pub(super) fn now(&self) -> u32 {
        super::time::now(self.flavor)
    }

    pub(super) fn alloc(&mut self, node: Node) -> NodeId {
        self.nodes.push(node);
        NodeId(self.nodes.len() - 1)
    }

    // ---- the label ----

    /// The volume label lives in a file called name.txt in the root, UTF-16BE with a byte order mark.
    pub fn label(&mut self) -> Result<Option<String>> {
        self.ensure_listing(self.root)?;
        let Some(file) = self.nodes[self.root.0]
            .children
            .as_ref()
            .and_then(|l| l.get("name.txt"))
        else {
            return Ok(None);
        };
        let node = &self.nodes[file.0];
        if node.is_directory() || node.size < 2 || node.size > 128 {
            return Ok(None);
        }
        let mut raw = vec![0u8; node.size as usize];
        self.read(file, 0, &mut raw)?;
        let skip = if raw[0] == 0xFE && raw[1] == 0xFF { 2 } else { 0 };
        let units: Vec<u16> = raw[skip..]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|p| u16::from_be_bytes([p[0], p[1]]))
            .collect();
        Ok(Some(
            String::from_utf16_lossy(&units).trim_end_matches('\0').to_string(),
        ))
    }

    pub fn set_label(&mut self, value: &str) -> Result<()> {
        self.require_writable()?;
        self.ensure_listing(self.root)?;
        let existing = self.nodes[self.root.0]
            .children
            .as_ref()
            .and_then(|l| l.get("name.txt"));
        if value.is_empty() {
            if let Some(old) = existing {
                self.delete(old)?;
            }
            return Ok(());
        }
        if value.chars().count() > 15 {
            return Err(Error::fatx(
                ErrorKind::InvalidName,
                "volume labels can be 15 characters at most",
            ));
        }
        let mut bytes = vec![0xFE, 0xFF];
        for unit in value.encode_utf16() {
            bytes.extend_from_slice(&unit.to_be_bytes());
        }
        let file = match existing {
            Some(file) => file,
            None => self.create_file(self.root, "name.txt")?,
        };
        self.set_length(file, 0)?;
        self.write(file, 0, &bytes)
    }
}

impl Drop for FatxVolume {
    fn drop(&mut self) {
        if !self.read_only {
            let _ = self.flush();
        }
    }
}
