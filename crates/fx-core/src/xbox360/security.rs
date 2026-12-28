use super::layout::{self, SECURITY_SECTOR_OFFSET, SYSTEM_CACHE_OFFSET};
use crate::device::{BlockDevice, read_vec};
use crate::error::Result;
use crate::size;

/// What a console drive says about itself in its security sector.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SecuritySector {
    pub serial: String,
    /// The revision of the drive's firmware, and its model, as the drive's maker wrote them.
    pub firmware: String,
    pub model: String,
    pub claimed_length: u64,
    /// The SHA-1 the sector keeps of the Microsoft logo.
    pub logo_hash: [u8; 20],
    /// The picture that follows the sector, when there is one that ends before the first partition.
    pub logo: Option<Logo>,
    /// Microsoft's RSA-2048 signature of the sector up to here. It is not checked.
    pub signature: [u8; 256],
}

/// What was found where the logo is kept.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Logo {
    pub length: u32,
    pub is_png: bool,
    /// Whether the picture has the hash the sector keeps.
    pub matches: bool,
}

/// The start of a drive that belongs to the drive itself. The security sector is in here and
/// the first partition begins right after it.
pub const HEADER_LENGTH: u64 = SYSTEM_CACHE_OFFSET;

/// A field of text: printable ASCII, padded with spaces or zeros. Anything else is left out, so
/// that a damaged sector can't put control characters on a terminal.
fn text(raw: &[u8]) -> String {
    let printable: String = raw
        .iter()
        .take_while(|&&b| b != 0)
        .filter(|b| b.is_ascii_graphic() || **b == b' ')
        .map(|&b| b as char)
        .collect();
    printable.trim().to_string()
}

/// Bytes as hexadecimal digits.
pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02X}")).collect()
}

/// SHA-1, which is what the sector keeps of the logo. It is here so as not to take on a crate
/// for one hash of a small picture.
fn sha1(data: &[u8]) -> [u8; 20] {
    let mut state: [u32; 5] = [0x6745_2301, 0xEFCD_AB89, 0x98BA_DCFE, 0x1032_5476, 0xC3D2_E1F0];
    let mut message = data.to_vec();
    message.push(0x80);
    while message.len() % 64 != 56 {
        message.push(0);
    }
    message.extend_from_slice(&(data.len() as u64 * 8).to_be_bytes());

    for block in message.as_chunks::<64>().0 {
        let mut w = [0u32; 80];
        for (i, word) in block.as_chunks::<4>().0.iter().enumerate() {
            w[i] = u32::from_be_bytes(*word);
        }
        for i in 16..80 {
            w[i] = (w[i - 3] ^ w[i - 8] ^ w[i - 14] ^ w[i - 16]).rotate_left(1);
        }
        let [mut a, mut b, mut c, mut d, mut e] = state;
        for (i, &word) in w.iter().enumerate() {
            let (f, k) = match i {
                0..=19 => ((b & c) | (!b & d), 0x5A82_7999u32),
                20..=39 => (b ^ c ^ d, 0x6ED9_EBA1),
                40..=59 => ((b & c) | (b & d) | (c & d), 0x8F1B_BCDC),
                _ => (b ^ c ^ d, 0xCA62_C1D6),
            };
            let next = a
                .rotate_left(5)
                .wrapping_add(f)
                .wrapping_add(e)
                .wrapping_add(k)
                .wrapping_add(word);
            e = d;
            d = c;
            c = b.rotate_left(30);
            b = a;
            a = next;
        }
        for (slot, value) in state.iter_mut().zip([a, b, c, d, e]) {
            *slot = slot.wrapping_add(value);
        }
    }

    let mut digest = [0u8; 20];
    for (out, word) in digest.as_chunks_mut::<4>().0.iter_mut().zip(state) {
        *out = word.to_be_bytes();
    }
    digest
}

/// Where the logo's length is, and the logo right after it (free60, "Security Sector").
const LOGO_LENGTH_OFFSET: u64 = SECURITY_SECTOR_OFFSET + 0x200;
const LOGO_OFFSET: u64 = LOGO_LENGTH_OFFSET + 4;

