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

## What a report was written on

A report is one JSON line per test ([`schema/report.schema.json`](schema/report.schema.json), named in each line's
`$schema`). Every line says what it was written on, so that whoever reads it later can say whose report it is:

| field | value |
|---|---|
| `kernel` | the running kernel's release (`uname -r`) |
| `kernel_version` | `/proc/sys/kernel/version`: the build number and stamp (`uname -v`) |
| `kernel_build_id` | the GNU build id in `/sys/kernel/notes`: it tells two builds apart where release and stamp are the same, as they are for two builds of one day with a fixed `KBUILD_BUILD_TIMESTAMP` |
| `set_sums` | `composition_sha256` and `packages_sha256`, the sha256 of `/usr/share/osfact/composition` and `/usr/share/osfact/packages`: which set the root was made as; `null` where either file is not there |
| `root` | `{"kind": "storage", "partition": …}`: the overlay over a partition held read-only, as `came-up` judges it; `{"kind": "memory"}`: `/` is a tmpfs or the initramfs; `{"kind": "not_known", "why": …}`: neither is shown |
| `cmdline_sha256` | the sha256 of `/proc/cmdline`. A sum, never the text, which can carry the serial number |

The sums say what the root was made as; a package installed on it since does not change them.

`cmdline_sha256` is a fact to read, not one a lab can declare: a bootloader puts words into the command line that
differ at every start (walleye's carries `androidboot.boottime=` timings and the `androidboot.bootreason`).

## The arm64 .debs on a release

For a phone's Debian (trixie) root, an `lpoco-health-vX.Y.Z` release carries these (releases made before the assets
workflow attached them have none):

| asset | what |
|---|---|
| `lpoco-health_X.Y.Z_arm64.deb` | lpoco-health, its generic checks and its systemd units (`packaging/deb/lpoco-health.nfpm.yaml`) |
| `lpoco-console-scale_X.Y.Z_arm64.deb` | the console-scale step and its unit; depends on `kbd` (`packaging/deb/lpoco-console-scale.nfpm.yaml`) |
| `lpoco-restart2_X.Y.Z_arm64.deb` | `restart2`, which restarts the phone into its bootloader by the word; no unit (`packaging/deb/lpoco-restart2.nfpm.yaml`) |

**The health check** `restart-word` (`lpoco-health restart-word check`, part `boot/restart-word`) passes when
`/usr/bin/restart2` is there and executable, and runs nothing. It fails where the root composes the part and has no
such program; a root that was not given it is skipped. It does not say the word reaches the bootloader
([`parts/README.md`](../parts/README.md)).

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

## A phone's day by itself: `lpoco-health day` (part health/day)

Does a phone hold a day by itself: one boot, no hang, memory not leaking, not too hot, the charger doing what it should,
and a way home at the end. A rehearsal of ten minutes and a run of a day differ only in the length asked.

```sh
lpoco-health day start            # or --for SECONDS: marks the start and takes the first sample
                                  # ... leave the phone alone for the length ...
lpoco-health                      # the report, with the day's six lines
                                  # fetch it and /var/lib/lpoco-health/day/samples.jsonl: the next start drops them
lpoco-health day end
```

`lpoco-health day check` prints the six lines alone. The part's `lpoco-day.timer` runs `day sample` every 60 s; a beat
writes only while a day is marked, on the boot it began on, and until the asked length is sampled. What came after the
asked length is not the day's: fetched hours late, the lines read the same. `day start` refuses where that timer is not
active.

**Until `day end`** the lines are in every report, also on later boots, where each says `an earlier boot's day`: a
failed day keeps `lpoco-health verdict` unhealthy. `came-up` leaves the day's lines out: they say nothing of how a
start came up.

**The limits are the lab's**, in `device.toml` `[health]`; the phone is told only those said (health.env, `DAY_*`):
`day_s` (the length, when `start` says none), `day_memory_min_percent`, `[health.day_temp_max_c]` (sensor = degrees
Celsius; a thermal zone's type, an IIO temperature channel as `DEVICE/LABEL`, or a power supply's name, as the samples
name them; a channel with a raw value and neither `input` nor `scale` gives no degrees, so it stays not known),
`day_capacity_fall_max` (points). None has a default. `lpoco-attended` reads `device.toml` through its own
pinned `lpoco-manifest`, which refuses a field it does not know: write these once its pin carries them.

