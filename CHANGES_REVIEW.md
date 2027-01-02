# Changes in this review

**English** · [Español](CHANGES_REVIEW.es.md)

This fork's next release candidate is **1.0.0-rc.4**. Tags already published must remain unchanged; this revision therefore uses a new candidate number. This copy includes source-code fixes and improvements. It does not certify the program for every physical drive: no Xbox 360 disk was tested as part of this review. The project reports that, on Linux with Rust 1.100, `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, and `cargo test --workspace` all passed. Rust 1.95 is the declared minimum because egui 0.37 requires it.

## External audit: P0, P1 and P2 items (January 2, 2027)

Each item, what was done differently and why, is in the audit task list. The version stays `1.0.0-rc.4`. Nothing was tried on a real drive; Windows and macOS were not run.

- **Order of writes.** The volume asks the drive to empty its cache between writes that depend on each other. The entry of a file that grows is written at the next `flush`, when it is closed or every 32 MiB. `fsync` on a mount now really syncs.
- **Incomplete images.** `backup` and `rescue` mark the image as incomplete before writing it and the final checksum replaces the mark atomically. Before, an interrupted backup was left at full size with nothing to say so.
- **Copying out.** Temporary file then rename; links are not followed; names from the drive can't leave the folder.
- **CLI.** A flag takes no value any more (`--yes=false` counted as `--yes`), options with values can't repeat, and `rm` has `--dry-run`.
- **Physical disks.** All three platforms check the disk before and after opening it, and the Linux helper uses the same check.
- **`.fxdiff`.** What is rewritten goes through a journal (`.fxdiff.journal`) before the record changes.
- **Repair and recovery.** Problems past 5000 are now reached; an interrupted restore can be finished with `--uncertain`.
- **Mounting.** A permission error (not a read-only one) for files with the attribute; WinFsp no longer claims to have saved permissions; impossible names no longer stop a folder from listing.

Changes in behaviour worth knowing: copying many small files is slower; `rm` and truncating write the FAT at the next `flush`; commands that accepted `--flag=value` now fail.

## Changes in 1.0.0-rc.4 (December 29, 2026)

- **Bad Storage:** a drive formatted for Bad Storage (`BSTORAGE` marker at content + 0x858, root cluster 0) is now read over
  its whole length. It is opened for reading only and `format` refuses its content partition.
- **Development kits:** `format` refuses to write a retail layout on a devkit drive.
- **Alternative geometry:** a volume that only makes sense with the whole drive's length is opened for reading only.
- **`fsck`:** reports two entries with the same name in a folder, and `--fix` offers to rename the second one.
- **Big clusters:** volumes with up to 512 KiB per cluster can be read. Formatting still stops at 64 KiB.
- `info --json` adds `bad_storage` and `read_only_reason`.
- **Documentation:** a new page, `docs/BAD_STORAGE.md`, and the guides brought up to date.
- **`restore`:** refuses, before writing, a target on which the files of a volume would start somewhere else (a bigger
  drive with no security sector, or for Bad Storage). There is no option to force it.
- **Root out of place:** a volume whose root directory doesn't read as one while its table has files in use is opened
  for reading only. It is a heuristic, and it also covers a damaged root with not one readable entry.
- **Removed:** `format --content-size` and “Limit Content to (GB)” in the window. The drive doesn't record the length
  of the content partition, so a shorter volume was opened with another geometry. `HddFormatOptions::content_length`
  is gone from the library. A drive formatted that way should be copied off and formatted again.
- **Checked** on Linux with Rust 1.97: `fmt`, `clippy` and the tests. **Not tested:** Windows, macOS or any real
  drive. The tests use simulated images.

## Merge of December 28, 2026

The rc3-extras version and the December 27 changes (FAT on USB, end of chain and security sector) had been made separately on
the same base. They were merged without dropping features from either.

- The FAT on USB, end of chain and security sector changes were built for the first time. They needed `cargo fmt` and fixes for
  three Clippy warnings in the SHA-1 of `security.rs` (`as_chunks`), without changing what it computes.
