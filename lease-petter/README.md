# lease-petter - lpoco-lease-petter: the watchdog petter held by the host's lease

A Rust crate of this repository, released on its own tag (`lpoco-lease-petter-vVERSION`); its changes are in
CHANGELOG.md. It does one job and knows no device: it keeps a boot lease, pets the hardware watchdog while the lease
holds, and restarts the phone when the host goes quiet. A phone's ramdisk runs it, from the static aarch64 binary.

## What it models

A boot is held for its **window** with no lease, then for as long as a watchdog is held and the host keeps a lease
ahead, and never past the **hard limit** where its line has one (all in seconds of uptime). Each beat it pets the watchdog; when the rule says
no, it restarts the phone. A lease further ahead than `--lease-ahead` is refused, so a quiet host is followed by the
fall back within that reach and one beat, whatever it last wrote.

## The lease's file

The contract its writer and the petter share: **one line, a deadline in whole seconds of CLOCK_BOOTTIME uptime** (the
first field of `/proc/uptime`). The writer's side is image-install's lease writer (`image-install/src/lease.rs`, a declaration's
`[install.lease.IMAGE]`): the host keeps the lease, and the deadline is worked out on the device from its own
`/proc/uptime`, so the host's clock and the link's delay are not in it. Its line:

    mkdir -p FOLDER && echo $(( $(cut -d. -f1 /proc/uptime) + N )) > FILE

`N` (its `reach`) short of `--lease-ahead`, `FOLDER` the folder of `FILE`: the root's `/run` is new when its init
mounts it, so the write's own command makes the folder.

The petter reads it only while it holds a watchdog, and only as a **regular file**: opening a watchdog's node arms it,
even to read, so what `--lease` names is asked its kind before any open, a link is not followed, and anything else is
no lease, said once.

## How to ask it

    lpoco-lease-petter --window SECONDS --hard-limit SECONDS|none --lease-ahead SECONDS \
        --lease FILE --watchdog DEVICE --watchdog-driver NAME [--root FOLDER] [--beat SECONDS] \
        [--fall-back restart|bootloader]

`--hard-limit none` is a boot with no end of its own: a default boot, held for as long as its root keeps the lease;
`--lease-ahead` is then at most 3600 s, so one write does not hold it for good. `--fall-back` defaults to `restart`.

`--window`, `--hard-limit`, `--lease-ahead`, `--lease`, `--watchdog` and `--watchdog-driver` have no default: a line
without one is refused (exit 2, naming what is missing) before anything is opened or armed. `--beat` defaults to 2.
`--root` is where an install mounts the pushed root; the petter enters it once mounted and reads the lease there too.
With no `--root` it stays where it started. Each option also has an environment variable, `LEASE_PETTER_` and its name
(`LEASE_PETTER_WATCHDOG_DRIVER`). `--help` prints the rest, `--version` the version.

The init mounts `/proc`, `/sys` and `/dev` before it starts the petter: the watchdog is asked of sysfs before it is
opened, and opened through `/proc`.

The init follows the petter's end with its own restart, on the same line: the outermost net, for a line the petter
refuses and for a restart of its own that did not come:


    ( /bin/lpoco-lease-petter ... ; reboot -f; sleep 5; echo b > /proc/sysrq-trigger ) &

## Which watchdog it opens

Only the `--watchdog` device, and only when sysfs names `--watchdog-driver` for it. Opening a watchdog arms it, and
arming the wrong one cannot be undone: on surya, with a kernel that has `pm8916_wdt`, `/dev/watchdog0` was the PMIC's
("armed /dev/watchdog0 (PMIC wdt here; qcom_wdt is watchdog1"), and after that watchdog had fired, the phone reset
every ~35 s on a kernel without the driver (surya-lab research `2026-11-18-surya-pmic-bite-restarts`). So the petter
asks sysfs first:

- **What is compared:** `NAME` with the driver bound to the watchdog's parent device, where the link
  `/sys/class/watchdog/watchdogN/device/driver` ends, whole and exactly (no prefix, case or hyphen folding):
  `qcom_wdt`, with an underscore; `pm8916-wdt`, with a hyphen, though its module is `pm8916_wdt`. `device` itself is
  the node's name (`17c10000.watchdog`), printed and not compared.
- **Never `identity`:** `identity`, `state` and `timeout` exist only with `CONFIG_WATCHDOG_SYSFS`, which surya's kernel
  is built without. Nothing the petter decides reads them; the links and `dev` are there without it.
- **Which `watchdogN`:** the one whose `dev` is the node's device number, so what is checked is what an open reaches,
  whatever the node is called; the legacy `/dev/watchdog` is `watchdog0`. The node that was checked is the one opened:
  it is held by a handle that opens no device (`O_PATH`) and opened through `/proc/self/fd`, so a name that leads
  elsewhere by then changes nothing.
- A watchdog with no driver bound in sysfs cannot be asked for, so it is never opened. No driver is guessed from the
  device's name or the identity text: walleye's earlier init took an unnamed `*.watchdog` device for `qcom_wdt`; the
  petter does not.

