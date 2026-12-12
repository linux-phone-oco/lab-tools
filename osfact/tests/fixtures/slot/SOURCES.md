# Where these texts come from

What a phone said of its slot, read by `osfact::slot` and by tests/install_slot_steps.rs.

- `fastboot-slots-on-b.txt`: the Pixel 2's slot lines as its lab kept them from `fastboot getvar` on 2026-11-23, the
  phone on slot b: google-walleye-lab research/walleye-bootimage/2026-11-23/slots-before.txt (at 598e0eec), copied whole.
  fastboot's own line is `current-slot: b` (its source prints `NAME: VALUE` on standard error); that form is read too
  and is not captured here: not known yet as this phone prints it.
- `android-slot-suffix-on-b.txt`: what `getprop ro.boot.slot_suffix` prints on stock Android on slot b: lab-tools
  attended/tests/fixtures/slot-suffix-on-b.txt (its SOURCES.md names the research file), copied whole.

What a kernel says of a partition, read by the line `osfact::slot_start` finds a root's partition with.

- `uevent-partition-named-root.txt`, `uevent-partition-unnamed.txt`: `/sys/class/block/nvme0n1p2/uevent` and
  `/sys/class/block/nvme0n1p1/uevent` of the lab host on 2026-12-12 (Linux 7.3.8, a GPT disk), copied whole: a
  partition with a name has the line `PARTNAME=`, one without has none (block/partitions/core.c `part_uevent`).
  A phone's own lines (its UFS partitions, as its ramdisk reads them) are not captured here: not known yet.
