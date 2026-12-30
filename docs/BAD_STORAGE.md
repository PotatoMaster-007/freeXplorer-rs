# Bad Storage and drives the console didn't authenticate

Bad Storage is homebrew that lets a modified retail console (kernel 17559, with Bad Update and XeUnshackle) use drives
that the console wouldn't use in full, or at all. There are two versions of it:

- [EatonZ/BadStorage](https://github.com/EatonZ/BadStorage), the original, for drives prepared with FATXplorer.
- [Angelpro09xd/BadStorage](https://github.com/Angelpro09xd/BadStorage), a fork that also mounts drives which never
  passed the security sector check, and can format them from the console.

What is written here comes from their source code and from tests on image files. **None of it has been tried on a
console or a real drive.**

## The kinds of drive, and what freeXplorer-rs does with each

| the drive | how it is told apart | what happens here |
|---|---|---|
| prepared with FATXplorer for Bad Storage | `BSTORAGE` at Content + `0x858`; the header says the root directory is at cluster 0; the security sector declares less than the drive | Content is read over the whole drive (up to 2 TiB), with the root at cluster 1. **Read only.** `format` refuses Content |
| not authenticated, for the fork | no security sector | the whole drive is used. Reads and writes as usual |
| flashed with SSD Maker or HDD Maker, formatted by the console | the security sector declares less than the drive | only what it declares, as the console does |
| the same, but Content formatted over the whole drive, without the marker | its files only make sense with the drive's full size | **Read only**, because the console would look for them somewhere else |

`info` says when a drive is formatted for Bad Storage and why a volume is read only. `info --json` has `bad_storage`
for the drive and `read_only_reason` for each partition. The window doesn't say why yet: the write fails with the reason.

## A volume only works at the size it was formatted for

FATX doesn't record how long a volume is. The size of its allocation table, and so where its files start, is worked
out from the length of the partition. Anything that changes the length the drive is seen at leaves the old volume
unreadable until it is formatted again:

- removing or replacing the security sector;
- copying or restoring a backup onto a drive of another size, when there is no security sector or the drive is
  formatted for Bad Storage. `restore` refuses, before writing anything, a target on which the files of a volume would
  start somewhere else.

A volume read with the wrong size may look empty, with thousands of clusters that belong to nothing. When its root
directory doesn't read as one and the table has files in use, it is opened for reading only, so neither writes nor
`fsck --fix` can make it worse. It's a heuristic: it can miss a volume whose root happens to read as a directory, and
it also stops a volume whose root really is damaged beyond a single readable entry. Copy what you can with `recover`.

## Formatting a drive that isn't authenticated

The fork builds the usual layout, so a drive formatted here has its partitions where the fork expects them:

```sh
freexplorer-rs format <drive> --partitions sysext,sysext2,compat,content
```

The console caches aren't formatted here.

### After formatting from the console (holding LT)

The fork's own formatter (`FatxFormat.cpp`) takes the header and the table off the length before counting the clusters,
so its table comes out shorter than the one the console works out, and the root directory is written before the place
where the console reads it. Its two sizes for a 244,943,675,392 byte partition and for a 128 MiB one differ from what
was measured on a real drive, which this program matches.

Reproduced on images: on a drive that was empty the volumes read as empty; on a drive that had data on it, Content
showed as damaged. **Format it again with the command above before copying anything onto it.**

LT also erases the security sector. Keep a `backup` of the drive first if you may want it back as it was.
