use crate::error::{Error, ErrorKind, Result};

pub const SECTOR_SIZE: u64 = 512;
pub const HEADER_SIZE: u64 = 0x1000;
pub const MAX_FILE_NAME_LENGTH: usize = 42;
pub const MAX_DATA_CLUSTERS: u64 = 0x1000_0000;

/// 16 bit entries below this many clusters, 32 bit from here up
const FAT16_LIMIT: u64 = 0xFFF0;
/// The most clusters a 32 bit table can number: the values from 0xFFFFFFF0 up are kept for marks.
const MAX_NUMBERED_CLUSTERS: u64 = u32::MAX as u64 - 16;

/// The biggest cluster that is ever written: 64 KB.
const MAX_WRITTEN_SPC: u32 = 128;
/// The biggest cluster a volume can have and still be opened: 512 KB. `fatx` formats big
/// partitions with up to 256 KB, and XL formats are said to use 512 KB. Those are only read.
const MAX_READABLE_SPC: u32 = 1024;

/// Where everything lives inside a partition. The console works all of this out from the
/// partition size alone, there's nothing on disk that says how big the FAT is, so the
/// maths here has to match it exactly or every cluster ends up in the wrong place.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Geometry {
    pub partition_length: u64,
    pub sectors_per_cluster: u32,
    pub cluster_size: u32,
    pub fat_entry_size: u32,
    pub fat_size: u64,
    pub data_offset: u64,
    pub cluster_count: u32,
}

impl Geometry {
    /// Whether a volume may be formatted with this cluster size.
    pub fn is_valid_sectors_per_cluster(spc: u32) -> bool {
        (1..=MAX_WRITTEN_SPC).contains(&spc) && spc.is_power_of_two()
    }

    /// Whether a volume that has this cluster size can be read. Wider than what is written.
    pub fn is_readable_sectors_per_cluster(spc: u32) -> bool {
        (1..=MAX_READABLE_SPC).contains(&spc) && spc.is_power_of_two()
    }

    pub fn compute(partition_length: u64, sectors_per_cluster: u32) -> Result<Geometry> {
        Self::compute_as(partition_length, sectors_per_cluster, false)
    }

    /// The same, but with 4 byte entries however few clusters there are, which is how a console
    /// lays out the data partition of a USB drive.
    pub fn compute_wide(partition_length: u64, sectors_per_cluster: u32) -> Result<Geometry> {
        Self::compute_as(partition_length, sectors_per_cluster, true)
    }

    fn compute_as(partition_length: u64, sectors_per_cluster: u32, wide: bool) -> Result<Geometry> {
        if !Self::is_readable_sectors_per_cluster(sectors_per_cluster) {
            return Err(Error::fatx(
                ErrorKind::NotFatx,
                format!("{sectors_per_cluster} sectors per cluster doesn't make sense"),
            ));
        }
        let spc = sectors_per_cluster as u64;
        let sectors = partition_length / SECTOR_SIZE;
        let max_clusters = sectors / spc + 1;
        let entry: u32 = if !wide && max_clusters < FAT16_LIMIT { 2 } else { 4 };
        let fat_size = round_up(max_clusters * entry as u64, HEADER_SIZE);
        let data_offset = HEADER_SIZE + fat_size;
        let total = sectors * SECTOR_SIZE;
        // a partition too small for its own FAT leaves nothing usable
        let usable = total.saturating_sub(data_offset) / (spc * SECTOR_SIZE);
        if usable < 2 {
            return Err(Error::fatx(
                ErrorKind::NotFatx,
                "partition is too small to hold a FATX volume",
            ));
        }
        // cutting the number short would give a volume that differs from what is on the drive
        if usable > MAX_NUMBERED_CLUSTERS {
            return Err(Error::fatx(
                ErrorKind::NotFatx,
                format!("{usable} clusters are more than a FATX table can number"),
            ));
        }
        Ok(Geometry {
            partition_length: total,
            sectors_per_cluster,
            cluster_size: sectors_per_cluster * SECTOR_SIZE as u32,
            fat_entry_size: entry,
            fat_size,
            data_offset,
            cluster_count: usable as u32,
        })
    }