fn read_logo(device: &dyn BlockDevice, stored: &[u8; 20]) -> Result<Option<Logo>> {
    let end = HEADER_LENGTH.min(device.len());
    if end <= LOGO_OFFSET {
        return Ok(None);
    }
    let raw = read_vec(device, LOGO_LENGTH_OFFSET, 4)?;
    let bytes = [raw[0], raw[1], raw[2], raw[3]];
    // free60 doesn't say which way round this number is. The console is big endian, so that
    // is tried first, and only a length that fits before the first partition is believed.
    let Some(length) = [u32::from_be_bytes(bytes), u32::from_le_bytes(bytes)]
        .into_iter()
        .find(|&n| n > 0 && u64::from(n) <= end - LOGO_OFFSET)
    else {
        return Ok(None);
    };
    let picture = read_vec(device, LOGO_OFFSET, length as usize)?;
    Ok(Some(Logo {
        length,
        is_png: picture.starts_with(b"\x89PNG\r\n\x1a\n"),
        matches: sha1(&picture) == *stored,
    }))
}

/// The serial number is the first 0x14 bytes, the firmware revision the 8 at +0x14, the model the
/// 0x28 at +0x1C, the hash of the logo the 0x14 at +0x44, the number of sectors the console may
/// use is at +0x58 and the signature the 0x100 bytes at +0x5C (free60, "Security Sector").
pub fn read(device: &dyn BlockDevice) -> Result<Option<SecuritySector>> {
    if device.len() < SECURITY_SECTOR_OFFSET + 0x15C || !layout::looks_like_security_sector(device)? {
        return Ok(None);
    }
    let raw = read_vec(device, SECURITY_SECTOR_OFFSET, 0x15C)?;
    let sectors = u32::from_le_bytes([raw[0x58], raw[0x59], raw[0x5A], raw[0x5B]]);
    let mut logo_hash = [0u8; 20];
    logo_hash.copy_from_slice(&raw[0x44..0x58]);
    let mut signature = [0u8; 256];
    signature.copy_from_slice(&raw[0x5C..0x15C]);
    Ok(Some(SecuritySector {
        serial: text(&raw[..0x14]),
        firmware: text(&raw[0x14..0x1C]),
        model: text(&raw[0x1C..0x44]),
        claimed_length: sectors as u64 * 512,
        logo_hash,
        logo: read_logo(device, &logo_hash)?,
        signature,
    }))
}

/// Why a restore can't leave the target's own start in place, or None when it can. The
/// Content partition in a backup is laid out for the size the console saw back then, and the
/// console goes by the target's own security sector, so the two have to agree.
pub fn keep_problem(backup_visible_length: u64, target: Option<&SecuritySector>) -> Option<String> {
    let Some(target) = target else {
        return Some(
            "This drive has no security sector of its own, so there's nothing to keep. Leave this off and it gets the backup's."
                .into(),
        );
    };
    if target.claimed_length != backup_visible_length {
        return Some(format!(
            "The console sees this drive as {}, and the backup was made from a drive it saw as {}. \
             The Content partition in the backup is laid out for that size, so it wouldn't read properly here. \
             Keeping a drive's own security sector only works between drives of the same size.",
            size::format(target.claimed_length),
            size::format(backup_visible_length)
        ));
    }
    None
}

