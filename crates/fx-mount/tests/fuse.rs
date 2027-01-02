//! Mounts a real volume through FUSE and uses it the way programs do: from several threads at
//! once, with plenty of entries, and being unmounted from outside. These skip themselves where
//! FUSE isn't there (no driver, no /dev/fuse, or a container that isn't allowed to mount).
#![cfg(unix)]

use std::fs;
use std::io::{Read, Seek, SeekFrom, Write};
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::path::Path;
use std::process::Command;
use std::sync::Arc;
use std::time::{Duration, Instant};

use fx_core::device::{BlockDevice, Device, MemoryDevice};
use fx_core::fatx::{self, FatxVolume, FormatOptions};
use fx_mount::{MountOptions, Mounted};
use tempfile::TempDir;

const SIZE: u64 = 64 << 20;

fn fuse_available() -> bool {
    fx_mount::driver_installed()
        && fs::OpenOptions::new().read(true).write(true).open("/dev/fuse").is_ok()
        && unmount_command().is_some()
}

fn unmount_command() -> Option<&'static str> {
    ["fusermount3", "fusermount"]
        .into_iter()
        .find(|c| Command::new(c).arg("-V").output().is_ok())
}

fn new_device() -> Arc<MemoryDevice> {
    let device = Arc::new(MemoryDevice::new(SIZE));
    let shared: Device = device.clone();
    fatx::format(&shared, 0, SIZE, &FormatOptions::default(), |_| {}).unwrap();
    device
}

fn volume_of(device: &Arc<MemoryDevice>) -> FatxVolume {
    let shared: Device = device.clone();
    FatxVolume::open(shared, true).unwrap()
}

/// Mounts, or says why not and gives None, which the test takes as "nothing to do here".
fn try_mount(device: &Arc<MemoryDevice>, options: &MountOptions, cut_names: bool) -> Option<(TempDir, Mounted)> {
    mount_volume(device, options, cut_names, false)
}

/// Like `try_mount`, but counts the free space first, which is what the programs do before
/// they mount and what makes `df` mean something.
fn try_mount_counting_space(device: &Arc<MemoryDevice>) -> Option<(TempDir, Mounted)> {
    mount_volume(device, &MountOptions::default(), false, true)
}

fn mount_volume(
    device: &Arc<MemoryDevice>,
    options: &MountOptions,
    cut_names: bool,
    count_space: bool,
) -> Option<(TempDir, Mounted)> {
    if !fuse_available() {
        eprintln!("skipped: FUSE isn't usable here");
        return None;
    }
    let dir = TempDir::new().unwrap();
    let mut volume = volume_of(device);
    if count_space {
        volume.scan_free_space(|_| {}).unwrap();
    }
    volume.set_shorten_names(cut_names);
    match fx_mount::mount_with(volume, "Test", Some(dir.path().to_str().unwrap()), options) {
        Ok(mounted) => Some((dir, mounted)),
        Err(err) => {
            eprintln!("skipped: couldn't mount here: {err}");
            None
        }
    }
}

fn content(thread: usize, file: usize) -> Vec<u8> {
    let length = 1 + (thread * 7919 + file * 104_729) % 90_000;
    (0..length).map(|i| (i * 31 + thread * 17 + file) as u8).collect()
}

#[test]
fn many_threads_creating_and_copying_at_the_same_time() {
    let device = new_device();
    let Some((dir, mounted)) = try_mount(&device, &MountOptions::default(), false) else {
        return;
    };
    let root = dir.path().to_path_buf();

    std::thread::scope(|scope| {
        for thread in 0..8 {
            let root = root.clone();
            scope.spawn(move || {
                let folder = root.join(format!("thread{thread}"));
                fs::create_dir(&folder).unwrap();
                for file in 0..25 {
                    let path = folder.join(format!("file{file}.bin"));
                    let mut out = fs::File::create(&path).unwrap();
                    out.write_all(&content(thread, file)).unwrap();
                    drop(out);
                    // and straight back, while the others are busy
                    let mut back = Vec::new();
                    fs::File::open(&path).unwrap().read_to_end(&mut back).unwrap();
                    assert_eq!(back, content(thread, file), "thread {thread} file {file}");
                }
            });
        }
    });

    mounted.unmount().unwrap();
    drop(dir);

    // after unmounting, everything is on the volume and the volume is sound
    let mut volume = volume_of(&device);
    for thread in 0..8 {
        for file in 0..25 {
            let node = volume
                .find(&format!("thread{thread}\\file{file}.bin"))
                .unwrap()
                .unwrap_or_else(|| panic!("thread{thread}\\file{file}.bin is missing"));
            let wanted = content(thread, file);
            let mut got = vec![0u8; wanted.len()];
            assert_eq!(volume.read(node, 0, &mut got).unwrap(), wanted.len());
            assert_eq!(got, wanted);
        }
    }
    let report = volume.check(false, |_| {}).unwrap();
    assert!(
        report.is_clean(),
        "{:?}",
        report.issues.iter().map(|i| &i.message).collect::<Vec<_>>()
    );
    assert_eq!(report.files, 8 * 25);
}

