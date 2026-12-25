# Comparison: FATX · FATXplorer · original freeXplorer-rs · this version

**English** · [Español](es/COMPARATIVA.md)

Four tools for working with Xbox 360 (FATX/XTAF) drives from a PC, side by side: what each one does, how it does it, what
it is missing, and what none of them has. Reviewed on December 21, 2026 against the code of FATX, the original and this
version, and against the FATX page of the free60 wiki. Updated on December 24, 2026: FATXplorer was added from its public
information, this version was checked against its code again and free60 was consulted again. On the 25th the characters
allowed in a name were reviewed, the cache partitions were noted and 1.0.0-rc.3 was brought in. The FATX and original
columns are those of the December 21 review.

- **FATX** is Christophe Duverger's SourceForge project, version 1.20 (November 4, 2026).
- **FATXplorer** is Eaton Works' paid, closed-source application. It ships as 2.5 and as a 3.0 beta (the one its author
  recommends). The latest release at the time of writing is 3.0.0.27459 (beta 37 hotfix 3, November 16, 2026).
- **Original freeXplorer-rs** is the GitHub repository `AlvaroEPena/freeXplorer-rs`, version 1.0.0.
- **This version** is this fork, version 1.0.0-rc.3, with everything completed so far (see
  [CHANGES_REVIEW.md](../CHANGES_REVIEW.md)).

## How to read this, and where the information comes from

| symbol | meaning |
|---|---|
| ✅ | available |
| 🟡 | partly available or has limitations explained in the cell |
| ❌ | not available |
| ❔ | **I could not verify it**: neither the documentation nor the code settles it. This does not mean it is absent |
| — | does not apply |

- **FATX:** I read its `README`, `TODO`, `BUGS`, `ChangeLog`, the manual pages for its six commands (`fatx`, `fusefatx`,
  `mkfs.fatx`, `fsck.fatx`, `label.fatx`, `unrm.fatx`) **and its source code** (`src/` and `tests/`). **I did not build or
  run it** (it needs C++26, FUSE 3 and Boost), so its column is what its manuals and code show, not something I saw work.
