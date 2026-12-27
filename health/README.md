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

## Reports carry no addresses

A check says that an address is there, or a count, never the value - an address of any kind, a network's name, a
serial number, a subscriber's or a telephone number. A check of your own keeps to this; `lib.sh`'s `iface_said`
says an interface that is named after its address. `tests/addresses.rs` holds the suite to it.