| line | fails when |
|---|---|
| `day-held` | the phone restarted inside the asked length, or gave no sample for more than 150 s of it |
| `day-memory` | MemAvailable fell below `day_memory_min_percent` of the first sample's |
| `day-temperature` | a declared sensor read more than its limit |
| `day-charger-online` | a sample found every supply that says `online`, batteries aside, saying 0 |
| `day-charge-level` | a battery's capacity fell more than `day_capacity_fall_max` points below its first |
| `day-way-home` | the root's own lease (`up.env`, part health/up) had lapsed, or could not be read |

One rule for all six: a limit crossed fails at once; a line passes only when the asked length was sampled and what it
judges was read in every sample; everything else is skipped as **not known yet**, saying what is missing. The health
verdict lets a skip be, so a run that asks for a day **requires six passes**.

Its limits, as they are:

- **A restart** inside the run fails `day-held` where the root's storage survives it. On a root in memory the mark is
  gone with the samples: the lines then say `no mark: the run's start is not known`, which is not known yet, not a
  failure. Nothing on the phone fails such a run: whoever runs the day, on the host's side, fails it by the phone's
  absence.
- **On the cable.** `day-charger-online` and `day-charge-level` hold for a run on the cable; there is no cable-out mode.
- **A sleeping phone takes no samples**, so a suspend shows as a silence: a day is asked of a phone that stays awake
  (part health/awake).
- **The way home** is the lease of health/up, and the lease alone: whether the petter takes it is `came-up`'s to ask,
  not the day's. A phone that writes its lease by a part of its own declares no `up.env`: not known there.

**The files**, in `/var/lib/lpoco-health/day/`: `mark.json` (the boot, the uptime it began at, the length:
[`day-mark.schema.json`](schema/day-mark.schema.json)) and `samples.jsonl`, a line a sample
([`day-sample.schema.json`](schema/day-sample.schema.json)). A sample is what the kernel says, in its own names and
units: the boot, the uptime, MemAvailable, the first line of `/proc/stat`, the seconds left of the lease, each thermal
zone, each IIO temperature channel, each power supply's `type`, `online`, `status`, `capacity`, `temp`, `voltage_now`
and `current_now`, and the sampler's own CPU time. No serial, model or maker is read, and a paired device's battery
(`scope` `Device`, named by its address) is left out.

**Not yet seen on a phone:** all of it has run only on made-up phones. In particular walleye's IIO temperature files
(their names are from the driver, `qcom-spmi-rradc.c`), a charger that says offline on one of our roots (captured only
under Android), a battery whose capacity falls, the timer under systemd, and what the sampler costs.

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

## A shutdown that ends in time: `lpoco-health shutdown-bound` (parts shutdown-ends/sysrq and shutdown-ends/watchdog)

A `systemctl reboot` or `poweroff` from a root on storage ends in the kernel's `device_shutdown`, where a driver's
`.shutdown` that never returns leaves the phone standing until a watchdog bites, or until its battery is empty. Two
legs end it, two parts in the debian distribution (`osfact/distributions/debian/parts/shutdown-ends/`: they place what
only systemd reads). A root takes either without the other. Both place the one check script
([`suite/lpoco-shutdown-bound.check.sh`](suite/lpoco-shutdown-bound.check.sh)), which the package does not ship: a root
with neither part carries no such line. A part cannot state a version, so an lpoco-health from before the verb (0.66.9
or older) is caught by that script instead: it fails `shutdown-bound`.

| part | what ends the hang | rests on | seen to end one | ends |
|---|---|---|---|---|
| `shutdown-ends/sysrq` | a process left by a shutdown hook writes to sysrq | userspace running during `device_shutdown`; `CONFIG_MAGIC_SYSRQ` | walleye: sysrq `b` ended a hung `ipa_remove` once, on 7.2.2 | a reboot and a poweroff |
| `shutdown-ends/watchdog` | the hardware watchdog's bite, at `RebootWatchdogSec` | the bite resetting the phone; a time the driver takes | surya, 2026-12-25, a shutdown hook that held the restart 60 s: gone at 29 s with it, 63 s without | a reboot only |

