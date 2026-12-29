use std::sync::Arc;

use super::layout::{self, PartitionFileSystem, PartitionSpec};
use crate::device::{BlockDevice, Device, SliceDevice};
use crate::error::{Error, ErrorKind, Result};
use crate::fatx::{FatxVolume, Flavor, geometry::HEADER_SIZE};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DriveKind {
    /// doesn't look like anything known
    Unknown,
    /// a whole 360 drive, at least one FATX partition is where the console would put it
    Xbox360Drive,
    /// a dump of one FATX partition, signature right at the start
    SinglePartition,
    /// a memory unit, or a dump of one: its data partition is where one of those has it
    MemoryUnit,
    /// the drive of a development console: its first sector says where its partitions are
    Devkit,
    /// the drive that the files of a USB stick make, which has its partitions at their own places
    UsbDrive,
}

#[derive(Debug, Clone)]
pub struct DetectedPartition {
    pub spec: PartitionSpec,
    pub has_signature: bool,
    pub flavor: Option<Flavor>,
}

impl DetectedPartition {
    pub fn id(&self) -> &str {
        self.spec.id
    }

    pub fn name(&self) -> &str {
        self.spec.name
    }

    pub fn offset(&self) -> u64 {
        self.spec.offset
    }

    pub fn length(&self) -> u64 {
        self.spec.length
    }

    pub fn can_mount(&self) -> bool {
        self.has_signature
    }

    /// A hard drive's console cache that has a volume in it. Those are only ever read.
    pub fn read_only(&self) -> bool {
        !self.spec.is_fatx() && self.has_signature
    }
}

#[derive(Debug, Clone)]
pub struct DriveScan {
    pub kind: DriveKind,
    pub visible_length: u64,
    pub has_security_sector: bool,
    /// The content partition was formatted for Bad Storage, see `layout::is_bad_storage`.
    pub bad_storage: bool,
    pub partitions: Vec<DetectedPartition>,
}

pub const SINGLE_PARTITION_ID: &str = "image";

pub fn scan(device: &dyn BlockDevice) -> Result<DriveScan> {
    if device.len() >= HEADER_SIZE
        && let Some(flavor) = signature_at(device, 0)?
    {
        // a memory unit has a signature here too, and another one where its data partition starts
        if let Some(scan) = scan_memory_unit(device)? {
            return Ok(scan);
        }
        let spec = PartitionSpec {
            id: SINGLE_PARTITION_ID,
            name: "Partition image",
            offset: 0,
            length: device.len() / 512 * 512,
            file_system: PartitionFileSystem::Fatx,
            description: "A single FATX partition.",
        };
        return Ok(DriveScan {
            kind: DriveKind::SinglePartition,
            visible_length: spec.length,
            has_security_sector: false,
            bad_storage: false,
            partitions: vec![DetectedPartition {
                spec,
                has_signature: true,
                flavor: Some(flavor),
            }],
        });
    }

    let visible = layout::visible_length(device)?;
    let security = layout::looks_like_security_sector(device)?;
    let mut found = Vec::new();
    let mut any_fatx = false;
    let bad_storage = layout::is_bad_storage(device)?;

    for mut spec in layout::partitions(visible) {
        if bad_storage && spec.id == layout::CONTENT_ID {
            spec.length = layout::bad_storage_content_length(device.len());
        }
        if spec.length == 0 || spec.end() > device.len() {
            continue;
        }
        if !spec.is_fatx() {
            // a title can format a cache as FATX, so it is looked at. It isn't what makes a
            // drive a console's, which is why `any_fatx` is left alone
            let flavor = signature_at(device, spec.offset)?;
            if flavor.is_some() {
                spec.length = spec.length.min(layout::CACHE_VOLUME_LENGTH);
                spec.description = "Console cache with a volume in it. Only read.";
            }
            found.push(DetectedPartition {
                spec,
                has_signature: flavor.is_some(),
                flavor,
            });
            continue;
        }
        let flavor = signature_at(device, spec.offset)?;
        any_fatx |= flavor.is_some();
        found.push(DetectedPartition {
            spec,
            has_signature: flavor.is_some(),
            flavor,
        });
    }

    // A hard drive is what's tried first, so anything that was recognised before still is.
    if !any_fatx {
        if let Some(scan) = scan_memory_unit(device)? {
            return Ok(scan);
        }
        // A header that points at volumes that are there is the best evidence there is, better
        // than a volume being where a USB drive keeps its own, which a devkit's can be too. A
        // header that only has the right id is the least, so it is left for last.
        if let Some(scan) = scan_devkit(device, true)? {
            return Ok(scan);
        }
        if let Some(scan) = scan_usb(device)? {
            return Ok(scan);
        }
        if let Some(scan) = scan_devkit(device, false)? {
            return Ok(scan);
        }
    }

    Ok(DriveScan {
        kind: if any_fatx {
            DriveKind::Xbox360Drive
        } else {
            DriveKind::Unknown
        },
        visible_length: visible,
        has_security_sector: security,
        bad_storage,
        partitions: found,
    })
}