It says on the kernel log which watchdog it found before it opens it, and that it holds it after; where there is no
`identity` file it says so:

    lpoco-lease-petter: found the watchdog /dev/watchdog0: watchdog0, driver qcom_wdt, device 17c10000.watchdog, identity not known - opening it
    lpoco-lease-petter: holding the watchdog /dev/watchdog0

**The petter has not read any of this on a phone yet**: the shape above is the kernel's source and the tests' tree.

## When it holds none

Another driver, a device sysfs cannot speak for, a device that is not there, or an open that fails: nothing is opened,
every beat asks again, and **the lease is not read**: the boot ends at `--window`, by the same fall back, whatever the
host renews. An unguarded boot has no last way back (no watchdog bites if the petter dies or the kernel stalls), so it
gets no extension, and a wrong `--watchdog-driver` shows within one window. To look at a phone whose watchdog line is
wrong, start it with a line that names its driver right, not by holding an unguarded boot.

**This is where the shared petter differs from walleye-petter today:** walleye-petter reads the lease then.

The kernel log then says `UNGUARDED` (below), which also says that `the lease is not read`, so a host whose renewals
then do nothing is not blamed and the watchdog is named as the cause of the end at the window. A watchdog that turns up
before the window ends (its module loaded after the petter started) is taken on the next beat: `GUARDED` follows, and
the lease is read from then on, so the usual rule applies. After the window there is nothing left to take.

## Kernel-log lines

**A contract:** a run reads these two lines to know whether the boot is guarded. Each is one record written to
`/dev/kmsg`, byte for byte as here and then a newline (the values are the boot's):

    <4>lpoco-lease-petter: GUARDED: /dev/watchdog0 qcom_wdt 17c10000.watchdog
    <4>lpoco-lease-petter: UNGUARDED: no watchdog at /dev/watchdog0: there is no such device - no watchdog guards the boot and the lease is not read: it ends at the window unless a watchdog is taken first; asked again every beat

- `<4>` is the priority (a warning); the kernel takes it off the text, so `dmesg` shows `lpoco-lease-petter: ...`
  after its time stamp. Every record the petter writes starts with these same bytes.
- `GUARDED:` is followed by exactly three fields with single spaces and nothing after: the `--watchdog` path as given,
  the driver (where `device/driver` ends) and the node (where `device` ends). A `--watchdog` or `--watchdog-driver`
  with white space is refused.
- `UNGUARDED: ` is followed by why (what sysfs said and what was asked), which differs from boot to boot; the start is
  fixed.
- One is written at every change (of the reason, or from none held to held) and again every 60 s of uptime while it
  stays (at the first beat past it: with a `--beat` over 60, once a beat). A watchdog once held is never let go, so no
  `UNGUARDED` follows a `GUARDED`.
- **The last of the two in the log is the truth.**
- Search from the program's name, `lpoco-lease-petter: GUARDED: `: a bare `GUARDED` is inside `UNGUARDED` too.
- No other line of the petter's starts with either word.
- `/proc`, `/sys` and `/dev` are mounted before the petter starts.
- The kernel limits what a program writes to its log (10 records in 5 s by default, `printk.devkmsg`); the petter
  writes far fewer, and the repeat brings back a line that was dropped. With no `/dev/kmsg` the lines go to standard
  error, without the `<4>`.

## The driver's name on surya and walleye

Both phones' SoC watchdog is bound by the same driver, `qcom_wdt` (walleye's is `qcom,kpss-wdt` at
`/soc@0/watchdog@17817000`). For both, the name is read from the kernel's source (`drivers/watchdog/qcom-wdt.c`), **not
known yet from a phone**: walleye reads its phone's sysfs before its init line changes.

surya's image will pass `--watchdog /dev/watchdog0 --watchdog-driver qcom_wdt`. On a kernel that numbers the PMIC's
watchdog first, that line opens nothing and says so.

## The fall back

sysrq `s`, a second, sysrq `b`, then reboot(2). No device shutdown: the reason is walleye's, where a `reboot -f` never
ended because its device shutdown hung in the IPA driver (google-walleye-lab's research
`walleye-modem-way-back-slow-read-reboot-f-hangs-with-ipa`).

`--fall-back bootloader` needs reboot(2) for its word (RESTART2 `bootloader`), so it comes first after the sync: the
devices are shut down, and where that hangs, a sysrq `b` 20 s later (from a process forked for it before the shutdown;
said on the kernel log) and the unpetted watchdog's bite still restart the phone, and the word may be lost. **The word
has not been shown to stop a phone in its bootloader from this program.**

### However the petter ends

The petter is two processes of the one program. It reads its line first (a refused line ends it there, exit 2, before
anything is opened), then forks: the new process pets, as above; the first one only waits for it. The waiting one holds
the kernel log and the sysrq trigger and no other file (standard error only where there is no kernel log), opens no
watchdog, locks its memory, takes the lowest `oom_score_adj` and allocates nothing after the fork. Each watches the
other, and both restart by the same path, the one above:

