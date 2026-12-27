# ffs-acm - lpoco-ffs-acm: helpers the phone runs

A Rust crate of the lpoco family; how to use it is in the repository README, its changes in CHANGELOG.md.

- `ffs-acm`: a serial console for a phone through FunctionFS (one class-2 interface, a pty shell bridged to the bulk endpoints).
- `restart2 --command bootloader [--dry-run]`: syncs, then restarts the phone through reboot(2) RESTART2 with `bootloader`
  as its argument. busybox's `reboot bootloader` drops the argument (busybox signals init, init calls reboot(RB_AUTOBOOT)),
  so the phone restarts into Linux, not its bootloader. Only `bootloader` is accepted. A device declares it in
  `device.toml` as `[boot.to_bootloader]` (`tool` an `[images.NAME]` with a sha256, `to` where it lands on the phone,
  `run` the command). Each `lpoco-ffs-acm-vVERSION` release carries it static for aarch64 as
  `restart2-aarch64-unknown-linux-gnu` with its `.sha256`; `packaging/build-static.sh lpoco-ffs-acm restart2 OUT_DIR`
  builds the same from a checkout. That static binary has not run on a phone. Lifted from google-walleye-lab
  `tools/walleye-reboot`. A root carries it as the package `lpoco-restart2` (`/usr/bin/restart2`): a .deb on each
  `lpoco-health-vVERSION` release, an apk in the lab-tools repository; the part `boot/mark-and-restart` names it.
- `console-scale [--dry-run]`: at boot, reads the panel's physical size and mode from the framebuffer (the connector's width_mm/height_mm) and sets a Terminus font of 16 x scale pixels on tty1..6 with kbd's setfont, scale by phoc's rule (ceil(dpi/180), capped to keep 360x540); a size the panel does not report is scale 1, not known yet; the Terminus file is found by height in --fonts-dir (default /usr/share/consolefonts) under Alpine's (`ter-v24n`) or Debian's (`Uni3-Terminus24x12`) names
