# Where these bytes come from

Captured, never typed.

- `superblock-osfact-root.bin`: the first 2048 bytes of the Debian root image osfact 0.61.0 made for surya,
  `~/.local/share/devlab/xiaomi-surya/root/f83094bc77fd/rootfs.img` (ext4, label `debian`), copied 2026-12-24.
- `head-old-userdata.bin`: the first 2048 bytes of the image surya's `userdata` was flashed with,
  `way-back/20261030-1151-nura-v26.06-sxmo-de-sway-qcom-sm7150.img` (device.toml `[images.nura-stock]`): a partition
  table, no filesystem of its own.
- `uevent-partition.txt`: a named partition's `/sys/class/block/NAME/uevent`, lab-tools
  image-install/tests/fixtures/slot/uevent-partition-named-root.txt, copied whole.
- `stat-lab-disk.txt`: `/sys/class/block/dm-0/stat` of the lab host, 2026-12-24.
