# bringup - lpoco bringup: the host side of bringing a phone up - boot images made, read and checked against the device's manifest

A Rust crate of the lpoco family; how to use it is in the repository README, its changes in CHANGELOG.md.

## A program that ends with `on_exit = "restart"`

The init of `initramfs init` says `LABEL: PROGRAM ended (STATUS): self-reboot now` in the kernel log, then does what
lpoco-lease-petter does when it falls back (`lease-petter/README.md`, "The fall back"), so both have one ending: sysrq
`s`, a second, sysrq `b`, then reboot(2), here `reboot -f` 5 s later, for a kernel without sysrq. No device shutdown
comes first: the reason is walleye's, where a `reboot -f` never ended because its device shutdown hung in the IPA
driver (google-walleye-lab's research `walleye-modem-way-back-slow-read-reboot-f-hangs-with-ipa`).

walleye's hand-written init (google-walleye-lab `build/initramfs-osfact-lease/init`) ends the other way round: after
its own line on the kernel log it runs `reboot -f` first, then, 5 s later, sysrq `b`, with no sync. Where that
`reboot -f` hangs, its sysrq `b` is never reached.

## Proofs in QEMU

`tests/start_qemu.rs` boots the generated init on the host's kernel. **CI does not run these proofs:** the runner has
no busybox at `~/Projects/walleye-build/busybox-x86_64` (or `BUSYBOX_X86_64`), so they skip and say so - the programs
running over the mounts and the restart are proven on the lab host only. `BRINGUP_INIT_QEMU=required` makes a skip a
failure. The text of the init, and the refusal of a ramdisk without a declared program, are tested everywhere
(`tests/start.rs`).