#[test]
fn a_folder_with_a_lot_in_it() {
    let device = new_device();
    let Some((dir, mounted)) = try_mount(&device, &MountOptions::default(), false) else {
        return;
    };
    let folder = dir.path().join("many");
    fs::create_dir(&folder).unwrap();
    for i in 0..1500 {
        fs::write(folder.join(format!("entry{i:04}.txt")), format!("number {i}")).unwrap();
    }
    assert_eq!(fs::read_dir(&folder).unwrap().count(), 1500);
    assert_eq!(fs::read_to_string(folder.join("entry1234.txt")).unwrap(), "number 1234");
    for i in (0..1500).step_by(2) {
        fs::remove_file(folder.join(format!("entry{i:04}.txt"))).unwrap();
    }
    assert_eq!(fs::read_dir(&folder).unwrap().count(), 750);

    mounted.unmount().unwrap();
    drop(dir);
    let mut volume = volume_of(&device);
    assert!(volume.check(false, |_| {}).unwrap().is_clean());
}

#[test]
fn owner_and_mask_show_up_on_everything() {
    let device = new_device();
    let options = MountOptions {
        uid: Some(4242),
        gid: Some(2424),
        mask: Some(0o077),
        fuse_options: vec!["noexec".into()],
        ..MountOptions::default()
    };
    let Some((dir, mounted)) = try_mount(&device, &options, false) else {
        return;
    };
    fs::create_dir(dir.path().join("folder")).unwrap();
    fs::write(dir.path().join("folder").join("file.bin"), b"abc").unwrap();

    for (path, mode) in [
        (dir.path().to_path_buf(), 0o700),
        (dir.path().join("folder"), 0o700),
        (dir.path().join("folder").join("file.bin"), 0o600),
    ] {
        let meta = fs::metadata(&path).unwrap();
        assert_eq!((meta.uid(), meta.gid()), (4242, 2424), "{}", path.display());
        assert_eq!(meta.permissions().mode() & 0o777, mode, "{}", path.display());
    }
    mounted.unmount().unwrap();
}

#[test]
fn the_default_mount_looks_as_it_always_did() {
    let device = new_device();
    let Some((dir, mounted)) = try_mount(&device, &MountOptions::default(), false) else {
        return;
    };
    fs::create_dir(dir.path().join("folder")).unwrap();
    fs::write(dir.path().join("file.bin"), b"abc").unwrap();
    assert_eq!(
        fs::metadata(dir.path().join("folder")).unwrap().permissions().mode() & 0o777,
        0o755
    );
    assert_eq!(
        fs::metadata(dir.path().join("file.bin")).unwrap().permissions().mode() & 0o777,
        0o644
    );
    mounted.unmount().unwrap();
}

#[test]
fn being_unmounted_from_outside_is_noticed_and_nothing_is_lost() {
    let device = new_device();
    let Some((dir, mounted)) = try_mount(&device, &MountOptions::default(), false) else {
        return;
    };
    fs::write(dir.path().join("kept.txt"), b"still here afterwards").unwrap();
    assert!(!mounted.finished());

    let status = Command::new(unmount_command().unwrap())
        .arg("-u")
        .arg(dir.path())
        .status()
        .unwrap();
    assert!(status.success());
    let started = Instant::now();
    while !mounted.finished() {
        assert!(
            started.elapsed() < Duration::from_secs(20),
            "the unmount was never noticed"
        );
        std::thread::sleep(Duration::from_millis(50));
    }

    // it can still be unmounted here, which is what saves what was left
    mounted.unmount().unwrap();
    let mut volume = volume_of(&device);
    let node = volume.find("kept.txt").unwrap().expect("the file is gone");
    let mut got = vec![0u8; 21];
    volume.read(node, 0, &mut got).unwrap();
    assert_eq!(got, b"still here afterwards");
}

