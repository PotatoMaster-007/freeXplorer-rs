# The window

**English** · [Español](es/GUI.md)

`freexplorer-rs-gui` is the same program with buttons. Light or dark mode is the switch at the top right, and the
window remembers it and what is chosen in *Mount options* for the next time. *Allow writing when mounting* is not
remembered: it always starts off. The window and the [command line](CLI.md) are built on the same code, so the two
agree.

![The window in light mode](../screenshots/light.png)

## Starting it

```
freexplorer-rs-gui [backup-file ...] [--no-elevate]
```

Opening a real drive needs administrator rights. On Windows the window asks for them once, when it starts
(`--no-elevate` skips that, for looking at image files only); on Linux and macOS start it with `sudo`, or on Linux give
your user access to the drive with a udev rule (see [BUILDING.md](BUILDING.md#running-without-root-linux)). Any file
named on the command line is opened like one loaded with *Load backup...*. Folders (a USB stick) are not: load them
with *Load USB drive...*.

The settings (dark mode and what is chosen in *Mount options*) are kept in `settings.json` in a folder called
`freeXplorer-rs` in `%APPDATA%` on Windows, `~/Library/Application Support` on macOS, and `$XDG_CONFIG_HOME` (or
`~/.config`) on Linux. Deleting the file puts everything back to the start.

## The layout

- **Left, Drives.** Every disk the computer has, and the backups and USB drives you add. Click one to select it.
- **Right, partitions.** The partitions of the selected drive: name, size, format, offset and status (mounted,
  needs formatting, not FATX...). A mounted partition's row turns green.
- **Bottom,** the progress of what is running, with *Stop* where it can be stopped, and messages.
- **Top right,** the *Dark mode* switch and the **driver** button. Its dot is green and it says *Driver installed* when
  the driver mounting needs (WinFsp, FUSE 3, macFUSE) is there, amber when it says *Installing driver...* or *Restart
  needed*, and red when it says *Install driver*. Click it when it is red to install it (on Linux with apt, dnf, pacman
  or zypper; on macOS it opens the macFUSE download page), or click it otherwise to read the details. Hover over it for
  the same details.

The drives that could hurt you (the one the computer runs from, or any with drive letters or mounted file systems)
can't be written to from the window.

## The buttons

### Top row

| button | what it does | command line |
|---|---|---|
| **Load backup...** | adds a backup (or any image) file to the list of drives, so you can look inside. You can also start the program with the file's name | an image as the target |
| **Load USB drive...** | adds a USB stick a console set up: pick the folder it is mounted in, the one with the `Xbox360` folder | the folder as the target |
| **Create backup...** | saves the whole selected drive to one file, with a `.sha256` beside it. Options: read it back afterwards and compare (slower), and *Keep going past parts of the drive that can't be read* (saves them as zeros, writes a `.bad-sectors.txt` and marks the backup incomplete) | `backup` |
| **Restore backup...** | writes a backup onto another drive to make it an exact clone. Erases the target: you type its name first. An incomplete backup says so and needs *Restore it anyway, I accept that parts of it are missing* ticked. *Keep this drive's own security sector* leaves the target's first 512 KB. It can also read the drive back afterwards and compare it with the backup | `restore` |
| **Refresh** | looks for disks again (after you plug one in) | `list` |

### Second row

| button | what it does | command line |
|---|---|---|
| **Mount** | shows the selected partition as a new drive in This PC (Windows) or as a folder (Linux, macOS). Read-only unless *Allow writing when mounting* is ticked | `mount` |
| **Unmount** | unmounts it. Do this before you unplug the drive. If something else unmounts it (`fusermount3 -u`, `umount`), the row notices within a second and saves what was left to write (Linux and macOS) | |
| **Open in Explorer** / **Open folder** | opens the mounted partition in the file manager | |
| **Allow writing when mounting** | tick it to write to the mount. Off every time the program starts | `--rw` |
| **Mount options...** | see below | `--diff`, `--cutname`, `--folder`, `--uid`, `--gid`, `--mask` |
| **Try-out changes...** | appears while try-out mode is on: review, apply or discard the changes. See below | `diff list`, `diff apply`, `diff discard` |
| **Check** | looks for damage in the selected partition (read-only). Looks through the changes file too while try-out mode is on | `fsck` (without `--fix`) |
| **Label...** | shows the volume label and changes it (15 characters at most; empty removes it). Needs the partition unmounted | `label` |
| **Browse...** | shows the folders of the selected partition and copies files in and out and deletes them, without mounting. See below | `ls`, `get`, `put`, `rm` |
| **Recover...** | looks for deleted files on the selected partition. See below. Needs the partition unmounted | `recover` |
| **Format...** | erases partitions. See below | `format` |

Repairing a damaged volume (`fsck --fix`), making folders, moving, renaming, and copying off a drive with unreadable
sectors (`get --tolerate-read-errors`) are command line only for now.

## Browse

*Browse...* puts an explorer where the list of partitions was. The partition must not be mounted. Click a folder to open
it, *Up* to go back and *Close* to return to the partitions.

- **Copy to computer...** copies what is ticked to a folder you choose. The drive is only read.
- **Add files...** and **Add folder...** copy into the folder shown. A file that is there already is left and listed,
  unless *Replace existing* is ticked. With *Verify*, on by default, each file is read back and compared by SHA-256 and the
  volume is checked afterwards.
- **Delete...** asks first, naming what goes. Folders go with everything in them. *Recover...* can look for what was
  deleted as long as nothing has been written over it.

Before writing, the volume is checked, and nothing is written to one that has errors; on a big drive that check takes a
while. Copies show their progress and can be stopped: what was copied before stays and a file that was half way is
removed. With try-out mode on, adding and deleting go to the changes file and the folders are shown as they would be.

## Recover

*Recover...* lists what was deleted, with how sure it is of each (**intact**, **scattered**, **contested**, **lost**; see
[`recover`](CLI.md)). Hover over a line to see why. The filter looks in the path, *Tick intact ones* ticks the intact ones
that are listed, and what you ticked stays ticked when the filter changes.

- **Copy to a folder...** copies what is ticked to a folder of this computer, with a report. It doesn't write to the drive.
- **Put back** returns what is ticked to where it was on the volume. For the ones that aren't intact, turn on *Allow putting
  back uncertain ones*. Afterwards it checks the volume and says what came back and what didn't, and why.

With try-out mode on, *Put back* writes to the changes file and not to the drive.

## Mount options

*Mount options...* holds what applies the next time you press Mount (the same as the command line options of the
same names).

- **Where to mount it** (Linux and macOS): a folder typed or picked with *Browse...*, such as `/mnt/xbox`. Empty keeps
  the usual place, a folder named after the partition inside `freeXplorer-rs` in your home folder. Right under the
  field the window says whether the folder can be used: it has to be a folder, empty, with nothing mounted on it, and
  either yours or one the program is allowed to make (a folder that doesn't exist is made when mounting and taken away
  when unmounting). When it can't be used it says why and what to do, for instance `sudo mkdir -p /mnt/xbox && sudo
  chown $USER /mnt/xbox` for a folder in `/mnt`, or starting the program with sudo. It also says so when the user isn't
  allowed to use FUSE at all (`/dev/fuse` closed to everyone but root).
- **Try-out mode: keep the changes in a separate file and leave the drive alone.** With *Allow writing* ticked you can
  copy, delete and rename in the file manager on a real drive without risk. A small *Try-out* note shows next to the
  button while it's on. Pick where to keep the changes (`.fxdiff`); a file that exists is used again, with its changes in
  it, and it only fits the drive it was made for (the same drive through another port or adapter, with 512- or
  4096-byte sectors, still fits).
- **Shorten names longer than 42 characters**, so the file manager can store them: they become the start of the name,
  a `~` and a short code.
- **Who the files belong to** (Linux and macOS): owner and group as numbers, and a permission mask. When started with
  sudo, the owner and group start as the person who ran sudo.

## Try-out changes

While try-out mode is on, *Try-out changes...* opens what can be done with the file once the drive's partitions are
unmounted:

- **Review changes** lists the files and folders that were added, changed or removed, compared with the drive.
  Nothing is changed. It only reads the files that could differ and says how many it
  didn't read (`diff list --full`, on the command line, reads them all). It can be stopped.
- **Apply to the drive...** makes a backup of the whole drive and checks it, writes the changes to the drive, and checks
  the drive again. A real drive needs its name typed, a backup file a tick. Keep the backup on another physical drive.
  If it is interrupted, apply again with the same file: it goes on from where it stopped. Once writing starts it can't
  be stopped, because a half written drive is worse than a finished one.
- **Discard changes...** deletes the changes file. The drive isn't touched, you just lose the changes.

## Format

*Format...* erases partitions, and you have to type the disk's name first.

- **Format the drive** erases the partitions you tick: Content and the Xbox 1 Compatibility partition, plus the system
  partitions if the drive doesn't have them. *Limit Content to (GB)* leaves the rest unused, and the cluster size and the
  Content label (*Volume label*) can be chosen.
- **Only the Xbox 1 Compatibility partition** makes it if the drive hasn't got one, or erases it and makes it again.
  Nothing else is touched.
- **Advanced** (with either of the two) has a tick to format the compatibility partition in the original Xbox (little
  endian) style, the same as `--compat-flavor xbox1`.

Not for USB sticks: they are formatted with the console.

## Which drives show up

The disks of the computer, the backups and USB drives you loaded, and memory units and devkit drives that are
recognised. A drive addressed in 4096-byte sectors is listed with a note (usually the adapter's 4K mode); it works
the same.