- With Rust 1.100.1 on Linux x86_64, `cargo fmt --all -- --check` (also in `fuzz/`),
  `cargo clippy --locked --workspace --all-targets -- -D warnings` and `cargo test --locked --workspace` pass: 599 tests,
  including the 6 new ones and the FUSE mounts.
- The documentation and manual pages were merged, and a check of the caches was added to the physical-drive test plan.
- **Not tested:** Windows, macOS, or any real Xbox 360 drive or stick.

## Changes of December 27, 2026

- **`fsck --no-fat` (`-f`):** checks the folders without judging the FAT; it can't go with `--fix`.
- **`format --no` (`-n`):** shows the plan and writes nothing.
- **Recovery:** `--by-date` and `--leaked-as-free` for `recover` and `mount --deleted`.
- **Hard drive caches** with `XTAF`: opened read-only, as a 2 GiB volume (or the `mkfs.fatx` length for `gamecache`).

Tested with images only. Where the cache volumes start and how long they are still needs confirming on a real drive.

### FAT on USB, end of chain and security sector

- **FAT on USB sticks:** the `content` partition is opened with 4-byte entries even when its size asks for 2, unless the
  table starts like a 2-byte one (`Geometry::compute_wide`, `FatxVolume::open_usb_data`). An image of a single volume whose
  table starts with `FFFFFFF8` is read that way too.
- **End of chain:** on 360 volumes `fsck` reports a chain ending in anything but all ones as an error and `--fix` writes the
  proper mark. Reading still works.
- **Security sector:** `info` shows the logo (size and whether it has its hash), the hash and the RSA signature, which is not
  checked. Its own SHA-1, so as to add no dependency.
- **Texts:** removed two leftover lines of `help` about `diff list` and brought the Spanish manual page up to date.
- **Tests:** 6 new ones (they pass since the December 28 merge).

## Changes of December 26, 2026

- **Arch package** (`packaging/arch/PKGBUILD`, `freexplorer-rs-git`) and **AppImage** (`packaging/appimage/`, and a new job in
  `release.yml`).
- **`info`:** model and firmware from the security sector and, for a USB drive, who set it up, device ID and speeds.
- **Memory units:** the *System Cache* is now a console cache (SFCX) unless it has the `XTAF` signature.
- **polkit helper** (`freexplorer-rs-helper`): root only opens the disk and hands the descriptor to the window.
- **Window:** *Repair...* (`fsck --fix`), new folder, rename, move and *Skip unreadable parts*.
- **Deleted files in the mount:** `mount --deleted` and *Show deleted files*, read-only.

Tested with images, with real FUSE mounts, with a loop device for the helper, building the package with `makepkg` on Ubuntu and
running the AppImage. **Not tested:** a real Xbox 360 disk or USB drive, a real memory unit, a real polkit agent, the package
installed on Arch and the new GitHub Actions jobs.

## Changes in 1.0.0-rc.3

- **`diff undo`** (`changes.rs`, `overlay.rs`): copies back only the blocks `diff apply` wrote. Each is checked against the original SHA-256 kept in the changes file, the drive must not have changed, and the result is simulated and run through `fsck` before writing. It can be gone on with if interrupted.
- **Fast `diff list`:** a file isn't read if it takes up the same places on both sides and none is in a block of the changes file. A 300-round random test compares its answer with reading everything, including rewrites that keep the date, traded entries and crossed chains. `--full` gives the earlier behaviour. The window uses the fast way.
- **`rescue`** (`rescue.rs`): an image of a failing drive the GNU `ddrescue` way, with a map in its format, resuming, `--retries` and `--reverse`. The image is marked incomplete until it finishes without bad sectors.
- Also, from earlier work in this candidate: restoring deleted files in place, recovery from the window, `--json`, a typed API in `fx-core`, an explorer in the window and the fix for entries that showed up again.

## Documentation update (December 24, 2026)

Only Markdown files changed; the code was neither touched nor built. The documents were checked against the code:

- Workflows: `ci.yml` checks, lints and tests on all six platforms, and `fuzz.yml` also runs on pull requests.
- Command-line guide: `format --compat-flavor`, `version` and the aliases were missing; `--cluster-size` and `--label`
  affect Content only; `new-image --size 5G` is too small; a cancelled `backup` or `restore` exits with code 1.
