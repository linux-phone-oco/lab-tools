# Where these texts come from

What the shell of walleye's image said to the line that hands over to a root, read by the stand-in phone
(tests/common/phone.rs) and by tests/install_slot_start.rs. No phone was touched: each file is the `telnet.txt`
that google-walleye-lab's `tools/walleye-enter-qemu` (at 9eb1508f) kept on the lab host on 2026-12-13, copied
whole - the shell's text with telnet's own bytes and carriage returns taken out; `walleye-enter-end N` is that
tool's end word with the status of the line before it. Each run booted boot.img 9cc8c10a (kernel
7.3.0-proven-4 and its ramdisk) on QEMU 11.1.2's aarch64 `virt` board with rootfs.img 8b06d486 as the GPT
partition `system_b`, and sent the lines an osfact dry run names for the entry of
`~/Projects/walleye-build/proven-4-lease/pack/install-steps.toml` (sha256 aa3fc813).

In this image `switch_root` is the lab's own program (its build/initramfs-osfact-display/walleye-switch-root):
the telnet shell is not PID 1, so the program checks the root and the command and asks PID 1 to hand over; it
ends 2 with its reason where it refuses.

- `background-no-init.telnet.txt`: osfact 0.41.1's line, `setsid switch_root /mm /sbin/no-init > /dev/null 2>&1 &`,
  from the plan with `command = "/sbin/no-init"` under `[install.partition_root]` (nothing else changed): the
  line ended 0 and said nothing.
- `foreground-no-init.telnet.txt`: the same plan, the line of this change, `switch_root /mm /sbin/no-init`: it
  ended 2 and said why.
- `foreground-pass.telnet.txt`: the plan as packed, the line of this change, `switch_root /mm /sbin/init`: it
  ended 0, and that run's console showed the root's init (`OpenRC 0.63.2 is starting up Linux 7.3.0-proven-4`;
  the tool's four checks passed).

Not known yet: what busybox's own `switch_root` says in a shell that is not PID 1 on another image, and what a
phone itself says - a phone's run is its keeper's.