### The sysrq leg

**How**: the part places the hook `/usr/lib/systemd/system-shutdown/lpoco-shutdown-bound`
([`suite/lpoco-shutdown-bound`](suite/lpoco-shutdown-bound)) and `/etc/lpoco-health/shutdown-bound`. The hook runs
`lpoco-health shutdown-bound arm VERB`. It forks a process that stands alone (no input or output of its caller's, its
pages held in memory) and returns at once. That process waits until the other hooks are done too, and systemd-shutdown
goes on to reboot(2). A shutdown that ends by itself is the kernel's clean one, and the process goes with it.

**It arms only while the system shuts down**: where PID 1 is not systemd-shutdown (by `/proc/1/exe`, also when that
program was replaced on disk; by `/proc/1/comm` where the link cannot be read; not at all where neither can), the verb
says so, fails and writes nothing. Run by hand on a running phone it would otherwise restart it under its users.
`LPOCO_HEALTH_ROOT`, which the tests use to run the hook on a made-up root, is in the shipped binary and hook too: with
it, the trigger, the logs and `/proc/1` are that root's files. It cannot switch the check off for the real trigger: a
trigger that lies on procfs, however it was reached, is armed only on the word of the real `/proc`.

Where the start still stands after the bound:

| verb | at the bound | 10 s after | said on the kernel log |
|---|---|---|---|
| `reboot` | sysrq `s`, 1 s, sysrq `b` | | `FIRED ... key=b` |
| `poweroff` | sysrq `s`, 1 s, sysrq `o` | sysrq `b` | `FIRED ... key=o`, then `key=b`: the poweroff ends as a restart |
| `halt`, `kexec` | nothing is armed | | |

**The bound** is the file's one number, in seconds, from 10 to 300; the part places 20, the petter's own for a hung
device shutdown. A file that is missing or holds anything else is said on the kernel log and failed by the health
check, and 20 is used: the part places the file, so its absence is a fault, not a choice. It is counted from the end of
all hooks, so it covers only the kernel's end of the shutdown: the services' stop, the unmounts and a slow hook beside
ours are behind it. A test that holds the shutdown in a hook therefore shows nothing of the bound: systemd-shutdown's
own limit on its hooks (90 s) is what ends that, and the restart comes when the hook ends, plus a healthy device
shutdown (walleye, a hook held 60 s beside ours: 63.9 s, research `debian-7-run-80`). Only a hang after the hooks, in
the kernel's device shutdown, is the bound's to end. **The least taken, 10 s, rests on two measurements**: walleye's
device shutdown with its modem's, 3.7 s from the call to the reset (google-walleye-lab, research `proven-8-run-79`),
and 3.9 s from `systemctl reboot` to the host's USB disconnect (research `debian-7-run-80`). Those are two restarts of
one phone on one kernel with nothing hung, so no measured worst case: how slow a healthy shutdown gets is not known, on
walleye or elsewhere. A bound that is too short shows as `ARMED ... bound=N`, then `FIRED` and `sysrq: Resetting` in a
serial log where a clean restart says `reboot: Restarting system`. The hook's armed and fired lines are written at an
error's priority, so a kernel started `quiet` still prints them.

**A root with an exitrd** (`/run/initramfs/shutdown`) is not bounded: the hook arms nothing there and says `UNBOUNDED`,
and the health check fails. systemd-shutdown changes into the exitrd after the hooks, for a teardown of its own: where
that outlasted the bound, `b` would cut it in its writes, and whether what a hook left lives through the change is not
known. So arming would buy nothing to rely on. Neither walleye nor surya has one today, as their labs say; a phone that
gets one needs this decided anew.

### The watchdog leg

