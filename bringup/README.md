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

## Handing over to a root (`[boot] hand_over = true`)

busybox's `switch_root` works only as PID 1, and PID 1 of the bring-up image is its init. So the image's
`/bin/switch_root` asks the init, which does it. This is the line image-install sends (`image-install/README.md`, the
`switch-root` handover); neither tool depends on the other, and this is its contract:

    switch_root ROOT COMMAND [ARG...]

| status | it says (standard error) | what happened |
|---|---|---|
| 0 | `handing over to ROOT COMMAND ...` | the init takes it; 3 s later the shell that asked is ended |
| 2 | `this init stays: WHY` (also on the kernel log) | nothing was ended or moved; the line can be said again |
| 1 | `the init did not take the ask` (45 s), or the ask could not be written | nothing was handed over |

Before anything is ended the init checks that the root can be started, because once busybox's `switch_root` has begun
there is no way back and an init that cannot run is a kernel panic: ROOT is a mount point of another filesystem than
`/`, not inside /proc, /sys or /dev and not mounted `noexec`; COMMAND is an executable file in it; a script's
interpreter is there; a program is built for this kernel's machine (ELF class, byte order and machine as the image's
busybox), its loader is there and finds every library and symbol version (`LOADER --list`, run inside the root,
which does not run COMMAND); /proc, /sys and /dev can be made. Not seen: a root whose init starts and then fails -
that is for the lease.

Then the init ends udhcpd, telnetd, its serial shell and its log window's writer, and every shell on a telnet
terminal or on `/dev/ttyGS0` with what it runs; moves /proc, /sys and /dev into ROOT; and runs busybox's
`switch_root`, which empties the ramdisk and starts COMMAND as PID 1. The USB gadget, `usb0`'s address and the other
processes stay: the programs of `[[boot.start]]`, and `ffs-acm`, which holds the gadget (its shell is ended). No
DHCP server is left: the host keeps its lease until the root serves its own.
Apart from those named, a process is ended by its standard input alone: a process whose standard input is not a terminal stays (`setsid nc -l -p 9002 < /dev/kmsg &` from the image's shell carries the kernel log through the hand-over).

The root's server is then asked to renew a lease it never gave. A dnsmasq with `dhcp-authoritative` acknowledges it.
Without that line it answers the renewal with a broadcast NAK, which NetworkManager's renewal socket does not receive
(read from its source, not measured): the lab machine drops the address when the lease runs out and asks anew, about
3 s later. So a root that serves the cable takes the line, and the device gives the ramdisk's lease the root's length:
`[boot.gadget] dhcp_lease = 43200` for a `dhcp-range` of `12h` (3600 when not declared). `initramfs files` writes it
into udhcpd.conf, from `--device` or the device.toml of the folder it runs in. A lab declares the key only once every
program that reads its device.toml is of a release that knows it: an older one refuses the file.

A `[[boot.start]]` program that lives on stands in the emptied ramdisk unless it entered the root itself. For
lpoco-lease-petter give `--root ROOT` (lease-petter/README.md): it then reads its lease in the new root, and its
watchdog handle and its hard limit, counted from the boot, are untouched by the hand-over. It enters on a beat of its
own, and the init cannot ask it whether it has: the 3 s cover its default `--beat` of 2; a longer beat, or a ROOT
that is not its `--root`, leaves it behind, and the boot then ends by its lease or window. A restart's own line
(above) holds the kernel log and the sysrq trigger open from before, so it works after the hand-over too.

## Proofs in QEMU

`tests/handover_qemu.rs` boots a `hand_over` init with lpoco-lease-petter, asks it for roots that cannot be started
and hands over to one that can, then holds the lease from the root, lets it go, runs into the hard limit and kills
the petter.

`tests/start_qemu.rs` boots the generated init on the host's kernel. **CI does not run either proof:** the runner has
no busybox at `~/Projects/walleye-build/busybox-x86_64` (or `BUSYBOX_X86_64`), so they skip and say so - the programs
running over the mounts and the restart are proven on the lab host only. `BRINGUP_INIT_QEMU=required` makes a skip a
failure. The text of the init, and the refusal of a ramdisk without a declared program, are tested everywhere
(`tests/start.rs`).