#[test]
fn a_name_that_is_too_long_gets_the_error_programs_expect() {
    let device = new_device();
    let Some((dir, mounted)) = try_mount(&device, &MountOptions::default(), false) else {
        return;
    };
    let too_long = dir.path().join("x".repeat(43));
    for result in [fs::File::create(&too_long).map(drop), fs::create_dir(&too_long)] {
        let err = result.expect_err("a 43 character name has to be refused");
        assert_eq!(
            err.raw_os_error(),
            Some(rustix::io::Errno::NAMETOOLONG.raw_os_error()),
            "{err}"
        );
    }
    // a bad character is still just invalid
    let err = fs::File::create(dir.path().join("a?b")).map(drop).unwrap_err();
    assert_eq!(
        err.raw_os_error(),
        Some(rustix::io::Errno::INVAL.raw_os_error()),
        "{err}"
    );
    mounted.unmount().unwrap();
}

#[test]
fn with_cutting_on_a_long_name_works_and_two_long_names_stay_apart() {
    let device = new_device();
    let Some((dir, mounted)) = try_mount(&device, &MountOptions::default(), true) else {
        return;
    };
    let first = dir.path().join(format!("{}A", "same start ".repeat(6)));
    let second = dir.path().join(format!("{}B", "same start ".repeat(6)));
    fs::write(&first, b"first").unwrap();
    fs::write(&second, b"second").unwrap();
    // each long name still leads to its own file, not to the other one
    assert_eq!(fs::read(&first).unwrap(), b"first");
    assert_eq!(fs::read(&second).unwrap(), b"second");
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 2);
    for entry in fs::read_dir(dir.path()).unwrap() {
        assert!(entry.unwrap().file_name().len() <= 42);
    }
    mounted.unmount().unwrap();

    let mut volume = volume_of(&device);
    assert!(volume.check(false, |_| {}).unwrap().is_clean());
    // the volume itself was never told to cut names, so it holds the short names
    assert!(volume.find(&format!("{}A", "same start ".repeat(6))).unwrap().is_none());
    let _ = Path::new("");
    assert_eq!(device.len(), SIZE);
}

// ---- heavier use ----

/// Bytes that don't repeat in any way a mistake could hide in.
fn noise(length: usize, seed: u64) -> Vec<u8> {
    let mut state = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
    (0..length)
        .map(|_| {
            state ^= state >> 12;
            state ^= state << 25;
            state ^= state >> 27;
            (state.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 56) as u8
        })
        .collect()
}

/// (clusters in use, bytes in a cluster), the way `df` gets them.
fn space_in_use(path: &Path) -> (u64, u64) {
    let stats = rustix::fs::statvfs(path).unwrap();
    let (total, free, cluster) = (stats.f_blocks, stats.f_bfree, stats.f_frsize);
    (total - free, cluster)
}

/// `count` files created by `threads` threads at the same moment, then looked at after
/// unmounting and again after mounting a second time.
fn files_created_at_once(count: usize, threads: usize) {
    let device = new_device();
    let Some((dir, mounted)) = try_mount(&device, &MountOptions::default(), false) else {
        return;
    };
    let root = dir.path().to_path_buf();
    std::thread::scope(|scope| {
        for thread in 0..threads {
            let root = root.clone();
            scope.spawn(move || {
                for i in (thread..count).step_by(threads) {
                    fs::write(root.join(format!("ent{i}")), "TEST\n").unwrap();
                }
            });
        }
    });
    mounted.unmount().unwrap();
    drop(dir);

    // all of them reached the volume, and none was written over another
    let mut volume = volume_of(&device);
    let report = volume.check(false, |_| {}).unwrap();
    assert!(
        report.is_clean(),
        "{:?}",
        report.issues.iter().map(|i| &i.message).collect::<Vec<_>>()
    );
    assert_eq!(report.files, count as u64);
    drop(volume);

    // and a new mount lists them all
    let Some((dir, mounted)) = try_mount(&device, &MountOptions::default(), false) else {
        return;
    };
    let listed = fs::read_dir(dir.path())
        .unwrap()
        .filter(|e| e.as_ref().unwrap().file_name().to_string_lossy().starts_with("ent"))
        .count();
    assert_eq!(listed, count);
    for i in [0, count / 2, count - 1] {
        assert_eq!(fs::read(dir.path().join(format!("ent{i}"))).unwrap(), b"TEST\n");
    }
    mounted.unmount().unwrap();
}