- **FATXplorer:** **I did not install or run it, and there is no code to read.** Its column comes only from what its
  author publishes: [information](https://fatxplorer.eaton-works.com/information/) (mostly describes the 2.x series),
  [3.0 beta](https://fatxplorer.eaton-works.com/3-0-beta/), [downloads](https://fatxplorer.eaton-works.com/download/),
  [release history](https://api.eaton-works.com/appreleasehistory/fatxplorer?mode=web&channel=beta) and announcements.
  There ✅ means “the author says so”, not “verified”.
- **Original:** I read its complete source code, built it and ran its 225 tests (all pass) on Linux x86_64 with Rust
  1.100.1. Every ❌ in its column was checked in the code: the command, option or module does not exist.
- **This version:** built with `--locked`; `cargo fmt --check` and `cargo clippy -D warnings` give no warnings; its 570
  tests pass (figures from this candidate's review). While updating the documentation the code was only read, not built
  or run; its non-Windows `#[test]` attributes add up to 570. Every ✅ is backed by tests or by the code. **No physical drive
  was tested**; statements about hardware testing (README) are quoted as the author's own.
- **free60:** the [FATX](https://free60.org/System-Software/Systems/FATX) page of the wiki. It is a community wiki, not
  an official specification, and it marks several fields with `?` itself. I use it to cross-check the three programs in
  section 6, not as final truth.

All the links are gathered in [section 9](#9-sources-and-links).

## One sentence for each project

- **FATX** is a Linux command-line tool: mount with FUSE, format, label, check and repair, and recover deleted files, with
  strong code-quality work (581 test cases, sanitizers, valgrind). It has no window, no backups, and no documented support
  for Windows or macOS.
- **FATXplorer** is the broadest in console features: Xbox 360 and original Xbox, mounting on Windows, formatting,
  preparing drives and SSDs for unmodified consoles, recovery and content management (the last two in 2.5). It is paid,
  closed and Windows-only.
- **Original freeXplorer-rs** is the cross-platform alternative with a window: open hard drives and images, copy files,
  mount, format, back up and restore, and check a volume, on Windows and Linux, with no installer. It does not open USB
  sticks, memory units or devkit drives, and its repair is limited to freeing orphaned clusters.
- **This version** builds on the original and adds FATX's strengths (repair, deleted-file recovery,
  trying changes before writing them, opening USB sticks and memory units) plus new safeguards, and records what is still
  missing.

## 1. Identity

|  | FATX 1.20 | FATXplorer (3.0 beta / 2.5) | original freeXplorer-rs 1.0.0 | This version 1.0.0-rc.3 |
|---|---|---|---|---|
| Author / origin | Christophe Duverger (SourceForge) | Eaton Works | AlvaroEPena (GitHub) | based on the original (AlvaroEPena) |
| Language | C++ (C++26, CMake 3.30) | .NET (the 3.0 beta uses .NET 10, 2.5 uses .NET Framework); source not published | Rust | Rust (needs 1.95 or newer) |
| License | GPL-3.0 | proprietary, closed source; trial and one-time paid licence (US$25); SSD Maker-only licence US$3 | GPL-3.0 | GPL-3.0 |
| Interface | command line only (5 programs + `fatx`, which groups them) | window only (I found no documented command-line mode) | window (egui) and command line (`freexplorer-rs`) | window and command line |
| Installation | build with CMake; `INSTALL` and manual pages | downloadable app with updater and mounting driver; betas expire (beta 37 hotfix 3 on March 31, 2027) | one executable per program, no installer | the same; with an installation guide per system, a `udev` rule and a `.desktop` file |
| Systems | Linux with FUSE 3; Windows and macOS not documented | Windows only (7 SP1 or newer) | Windows and Linux; macOS written but never run | Windows and Linux; macOS written and included in CI, but not tried by hand on a Mac |
| Mounting | FUSE | its own Windows driver (virtual disks) | WinFsp (Windows), FUSE (Linux), macFUSE (macOS) | same as the original |
| Documentation | `README`, `INSTALL`, 6 manual pages | website, announcements, release history and knowledge base (in English) | only `README.md` | `README`, CLI, window and build guides, 2 manual pages, physical-drive test plan, change log, all in Spanish and English |
| Continuous integration | ❔ (the package has coverage and analysis scripts, but no CI configuration) | ❔ | ❌ (no `.github`) | ✅ 4 workflows: CI (check, Clippy and tests on six platforms), coverage, fuzzing (PRs, weekly and manual) and Release for six targets |

## 2. What each one does, area by area

### What it can open

|  | FATX | FATXplorer | Original | This version |
|---|---|---|---|---|
| Console hard drive | ✅ (`--table hd`, the default) | ✅ retail and XDK | ✅ | ✅ |
| Image of a drive or a partition | ✅ (plain file, `--table file`) | ✅ (*Load Backup*; also creates and formats files) | ✅ | ✅ |
| USB stick a console set up | ✅ (`--table usb`; fixed in 1.17) | ✅ (*Load USB Dir*) | ❌ | ✅ (the `Xbox360` folder with the `Data0000...` files) |
| Memory unit (MU) | ✅ (`--table mu`) | ✅ (360 and original Xbox; 360 units need a separate driver) | ❌ | ✅ (recognized; not tried on a real one) |
| Devkit drive | ✅ (`--table kit`) | ✅ (XDK drives) | ❌ | ✅ (recognized; not tried on a real one) |
| Force offset and size | ✅ (`--offset`, `--size`; the size only with `--offset` or on an image) | ❔ | ❌ (`info` shows the offsets, but they can't be set) | ✅ (`--offset`, `--size`) |
| Partition names | `sc gc se1 se2 xdv x1 x2` | descriptive names in the window; includes XDK partitions such as `Partition3` and `MuEmulation0/1` | `content compat sysext sysext2` and aliases (`syscache` and `gamecache` are listed, but they aren't FATX) | both sets of names (`sc gc se1 se2 xdv x1 x2` and `content compat sysext sysext2 syscache gamecache dashboard`) |
| Security sector (serial and the sectors the console may use) | ❌ (doesn't read it) | ✅ reads it, archives it, adds, wipes or ignores it | ✅ | ✅ |
| Drive with 4096-byte sectors | ❔ (its code uses a fixed 512-byte block) | ✅ documented (uses 4K sectors for reads and writes) | 🟡 (its device layer completes single sectors by reading, changing and writing; no tests with a 4096 drive) | ✅ tested with a simulated drive (format, copy, backup, trial changes, CLI `put` and `get`) |
| Original Xbox drive | ❔ | ✅ (3.0): stock, XDK, partition-table drives (F and G) and memory units | ❔ | 🟡 opens little-endian FATX volumes from a partition image or with `--offset`/`--size`; does not recognize the drive layout (E, C, X, Y, Z, F, G) |

### Files

|  | FATX | FATXplorer | Original | This version |
|---|---|---|---|---|
| File explorer without mounting, in a window | ❌ (has no window) | ✅ *Content* and *Recovery* views (2.5 only) | ❌ | ✅ *Browse...*: copy in and out and delete, with progress, verification and try-out mode |
| List | through the mount | through the mount and the 2.5 views | ✅ `ls`, with `-l` | ✅ `ls`, with `-l` |
| Copy from the drive to the PC | through the mount | through the mount; *Extract* in 2.5 | ✅ `get` | ✅ `get`; skips damaged folders that loop; tolerant mode with a report of unreadable sectors |
| Copy from the PC to the drive | through the mount | through the mount; *Add Content* (2.5) picks the destination folder itself | ✅ `put` | ✅ `put`; `--dry-run`, and `--verify`, which reads back and compares SHA-256 |
| Make a folder, delete, move | through the mount | through the mount | ✅ `mkdir`, `rm -r`, `mv` | ✅ `mkdir`, `rm -r`, `mv` |
| Names longer than 42 characters | ✅ `--cutname` (truncates; can repeat names) | 🟡 reports the invalid name; its notes say you have to rename | ❌ | ✅ `--cutname` (shortens with a code from the full name, so they don't repeat) |
| Symbolic links on the PC | ❌ (doesn't implement FUSE's `symlink` operation) | ❔ | ❔ (the code doesn't treat them apart) | skipped and counted as a failure, never followed |

### Mounting

|  | FATX | FATXplorer | Original | This version |
|---|---|---|---|---|
| Read-only | ✅ `-t` | ✅ (3.0) | ✅ (default) | ✅ (default) |
| Read and write | ✅ | ✅ | ✅ `--rw` | ✅ `--rw` |
| Drive letter (Windows) | — | ✅ | ✅ `--letter` | ✅ `--letter` |
| Mount folder (Linux/macOS) | ✅ | ❌ (Windows only) | ✅ `--folder` | ✅ `--folder` (with checks that it can be used) |
| All partitions at once | ❌ (one per mount) | 🟡 several at once; I found no documented “all” | ✅ `all` | ✅ `all` |
| Owner and permissions | ✅ `--uid --gid --mask` | — | ❌ | ✅ `--uid --gid --mask` |
| FUSE options (`-o`) | ✅ | — | ❌ | ✅ |
| Background | ✅ (detaches by default; `-f` prevents it) | ❔ | ❌ (stays in the foreground; Enter or Ctrl+C unmounts) | ✅ `--background` with `--log` |
| Unmount only after some time | ❌ | ❔ | ✅ `--hold` | ✅ `--hold` |
| Try changes without writing to the drive | ✅ `--diff` | ❔ (not documented) | ❌ | ✅ `--diff`, and the window has a trial mode |
| **See deleted files inside the mount** | ✅ `fusefatx -r` | ❔ (shows them in its 2.5 *Recovery View*) | ❌ | ❌ (see the gaps, below) |

### Formatting

|  | FATX | FATXplorer | Original | This version |
|---|---|---|---|---|
| Create a file system | ✅ `mkfs.fatx` | ✅ *Formatting Tools* | ✅ `format` | ✅ `format` |
| Choose a partition | ✅ `-p` | ✅ | ✅ `--partitions` | ✅ `--partitions` |
| Whole drive as a console does (all partitions) | 🟡 (one partition at a time) | ✅ Xbox 360 and original Xbox (Cerbios and Titan included) | ✅ `--all` (and `--whole`) | ✅ `--all` (and `--whole`) |
| Only the Xbox 1 compatibility partition | ✅ `-p x1` | ❔ | ✅ `--partitions compat` | ✅ |
| Cluster size | ✅ `-c` (in 512-byte sectors; the default on small partitions can be under 4 KiB, see section 6) | ✅ configurable (fixed at 16 KB on the original Xbox E partition) | ✅ `--cluster-size` | ✅ `--cluster-size` (4 KiB to 64 KiB) |
| Label | ✅ `-l` | ✅ device name (`name.txt`) | ✅ `--label` | ✅ `--label` |
| Limit the size of Content | 🟡 `--size` (only with `--offset` or on an image) | 🟡 partition sizes can be adjusted (documented mostly for original Xbox) | ✅ `--content-size` | ✅ `--content-size` |
| Dry run | ✅ `-t` | ❔ | ✅ `--dry-run` | ✅ `--dry-run` |
| Questions / automatic | `-a`, `-n`, `-y` | graphical wizard | asks you to type `disk N`; `--confirm`, `--yes` | asks you to type `disk N` or `yes`; `--confirm`, `--yes` |
| Empty image to practise on | 🟡 formats an existing plain file (`--table file`); I didn't see a command that creates it | ✅ creates and formats a file (beta 15) | ✅ `new-image` | ✅ `new-image` |

### Volume label

|  | FATX | FATXplorer | Original | This version |
|---|---|---|---|---|
| View | ✅ `label.fatx` | ✅ | ✅ (shown by `info` and the window) | ✅ `label` (and a button in the window) |
| Change after formatting | ✅ `label.fatx -l` | ✅ *Device Information* (2.5) | ❌ (only set when formatting with `--label`) | ✅ `label` |

### Backups

|  | FATX | FATXplorer | Original | This version |
|---|---|---|---|---|
| Full copy to a file | ❌ | ✅ *Device Backup/Restore* (2.5); paid editions also back up boot sector, FAT, data area or partition | ✅ `backup` | ✅ `backup` |
| Checksum and verification | ❌ | ❔ | ✅ `.sha256`, checked on restore | ✅ the same, and reads the copy back after dropping the system cache |
| Doesn't store the empty parts | ❌ | ❔ | ✅ (`--no-sparse` stores them) | ✅ (`--no-sparse` stores them) |
| Restore to another drive | ❌ | ✅ (size requirements not documented) | ✅ `restore`, `--keep-header`; requires the target not to be smaller | ✅ the same |
| Failing drive: carry on and warn | ❌ | 🟡 *Recovery Mode* (3.0) tries to work around damage to load the drive; no incomplete-copy marking documented | ❌ | ✅ `--tolerate-read-errors` in two passes, report of unreadable sectors, copy marked incomplete, a cap on the unreadable |
| Resumable image of a failing drive (map, retries, reverse reading) | ❌ | ❔ (no resumable image documented) | ❌ | ✅ `rescue`, with maps in GNU ddrescue's format |
| Between 512 and 4096 drives | ❌ | ❔ | 🟡 (the code handles single sectors; no tests cover it) | ✅ tested both ways |

### Check and repair

|  | FATX | FATXplorer | Original | This version |
|---|---|---|---|---|
| Check without changing anything | ✅ `fsck.fatx -t` | 🟡 *Problems and Warnings* (2.5) lists problems; no full `fsck` documented | ✅ `fsck` | ✅ `fsck` |
| Repair | ✅ `fsck.fatx` (fixes what it finds; the manual doesn't say what) | ❔ no FAT repair documented (it can restore original Xbox partition tables) | 🟡 `fsck --fix` only frees orphaned clusters; it reports the rest but doesn't fix it | ✅ `fsck --fix`, asking before every repair |
| Automatic mode | ✅ `-a` (and `-y`, `-n`) | ❔ | ❌ (`--fix` is all or nothing) | ✅ `--auto` (only what loses nothing); `--yes`; `--no` |
| Broken chains, sizes, shared clusters | ✅ (in general) | ❔ | ❌ (detects them, doesn't repair) | ✅ cut, set the size, own copy, empty |
| Clusters that belong to nobody | 🟡 `unrm.fatx` recovers lost chains from the FAT (`--nofat` turns it off); FATX's `TODO` says `fsck` doesn't yet scan every block for lost entries | ❔ | 🟡 frees them (loses them) | ✅ moved to `lost_found` as `FILE000`...; freeing them is a separate option and never automatic |
| Unreadable folder (entries with an impossible name) | ❔ | ❔ | ❌ (only reports that it can't read it) | ✅ mark the entries as deleted |
| Unreadable folder that can't be saved | ❔ | ❔ | ❌ | ✅ take it out of the tree, keeping its clusters and a note in `lost_found/README.txt` |
| Folder with more than 4096 entries | ❔ | ✅ supports more than 4096 when the cluster size allows (beta 20) | ❌ | ✅ end it after the 4096 the console reads |
| Turn off the FAT check | ✅ `-f` | ❔ | ❌ | ❌ |
| Repair tests with random damage | ❔ | ❔ | ❌ | ✅ up to 20,000 damaged volumes per test |

### Recover deleted files

|  | FATX | FATXplorer | Original | This version |
|---|---|---|---|---|
| Look for deleted files | ✅ `unrm.fatx` | ✅ *Recovery View* (2.5), free | ❌ | ✅ `recover` |
| How it guesses the clusters | ✅ from the first one, the free ones until the size is reached; the date decides (`--nodate` turns it off) | ❔ | — | ✅ the same, and files are compared with each other without taking clusters from either |
| Says how sure it is of each one | ❔ (the manual doesn't mention levels) | 🟡 checks on request whether an item was overwritten | — | ✅ `intact`, `scattered`, `contested`, `lost` |
| Recover to a folder on the PC | ✅ `--local` (doesn't write to the drive) | ✅ | — | ✅ `--extract`, with a report of what each file is worth |
| **Restore in place inside the volume** | ✅ (default in `unrm`) | ❔ | — | ✅ `--restore` (intact only; `--uncertain` for the rest) |
| Include loose cluster chains | ✅ (`--nolost` turns it off) | ❔ | — | ✅ (`--no-leaked-chains` turns it off) |
| Doesn't write while searching and extracting | only with `-l` or `-t` | ❔ | — | ✅ (only `--restore` or *Put back* write) |
| Recovery from a window | ❌ (has no window) | ✅ (2.5; not in the 3.0 beta yet) | ❌ | ✅ *Recover...*: tick, filter, copy or put back |
| Loops on folders that point at themselves | ❔ | ❔ | — | ✅ fixed (it used to) |

### Trying changes before writing them

|  | FATX | FATXplorer | Original | This version |
|---|---|---|---|---|
| Separate changes file (`--diff`) | ✅ in all its programs (the drive isn't touched) | ❔ (not documented) | ❌ | ✅ in every command |
| See what would change | ❔ (I found no program that reviews it) | ❔ | ❌ | ✅ `diff list` (added, changed, removed) |
| Apply it to the drive | ❔ (I found no program that applies it) | ❔ | ❌ | ✅ `diff apply`, after a verified copy of the whole drive; can be resumed if cut off |
| Discard it | ❔ | ❔ | ❌ | ✅ `diff discard` |
| Works for the same drive through another port or adapter (512/4096) | ❔ | ❔ | ❌ | ✅ |
| Undo what was applied | ❔ | ❔ | ❌ | ✅ `diff undo`: only the written blocks, from the earlier backup |

### Safety

|  | FATX | FATXplorer | Original | This version |
|---|---|---|---|---|
| Refuses to write to the system disk or to disks with mounted volumes | ❔ | 🟡 skips OS disks in detection and formatting | ✅ (`--allow-pc-disk` skips it) | ✅ the same |
| You have to type the disk name to erase | ❔ (it asks first; `-y`, `-n` and `-a` answer for you) | ❔ | ✅ | ✅ |
| Refuses to write to a volume with structural errors | ❔ | ❔ | ❌ | ✅ (copying data out is still allowed) |
| Output for scripts (JSON) | ❔ (the manuals don't mention it) | ❔ | ❌ | ✅ `--json` in `list`, `info`, `fsck` and `diff list` |
| Exit codes | a sum of conditions (0, 8, 16, and FUSE's) | — | 0, 1, 2 and 130 | 0, 1, 2 and 130 |

### Code and test quality

|  | FATX | FATXplorer | Original | This version |
|---|---|---|---|---|
| Tests | ✅ 581 cases (googletest, 9 files in `tests/`) and integration scripts | ❔ (closed source) | ✅ 225 (core 158, CLI 27, platform 22, GUI 14, mount 4) | ✅ 570 (core 355, CLI 106, mount 31, platform 30, GUI 48) |
| Memory and concurrency analysis | ✅ coverage, dead code, sanitizers, memcheck, helgrind, drd | ❔ | n.a. (Rust) | n.a. (Rust) |
| `unsafe` code | n.a. (C++) | ❔ | 25 blocks, also on Linux and macOS; no `forbid`/`deny(unsafe_code)` | 10 blocks, all Windows-only and isolated; the compiler forbids it in the rest of the crates (`forbid`/`deny(unsafe_code)`) |
| Fuzzing | ❔ | ❔ | ❌ | ✅ `cargo-fuzz`: scanner, volume (with repair), changes-file reader and settings reader; found and fixed a real loop |
| Simulated failing drive / power cut | ❔ | ❔ | ❌ | ✅ |
| Simulated 4096-byte sectors | ❔ | ❔ | ❌ | ✅ |
| Test coverage measured | ✅ (`generate_coverage.py`) | ❔ | ❌ | ✅ (`scripts/coverage.sh` and the `coverage.yml` workflow) |
| Tested on real hardware | ❔ | ✅ widely used on real hardware; release notes fix specific drives and adapters | the author claims it, in part (see its README) | the author claims it, in part; **this review tested nothing on hardware** |

## 3. What others do and this version doesn't yet

Honest gaps, so nobody assumes this version covers everything.

### FATX

1. **See deleted files inside the mount** (`fusefatx -r`): deleted files appear in a folder, read-only, and are copied with
   the file explorer. Here `recover` and the window list and extract them, but the mount doesn't show them.
2. **Choose on the command line how recovery works** (`--nodate`: don't prefer by date; `--nofat`: don't recover lost
   chains from the FAT; `--nolost`: don't keep lost chains). Here there is `--no-leaked-chains` but no date control.
3. **Turn off the FAT check** in `fsck` (`-f`), useful when the FAT is what is damaged and you want to see the rest.
4. **Answer `no` to everything at once** (`-n`) when formatting: here there are `--yes` and the typed confirmation, but no
   `-n`.
5. **A summed exit code** (8 operational, 16 usage), which lets a script tell causes apart.
6. **Single thread (`-s`) and FUSE debugging (`-d`)** when mounting.
7. **Memory-quality review** (valgrind, helgrind, drd, sanitizers). In Rust most of it doesn't apply: this version has 10
   `unsafe` blocks, all Windows-only and in isolated modules that haven't gone through sanitizers.

### FATXplorer (according to its public information)

1. **Full original Xbox support:** stock, XDK and partition-table drives, memory units, formatting (Cerbios and Titan
   included), drive locking and unlocking, and restoring the partition table.
2. **XL formats up to 16 TB**, which need a modified console. Here a 360 hard drive is seen up to 2 TiB at most.
3. **360 cache partitions when they are FATX** (it depends on the title that created them). Here `syscache` and
   `gamecache` on a hard drive are assumed not to be FATX and are not checked for an `XTAF` signature (pending, section 5).
4. **Content view** (2.5): reads packages (name, thumbnail, gamertag), puts each in its folder and cleans caches and empty
   folders.
5. **Drive health:** SMART data and a failing-drive warning.
6. **XDON:** network access to a drive that stays inside the console.
7. **HDD Maker and SSD Maker:** change the firmware of certain WD drives and SSDs so an unmodified console accepts them.
8. **Security sector:** archive, add, wipe or ignore it. Here it is only read (and `restore --keep-header` keeps it).
9. **Preloading content while formatting**, from a zip or a folder.
10. **Low-level tools** (2.5): sectors, clusters, backup of the FAT or boot sector, and fragmentation analysis (paid).

The other way round, its public material does not document Linux or macOS, a command line, a try-out mode with review,
checksummed backups, resumable images of a failing drive or FAT repair.

## 4. What this version adds

Checked in the original's code and in FATX's manuals and code. In parentheses, who else has it. “The other two” are FATX
and the original: FATXplorer is left out of this list because its code can't be checked (see section 3; for example, it
also opens USB sticks and recovers from a window).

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
- **A file explorer in the window**, which copies and deletes without mounting (neither of the other two).
- **A build guide, a window guide and a command-line guide** in Spanish and English, and a physical-drive test plan
  (neither of the other two).
- **Fuzzing, continuous integration and coverage measurement** (neither of the other two; FATX has coverage and analysis
  scripts, but no CI configuration in the package).

## 5. Features not yet implemented, by project

### FATX: its own `TODO`

| `TODO` item | does the original have it? | does this version have it? |
|---|---|---|
| Scan every block in `fsck` to find lost entries | ❌ | ❌ (moves clusters that belong to nobody to `lost_found`, but doesn't look for loose directory entries across the whole drive) |
| Parallelize the startup scan | ❌ | ❌ (the walks are sequential) |
| Operations by transactions | ❌ | 🟡 `diff apply` can be resumed and there are power-cut tests, but the volume's normal write path has no barriers between data, FAT and entries (pending) |
| `defrag.fatx` (defragment) | ❌ | ❌ |
| `resize.fatx` (resize a partition) | ❌ | ❌ |

### FATXplorer: what its author shows as pending

It publishes no task list. What it does say: the 3.0 beta does not have the *Toolkit*, *Content* or *Recovery* views yet
(it points to 2.5 for those), and “defragment entire device” appears as a placeholder.

### This version: what is left of its work list

| item | status |
|---|---|
| A privileged helper (polkit/`pkexec`) for the window | pending (the group and the `udev` rule cover the need) |
| Volume write ordering with barriers, and 4096-byte blocks | pending |
| In the window: `fsck --fix`, new folders, move, rename and copying that tolerates unreadable sectors | pending |
| Possible [xdvdfs](https://github.com/antangelo/xdvdfs) integration for original Xbox and Xbox 360 game discs | to be studied (added December 24; see below) |
| Open the caches (`syscache`, `gamecache`) of a 360 hard drive read-only when they hold FATX | pending (added December 25; see below) |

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

Before starting: its author warns that the API is not stable (0.x versions), so the version has to be pinned; the
examples use an async API and it has to be seen how that fits this code, which doesn't use one; and the names and sizes
in an image must pass the same checks as a `put` (42 characters, valid characters, under 4 GiB).

#### Cache partitions of a 360 hard drive

Today `syscache` (from `0x80000`, 2 GiB) and `gamecache` (from `0x80080000` to `0x10C080000`) are marked as SFCX, which is
what free60 calls them, and their signature isn't even read. But they can hold FATX volumes: FATXplorer explores them when
they are formatted that way (it depends on the title that created them), and the [Velocity-Next](https://github.com/Mordaur/Velocity-Next/wiki/FATX) project notes
that a modified drive can have FATX there.

What would be needed:

1. Read the `XTAF` signature and check that the geometry makes sense.
2. If it does, open the volume read-only (`ls`, `get`); if not, show that it isn't FATX.
3. Do not format or write them until it has been tried on a real drive. `format --all` already leaves them alone.

How to look today, without writing anything: `freexplorer-rs info <drive> --find-volumes` reads the whole drive and lists
every signature. An `XTAF` between `0x80000` and `0x10C080000` falls in the caches, although a signature alone does not
guarantee a volume.

To be confirmed on a real drive: whether the volume starts at the beginning of each region or further in, and how long it
is. The size matters, because it decides where the data starts.

### The original: what it has and what it doesn't

Now checked in its code (before this review only its README was known):

- **Has:** `list`, `info`, `fsck` (with `--fix`, which frees orphaned clusters), `ls`, `get`, `put`, `mkdir`, `rm`, `mv`,
  `format` (with `--label`, `--cluster-size`, `--content-size`), `new-image`, `backup`, `restore` and `mount` (with `--rw`,
  `--letter`, `--folder`, `--hold`, `all`).
- **Doesn't have:** USB sticks, memory units or devkit drives; `--offset` and `--size`; a `label` command; `--uid`,
  `--gid`, `--mask`, `-o` or `--background` when mounting; `--cutname`; the changes file (`--diff`); `recover`; backups or
  `get` that tolerate read errors; repairs beyond freeing clusters; fuzzing or continuous integration.

## 6. On-disk format differences: free60, FATX, FATXplorer and this version

What each program writes to the disk is not identical. This table sets side by side what the free60 wiki says, what FATX
1.20's code does, the little that is known about FATXplorer from its release notes and what this version does. **It is
reading code, a wiki and notes: no column was checked against a real drive.**

| point | free60 | FATX 1.20 | FATXplorer | this version |
|---|---|---|---|---|
| Month and day of a date | "same format as FAT" (month 1–12, day 1–31) | stores month−1 and day−1 | ❔ | as FAT |
| Seconds of a time | "bits 4–0 the seconds", in FAT format (in FAT, units of 2 s; the wiki doesn't spell it out) | 0–31 as is, not multiplied | ❔ | units of 2 s, as FAT |
| Which field is which | `0x34` creation, `0x38` last write, `0x3C` last access | `0x34` creation, **`0x38` access, `0x3C` write** | ❔ (beta 3 fixed timestamps off by a few hours) | as free60 |
| Smallest cluster size | the console rejects the volume if the cluster is under 4 KiB (4 KiB to 64 KiB) | its `mkfs` picks clusters of 512 B to 2 KiB on small partitions | accepts any power-of-two sectors per cluster when loading (beta 20) | formatting: 4 KiB to 64 KiB; opening: powers of two from 512 B to 64 KiB |
| System cache of a memory unit | SFCX | treats it as FATX | ❔ (detects units lacking that partition) | treats it as FATX (not tried on a real unit) |
| 16-bit or 32-bit FAT | 16-bit if `L/spc + 1 < 0xFFF0` | 16-bit if `L/spc < 0xFFF0` (no `+1`) | ❔ | as free60 |
| FAT size and where the data starts | `round_up(max_clusters × entry, 0x1000)` | gives the same result | ❔ | as free60 |
| Characters allowed in a name | letters, digits and `$ . _` and space observed on real drives | letters, digits, space, `!#$%&'()-.@[]^_{}~` and the backtick | ❔ | the same set as FATX; matches the 360 kernel for ASCII (see below) |
| Limits: 42-character name, 240-character path, 4096 entries per folder, under 4 GiB per file | ✅ | only the 42-character one, as far as I saw | allows folders over 4096 if the cluster size permits; the rest ❔ | ✅ all four |
| Security sector (`0x2000`): serial, firmware, model and sectors | serial `0x0`, firmware `0x14`, model `0x1C`, sectors `0x58` | doesn't read it | reads and manages the sector; does not publish which fields it uses | reads serial and sectors; not firmware or model |
| `Data0000` header on a USB stick (ID `0x228`, certificate `0x23C`, size `0x240`, speeds `0x248`/`0x24A`) | ✅ describes all of them | ❔ I didn't check | 🟡 *Configuration Data Tools* (2.5): ID, performance rating and console or factory formatting | reads only the size |
| Caches on a hard drive (`syscache`, `gamecache`) | SFCX | ❔ | explores them when they are FATX | assumed not FATX and never opened (pending, section 5) |
| Offsets on a USB stick and header of a devkit drive | documents them | where this version's were taken from | ❔ | match free60 |

What to take from this:

1. **Don't copy FATX's date handling or its `0x38`/`0x3C` field order.** On both points FATX contradicts free60, and this
   version follows free60. FATX on SourceForge may be wrong, or the wiki may be, or the console may do something different
   from both. What settles it is comparing the dates on a USB stick that a real console formatted and filled (`ls -l`
   here against what the console's panel shows).
2. **Cluster size:** this version already avoids the problem; it is one more reason not to copy `mkfs.fatx`'s cluster
   choice on small partitions.
3. **Memory units:** if the system cache is SFCX and not FATX, `format --all` on a memory unit would be writing an `XTAF`
   header where the console expects something else. It needs trying on a real unit, or that partition should be left out
   of formatting.
4. **Folders with more than 4096 entries:** free60 and this version cap them at 4096; FATXplorer says it allows more when
   the cluster size permits. Here such a folder can't be read, and `fsck --fix --yes` would agree to cut it after entry
   4096. On a drive written with FATXplorer, run `fsck` without `--fix` first and don't answer with `--yes`.

### Characters allowed in a name: the value for a 360 hard drive

1 to 42 characters from this list, and the name is not `.` or `..`:

```
Allowed:    A-Z  a-z  0-9  space  ! # $ % & ' ( ) - . @ [ ] ^ _ ` { } ~
Forbidden:  " * + , / : ; < = > ? \ |   and control characters (0x00-0x1F)
```

**This is what the program already enforces when writing** (`fatx/name.rs`), so it needs no change. What it rests on, from
most to least weight for a 360:

1. [Velocity-Next](https://github.com/Mordaur/Velocity-Next/wiki/FATX) got it by reverse engineering a 360 kernel (a devkit one, version 16547), which keeps a
   bitmap of forbidden characters: everything printable is valid except the thirteen above. It is third-party work, not
   Microsoft documentation.
2. [aerosoul94](https://aerosoul94.github.io/blog/2020/02/25/fatx-reading-and-recovery.html), author of FATXTools (recovery of Xbox and 360 drives), gives the same forbidden ones and also
   accepts bytes 127 to 255.
3. A [probe of the original Xbox kernel](https://github.com/jmherren726/xiso-cartographer/pull/24) rejects the same thirteen and 40 specific high bytes. It is not a 360.
4. free60 only records the characters that have been seen on drives, which are fewer.

**What isn't clear is bytes `0x7F` to `0xFF`** on a 360. The careful choice is not to write them, as now, and not to treat
them as damage when reading. Today they are listed and `fsck` only warns, but `recover` discards deleted entries whose name
has any character outside the list, so such a file would not show up. A real drive can settle it: if `fsck` warns about a
name the console wrote itself, that character is valid.

## 7. What the open tools lack, and would be worth having

These are **proposals**, not commitments or decisions already made. Those FATXplorer already covers say so. They are ordered by what I think they give for the
effort; none has been started.

| proposal | what it would be for | effort and risk |
|---|---|---|
| **Resize and clone to a bigger drive** (the `resize.fatx` of FATX's `TODO`, seen as "move my drive to a bigger one") | the most requested use of console drives: switching to a bigger one without losing anything | high; the most delicate, the FAT and the clusters have to move. It would lean on the trial mode and the verified copy |
| **Show deleted files in the mount**, like `fusefatx -r` | see and recover from any file explorer | medium |
| **Safe write ordering** (barriers between data, FAT and entries) and an **operations log** | a power cut leaves orphaned clusters, not damaged folders; being able to tell what was done | high; touches the write core |
| **Lost-entry scanner** (the item from FATX's `TODO`) | recover names and structure when a folder was lost, without depending on a healthy tree | medium-high |
| **Compare two drives or images** and **sync only what changed** | check that a copy is identical, or update one drive from another without copying everything | medium |
| **Hash manifests of a tree** (create and verify a SHA-256 list of a folder on the drive) | detect silent corruption of games and saves over time | low-medium |
| **Show more drive details in `info`**: model and firmware (security sector) and, on a USB stick, the device ID, who configured it (console or Microsoft) and the speeds | identify a drive or an image without opening the console; all read-only (FATXplorer covers part of it) | low; the offsets are on free60 |
| **Recognize the content** (game name from its Title ID, STFS packages: title, type, size, thumbnail) | people see "Halo 3", not `4D5307E6`; pick what to copy or delete (FATXplorer 2.5 has it) | medium; the package format has to be read, with no third-party code |
| **Drive health** (reading SMART and warning before working on a failing drive) | decide to make the tolerant copy before it's too late (FATXplorer has it) | low-medium; depends on the system and the adapter |
| **System packages and installers** (AUR, `.deb`, a Windows installer and signed binaries; this fork already has continuous integration, Release archives for six targets and SHA-256 sums) | no need to build to use it | low, but constant |
| **Interface translation** (the window is English only) | reach more people | low-medium |
| **Parallel scanning** (the item from FATX's `TODO`) | large drives with many folders | medium |
| **Defragmenting** (the `defrag.fatx` of the `TODO`) | better read times on heavily used drives | high; little benefit on modern drives |

## 8. What to use for each thing

| if you want to... | use |
|---|---|
| copy games to a drive and make sure they arrived | this version (`put --verify`) or the original |
| work with a USB stick, a memory unit or a devkit drive | this version or FATX (the original doesn't open them) |
| try a change before writing it to the real drive | this version (`--diff`, `diff list`, `diff apply`) |
| get your data off a failing drive | this version (`rescue`, `backup --tolerate-read-errors`, `get --tolerate-read-errors`) |
| repair a damaged volume | this version (`fsck --fix`) or FATX (`fsck.fatx`); on a real drive, copy first |
| recover a file you deleted | this version (`recover --extract` or `--restore`, or the window, with confidence levels) FATX (`unrm.fatx`; to see them in the file explorer, `fusefatx -r`) or the FATXplorer 2.5 *Recovery View* |
| mount on Linux from the command line and nothing more | FATX (`fusefatx`) or this version (`mount`) |
| a window on Windows | this version, the original or FATXplorer |
| work with a complete original Xbox drive | FATXplorer (3.0 beta) |
| prepare a drive or SSD for an unmodified console | FATXplorer (*HDD Maker*, *SSD Maker*); this version doesn't touch firmware |
| see games and saves by name | FATXplorer 2.5 |
| format or create an image to practise on | any of the four |

Anything that changes a real drive: back up first, and better rehearse it with `--diff` or an image. In these reviews, this
version was not tested on any real drive.

## 9. Sources and links

Only the sources that support something in this document are listed. The web links were consulted on December 24 and 25,
2026. The sources the code was written from are in the "Sources" section of the [README](../README.md#sources).

### Projects compared

- [Original freeXplorer-rs](https://github.com/AlvaroEPena/freeXplorer-rs): the starting point of this fork. Its column is that
  of the December 21 review.
- [FATX](https://sourceforge.net/p/fatx/code/): code and manual pages of version 1.20. Its column is that of the December 21
  review.

### On-disk format, names and caches

- [Free60, FATX](https://free60.org/System-Software/Systems/FATX): file system structure, limits and offsets.
- [Velocity-Next](https://github.com/Mordaur/Velocity-Next), with its [FATX](https://github.com/Mordaur/Velocity-Next/wiki/FATX) and
  [ground truth sources](https://github.com/Mordaur/Velocity-Next/wiki/Ground-Truth-Sources) pages: valid characters according to the 360 kernel, and FATX in the
  caches. Only excerpts of its wiki were consulted.
- [aerosoul94, article on reading and recovering FATX](https://aerosoul94.github.io/blog/2020/02/25/fatx-reading-and-recovery.html), author of
  [FATXTools](https://github.com/aerosoul94/FATXTools): valid characters and high bytes.
- [xiso-cartographer, probe of the original Xbox kernel](https://github.com/jmherren726/xiso-cartographer/pull/24): the
  characters that console rejects.

### FATXplorer

It is closed source, so everything comes from the pages of its author, Eaton Works:

- [Information](https://fatxplorer.eaton-works.com/information/), [3.0 beta](https://fatxplorer.eaton-works.com/3-0-beta/), [downloads](https://fatxplorer.eaton-works.com/download/) and
  [purchase and licences](https://fatxplorer.eaton-works.com/purchase/).
- [Release history](https://api.eaton-works.com/appreleasehistory/fatxplorer?mode=web&channel=beta).
- Announcements of [beta 20](https://fatxplorer.eaton-works.com/2022/04/06/fatxplorer-3-0-beta-20-16-tb-xbox-360-usb-support-increased-usb-performance-titan-support/) and [beta 35](https://fatxplorer.eaton-works.com/2025/09/04/fatxplorer-3-0-beta-35-xbox-360-ssd-maker/).

### Possible integration

- [xdvdfs](https://github.com/antangelo/xdvdfs) and its [releases](https://github.com/antangelo/xdvdfs/releases): XDVDFS/XISO
  images of Xbox and Xbox 360.