/// A memory unit is believed when a signature is where its data partition starts. Its system
/// partition may well not be formatted, that one is just listed as not there yet.
fn scan_memory_unit(device: &dyn BlockDevice) -> Result<Option<DriveScan>> {
    let length = device.len() / 512 * 512;
    if length < layout::MEMORY_UNIT_DATA_OFFSET + HEADER_SIZE
        || signature_at(device, layout::MEMORY_UNIT_DATA_OFFSET)?.is_none()
    {
        return Ok(None);
    }
    let mut partitions = Vec::new();
    for mut spec in layout::memory_unit_partitions(length) {
        let flavor = signature_at(device, spec.offset)?;
        // the system cache is only FATX when it says so, which a unit that was formatted with a
        // PC tool does
        if !spec.is_fatx() && flavor.is_some() {
            spec.file_system = PartitionFileSystem::Fatx;
        }
        partitions.push(DetectedPartition {
            spec,
            has_signature: flavor.is_some(),
            flavor,
        });
    }
    Ok(Some(DriveScan {
        kind: DriveKind::MemoryUnit,
        visible_length: length,
        has_security_sector: false,
        bad_storage: false,
        partitions,
    }))
}

/// The drive of a USB stick is believed when one of the places its partitions go has a
/// signature. Those that don't have one are left out, except the content partition, which is
/// what there is on one that has been set up and not used.
fn scan_usb(device: &dyn BlockDevice) -> Result<Option<DriveScan>> {
    let length = device.len() / 512 * 512;
    let mut partitions = Vec::new();
    let mut any_fatx = false;
    for spec in layout::usb_partitions(length) {
        let flavor = signature_at(device, spec.offset)?;
        any_fatx |= flavor.is_some();
        if flavor.is_some() || spec.id == layout::CONTENT_ID {
            partitions.push(DetectedPartition {
                spec,
                has_signature: flavor.is_some(),
                flavor,
            });
        }
    }
    if !any_fatx {
        return Ok(None);
    }
    Ok(Some(DriveScan {
        kind: DriveKind::UsbDrive,
        visible_length: length,
        has_security_sector: false,
        bad_storage: false,
        partitions,
    }))
}

/// A devkit drive is believed when a partition its header points at has a signature, or when the
/// header carries the id a console writes, so that one with nothing on it yet isn't taken for a blank
/// hard drive. A header alone, with some other id, is too easy to find in random data.
/// With `only_if_a_volume_is_there` only the first of those counts.
fn scan_devkit(device: &dyn BlockDevice, only_if_a_volume_is_there: bool) -> Result<Option<DriveScan>> {
    let Some(header) = layout::read_devkit_header(device)? else {
        return Ok(None);
    };
    let mut partitions = Vec::new();
    let mut any_fatx = false;
    for spec in header.partitions {
        let flavor = signature_at(device, spec.offset)?;
        any_fatx |= flavor.is_some();
        partitions.push(DetectedPartition {
            spec,
            has_signature: flavor.is_some(),
            flavor,
        });
    }
    if !any_fatx && (only_if_a_volume_is_there || header.id != layout::DEVKIT_HEADER_ID) {
        return Ok(None);
    }
    Ok(Some(DriveScan {
        kind: DriveKind::Devkit,
        visible_length: device.len() / 512 * 512,
        has_security_sector: false,
        bad_storage: false,
        partitions,
    }))
}

/// Whether writing a retail layout on this drive would write into a devkit's partitions: its
/// header points at a volume that is there, or the drive is taken for a devkit's.
pub fn is_devkit_drive(device: &dyn BlockDevice) -> Result<bool> {
    let Some(header) = layout::read_devkit_header(device)? else {
        return Ok(false);
    };
    for spec in &header.partitions {
        if signature_at(device, spec.offset)?.is_some() {
            return Ok(true);
        }
    }
    Ok(scan(device)?.kind == DriveKind::Devkit)
}

/// Why a volume laid out for another size than the console's is left alone.
const OTHER_LENGTH: &str = "it is laid out for the whole drive and not for the size the security sector \
     declares, so a console would look for its files somewhere else";