#[test]
fn a_hundred_files_created_at_once_are_all_there_after_a_remount() {
    files_created_at_once(100, 25);
}

#[test]
fn a_thousand_and_twenty_four_files_created_at_once_are_all_there_after_a_remount() {
    files_created_at_once(1024, 64);
}

#[test]
fn a_hundred_files_of_odd_sizes_are_what_df_and_du_say_they_are() {
    let device = new_device();
    let Some((dir, mounted)) = try_mount_counting_space(&device) else {
        return;
    };
    let folder = dir.path().join("test");
    fs::create_dir(&folder).unwrap();
    let (used_before, cluster) = space_in_use(dir.path());
    assert!(cluster >= 512);

    let mut sizes = Vec::new();
    for n in 0..100usize {
        // between 1 KiB and 600 KiB, plus 256 bytes
        let size = (1 + (n * 7919 + 13) % 600) * 1024 + 256;
        fs::write(folder.join(format!("ent{n}")), noise(size, n as u64)).unwrap();
        let meta = fs::metadata(folder.join(format!("ent{n}"))).unwrap();
        assert_eq!(meta.len(), size as u64, "ent{n}");
        sizes.push(size);
    }

    // what the files add up to, counted in clusters like the volume does
    let wanted: u64 = sizes.iter().map(|&s| (s as u64).div_ceil(cluster)).sum();
    let (used_after, _) = space_in_use(dir.path());
    assert_eq!(used_after - used_before, wanted);
    // and `du`, which adds up what every file claims to occupy, says the same
    let du: u64 = fs::read_dir(&folder)
        .unwrap()
        .map(|e| fs::metadata(e.unwrap().path()).unwrap().blocks() * 512)
        .sum();
    assert_eq!(du, wanted * cluster);

    mounted.unmount().unwrap();
    drop(dir);
    let mut volume = volume_of(&device);
    assert!(volume.check(false, |_| {}).unwrap().is_clean());
}

#[test]
fn several_files_open_at_once_in_different_modes() {
    let device = new_device();
    let Some((dir, mounted)) = try_mount(&device, &MountOptions::default(), false) else {
        return;
    };
    let original = noise(30_000, 99);
    let paths: Vec<_> = (1..=5).map(|n| dir.path().join(format!("m{n}"))).collect();
    for path in &paths {
        fs::write(path, &original).unwrap();
    }

    // three open for reading and writing, one for reading, one that starts over
    let open = |path: &Path| fs::OpenOptions::new().read(true).write(true).open(path).unwrap();
    let mut m1 = open(&paths[0]);
    let mut m2 = open(&paths[1]);
    let mut m3 = open(&paths[2]);
    let mut m4 = fs::File::open(&paths[3]).unwrap();
    let mut m5 = fs::OpenOptions::new()
        .write(true)
        .truncate(true)
        .open(&paths[4])
        .unwrap();
    // and a second way into the first one, which only looks
    let mut m1_looking = fs::File::open(&paths[0]).unwrap();

    m1.seek(SeekFrom::End(0)).unwrap();
    m1.write_all(b"added through m1").unwrap();
    m2.write_all(b"OVER").unwrap();
    m3.seek(SeekFrom::Start(10_000)).unwrap();
    m3.write_all(&[0xEE; 5000]).unwrap();
    m5.write_all(b"fresh start").unwrap();
    let mut seen = Vec::new();
    m4.read_to_end(&mut seen).unwrap();
    assert_eq!(seen, original);

    // the one that only looks sees what the other wrote, as soon as it was written
    m1.flush().unwrap();
    let mut through_the_other = Vec::new();
    m1_looking.read_to_end(&mut through_the_other).unwrap();
    assert_eq!(&through_the_other[..30_000], &original[..]);
    assert_eq!(&through_the_other[30_000..], b"added through m1");

    // closed in the opposite order they were opened
    drop(m1_looking);
    drop(m5);
    drop(m4);
    drop(m3);
    drop(m2);
    drop(m1);

    let mut want1 = original.clone();
    want1.extend_from_slice(b"added through m1");
    let mut want2 = original.clone();
    want2[..4].copy_from_slice(b"OVER");
    let mut want3 = original.clone();
    want3[10_000..15_000].fill(0xEE);
    assert_eq!(fs::read(&paths[0]).unwrap(), want1);
    assert_eq!(fs::read(&paths[1]).unwrap(), want2);
    assert_eq!(fs::read(&paths[2]).unwrap(), want3);
    assert_eq!(fs::read(&paths[3]).unwrap(), original);
    assert_eq!(fs::read(&paths[4]).unwrap(), b"fresh start");

    mounted.unmount().unwrap();
    drop(dir);
    let mut volume = volume_of(&device);
    assert!(volume.check(false, |_| {}).unwrap().is_clean());
}