    /// The cluster size a new volume gets: the smallest from 16K up that keeps the number of
    /// clusters under `MAX_DATA_CLUSTERS`.
    ///
    /// 16K is what a console's own format uses: the sizes that exist are listed by free60
    /// ("FATX", 4K to 64K), and the formatter of Bad Storage's unauthenticated drive fork uses
    /// 32 sectors, noted there as what retail uses. There is no public source for the step up,
    /// but it only happens past 4 TiB, and a console's 32 bit sector count ends at 2 TiB.
    pub fn pick_sectors_per_cluster(partition_length: u64) -> u32 {
        let mut spc = 0x20u32;
        while spc <= 0x80 {
            let sectors = partition_length / SECTOR_SIZE;
            let max_clusters = sectors / spc as u64 + 1;
            if max_clusters - 1 <= MAX_DATA_CLUSTERS {
                return spc;
            }
            spc *= 2;
        }
        0x80
    }

    pub fn fat_offset(&self) -> u64 {
        HEADER_SIZE
    }

    pub fn is_fat32(&self) -> bool {
        self.fat_entry_size == 4
    }

    pub fn end_of_chain(&self) -> u32 {
        if self.is_fat32() { 0xFFFF_FFFF } else { 0xFFFF }
    }

    pub fn media_entry(&self) -> u32 {
        if self.is_fat32() { 0xFFFF_FFF8 } else { 0xFFF8 }
    }

    pub fn bad_cluster(&self) -> u32 {
        if self.is_fat32() { 0xFFFF_FFF7 } else { 0xFFF7 }
    }

    /// anything at or above this ends a chain
    pub fn end_threshold(&self) -> u32 {
        if self.is_fat32() { 0xFFFF_FFF8 } else { 0xFFF8 }
    }

    /// Where a cluster starts in the partition. Clusters are numbered from 1, so there is none
    /// for 0, and none past the last one.
    pub fn cluster_offset(&self, cluster: u32) -> Result<u64> {
        if cluster == 0 || cluster > self.cluster_count {
            return Err(Error::fatx(
                ErrorKind::Corrupt,
                format!(
                    "cluster {cluster} is outside the volume, which has 1 to {}",
                    self.cluster_count
                ),
            ));
        }
        Ok(self.data_offset + (cluster as u64 - 1) * self.cluster_size as u64)
    }
}

fn round_up(value: u64, multiple: u64) -> u64 {
    value.div_ceil(multiple) * multiple
}

#[cfg(test)]
mod tests {
    use super::*;

    // numbers taken from the example output of a public XTAF reader run on a real drive:
    // 16K clusters, 4 byte FAT entries, FAT of 59801600 bytes
    #[test]
    fn a_wide_table_has_32_bit_entries_whatever_the_size() {
        assert_eq!(Geometry::compute(128 << 20, 0x20).unwrap().fat_entry_size, 2);
        let wide = Geometry::compute_wide(128 << 20, 0x20).unwrap();
        assert_eq!(wide.fat_entry_size, 4);
        assert_eq!(wide.data_offset, HEADER_SIZE + wide.fat_size);
    }

    #[test]
    fn matches_a_real_data_partition() {
        let g = Geometry::compute(244_943_675_392, 0x20).unwrap();
        assert_eq!(g.cluster_size, 16384);
        assert_eq!(g.fat_entry_size, 4);
        assert_eq!(g.fat_size, 59_801_600);
        assert_eq!(g.data_offset, 0x1000 + 59_801_600);
    }

    // same source: a 128 MiB sysext partition has its first cluster at 0x6000
    #[test]
    fn matches_a_real_sysext_partition() {
        let g = Geometry::compute(0x800_0000, 0x20).unwrap();
        assert_eq!(g.fat_entry_size, 2);
        assert_eq!(g.fat_size, 0x5000);
        assert_eq!(g.data_offset, 0x6000);
        assert_eq!(g.cluster_offset(1).unwrap(), 0x6000);
        assert_eq!(g.cluster_offset(2).unwrap(), 0xA000);
    }

    #[test]
    fn switches_to_32_bit_entries_at_0xfff0_clusters() {
        // max clusters = sectors / spc + 1
        let just_below = (0xFFEF - 1) * 0x20 * 512;
        let at_limit = (0xFFF0 - 1) * 0x20 * 512;
        assert_eq!(Geometry::compute(just_below, 0x20).unwrap().fat_entry_size, 2);
        assert_eq!(Geometry::compute(at_limit, 0x20).unwrap().fat_entry_size, 4);
    }

