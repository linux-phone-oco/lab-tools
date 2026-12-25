# root-finder - lpoco-root-finder: is there a root of ours on the partition of this name?

A Rust crate of this repository, released on its own tag (`lpoco-root-finder-vVERSION`); its changes are in
CHANGELOG.md. For an image's ramdisk, before it enters a root: find the ONE partition with this name in its table
(`PARTNAME` in sysfs, never a node's letter, which moves from start to start), set its node read-only, read its ext
superblock, and say. It writes nothing and knows no device: names, label, port and word are arguments (`--help`).

## What it answers

One JSON line on standard output, the kernel log (`lpoco-root-finder: ...`) and, with `--port`, to whoever connects.
Its shape is `schema/report.schema.json`, made from the type `Report` (also the library's, for who reads the line) and
held to it by a test.

- `root`: a whole filesystem with our label, and its node's name. Its superblock checksum holds where the feature
  is on, and it is no larger than the partition.
- `no-root`, with why: `no-partition`, `several-partitions`, `no-ext-filesystem`, `journal-device`, `other-label`,
  `larger-than-partition`, `bad-checksum`.
- `unclean`, with what was found: `needs-recovery`, `errors-found`. Our label, and somebody wrote to it: a root of
  ours on storage is never mounted read-write (read-only under a tmpfs overlay, `ro,noload`, on a node set read-only,
  since a plain `ro` mount would replay the journal), so no start of ours sets this. A finding, never a repair: an
  init does with it what it does with no root.
- `unread`, with why: something could not be read, so whether there is a root is not known.
- `sectors`: written and discarded, summed over every whole disk since the machine started; null when unreadable.

"A whole root" is what the superblock says. The finder does not check the filesystem, and that a label is only there
on a root written to its end depends on OUR writer, which writes the first block last: a plain `fastboot flash` writes
block 0 first.

Before it reads, the node has to be a block device with the number sysfs lists under its name, and is set read-only;
where either fails, the answer is `unread`.

Exit status: 0 `root`, 1 `no-root`, 2 `unread`, 3 `unclean`; 4 the restart did not happen; 5 the word came over the
port, whatever was found; 6 `--port` and `--word` were given and the port could not be taken, so nobody could have
said the word, whatever was found; 64 a wrong line, and `--help`. `--wait` and `--listen-for` are at most 3600 s.

## For an init that runs it

- `--restart` restarts whatever was found, a root of ours too: an init that goes on into the root by itself does not
  pass it.
- Without `--restart`, the word over the port (the lab machine's "stay") is exit 5, not the verdict, and a port that
  cannot be taken for it (held by another program) is exit 6: an init enters a root on 0 alone, and goes to the
  bootloader on every other status.
- Such an init passes `--for-entry`, with `--port` and `--word` and without `--restart`. Release 0.1.0 does not know
  the flag and ends 64; without the flag it ends by its verdict after the word, 0 for a good root.
- Before it mounts the node an init sets it read-only itself and reads that back (`blockdev --setro`, `--getro`), and
  only then mounts `ro,noload`: `ro,noload` alone can still write, since ext4 cleans up orphan inodes on a read-only
  mount unless the block device itself is read-only (measured by lab-tools), and a `--setro` after the mount is too
  late. That this program set the node read-only is not leant on (`bringup/README.md`, "Entering the root of ours").
- A read that hangs in the kernel is not ended by this program: it answers `unread` after its wait, and only the
  unpetted watchdog ends what stays stuck.
- With `--port` and `--word` an answer of the word on the port ends the wait; the port says nothing but the line and
  takes nothing but the word. `PROGRAM --command WORD` is restart2's line.

## The release

The release `lpoco-root-finder-vVERSION` carries `lpoco-root-finder-aarch64-unknown-linux-gnu` and its `.sha256`.
`packaging/build-static.sh lpoco-root-finder lpoco-root-finder OUT_DIR` builds the same from a checkout.

**It has not run on a phone.**

## What it leaves behind

The node stays read-only after the program ends (`blockdev --setrw` undoes it): an init that is to write the
filesystem it found says so itself. The first partition of the name that is listed is taken at once; a second one
listed later is not waited for.
