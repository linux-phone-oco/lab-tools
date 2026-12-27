# health - The phone's health, measured on the phone: one suite that runs scheduled tests, gathers their results, and switches tests on or off with a reason

A Rust crate of the lpoco family; how to use it is in the repository README, its changes in CHANGELOG.md.

## Asking for the verdict: `lpoco-health verdict`

For a check that must not read words written for people (a plan's install check): it reads the latest report of
this start and answers by the exit code. The line it prints is for people.

| exit | says |
|---|---|
| 0 | healthy (known gaps as health.env's `GAPS` names them when asked) |
| 3 | unhealthy, its evidence already kept: only a new run can answer otherwise |
| 4 | no report of this start yet: ask again (a report kept from an earlier start does not count) |
| 2 | cannot tell: the report or health.env cannot be read, or the kernel names no start |

Any other code is not an answer: a refused argument is 1 (so an lpoco-health without `verdict`), a missing
program 127.

```sh
ssh root@PHONE lpoco-health verdict
```

## Asking what a root brings up: `lpoco-health brought-up`

The suite's composed-base check asks it: which unproven parts of the root are one change (a part with what only it
needs), by the rule of `osfact::brought_up` on the two files osfact writes into a root (../osfact/README.md). It
prints one line, the changes by their top parts: `modem (with qcom/modem-userland)`, `none`, after it any unproven
part that a proven part already needs. It says "not known" where the root does not say what its parts need.

| exit | says |
|---|---|
| 0 | one change at most |
| 3 | more than one change |
| 2 | cannot tell: the composition file cannot be read |

Any other code is not an answer (1 from an lpoco-health without `brought-up`): the check then counts each unproven
part.

## What a report's clock rests on

Every line of a report says what its `at` (and the run's name, a date too) rests on:

| field | value |
|---|---|
| `clock` | `measured`: somebody set the clock or it was synchronised. `floor`: neither is said, so no stamp of this report is a measured time |
| `clock_source` | only when measured: the mark's first line, or `systemd-timesyncd` |
| `clock_set_at` | only when measured: when, `YYYY-MM-DDTHH:MM:SSZ` |

**The mark**, for whoever sets a root's clock: `/run/clock-measured`, written after the clock is set. Its first
line names the source; its modification time is the when. In `/run`, so gone at the restart; an empty first
line is no mark.

```sh
date -u -s @SECONDS && echo 'the lab machine' > /run/clock-measured
```

Without a mark, `/run/systemd/timesync/synchronized` counts (the mark is said before it). A time from a source
that leaves neither - the kernel's own RTC, another time daemon - reads `floor`.

## The arm64 .debs on a release

For a phone's Debian (trixie) root, an `lpoco-health-vX.Y.Z` release carries these (releases made before the assets
workflow attached them have none):

| asset | what |
|---|---|
| `lpoco-health_X.Y.Z_arm64.deb` | lpoco-health, its generic checks and its systemd units (`packaging/deb/lpoco-health.nfpm.yaml`) |
| `lpoco-console-scale_X.Y.Z_arm64.deb` | the console-scale step and its unit; depends on `kbd` (`packaging/deb/lpoco-console-scale.nfpm.yaml`) |
| `lpoco-restart2_X.Y.Z_arm64.deb` | `restart2`, which restarts the phone into its bootloader by the word; no unit (`packaging/deb/lpoco-restart2.nfpm.yaml`) |

Each has its sum beside it as `NAME.deb.sha256`. The run that attaches them packed them and installed them in an arm64
trixie, by the `osfact-deb-arm64` part of `make land-check` that CI runs. All are ours, 0BSD. neard, which that run
also packs, is not attached: it is upstream's, GPL-2.0-only, and its binary is passed on only with its source beside it
(GPL-2.0 section 3), which the release does not carry.

Fetch them into the folder `device.toml` will name, and check them:

```sh
mkdir -p packages && cd packages
gh release download lpoco-health-vX.Y.Z --repo linux-phone-oco/lab-tools --pattern '*_arm64.deb*'
sha256sum -c *_arm64.deb.sha256
```

Then `device.toml` says which file each package is (osfact's README, "A package that is only a file of the lab"); a
part has to name the package, as `health/suite`, `console/readable` and `boot/mark-and-restart` do:

```toml
[package_files]
dir = "packages"                  # relative to device.toml's folder; a link kept out of git

[package_files.debian.lpoco-health]
file = "lpoco-health_X.Y.Z_arm64.deb"
sha256 = "..."                    # the first word of the file's .deb.sha256
may_be_passed_on = true           # ours, 0BSD

[package_files.debian.lpoco-console-scale]
file = "lpoco-console-scale_X.Y.Z_arm64.deb"
sha256 = "..."
may_be_passed_on = true

[package_files.debian.lpoco-restart2]
file = "lpoco-restart2_X.Y.Z_arm64.deb"
sha256 = "..."
may_be_passed_on = true
```

## The lease a root writes itself: `lpoco-health up` (part health/up)

A phone's default boot has no lab machine beside it, so nobody else renews the lease `lpoco-lease-petter` reads
([`lease-petter/README.md`](../lease-petter/README.md)). With the part `health/up` the root writes it itself while
it is well, and stops when it is not: the lease then lapses and the petter falls back.

A phone takes it with a part of its own, which says its two words:

```toml
for = "..."
needs = ["health/up"]

[[file]]
path = "etc/lpoco-health/up.env"
content = '''
# the petter's --lease file
LEASE=/run/PHONE/lease
# well: exit status 0 of this program. Whoever switches ssh off changes this line.
WELL=/usr/bin/systemctl is-active --quiet ssh.service
'''
```

`WELL` is the one well test: a program by its full path and its arguments, run without a shell; a quote in it is
refused. A unit that must be active is the lab's spelling; a phone with more to ask names a program of its own.

`lpoco-up.timer` beats 1 s after it starts and then every 30 s. A beat runs `lpoco-health up`: the well test, and
when it passes, one line into `LEASE`, the uptime plus 600 s.

| exit | says | the unit |
|---|---|---|
| 0 | written | succeeded |
| 3 | the root is not well: nothing written | succeeded (`SuccessExitStatus=3`) |
| 1 | cannot tell (the declaration, the well test, the uptime or the write): nothing written | failed |

A beat that hangs is ended after 25 s (`TimeoutStartSec=`); the next one runs.

- **The petter's line must take 600 s**: `--lease-ahead` longer than that (surya's default boot: 660). A shorter
  one refuses each lease, which shows only in the petter's log: nothing checks the two where they are put together. A
  lab image with `--lease-ahead 120` is such a line, so the part belongs beside a default boot's petter line.
- **The health check** `root-says-up` (`lpoco-health up check`) passes when the timer runs, its last beat wrote, and
  the lease lies ahead of the uptime: that a lab machine writes the same file does not satisfy it. A beat still
  running is waited for, a few seconds. A root with no `up.env` is skipped.
- **A check that no timer runs which nobody chose** takes this one from the composition: `enable lpoco-up.timer` is
  in the preset file the root is built with (`/etc/systemd/system-preset/50-osfact.preset`).
- **A root that has it never ends by itself.** A lab that wants its phone back stops the timer
  (`systemctl stop lpoco-up.timer`), or what the well test asks about, and the petter falls back within 600 s.
- **Not measured:** the petter's clock counts sleep too, so by its sources a phone that sleeps longer than what is
  left of its lease falls back when it wakes.
- systemd roots only: there is no OpenRC form.

## Did the default come up well from storage: `lpoco-health came-up`

One judge for a start from the phone's own storage, so that no lab writes its own: a plan's check reads its exit
status, a record keeps its one line of JSON ([`schema/came-up.schema.json`](schema/came-up.schema.json), named in the
answer's `$schema`). It writes nothing. Run it on the phone, as root:

```sh
ssh root@PHONE lpoco-health came-up
```

| exit | `verdict` | says |
|---|---|---|
| 0 | `well` | every fact holds |
| 3 | `not_well` | a fact is wrong |
| 4 | `not_yet` | nothing is wrong yet, something has still to happen: ask again |
| 2 | `cannot_tell` | a fact cannot be read |

`refused` names each fact that does not hold, its kind and what was read. A wrong fact outweighs one that cannot be
told, and that one an early one.

| fact | holds when |
|---|---|
| `boot` | the kernel names this start |
| `uptime` | /proc/uptime says how long it has run |
| `root` | `/` is an overlay, and one ext4 filesystem is mounted `ro,noload` on a partition the kernel holds read-only: the root of lpoco-bringup's `[boot.root]` |
| `slot` | only where the phone has `boot_a` and `boot_b`: the booted slot is told, the root is not on the other one, and qbootctl reads its flags |
| `health` | this start's report is healthy (`lpoco-health verdict`) |
| `up` | `lpoco-up.timer` runs, its last beat wrote, and the lease lies ahead of the uptime (the part `health/up`) |
| `petter` | one petter line runs, it reads up.env's lease, `--lease-ahead` is past 600 s, its last kernel-log line says GUARDED, and the uptime is past `--window` |

The booted slot is never qbootctl's `Current slot`: walleye's bootloader cuts slot a's command line before
`androidboot.slot_suffix`, and qbootctl then takes the slot marked active. It is read from that word, from
`root=PARTUUID=0000NNNN-...` (entry NNNN of the root's disk, `system_a` or `system_b`) and from the device tree; what
answers must agree.

A boot inside the petter's window is held whether or not the root writes a lease, so it is `not_yet` until the window
is behind it. On a default boot of `--window 300` that is five minutes after the start.

Shown in a virtual machine (`bringup/tests/root_qemu.rs`) on the kernel's own /proc and /sys, and on made-up phones
(`health/tests/came_up.rs`). Not known: not yet run on a phone; no print of a phone's `qbootctl` is captured, so its
format is read from qbootctl 0.2.2's source; what walleye's and surya's mainline kernels show in /sys/fs/ext4 and
/proc/fs/ext4 has not been read on them.

## Marking the booted slot: `lpoco-health mark-when-well` (part boot/mark-when-well)

On a phone with two boot slots one `set_active` gives one try: the slot has to be marked successful, and only after
something judged the boot. With the part `boot/mark-when-well` the root does it itself: `lpoco-mark.timer` runs
`lpoco-health mark-when-well` every 30 s, and it marks only when `came-up` says `well`. systemd roots only.

**What it writes**: `qbootctl -m a` or `-m b`, never `-m` alone. qbootctl sets the successful bit of the slot in the
GPT entries of **every partition of that slot, in the primary and the backup table** (qbootctl 0.2.2, `gpt-utils.h`,
`g_all_ptns`). A lab's go for a phone that takes the part names this write. A slot that reads successful is not
written. The slot counts as marked only where qbootctl succeeds and the flag reads back, and the read-back sees one
entry: `boot_a`'s or `boot_b`'s in the primary table.

One start asks for the write at most once: before it, a note is claimed in /run in one act, so neither the next beat
nor a hand run beside the timer writes again. A `systemctl soft-reboot` keeps /run, which errs toward not writing.

qbootctl writes disk by disk, so a slot that reads successful after a qbootctl that failed, or whose end was not seen,
is `partly_written`. **Then read the flags from fastboot before any restart**: a restart takes the note away with
/run, and the slot then reads `already_successful`, exit 0, and the health check passes, whatever the other partitions
and the backup tables hold.

Marked means "this start came up well by itself". Whether a new root or boot image stays is still for what compares
and puts back (`promote/`) to say. **The part can mark the slot `promote/` is trying** before promote has compared and
marked it itself: in that time the bootloader's fallback by try count is gone, and a promote run that dies there
leaves the new slot current and marked. A lab's go for a phone with both names it.

"Well" rests in part on a snapshot: the health report is made once, 120 s after the start (and when someone asks),
and only its start is checked, not its age, so a fault that comes later is not in it. The root's beat and the petter
are read as they are now.

**The image has to be the slot's own.** A kernel started from memory (`fastboot boot`) over the same root comes up as
well, and must not vouch for a boot partition that never started. The image's command line carries the word
`lpoco.image=auto`; lpoco-bringup and osfact's image packer put a hash of the image in its place. The mark is refused
unless the word the kernel was started with is the word of the image that `boot_a` or `boot_b` holds now, computed
from what is there. The hash covers the kernel (with its device tree), the ramdisk, the second stage and the command
line; **not** the header's addresses, page size or os_version, nor the AVB footer.

- an image without the word, or packed by a tool that leaves `auto`, marks nothing;
- **stamp images only with lpoco-bringup 0.66.8 or newer.** `image swap` of 0.66.7 and older copies the control's
  word to an image of other content, which would then pass for it: a lab moves its pin first;
- **not told apart: a start from memory of the very image the slot's partition holds.** A lab keeps this rule: no
  `fastboot boot` of the slot's own image while the slot is unmarked - after `set_active`, it would mark a slot that
  never started by itself.

```sh
ssh root@PHONE lpoco-health mark-when-well
```

**Run by hand this writes**, as a beat of the timer does: it marks the slot where the start is well, and restarts past
the deadline where it is not. To look without writing: `lpoco-health came-up`, or `mark-when-well check`.

One line of JSON ([`schema/mark-when-well.schema.json`](schema/mark-when-well.schema.json)), with `came-up`'s answer
in it where the start was judged:

| exit | `outcome` | says |
|---|---|---|
| 0 | `marked`, `already_successful`, `no_slots` | the slot is marked, or there is none |
| 4 | `unmarked` | no verdict of `well` yet, or the booted slot cannot be told |
| 4 | `refused` | well, but the running image is not the slot's, or the slot is unbootable (`qbootctl -m` would undo that) |
| 4 | `restarting` | the declared deadline passed with no verdict: one plain restart is asked for |
| 2 | `failed` | the write does not read back, or was noted already and is not asked again; the note or the restart could not be made |
| 2 | `partly_written` | the slot reads successful and this start's write of it was not seen to be whole: qbootctl failed, or how it ended was not seen |

**The deadline.** An unmarked slot that never comes up well has to be started again, so that the bootloader counts
its tries. Nothing restarts a phone unasked: only a lab's part that declares it does.

```toml
[[file]]
path = "etc/lpoco-health/mark.env"
content = "DEADLINE_S=900\n"     # seconds of uptime
```

Past it, with no verdict of `well` (`not_yet` is none), one `systemctl reboot`. **The deadline must lie past the end
of the health report and past the petter's `--window`**: a healthy root that is slow and still `not_yet` at the
deadline is restarted, in every start, and may spend its tries that way. No restart in a start where a write of the
slot is noted (somebody looks first), where the petter's `--window` cannot be read (no petter runs, or petters with
two lines) or the deadline lies inside it (no start is judged there), where the running image is not the slot's, or
where the booted slot cannot be told. Without the file the health report says `unmarked, no deadline`. Where the
bootloader counts no tries for the slot, the phone restarts at every deadline until someone comes.

**The health check** `boot-slot-mark` (`lpoco-health mark-when-well check`) says the slot and whether it is marked. It
passes on an unmarked slot no write was asked for, since the mark waits for a healthy report. It fails where this
start asked for the write and the slot does not read successful, or reads successful after a qbootctl that failed or
whose end was not seen, and where the slot or `mark.env` cannot be read. A root without the part is skipped.

### Before the part goes on a phone

Each of these is seen on the phone, not assumed:

1. a release that stamps images (lpoco-bringup 0.66.8 or newer) with the lab's pins on it;
2. from our own image started from slot a: /proc/cmdline holds the `lpoco.image=` word and `root=PARTUUID`, and a
   print by `qbootctl` alone, which writes nothing, shows the slot `Bootable 1`;
3. one attended mark, with the other slot successful, and the flags read back from fastboot;
4. before `DEADLINE_S` is set: how long after its start `came-up` stays `not_yet`, measured on the phone;
5. before `DEADLINE_S` is set: that a plain reboot of an unmarked slot with one try left falls back.

### What is not known

Tried on made-up phones only (`health/tests/mark_when_well.rs`).

- nothing here has run on a phone, and no `qbootctl -m` of ours has been read back from one;
- whether a plain `systemctl reboot` uses up a try on walleye: the deadline depends on it, and the one fallback
  recorded (run 39) followed a watchdog reset;
- whether walleye's bootloader falls back to the other slot after a watchdog bite, a kernel panic or a power-off of an
  unmarked slot;
- how many tries a slot gets on walleye: 1 was measured, qbootctl's source writes 7;
- whether a slot read unbootable starts again after a later `set_active`;
- the command line of our own image started from slot a (the image word stands in the header's part, which the
  bootloader hands on first; it cuts the end);
- **to measure**: whether walleye's `androidboot.boottime`, before the cut, tells a start from memory from a slot's.
  In the few captures of google-walleye-lab a slot's start says `AVB:163` to `165` and `2BLE:270` to `327`
  (`procedures/steps/fixtures/android-b-cmdline.txt`, `stage2-run9-new-slot-read.txt`,
  `research/walleye-bootimage/2026-11-23/run8-telnet-debug-read.txt`), a start from memory `AVB:37` or `38` and
  `2BLE` of 2700 and more (`rootfs-boots-run3-read.txt`, `rootfs-boots-run4-read.txt`,
  `research/walleye-bootimage/2026-11-25-c1-run/cmdline.txt`, `2026-12-03-proven-4-run-35/install.log.txt`). It is a
  timing, read from few starts: nothing here rests on it;
- surya has no slots, and has not yet started a root from its own storage.

## Reports carry no addresses

A check says that an address is there, or a count, never the value - an address of any kind, a network's name, a
serial number, a subscriber's or a telephone number. A check of your own keeps to this; `lib.sh`'s `iface_said`
says an interface that is named after its address. `tests/addresses.rs` holds the suite to it.
