---
what: the lpoco tools - bringing up and testing Linux phones, not tied to one device
kept by: orchestration; its lab-tools builder lands here, one backlog item per run
records in: linux-phone-oco/docs (tad q backlog --project lab-tools)
branches: builder/WHAT, one change each, deleted when landed; release PRs are release-plz's
project map: linux-phone-oco/docs MAP.md
---

# lab-tools

Tools for bringing up and testing Linux phones, not tied to one device: each takes what any phone
gives (a WAV recording, a log) and does the work on the lab machine, so a new device needs no
toolchain of its own. Surya (Xiaomi POCO X3 NFC) is the first device they serve; the flows that use
them live in its lab (linux-phone-oco/surya-lab).
## Map

| folder | what it is |
|---|---|
| `lpoco/` | `lpoco`, the one front door: `lpoco NAME` runs `lpoco-NAME` |
| `devlab/` | `lpoco lab`: reach a phone, flash, try a kernel once, its keeper's lease, long jobs |
| `manifest/` | `device.toml`'s types and JSON Schema, read by every program |
| `health/` | `lpoco-health`, the suite the phone runs on itself, and the generic checks |
| `bringup/` | `lpoco bringup`: boot images made, read and checked; device-tree checks |
| `attended/` | `lpoco attended`: a procedure as named steps that each stop the run |
| `host/` | `lpoco host`: the lab machine prepared from declarations |
| `layer/` | `lpoco layer`: a phone's device layer packed as distribution packages |
| `tone/` | `lpoco tone`: a test tone made, and found in a recording |
| `osfact/` | osfact (os-factory): one distribution built for one device from parts - the device's declaration, the distribution file and the parts composed into the image; depends on no lpoco crate, extractable (its own docs/) |
| `text-tidy/` | `text-tidy check`: tracked text holds only stand-ins for hardware and network addresses, IMEI and serial numbers, named by file, line and kind, never the value; `text-tidy mask` puts the stand-ins in, the same value the same stand-in on one lab machine. What it refuses and what it does not catch: `text-tidy/README.md` |
| `image-set/` | `image-set.json`, the files one run of osfact made for one device: what crosses from the making of images to their installing |
| `image-install/` | `image-install`: a device's image files put on the device from their set and `[install]`, and the way back; depends on neither osfact nor any lpoco crate |
| `parts/` | osfact parts shared by many phones (data, not a crate): one file is one part, its name its path (`qcom/modem-userland`); a device's own parts are in its lab's `parts/` |
| `ffs-acm/` | phone-side helpers: a serial console through FunctionFS (`ffs-acm`), `restart2`, which restarts the phone into its bootloader (released as a static aarch64 binary with its sha256), and `console-scale`, which sets the console font from the panel's own size |
| `lease-petter/` | `lpoco-lease-petter`, run by a phone's ramdisk: pets the hardware watchdog of the named driver while the boot's window or the host's lease holds, then restarts the phone; released on its own tag as a static aarch64 binary with its sha256 |
| `root-finder/` | `lpoco-root-finder`, run by an image's ramdisk before it enters a root: is there one of ours on the one partition of this name; reads only, answers one declared JSON line, restarts by a word if asked; released on its own tag as a static aarch64 binary with its sha256 |
| `promote/` | `lpoco-promote`: the one procedure that makes a judged candidate a phone's default, the only step of the flow that writes its storage; a lab runs it as a procedure of its own with `[procedures.promote]`; released on its own tag (`promote/README.md`) |
| `packaging/` | the Alpine packages and signed repository key, the lab host's public Arch package; the release conveyor |

One crate per folder, each with its README and CHANGELOG, and `parts/`: osfact parts shared by many phones. Never at the top: run outputs, recordings, worktrees.

## The checks: `make land-check`

CI runs the whole workspace's tests on every pull request and on main. On the lab machine, where a landing waits
for it, the check runs what the change can break (`.github/land-check`, a tool of the checks, never released):
the crates whose files changed against origin's default branch, every crate that depends on them, the
virtual-machine tests always, and the whole workspace as soon as `Cargo.lock`, a crate's manifest, the toolchain,
a file in no crate's folder or anything else it cannot tell apart changed. What cargo's graph does not show -
who reads or runs another crate's files, which tests share a folder or lean on time - is declared in
`.github/land-check/rules.toml`. Test binaries run two side by side, at the lowest priority. Every test is still
built. Its last line says what ran and why; `target/debug/land-check plan` says it without running anything, and
`LAND_CHECK_WHOLE=1` runs the whole.

No test binary runs for ever: one still running at its limit (20 minutes; `[[limit]]` in rules.toml gives a
target another) is ended with everything it started, and the check fails naming it, the limit, how long it ran and
the last lines it said. The other binaries still run. The documentation tests have the same 20 minutes.

The install from the release tags (`lpoco/tests/install_from_tag.rs`) is MOVED, not dropped: it asks about a
release, not about the change in hand. It runs after each release (`.github/workflows/assets.yml`, job
`install-from-tag`: red there turns the Assets run of main red), in CI on every pull request, and in this check
when the install path changes (`[[elsewhere]]` in rules.toml names it).

## devlab (lpoco lab)

One program under two names: `lpoco lab` (the program `lpoco-lab`) and `devlab` run the same code; likewise `lpoco tone` (`lpoco-tone`) and `tone`. The family has one version (`lpoco list`). The old names stay.

