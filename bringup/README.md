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

## Where a start that gives up sends the phone (`[boot] fall_back`)

A default boot image has no lab machine beside it: one that restarts plainly when it fails starts itself again, in a
circle. `[boot] fall_back = "bootloader"` sends it to its bootloader instead, by that word (reboot(2) RESTART2, which
busybox's `reboot` cannot pass). Not declared, or `restart`, the init is byte for byte the one it was.

With `bootloader`:

- **A program that ends with `on_exit = "restart"`** while the ramdisk is whole: `/bin/restart2 --command bootloader`
  in the background, and behind it the ending above, within 25 s. restart2 shuts the devices down and may hang there
  (the IPA driver, above); sysrq `b` then restarts the phone without the word.
- **`initramfs build`** refuses a ramdisk that has no `/bin/restart2` it can run, whatever the image starts. It is
  lpoco-ffs-acm's, static in that package's release (`ffs-acm/README.md`). The check is that the file can be run, not
  what machine it is built for: one the phone's kernel does not run passes the build, gives no word, and the sysrq
  behind it restarts the phone plainly - into the same default again.
- **lpoco-lease-petter** has its own fall back (`lease-petter/README.md`). A `[[boot.start]]` entry whose program is
  named `lpoco-lease-petter` gets `--fall-back bootloader` after its own words, so the device says it once; a line that
  says another `--fall-back` than `[boot]` declares is refused, and so is an entry whose `on_exit` is not `restart` (a
  petter that does not take the flag ends at once, and nothing would end that phone). With no `[boot] fall_back` the
  line is as written. The petter must be one that takes `--fall-back`. An entry that starts it through another program
  is not known as the petter and says the word itself. bringup checks nothing else of the line: what the petter refuses
  it says when it starts, in the phone.
- **After a hand-over** the ramdisk is emptied: a wrapper left there has no restart2 to run, only the sysrq trigger it
  holds. It waits 25 s all the same before its plain restart, since the program that ended may be the petter's waiting
  process, whose end has the petting one restart by the word at that moment: the word is kept whichever of the petter's
  two processes ends. Both of them killed at once, or another program ending then, restarts the phone **plainly**,
  25 s later. The wait is the shell's own `sleep`, since no program is left to run: a busybox whose shell has none built
  in does not wait, and can take the petter's word away.

**A root must hold its own shutdown.** When a root reboots or powers off, what renews its lease stops with the rest,
and the petter goes on by the last lease: a shutdown that outlasts it ends in the bootloader, by the word. So a root
that a default boot hands over to **must**, as its shutdown starts, write a lease longer than its longest stop timeout
(its renewer's `ExecStop`), and the petter's `--lease-ahead` must reach that far. A hard limit cannot be covered so,
no lease holds past it: a default boot's petter says `--hard-limit none`. The killing of what is left at the end of a
shutdown ends both of the petter's processes, and no word comes of it (`tests/handover_qemu.rs`).

Under `[boot] hand_over`, a hand-over that is refused or fails restarts nothing, with or without the word: the init
stays (below). Where its `mount --move` fails it stays with its services ended, and the petter's lease or window ends
that boot. Under `[boot.root]` there is nobody to ask again: a refused or failed hand-over gives the word (below).


## The shells on the gadget (`[boot.gadget] shell`)

The init offers two root shells without a password: telnet on port 23 of the gadget's address, and `sh` on the serial
gadget. Not declared, or `true`, both are started and the init is byte for byte the one it was before the key: for a
try held in memory, on a cable in the lab. With `shell = false` neither is started: port 23 refuses a connection and
nothing on the phone reads the serial port (the ACM function stays in the gadget, so the host still sees a port; nothing
answers there). The network, DHCP and the log window stay; the self-test asks port 23 to refuse.

Only with `console = "acm"`: the `ffs-acm` helper is itself the serial shell and also what binds the gadget, so
`shell = false` with `console = "ffs"` is refused.

The key closes the init's own two shells and nothing else. Still as declared: a `[[boot.start]]` program runs as root
and listens where it likes; `window = true` lets the host read the kernel log and the command line; a `console=` or
`kgdboc=` on the kernel's command line that names a serial port is the kernel's; and a root once entered runs its own
services. A `hand_over` init without the shells has no shell to ask it: only a program that leaves the ask can.

**Without the shells, the only way into a phone whose default hangs before the root is up is its bootloader
(fastboot)**, and it is reached:

- **by the word**, where the boot still goes: the init gives it where no root is entered, and the finder takes it over
  the port while it listens (`listen_wait`), not before and not after;
- **by the petter**, where it was started: its fall back gives the word (`lease-petter/README.md`, "The fall back",
  with what loses the word there: a restart without it starts the same default again);
- **by hands**, the phone's key combination, for everything else.

The first two are `[boot] fall_back = "bootloader"`'s, which `[boot.root]` requires; without it, hands alone.

## Entering the root of ours (`[boot.root]`)

A default boot has no one to ask it for a hand-over: with `[boot.root]` the init enters the root on a partition by
itself. Every key is required:

    [boot]
    fall_back = "bootloader"       # required: where no root is entered, the word

    [boot.gadget]
    shell = false                  # required: no root shell on the cable (above); serial, product as ever

    [[boot.start]]                 # required: the watchdog's petter, with its own line
    run = ["/bin/lpoco-lease-petter", "--root", "/mm", ...]
    on_exit = "restart"

    [boot.root]
    partlabel = "userdata"         # the partition's name in its table (GPT), without a slash
    ext4_label = "lpoco-root"      # the volume label a whole root of ours has
    path = "/mm"                   # where it is mounted and entered; a petter's --root says the same
    command = "/sbin/init"         # the root's PID 1
    listen_wait = 45               # seconds the finder serves its line and takes the word, at least 30
    port = 9003                    # the TCP port it does so on, not telnetd's 23

After the gadget and the network are up, and never anything optional before them. First the two are looked at: the
gadget bound to its controller (10 s more than the init has already waited for it) and `usb0` holding its address.
Without them nobody could say the word, so no root is looked at and the word is given. Then:

1. `/bin/lpoco-root-finder --partition PARTLABEL --label EXT4_LABEL --for-entry --port PORT --listen-for LISTEN_WAIT --word
   bootloader` (`root-finder/README.md`). Only its status 0 goes on: a whole root of ours.
2. On the node it names: `blockdev --setro`, then `blockdev --getro` must answer 1.
3. Only then `mount -t ext4 -o ro,noload`, and a tmpfs overlay over it at `path`.
4. The hand-over to `command`, with the checks and moves of the section below.

Any other status, any step that fails: nothing further is mounted, and the word (`/bin/restart2`, and 25 s later the
sysrq restart, without the word, where that has not restarted the phone).

**The plain restarts that remain.** The word is not the end of every failure. These restart the phone without it, into
the same default again:

- `switch_root` or its `exec` fails once it has begun. The checks before it are there so that it does not, but from that
  point PID 1 is what is running: it ends, the kernel panics, and the panic restarts after 10 s (a root that writes 0 to
  `kernel.panic` itself takes that back).
- PID 1 dies for any other reason (the kernel kills it, the shell crashes): the same panic.
- `restart2` fails, hangs in the device shutdown or the kernel has no reboot-mode driver: the sysrq `b` 25 s later
  carries no word.
- a kernel without sysrq, where the init gives up and `restart2` did not restart: `reboot -f`, then PID 1's end.
- the watchdog's bite and a kernel panic anywhere in the boot.


A phone in such a circle is stopped in its bootloader by hand. Nothing on the phone counts its starts.

**The order is the point.** `ro,noload` alone can still write: ext4 cleans up orphan inodes on a read-only mount unless
the block device itself is read-only (measured by lab-tools). Setting it after the mount is too late: the writes go
out all the same, with a warning in the kernel log. The finder sets its node read-only too; the init does not lean on
that.

**What is written while the root runs** goes to the tmpfs over it and is gone at the next start. A tmpfs holds up to
half of RAM (its default; there is no key to say more): a full one fails the writes in the root, and harms no storage.

**What the device brings:** `/bin/lpoco-root-finder` (that package's release has it static) and `/bin/restart2` in the
ramdisk, which `initramfs build` checks; a busybox with `blockdev`, `mount`, `switch_root`, `chroot`, `mountpoint`, `ifconfig`, `grep`,
`stat` and `readlink`; and, in its `/modules.list`, `overlay` and `ext4` where its kernel has them as modules - the
build does not check modules. A module load, a read of the storage, a mount or the root itself may hang, and then only
the petter ends the boot: a `[boot.root]` without an `lpoco-lease-petter` entry with `on_exit = "restart"` is refused.

**The petter is started before the first module**, so that a load that never returns ends at its window, by the word.
Its entry therefore says no `after` (refused): a watchdog whose module is loaded later is taken on the petter's next
beat. Until then, and with no watchdog at all, the petter's own restart at the window is the end.

Its `--window` is the boot's only end until the root renews a lease, counted from the boot. A line whose window is not
more than `listen_wait` + 173 s is refused, and the refusal says the number: the init's waits (60 s for the USB
controller, 20 s for `usb0`, 10 s more for the gadget, 20 s for the partition, 3 s before the hand-over ends the
ramdisk's services) and 60 s for the kernel's start, the modules, the mounts and the root's way to its first lease. A
boot that enters its root has no end of its own, so the init adds `--hard-limit none` to the petter's line, and a line
with another is refused.

**A panic restarts.** Once /proc is mounted the init writes 10 to `/proc/sys/kernel/panic`: a panic restarts after
10 s with no `panic=` on the command line and no watchdog held, also where PID 1 ends (below). It overrides the command
line's value. Before that write the command line's `panic=` alone says what a panic does.

**The self-test is not taken**: `bringup.selftest=1` ends in poweroff, and this init does not look for it.

**A kernel without sysrq** (no `/proc/sysrq-trigger`) still restarts where the init gives up: `reboot -f`, and if that
comes back, PID 1 ends and the panic restarts.


`[boot] hand_over` is not said beside it: the init answers no shell's `switch_root`.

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
(above) holds the kernel log and the sysrq trigger open from before, so it works after the hand-over too - plainly,
whatever `[boot] fall_back` says.

## Proofs in QEMU

`tests/root_qemu.rs` boots a `[boot.root]` init with the finder and a disk whose `userdata` partition holds a root:
entered over an overlay, or the word for another label, for the word on the port and for a root written to; and with
orphan inodes and a dirty journal on the disk, its bytes are the same after the boot - and differ with the read-only
step taken out or moved behind the mount. It also holds that these end by themselves: a module load that never returns
(at the petter's window), a root whose PID 1 ends at once and an `exec` that fails (by the panic, with no `panic=` on
the command line); that a watchdog made after the petter started is taken; and that `bringup.selftest=1` does not keep
the root from being entered.


`tests/handover_qemu.rs` boots a `hand_over` init with lpoco-lease-petter, asks it for roots that cannot be started
and hands over to one that can, then holds the lease from the root, lets it go, runs into the hard limit and kills
the petter - by the word too.

`tests/start_qemu.rs` boots the generated init on a kernel of the host: `VM_KERNEL` and `VM_MODULES` (the image and its
`lib/modules/VERSION` folder; `shell.nix` names one), else the newest under `/usr/lib/modules`. **CI runs no virtual
machine:** the runner has no kernel or busybox for one, so there the tests are ignored and say so (`--cfg lpoco_no_vm`).
Everywhere else they run, and fail naming what is missing (the kernel, `BUSYBOX_X86_64`, QEMU). The text of the init,
and the refusal of a ramdisk without a declared program, are tested everywhere (`tests/start.rs`,
`tests/fall_back.rs`); so are the refusals of `[boot.root]` and its steps with stand-ins (`tests/root.rs`).
