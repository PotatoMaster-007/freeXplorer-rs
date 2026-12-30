# Comparison: Velocity-Next · free60 · FATXplorer · FATX · original freeXplorer-rs · this version

**English** · [Español](es/COMPARATIVA.md)

This document compares this version (1.0.0-rc.4) with what is known about the format and the tools for Xbox 360 drives, and
says **whether it meets those standards**. Where sources disagree, the one higher in this list wins:

1. **Velocity-Next** ([project](https://github.com/Mordaur/Velocity-Next) and [wiki](https://github.com/Mordaur/Velocity-Next/wiki)): a Qt application, with rules taken from the console's kernel and
   checked against a real drive.
2. **free60** ([FATX page](https://free60.org/System-Software/Systems/FATX)): community wiki on the on-disk format.
3. **FATXplorer**: Eaton Works' paid, closed-source application (latest release seen: 3.0.0.27459, beta 37 hotfix 3).
4. **FATX**: Christophe Duverger's SourceForge project, version 1.20.
5. **Original freeXplorer-rs**: the `AlvaroEPena/freeXplorer-rs` repository, version 1.0.0, which this fork starts from.

Updated on December 28, 2026.

## How to read this, and where each fact comes from

| symbol | means |
|---|---|
| ✅ | has it or meets it |
| 🟡 | partly, or with limits that are explained |
| ❌ | does not have it or does not meet it |
| ❔ | **I could not verify it**: neither the documentation nor the code settles it. This does not mean it is absent |
| — | does not apply |

- **Velocity-Next:** its README, releases and wiki. **The wiki was read through search-engine excerpts**, because GitHub
  limited direct requests, so some rows or paragraphs may not have been seen. I did not build or run the program or review
  its code. Its kernel rules are reverse engineering of a devkit kernel (16547), not Microsoft documentation.
- **free60:** a community wiki, not an official specification.
- **FATXplorer:** there is no code to read and I did not run it. ✅ means “the author says so”.
- **FATX:** code and manuals, reviewed on December 21 without building it. Its column has not been reviewed again.
- **Original:** code built and tested on December 21 (225 tests).
- **This version:** 599 tests pass (Rust 1.100.1, Linux x86_64), and `cargo fmt --check` and `cargo clippy -D warnings` are
  clean (December 28). † marks what has only been tried with simulated images. **Nothing in this document was checked against
  a real drive of our own.**

All the links are gathered in [section 11](#11-sources-and-links).

## 1. Does this version meet the standards?

In almost everything, yes. **One point is met only in part**, the hard drive caches, and several have **not been tried on
real hardware** (marked †).

### Drive and partitions

| rule | source | this version | status |
|---|---|---|---|
| FATX partitions of a hard drive: SysExt `0x10C080000`, SysExt2 `0x118EB0000`, Xbox 1 `0x120EB0000`, Content `0x130EB0000` | Velocity-Next, free60 | the same | ✅ |
| 16 KiB clusters on those partitions | Velocity-Next | formats them so | ✅ |
| Caches: SFCX as shipped; always check the signature, and the FAT, before trusting them | Velocity-Next, FATXplorer | checks the signature and that the root folder makes sense, then opens them read-only; the FAT is not checked first † | 🟡 |
| Offsets on a USB stick and header of a devkit drive | free60 | the same | ✅ |
| Security sector at `0x2000`: serial, firmware, model, sectors, logo and signature | Velocity-Next, free60 | reads all of it, the logo with its hash (`info`); the signature is not checked † | ✅ |
| System cache of a memory unit: SFCX | free60 | SFCX, unless it has the `XTAF` signature | ✅ |

### Volume and FAT

| rule | source | this version | status |
|---|---|---|---|
| Big-endian `XTAF` header; FAT at `partition + 0x1000` | Velocity-Next, free60 | the same | ✅ |
| Clusters of 4 KiB at least | free60 | formats 4 to 64 KiB; opens from 512 B to 512 KiB, read only above 64 | ✅ |
| 4-byte entries from `0xFFF0` clusters and 2-byte below | Velocity-Next, free60 | the same | ✅ |
| **USB data partition: always 4-byte entries** | Velocity-Next | 4 bytes, unless the table shows 2-byte entries † | ✅ |
| End of chain is only `0xFFFF` or `0xFFFFFFFF` | Velocity-Next | `fsck` reports other values as damage and fixes them; reading still accepts them so the file can be copied out † | ✅ |
| A free, out-of-range or repeated cluster inside a chain is damage | Velocity-Next | treats it as damage | ✅ |
| An empty file has no chain | Velocity-Next | the same | ✅ |

### Folders, names and dates

| rule | source | this version | status |
|---|---|---|---|
| 64-byte entries, names of 42 at most | Velocity-Next, free60 | the same | ✅ |
| A folder ends at `0x00` or `0xFF`; `0xE5` marks a deleted entry | Velocity-Next | the same | ✅ |
| The root may span several clusters; there is no `.` or `..` | Velocity-Next | the same | ✅ |
| Up to 4096 entries per folder | Velocity-Next, free60 | the same (FATXplorer says it allows more) | ✅ |
| Characters: everything printable but thirteen | Velocity-Next | the same set when writing | ✅ |
| Dates from 1980, in 2-second steps; creation, write and access | Velocity-Next, free60 | the same | ✅ |

### What is not met or needs confirming

1. **Hard drive caches †.** They are opened read-only when they begin with `XTAF` and the root folder makes sense, but the
   FAT isn't checked beforehand (`fsck` on them does check it). Where the volumes start and how long they are still needs
   confirming on a real drive.
2. **Small USB sticks †.** The 4-byte rule comes from the Velocity-Next wiki. The program also looks at the start of the
   table: if it starts like a 2-byte one (`FFF8`), it reads it that way, so as not to break a stick that doesn't follow the
   rule. Before writing to a stick with less than 1 GiB of data, check that `ls` shows what the console put there.
3. **End of chain †.** If on a drive only the console has touched `fsck` reported many chains for this, the rule would be
   wrong: don't use `--fix` and note it down. Original Xbox volumes are still accepted from `0xFFF8`.
4. **Logo and signature †.** Where the logo's length is comes from free60, which doesn't say in what byte order, and its hash
   has not been seen to match on a real drive. The signature is shown but not checked: that needs Microsoft's key.

## 2. Things from Velocity-Next that could be added

Ordered by what they bring to working with real 360 drives:

1. **Check the FAT before opening a hard drive cache** (they are already opened read-only, after checking the signature and
   the root folder).
2. **Readable names**: the content type of each folder and the game's name taken from its own packages, with no Internet.
3. **Reading STFS and SVOD packages** (saves, DLC, Games on Demand): title, thumbnail and checking their hashes to find
   damaged files.
4. **Profiles and the right destination**: warn about saves without their profile (`FFFE07D1/00010000/<XUID>`) and put each
   package in its folder when copying it.

Already done from the previous list: model and firmware of the security sector in `info`, the helper that asks for
privileges, hard drive caches read-only, 4-byte entries on USB and the warning for invalid chain endings (the last three
not tried on real hardware).

Signing or re-signing packages is left out of this list: it needs console keys and managing drives doesn't require it.
Velocity-Next is GPL-3.0, compatible with this fork's licence; if any of its code is taken, credit has to be given and the
README sentence saying there is no code from other tools has to change.

## One sentence for each project

- **Velocity-Next** browses and edits 360 drives and USB sticks in a window and understands the console's files (STFS
  packages, profiles, Games on Demand, ISO, XEX). I did not see it document mounting, formatting, backups or repair.
- **free60** is not a program: it is the description of the on-disk format.
- **FATXplorer** is the broadest in console features: Xbox 360 and original, mounting on Windows, formatting, preparing
  drives and SSDs, recovery and content management (the last two in 2.5). It is paid, closed and Windows-only.
- **FATX** is the Linux command-line tool: mount, format, label, repair and recover deleted files.
- **Original freeXplorer-rs** is the cross-platform alternative with a window for hard drives and images.
- **This version** builds on the original and adds FATX's strengths (repair, deleted-file recovery, trying changes, opening
  USB sticks and memory units) and new safeguards, such as `rescue` and `diff undo`. On Linux the window repairs,
  manages folders, shows deleted files when mounting and asks for the password through polkit; there is an Arch package
  and an AppImage.

## 3. Identity

|  | Velocity-Next 0.3.2 | FATXplorer (3.0 beta / 2.5) | FATX 1.20 | original freeXplorer-rs 1.0.0 | This version 1.0.0-rc.4 |
|---|---|---|---|---|---|
| Author / origin | Mordaur; a continuation of Velocity | Eaton Works | Christophe Duverger (SourceForge) | AlvaroEPena (GitHub) | based on the original (AlvaroEPena) |
| Language | C++20 (Qt 6) | .NET (the 3.0 beta uses .NET 10, 2.5 uses .NET Framework); source not published | C++ (C++26, CMake 3.30) | Rust | Rust (needs 1.95 or newer) |
| License | GPL-3.0 | proprietary, closed source; trial and one-time paid licence (US$25); SSD Maker-only licence US$3 | GPL-3.0 | GPL-3.0 | GPL-3.0 |
| Interface | window (Qt); its `XboxInternals` library can be used on its own | window only (I found no documented command-line mode) | command line only (5 programs + `fatx`, which groups them) | window (egui) and command line (`freexplorer-rs`) | window and command line |
| Installation | downloadable bundles: zip (Windows), tar.gz (Linux, needs Qt 6.12) and unsigned dmg (macOS) | downloadable app with updater and mounting driver; betas expire (beta 37 hotfix 3 on March 31, 2027) | build with CMake; `INSTALL` and manual pages | one executable per program, no installer | Arch package, AppImage or Release archive; polkit helper, `udev` rule, `.desktop` file and a guide per system |
| Systems | Windows and Linux; macOS not verified on hardware | Windows only (7 SP1 or newer) | Linux with FUSE 3; Windows and macOS not documented | Windows and Linux; macOS written but never run | Windows and Linux; macOS written and included in CI, but not tried by hand on a Mac |
| Mounting | ❔ | its own Windows driver (virtual disks) | FUSE | WinFsp (Windows), FUSE (Linux), macFUSE (macOS) | same as the original |
| Documentation | `README`, `BUILD.md`, `CHANGELOG.md` and a wiki that backs each format rule | website, announcements, release history and knowledge base (in English) | `README`, `INSTALL`, 6 manual pages | only `README.md` | `README`, CLI, window and build guides, 2 manual pages, physical-drive test plan, change log, all in Spanish and English |
| Continuous integration | ✅ with ASan/UBSan and LZX and XEX fuzzers | ❔ | ❔ (the package has coverage and analysis scripts, but no CI configuration) | ❌ (no `.github`) | ✅ 4 workflows: CI (check, Clippy and tests on six platforms), coverage, fuzzing (PRs, weekly and manual) and Release for six targets |

## 4. What each one does, area by area

### What it can open

|  | Velocity-Next | FATXplorer | FATX | Original | This version |
|---|---|---|---|---|---|
| Console hard drive | ✅ | ✅ retail and XDK | ✅ (`--table hd`, the default) | ✅ | ✅ |
| Image of a drive or a partition | ❔ | ✅ (*Load Backup*; also creates and formats files) | ✅ (plain file, `--table file`) | ✅ | ✅ |
| USB stick a console set up | ✅ | ✅ (*Load USB Dir*) | ✅ (`--table usb`; fixed in 1.17) | ❌ | ✅ (the `Xbox360` folder with the `Data0000...` files) |
| Memory unit (MU) | ❔ | ✅ (360 and original Xbox; 360 units need a separate driver) | ✅ (`--table mu`) | ❌ | ✅ (recognized; not tried on a real one) |
| Devkit drive | ❔ | ✅ (XDK drives) | ✅ (`--table kit`) | ❌ | ✅ (recognized; not tried on a real one) |
| Force offset and size | ❔ | ❔ | ✅ (`--offset`, `--size`; the size only with `--offset` or on an image) | ❌ (`info` shows the offsets, but they can't be set) | ✅ (`--offset`, `--size`) |
| Partition names | ❔ | descriptive names in the window; includes XDK partitions such as `Partition3` and `MuEmulation0/1` | `sc gc se1 se2 xdv x1 x2` | `content compat sysext sysext2` and aliases (`syscache` and `gamecache` are listed, but they aren't FATX) | both sets of names (`sc gc se1 se2 xdv x1 x2` and `content compat sysext sysext2 syscache gamecache dashboard`) |
| Security sector (serial and the sectors the console may use) | ✅ reads the sector | ✅ reads it, archives it, adds, wipes or ignores it | ❌ (doesn't read it) | ✅ | ✅ |
| Drive with 4096-byte sectors | ✅ honours the logical sector size (4Kn) | ✅ documented (uses 4K sectors for reads and writes) | ❔ (its code uses a fixed 512-byte block) | 🟡 (its device layer completes single sectors by reading, changing and writing; no tests with a 4096 drive) | ✅ tested with a simulated drive (format, copy, backup, trial changes, CLI `put` and `get`) |
| Original Xbox drive | ❔ | ✅ (3.0): stock, XDK, partition-table drives (F and G) and memory units | ❔ | ❔ | 🟡 opens little-endian FATX volumes from a partition image or with `--offset`/`--size`; does not recognize the drive layout (E, C, X, Y, Z, F, G) |

### Files

|  | Velocity-Next | FATXplorer | FATX | Original | This version |
|---|---|---|---|---|---|
| File explorer without mounting, in a window | ✅ FATX explorer | ✅ *Content* and *Recovery* views (2.5 only) | ❌ (has no window) | ❌ | ✅ *Browse...*: copy in and out, delete, make folders, rename and move, with progress, verification and try-out mode |
| List | ✅ in the window | through the mount and the 2.5 views | through the mount | ✅ `ls`, with `-l` | ✅ `ls`, with `-l` |
| Copy from the drive to the PC | ✅ extracts | through the mount; *Extract* in 2.5 | through the mount | ✅ `get` | ✅ `get`; skips damaged folders that loop; tolerant mode with a report of unreadable sectors |
| Copy from the PC to the drive | ✅ copies files to the drive | through the mount; *Add Content* (2.5) picks the destination folder itself | through the mount | ✅ `put` | ✅ `put`; `--dry-run`, and `--verify`, which reads back and compares SHA-256 |
| Make a folder, delete, move | 🟡 allows editing; I did not see each operation detailed | through the mount | through the mount | ✅ `mkdir`, `rm -r`, `mv` | ✅ `mkdir`, `rm -r`, `mv` |
| Names longer than 42 characters | ❔ | 🟡 reports the invalid name; its notes say you have to rename | ✅ `--cutname` (truncates; can repeat names) | ❌ | ✅ `--cutname` (shortens with a code from the full name, so they don't repeat) |
| Symbolic links on the PC | ❔ | ❔ | ❌ (doesn't implement FUSE's `symlink` operation) | ❔ (the code doesn't treat them apart) | skipped and counted as a failure, never followed |

### Mounting

|  | Velocity-Next | FATXplorer | FATX | Original | This version |
|---|---|---|---|---|---|
| Read-only | ❔ | ✅ (3.0) | ✅ `-t` | ✅ (default) | ✅ (default) |
| Read and write | ❔ | ✅ | ✅ | ✅ `--rw` | ✅ `--rw` |
| Drive letter (Windows) | ❔ | ✅ | — | ✅ `--letter` | ✅ `--letter` |
| Mount folder (Linux/macOS) | ❔ | ❌ (Windows only) | ✅ | ✅ `--folder` | ✅ `--folder` (with checks that it can be used) |
| All partitions at once | ❔ | 🟡 several at once; I found no documented “all” | ❌ (one per mount) | ✅ `all` | ✅ `all` |
| Owner and permissions | ❔ | — | ✅ `--uid --gid --mask` | ❌ | ✅ `--uid --gid --mask` |
| FUSE options (`-o`) | ❔ | — | ✅ | ❌ | ✅ |
| Background | ❔ | ❔ | ✅ (detaches by default; `-f` prevents it) | ❌ (stays in the foreground; Enter or Ctrl+C unmounts) | ✅ `--background` with `--log` |
| Unmount only after some time | ❔ | ❔ | ❌ | ✅ `--hold` | ✅ `--hold` |
| Try changes without writing to the drive | ❔ | ❔ (not documented) | ✅ `--diff` | ❌ | ✅ `--diff`, and the window has a trial mode |
| **See deleted files inside the mount** | ❔ | ❔ (shows them in its 2.5 *Recovery View*) | ✅ `fusefatx -r` | ❌ | ✅ `mount --deleted` and *Mount options* (read-only) |

### Formatting

|  | Velocity-Next | FATXplorer | FATX | Original | This version |
|---|---|---|---|---|---|
| Create a file system | ❔ | ✅ *Formatting Tools* | ✅ `mkfs.fatx` | ✅ `format` | ✅ `format` |
| Choose a partition | ❔ | ✅ | ✅ `-p` | ✅ `--partitions` | ✅ `--partitions` |
| Whole drive as a console does (all partitions) | ❔ | ✅ Xbox 360 and original Xbox (Cerbios and Titan included) | 🟡 (one partition at a time) | ✅ `--all` (and `--whole`) | ✅ `--all` (and `--whole`) |
| Only the Xbox 1 compatibility partition | ❔ | ❔ | ✅ `-p x1` | ✅ `--partitions compat` | ✅ |
| Cluster size | ❔ | ✅ configurable (fixed at 16 KB on the original Xbox E partition) | ✅ `-c` (in 512-byte sectors; the default on small partitions can be under 4 KiB, see section 8) | ✅ `--cluster-size` | ✅ `--cluster-size` (4 KiB to 64 KiB) |
| Label | ❔ | ✅ device name (`name.txt`) | ✅ `-l` | ✅ `--label` | ✅ `--label` |
| Limit the size of Content | ❔ | 🟡 partition sizes can be adjusted (documented mostly for original Xbox) | 🟡 `--size` (only with `--offset` or on an image) | ✅ `--content-size` | ❌ removed: a shorter Content is read back in the wrong place |
| Dry run | ❔ | ❔ | ✅ `-t` | ✅ `--dry-run` | ✅ `--dry-run` |
| Questions / automatic | ❔ | graphical wizard | `-a`, `-n`, `-y` | asks you to type `disk N`; `--confirm`, `--yes` | asks you to type `disk N` or `yes`; `--confirm`, `--yes`, `--no` (`-n`) |
| Empty image to practise on | ❔ | ✅ creates and formats a file (beta 15) | 🟡 formats an existing plain file (`--table file`); I didn't see a command that creates it | ✅ `new-image` | ✅ `new-image` |

### Volume label

|  | Velocity-Next | FATXplorer | FATX | Original | This version |
|---|---|---|---|---|---|
| View | ❔ | ✅ | ✅ `label.fatx` | ✅ (shown by `info` and the window) | ✅ `label` (and a button in the window) |
| Change after formatting | ❔ | ✅ *Device Information* (2.5) | ✅ `label.fatx -l` | ❌ (only set when formatting with `--label`) | ✅ `label` |

### Backups

|  | Velocity-Next | FATXplorer | FATX | Original | This version |
|---|---|---|---|---|---|
| Full copy to a file | ❔ | ✅ *Device Backup/Restore* (2.5); paid editions also back up boot sector, FAT, data area or partition | ❌ | ✅ `backup` | ✅ `backup` |
| Checksum and verification | ❔ | ❔ | ❌ | ✅ `.sha256`, checked on restore | ✅ the same, and reads the copy back after dropping the system cache |
| Doesn't store the empty parts | ❔ | ❔ | ❌ | ✅ (`--no-sparse` stores them) | ✅ (`--no-sparse` stores them) |
| Restore to another drive | ❔ | ✅ (size requirements not documented) | ❌ | ✅ `restore`, `--keep-header`; requires the target not to be smaller | ✅ the same |
| Failing drive: carry on and warn | ❔ | 🟡 *Recovery Mode* (3.0) tries to work around damage to load the drive; no incomplete-copy marking documented | ❌ | ❌ | ✅ `--tolerate-read-errors` in two passes, report of unreadable sectors, copy marked incomplete, a cap on the unreadable |
| Resumable image of a failing drive (map, retries, reverse reading) | ❔ | ❔ (no resumable image documented) | ❌ | ❌ | ✅ `rescue`, with maps in GNU ddrescue's format |
| Between 512 and 4096 drives | ❔ | ❔ | ❌ | 🟡 (the code handles single sectors; no tests cover it) | ✅ tested both ways |

### Check and repair

|  | Velocity-Next | FATXplorer | FATX | Original | This version |
|---|---|---|---|---|---|
| Check without changing anything | ❔ | 🟡 *Problems and Warnings* (2.5) lists problems; no full `fsck` documented | ✅ `fsck.fatx -t` | ✅ `fsck` | ✅ `fsck` |
| Repair | ❔ | ❔ no FAT repair documented (it can restore original Xbox partition tables) | ✅ `fsck.fatx` (fixes what it finds; the manual doesn't say what) | 🟡 `fsck --fix` only frees orphaned clusters; it reports the rest but doesn't fix it | ✅ `fsck --fix`, asking before every repair |
| Automatic mode | ❔ | ❔ | ✅ `-a` (and `-y`, `-n`) | ❌ (`--fix` is all or nothing) | ✅ `--auto` (only what loses nothing); `--yes`; `--no` |
| Broken chains, sizes, shared clusters | 🟡 detects and rejects them; does not repair | ❔ | ✅ (in general) | ❌ (detects them, doesn't repair) | ✅ cut, set the size, own copy, empty |
| Clusters that belong to nobody | ❔ | ❔ | 🟡 `unrm.fatx` recovers lost chains from the FAT (`--nofat` turns it off); FATX's `TODO` says `fsck` doesn't yet scan every block for lost entries | 🟡 frees them (loses them) | ✅ moved to `lost_found` as `FILE000`...; freeing them is a separate option and never automatic |
| Unreadable folder (entries with an impossible name) | ❔ | ❔ | ❔ | ❌ (only reports that it can't read it) | ✅ mark the entries as deleted |
| Unreadable folder that can't be saved | ❔ | ❔ | ❔ | ❌ | ✅ take it out of the tree, keeping its clusters and a note in `lost_found/README.txt` |
| Folder with more than 4096 entries | its wiki puts the cap at 4096 | ✅ supports more than 4096 when the cluster size allows (beta 20) | ❔ | ❌ | ✅ end it after the 4096 the console reads |
| Turn off the FAT check | ❔ | ❔ | ✅ `-f` | ❌ | ✅ `--no-fat` (`-f`), to look only |
| Repair tests with random damage | ❔ | ❔ | ❔ | ❌ | ✅ up to 20,000 damaged volumes per test |

### Recover deleted files

|  | Velocity-Next | FATXplorer | FATX | Original | This version |
|---|---|---|---|---|---|
| Look for deleted files | ❔ | ✅ *Recovery View* (2.5), free | ✅ `unrm.fatx` | ❌ | ✅ `recover` |
| How it guesses the clusters | ❔ | ❔ | ✅ from the first one, the free ones until the size is reached; the date decides (`--nodate` turns it off) | — | ✅ the same; the date decides only with `--by-date`, and without it neither file takes clusters from the other |
| Says how sure it is of each one | ❔ | 🟡 checks on request whether an item was overwritten | ❔ (the manual doesn't mention levels) | — | ✅ `intact`, `scattered`, `contested`, `lost` |
| Recover to a folder on the PC | ❔ | ✅ | ✅ `--local` (doesn't write to the drive) | — | ✅ `--extract`, with a report of what each file is worth |
| **Restore in place inside the volume** | ❔ | ❔ | ✅ (default in `unrm`) | — | ✅ `--restore` (intact only; `--uncertain` for the rest) |
| Include loose cluster chains | ❔ | ❔ | ✅ (`--nolost` turns it off) | — | ✅ (`--no-leaked-chains` keeps them apart; `--leaked-as-free` is like `--nolost`) |
| Doesn't write while searching and extracting | ❔ | ❔ | only with `-l` or `-t` | — | ✅ (only `--restore` or *Put back* write) |
| Recovery from a window | ❔ | ✅ (2.5; not in the 3.0 beta yet) | ❌ (has no window) | ❌ | ✅ *Recover...*: tick, filter, copy or put back |
| Loops on folders that point at themselves | ❔ | ❔ | ❔ | — | ✅ fixed (it used to) |

### Trying changes before writing them

|  | Velocity-Next | FATXplorer | FATX | Original | This version |
|---|---|---|---|---|---|
| Separate changes file (`--diff`) | ❔ | ❔ (not documented) | ✅ in all its programs (the drive isn't touched) | ❌ | ✅ in every command |
| See what would change | ❔ | ❔ | ❔ (I found no program that reviews it) | ❌ | ✅ `diff list` (added, changed, removed) |
| Apply it to the drive | ❔ | ❔ | ❔ (I found no program that applies it) | ❌ | ✅ `diff apply`, after a verified copy of the whole drive; can be resumed if cut off |
| Discard it | ❔ | ❔ | ❔ | ❌ | ✅ `diff discard` |
| Works for the same drive through another port or adapter (512/4096) | ❔ | ❔ | ❔ | ❌ | ✅ |
| Undo what was applied | ❔ | ❔ | ❔ | ❌ | ✅ `diff undo`: only the written blocks, from the earlier backup |

### Safety

|  | Velocity-Next | FATXplorer | FATX | Original | This version |
|---|---|---|---|---|---|
| Refuses to write to the system disk or to disks with mounted volumes | ❔ | 🟡 skips OS disks in detection and formatting | ❔ | ✅ (`--allow-pc-disk` skips it) | ✅ the same |
| You have to type the disk name to erase | ❔ | ❔ | ❔ (it asks first; `-y`, `-n` and `-a` answer for you) | ✅ | ✅ |
| Refuses to write to a volume with structural errors | ❔ | ❔ | ❔ | ❌ | ✅ (copying data out is still allowed) |
| Output for scripts (JSON) | ❔ | ❔ | ❔ (the manuals don't mention it) | ❌ | ✅ `--json` in `list`, `info`, `fsck` and `diff list` |
| Exit codes | — | — | a sum of conditions (0, 8, 16, and FUSE's) | 0, 1, 2 and 130 | 0, 1, 2 and 130 |

### Code and test quality

|  | Velocity-Next | FATXplorer | FATX | Original | This version |
|---|---|---|---|---|---|
| Tests | 🟡 smoke test and corrupt-chain generator | ❔ (closed source) | ✅ 581 cases (googletest, 9 files in `tests/`) and integration scripts | ✅ 225 (core 158, CLI 27, platform 22, GUI 14, mount 4) | ✅ 599 (core 367, CLI 112, mount 34, platform 34, GUI 52) |
| Memory and concurrency analysis | ✅ ASan/UBSan in CI | ❔ | ✅ coverage, dead code, sanitizers, memcheck, helgrind, drd | n.a. (Rust) | n.a. (Rust) |
| `unsafe` code | n.a. (C++) | ❔ | n.a. (C++) | 25 blocks, also on Linux and macOS; no `forbid`/`deny(unsafe_code)` | 10 blocks, all Windows-only and isolated; the compiler forbids it in the rest of the crates (`forbid`/`deny(unsafe_code)`) |
| Fuzzing | ✅ LZX and XEX | ❔ | ❔ | ❌ | ✅ `cargo-fuzz`: scanner, volume (with repair), changes-file reader and settings reader; found and fixed a real loop |
| Simulated failing drive / power cut | ❔ | ❔ | ❔ | ❌ | ✅ |
| Simulated 4096-byte sectors | ❔ | ❔ | ❔ | ❌ | ✅ |
| Test coverage measured | ❔ | ❔ | ✅ (`generate_coverage.py`) | ❌ | ✅ (`scripts/coverage.sh` and the `coverage.yml` workflow) |
| Tested on real hardware | ✅ a 250 GB console drive | ✅ widely used on real hardware; release notes fix specific drives and adapters | ❔ | the author claims it, in part (see its README) | the author claims it, in part; **this review tested nothing on hardware** |

## 5. What others do and this version doesn't yet

Honest gaps, so nobody assumes this version covers everything.

### Velocity-Next

It understands the console's files (STFS, GPD, SVOD, XEX, ISO), shows games by name and rejoins orphaned saves with
their profile. What is worth taking is in section 2.

### FATXplorer (according to its public information)

1. **Full original Xbox support:** stock, XDK and partition-table drives, memory units, formatting (Cerbios and Titan
   included), drive locking and unlocking, and restoring the partition table.
2. **XL formats up to 16 TB**, which need a modified console. Here a 360 hard drive is seen up to 2 TiB at most.
3. **Content view** (2.5): reads packages (name, thumbnail, gamertag), puts each in its folder and cleans caches and empty
   folders.
4. **Drive health:** SMART data and a failing-drive warning.
5. **XDON:** network access to a drive that stays inside the console.
6. **HDD Maker and SSD Maker:** change the firmware of certain WD drives and SSDs so an unmodified console accepts them.
7. **Security sector:** archive, add, wipe or ignore it. Here it is only read (and `restore --keep-header` keeps it).
8. **Preloading content while formatting**, from a zip or a folder.
9. **Low-level tools** (2.5): sectors, clusters, backup of the FAT or boot sector, and fragmentation analysis (paid).

The other way round, its public material does not document Linux or macOS, a command line, a try-out mode with review,
checksummed backups, resumable images of a failing drive or FAT repair.

### FATX

1. **A summed exit code** (8 operational, 16 usage), which lets a script tell causes apart.
2. **Single thread (`-s`) and FUSE debugging (`-d`)** when mounting.
3. **Memory-quality review** (valgrind, helgrind, drd, sanitizers). In Rust most of it doesn't apply: this version has 10
   `unsafe` blocks, all Windows-only and in isolated modules that haven't gone through sanitizers.

## 6. What this version adds

Checked in the original's code and in FATX's manuals and code. In parentheses, who else has it. “The other two” are FATX
and the original. Velocity-Next and FATXplorer are left out of this list because their code was not reviewed (see section
5).


- **Opening USB sticks, memory units and devkit drives** (FATX too; the original doesn't open them).
- **Trying changes** with review (`diff list`), application behind a verified and resumable copy (`diff apply`) and
  discarding (`diff discard`), with a drive identity that doesn't depend on the port or adapter (FATX has `--diff`, but I
  found nothing to review or apply the file; the original has none of this).
- **Repair with rescue**: mark impossible entries, end folders of more than 4096 entries, take an unreadable folder out
  keeping everything it held in `lost_found` and leave a note; with random-damage tests (FATX also repairs, but its manual
  doesn't say what; the original's `fsck --fix` only frees orphaned clusters).
- **Recovering deleted files with confidence levels** and a per-file report, never writing to the drive (FATX recovers,
  without levels; the original doesn't recover).
- **Recovering from a window**, restoring only what you tick, rehearsed first in try-out mode if you like (neither of the
  other two).
- **`rescue`**, a resumable `ddrescue`-style image, and **`diff undo`** to take back what was applied (neither of the other two).
- **Backups that tolerate a failing drive**, marked incomplete, and a restore that refuses to clone an incomplete copy
  unless you accept it (neither of the other two).
- **`get` that tolerates unreadable sectors**, asking for each sector once (neither of the other two).
- **`put --verify`**, which reads back and compares every file with its SHA-256 and checks the volume from scratch
  (neither of the other two).
- **Refusing to write to a volume with structural errors**, while still letting you copy data out (the original doesn't;
  in FATX I didn't verify).
- **Everything tested with 4096-byte sectors** (simulated drive) and between 512 and 4096 adapters (neither of the other
  two).
- **Background mounting, with owner, permissions and FUSE options** (FATX too; the original doesn't).
- **Changing the label of an already formatted volume** with `label` (FATX too; the original only sets it when
  formatting).
- **A file explorer in the window**, which copies, deletes, makes folders, renames and moves without mounting, and
  **repair from the window** (neither of the other two).
- **A polkit helper**: the window does not run as root (neither of the other two).
- **A build guide, a window guide and a command-line guide** in Spanish and English, and a physical-drive test plan
  (neither of the other two).
- **Fuzzing, continuous integration and coverage measurement** (neither of the other two; FATX has coverage and analysis
  scripts, but no CI configuration in the package).

## 7. Features not yet implemented, by project

### Velocity-Next: what its wiki leaves pending

The [coverage matrix](https://github.com/Mordaur/Velocity-Next/wiki/Coverage) leaves open XEX delta compression, SVOD hash verification on each read, 2352-byte ISO
dumps, the retail LIVE signature and reading the SFCX caches. Its chain reader also does not yet treat a free cluster in
the middle as damage; this version does.

### FATXplorer: what its author shows as pending

It publishes no task list. What it does say: the 3.0 beta does not have the *Toolkit*, *Content* or *Recovery* views yet
(it points to 2.5 for those), and “defragment entire device” appears as a placeholder.

### FATX: its own `TODO`

| `TODO` item | does the original have it? | does this version have it? |
|---|---|---|
| Scan every block in `fsck` to find lost entries | ❌ | ❌ (moves clusters that belong to nobody to `lost_found`, but doesn't look for loose directory entries across the whole drive) |
| Parallelize the startup scan | ❌ | ❌ (the walks are sequential) |
| Operations by transactions | ❌ | 🟡 `diff apply` can be resumed and there are power-cut tests, but the volume's normal write path has no barriers between data, FAT and entries (pending) |
| `defrag.fatx` (defragment) | ❌ | ❌ |
| `resize.fatx` (resize a partition) | ❌ | ❌ |

### This version: what is left of its work list

| item | status |
|---|---|
| A privileged helper (polkit/`pkexec`) for the window | done (December 26), not tried with a real polkit agent |
| Volume write ordering with barriers, and 4096-byte blocks | pending |
| In the window: `fsck --fix`, new folders, move, rename and copying that tolerates unreadable sectors | done (December 26) |
| Possible [xdvdfs](https://github.com/antangelo/xdvdfs) integration for original Xbox and Xbox 360 game discs | to be studied (added December 24; see below) |
| Open the caches (`syscache`, `gamecache`) of a 360 hard drive read-only when they hold FATX | done (December 27), tried with images only |
| 4-byte entries on a USB data partition, strict end of chain, logo and signature | in the code since December 27; tests pass with images (December 28), not tried on hardware |

#### Possible xdvdfs integration

xdvdfs is a Rust project under the MIT licence (compatible with this fork's GPL-3.0) offering a library (`xdvdfs-core`)
and a command-line tool for XDVDFS/XISO images: list, extract, checksum and pack. Since version 0.8.2 it also knows the
XGD2 and XGD3 offsets of Xbox 360 images.

XDVDFS is the file system of **optical game discs**, not of hard drives (FATX/XTAF). The integration would be an addition:
it does not change how hard drives are read. Ideas, from smallest to largest:

1. Open an ISO/XISO image as a read-only source, to list and extract (`ls`, `get`).
2. Copy the content of an image straight to a FATX drive, without extracting it to the PC first, with `--verify`.
3. Show the image in the window, as backups are shown today.
4. Make an XISO from a folder on a drive.

The Velocity-Next wiki adds two useful rules for reading those images: a `0xFFFFFFFF` in a folder pads the rest of the
sector (it does not end the folder), and the console looks names up without regard to case.

Before starting: its author warns that the API is not stable (0.x versions), so the version has to be pinned; the
examples use an async API and it has to be seen how that fits this code, which doesn't use one; and the names and sizes
in an image must pass the same checks as a `put` (42 characters, valid characters, under 4 GiB).

#### Cache partitions of a 360 hard drive

Since December 27, `syscache` (`0x80000`) and `gamecache` (`0x80080000`) are opened **read-only** when they begin with `XTAF`;
without the signature they stay caches (SFCX according to free60). They are never picked on their own, `mount all` leaves them
out, and neither `format` nor any command that writes touches them.

The volume is taken to be **2 GiB**, which is what the kernel gives `Cache0` and `Cache1` according to
[BadStorage](https://github.com/Angelpro09xd/BadStorage/wiki/Kernel-Internals) (the `gamecache` region is 2.2 GB, but the rest
isn't part of `Cache1`). `fatx` uses `0xA0E30000` for `gamecache`, so for that cache this length is tried too and the one with
something in its root directory is taken. The length matters because it decides where the data starts.

The FAT is not checked before opening: [Velocity-Next](https://github.com/Mordaur/Velocity-Next/wiki/FATX) saw a modified drive
with the signature and an unreadable FAT, so run `fsck` on a cache before trusting what it shows. To be confirmed on a real
drive: that the volumes start at the beginning of each partition, and how long they are. BadStorage also notes a `Cache1` with
the signature that didn't mount for them, and we don't know why.

### The original: what it has and what it doesn't

Now checked in its code (before this review only its README was known):

- **Has:** `list`, `info`, `fsck` (with `--fix`, which frees orphaned clusters), `ls`, `get`, `put`, `mkdir`, `rm`, `mv`,
  `format` (with `--label`, `--cluster-size`, `--content-size`), `new-image`, `backup`, `restore` and `mount` (with `--rw`,
  `--letter`, `--folder`, `--hold`, `all`).
- **Doesn't have:** USB sticks, memory units or devkit drives; `--offset` and `--size`; a `label` command; `--uid`,
  `--gid`, `--mask`, `-o` or `--background` when mounting; `--cutname`; the changes file (`--diff`); `recover`; backups or
  `get` that tolerate read errors; repairs beyond freeing clusters; fuzzing or continuous integration.

## 8. On-disk format differences

What each source says or does, in order of priority. **No column was checked against a real drive of our own.**

| point | Velocity-Next | free60 | FATXplorer | FATX 1.20 | this version |
|---|---|---|---|---|---|
| Month and day of a date | matches the kernel's codec (year from 1980) | "same format as FAT" (month 1–12, day 1–31) | ❔ | stores month−1 and day−1 | as FAT |
| Seconds of a time | 2-second units | "bits 4–0 the seconds", in FAT format (in FAT, units of 2 s; the wiki doesn't spell it out) | ❔ | 0–31 as is, not multiplied | units of 2 s, as FAT |
| Which field is which | `0x34` creation, last write and last access, in that order | `0x34` creation, `0x38` last write, `0x3C` last access | ❔ (beta 3 fixed timestamps off by a few hours) | `0x34` creation, **`0x38` access, `0x3C` write** | as free60 |
| Smallest cluster size | ❔ | the console rejects the volume if the cluster is under 4 KiB (4 KiB to 64 KiB) | accepts any power-of-two sectors per cluster when loading (beta 20) | its `mkfs` picks clusters of 512 B to 2 KiB on small partitions | formatting: 4 KiB to 64 KiB; opening: powers of two from 512 B to 64 KiB |
| System cache of a memory unit | ❔ | SFCX | ❔ (detects units lacking that partition) | treats it as FATX | SFCX unless it has the `XTAF` signature (not tried on a real unit) |
| 16-bit or 32-bit FAT | 4 bytes if `clusterCount + 1 >= 0xFFF0` and **always on a USB data partition** | 16-bit if `L/spc + 1 < 0xFFF0` | ❔ | 16-bit if `L/spc < 0xFFF0` (no `+1`) | as free60; on a USB `content`, 32 bits unless the table shows 16 † |
| FAT size and where the data starts | the FAT starts at `partition + 0x1000` | `round_up(max_clusters × entry, 0x1000)` | ❔ | gives the same result | as free60 |
| Characters allowed in a name | everything printable but thirteen (see below) | letters, digits and `$ . _` and space observed on real drives | ❔ | letters, digits, space, `!#$%&'()-.@[]^_{}~` and the backtick | the same set as FATX; matches the 360 kernel for ASCII (see below) |
| Limits: 42-character name, 240-character path, 4096 entries per folder, under 4 GiB per file | 42 for names and 4096 entries | ✅ | allows folders over 4096 if the cluster size permits; the rest ❔ | only the 42-character one, as far as I saw | ✅ all four |
| Security sector (`0x2000`): serial, firmware, model and sectors | serial, firmware, model, Microsoft logo hash and RSA signature | serial `0x0`, firmware `0x14`, model `0x1C`, hash `0x44`, sectors `0x58`, signature `0x5C`, logo `0x200` | reads and manages the sector; does not publish which fields it uses | doesn't read it | reads the hash, signature and logo too (`info`) † |
| `Data0000` header on a USB stick (ID `0x228`, certificate `0x23C`, size `0x240`, speeds `0x248`/`0x24A`) | ❔ | ✅ describes all of them | 🟡 *Configuration Data Tools* (2.5): ID, performance rating and console or factory formatting | ❔ I didn't check | size, ID, certificate and speeds (`info`) |
| Caches on a hard drive (`syscache`, `gamecache`) | SFCX as shipped; a modified drive can show `XTAF` with a nonsensical FAT | SFCX | explores them when they are FATX | ❔ | opens them read-only when they have `XTAF` (not tried on a real drive) |
| Offsets on a USB stick and header of a devkit drive | ❔ | documents them | ❔ | where this version's were taken from | match free60 |

What to take from this:

1. **Dates:** Velocity-Next (with the kernel) and free60 agree on 2-second units and on the order creation, write, access.
   FATX does otherwise on both points; it should not be copied.
2. **FAT width on USB:** it is the only rule in this table that changes where the data starts; it still has to be seen on a
   real stick (section 1).
3. **Cluster size:** this version already avoids the clusters the console rejects; don't copy `mkfs.fatx`'s choice on small
   partitions.
4. **Memory units:** their system cache is now treated as SFCX unless it has the `XTAF` signature. `format --all` only uses
   the layout of a hard drive and refuses a memory unit, so it does not write there. It still needs trying on a real unit.
5. **Folders with more than 4096 entries:** FATXplorer says it allows them when the cluster size permits. Here such a
   folder can't be read, and `fsck --fix --yes` would agree to cut it after entry 4096. On a drive written with FATXplorer,
   run `fsck` without `--fix` first.

### Characters allowed in a name: the value for a 360 hard drive

1 to 42 characters from this list, and the name is not `.` or `..`:

```
Allowed:    A-Z  a-z  0-9  space  ! # $ % & ' ( ) - . @ [ ] ^ _ ` { } ~
Forbidden:  " * + , / : ; < = > ? \ |   and control characters (0x00-0x1F)
```

**This is what the program already enforces when writing** (`fatx/name.rs`), so it needs no change. What it rests on, from
most to least weight for a 360:

1. [Velocity-Next](https://github.com/Mordaur/Velocity-Next/wiki/FATX) took it from the 360 kernel, which keeps a bitmap of forbidden characters.
2. free60 only records the characters seen on drives, which are fewer.
3. In support, [aerosoul94](https://aerosoul94.github.io/blog/2020/02/25/fatx-reading-and-recovery.html), author of
   FATXTools, gives the same forbidden ones and also accepts bytes 127 to 255.
4. A [probe of the original Xbox kernel](https://github.com/jmherren726/xiso-cartographer/pull/24) rejects the same thirteen
   and 40 high bytes. It is not a 360.

**What isn't clear is bytes `0x7F` to `0xFF`** on a 360. The careful choice is not to write them, as now, and not to treat
them as damage when reading. Today they are listed and `fsck` only warns, but `recover` discards deleted entries whose name
has any character outside the list, so such a file would not show up. A real drive can settle it: if `fsck` warns about a
name the console wrote itself, that character is valid.

## 9. Other proposals

These are **proposals**, not commitments or decisions, and they complete the list in section 2. They say when another
tool already covers them. None has been started.

| proposal | what it would be for | effort and risk |
|---|---|---|
| **Resize and clone to a bigger drive** (the `resize.fatx` of FATX's `TODO`, seen as "move my drive to a bigger one") | the most requested use of console drives: switching to a bigger one without losing anything | high; the most delicate, the FAT and the clusters have to move. It would lean on the trial mode and the verified copy |
| **Safe write ordering** (barriers between data, FAT and entries) and an **operations log** | a power cut leaves orphaned clusters, not damaged folders; being able to tell what was done | high; touches the write core |
| **Lost-entry scanner** (the item from FATX's `TODO`) | recover names and structure when a folder was lost, without depending on a healthy tree | medium-high |
| **Compare two drives or images** and **sync only what changed** | check that a copy is identical, or update one drive from another without copying everything | medium |
| **Hash manifests of a tree** (create and verify a SHA-256 list of a folder on the drive) | detect silent corruption of games and saves over time | low-medium |
| **Recognize the content** (game name from its Title ID, STFS packages: title, type, size, thumbnail) | people see "Halo 3", not `4D5307E6`; pick what to copy or delete (Velocity-Next and FATXplorer 2.5 have it) | medium; the package format has to be read, with no third-party code |
| **Drive health** (reading SMART and warning before working on a failing drive) | decide to make the tolerant copy before it's too late (FATXplorer has it) | low-medium; depends on the system and the adapter |
| **System packages and installers** (publishing to AUR, `.deb`, a Windows installer and signed binaries; there is already an Arch `PKGBUILD`, an AppImage, Release archives and SHA-256 sums) | no need to build to use it | low, but constant |
| **Interface translation** (the window is English only) | reach more people | low-medium |
| **Parallel scanning** (the item from FATX's `TODO`) | large drives with many folders | medium |
| **Defragmenting** (the `defrag.fatx` of the `TODO`) | better read times on heavily used drives | high; little benefit on modern drives |

## 10. What to use for each thing

| if you want to... | use |
|---|---|
| copy games to a drive and make sure they arrived | this version (`put --verify`) or the original |
| work with a USB stick, a memory unit or a devkit drive | this version or FATX (the original doesn't open them) |
| try a change before writing it to the real drive | this version (`--diff`, `diff list`, `diff apply`) |
| get your data off a failing drive | this version (`rescue`, `backup --tolerate-read-errors`, `get --tolerate-read-errors`) |
| repair a damaged volume | this version (`fsck --fix` or *Repair...*) or FATX (`fsck.fatx`); on a real drive, copy first |
| recover a file you deleted | this version (`recover --extract` or `--restore`, or the window, with confidence levels), FATX (`unrm.fatx`; to see them in the file explorer, `fusefatx -r` or this version's `mount --deleted`) or the FATXplorer 2.5 *Recovery View* |
| mount on Linux from the command line and nothing more | FATX (`fusefatx`) or this version (`mount`) |
| a window on Windows | this version, the original, Velocity-Next or FATXplorer |
| work with a complete original Xbox drive | FATXplorer (3.0 beta) |
| prepare a drive or SSD for an unmodified console | FATXplorer (*HDD Maker*, *SSD Maker*); this version doesn't touch firmware |
| see games and saves by name | Velocity-Next or FATXplorer 2.5 |
| open or edit saves, DLC and profiles | Velocity-Next |
| format or create an image to practise on | this version, the original, FATX or FATXplorer |

Anything that changes a real drive: back up first, and better rehearse it with `--diff` or an image. In these reviews, this
version was not tested on any real drive.

## 11. Sources and links

In the same order of priority. The web links were consulted between December 24 and 27, 2026. The sources the code was
written from are in the "Sources" section of the [README](../README.md#sources).

### 1. Velocity-Next

- [Project](https://github.com/Mordaur/Velocity-Next), [releases](https://github.com/Mordaur/Velocity-Next/releases) and [wiki](https://github.com/Mordaur/Velocity-Next/wiki).
- Wiki pages: [coverage matrix](https://github.com/Mordaur/Velocity-Next/wiki/Coverage), [ground truth sources](https://github.com/Mordaur/Velocity-Next/wiki/Ground-Truth-Sources), [FATX / XTAF](https://github.com/Mordaur/Velocity-Next/wiki/FATX), [STFS](https://github.com/Mordaur/Velocity-Next/wiki/STFS), [SVOD / GOD](https://github.com/Mordaur/Velocity-Next/wiki/SVOD), [XEX](https://github.com/Mordaur/Velocity-Next/wiki/XEX), [ISO / GDFX](https://github.com/Mordaur/Velocity-Next/wiki/ISO), [crypto](https://github.com/Mordaur/Velocity-Next/wiki/Crypto), [content and profiles](https://github.com/Mordaur/Velocity-Next/wiki/Content-and-Profiles), [device access](https://github.com/Mordaur/Velocity-Next/wiki/Device-Access), [hardening and audit](https://github.com/Mordaur/Velocity-Next/wiki/Hardening-and-Audit).

### 2. free60

- [FATX](https://free60.org/System-Software/Systems/FATX): file system structure, limits and offsets.

### 3. FATXplorer (Eaton Works)

- [Information](https://fatxplorer.eaton-works.com/information/), [3.0 beta](https://fatxplorer.eaton-works.com/3-0-beta/), [downloads](https://fatxplorer.eaton-works.com/download/) and
  [purchase and licences](https://fatxplorer.eaton-works.com/purchase/).
- [Release history](https://api.eaton-works.com/appreleasehistory/fatxplorer?mode=web&channel=beta) and the [beta 20](https://fatxplorer.eaton-works.com/2022/04/06/fatxplorer-3-0-beta-20-16-tb-xbox-360-usb-support-increased-usb-performance-titan-support/) and [beta 35](https://fatxplorer.eaton-works.com/2025/09/04/fatxplorer-3-0-beta-35-xbox-360-ssd-maker/) announcements.

### 4. FATX

- [SourceForge project](https://sourceforge.net/p/fatx/code/), version 1.20.

### 5. Original freeXplorer-rs

- [Repository](https://github.com/AlvaroEPena/freeXplorer-rs).

### In support and for integrations

- [BadStorage, kernel internals](https://github.com/Angelpro09xd/BadStorage/wiki/Kernel-Internals): size of the cache volumes.
- [aerosoul94, reading and recovering FATX](https://aerosoul94.github.io/blog/2020/02/25/fatx-reading-and-recovery.html) and
  [FATXTools](https://github.com/aerosoul94/FATXTools): valid characters.
- [xiso-cartographer](https://github.com/jmherren726/xiso-cartographer/pull/24): names on the original Xbox.
- [xdvdfs](https://github.com/antangelo/xdvdfs) and its [releases](https://github.com/antangelo/xdvdfs/releases):
  XDVDFS/XISO images.
