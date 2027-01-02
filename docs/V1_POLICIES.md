# Policies for v1.0

**English** · [Español](es/POLITICAS_V1.md)

## Confirmation by level of risk

| Level | Operations | CLI | Window |
| --- | --- | --- | --- |
| Destroys a whole drive | `format`, `restore` | Type the disk's name, or `--confirm` (`--yes` for images only) | Type the confirmation phrase |
| Changes many things at once | `fsck --fix`, `diff apply` | Asks, or an explicit confirmation | Asks for each fix or before applying |
| Deletes | `rm`, `rm -r` | `-r` is the consent; `--dry-run` shows first | Yes/No dialog |
| Replaces files | `put`, `get`, copying from the window | Only with `--force` | Only with the replace box ticked |
| Reversible or isolated | reading, extracting to a new folder, writing with `--diff` | No question | No question |

`rm -r` asks nothing on purpose: a question would break scripts that use it and isn't what `rm` does elsewhere.

A flag takes no value (`--yes=false` is an error) and an option with a value can't be repeated.

## Parity between the command line and the window

| Function | CLI | Window | Decision for v1.0 |
| --- | --- | --- | --- |
| List, browse, check and repair | Yes | Yes | Parity |
| Copy to and from the drive, folders, delete, move | Yes | Yes | Parity |
| Bring back deleted files | Yes | Yes | Parity |
| Format and restore | Yes | Yes | Parity |
| Back up a physical disk | Yes | Yes | Parity |
| Back up an image | Yes | No | CLI only |
| Mount | Yes | Yes | Parity |
| Review, apply and discard a `.fxdiff` | Yes | Yes | Parity |
| Undo what was applied (`diff undo`) | Yes | No | CLI only |
| `rescue` | Yes | No | CLI only: a long job for experts |
| `new-image` | Yes | No | CLI only: for testing |
| `--offset` and `--size` | Yes | No | CLI only: for odd drives, risky when wrong |
| `rm --dry-run` | Yes | No | The window already asks before deleting |

This table proposes the decision from what the code does now. Changing it is up to the maintainer.

## What writing guarantees

- When `flush` (or `fsync` on a mount) returns without an error, what was done before is on the drive, as far as the system and the hardware do what they are asked.
- A cut before that can leave leaked clusters, a chain longer than its file or, for a move between folders, the entry in both places. `fsck` finds these. A file that was growing can be left at its earlier size.
- There are no transactions: replacing a file by moving another over it can, if cut, lose the old one before the new name is there.
- Each commit asks the drive to empty its cache, so copying many small files is slower than before.
- An interrupted restore of deleted files leaves what was half way as "uncertain": finish it by running it again with `--uncertain` (in the window, by ticking that box).
- A mount that can't save while unmounting says so; run `fsck`.

## Copying to the computer

- Each file is written to a temporary one (`.freexplorer-….part`) and only takes the destination's place once whole.
- Symbolic links at the destination are neither followed nor replaced.
- A name from the drive that could lead out of the folder (with `/`, `\`, `:`, or being `..`) is saved with those replaced by `_`.