The part places `/etc/systemd/system.conf.d/surya-hung-restart-ends.conf` with `RebootWatchdogSec=30s`: surya's own
part as it was proven, its file byte for byte, so surya drops its copy for this one, and with it its own device check
`hung-restart-ends` (until then its report carries both lines). At a restart systemd holds the
hardware watchdog with that time and no userspace is needed for the bite. **At a poweroff or a halt there is none**:
the manager disarms the watchdog there. systemd's default, 10 min, is more than surya's watchdog holds: the driver
refuses it, the watchdog is disarmed, and a restart that hangs then hangs for good.

**Seen on surya** (surya-lab, research `surya-hung-poweroff-seen`), with the test module of
[`hang-shutdown`](../hang-shutdown/README.md) armed: a hung restart, one of one, and a hung poweroff, two of two, were
ended by the watchdog and the phone came back by itself, 28 s hung and gone 29 s after the hook. At the poweroff the
bite was not systemd's: it was the watchdog the lease petter leaves armed. What that does not show: the system was
started from memory, so the petter was that image's and not a written base's; the power key's driver
(`pm8941-pwrkey`) was unbound before the poweroff, and bound it tells the PMIC at a poweroff to switch off when the SoC
resets, so there the same bite may end with the phone off (read in the driver, not measured); the cable was in
throughout; and a restart was not told apart from off and started again by the cable. A hung poweroff is not the sysrq
leg's case either. Nobody tries one unattended on a phone where these are not measured.

The check `hung-restart-ends` reads what systemd holds (`busctl get-property ... RebootWatchdogUSec`) and fails where
that is none, more than the driver's maximum, or not what the drop-in asks while no maximum is told. The maximum is
`/sys/class/watchdog/watchdog0/max_timeout` (with `CONFIG_WATCHDOG_SYSFS`, which neither phone's kernel has now), else
`/etc/lpoco-health/watchdog-max`, a number of seconds a lab's own part may place (surya's `qcom_wdt` holds 32 s at
most). A phone whose watchdog holds less than 30 s places a drop-in of its own, later in name, **and states that
maximum** in `watchdog-max`: without one the check holds systemd's time to the part's 30 s. With the sysrq leg it
takes a bound below that time too. The check does not say that the bite resets the phone: only a hang on purpose
shows that.

### Both together: the order

With the hook at 20 s and the watchdog at 30 s, the hook's `b` comes first. The watchdog counts from just before the
hooks run (systemd-shutdown lets go of it without disarming), the bound from after them, and `b` follows its `s` by a
second: so this holds while the hooks take under 9 s. So **a healthy restart that needs 21 to 30 s of device shutdown
is cut by the hook, not by the bite**; the bite stands behind it for a hang that leaves no userspace to write the key.
The hook's armed line says the order (`bound=20s watchdog=30s ... first while they take under 9s, then the bite`, or
`the bite comes first: the bound is not below the watchdog's time`), from `WATCHDOG_USEC` as systemd-shutdown hands it
to its hooks, and without that from what the drop-in asks for a reboot: what is asked, not that the driver took it. A
wrong order is said and armed all the same: a guard behind the bite is better than none. Where a root takes both and
the watchdog leg's line passes, the check `shutdown-bound` fails on a bound that is not more than a second below the
watchdog's time.

### What was read for it

The versions read: **systemd v257.9** for systemd's part, and walleye's kernel tree, `int/walleye/proven/v7.3/6`, for
the kernel's (items 2, 3 and 5's `watchdog_release`). The QEMU run had another systemd, and another kernel: what it saw
of these claims is said under "Shown, and not known".

1. **systemd-shutdown's order** (systemd v257.9, `src/shutdown/shutdown.c`, `src/shared/exec-util.c`; systemd-shutdown(8)).
   It is PID 1; it syncs, sends every process SIGTERM then SIGKILL, unmounts or remounts read-only what it can, and
   detaches swap, loop, MD and DM. Only then it runs the hooks, in parallel, each with the verb, from a process of its
   own that waits for them all (90 s at most) and ends: the one our process waits for. No second kill follows: what a
   hook forked lives on. It syncs once more and calls reboot(2). Where an exitrd is at `/run/initramfs/shutdown` it
   changes into that first.