- **The petting process ends**, with any status or by any signal, the OOM killer's included, **or is stopped** (it is
  then killed): the waiting one restarts the phone, by `--fall-back`.
- **The petting process decided to fall back and no restart came of it** (it ends with status 40, the one of a decided
  end): the waiting one gives a restart still on its way 20 s, then restarts plainly, without a second word.
- **The waiting process ends:** the petting one is sent SIGCONT, which also continues it if it is stopped, finds its
  parent gone and falls back itself, by `--fall-back`.

There is no end of the petting process after which the phone is meant to go on. **Handing the watchdog over to a root's
own service is not there yet**: when it is, that end gets a status of its own in the decided set (`pair::DECIDED`).

A petting process that ended leaves its watchdog running and unpetted (it never writes the magic close, so `nowayout`
changes nothing): the bite stays behind every restart here, and the 20 s given to a device shutdown stay under its 30 s.

**What still restarts plainly, without the word, under `--fall-back bootloader`:**

- a refused line: the init's own wrapper (above) restarts, and it knows no word;
- the waiting process ending, in an init whose `[boot] fall_back` is not `bootloader`: its wrapper knows no word and
  follows the end at once - while the ramdisk is whole it is there before the petting one's word, and after
  switch_root its sysrq `b` lands beside that word, which is then mostly lost;
- both processes killed at once: the wrapper where it can restart, else the watchdog's bite;
- a sysrq `b` that cannot be forked behind the device shutdown (no memory for it): the word is not tried, since a hung
  shutdown would have nothing behind it; the kernel log says so;
- the watchdog's bite and a kernel panic;
- a kernel without a reboot-mode driver: it restarts plainly, with no error;
- a device shutdown that hung, ended by the sysrq `b` or the bite.

A restart that loses the word starts the default again, which may fail the same way: a loop, which only what waits for
the host on the way up can end.

**What only the watchdog's bite ends, so nothing does on an unguarded boot after switch_root:** both processes killed
at once (under a wrapper that holds no sysrq trigger; the generated init's does, and restarts); the waiting one stopped
while the petting one ends; a petting process that stands still without ending or being stopped (frozen with its
cgroup, or a wait in the kernel).

### A root's own shutdown

A shutdown that stops every process, signals each and then continues them ends the wrapper and both processes with no
restart from the petter, so the shutdown's own `reboot` or power-off is what happens. A stop that was continued before
the waiting process asks again, a second on, is no end either. **busybox init and OpenRC were not read**: whether they
shut down in that order is not known. One that ends the two processes one at a time is met by the other's restart, so
a `reboot` could land in the bootloader.

Once both processes have died, the watchdog runs on unpetted: a shutdown that takes more than about 28 s from there is
cut by its bite (qcom_wdt's 30 s, less the last beat). A power-off then comes back on, and a `reboot bootloader` loses
its word.

**With `[boot] fall_back = "bootloader"`** the generated init gives its wrapper the word too (`bringup/README.md`,
"Where a start that gives up sends the phone") and writes `--fall-back bootloader` on the petter's line: while the
ramdisk is whole the wrapper restarts through `restart2`, on a refused line or both processes killed as well; after
switch_root it waits 25 s before its plain restart, so the petting process's word comes first.

**The released binary is pinned before the line is written:** an older petter refuses `--hard-limit none` and
`--fall-back`, and its init would restart the phone within seconds, again and again - with `[boot] fall_back =
"bootloader"`, send it to the bootloader at every boot.



On surya the watchdog's bite is the last way back and the petter's own restart the main one: one half-alive hang there
saw the watchdog warn and not reset (surya-lab research `2026-11-18-probe-drop-1358-read`).

## What has run on a phone

The petter ran on walleye as `walleye-petter`, static for arm64: in run 36 it took the lease at 5 s, entered the root
at 7.9 s and held the boot past the 180 s window, then restarted the phone by itself after the renewals stopped
(google-walleye-lab's research `walleye-proven-4-lease-run-36-the-lease-holds-and-lapses`); runs 38 and 39 booted the
same image. The hard limit was not reached there. What ran was walleye's build of the source this crate was moved
from, **not this binary**, and nothing has run **on surya** yet. The tests here hold the rule, and the hand-over and
the ends of the two processes in QEMU on the host's build. **CI runs none of them** (no virtual machine there: the
tests are ignored and say so, `--cfg lpoco_no_vm`); everywhere else they run, and fail naming what is missing.

walleye's move to this crate adds `--lease`, `--watchdog` and `--watchdog-driver` to its init's line: its
`walleye-petter` had a default for the first two and no third.

## The release

The release `lpoco-lease-petter-vVERSION` carries `lpoco-lease-petter-aarch64-unknown-linux-gnu` and its `.sha256`.
`packaging/build-static.sh lpoco-lease-petter lpoco-lease-petter OUT_DIR` builds the same from a checkout:
`OUT_DIR/lpoco-lease-petter` and `OUT_DIR/lpoco-lease-petter.sha256`, the tests first; one source and toolchain give the
same bytes. It needs cargo, rust-src and `aarch64-linux-gnu-gcc` with its static libc.