#[test]
fn copies_made_inside_the_mount_all_at_once() {
    let device = new_device();
    let Some((dir, mounted)) = try_mount(&device, &MountOptions::default(), false) else {
        return;
    };
    let size = 2 * 1024 * 1024 + 256;
    let root = dir.path().to_path_buf();
    for n in 0..10 {
        fs::write(root.join(format!("r{n}")), noise(size, n)).unwrap();
        assert_eq!(fs::metadata(root.join(format!("r{n}"))).unwrap().len(), size as u64);
    }

    std::thread::scope(|scope| {
        for n in 0..10 {
            let root = root.clone();
            scope.spawn(move || {
                fs::copy(root.join(format!("r{n}")), root.join(format!("w{n}"))).unwrap();
            });
        }
    });
    for n in 0..10 {
        let original = fs::read(root.join(format!("r{n}"))).unwrap();
        assert!(original == noise(size, n), "r{n} changed");
        assert!(
            fs::read(root.join(format!("w{n}"))).unwrap() == original,
            "w{n} isn't a copy of r{n}"
        );
    }

    mounted.unmount().unwrap();
    drop(dir);
    let mut volume = volume_of(&device);
    let report = volume.check(false, |_| {}).unwrap();
    assert!(report.is_clean());
    assert_eq!(report.files, 20);
}

#[test]
fn a_read_only_mount_can_show_what_was_deleted() {
    let device = new_device();
    let big: Vec<u8> = (0..300_000).map(|i| (i % 249) as u8).collect();
    {
        let mut volume = volume_of(&device);
        let root = volume.root();
        let folder = volume.create_directory(root, "Saves").unwrap();
        let file = volume.create_file(folder, "slot1.bin").unwrap();
        volume.write(file, 0, &big).unwrap();
        volume.create_file(root, "kept.txt").unwrap();
        volume.delete(file).unwrap();
        volume.delete(folder).unwrap();
        volume.flush().unwrap();
    }
    if !fuse_available() {
        eprintln!("skipped: FUSE isn't usable here");
        return;
    }
    let options = MountOptions {
        show_deleted: true,
        ..MountOptions::default()
    };
    let dir = TempDir::new().unwrap();
    let point = dir.path().to_str().unwrap();

    // a volume opened for writing is refused
    let err = fx_mount::mount_with(volume_of(&device), "Test", Some(point), &options)
        .err()
        .expect("a writable mount that shows deleted files");
    assert!(err.to_string().contains("read-only"), "{err}");

    let shared: Device = device.clone();
    let volume = FatxVolume::open(shared, false).unwrap();
    let mounted = match fx_mount::mount_with(volume, "Test", Some(point), &options) {
        Ok(mounted) => mounted,
        Err(err) => {
            eprintln!("skipped: couldn't mount here: {err}");
            return;
        }
    };
    assert_eq!(mounted.deleted().map(|(count, _)| count), Some(2));

    let mut names: Vec<_> = fs::read_dir(dir.path())
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    assert_eq!(names, ["Saves", "kept.txt"]);
    let slot = dir.path().join("Saves").join("slot1.bin");
    assert!(fs::read(&slot).unwrap() == big);
    // from the middle, across clusters
    let mut file = fs::File::open(&slot).unwrap();
    let mut piece = [0u8; 100];
    file.seek(SeekFrom::Start(65_500)).unwrap();
    file.read_exact(&mut piece).unwrap();
    assert_eq!(piece[..], big[65_500..65_600]);
    assert!(fs::write(&slot, b"no").is_err());
    assert!(fs::remove_file(&slot).is_err());
    drop(file);
    mounted.unmount().unwrap();
}

