//! Linux: disks come from /sys, and are opened as /dev/sdb and the like.

use std::io;
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;

use fx_core::backup::DestinationInfo;
use fx_core::device::Device;

use crate::DiskInfo;
use crate::raw::open_raw;
use crate::sysfs::{self, Roots};
use crate::{helper, unix};

pub use crate::unix::Awake;

/// "sdb", "nvme0n1", "mmcblk0": letters and digits, no slashes.
pub fn normalize_id(rest: &str) -> Option<String> {
    let name = rest.trim().trim_start_matches("/dev/");
    let ok = !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-');
    ok.then(|| name.to_string())
}

pub fn parse_path(spec: &str) -> Option<String> {
    spec.trim().strip_prefix("/dev/").and_then(normalize_id)
}

pub fn list_disks() -> Vec<DiskInfo> {
    sysfs::list(&Roots::real())
}

pub fn open_disk(disk: &DiskInfo, writable: bool, allow_pc_disk: bool) -> io::Result<Device> {
    // the number the kernel gives a disk when it shows up, which a swapped one can't have
    let sequence = helper::sequence(&disk.id);
    let opened = crate::open_checked(disk, writable, allow_pc_disk, &list_disks, &|_| Ok(()), &|now| {
        open_raw(
            &now.path,
            &format!("disk {}", now.id),
            now.length,
            now.sector_size,
            writable,
            |options| {
                // exclusive: the kernel refuses a write open of a disk that something else is using
                if writable {
                    options.custom_flags(rustix::fs::OFlags::EXCL.bits() as i32);
                }
            },
        )
    })?;
    if helper::sequence(&disk.id) != sequence {
        return Err(io::Error::other(format!(
            "Disk {} was swapped while it was being opened. Refresh the disk list and select it again.",
            disk.id
        )));
    }
    Ok(opened)
}

pub fn is_elevated() -> bool {
    unix::is_root()
}

pub fn destination_info(path: &Path) -> DestinationInfo {
    unix::destination_info(path)
}