/// Opens a detected partition as a volume.
///
/// Content runs to the end of the drive, and where its FAT ends depends on exactly how long
/// it is. The console goes by the security sector's sector count, other tools might use the
/// whole disk. Guess wrong and every cluster is read from the wrong place, so when the first
/// guess doesn't produce a believable root directory the other one is tried. A volume that only
/// makes sense with the other one is opened for reading only, whatever `writable` says. One that
/// was formatted for Bad Storage runs to the end of the drive and is read only too.
pub fn open_partition(device: &Device, partition: &DetectedPartition, writable: bool) -> Result<FatxVolume> {
    if !partition.can_mount() {
        return Err(Error::fatx(
            ErrorKind::NotFatx,
            format!("{} has no FATX signature", partition.name()),
        ));
    }
    if partition.read_only() {
        if writable {
            return Err(Error::fatx(
                ErrorKind::ReadOnly,
                format!("{} is a console cache, it is only opened for reading", partition.name()),
            ));
        }
        return open_cache(device, partition);
    }

    if partition.id() == layout::CONTENT_ID
        && partition.offset() == layout::CONTENT_OFFSET
        && layout::is_bad_storage(device.as_ref())?
    {
        let length = layout::bad_storage_content_length(device.len());
        let slice: Device = Arc::new(SliceDevice::new(device.clone(), partition.offset(), length, false)?);
        return FatxVolume::open_bad_storage(slice);
    }

    let alternative = (device.len() - partition.offset()) / 512 * 512;
    let can_retry = partition.id() == layout::CONTENT_ID && alternative != partition.length();
    let usb_data = partition.id() == layout::CONTENT_ID && partition.offset() == layout::USB_CONTENT_OFFSET;
    let open = |length: u64, writable: bool| -> Result<FatxVolume> {
        let slice: Device = Arc::new(SliceDevice::new(device.clone(), partition.offset(), length, writable)?);
        if usb_data {
            FatxVolume::open_usb_data(slice, writable)
        } else {
            FatxVolume::open(slice, writable)
        }
    };

    let mut primary_opened = false;
    match open(partition.length(), writable) {
        Ok(mut volume) => {
            if !can_retry || volume.root_looks_sane() {
                return Ok(volume);
            }
            primary_opened = true;
        }
        Err(err) if can_retry && err.kind().is_some() => {}
        Err(err) => return Err(err),
    }

    match open(alternative, false) {
        Ok(mut second) => {
            if second.root_looks_sane() {
                second.keep_read_only(OTHER_LENGTH);
                Ok(second)
            } else {
                Err(Error::fatx(
                    ErrorKind::Corrupt,
                    format!(
                        "{}: neither partition geometry produced a plausible root directory; refusing to mount it",
                        partition.name()
                    ),
                ))
            }
        }
        Err(err) if primary_opened && err.kind().is_some() => Err(Error::fatx(
            ErrorKind::Corrupt,
            format!(
                "{}: the primary geometry has an implausible root directory and the alternative geometry could not be opened ({err})",
                partition.name()
            ),
        )),
        Err(err) => Err(err),
    }
}

/// The volume in a console cache. The console makes it as long as its cache partition, 2 GiB,
/// and `fatx` makes the game cache one longer. The length decides where the data starts, so the
/// one whose root directory holds something is taken, and the console's when neither does.
fn open_cache(device: &Device, partition: &DetectedPartition) -> Result<FatxVolume> {
    let mut lengths = vec![partition.length()];
    if partition.id() == layout::GAME_CACHE_ID {
        lengths.push(layout::GAME_CACHE_LENGTH);
    }
    let mut blank = None;
    let mut failure = None;
    for length in lengths {
        if partition.offset() + length > device.len() {
            continue;
        }
        let slice: Device = Arc::new(SliceDevice::new(device.clone(), partition.offset(), length, false)?);
        let mut volume = match FatxVolume::open(slice, false) {
            Ok(volume) => volume,
            Err(err) if err.kind().is_some() => {
                failure = Some(err);
                continue;
            }
            Err(err) => return Err(err),
        };
        if volume.root_looks_sane() {
            if volume.root_has_entries() {
                return Ok(volume);
            }
            blank.get_or_insert(volume);
        }
    }
    blank.ok_or_else(|| {
        failure.unwrap_or_else(|| {
            Error::fatx(
                ErrorKind::Corrupt,
                format!(
                    "{} has the signature of a volume but no plausible root directory, it isn't opened",
                    partition.name()
                ),
            )
        })
    })
}

/// Where on a drive a volume's signature is, at every sector, wherever that is and whatever
/// kind of drive it is. It reads all of the drive, so it takes as long as copying it would, and
/// it is for finding where the partitions of a drive that isn't recognised start. `progress` gets
/// how much was looked at and how much there is.
pub fn find_volumes(device: &dyn BlockDevice, mut progress: impl FnMut(u64, u64)) -> Result<Vec<(u64, Flavor)>> {
    const SECTOR: u64 = 512;
    const CHUNK: u64 = 1 << 20;
    let length = device.len() / SECTOR * SECTOR;
    let mut found = Vec::new();
    let mut buffer = vec![0u8; CHUNK as usize];
    let mut at = 0;
    while at < length {
        let count = CHUNK.min(length - at) as usize;
        device.read_at(at, &mut buffer[..count])?;
        for sector in (0..count).step_by(SECTOR as usize) {
            if let Some(flavor) = Flavor::from_signature(&buffer[sector..sector + 4]) {
                found.push((at + sector as u64, flavor));
            }
        }
        at += count as u64;
        progress(at, length);
    }
    Ok(found)
}

fn signature_at(device: &dyn BlockDevice, offset: u64) -> Result<Option<Flavor>> {
    if device.len() < 4 || offset > device.len() - 4 {
        return Ok(None);
    }
    let mut sig = [0u8; 4];
    device.read_at(offset, &mut sig)?;
    Ok(Flavor::from_signature(&sig))
}
