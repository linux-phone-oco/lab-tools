# Where these texts come from

What a phone said of its slot, read by `image_install::slot` and by tests/install_slot_steps.rs.

- `fastboot-slots-on-b.txt`: the Pixel 2's slot lines as its lab kept them from `fastboot getvar` on 2026-11-23, the
  phone on slot b: google-walleye-lab research/walleye-bootimage/2026-11-23/slots-before.txt (at 598e0eec), copied whole.
  fastboot's own line is `current-slot: b` (its source prints `NAME: VALUE` on standard error); that form is read too
  and is not captured here: not known yet as this phone prints it.
- `android-slot-suffix-on-b.txt`: what `getprop ro.boot.slot_suffix` prints on stock Android on slot b: lab-tools
  attended/tests/fixtures/slot-suffix-on-b.txt (its SOURCES.md names the research file), copied whole.

What a kernel says of a partition, read by the line `image_install::slot_start` finds a root's partition with.

- `uevent-partition-named-root.txt`, `uevent-partition-unnamed.txt`: `/sys/class/block/nvme0n1p2/uevent` and
  `/sys/class/block/nvme0n1p1/uevent` of the lab host on 2026-12-12 (Linux 7.3.8, a GPT disk), copied whole: a
  partition with a name has the line `PARTNAME=`, one without has none (block/partitions/core.c `part_uevent`).
  A phone's own lines (its UFS partitions, as its ramdisk reads them) are not captured here: not known yet.

What a phone said of a slot's tries after an activation, read by `image_install::slot` after its `set_active` and by
tests/install_slot_flags.rs.

- `fastboot-slots-after-set-active-a.txt`: the Pixel 2's slot lines as its lab kept them from `fastboot getvar`
  after run 9's `set_active a` (slot a current, retry count 1, not successful, not unbootable): google-walleye-lab
  procedures/steps/fixtures/stage2-run9-slots-after-switch.txt (at 06e9faca), copied whole. fastboot's own line
  for one variable is `slot-retry-count:a: 1` (`NAME: VALUE`, as `current-slot: b` in run 39's install.log); that
  form is read too and is not captured here for these variables: not known yet as this phone prints it.
- A bootloader that names no such variable: the stand-in ends that `getvar` with status 1; image-install reads only the
  status there, never the words (the stand-in's words are its own, no phone's). No phone of ours refused one:
  not known yet.

What a bootloader says of a partition's size, read by `image_install::slot` before a `fastboot flash` and by
tests/install_slot_steps.rs.

- `fastboot-partition-size-system-a.txt`, `fastboot-partition-size-unknown.txt`: what `fastboot getvar
  partition-size:system_a` and `partition-size:vbmeta_a` (a name it does not report) printed for the Pixel 2:
  google-walleye-lab research/google-walleye/2026-11-17/getvar-probes.txt (at 2e46a6bc), the two lines under each
  of those headings. The stand-in puts the partition's name and its size in the first. The sizes it gives are the
  same day's `getvar all` (getvar-all.txt there): `boot_a`, `boot_b` 0x2000000, `system_a`, `system_b` 0xA0000000.
- What Android's `blockdev --getsize64` prints on this phone is not captured: not known yet. The stand-in and the
  virtual machine (tests/slot_write_vm.rs, busybox's `blockdev`) print the number alone, as toybox's source does.

What a bootloader says of its battery, read by `image_install::battery` and by tests/battery_floor.rs.

- `fastboot-battery-voltage.txt`: what `fastboot getvar battery-voltage` printed for the Pixel 2 on 2026-12-28
  (millivolts, a decimal number with no unit): the first two lines, byte for byte, of google-walleye-lab's lab
  material walleye/debian-9-go-18-run-85-2026-12-28/start-3/1-getvar.raw. The rest of that file answers other
  questions of the slots. It holds no serial. Another phone's form is not captured: not known yet.
- `fastboot-battery-soc-ok.txt`: **MADE, not captured**. The line `VARIABLE: VALUE` of the capture above, with
  `battery-soc-ok` and `yes`: surya's bootloader answers `battery-soc-ok` with `yes` (surya's program kept the value
  alone, not what `fastboot` printed). It holds that the form reads, nothing about what surya prints; a capture of
  `fastboot getvar battery-soc-ok` from surya replaces it.

The same phone's slot, size and flag lines in the bootloader's own shape, as `getvar all` says them, read by the
same readers and said by the stand-in when a test asks that shape of it. The tool asks one variable at a time, whose
answer is the texts above and below, without the prefix.

- `fastboot-getvar-all-on-b-slot-lines.txt`: the lines of `current-slot`, of `partition-size:` for `boot_a`, `boot_b`,
  `system_a` and `system_b`, and of the two slots' `slot-retry-count`, `slot-successful` and `slot-unbootable`, of
  google-walleye-lab procedures/steps/fixtures/fastboot-getvar-all-on-b.txt (last changed in c445318b), each taken
  byte for byte: `(bootloader) ` before the name, a size in hex after `: `, the slot a bare letter. No other line of
  that file is here: it also names the phone.

What the image a phone started says of the slot it started from, read by the line a plan's `[install.connection]
started_slot` runs in that image's own shell (tests/install_slot_start.rs).

- `started-image-cmdline-on-b.txt`: `/proc/cmdline` of our kernel's image running on the Pixel 2, the phone on slot b:
  the `---cmdline` section of google-walleye-lab procedures/steps/fixtures/rootfs-boots-run3-read.txt (at 29844cb0,
  last changed in c445318b), copied whole - its serial is `REDACTED` there already. Its `androidboot.slot_suffix=_b`
  is the word Android's own init reads (AOSP fs_mgr `fs_mgr_get_slot_suffix`); a stock Android boot of the same
  phone on slot b carries the same word, put there by the bootloader (the lab's procedures/steps/fixtures/
  android-b-cmdline.txt). Not known yet: the command line of an image the bootloader started from a slot the plan
  wrote - this capture is of an image booted once from memory, whose run put the slot on its command line itself
  (the research it belongs to: rootfs-boots-on-the-pixel-2.rs, "a fastboot boot from memory gives the kernel no
  androidboot.slot_suffix"). The stand-in answers the declared line by running it, with this host's `sh`, over this
  text: the line is run for real, the capture is the phone's.