    #[test]
    fn fat_size_is_a_multiple_of_4096() {
        for mb in [17u64, 33, 100, 1000, 5000] {
            let g = Geometry::compute(mb * 1024 * 1024 + 512, 0x20).unwrap();
            assert_eq!(g.fat_size % 4096, 0);
            assert_eq!(g.data_offset % 4096, 0);
        }
    }

    #[test]
    fn last_cluster_fits_inside_the_partition() {
        for length in [20_000_000u64, 134_217_728, 5_000_000_000] {
            let g = Geometry::compute(length, 0x20).unwrap();
            let end = g.cluster_offset(g.cluster_count).unwrap() + g.cluster_size as u64;
            assert!(end <= g.partition_length, "{length}: last cluster ends at {end}");
        }
    }

    #[test]
    fn picks_16k_clusters_until_the_console_limit() {
        assert_eq!(Geometry::pick_sectors_per_cluster(100 << 20), 0x20);
        assert_eq!(Geometry::pick_sectors_per_cluster(2 << 40), 0x20);
        assert_eq!(Geometry::pick_sectors_per_cluster(6 << 40), 0x40);
        assert_eq!(Geometry::pick_sectors_per_cluster(12 << 40), 0x80);
    }

    #[test]
    fn rejects_nonsense_cluster_sizes() {
        for spc in [0, 3, 129, 2048] {
            assert!(Geometry::compute(1 << 30, spc).is_err(), "{spc}");
        }
        // bigger than what is written, but something that can be read
        for spc in [256, 512, 1024] {
            assert!(Geometry::compute(1 << 30, spc).is_ok(), "{spc}");
            assert!(!Geometry::is_valid_sectors_per_cluster(spc), "{spc}");
        }
    }

    #[test]
    fn there_is_no_cluster_0_and_none_past_the_last() {
        let g = Geometry::compute(256 << 20, 0x20).unwrap();
        assert!(g.cluster_offset(0).is_err());
        assert!(g.cluster_offset(g.cluster_count).is_ok());
        assert!(g.cluster_offset(g.cluster_count + 1).is_err());
        assert!(g.cluster_offset(u32::MAX).is_err());
    }

    #[test]
    fn more_clusters_than_a_table_can_number_is_refused_and_not_cut_short() {
        // one sector clusters, so the number of clusters is nearly the number of sectors
        let fits = Geometry::compute((MAX_NUMBERED_CLUSTERS - 1) * 512, 1).unwrap();
        assert!(fits.cluster_count as u64 <= MAX_NUMBERED_CLUSTERS);
        assert!(Geometry::compute((u32::MAX as u64 + (1 << 26)) * 512, 1).is_err());
    }

    #[test]
    fn up_to_what_a_console_can_see_a_new_volume_has_16k_clusters() {
        for length in [64 << 20, 500 << 30, 0xFFFF_FFFFu64 * 512, 4u64 << 40] {
            assert_eq!(Geometry::pick_sectors_per_cluster(length), 0x20, "{length}");
        }
    }

    /// The sizes are divided by the sector before anything is multiplied, so no length at all
    /// can overflow. This runs with overflow checks on, which would stop it if one did.
    #[test]
    fn no_length_overflows() {
        for length in [0, 511, 1 << 63, u64::MAX - 511, u64::MAX] {
            for spc in [1, 0x20, 1024] {
                let _ = Geometry::compute(length, spc);
                let _ = Geometry::compute_wide(length, spc);
            }
            let _ = Geometry::pick_sectors_per_cluster(length);
        }
    }

    #[test]
    fn tiny_partitions_are_refused() {
        assert!(Geometry::compute(0x2000, 0x20).is_err());
    }

    #[test]
    fn end_markers_follow_the_entry_size() {
        let small = Geometry::compute(256 << 20, 0x20).unwrap();
        assert_eq!(
            (small.end_of_chain(), small.media_entry(), small.end_threshold()),
            (0xFFFF, 0xFFF8, 0xFFF8)
        );
        let big = Geometry::compute(4 << 30, 0x20).unwrap();
        assert_eq!(big.end_of_chain(), 0xFFFF_FFFF);
        assert_eq!(big.bad_cluster(), 0xFFFF_FFF7);
    }
}