- The comparison said any cluster size is accepted on opening: it is powers of two from 512 B to 64 KiB.
- The build guide cloned the original repository instead of the fork.
- Work-list items 8 and 14 were shown as pending here but are done.
- The comparison now covers FATXplorer (from its public information) and the possible xdvdfs integration.
- December 25: the cache partitions are noted as pending and the characters valid on a 360 are documented.
- Merged with 1.0.0-rc.3: the physical-drive test plan now covers `rescue` and `diff undo`, and the window guide the
  fast comparison.

## Documentation update (December 26, 2026)

Only Markdown files changed; the code was neither touched nor built.

- [Velocity-Next](https://github.com/Mordaur/Velocity-Next) is now the main reference, ahead of free60, FATXplorer, FATX and the original.
- The comparison now opens with whether this version meets those standards, and lists what could be taken from Velocity-Next.
- Found while comparing: on a USB data partition the console would use 4-byte entries and the program picks them by size. It
  also accepts chain endings the console would see as damaged.
- The Velocity-Next wiki was read through search-engine excerpts, so some details may not have been seen.

## Documentation update (December 27, 2026)

Only Markdown files changed; the code was neither touched nor built.

- The comparison now reflects the December 26 changes: security sector, memory units, polkit helper, window,
  `mount --deleted`, Arch package and AppImage.
- The FAT width on a USB data partition is unchanged (item 17).
- The physical-drive test plan covers the new features.

## Work-list status

| item | status |
|---|---|
| Deleted-file recovery: read-only core (`undelete.rs`), with four confidence levels | done |
| Deleted-file recovery: list and extract (`recover`, `--extract`) | done; the CLI command is `recover` and has no `--list` option (listing is the default) |
| Deleted-file recovery: restore in place (`restore.rs`, `recover --restore`) and the *Recover...* window in the GUI | done; tested with images, not with a physical drive |
| 1. Sector size in `list`, `info` and the GUI | done |
| 2. Running without root: documentation, udev rule, `.desktop` file and icon | done |
| 3. Tests with 4096-byte sectors (`.fxdiff`, backup, restore, `put`, `get`) | done, including real CLI commands through a test-only hook |
| 4. Remove sector size from `.fxdiff` identity | done; older files still open |
| 5. `--json` output | done for `list`, `info`, `fsck` and `diff list` |
| 6. `diff undo` | done |
| 7. `cargo-fuzz` fuzzing | done (four targets); one real bug was found and fixed |
| Reduce Windows `unsafe` surface | done: high-level Win32, Registry, DLL-loading and UAC operations use safe wrappers; 10 explicit FFI `unsafe` expressions remain in three Windows-specific areas |
| 8. Typed `fx-core` API for review, apply and discard | done: `fx-core/src/changes.rs` and `transfer.rs`; the GUI no longer reads command-line text |
| 9. Privilege helper (`polkit`/`pkexec`) for the GUI | done: `freexplorer-rs-helper`; tested with a stand-in `pkexec`, not with a real polkit agent |
| 10. Functional `fsck --fix` | done: chains, sizes, shared clusters, orphans moved to `lost_found`, and unreadable folders (mark entries, truncate at 4096, or remove the folder with a note); random-damage tests included |
| 11. Fast `diff list` | done: only reads what could differ; `--full` reads everything |
| 12. `ddrescue`-style recovery | done as `rescue`; tested with a simulated drive and map compatibility with GNU ddrescue 1.27, not with a really failing drive |
| 13. Volume write ordering with barriers and 4096-byte blocks | pending |
| 14. Integrated file browser | done: *Browse...*, with new folder, rename, move and tolerant copy; `fsck --fix` from *Check* |
| 15. Possible [xdvdfs](https://github.com/antangelo/xdvdfs) integration for original Xbox and Xbox 360 game discs | to be studied; scope and ideas in the [comparison](docs/COMPARISON.md#possible-xdvdfs-integration) |
| 16. Open the caches (`syscache`, `gamecache`) of a 360 hard drive read-only when they hold FATX | done on December 27; tried with images only; details in the [comparison](docs/COMPARISON.md#cache-partitions-of-a-360-hard-drive) |
| 17. 4-byte entries on a USB data partition | in the code since December 27; builds and passes its tests; still to be tried with a real stick |
| 18. Ideas taken from Velocity-Next (readable names, STFS and SVOD packages, profiles); end of chain and security sector are already in the code | to be studied; [comparison](docs/COMPARISON.md#2-things-from-velocity-next-that-could-be-added) |

## Fixes

- **`fsck --fix`:** orphaned clusters are no longer freed when the scan finds structural errors. It first discovers all orphaned clusters without writing, then repairs only if the complete error count is zero. Error and warning totals no longer depend on the message-display limit.
- **Damaged directories:** directories with more than 4096 entries or entries with impossible name lengths are rejected. If reading fails, partially created nodes from that attempt are discarded.
- **Read-only attribute:** writes, truncations, deletions and renames of files marked `READ_ONLY` are blocked in the FATX core and in the mount layers.
- **Write overflow:** `offset + length` is checked before modifying a file.
- **Content partition geometry:** an alternative geometry is accepted only if its root directory passes a basic check; the volume is not mounted if no alternative appears consistent.
- **Physical disks:** a disk is re-enumerated before opening, and its identity/location/capacity/geometry and available identifiers are compared. Protection against the system disk and mounted volumes is re-evaluated using current data. Linux retains exclusive write opening; Windows requests exclusive write access.
- **Backups:** the `.sha256` file is created without overwriting an existing file, and cleanup after a failed backup removes only files created by that operation.
- **Writable mounts:** the CLI, GUI and read/write mounts reject volumes with structural errors found by the preliminary check.

## Stage one: data integrity and try-out mode

- **`FXDIFF02` format:** the changes file stores SHA-256 hashes of the original and replacement 4 KiB block for every modified block, plus a disk-identity fingerprint. Older `FXDIFF01` files are rejected and must be recreated. See “Changes-file identity” below for what binds a file to a disk.
- **Reviewing changes:** `freexplorer-rs diff list <target> --diff FILE [partition]` compares FATX trees and hashes files to identify additions, deletions and modifications. It can be cancelled.
- **Explicit application:** `diff apply <target> FILE BACKUP` requires confirmation, verifies the base, checks `fsck` on the modified view, creates a full SHA-256-verified backup, rechecks original blocks after the backup, applies the changes and runs `fsck` on the resulting device after asking the system to forget its cache so the check reads what was written. The `.fxdiff` and backup are retained. The operation is not atomic, but can be resumed (see below) and the backup must be kept on another physical disk.
- **Discard:** `diff discard FILE` asks the user to type `yes`; `--yes` skips that prompt for automation.
- **Copying to FATX:** `put --verify` flushes pending volume data, asks the system to forget its cache, rereads every copied file and compares its SHA-256 with the source. It then reopens the volume from scratch and runs `fsck`, which also detects a damaged FAT or directory. `put --dry-run` writes nothing and reports conflicts, invalid FATX names, shortened names and case-insensitive collisions.
- **Tolerant reading:** `backup --tolerate-read-errors` uses two passes (first complete reads, then damaged areas sector by sector), replaces only unrecoverable areas with zeros and writes a `.bad-sectors.txt` manifest. It stops and deletes its output if 64 MiB in a row are unreadable (`--max-unreadable` changes the limit). `get --tolerate-read-errors` does the same for file ranges, groups consecutive unreadable sectors and uses the same limit. The `.sha256` file keeps an incomplete-backup marker, so deleting the report does not remove the safeguard. Incomplete backups cannot be restored without `restore --allow-incomplete`.
- **Power-loss tests:** one test records the writes from a FATX operation and replays each prefix against a clean image, checking that `fsck` reports no structural errors. Another simulates a disk cache that loses, reorders and truncates writes made after the last `flush`, verifying that previously confirmed data survives and damage is limited to data created afterward.

## Stage two: GUI usability

- **Review, apply and discard changes:** the “Try-out changes...” button opens a window with all three actions. They use the same `fx-core` logic (`changes.rs`) as `diff list`, `diff apply` and `diff discard`, keeping both interfaces consistent. Applying asks for the backup location and, for a physical disk, requires typing its name; for an image, it uses a checkbox.
- **External unmount detection:** on every frame, the GUI checks whether a user unmounted with `fusermount3 -u` or `umount`; the row returns to “not mounted” and pending state is saved. This is not possible on Windows because the driver does not report it.
- **Saved mount preferences:** mount folder, long names, owner, group, mask and the try-out mode/file are retained between runs (`settings.json`, alongside dark mode). “Allow writing” is deliberately not saved.
- **Tolerant backup in the GUI:** a checkbox in the backup window displays a summary of unreadable areas. Restoring an incomplete backup shows a warning and requires an explicit checkbox.
- **egui 0.37:** `eframe` and `egui_extras` move from 0.36.2 to 0.37.0. The only code change was `Id::new` to `Id::unique`, which generate the same identifier. Rust 1.95 is required.

## Changes-file identity

A `.fxdiff` no longer depends on how the disk is connected (`/dev/sdX`, disk number, bus, model or USB adapter), or on where an image is stored. It is bound to the exact size and contents at five points on the disk, always at 4096-byte multiples. The sector size used to expose the disk no longer matters: the same disk viewed with 512-byte or 4096-byte sectors accepts the same file. Every changed block is checked against its hashes again before being overwritten. The file stores a note about the disk and its connection; `diff list` and `diff apply` display it as `Made for:` and `Used with:` alongside the current connection. Files created by earlier versions, which also depended on the connection, still open as long as the disk is connected in the same way. Known consequence: an exact clone of a disk accepts the same changes (this remains safe because each block is checked individually).

## Interrupted application

If `diff apply` is interrupted, run it again with the same file: it checks every block, skips those already matching the requested result, writes the rest and rejects anything else. If everything is already applied, it reports that and writes nothing. `diff list` reports how many blocks have already been written. A backup made while resuming represents the disk as it exists at that time; keep the backup from the first attempt too. Once writing begins, the operation cannot be stopped safely.

## Cache-bypassing verification

The rereads performed by `put --verify`, backup verification, restore verification and the `fsck` after `diff apply` happen after asking the system to forget its cache (`posix_fadvise` and `BLKFLSBUF` on Linux; macOS raw device `/dev/rdiskN` does not use the cache). This is not possible on Windows or for images on macOS; results report `read_back_uncached` so output can warn that a reread may have come from memory.

## Tests added to the code

Tests were added for offset overflow, `READ_ONLY` attribute protection, orphan repair with uncertain ownership, out-of-range directory entries, clusters hidden by invalid entries, the `fsck` message limit, checksum-file protection and stale disk-metadata detection. Later rounds added tests for identity (same disk on another port, moved or copied image, old file, different disk), interrupted and resumed application, two-pass tolerant backup and its limit, cache-bypassing verification, saved preferences, GUI windows rendered without a display and the complete try-out flow.

## Sector size and running without root

- **Visible sector size:** `list`, `info` and the GUI drive list report how the system addresses each disk (`512 B sectors`) and, where available (currently Linux, from `queue/physical_block_size`), the drive's physical storage size (`512 B sectors, 4096 B physical` is a 512e disk). If a disk appears with 4096-byte sectors, which a console does not use, the program warns that this is usually the USB adapter's 4K mode.
- **4096-byte-sector tests:** a simulated device that accepts only complete, aligned sectors (and counts every unaligned access) exercises byte-level access, formatting and scanning a console drive, reading files, `fsck`, copying and restoring between 512- and 4096-byte devices, a backup ending inside a sector and applying changes. No access was misaligned, and results matched the 512-byte device. No real 4096-byte drive was tested. `put` and `get` were added to this testing (writes in chunks that do not match sector boundaries; full, small-chunk and mid-sector reads; delete, move and rewrite; then reopen the device from scratch), along with tolerant backup of unreadable 4096-byte sectors and try-out changes created through one adapter and applied through the other. Real CLI commands are tested separately against the same kind of device (see below).
- **Fuzzing (`fuzz/`):** `cargo-fuzz` has four targets: partition scanning, volume opening (including traversal, reading, `check`, deleted-file search and `repair`), the `.fxdiff` reader and the GUI preferences reader (which also verifies that saved settings parse back identically). Seeds are available (`cargo run --example make_seeds`) along with a README. Fuzzing found a real bug: `find_deleted` (`recover`) could loop forever when a folder entry pointed to the cluster of an already-visited folder, because it repeatedly entered the same folder with new nodes. Each folder is now visited once and this is reported in the notes. About 600,000 more executions ran after the fix without another failure. The `.fxdiff` reader gets only a little beyond the header because each record contains a SHA-256 that a fuzzer cannot guess. To reach the preferences reader, `parse` and `render` in `settings.rs` were changed from private to `pub(crate)`.
- **`fsck --fix` and unreadable folders:** a folder with a valid chain but impossible filename lengths, or more than 4096 entries, no longer remains an unrecoverable error. The program offers, in this order: (1) mark impossible entries as deleted (safe and the default; their referenced data is moved to `lost_found` as files), or truncate the folder after the 4096 entries the console reads (unsafe); (2) if that is declined, remove the folder from the tree. Its names are lost, but its clusters and those of its contents are moved to `lost_found`, and `lost_found/README.txt` records the original folder and which `FILE` contains its entries. The root is never removed. `--auto` and `--yes` never remove folders. Tests cover each case and random damage (chains, sizes, first clusters, impossible names, overwritten folders, missing clusters or clusters redirected to another chain), verifying that repair terminates, leaves no errors, does not prompt on a second run and preserves untouched files (`FX_REPAIR_SEEDS=20000` runs many more volumes; all 20,000 passed).
- **`.fxdiff` identity without sector size:** new files are bound to exact size and contents at five 4096-aligned points, without sector size, so the same disk viewed through another 512- or 4096-byte adapter is no longer rejected. `apply` also does not compare the destination's sector size. Files from earlier versions still open through either adapter: they are checked using the sector size stored in their header. This was verified against hashes computed by the previous version on the same test disks. Exact size is still required: an adapter that truncates the last incomplete sector presents a different size.
- **No explicit `unsafe` on Linux and macOS:** all 34 previous uses were removed. Calls that previously used `libc` (`geteuid`, `getegid`, `chown`, `access`, `statvfs`, `posix_fadvise`, `setsid`) now go through `rustix` (safe wrappers) or the standard library (`std::os::unix::fs::chown`). Every crate declares `#![deny(unsafe_code)]` (the CLI uses `#![forbid(unsafe_code)]`), so new `unsafe` code fails to compile. On Windows, this review replaced higher-level Win32, Registry, DLL loading, token/elevation and GUI UAC operations with safe `winsafe`/`winreg` abstractions. Ten explicit `unsafe` expressions remain in three narrow areas: raw device/file IOCTLs and power requests, WinFsp's version/security-descriptor FFI, and copying a descriptor into a WinFsp-owned buffer. These are isolated in Windows-specific modules, with `#[allow(unsafe_code)]` applied only to the functions that contain those calls; they remain because their contracts expose raw handles, pointers or buffers. The Windows-specific code still needs actual compilation and runtime validation on the GitHub Windows runners. Three behavioral changes are worth knowing: (1) `drop_file_cache` no longer sends `BLKFLSBUF` to the disk (there is no safe way to do so); it only calls `posix_fadvise(DONTNEED)` after syncing, dropping clean cached pages. This was not tested on a real block device and is used by `put --verify` and backup to reread what actually reached the device. (2) `mount --background` no longer uses `pre_exec`; the child process calls `setsid` when it starts (tested: it becomes its session leader, has no terminal, keeps the mount working and exits when unmounted). (3) on macOS, a path's filesystem type is determined by parsing `/sbin/mount` output rather than using `statfs` (parser tests exist, but this was not tested on a Mac). `fx_core` and `fx_platform` were checked for `x86_64-pc-windows-msvc` and `aarch64-apple-darwin`, and the `rustix` calls used by mounting were found to exist on macOS; the mount crate and CLI could not be compiled for those systems here (`WinFsp` needs libclang and Windows headers; `fuser` needs macFUSE).
- **`put`, `get` and the rest of the CLI with 4096-byte sectors:** real CLI commands (`put --verify`, `get`, `mkdir`, `mv`, `rm -r`, `label`, `fsck`, `format`, `backup`, `restore`) were tested against a simulated device that accepts only complete 4096-byte sectors, and against a 512-byte device for comparison. For this, `Target::open` recognizes in-memory registered devices only in tests (`#[cfg(test)]`). Results matched the 512-byte device, and no access was misaligned, except that a real bug was found: `get --tolerate-read-errors` reread in fixed 512-byte chunks, so a bad 4096-byte sector was requested **nine times** (the large read plus eight chunks, each retrying the whole sector) on an already failing disk. Chunks now use the device sector size (`FatxVolume::sector_size()`, newly added), so the large read and sector read request it only twice. The `.bad-sectors.txt` report records one 4096-byte range at the correct location. Other divisions by 512 in `format`, `diff` and `--offset/--size` round byte lengths and do not affect 4096-byte devices.
- **Directory traversal:** every recursive traversal was reviewed. A folder entry pointing to a cluster belonging to another already-visited folder (reported by `fsck` as “cluster used by another file or loops back”) could make traversal never terminate because each loop created new nodes. `check`, `repair`, PC-to-FATX `put` (PC symbolic links are skipped) and mounting (which lists one folder at a time) were already protected. The missing cases were `find_deleted` (`recover`), which could loop forever; `get`, which created about 2,000 nested folders on the PC and copied files at each level until the path became too long (and could fill the test disk while extracting from a damaged volume); `diff list`, which hashed files 256 times before failing; and, although the CLI currently cannot reach it because writes to structurally damaged volumes are blocked, `rm -r` (infinite recursion and, worse, freeing a cluster shared with another folder) and the path-length check when moving a folder (`deepest_below`, infinite recursion and growing memory use). Now `recover` visits each folder once and reports it; `get` skips the entry, counts it as a failure and copies the rest; `diff list` fails immediately with a clear message; `rm -r` checks everything before deleting anything and refuses without deleting; and `deepest_below` terminates when the path no longer fits. There is one test per traversal; the `find_deleted` and `deepest_below` tests hang or exhaust memory if the protection is removed.
- **Running without root on Linux:** the GUI and CLI need only permission to access the device file. `packaging/70-freexplorer-rs.rules` is a deliberately commented template for granting a group access to a specific drive; `packaging/freexplorer-rs-gui.desktop` adds the GUI to the applications menu, with the icon already used by the window (`crates/fx-gui/assets/icon.png`, which the README says to install as `freexplorer-rs`). The permission-denied message mentions this alternative. Non-privileged access could not be tested on this machine because its system blocks unprivileged block-device access even when file permissions allow it.

## Documentation

The documentation was rewritten to reflect the current state. `README.md` is now a summary (features, status, warnings and quick start) linking to `docs/CLI.md` (all commands and options, recipes and generated files), `docs/GUI.md` (each GUI button and its CLI equivalent) and `docs/BUILDING.md` (per-system requirements, building, installation, running without root on Linux, checks and common problems). The `man/freexplorer-rs.1` and new `man/freexplorer-rs-gui.1` pages describe the same behavior as manual pages and were checked with `groff -ww` without warnings. `PHYSICAL_DISK_TEST_PLAN.md` now includes physical tests for 4096-byte sectors, `fsck --fix` and `recover`. Everything is also available in Spanish: `README.es.md`, `docs/es/` (`CLI.md`, `GUI.md`, `COMPILAR.md`), `fuzz/README.es.md` and manual pages under `man/es/man1/` (checked with `groff -k -ww` without warnings); each document links to its counterpart. `docs/COMPARISON.md` (and `docs/es/COMPARATIVA.md`) compares FATX 1.20 (SourceForge), FATXplorer (from its public information), the original freeXplorer-rs and this version. It covers features FATX has that are missing here (deleted files visible in the mount, in-place restore, etc.), each project's documented TODO items (FATX's `TODO`) and suggestions missing from all three; undocumented items are marked as unknown rather than assumed absent. The guides were checked against the compiled program (`ls -l`, `info --usage`, `format` with and without confirmation, `new-image`, symbolic links in `put`, and `get` without `--force`), which led to several corrections: for example, a complete console layout requires a little over 5 GiB and `format` on an image also asks for confirmation.

## Remaining limitations

- No physical drive was tested in this review. `diff apply`, bad-sector recovery, backups and restores still require controlled testing with images and then with a disposable physical drive. Cache dropping was measured on regular files, not a block device.
- Revalidating a device reduces the risk of using stale enumeration data, but no name/path/metadata check can eliminate hardware races completely or identify every USB adapter that does not expose a stable serial number.
- `diff apply` warns that the backup must be stored on another physical disk, but cannot prove that the chosen destination belongs to a different device across every USB, RAID, volume and filesystem combination. Check this manually. Application is not atomic: after a power loss, rerun it with the same `.fxdiff` or restore the verified backup.
- A power loss can damage data that was being created but had not yet been confirmed with a `flush` (for example, a new folder whose directory entry reached the disk but whose contents did not). Simulated tests showed no damage to earlier confirmed data, but they do not replace real power cuts, internal disk caches or USB adapters.
- Tolerant reading recovers readable content but cannot reconstruct lost sectors and does not cover directory or metadata errors. Resulting files and backups are incomplete, and unreadable ranges are replaced with zeros. A severely damaged disk can take a very long time; a tool such as `ddrescue` is more suitable for that case.
- Windows and macOS: only `fx-core` and `fx-platform` were compiled in the source review described here. The mount layer (WinFsp, macFUSE) and programs depending on it were not compiled there, and nothing was run there (that applies to that local review; today `ci.yml` is set up to build and test the whole workspace on all six platforms, and Actions shows the result). Windows cannot drop the cache or detect an external unmount.
- The GUI was visually checked only with X11 on a virtual display, in light mode.
- `.fxdiff` still requires the exact same disk size: an adapter that truncates the final incomplete sector reports a different size and is rejected. A `.fxdiff` created by this version is not opened by the previous version (identity changed), although this version opens files from the previous one.
- `fsck --fix` and `recover` were tested only with images, simulated damage and fuzzing. Removing a folder from the tree loses its original names; this is intended for images or copies, not the only copy of the data.
- Fuzzing of the `.fxdiff` reader gets only slightly beyond the header because every record contains a SHA-256 that a fuzzer cannot guess. Normal tests cover the rest.
- Since December 26 the window repairs and its explorer makes folders, moves and renames. `new-image`, `rescue` and `diff undo` are still not in it.
- **Fixed:** if a folder had entries left after its end marker, `put`, `mkdir` and `mv` could write over that marker and make an old entry with free clusters show up again. Those entries are now marked deleted when something is written where the end was.
- **Behaviour change:** the first Ctrl+C during `get` or `put` now stops the copy and removes the file that was half way (before, they didn't notice it and a second Ctrl+C was needed, which killed the program).
- The physical-drive validation sequence is in [PHYSICAL_DISK_TEST_PLAN.md](PHYSICAL_DISK_TEST_PLAN.md).

## Security and dependency review (1.0.0-rc.2)

- Replaced higher-level Win32 calls with safe `winsafe` wrappers, manual Registry FFI with `winreg`, and GUI elevation with `winsafe::ShellExecute`.
- Reduced explicit Windows `unsafe` expressions from 19 to 10 in the current source tree. The remaining FFI is limited to device/file IOCTLs, power requests, WinFsp version/security-descriptor calls and copying a descriptor into a WinFsp-owned buffer. These boundaries require review of raw handles, pointer validity, buffer lengths and ownership; they should not be removed just to reduce the count.
- Replaced `chrono` with `jiff` following Chrono's unmaintained advisory. Public FATX date/time types now use `jiff::civil::DateTime`; downstream users of the API must migrate that type.
  Example: replace `chrono::NaiveDateTime` with `jiff::civil::DateTime`; construct values with `jiff::civil::date(2024, 5, 17).at(13, 45, 30, 0)`. The FATX timestamp fields remain local civil time; conversion to an instant uses the host time zone.
- Updated `winfsp` to 0.13.3 and `sha2` to 0.11.3. Kept egui/eframe 0.37 to avoid an unrelated API migration in this revision.
- After dependency changes, regenerate and commit `Cargo.lock` with `cargo update` before publishing a Release (the release workflow builds with `--locked`).