2. **Userspace runs while reboot(2) is in `device_shutdown`** (linux, walleye's `int/walleye/proven/v7.3/6`:
   `kernel/reboot.c` `kernel_restart`, `drivers/base/core.c` `device_shutdown`): the tasks are not frozen, only the
   caller is busy. The petter's way back rests on the same (lease-petter/src/way_back.rs).
3. **`/proc/sysrq-trigger`** (`drivers/tty/sysrq.c`): a write there is not masked by `kernel.sysrq`, but there is no
   such file without `CONFIG_MAGIC_SYSRQ`; the hook then says `UNBOUNDED` and the health check fails. `b` is
   `emergency_restart()`: no `device_shutdown`, no notifiers. `o` is `kernel_power_off()`, which runs
   `device_shutdown` again and, as read, waits on the locks the hung pass holds: hence the `b` after it.
4. **Why `s` first**: `b` does not sync. By the time of the hooks the filesystems are unmounted or read-only and
   systemd syncs again before its reboot(2), so nothing is left dirty in the ordinary run; `s` costs the one second
   and covers a mount that could not be made read-only.
5. **The watchdog** (systemd v257.9): the manager sets `RebootWatchdogSec` for a restart (and
   `KExecWatchdogSec` for a kexec) and gives any other shutdown 0, which disarms it (`src/core/main.c`,
   `become_shutdown`; `src/shared/watchdog.c`), and hands the time on as `WATCHDOG_USEC`. systemd-shutdown closes the
   device without disarming it before it runs the hooks, and the kernel then pings it once
   (`drivers/watchdog/watchdog_dev.c`, `watchdog_release`). A time the driver refuses disarms the watchdog; systemd
   opens `/dev/watchdog0` unless told another, and cannot open one that something else holds. surya's maximum:
   `drivers/watchdog/qcom-wdt.c` and `sm7150.dtsi` at its `fd78d17954a8`.

### Was it fired: the next start