The device lab, for any phone: everything it knows about a device comes from the device's
manifest, `device.toml`, in its lab repository (found like cargo finds Cargo.toml, or `--device`).
Secrets and what is learned at run time stay outside repositories: `~/.config/devlab/CODENAME/`
(the password, mode 600) and `~/.local/state/devlab/CODENAME/` (the Wi-Fi address).

    lpoco lab phone find              which address answers (the manifest's, then the remembered one)
    lpoco lab phone sh   < script     commands as the user - on standard input, so no quoting layer
    lpoco lab phone root < script     commands as root
    (sh and root: the output as it comes and the command's own status, below)
    lpoco lab phone put LOCAL REMOTE
    (find, sh, root and put, and suite, health and watch, take --connection NAME: a [connections.NAME] of device.toml)
    lpoco lab phone reboot            reboot, and wait until it answers again
    lpoco lab phone outside-login     what its sshd offers the connection's user, asked from the lab machine: a pass
                                   for the key and no password, and for the connection's key logging in
    lpoco lab flash now IMAGE BOOT    the manifest's fixes baked in, the device tree fingerprinted -
                                   by [fastboot] serial, only where the manifest says writes = true
    lpoco lab fastboot state | getvar NAME | boot now BOOT.IMG | reboot now [--bootloader]
                                   a phone in fastboot, by its serial: read it, boot from memory
    lpoco lab provision now           a freshly flashed phone: packages, files, Wi-Fi
    lpoco lab test | health | watch   its checks; regressions against what worked; after every boot

### `phone sh` and `phone root`: as a command typed by hand

The phone's standard output is passed on as it comes: byte for byte over ssh and adb, line by line over
telnet, which carries text only (from the first line that is not text none is passed on; the script still runs
to its end, and the door says so: `door-failed`).
Standard error is the transport's own. The exit status is the command's own, 0 to 239 and 250 to 255, so a
command's 1 is 1 and a command killed by signal 15 is 143. An ending that is the door's and not the command's
has a number of its own, said on standard error too:

```
  240  no-phone         nothing answers, or the session ended before word that the script began
  241  refused          the login, sudo or adb root said no, or the script names a forbidden word
  242  timeout          --within passed, or a telnet shell stayed silent
  243  cut              the script began and its status never came back
  244  door-failed      the manifest, the words of the command line, or this machine
  249  reserved-status  the command itself exited 240 to 249 (the number on stderr)
```

A command can end with one of these numbers itself (systemd's own statuses run to 242), so with each of the
door's endings the last line on standard error is of one shape, `devlab: door: NAME (NUMBER)`, for example
`devlab: door: cut (243)`; for a command that itself ended with 240 to 249 it names the command's status,
`devlab: door: reserved-status (249): the command ended with N`. That line decides; the number agrees with it.
A status passed through from the command comes with no such line.

`cut` is how a session ends under a phone that restarts: judge what the script did by the lines read before
it. Nothing that ends before the script began is `cut`. The door sends one line before the script (the phone
prints a mark that the script began) and one after it (the phone prints the command's status), each with a
nonce of the run, and takes both marks out of standard output; a line number in an error of the phone's shell
is so one higher. Over telnet a script that ends the shell itself (`exit`) reads as `cut`, and one silent for
5 minutes as `timeout`. A link that dies just as the script begins can lose the phone's word that it did: after
`no-phone`, a script that changes the phone may have run, so look before running it again.

`--within SECONDS` bounds the whole verb from its start: finding the phone, waiting for another change, the
script. At the bound the door ends its session and exits 242, the lines read until then already out. Ending the
session does not end the command on the phone, which may go on, as after a dropped ssh (`timeout` in the script
bounds it there). A command that had ended while something it left behind held the session open keeps its own
status. (`timeout` around the whole `lpoco lab` command says 124, which is also a number a command can say.)

A command that says nothing for minutes is not cut: over ssh the door asks the phone's sshd after 5 s of
silence and gives up after 6 unanswered asks (about 30 s), and sshd answers them whatever the command does.
Over telnet the connection asks the same way (TCP keepalive), so a phone that restarts reads as `cut`. Shown with OpenSSH 10.6 against an sshd on the same machine, not yet with a phone: a command silent for 45 s ran
to its end with its status; a session whose sshd was stopped dead ended as `cut` 32 s later; one whose sshd was
killed ended as `cut` at once.

## The phone checks itself: lpoco-health

`lpoco lab suite put now` puts the health suite on the phone - the lab's checks and manifest as its main has them (devlab's own clone; `--here` takes this clone's, to try a check before it lands): `lpoco-health` - the
runner (a small static Rust program) and the generic checks in `health/suite/checks/` - from
lab-tools' signed repository (its key and repository added to the phone once), then the phone's own
checks from its lab repository and what the manifest's `[health]` expects of this phone. With
`--built-runner` devlab builds the runner (`health/build.sh aarch64-unknown-linux-musl`) in the lab-tools it
was itself built from and copies it with that tree's checks instead, to try what is not released yet;
`--runner FILE` copies a runner built elsewhere. A timer runs the suite 120 s after
every boot; `lpoco lab suite run` runs it now and passes on what the phone says; `lpoco lab suite latest`
reads its latest report. `lpoco lab gather now` brings the reports the phone keeps into the lab machine's
state, `~/.local/state/devlab/DEVICE/reports/RUN.jsonl` (RUN-BOOT.jsonl for another start of the same name: a
phone with no clock stamps two alike), never into a repository, and files their rows into the lab's base;
`lpoco host check` names a phone's stale pieces from the phone's latest of them.

Each check is a small shell file in postmarketOS's test shape that prints `pass|fail|skip TEST
COMPONENT detail`, base layer first (the hardware and the system, no shell in the way), then the
shell layer, then the telephony layer: what costs something to run. A call or an SMS runs at most once a
day (`once_a_day NAME` in lib.sh, skipping with "ran today" after); mobile data (`mobile-data`) runs every
boot over the modem's own interface, about 150 kB, 5 MB once a week for throughput, each run's bytes kept
in the month's ledger (`lpoco-health data`) and skipped once the month has spent the manifest's
`data_budget_mb` (250 by default). Each run is one report on the phone, `/var/lib/lpoco-health/RUN.jsonl`, a line per test
in the shape of the device base's `test_results` (docs' when the lab has no base); an unhealthy run keeps its evidence beside it
(kernel log, errors, failed units) and says what is wrong, in plain words, in the journal. A part the
phone never had working is a `gap` in the manifest, naming the item that ends it (`[health.gaps]`,
`wifi = "walleye-wifi-wcn3990"`): still measured, not ill health; a gap that starts to pass is said.

`lpoco lab judge` says whether a composition is proven. `judge read NAME` runs the suite on the start the phone
is in and keeps what it showed (report, verdict, uptime, mounts, the root's composition file); `judge first
NAME` judges the kept starts of the first N, `judge candidate NAME --against N` those of N+1. Accepted: 3
starts from memory, one read after an hour, the phone's own report healthy with 0 fail, no failure outside a
gap that names its item, no new kernel warning, the composition file as `[images.NAME]` declares it
(`kernel_tag`, `unproven_part`: one change at most; the parts only it needs come with it, and are named with it,
`modem (with qcom/modem-userland)`; a part a proven part needs counts as in the base only where N's kept starts
hold it), the `health` checks of the new part and of what comes with it passing, and no check of N's baseline worse;
then NAME's baseline is written. Each refusal is a `refused:` line, exit 1. `--from-image IMAGE` reads a start
of another image of the same `root_sha256` (the one that holds a boot lease for the hour); `judge discard
NAME` sets NAME's reads aside. Not measured: that a restart was cold.

Another tool asks the judge and never reads its files. `judge accepted NAME` prints one JSON object - `composition`,
`kind` (`root` or `word`), `sha256`, `root_sha256`, `against` (the N it was held to; `null` for the first), `within`
(a word's seconds) and `report` (the file of its longest start's report) - and exits 1 where nothing was accepted or
the image was built anew since, as the manifest says it: whoever writes the image holds its bytes to `sha256`. A
refused judgement sets an earlier acceptance of the name aside.

`judge compare BEFORE AFTER [--expected "IDS"] [--same "IDS"]` holds one report to another and prints `gone`,
`skipped`, `worse` (checks that passed before), `differs` (of those `--same` names, the ones that pass both times and
say otherwise) and `expected` (of all of these, the named ones); exit 1 where one is not expected. A report line
carries no count of its own: a check that passes while what it counted fell is caught only where `--same` names it,
until the checks say their counts in a field.

`judge word NAME --within SECONDS` judges a boot image that enters no root of its own: started from memory three
times, it must leave fastboot and be back in it within SECONDS each time, the bootloader refusing nothing and no slot
flag moving; nothing is written, and on a phone with slots nothing is started while the current slot is not marked
successful. An image with a root of its own is not judged so.

### Keeping a lab phone awake: `lpoco-health awake`

    lpoco-health awake [--once]           hold the kernel wake lock `lpoco-awake` (every 5 s; --once: one step)

The package's unit `lpoco-awake.service` runs it (the device enables it; the package only carries it). The lock is
held **always**, so sxmo's autosuspend, which blocks on it, never suspends a phone on USB (a suspend that completes
while the port blips leaves the idle phone silent). Deliberate suspends (`suspend cycle`) write `/sys/power/state`
themselves and are not held back. With `/etc/lpoco/allow-autosleep` (a battery test) the lock is held only while the
UDC is `configured` or while a gate the manifest names says unsafe: `[health] awake_gates = ["bluetooth-not-up"]`
(hci0 not UP, or an rfkill stuck in D state). A gate the package does not know is named on stderr; with autosleep allowed it is refused (exit 2, nothing held), otherwise the phone stays awake. The lock was `devlab-usb` and the allow file `/etc/devlab-allow-autosleep` before: a phone moving over drops the old file and script by hand.
The suite's check `awake-wakelock-held` reads the lock and the unit, not an installed script.

### One controlled suspend: `lpoco-health suspend`

    lpoco-health suspend plan             what a cycle would do, or why it would refuse - changes nothing
    lpoco-health suspend cycle [--seconds 15] [--settle 2]
                                          one suspend (s2idle) ended by an RTC wake alarm, counted

The device declares in its manifest's `[health]` its **way back** - `suspend_guard`, a command that succeeds while
the phone's watchdog is armed (surya: the kept-armed watchdog) - and the wake sources to quiet for the cycle,
`suspend_quiet` (wakeup files, e.g. a UART's `power/wakeup`, put to `disabled` and put back after, however the cycle
ends), and the services to stop for it, `suspend_stop` (systemd units - surya: `sensorspd` - stopped, in the order named, before the suspend and started again after it, last stopped first, however the cycle ends; the report names them in `stopped` and any that would not start in `not_started`; the plan names them in `stop`). **Without a way back, or with one that is not armed, the cycle is refused** (exit 2, nothing suspended). `--before CMD` and `--after CMD` run a one-off command (`sh -c`) around the suspend - `before` once the services are stopped and ahead of the RTC alarm (it failing refuses the cycle, exit 2), `after` once the counters are read and before the services start again, also when the cycle is refused after `before` ran; an `after` that fails is reported in `hooks` only and does not change the exit code; the report names both in `hooks` - so a probe (dyndbg, irq trace on and off) needs no wrapper. It
reads before and after the SoC's own counters (qcom_stats), the suspend counter, the cpu idle states (cluster states
among them, summed over the cpus) and the wakeup sources, prints one JSON report and keeps it as this boot's cycle
(`/var/lib/lpoco-health/suspend/cycle.json`); exit 0 when the SoC slept, 1 when it did not. The check `soc-sleeps`
`--seconds` is at least 5 (the RTC counts whole seconds); a wake long before the alarm is reported `woke_early`, not slept; a declared source that cannot be quieted is named in `not_quieted`; sources left quiet by a cut-off cycle are put back by the next. `plan` always exits 0: read `would_cycle`. The check `soc-sleeps`
reads that cycle - of this boot, no other - and says pass or fail where it used to skip. The cycle is never part of
a scheduled run: somebody (a keeper) asks for it. Every path lies under `LPOCO_HEALTH_ROOT` (empty on the phone), which
is how the fixture tests run it on a made-up phone.

### Detected conditions and chosen switches

What the phone finds out by itself is a **condition**, worked out at the start of every run by
`conditions/*.sh` (no SIM card, no modem, no network): a check says `skip_on no-sim TEST COMPONENT && exit 0`
and reports "not measured: no SIM card". Nothing is written down - put the SIM back and the next run measures
again. A machine with no `/etc/lpoco-health/health.env` (nothing says what hardware it has: a virtual machine, a
phone that took the package alone) has the condition `no-declaration`: every check that can fail for a part that is
not there, and the keep-awake lock's, says "not measured" instead of failing, and the verdict names the condition
once. With a `health.env` the checks answer as the declaration says.

**The modem at a start.** ModemManager lists a modem only when its initialisation ends, so the modem's condition
and its check ask one settled answer (`lib.sh` `modem_answer`): up to 30 s for a modem that is listed and, where its
state is `failed`, gives a reason. A listed, settled modem is not waited for. A modem still `failed` with no reason
after that fails `modem-registered`, which says how long it waited, and makes no `no-sim` claim.

What somebody *chooses* is a **switch**: `lpoco-health off TEST --reason WORDS [--by WHO]`, `lpoco-health
on TEST`, `lpoco-health list` (tests, switches with who and when, conditions found now), kept in
`/etc/lpoco-health/switches` on the phone and reported as `skip: switched off: REASON (by WHO, WHEN)`. A test
is never off without a reason. From the lab: `lpoco lab suite off|on|list`, and the MCP door's
`health_switch_off`, `health_switch_on`, `health_switches`. The phone's state never goes into docs; docs keep
the hardware's facts and the results. The command line is declared once with argenv (`health/src/cli.rs`).
`lpoco lab suite put now` moves a phone from the old `devlab-health` (reports, month's data ledger, once-a-day
marks) to `lpoco-health` and leaves `devlab-health` as another name of the program.

The package is released by release-plz (a `lpoco-health-vX.Y.Z` tag) and published by the package
conveyor (`packaging/`, `.github/workflows/packages.yml`) at https://linux-phone-oco.github.io/lab-tools/,
for postmarketOS v26.06 (Alpine 3.24): any postmarketOS phone can take it with the lines on that page.
sxmo-utils is not built here any more: surya runs Alpine community's own (its `sxmo-utils-v*` tags stay in history).

`lpoco lab kernel install NAME VMLINUZ DTB MODULES.tgz | try NAME | log | remove NAME` - the safe test-kernel boot (one try by boot
counting, a stalled boot saves its log and falls back to stock), proven on surya.

## The phone for any agent

`lpoco lab mcp` is devlab's door for agents: an MCP server on standard input and output, with the tools
`run` (commands as the user or root, no quoting layer), `put` and `get` (files), `health_report` and
`health_run` (the phone's own suite, with its verdict), `kernel_install`, `kernel_try` (once, falling
back by itself, then the health of the boot it came to), `kernel_status`, and `reboot` (and wait, and
the new boot's health). Each calls what the command line calls.

`lpoco mcp` is the family's one door: the same server, every program's tools under its name - `lab_run`, `lab_put`,
`lab_get`, `lab_kernel_*`, `lab_reboot` (the bare names above still answer), `health_*`, and `bringup_image_info` and
`bringup_image_check` (boot images read and counted against the manifest).

    claude mcp add --scope user phone -- devlab --device /path/to/LAB/device.toml mcp
    claude mcp add --scope user lpoco -- lpoco mcp

## tone

Make a test tone, and find it in a recording - a device's speaker tests its microphone:

    lpoco tone make --freq 1000 --level -20 tone.wav    # gentle: -20 dBFS by default
    lpoco tone find --freq 1000 recording.wav           # JSON; exit 0 when found, 1 when not

`find` measures the frequency by the Goertzel algorithm (Hann window) and compares it with
neighbouring frequencies, off the tone and its harmonics: found means it stands `--min-snr` dB
(20 by default) above them.

On the phone the same crate answers as `lpoco-health tone make|find` (no clap: the runner stays small;
`--raw` makes or reads s16le mono as `pacat`/`parecord --raw` do, `--from`/`--to` keep the seconds where
the tone sounds): a check that plays a tone and listens hands the numbers to this tested code instead of
awk, and reads its JSON line with `json_field` from the suite's `lib.sh`. Analysis that counts, times or
keeps a state joins lpoco-health as a subcommand the same way (decision 2026-11-17-health-checks-shell-and-rust).

Development: `nix-shell` (nixpkgs pinned, as in lab-agent), `cargo test`. The command line uses clap
for now; moving it onto argenv, as lab-agent uses, is a contained change.

## The phone's way, held for agents

`lpoco lab guard tool` is what Claude Code's PreToolUse hook on the lab calls, so that changing the phone
outside devlab is refused when it is tried, not remembered: a Bash command that reaches a phone by ssh,
scp, sftp, rsync or sshpass exits 2, saying why. So does raw `fastboot` with any verb but `devices`, `getvar` and
`help` (and `-w` or `--set-active` with any): it would change whichever phone it reaches. It needs no manifest.

The other ways in are refused where the door has a verb that does the same, and the refusal names it: `telnet`,
netcat and `socat` to a phone's address on its shell's port (22, 23; `nc -z` and `-l` pass), and `adb shell`,
`exec-out`, `exec-in`, `push` and a plain `reboot` to a lab phone's serial, or with no serial named where a lab
phone is reached by adb at all. `adb devices`, `pull`, `logcat` and the rest pass, and so does fastboot's reading.

A line is read by the shell's grammar (ideal-agent's `shell-reader` crate). One it cannot read - a syntax error,
a form the grammar does not take, one nested too deep, one not judged within 8 s - exits 2 as well, naming the
line: what it would run is not known, and it is never let by. So does an event of the hook that cannot be read.

The scripts a line runs are read too: one named to `sh`, `bash`, `zsh`, `dash`, `source` or `.`, one fed to a
shell by `<`, a `*.sh` run as a program, and those they run in turn (three deep, 16 files, 256 KiB each, 3 s).
The same rules apply to the literal words in them. Where a variable stands for the program (`$SSH`) and a phone's
address is spoken of, the guard says so to the agent beside the call - `could not read: the program is a
variable` - and does not refuse; so it does for a script it cannot read.

### What each way closes, and what it leaves open

| | closes | leaves open |
|---|---|---|
| the hook, on the words of a call | the ssh family to a phone's address and raw fastboot, typed: in `sh -c`, `$(...)`, and after `timeout`, `env`, `sudo`, `systemd-run`, `setsid`, `taskset`; telnet, netcat, socat and adb where the door does the same | what stands in a script (next row); a program or address held in a variable; `eval`; a here-document fed to a shell; a program that is none of these; a tool call that is not Bash or Monitor |
| the hook, on the scripts a call runs | the same, where a script says it in literal words | a variable for the program or the address; a script the same call writes or fetches; one run by `make`, `find -exec`, a unit file or a timer; a shell script run as a program with no `.sh` in its name; a program that is no shell script; what stands after a script has run itself again in a network of its own (`unshare -n ... "$0"`), as a rehearsal's does, whose virtual machine has the phone's address there |
| ssh's own refusal (`guard ssh-config`, below), where it is installed | an OpenSSH login from an agent's session to an address devlab has met for a lab phone: from a script or behind a variable too | `-F`, `-J`, `-o ProxyCommand=...` or `ProxyJump=...`; `sudo ssh` and `env -i`, which drop `CLAUDECODE`; the phone by a name or an address devlab has not met; a client that is not OpenSSH, telnet, adb; see below for units and timers |

None of these is a wall: each runs as the agent's own user, and words can walk around words. Only the phone (a key
that runs one command, or a count of its logins) or the lab machine (a sandbox, a firewall, a second user) could
be one; neither is built.

The ways every project shares - no git push to main, no Python, the practices and the inbox at every
session start - are the hooks of the ideal-agent plugin (https://github.com/grenudi/ideal-agent), installed
on the lab since 2026-11-17; devlab keeps only what is its phone's.

### How the phone is reached

`[connection]` says how (decision 2026-11-19-phone-reached-by-its-declared-transport): `transport = "ssh"` (the default: the phone user's password from `PHONE_PASS` or `~/.config/devlab/CODENAME/password`, sudo for root), `"telnet"` (the phone's own shell at `shell_address` (else the first address) and `shell_port`, no login, a script run as it is) or `"adb"` (`adb -s SERIAL shell`, the serial being `[fastboot] serial`, else the first `[[host.gadget]]` serial; `addresses = []` is fine). `login = "key"` (ssh by `identity = "/abs/path"`, a private file of mode 600: `ssh -i PATH -o IdentitiesOnly=yes -o BatchMode=yes`, no password; root is the login itself when `user = "root"`, else `sudo -n`; a missing or group/world-readable identity is refused naming it) may be declared instead of `"password"` for ssh. `login = "password"` (ssh) or `"none"` (telnet, adb) follows the transport and may be left out; a pair that cannot work is refused. `lpoco lab phone sh|root|put` and `lpoco lab suite` go through it: on a device with no login `suite` says `not applicable: device.toml declares no login` (exit 0 for `latest` and `list`, 2 for the rest) and asks for no password. Limits: over telnet and adb `root` is the same shell as `sh` (adb's shell is the phone's `shell` user unless adbd runs as root; a named adb connection with a user other than root goes through `su -c sh`), a script must not exit the shell or read standard input over telnet, and a file is not carried over telnet. Not yet through the transport: `boot_once` by `fastboot boot`.

A phone that boots more than one system declares a connection for each (decision 2026-11-26-a-phone-that-boots-more-than-one-system-declares): `[connection]` stays the default, `[connections.NAME]` (same keys, a plain-word NAME) are the others, e.g. walleye's telnet `[connection]` for its test images and `[connections.android]` with `transport = "adb"`, `user = "shell"` for its stock Android. `lpoco lab phone find|sh|root|put --connection NAME` (and `lpoco lab suite ...`, `health`, `watch`) reaches the phone by that one (a name the device does not declare is refused, a silent one fails saying `connection NAME`); over adb, `root` on a named connection is `adb -s SERIAL shell su -c sh` unless its `user = "root"` (adbd already root); the default connection is unchanged. In a procedure, `phone_on("android")` is that connection and `phone()` the default; the install steps take it as their first argument (`read_slot(phone_on("android"))`).

A phone's addresses are the ones devlab has met: every manifest it loads leaves the addresses of its ways in in
`~/.local/state/devlab/CODENAME/addresses`, beside the Wi-Fi address it learned, and in `adb` there the serial
adb reaches it by. In the lab's `~/.claude/settings.json` (the matcher names `Monitor` too, which runs a command
of its own):

    "hooks": {
      "PreToolUse": [{"matcher": "Bash|Monitor", "hooks": [{"type": "command", "command": "~/.local/bin/devlab guard tool", "timeout": 10}]}]
    }

### ssh's own refusal: `lpoco lab guard ssh-config`

A hook reads the words of a tool call. An ssh inside a script, behind `$SSH`, or in a user unit is not in them.
ssh itself is: `guard ssh-config` prints a stanza for the lab user's `~/.ssh/config`, by which ssh asks devlab
before a login and, for a lab phone and an agent's session, runs a refusal in the login's place. The refusal names
the door's verbs and writes the try down, one line with the time, the phone's codename and the program that ran
ssh, in `~/.local/state/devlab/ssh-tries`; `lpoco host check` says how many it holds (past 64 KiB the older half
goes) and the last, never as a failure.

It prints one of two:

| printed by | whose login to a lab phone is refused |
|---|---|
| `guard ssh-config` | an agent's session: ssh has `CLAUDECODE` in its environment, as every command of the harness and its children do. A person's shells have it not. **A user unit has it not either** (`systemd-run --user`, how walleye's runs 80 and 82 were started), nor a timer an agent set up: those pass. |
| `guard ssh-config --also-without-a-terminal` | those, and any ssh with no controlling terminal, which holds such a unit too. The cost: **a person's own ssh to the phone started with no terminal - a timer, a desktop shortcut, an editor's remote - is refused as well.** |

Neither holds a login that reads another config or none (`ssh -F FILE`, `-o ProxyCommand=none`, as the door's own
does), a client that is not OpenSSH, or another way in (telnet, adb). Without `~/.local/bin/devlab` ssh logs in as
before. devlab installs nothing: whoever declares the lab machine's configuration puts the printed text above any
other `Host` or `Match` block, **once every pin of the door is at a version whose own ssh reads no user's config**.
`guard ssh-config --check` asks ssh (`ssh -G`, which connects to nothing) whether it reads it for every address
devlab has met. For what it refuses it also turns connection sharing off (`ControlPath none`), so that a session
a person left open is not ridden on.

## What must never be touched

A phone's manifest names what harms it to touch, each with what it did:

    [[hazard]]
    path = "/sys/kernel/debug/gpio"
    why = "read while LPASS is idle it stalls the bus and the phone hangs until a person holds power"

devlab refuses any command it carries to the phone - `lpoco lab phone sh|root`, the MCP door - that names
one, saying why; the phone is never reached for it.

`lpoco lab kernel keep NAME now` makes an installed test kernel the phone's default: its entry sorted
ahead of stock with three tries and boot blessing on, so its first good boot is blessed (the default
from then on), and three bad boots in a row put stock back by themselves - the initramfs timeout still
guards each boot. `lpoco lab kernel unkeep NAME now` gives the default back to stock; the kernel stays
installed. One kernel is kept at a time.

`lpoco lab kernel try NAME --dtb FILE` boots installed kernel NAME - its kernel, initramfs and modules -
once with another device tree, as the entry NAME-dt: a device-tree change is one boot, even on the kept
kernel. A try is judged by the entry the bootloader says it booted (LoaderEntrySelected).

## A phone over fastboot

A phone that speaks only fastboot until Linux runs on it (google-walleye), or any phone sitting in its
bootloader, is reached by its manifest's serial - never "whichever phone is in fastboot", as a lab may
hold two:

    [fastboot]
    serial = "FA81N1A00790"   # as fastboot devices lists it
    writes = false            # the default: devlab flash refuses this phone; say true only by a decision
    slot_switch = false       # the default: devlab fastboot set-active refuses; true only by a decision

`lpoco lab fastboot state` says whether it is in fastboot and what its bootloader says of itself (product,
unlocked, slot-count, current-slot, versions); `getvar NAME` reads one. `boot now BOOT.IMG` boots an
Android boot image from memory - devlab writes nothing - reading the slots' flags before, then saying where
the phone went (back to fastboot, Android's adb, Linux on its USB network) and what the flags became: the
bootloader keeps A/B flags of its own and may change them on a failed boot (google-walleye, 2026-11-17: a RAM
boot ended on slot b with slot a unbootable). `set-active now SLOT` changes the active slot (metadata only)
where the manifest says `slot_switch = true`, by a recorded decision only. `reboot now` goes to the active slot, `--bootloader`
back to fastboot. None of them writes a partition or erases. The lease and the hold are the
phone's own (by codename), so one phone's keeper never blocks another's.

## The phone's keeper

One session owns a phone's flow at a time - its keeper, taking up the phone's queue (docs: `tad q
phone-queue`) one change at a time; devlab still holds the phone for every change. `lpoco lab keeper take
NAME` takes the lease (refused while another keeper is live), `renew NAME` as the keeper works, `release
NAME` as it ends, `status` says who keeps the phone. A lease left unrenewed for 90 minutes has lapsed: its
keeper ended or was cut off, and the next one may take it.

Two phones on one host run side by side: no lease of one holds a step of the other. They were held apart from
2026-12-24 (lpoco 0.66.0) to 2026-12-26 on no measured fault: the one overlap before (2026-12-24) and 122 USB logs
show none. A write beside the other phone's boot is not measured; image-install reads its writes back by sum,
`flash` (fastboot) does not.

## A long job: `lpoco-lab job`

A build or a test that must outlive the session that starts it (a kernel build, an image, a sleep test) is a user
unit of the lab's own, `lpoco-job-NAME.service`, made with `systemd-run --user`. The unit's own process holds an
idle and sleep inhibitor for as long as the job runs, so the lab stays awake for the build and nothing else keeps it
awake. systemd is the runner: its journal is the log, a name is claimed once, no daemon, no queue.

    lpoco-lab job start NAME SCRIPT   run the executable SCRIPT (a name already claimed is refused)
    lpoco-lab job status NAME         running since T | finished ok at T | failed (exit N) at T | not found
    lpoco-lab job log NAME            the output of its current run
    lpoco-lab job stop NAME           end it if it runs, and free the name
    lpoco-lab job list                every job and its state

It needs no device manifest. The unit gets the caller's PATH and runs in the directory `start` was called from; a
script that needs more sources it. The user manager keeps its units after logout (lingering is on at the lab).

## lpoco: one front door

`lpoco NAME args...` finds `lpoco-NAME` beside itself or on PATH and runs it, returning its exit code
(`lpoco health latest`). The family is released together under one version (release-plz `version_group`):
a program whose `--version` differs from lpoco's is refused, naming both (`lpoco-attended`, `lpoco-lease-petter`, `lpoco-root-finder` and `lpoco-manifest` are the exceptions: tagged only when they change, at their own version). `lpoco list` shows the
programs found with versions; `lpoco completions SHELL` and `lpoco man` come from the argenv declaration.
Lab-side only: the phone runs `lpoco-health` directly and gets no dispatcher.

## lpoco bringup: boot images on the host

`lpoco-bringup` (run as `lpoco bringup ...`) makes the files that bring a phone up, on the host; devlab puts them
on the phone. First piece, boot images with header v0, the header facts read from the `[boot]` table of the
device's `device.toml` (postmarketOS deviceinfo's words: `kernel_offset`, `ramdisk_offset`, `tags_offset`,
`pagesize`, `cmdline`, `partition_size`, `msm_id`, `os_version`, `os_patch_level`, ...):

    lpoco bringup image pack --kernel K [--dtb DTB] --ramdisk R --out IMG    byte for byte as mkbootimg writes it
    lpoco bringup image check IMG        count it against [boot]: magic, v0, size, offsets, os words, cmdline,
                                         the appended dtb and its qcom,msm-id; exit 1 on a miss
    lpoco bringup image info IMG         the header's facts as a [boot] table
    lpoco bringup image unpack IMG --out DIR

`--device FILE` (or `LPOCO_DEVICE`) names the manifest; `device.toml` in the current folder otherwise. The packer
is proven against mkbootimg by test (`bringup/tests/pack_v0.rs`; ignored unless asked for, `cargo test -- --ignored`,
as the lab machine's land check does: android-tools is in neither `shell.nix` nor CI). Swap, initramfs and the rest
are their own items.

An image that brings one root part up says so: `[images.NAME] unproven_part = "ufs"` (a part name as osfact reads
it, `qcom/modem-userland` too; anything else is refused when the manifest is read). Its root is the device's proven
`[[composition]]` plus that part with no run yet (decision 2026-12-01-bringup-on-the-composed-base, point 1); the key
goes when a run proves the part and it enters `[[composition]]` with that run. A part it needs that no other part of the
root needs comes with it, unproven too, and is one change with it: the key names the part on top (the rule:
`osfact/src/brought_up.rs`). Asked through the library
(`Manifest::parse(..)`, `images.named[NAME].unproven_part`) or in a procedure (`dev("images.NAME.unproven_part")`, which ends the run on an image that names none);
no lpoco program acts on it yet, and that the part is absent from `[[composition]]` is not checked here (osfact alone
reads that table). Proof: `manifest/tests/image_unproven_part.rs`.

An image names the sum of its root beside its boot image's: `[images.NAME] sha256` is the boot image's, `root_sha256`
(64 lowercase hex digits; anything else is refused when the manifest is read) is the sha256 of the root image
`osfact pack now --image NAME` packs for it - `OUT/SHA12/rootfs.img`, the raw ext4 image file as it is (uncompressed, not in
Android's sparse-image format), the file a `[[install.step]] write = "rootfs"` puts on its partition. Not the sum of
`root.tar.gz` (the root a boot from RAM pushes). The pack refuses a root of another sum, naming the image and both
sums, and its dry run names the declared sum; where none is declared it says the sum is not declared. A lab's check
of a plan ties the plan's root to this key, not to a file of the lab. Asked through the library
(`images.named[NAME].root_sha256`) or by osfact (`osfact::declaration::check(..)?.root_sha256(NAME)`: one type,
`Sha256Word`, for both readers). Proof: `manifest/tests/image_root_sum.rs`, `osfact/tests/pack_root_sum.rs`.

### lpoco bringup initramfs init: the bring-up init, and the programs it starts

    lpoco bringup initramfs init [--device device.toml] [--out FILE] [--net N]

writes the initramfs's `/init` from the device's `[boot.gadget]` (the USB gadget: ACM or FunctionFS console, ECM,
RNDIS, DHCP, telnet; no telnet and no serial shell with `[boot.gadget] shell = false`, `bringup/README.md`). A program
the device wants running in that image is declared, not written into an init of its own:

    [[boot.start]]
    after = "my-module"                      # optional: a module of the image's /modules.list
    run = ["/bin/program", "--window", "180"]
    on_exit = "restart"                      # or "nothing"; no default

The init starts each in the background and knows nothing of what it is for. In order: it mounts /proc, /sys and /dev
(and the rest); it loads /modules.list, starting each program with `after` once insmod has loaded that module (in any
folder, compressed or not, `-` and `_` alike); it starts the other programs in the order declared; only then does it
raise the gadget and wait (for the controller, for usb0, for ever). A module of an `after` that the list did not load
(not named in it, its insmod failed, built into the kernel) is said, and its program is started after the list, so a
program is never silently left out.

`run` is an argument vector, not a shell line: its first word is an absolute path, each word reaches the program as
written, and none holds a control character. When it ends, `on_exit = "nothing"` does nothing, and `"restart"` says
so in the kernel log and restarts the machine without a device shutdown (the order, and why: `bringup/README.md`).

The program must be in the ramdisk: `lpoco bringup initramfs build` refuses, before it writes anything, a spec whose
`/init` starts a program that is not a file that can be run there (a `file` line with an execute bit, in a folder the
spec declares, or a `slink` that leads to one; busybox's applets, made when the init runs, need a `slink` line).

Without `[[boot.start]]` and `hand_over` the init is the one it was. Proof: `bringup/tests/start.rs`, and
`bringup/tests/start_qemu.rs` (the init booted in QEMU on the host's kernel).

### The init hands the phone over to a root

    [boot]
    hand_over = true

With it, `switch_root ROOT COMMAND` in the image's shell (telnet, serial) asks the init, which is PID 1, to hand
over to the root mounted at ROOT; the programs of `[[boot.start]]` live on. What it asks of a root, what it ends and
moves, and what the line answers: `bringup/README.md`, "Handing over to a root".

### lpoco bringup image ensure: an image by its sha256, from a store or a recipe

    lpoco bringup image ensure NAME [--device device.toml] [--cache DIR] [--seed DIR] [--source DIR] [--dry-run | --rebuild]
    lpoco bringup image ensure --rebuild --changed-since REV [--device device.toml] [--source DIR]

Prints the Nix store path of `[images.NAME]` (its `sha256` and the file name of its `path` give it a fixed-output path:
`nix-store --print-fixed-path`). In the store: done. Else `nix copy --from` the file:// cache `--cache` (or
`LPOCO_IMAGE_CACHE`). Else a file under `--seed` (`LPOCO_IMAGE_SEED`) whose sha256 it is is taken into the store - how a
hand-built image enters once. Else it is built from `[images.NAME.recipe]` in Nix's sandbox as a fixed-output derivation
whose `outputHash` is the declared sha256, so Nix refuses a build that is not that image, and the result is copied to the
cache. A recipe is another image of the manifest with inputs swapped in, each named by its file's sha256:

    [images.z21]
    path = "images-z21/boot-z21.img"
    sha256 = "bdc0a891..."
    [images.z21.recipe]
    control = "z20"            # [images.z20] declares its sha256
    dtb = "f9f2ca5d..."        # also kernel, ramdisk (sha256 of the file), cmdline (text)

The derivation (`bringup/src/ensure.nix`) builds `lpoco-bringup` from `--source` (`LPOCO_SOURCE`; this version's release tag
from GitHub when none) with nixpkgs pinned in `nixpkgs.nix` (the pin `shell.nix` uses too) and runs `image swap`. The AVB footer
is osfact's own, moved from lpoco-bringup (`osfact/src/avb.rs`, held byte for byte to avbtool 1.4.0's by `bringup/tests/avb_native.rs`): the sandbox runs no avbtool
and no Python. Proof: `bringup/tests/ensure.rs` (its tests need nix, and avbtool, which makes its control: ignored
unless asked for, run with `cargo test -- --ignored`); measured on the lab 2026-11-23 for walleye's z21 from z20 and
its dtb.

`--rebuild` proves a declared sha256 against its recipe (decision 2026-11-24-a-recipe-sha-is-proved-by-a-rebuild): it
builds the recipe in the sandbox as a plain derivation, ignoring the store, the cache and the seed (the recipe's inputs are
still found by their sha256; `nix-build --check`, no substituters), and fails unless the result is the declared sha256, naming the image and both. It publishes
no image and is refused with `--dry-run`, and a kernel build name is refused. Each input (control, kernel, dtb, ramdisk) that is an image with a recipe of its own is rebuilt first, once, the same way, and fails the run naming itself; one with no recipe (a seed) is said `not proved, it has no recipe (a seed)`, not failed. A lab's CI calls it per image whose recipe or sha256 a change touches; plain
`ensure` serves by sha256 and does not prove it. Proof: `bringup/tests/ensure.rs`
`a_rebuild_fails_a_declared_sha256_the_recipe_does_not_make_though_plain_ensure_passes_it`, and for the inputs `a_rebuild_proves_an_input_that_has_a_recipe_and_names_a_seed_input_as_not_proved`.

`--rebuild --changed-since REV` (no NAME; decision 2026-11-24-image-rebuild-runs-at-land) is what a lab's `make land-check`
calls: it reads the device.toml as git REV holds it (beside the given one, `git show REV:./device.toml`), chooses every
image with a recipe whose sha256 or recipe differ from it (or that REV did not declare), says each as `NAME: changed since
REV (its sha256|its recipe|its control|not declared there), rebuilding`, and `--rebuild`s them in turn, stopping at the first that is not
its declared sha256. None changed: it says so and passes. A revision git cannot read, or one with no device.toml, is refused,
never taken for "nothing changed"; so is one whose device.toml no longer parses. A recipe that names a control whose sha256 changed (or the control's own control) is chosen though its own text is the same. Proof: `bringup/tests/rebuild_changed_since.rs` and `ensure::tests`.

A recipe's `kernel` is a file by sha256; `[kernel_builds.NAME]` makes one from an `int/` tag, and `image ensure NAME` takes
the same ways (store, cache, seed) before building it:

    [kernel_builds.walleye]
    tag = "int/walleye/ufs-off/v7.3/1"
    rev = "41f3b5fd..."          # the commit the tag points at: Nix fetches this, a tag can move
    epoch = 1795421017           # the build's clock (KBUILD_BUILD_TIMESTAMP): the tag's own time
    configs = ["5424de9b..."]    # fragments merged after the defconfig, by sha256 (seeded or cached)
    patches = []                 # diffs applied with patch -p1, by sha256
    targets = ["Image.gz"]       # make targets; output = "arch/arm64/boot/Image.gz"; dtc_flags = "-@"
    sha256 = "..."               # what the build must be: Nix refuses any other bytes

`bringup/src/kernel.nix` builds the tag's commit with the pinned nixpkgs' clang and lld (`LLVM=1`), the user `lpoco`, the
host `lab`, the counter 1 and the clock from `epoch`: the knobs whose absence made hand builds differ (research
image-recipes-how-it-stands, measurement 4). A recipe whose `kernel` sha256 a `[kernel_builds]` row declares gets it built
when nothing holds it. Proof: `bringup/tests/ensure_kernel.rs` (a stand-in tree with the kernel's make interface; the real
tree is measured on the lab and recorded as research).

A program for the phone is a part: `[static_builds.NAME]` makes a static aarch64 binary from a crate at a commit, and `image
ensure NAME` takes it the same ways (store, cache, seed) before building it. `--rebuild NAME` builds it again, ignoring
those, runs `nix-build --check` on it and fails unless it is the declared sha256:

    [static_builds.walleye-reboot]
    repo = "https://github.com/linux-phone-oco/google-walleye-lab.git"
    rev = "41f3b5fd..."          # the commit the crate is read at (on a branch or tag of the repo): a tag can move
    crate = "tools/walleye-reboot"  # the folder with its Cargo.toml and Cargo.lock; "." when none
    bin = "walleye-reboot"       # the binary the crate builds
    sha256 = "..."               # what the build must be: Nix refuses any other bytes

`bringup/src/static.nix` runs the crate's unit tests first (a failing one stops the build), then builds it for
`aarch64-unknown-linux-gnu` with `+crt-static` and `-Zbuild-std` (the std library from the pinned toolchain's own source),
the crates vendored from the crate's `Cargo.lock`, the paths remapped, and the store paths the static glibc carries
overwritten in place, so the file refers to nothing. The result is a plain, non-executable file: the ramdisk that packs it
gives the mode. A failure names the part. Proof: `bringup/tests/ensure_static.rs` (a stand-in crate; the compiler, std and
linker are the real ones). Whether the ramdisk that packs such binaries is itself a recipe is not decided here (backlog).
Limits, measured by reading nixpkgs' `importCargoLock`: the crate is a standalone one (its own `Cargo.lock`; not a member of
a workspace), with crates.io dependencies only (a git dependency fails offline, loudly, naming the part). `--rebuild
--changed-since` chooses images only: a part is proved by naming it (`image ensure --rebuild NAME`). A bump of the
`nixpkgs.nix` pin changes the bytes, so every declared part sha256 is re-proved then. Not yet measured: a real crate with
dependencies, LTO and `panic = "abort"` (walleye-reboot) - the first lab run of `--rebuild` on it is the proof.

A program that is not a crate (busybox is C) is a part of the other form: `nixpkgs` names a package of the pinned `nixpkgs.nix`
(its `pkgsCross.aarch64-multiplatform.pkgsStatic` set) and `bin` the file of its `bin/` that is the part, with no `repo`, `rev`
or `crate` beside it (the manifest refuses a second source). The file is copied, its one store path overwritten as above, and
held to the declared `sha256` the same way; `--rebuild` proves it the same way:

    [static_builds.busybox]
    nixpkgs = "busybox"          # the pinned nixpkgs' static aarch64 busybox (1.37.0, musl at the pin of 2026-11)
    bin = "busybox"
    sha256 = "7593d31b..."       # busybox's own bytes, as Nix measured them; a pin bump changes them, as for a crate

Proof: `a_part_of_a_nixpkgs_program_...` in `bringup/tests/ensure_static.rs`. This is not walleye's `build-busybox.sh` (1.36.1,
glibc, a defconfig): the ramdisk's busybox changes with the declaration, and walleye adopts it in its own item.

### lpoco bringup kernel: a phone's test kernel from its named list

    lpoco bringup kernel assemble LIST --lists kernel/topics.toml --repo CLONE --records DOCS[:LAB] [--reproduces COMMIT]
    lpoco bringup kernel publish TAG --repo CLONE [--device device.toml]

`assemble` runs the record checks lab-tools owns, then git-rhizoid's `rhizoid assemble` (which does the merging, rerere
and tagging: decision 2026-11-23-structure-git-flows-run-on-rhizoid) and prints its JSON report. A topic or backport
branch with no upstream-item row (`tad q carried`, run in each base `--records` names - `DOCS:LAB` as in PATH (so no path holding a `:`), since a carried row lives where its work was done, docs or the device's lab base: decision 2026-12-03-a-carried-topic-s-upstream-item-row-lives-where; an item two bases carry ends 2 naming both), a commit with no `TAG(item):` subject, or one whose
tag disagrees with its item's state is named and the run ends 1 before rhizoid starts. A frozen list names `archive/NAME` branches (the series as an image was built on it): their name carries no item, so each commit's subject is checked against the carried items (a branch with no commit over the base is refused: nothing says what it carries). `--reproduces COMMIT` (or `LPOCO_KERNEL_REPRODUCES`) asks rhizoid that the tag's tree equal COMMIT's; the verdict (`reproduces COMMIT: equal`, or `differs in` and the paths) is printed after the report, and a difference ends 1, and a comparison asked for and not reported ends 2. `publish` pushes `TAG` to `origin` and
ends rhizoid's worktree for it (`--done TAG --force`) only when an `[images.NAME] kernel_tag` of the manifest names it; else it
ends 1 and pushes nothing. `--rhizoid` / `LPOCO_RHIZOID` and `--tad` / `LPOCO_TAD` name the programs. rhizoid is a host tool of
the lab (`lab.toml`); it is not installed by hand, and `lpoco host` cannot yet install a cargo-built tool at a pin.

#### kernel propose: a topic enters a device's proven list through four gates

    lpoco bringup kernel propose LIST --topic BRANCH --lists kernel/topics.toml --repo CLONE --records DOCS[:LAB] \
        --build PROGRAM [--health FILE] [--device device.toml --image-name NAME]

Decision 2026-11-29-walleye-kernel-work-in-topics-one-proven-list, point 2. The topic (a new entry, or an entry set back to
`trying` so its new tip is taken) is put in a scratch copy of the list, then: (1) the record checks of `assemble`; (2) rhizoid
assembles the list into the next tag N+1 - a conflict names both topics and the paths, and its merge-in-progress worktree is
removed; (3) `--build` (`LPOCO_KERNEL_BUILD`: kernel, dtbs, dtbs_check, W=1) runs in rhizoid's worktree - a non-zero exit is
refused with the last lines it printed; (4) `--health` is the keeper's results of booting that image, a csv `check,result,run,tag`
with one `pass` or `fail` row per proven part, all of one run and all naming the tag N+1 that was booted (a stale file proves nothing); none yet proves nothing. Any refusal ends 1, deletes the tag
N+1 and ends its worktree, and leaves the lists file and device.toml untouched. All four passing: the topic's entry is written
`known-good` with `test_run` the run id and `tested_commit` the commit rhizoid assembled (rhizoid takes known-good only with
both), the tag stays, and `--image-name` names it as that `[images.NAME] kernel_tag`. Queueing the boot for the keeper and
reading its results are the walleye lane's (backlog google-walleye-lab walleye-proven-list); this program takes the results
as a file. Proof: `bringup/tests/propose.rs`; rhizoid's reports there are captured (`tests/fixtures/rhizoid`).

## Install on a lab host

From the release tags, with cargo; the family has one version, so the tags of one release agree:

    cargo install --locked --git https://github.com/linux-phone-oco/lab-tools --tag lpoco-v0.2.0 lpoco
    cargo install --locked --git https://github.com/linux-phone-oco/lab-tools --tag lpoco-bringup-v0.2.0 lpoco-bringup

`lpoco --version` is the tag's version and `lpoco list` shows bringup. Proof: `lpoco/tests/install_from_tag.rs`
installs the newest release into a clean root and checks both, and that bringup refuses a wrong pin.

## lpoco layer: a phone's device layer as packages

`lpoco-layer` (run as `lpoco layer ...`) packs the `[layer]` of a device's `device.toml` (typed in lpoco-manifest) with
[nfpm](https://nfpm.goreleaser.com), which it needs on PATH (`LPOCO_NFPM` names another):

    lpoco layer pack --manifest device.toml --format apk|deb|rpm|archlinux --out DIR [--pkg-version V] [--kernel-build DIR [--ramdisk FILE]]

Per format it writes `NAME-config` (the `[[layer.file]]` files, the `needs` as dependencies and, for `efi-kernel-install`, `/usr/lib/kernel/devicetree` naming
the first dtb: the same files in every format; dependency tokens written the way the format writes them; a layer that
declares none of these gets no `NAME-config`, and the run says so) and,
`NAME-boot` (a systemd preset enabling the layer's units, not for apk; the initramfs module list as an initramfs-tools hook,
a dracut drop-in or a mkinitcpio drop-in; for apk only the mkinitfs module list, as globs under `/lib/modules/KERNEL`, and a scriptlet adding the feature to `mkinitfs.conf` once, depending on `mkinitfs`). With `--kernel-build DIR` (a finished build: `Image`, `kernel.release`, `dtbs/`, optionally `modules/` = the tree for `/usr/lib/modules/RELEASE`) it also writes `linux-NAME` for arm64: `vmlinuz`, the declared dtbs under `dtb/` where kernel-install reads them, and the modules (a build without `modules/` is packed without any, and the run says so; `modules/` is what `make modules_install` leaves under `lib/modules/RELEASE`, without its `build` and `source` links). It builds no kernel; a missing declared dtb, an `Image` or a release that is not one word is refused. Each package's nfpm config is kept beside it. Proof: `layer/tests/pack.rs`
from fixtures; with nfpm, research `test-layer-apk-and-deb.sh` (docs) passes on a fixture of surya's shape.
The apk carries no `/etc/deviceinfo` and no boot-deploy cmdline file (decision 2026-11-24-plain-alpine-not-nura: plain Alpine reads neither, and a second copy of `[boot]` could drift from the one the boot image script holds).

A layer that boots by `android-bootimg` also gets `NAME-boot` with `/usr/libexec/NAME-bootimg` (appends the first `[layer.kernel]` dtb to the kernel and packs the `[boot]` header with mkbootimg) and the base's trigger that runs it after a kernel install: a kernel-install plugin (deb, rpm), a libalpm hook (archlinux) and, on plain Alpine, `/etc/kernel-hooks.d/95-NAME-bootimg` (nfpm writes no apk trigger, so Alpine's `kernel-hooks` package runs it). That package's trigger runs before kmod's and mkinitfs's, so the hook runs `depmod` and `mkinitfs -o TMP` itself for the image; mkinitfs's own trigger then makes `/boot/initramfs-FLAVOR` from the same inputs. The image lands at `/boot/NAME-FLAVOR.img`; the device tree is read from `/boot/dtbs-FLAVOR`. Proof: `layer/tests/bootimg_containers.rs` (ignored in CI, run by hand with `LPOCO_BRINGUP`; Alpine installs the real linux-lts).

mkbootimg packs the parts as given, so a `[boot]` that declares `kernel_compression` or `avb_footer` gets no such script or trigger (the run says so): its boot image is made when the packages are, on the machine that packs, and a kernel installed on the phone is followed by the new `NAME-bootimg`, not by a rewrite there. With `--kernel-build DIR --ramdisk FILE` (the ramdisk compressed as it boots; it is packed as given) `lpoco layer pack` also writes `NAME-bootimg` for arm64, depending on `linux-NAME`: `/boot/NAME.img`, the build's `Image` gzipped as `kernel_compression` says (an already gzipped one is left alone), the dtb (`[boot]` `dtb`, else the first `[layer.kernel]` dtb) appended, packed with the `[boot]` header and, with `avb_footer`, the AVB hash footer filling `partition_size`. An image that fails `[boot]` (past the partition, a dtb without `msm_id`) is refused, as is a `[boot.hooks] inputs` program, which this does not run. The same inputs give the same image. Nothing here flashes it. Proof: `layer/tests/boot_image.rs`; the device `.deb`s install in an arm64 trixie in CI (`layer/tests/packages_in_containers.rs`, job osfact-deb-arm64).

Vendor firmware is never packaged. For `[layer.firmware]` sources the deb, rpm and archlinux packages carry droid-juicer's entry; the apk (plain Alpine, decision 2026-11-24-plain-alpine-not-nura) gets `NAME-firmware`: `/etc/NAME-firmware/sources` (one `PARTITION ORIGIN DESTINATION FILE LINK` line per file), `/usr/libexec/NAME-firmware` and an OpenRC service `NAME-firmware` (added to sysinit on install, `need dev`, `before modules`) that mounts each partition read-only under `/run/NAME-firmware` and links the declared files into `/lib/firmware/DESTINATION`; a file the partition lacks is named and fails the service after the others are linked. Proof: `layer/tests/firmware_service.rs` (the script run against a fake partition with stand-ins for mount) and `layer/tests/firmware_containers.rs` (ignored in CI: a real ext4 image on a loop device in alpine:3.24, mounted by the real OpenRC service).
Not yet: building the kernel from `[layer.kernel]` tree and tag (the package takes a finished build).

    lpoco layer export --manifest device.toml --out DIR [--pkg-version V]

writes `NAME-VERSION.tar.gz` (the same bytes every time: sorted names, root owner, the time of `SOURCE_DATE_EPOCH` or the layer's last commit): the layer's files under `files/` and a Makefile in Asahi's shape for a distribution's own packager that builds from source. `make install DESTDIR=x` puts the files every format shares; `install-debian`, `install-fedora`, `install-arch` and `install-alpine` add that format's own (the boot glue) and so give exactly its package's file list; a package's post-install (systemctl preset, an initramfs rebuild) is the packager's to run. Nothing only Nura reads (/etc/deviceinfo) is exported: that waits on the author's word. Proof: `layer/tests/export.rs`.

## lpoco host: the lab host prepared from declarations

`lpoco-host` (run as `lpoco host ...`) prepares the machine the lab runs on from two declarations: the lab's own
`lab.toml` (`--lab FILE` / `LPOCO_LAB`; default `~/Projects/grenudi/lab-machine/lab.toml`: `devices` a glob or a list of globs, default
`~/Projects/linux-phone-oco/*/device.toml`; `root` a prefix; `[tools]` each host tool at its pin) and each device's
`device.toml` `[host]` (`modules`, and a `[[host.gadget]]` per `serial` with `access = ["block", "tty"]`).
A top-level `gadget_group = "users"` in `lab.toml` (a group the lab user already holds, so no re-login) adds `GROUP` and `MODE="0660"` to
every gadget rule line beside `TAG+="uaccess"`: access then does not wait on the seat's ACL, nor need the active seat session.
`check` says which group and whether the lab user is in it.
A gadget also declares the host's side of its USB network, checked wherever the manifest is read:

| field of `[[host.gadget]]` | what it is | refused |
|---|---|---|
| `net_name = "lpoco-NAME"` | the host's name for the interface, the same in every port | not 1 to 15 letters, digits, `.`, `_`, `-`; `.`, `..`, a leading `-`; twice in one manifest |
| `net_address = "192.0.2.1/24"` | the host's end of the link: an IPv4 address with its prefix (`lpoco lab provision` shares the lab's connection over a `/24` only) | not a host address; an address the phone declares; outside the subnet of every IPv4 address the phone declares (`addresses`, `shell_address` of each connection); without `net_name` |
| `net_label = "Phone: Vendor Model (codename)"` | what a person is shown for the link | empty, a control character, a backslash, space at its start or end; without `net_name` |

`net_name` gives the interface its stable name (a udev rule by serial, at the next plug-in); `net_address` adds the host's address
on it as a link config for the manager the host runs: a NetworkManager keyfile (`NAME.nmconnection`, its id the `net_label`, else the
name) when `/run/NetworkManager` exists, else a systemd-networkd file (`70-NAME.network`) when `/run/systemd/netif` exists; with
neither, plan says so and the package holds no link config. A phone that declares no `net_name` and `net_address` gets no link config.
Both come with the package (below).
A gadget's `usb_id = "18d1:4ee0"` (vendor:product, four hex digits each) is what the phone shows on the host's USB bus when that gadget is up; `host` does nothing with it, the attended procedures (`wait_for_gadget`) read it.
A device that wants its health watched says `watch = true` in its `[host]` (`devlab-watch@NAME-lab` user unit, enabled and restarted by prepare);
without it no watcher is enabled for it, and an instance already enabled for a device that does not ask is named in the plan and left running.
A lab whose phone has no login is not watched.

**What the watcher does with a boot** (`lpoco lab watch`). It reads that boot's report, brings it to the lab machine at once, and judges which system wrote it
(health/README.md, "What a report was written on"):

- **the phone's own** - the lab declares `[own_system]`, the report shows every value declared there, and its root is on storage. Only this one is told of (the journal and the author's ntfy topic): once when it turns unhealthy or fails another way, once when it is well again.
- **a candidate** - its root is in memory, or it shows another value than a declared one. It belongs to the run that started it: nobody is told.
- **not known** - the report does not say enough (an older lpoco-health, a root with no set composed on it), or the lab declares no `[own_system]`. Nobody is told; `lpoco host check` says it, with its health, where the lab declares an own system and the last boot was such a one.

A message about the own system is held while a keeper holds the phone's lease, and sent when the lease ends - only if the phone is still in that boot and its
newest report still says so. A message the ntfy server does not take is tried again in the same way. What a report was judged to be, when it was first brought,
is kept beside the reports (~/.local/state/devlab/DEVICE/judged): a candidate promoted later never renames a start that has been. `[own_system]` is read from the
lab's main, so write the new system there before it is put on the phone. While the manifest there cannot be read, or declares the table only in part, no
start is the phone's own, and `lpoco lab watch status` says why.

    [own_system]                 # in device.toml; without it no boot is the phone's own
    composition_sha256 = "..."   # sha256sum /usr/share/osfact/composition on the phone's own root
    packages_sha256 = "..."      # sha256sum /usr/share/osfact/packages, the same
    kernel_release = "..."       # uname -r
    kernel_version = "..."       # uname -v
    kernel_build_id = "..."      # a report's kernel_build_id (readelf -n vmlinux): two builds of one release can carry one `uname -v`

**What "own" does not cover.** It says this set, this kernel and a root on storage, not how the phone was started. An image started from memory with the very same
kernel build, entering the own root on storage (walleye's S5 shape), is judged own: the health is that composition's, but a fault of that start's ramdisk or command
line would be told of as the phone's. Each report carries the command line's sum as a fact; it cannot be declared, since a bootloader adds its boot reason and
timings to the line, which so differs between two starts of one system. A mark the own system's init leaves for the report is the open way to close this.
Not covered by a test from end to end: a message held because a keeper holds a live lease, and sent when that lease ends.

**Filing.** Fifteen minutes after the last new boot, every report the records lack is filed through tad, `make land-regen` makes again what follows from them, and
`land` lands it. A lab whose `records/test-run.sql` takes `--system string?` gets every report with `own`, `candidate` or `not_known`; one whose record does not gets
the own system's reports alone, and the rest wait on the lab machine, counted. A try
that fails is made again after 15 minutes, twice as late each time up to 6 hours; from the third in a row `lpoco host check` fails. `check` says "not measured",
not "ok", where reports wait that the record cannot name, or the watcher has not looked for two hours.
`lpoco lab watch status [--json]` says what the watcher last saw and filed and what it could not (host/schema/watch-status.schema.json).

    lpoco host [plan]        the two packages and the values' files, the root commands left to a person, and what of the user's differs; changes nothing
    lpoco host prepare now   install the tools and write the user units, build the package of this lab's values and say the one
                             root step that installs both packages (below); runs nothing as root

    lpoco host check         the lab user opens each declared node that is present; each tool is at its pin; both packages are installed, the values as

                             declared; the phone share is started and stopped by the lab user with no password (the polkit rule's own
                             test) once the phone answers at its address (`[connection]` `shell_port`, else 22: with a fixed address the
                             host's interface is up whether the phone speaks or not), its interfaces found from that address;
                             for each device that says `watch = true`, what its watcher could not do (`lpoco lab watch status`): filing that
                             failed three times in a row fails (never held against a release by `follow`); a last boot of a system not known, reports the
                             record cannot name and a watcher that has stopped looking are said, and fail nothing
    lpoco host revoke        says the line that removes the values package (`pacman -R lpoco-lab-host-values`) and any loose file from before it, for you to run

    lpoco host revoke now    says the command that removes /etc/sudoers.d/lab-agent, the standing grant of earlier versions: refuses unless check
                             passes, the share was measured and the root prefix does not name lab-agent
    lpoco host follow [now]  a family release newer than lab.toml's pin: with no keeper lease held on any phone, install it (release assets, hash checked), run its own
                             `check` and `plan` against lab.toml with the pin moved, and land the pin (a clone, a branch, `land`, signed lab-host-follow);
                             a check that got worse (below) or a plan that lists a new root command puts the previous programs back and lands nothing; without `now` it says what it would do
                             with the family current, an installed `[tools.NAME]` (rhizoid) whose installed copy is not at its pin is installed at once, with no lease taken or waited for (it never drives a phone),
                             and checked (no pin landed: the pin is what moved); a check that got worse puts it and its stamp back; a tool never installed is prepare's

**The host's system files are two packages** (decision 2026-12-12-the-lab-host-s-system-files-are-a-package-its-tools-stay-pinned; split so that what is the same for every lab comes from the signed repository). `lpoco host` runs nothing as root and writes and removes nothing outside the user's own folders.

`lpoco-lab-host` is public and holds nothing of any lab: built from `packaging/arch/lpoco-lab-host/` by `.github/workflows/arch-release.yml` (tag `lpoco-lab-host-vPKGVER-PKGREL`, then the package conveyor) and served from `[grenudi]` ([grenudi/arch-repository](https://github.com/grenudi/arch-repository)), so updates of it come with the system's own.

`lpoco-lab-host-values` holds what is this lab's. `prepare now` does the user's work first (a tool that fails to install holds back no other tool and no unit, no stray is then taken off, and it is named at the end), then builds it from the declarations into `~/.cache/lpoco-host/package/` (folder 0700, file 0600: it holds the phones' serials, so it stays on this machine and is never published). It depends on `lpoco-lab-host`. Both hold files owned by root:

| installed as | mode | package | where versions before the packages put it |
|---|---|---|---|
| `/usr/lib/systemd/system/lpoco-share@.service` | 0644 | public | `/etc/systemd/system/` |
| `/usr/lib/lpoco-lab-host/lpoco-share` | 0755 | public | `/usr/local/libexec/lpoco-share` |
| `/usr/lib/udev/rules.d/70-lpoco-CODENAME.rules` (a phone with a rule: its serial) | 0644 | values | `/etc/udev/rules.d/` |
| `/usr/lib/modules-load.d/lpoco.conf` (a declared module) | 0644 | values | `/etc/modules-load.d/` |
| `/usr/lib/NetworkManager/system-connections/NAME.nmconnection` or `/usr/lib/systemd/network/70-NAME.network` (a gadget with `net_name` and `net_address`) | 0600 / 0644 | values | the same folder under `/etc` |
| `/usr/share/polkit-1/rules.d/50-lpoco.rules` (starts and stops that one unit, for the lab user it names) | 0644 | values | `/etc/polkit-1/rules.d/` |

The profile is 0600 because NetworkManager reads no keyfile that a group or others can open, under `/usr/lib` as under `/etc` (NetworkManager 1.58.1, `src/core/settings/plugins/keyfile/nms-keyfile-utils.c`); it does not watch that folder, so a file put there is listed only after `nmcli connection reload`, which the package's `.INSTALL` runs.

The values version is `STAMP.SUM-1`: `SUM` is 16 hex digits of the SHA-256 of the files' paths, modes and contents, `STAMP` the newest commit time of the declaring files on `origin/main` (a file outside a clone: its mtime), and always later than the installed and the last built one, so `vercmp` reads every change as an upgrade. The same content keeps the version it already has, installed or built. No clock is read: the same inputs give the same bytes, and `plan`, `check` and `prepare now` agree. The file is a gzip tar with `.PKGINFO`, `.MTREE` (so `pacman -Qkk` shows a file changed by hand) and, when it holds a link config, the `.INSTALL`, written by `lpoco host` itself: no `makepkg`, no `fakeroot`. pacman is the only package kind built; a host without it is told so.

**The one root step.** `prepare now` ends with one line to run at a terminal, each command behind the root prefix (`LPOCO_ROOT`, else `lab.toml` `root`, else `sudo`), and the count:

    sudo pacman -S --needed lpoco-lab-host && sudo pacman -U /home/lab/.cache/lpoco-host/package/lpoco-lab-host-values-1700000000.0123456789abcdef-1-any.pkg.tar.gz && sudo rm -f -- /etc/udev/rules.d/70-lpoco-example-phone.rules && sudo udevadm control --reload
    open root steps: 1

The `-S` is there only while the public package is not installed; where pacman finds no such target, update the system first (`pacman -Syu`). Both are installed before anything is taken out. The `rm` names each loose file an earlier version left where a package now puts it: one under `/etc` wins over a package's. The packages' files are under `/usr`, so the install meets no file it would refuse to overwrite. A folder only root reads is asked through who reads it (`nmcli` lists its profile files); where nobody can be asked (polkit's), the first install takes the file out if it is there, and after it `check` says `not measured, whether ... is left` with the `rm`, for a file an earlier `prepare` recorded. A command that fails ends the line: run the rest of it by hand. While a phone's manifest pins an lpoco the lab's pin does not meet, no package is offered and nothing loose is taken out: the values package would not hold that phone's files. `prepare now` exits 1 while the step is open, 2 on an error. `plan` lists the same commands; `check` says for each package not installed, installed as another version, or `ok`; with `pacman -Qkk` a `FAIL` for each installed file changed or missing (a 0600 profile's contents are `not measured`: only root reads it); a `FAIL` while a loose file stands beside an installed package's; and each open command as `root: open, not done yet: CMD`, which is no `FAIL`. A `70-lpoco-*.rules` file no device asks for is named by `plan`, `check` and `prepare now` with its `rm`, and never removed. `lpoco host revoke` says the one line that takes the lab's part back: `sudo pacman -R lpoco-lab-host-values` and the `rm` of any loose file from before the packages; the public package stays unless `pacman -R lpoco-lab-host` is asked for.

**The trial.** `make land-check-lab-host-arch` (CI's job of that name; docker and the network) installs both into a throwaway Arch that boots systemd, runs each line as printed and takes it all back (`host/tests/lab_host_in_arch.rs`); its phone, serial and addresses are made up.

**A host from before the packages.** `follow` does not take this release by itself (the root line is new), so the lab's pin is moved by hand. The first `lpoco host prepare now` after that is still the old program: it installs the new one, and runs any root step of its own it finds open (leave `sudo`'s prompt unanswered; the packages replace them). The second builds the values package and says the line. A host that holds the one local `lpoco-lab-host` of between (its version is `0.` and a sum, and it has this lab's values) is told so: the line replaces it with `[grenudi]`'s and installs the values, and `revoke` takes it.


`follow` refuses a release that makes the host worse, never one that leaves an old fault as it was. The installed host's `check` is run first and the new one's is set against it: a `FAIL` line counts against the release when what it names (the words before `: FAIL`; for a `FAIL` note, the file it starts with) did not fail before, or fails more times than it did. One night (2026-12-28) a host that required a passing check before it would follow stayed five releases behind over a kernel-log line no release could clear, and labs' gates refused for the lag. A `FAIL` line about a program this run installed always counts, and so does a gadget serial the host declared before and calls undeclared now; a new undeclared serial under an already failing kernel log does not (its lines count cables, not faults). For each old fault a followed run says `follows 0.2.0 -> 0.2.1 although the host's check failed before and after: LINE (not this release's)` when the line is there word for word; worded otherwise, it says `follows 0.2.0 -> 0.2.1 although the host's check failed before and after; same check, different words - not judged: before: OLD; now: NEW`. It exits 0, and the fault stays a `FAIL` in `lpoco host check` until it is fixed. Only a run that follows says it, not a later wake that finds nothing to install. The same holds for root: a command the host already lacked (a package not yet installed, at the same version) is not the release's and holds nothing back, one only the new release needs still refuses it (so a release that changes what the package holds waits for a person), and `follow` runs nothing as root. A host whose check gives no answer (an exit other than 0 or 1, a signal, an exit 1 that names nothing) has nothing to compare with: `follow` says `waits:`, changes nothing and exits 1.

What the rule cannot tell, `check` answering in lines of text: a release that renames a check's label makes an old fault under it count as new, and so does a device that a `pins lpoco` note left out of the baseline and the staged pin brings back into the check. `follow` then says `worse than before` and steps back on each try (one per `every`) until the fault is fixed. The other way round, a release that brings a new cause under a label that already failed is followed: both lines are shown as not judged, for a person to read.

`[follow]` may also say `window = "02:00-05:00"` (local time, may cross midnight; `LPOCO_CLOCK` names the time for tests): outside it `follow now` only says it waits.

`lab.toml` `[follow]` with `every = "15min"` makes `plan` list, and `prepare now` write and enable, the user timer `lpoco-host-follow.timer` that runs `lpoco-host follow now`. A phone's keeper lease is `~/.local/state/devlab/CODENAME/keeper.lease/holder`, held while renewed in the last 90 minutes. `LPOCO_RELEASES` names the releases list (GitHub's API when none is given).

A tool pinned by release (`[tools.NAME]` with `repository`, `tag`, `asset`) may ship user timers: `timers = ["rhizoid-bump"]` makes `prepare now` write the tag's `packaging/systemd/NAME.service` and `NAME.timer` as user units and enable the timer, and `env_file = ".config/rhizoid/bump.env"` with `env = { RHIZOID_GRAPH_CLONE = "~/Projects/linux-phone-oco/docs" }` writes that file (mode 600; a leading `~/` in a value is the home). `plan` fetches the tag's units to compare: one that differs is named `hand-changed`; a tag without the unit stops `prepare` with nothing written (prepare therefore needs the network when timers are declared; the units are fetched by tag, with no hash check, unlike the binary). The env file never appears in `plan` output, its mode is set back to 600, and a changed timer that was already installed is restarted.

Root is one prefix, `LPOCO_ROOT`, then the lab declaration's `root`, then `sudo` (the author's typed password: no standing grant, decision of 2026-11-18); it is
only put in front of the commands that are printed. `lab.toml` tools: `lpoco = "0.2.0"` installs the family from its release tags with cargo into
`~/.local`; `[tools.NAME]` with `git`, `path`, `rev`, `version` installs a script of another repository at a commit (`version` is a label only; the pin is `rev`)
into `~/.local/bin`, and stamps the rev in `~/.local/share/lpoco-host/rev-NAME`: a script is judged by that stamp (never by `--version`; on PATH without a stamp it is "rev not known"). A device whose `[tools] lpoco` the lab's pin does not meet is named and nothing is prepared for it.
`[tools.NAME]` with `repository` (`owner/name`), `tag`, `asset` installs another project's release binary the same way: fetched from `LPOCO_GITHUB` (GitHub when none is given) with its `.sha256`, installed only when the hash matches, never built, the tag stamped (the hash comes from the same release: it catches a damaged download, not a replaced release).
A release that ships a `.tar.gz` and one checksums file instead of a bare binary (goreleaser's: nfpm) adds `checksums = "checksums.txt"` and `member = "nfpm"`: `asset` is then the archive, its hash is the line for exactly that name in the checksums file, and `member` is the one file of the archive installed (a missing line, hash or member installs nothing; the tag is stamped only after it is installed).

A release with an archive and no checksums file (shellcheck's `.tar.xz`) pins the archive's hash itself: `sha256 = "64 hex digits"` in place of `checksums`, and `member` is then a path inside the archive, folders allowed (`member = "shellcheck-v0.11.0/shellcheck"`); `.tar.gz` and `.tar.xz` are read by their own format. A different hash installs nothing and stamps nothing; `checksums` and `sha256` together are refused. Changing only the `sha256` or `member` of a tool whose tag stays does not reinstall it: bump the tag. A member is named as the archive names it (no `./`).

`lpoco = "X.Y.Z"` must be a full version (it names the release tags); a tool with no source yet is `oco-work = "unknown"`
and is listed as "not known yet". Codenames, serials, module and tool names that reach a root command or a file name are
refused unless letters, digits, `.`, `_`, `-`. A serial is never printed: `plan` names files by path and mode, never their
content, and `check` names an undeclared gadget by the first 8 hex digits of its serial's SHA-256. `/etc/udev/rules.d/51-android.rules` is named as a wide rule and kept:
prepare never edits or removes it. An old `devlab`/`tone` first on PATH that is off the pin is named by plan and check.

## Licence

[0BSD](LICENSE).

## Attended procedures: lpoco-attended

A procedure a person attends (flash, power-cycle, look at the screen) is a short entry file of named steps,
not a program: `attended/examples/attended.rs` is the one to copy (a rust-script with a git dependency on the
tag `lpoco-attended-vX.Y.Z`). `use lpoco_attended::prelude::*;`, then `procedure(name, device)` once, and in order
A device that runs `boot_once(NAME)` or `back_to_known_good()` declares `[kernels]` in its device.toml (`test = ["calls4"]`, optional `kept = "calls4"`, the kernel entries `lpoco lab kernel try` boots and the one kept as default): a name it does not list, or no table, ends the run (exit 2, dry run too) naming the key; the kept name is declared, not checked against the phone. With `boot = "fastboot"`, `pre_boot = ["CMD ARG", ...]` lists gates `boot_once` runs first, in order, as argv (split on spaces, no shell) in the device folder: the first that exits non-zero stops the boot before the phone is touched and is named with its output; a dry run lists them and runs none. A gate has no timeout of its own: one that hangs holds the procedure, unless the boot says the most it takes (`boot_once(NAME).within(SECONDS)`), which cuts a gate, the image ensure and the wait at that bound. An `[images.NAME]` that declares a `[images.NAME.recipe]` and whose file is not on disk is not refused: `boot_once` asks `lpoco-bringup image ensure NAME` (the store, the file:// cache `LPOCO_IMAGE_CACHE`, the seed `LPOCO_IMAGE_SEED`, else a build of the recipe) and boots the store path it prints, its sha256 checked as for any image; the dry run's step line says which (`image z21 not on disk, by ensure: from the cache (PATH)`), asked of `lpoco-bringup image ensure NAME --dry-run`, which reads the store, the cache and the seed and changes none. A file on disk is booted as before. `LPOCO_ATTENDED_BRINGUP` names another lpoco-bringup (a test's stand-in). `[kernels] way_back = ["CMD ARG", ...]` (host command lines run in order as argv in the device folder, each exiting 0) is how the phone comes back to its known good; `boot = "fastboot"` needs it (check refuses without), and `back_on = "NAME"` names the `[connections.NAME]` that must answer afterwards. Without `way_back` the way back stays `systemctl reboot` over the root shell. With `[kernels] way_back = ["CMD ARG", ...]` (same argv rules, run in the device folder, each exiting 0) `back_to_known_good` runs those instead of rebooting the phone, then waits until the `back_on` connection answers (`[connection]` when none is named); the first command that fails ends the step naming it; a dry run lists them and runs none; `leave_known_good` then asks nothing more (no down-and-up check on the default connection). `boot = "fastboot"` needs `way_back` (lpoco-manifest 0.51.0).
`step(what, || ..)`, `check_from(what, source, || ..)` (a `check(what, || ..)` names no source and fails the dry run), `ask_author("what to do / what to check")`; physical acts named for a bench to do (`press_power`, `hold_button`, `unplug_usb`, `replug_usb`, `touch`, `swipe`, `look_for`, `listen_for`, `confirm`; `bench(impl Bench)` puts a relay, servo or camera on the bench to claim acts, the person does the rest; a dry run lists each doer; `examples/physical.rs`); `phone().sh(..)` and
`phone().root(..)` run a script on the phone through `lpoco lab phone sh|root` (`LPOCO_ATTENDED_DEVLAB` names another
program). The first failing step stops the run, is named, and the run exits 1; `ask_author` waits for "ok" (anything
else stops the run and is logged); `--dry-run` walks the list and touches nothing; `--log FILE` is the log a lane
files (appended to). `--until FIRST_PROMPT` runs the steps before the first `ask_author` and stops there with exit 0, never asking, so a keeper runs everything that needs no author; `--call-limit SECONDS` (or `LPOCO_ATTENDED_CALL_LIMIT`; no limit unless given, since devlab itself waits ten minutes or more for a boot) cuts a call to the phone that hangs, with what it started, and fails its step naming the limit; `--tail-limit SECONDS` (or `LPOCO_ATTENDED_TAIL_LIMIT`; 30 s unless given) bounds how long the output of a call that has ended may take to end (a daemon it left on the pipes, or a signal, ends the wait) and fails its step naming the bound; `--hands` is the word that somebody is at the phone for the whole run and can use its buttons (a procedure asks `run_info().hands` and changes nothing without it where a step may need a person); `--stage NAME` runs one named stage of a procedure (`stage()` in the entry file, `unknown_stage(name, &[..])` refuses the rest, exit 2; `examples/stages.rs`) - the stages a keeper may run alone hold no prompt and no risky step. A step may say the most it takes (`Step::within(SECONDS)`): at run time that is its deadline - a call to the phone, a host command (a gate, `image ensure`, a `way_back` line) or a wait still running then is cut and the step fails naming the bound (a boot's too; a way back owed after it is not held to it); and after a boot from memory of an image whose `[images.NAME]` declares `self_reboot_window`, the boot's wait (the image's own `boot_wait`, below its window, else `[boot] device_wait`) and the bounds of the steps after it are summed, and the run (a dry run too) is refused, naming the steps, before the first step that would end past the window (a real run is judged as its steps come, so the phone is already booted then: the dry run is the gate before the phone is touched; a step with no bound counts as not known yet, 0 s; `check_from_within(NAME, SOURCE, SECONDS, ..)` is `check_from` with a bound; a step that reboots the phone another way ends the window). A person's answer has no bound, so it is never waited for inside such a window: a step that asks a person there first sends the image's `self_reboot_hold` (the script that holds its reboot from then on, by the default connection; the window is over from there, the ask is not opened when the phone did not take it, and `--until FIRST_PROMPT` sends it before it stops, so the phone is still up when `--from` resumes at the ask), and where the image declares none the run (a dry run too) is refused at that step - the ask belongs before the boot (`attended/tests/ask_in_window.rs`). A `Step` is the one step type for this runner and the unattended one; library steps (`steps::`)
return a `Step`. Not covered: a step whose call has not ended and no `--call-limit` is given (the log names the step that began).

A procedure reads its device's values by name, never from constants (decision 2026-11-19-attended-keys-in-the-manifest): `dev("health.battery_floor_mv")` is a key of the table that owns the fact, `proc("window")` a key of its own `[procedures.NAME]` (NAME is the procedure's name in lowercase words joined by `-`, `boot the pmicwdt kernel` is `boot-the-pmicwdt-kernel`); both give a `Val` (`.int()`, `.float()`, `.text()`). A missing key, or one of another kind, ends the run with exit 2 naming it, so `--dry-run` finds it before any step. The homes: `[connection]` `shell_port`, `shell_address`; `[tools]` `adb`, `fastboot` beside `lpoco`; `[health]` `battery_floor_mv` with `battery_source = "fastboot-getvar"`; `[boot]` `device_wait`, `back_wait` (seconds); `[images]` `dir` and `[images.NAME]` `path` (relative to the device repo) and `sha256`; `[procedures.NAME]` numbers and words only for what no other table owns (a second procedure that needs one lifts it to the owning table).
A device repo keeps its procedures as `procedures/NAME.rs` beside its `device.toml` (decision 2026-11-19-procedures-one-shape), and `lpoco attended` is their front door: `lpoco attended new NAME` writes `procedures/NAME.rs` for the repo's device (codename read from its device.toml; the repo's own `procedures/steps` crate, when there is one, is already in the cargo block; it refuses an existing file or a name that is not lowercase words, digits and hyphens), `lpoco attended run NAME [--dry-run] [--log FILE] [--device FILE] [--until FIRST_PROMPT] [--stage NAME] [--call-limit SECONDS] [--tail-limit SECONDS] [--hands]` hands those options to the procedure and returns its exit code, and `lpoco attended check` dry-runs every procedure (each with its own throw-away log) and names each that fails, exit 1. `check --host` also runs the lab's installed lab program (`LPOCO_ATTENDED_DEVLAB`, devlab when none) on the repo's device.toml - `lpoco lab --version`, then `lpoco lab --device FILE keeper status`, each cut after 30 s - so a procedure is ready only when the host's own tools read its manifest; a refusal names the binary, its version and what it said. `LPOCO_ATTENDED_LIB=PATH` makes `new` depend on a checkout instead of this release's tag; `LPOCO_ATTENDED_RUST_SCRIPT` names the rust-script program.
A check names its source (decision 2026-11-23-a-stop-is-read-before-the-fix): `check_from(what, source, ..)` says where the value it expects came from - `research:ID` (a research row of the base; taken as named), a path ending `.md` (a doc), or a path under a `research` folder (text a phone printed, captured), read from the folder of the device's `device.toml`. The dry run, so `lpoco attended check`, exits 1 naming the check when the source is empty, the file is missing, holds nothing or is not text, is not under a `research` folder (a typed stand-in) or leaves the repository by `..` or an absolute path; `check(what, ..)` names none and is refused the same way, and `lpoco attended new` writes `research:ROW-ID`, which is refused until the row's id replaces it. A real run does not read the source. Not looked up: that a `research:ID` row exists in the base, and that a captured file holds what the check expects.

`lpoco-attended` has its own version, tagged only when `attended/` changes (it names `lpoco-manifest` by a released git tag, not by path). `lpoco-manifest` (`lpoco manifest schema`) is tagged only when `manifest/` changes, so that tag can be pinned with an edge; a manifest change still moves its path dependents, and the family moves together. The lab host does not install it: a procedure is run as a rust-script at that tag, and `lpoco attended` runs at whatever version is on PATH.

## Whether a device.toml is read: `lpoco-lab manifest check`

    lpoco-lab manifest check --device device.toml   read it as every command does; exit 1 naming file, version and reason

Parse and validate only: no state directory, no phone, no lease. A device repository's CI downloads the
`lpoco-lab` release asset the lab machine pins (`lab.toml`'s `lpoco`) and runs this on its `device.toml`, so a file the
host cannot read cannot land (device-template's `bin/check-device-toml.sh`).

### The shared clones, kept fresh: `lpoco-host clones`

`lab.toml` `[clones]` with `folders = ["~/Projects"]` and `every = "15min"` makes `plan` list, and `prepare now` write and
enable, the user timer `lpoco-host-clones.timer` that runs `lpoco-host clones now`. Each clone under a folder that is on
`main`, has an `AGENTS.md` at its top (a commons place: any other repository is named "not a commons place, left" and never touched, the author's own among them) and has no uncommitted tracked change is fast-forwarded to origin/main (`merge --ff-only`: nothing is reset or
removed, and git itself refuses a fast-forward that an untracked file would meet). Any other - dirty, detached, on another
branch, diverged - is left exactly as it is and named with why; a worktree is not a clone. `clones` without `now` only
fetches and says what it would do (a fresh `origin/main` is all it changes). The unit fails (exit 1) when a declared
folder cannot be read or when no clone could be fetched; a clone left alone is named, not a failure. The result is that a
clone the keeper starts from is at origin/main within the interval; a clone on another branch is not moved.

### A waiting release PR, landed by itself: `lpoco-host releases`

release-plz opens a release PR with GitHub's own token, which starts no checks and cannot merge it in a way that starts
the release workflow, so it waited for a session's `land --release` (#530 waited two hours). `lab.toml` `[releases]` with
`repos = ["~/Projects/linux-phone-oco/lab-tools"]` and `every = "5min"` (and, where a release waits behind other
landings longer than the unit's own 30min, `limit = "120min"`: the longest one run may take, a number and a unit) makes `plan` list, and `prepare now` write and
enable, the user timer `lpoco-host-releases.timer` that runs `lpoco-host releases now`: in each declared clone that is a
commons place, clean and on `main`, the open PR on a `release-plz-*` or `release-please-*` branch is landed with
`land --release` (its own check wait, its own read-back of main; the lab's token from `~/.config/ideal-agent/token`). A
repository that is not clean on main is named and left; the unit fails (exit 1) when the PR list cannot be read or `land`
refuses (a failing check), the other repositories still run. Without `now` it only says which PR it would land. The
release's bump PRs in the labs are landed by rhizoid's timer (`rhizoid bump now --land`, newer bump closing the older), so
with this timer a change reaches a lab's pin with no session turn (decision 2026-11-28-bump-prs-land-without-a-session).