pub fn keep_problem_for(backup: &dyn BlockDevice, target: &dyn BlockDevice) -> Result<Option<String>> {
    Ok(keep_problem(layout::visible_length(backup)?, read(target)?.as_ref()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::device::MemoryDevice;
    use crate::testing::console_drive;

    const GIB: u64 = 1 << 30;

    #[test]
    fn the_serial_and_size_are_read() {
        let drive = console_drive(6 * GIB, "WD-WXQ1A12B3456", 6 * GIB);
        let sector = read(&drive).unwrap().unwrap();
        assert_eq!(sector.serial, "WD-WXQ1A12B3456");
        assert_eq!(sector.claimed_length, 6 * GIB);
    }

    #[test]
    fn the_firmware_and_model_are_read_without_their_padding() {
        let drive = console_drive(6 * GIB, "S123", 6 * GIB);
        drive.write_at(SECURITY_SECTOR_OFFSET + 0x14, b"0002BSM1").unwrap();
        drive
            .write_at(SECURITY_SECTOR_OFFSET + 0x1C, b"ST9250315AS\x1b[2J      \0\0\0\0")
            .unwrap();
        let sector = read(&drive).unwrap().unwrap();
        assert_eq!(sector.firmware, "0002BSM1");
        // the escape that would clear a terminal is gone
        assert_eq!(sector.model, "ST9250315AS[2J");
    }

    #[test]
    fn a_drive_without_one_has_none() {
        assert!(read(&MemoryDevice::new(6 * GIB)).unwrap().is_none());
        assert!(read(&MemoryDevice::new(4096)).unwrap().is_none());
        let junk = MemoryDevice::new(6 * GIB);
        junk.write_at(SECURITY_SECTOR_OFFSET, &[0x01; 0x20]).unwrap();
        assert!(read(&junk).unwrap().is_none());
    }

    #[test]
    fn the_part_a_drive_keeps_is_the_first_512_kb() {
        assert_eq!(HEADER_LENGTH, 0x80000);
    }

    #[test]
    fn drives_of_the_same_size_can_keep_their_own() {
        let backup = console_drive(6 * GIB, "AAAA", 6 * GIB);
        let target = console_drive(6 * GIB, "BBBB", 6 * GIB);
        assert_eq!(keep_problem_for(&backup, &target).unwrap(), None);
    }

    #[test]
    fn a_bigger_drive_cant_keep_its_own() {
        let backup = console_drive(6 * GIB, "AAAA", 6 * GIB);
        let target = console_drive(7 * GIB, "BBBB", 7 * GIB);
        let problem = keep_problem_for(&backup, &target).unwrap().unwrap();
        assert!(
            problem.contains("7 GB") && problem.contains("6 GB") && problem.contains("same size"),
            "{problem}"
        );
    }

    #[test]
    fn a_drive_with_no_security_sector_has_nothing_to_keep() {
        let backup = console_drive(6 * GIB, "AAAA", 6 * GIB);
        let target = MemoryDevice::new(6 * GIB);
        assert!(
            keep_problem_for(&backup, &target)
                .unwrap()
                .unwrap()
                .contains("nothing to keep")
        );
        assert!(keep_problem(6 * GIB, None).unwrap().contains("nothing to keep"));
    }

    #[test]
    fn the_size_a_drive_claims_is_what_counts() {
        // a disk the console is told is 6 GB although it's bigger
        let backup = console_drive(6 * GIB, "AAAA", 6 * GIB);
        let roomy = console_drive(8 * GIB, "BBBB", 6 * GIB);
        assert_eq!(keep_problem_for(&backup, &roomy).unwrap(), None);
    }

    #[test]
    fn sha1_gives_the_published_digests() {
        assert_eq!(hex(&sha1(b"")), "DA39A3EE5E6B4B0D3255BFEF95601890AFD80709");
        assert_eq!(hex(&sha1(b"abc")), "A9993E364706816ABA3E25717850C26C9CD0D89D");
        assert_eq!(
            hex(&sha1(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq")),
            "84983E441C3BD26EBAAE4AA1F95129E5E54670F1"
        );
    }

    #[test]
    fn the_logo_its_hash_and_the_signature_are_read() {
        let drive = console_drive(6 * GIB, "S123", 6 * GIB);
        let picture = b"\x89PNG\r\n\x1a\nnot really a picture";
        let at = SECURITY_SECTOR_OFFSET;
        drive.write_at(at + 0x44, &sha1(picture)).unwrap();
        drive.write_at(at + 0x5C, &[0xA5; 256]).unwrap();
        drive
            .write_at(at + 0x200, &(picture.len() as u32).to_be_bytes())
            .unwrap();
        drive.write_at(at + 0x204, picture).unwrap();

        let sector = read(&drive).unwrap().unwrap();
        assert_eq!(sector.logo_hash, sha1(picture));
        assert_eq!(sector.signature, [0xA5; 256]);
        assert_eq!(
            sector.logo,
            Some(Logo {
                length: picture.len() as u32,
                is_png: true,
                matches: true,
            })
        );

        drive.write_at(at + 0x44, &[0; 20]).unwrap();
        assert!(!read(&drive).unwrap().unwrap().logo.unwrap().matches);
    }

    #[test]
    fn a_drive_with_no_logo_says_so() {
        let drive = console_drive(6 * GIB, "S123", 6 * GIB);
        assert_eq!(read(&drive).unwrap().unwrap().logo, None);
    }
}