A line of the hook lives only in the kernel's memory, and at that time no filesystem can be written. What can keep it
over a restart is the pstore (ramoops' console and message records). The check `shutdown-bound-fired` reads
`/sys/fs/pstore` and `/var/lib/systemd/pstore` (where systemd-pstore moves them), counts each start by what its lines
say, keeps what it has counted in `/var/lib/lpoco-health/shutdown-bound.fired`, and passes with one line of JSON
([`schema/shutdown-bound-fired.schema.json`](schema/shutdown-bound-fired.schema.json)): `armed` (starts on record;
for those not in `fired` there is no firing on record, which is not that they ended by themselves: a watchdog's bite or
a held key leaves only the same `ARMED` line), `fired`, `poweroffs_ended_as_restart`, and `unbounded` (the hook said
that nothing bounded it). It skips, `not known`, where the kernel has no pstore, or where nothing is held and nothing
was counted. A bite of the watchdog is not counted here.

**A firing does not fail the health report**: the bound did what it is for, and a failed line would keep the slot from
being marked over a shutdown that is past. So a healthy shutdown that the bound cut shows only as a `FIRED` line
counted at the next start, and only where the pstore survives that restart. Where it does not, it is not seen at all;
**on walleye that is not known**.

**What the counts are not**: they are the least there were. A kernel that hard-resets its memory, a power loss, or a
`poweroff` that sysrq `o` did end leaves no record, and such a start is not counted at all. No note written before the
unmounts would help: after it, a clean poweroff and a key press look the same as a restart by this bound. They add up
only as far as the root keeps its writes: on a root whose writes go to memory (the storage root's overlay), each start
counts the one before it, and who reads the reports adds them.

The check `shutdown-bound` says whether the next shutdown is bounded: it fails where the hook is not executable or is
missing, where there is no `/proc/sysrq-trigger`, where the bound's file is missing or refused, under an exitrd, on the
wrong order with the watchdog, and at the start that first finds an earlier shutdown said `UNBOUNDED`. A root that takes
only the watchdog leg is skipped on this line and the count's. Where the pstore's records or the count kept of them
cannot be read, both lines fail, `not known`: what was not read is never a pass.

### Shown, and not known

Shown: on made-up roots (`health/tests/shutdown_bound.rs`); the two parts composed, the watchdog leg's file equal to
surya's (`osfact/tests/shutdown_ends.rs`); and the sysrq leg in QEMU with the host's systemd-shutdown as PID 1 and a
disk whose driver's shutdown does not return in time (`bringup/tests/shutdown_bound_qemu.rs`: scsi_debug's late flush,
not walleye's `ipa`).

**Seen in that QEMU run** (systemd 262.3, Linux 7.3.9, the build host's): systemd-shutdown runs the hook with its verb
and is the PID 1 the verb asks for; the process the hook left outlives the hooks, so no kill sweep followed them; sysrq
writes from it take effect while reboot(2) hangs in a driver's shutdown; at a poweroff `o` did not end the hang, the
`b` after it did; and a `WATCHDOG_USEC` given to systemd-shutdown reaches the hook (the test's init gives it, no manager
did).

**Read only, seen nowhere**: that systemd disarms the watchdog at a poweroff or a halt, and that the manager hands
`WATCHDOG_USEC` on (v257.9). The watchdog leg is not run in QEMU: surya's hang on purpose is its proof.

**Seen on walleye** (google-walleye-lab, 2026-12-28, a root with `shutdown-ends/sysrq` and the bound at 20, started
from memory, timed on the host from `systemctl reboot` to the USB disconnect): a healthy restart took 3.9 s (research
`debian-7-run-80`); with a test module whose shutdown does not return, loaded so that the hang is inside
`device_shutdown`, the restart came after 24.3 s (research `debian-7-run-81`), where an unbounded one does not come.
In that start the lease petter held `/dev/watchdog0` until systemd-shutdown's kill sweep ended it, and never closes a
watchdog it holds; with a hook held 60 s no watchdog bite was seen in those 60 s (`debian-7-run-80`). Why not is not
known: that systemd takes over or disarms the watchdog there is read from its source, not seen. So in a start from
memory the petter's watchdog is not to be counted on behind a hung shutdown.

Not known, only a phone can show it:

- walleye: the `ARMED` and `FIRED` lines themselves, which a start from memory that ends in Android cannot hand
  back, so that the 24.3 s was the hook's `b` rests on its timing; and a hung poweroff;
- walleye: whether a `qcom_wdt` bite resets it at all, so it takes the watchdog leg only after a trial shows that;
- surya: a hang inside `device_shutdown` itself, and a hung poweroff (the watchdog leg does nothing there);
- both: which watchdog is `/dev/watchdog0` where a PMIC watchdog is there too.

Not covered: in a privileged container whose own PID 1 is systemd-shutdown, the verb's check passes and the trigger is
the host kernel's.

### Before the part goes on a phone

For `shutdown-ends/sysrq` on walleye, each to be seen on the phone; none wholly yet, and what a start from memory has
shown is said at each:

- on 7.3, sysrq `b` ends the hung `ipa_remove` (seen once, on 7.2.2: google-walleye-lab, research
  `walleye-modem-way-back-slow-read-reboot-f-hangs-with-ipa`; on its present kernel the hook ended a test module's
  hang in `device_shutdown`, research `debian-7-run-81`; the `ipa` hang itself not yet);
- ramoops keeps the `ARMED` and `FIRED` lines across that `b` (research `walleye-pstore-warm-reset-how-it-stands`):
  where it does not, `shutdown-bound-fired` says `not known`;
- a healthy reboot and a healthy poweroff each log `ARMED` and never `FIRED`, and from that line to the reset or the
  power off take well under the bound: measured, and the figure written here (a healthy reboot: 3.9 s on the host's
  clock, research `debian-7-run-80`; its `ARMED` line not read, a poweroff **not measured yet**);
- the installed lpoco-health has the verb (a release after 0.66.9): the check prints its lines and
  `lpoco-health shutdown-bound check did not run` is not among them.

## Reports carry no addresses

A check says that an address is there, or a count, never the value - an address of any kind, a network's name, a
serial number, a subscriber's or a telephone number. A check of your own keeps to this; `lib.sh`'s `iface_said`
says an interface that is named after its address. `tests/addresses.rs` holds the suite to it.