/// The entry's read-only attribute is a matter of permission, and not the same as a mount that
/// can't be written.
#[test]
fn what_has_the_read_only_attribute_is_refused_as_a_matter_of_permission() {
    let device = new_device();
    {
        let mut volume = volume_of(&device);
        let root = volume.root();
        let file = volume.create_file(root, "kept.bin").unwrap();
        volume.write(file, 0, b"kept").unwrap();
        volume
            .set_attributes(file, fx_core::fatx::Attributes::READ_ONLY)
            .unwrap();
        volume.flush().unwrap();
    }
    let Some((dir, mounted)) = try_mount(&device, &MountOptions::default(), false) else {
        return;
    };
    let path = dir.path().join("kept.bin");
    let denied = std::io::ErrorKind::PermissionDenied;
    let writing = fs::OpenOptions::new().write(true).open(&path);
    assert_eq!(writing.unwrap_err().kind(), denied);
    assert_eq!(fs::remove_file(&path).unwrap_err().kind(), denied);
    assert_eq!(
        fs::rename(&path, dir.path().join("moved.bin")).unwrap_err().kind(),
        denied
    );
    assert_eq!(fs::read(&path).unwrap(), b"kept");
    mounted.unmount().unwrap();
}

/// A device that says how often it was asked to make things permanent.
struct Counting {
    inner: Arc<MemoryDevice>,
    flushes: std::sync::atomic::AtomicUsize,
}

impl BlockDevice for Counting {
    fn name(&self) -> &str {
        self.inner.name()
    }
    fn len(&self) -> u64 {
        self.inner.len()
    }
    fn sector_size(&self) -> u32 {
        self.inner.sector_size()
    }
    fn can_write(&self) -> bool {
        true
    }
    fn read_at(&self, offset: u64, buf: &mut [u8]) -> std::io::Result<()> {
        self.inner.read_at(offset, buf)
    }
    fn write_at(&self, offset: u64, data: &[u8]) -> std::io::Result<()> {
        self.inner.write_at(offset, data)
    }
    fn flush(&self) -> std::io::Result<()> {
        self.flushes.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        self.inner.flush()
    }
}

#[test]
fn fsync_reaches_the_drive() {
    if !fuse_available() {
        eprintln!("skipped: FUSE isn't usable here");
        return;
    }
    let counting = Arc::new(Counting {
        inner: new_device(),
        flushes: Default::default(),
    });
    let shared: Device = counting.clone();
    let volume = FatxVolume::open(shared, true).unwrap();
    let dir = TempDir::new().unwrap();
    let folder = dir.path().to_str().unwrap();
    let mounted = match fx_mount::mount_with(volume, "Test", Some(folder), &MountOptions::default()) {
        Ok(mounted) => mounted,
        Err(err) => {
            eprintln!("skipped: couldn't mount here: {err}");
            return;
        }
    };
    let asked = || counting.flushes.load(std::sync::atomic::Ordering::SeqCst);

    let mut file = fs::File::create(dir.path().join("saved.bin")).unwrap();
    file.write_all(&[5u8; 100_000]).unwrap();
    let before = asked();
    file.sync_all().unwrap();
    assert!(asked() > before, "fsync returned without the drive being asked");

    // and what it promised is there for somebody else looking at the drive
    let shared: Device = counting.inner.clone();
    let mut other = FatxVolume::open(shared, false).unwrap();
    let node = other.find("saved.bin").unwrap().unwrap();
    assert_eq!(other.info(node).size, 100_000);
    drop(file);
    mounted.unmount().unwrap();
}

/// A name no program would write must not take the rest of its folder with it.
#[test]
fn a_made_up_name_is_left_out_and_the_folder_still_lists() {
    let device = new_device();
    {
        let mut volume = volume_of(&device);
        let root = volume.root();
        for name in ["XXXXXXXX", "fine.bin"] {
            let file = volume.create_file(root, name).unwrap();
            volume.write(file, 0, b"x").unwrap();
        }
        volume.flush().unwrap();
    }
    let mut start = vec![0u8; 4 << 20];
    device.read_at(0, &mut start).unwrap();
    let at = start.windows(8).position(|w| w == b"XXXXXXXX").unwrap();
    device.write_at(at as u64, b"../../gg").unwrap();

    let Some((dir, mounted)) = try_mount(&device, &MountOptions::default(), true) else {
        return;
    };
    let names: Vec<String> = fs::read_dir(dir.path())
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(names, ["fine.bin"]);
    mounted.unmount().unwrap();
}
