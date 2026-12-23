# osfact's design: device, distribution, parts, image - the words, the files, and why they are data

An **image** is one **distribution** built for one **device** from **parts**. A part lists once what one
piece of the system needs - kernel topics and config, firmware, packages and services by neutral name, files, health checks -
and is named by its place in a folder, never registered. A distribution says how its own OS does things (package format and
names, init, layout, its base services) and which parts of its own it adds (a desktop). A device says how it boots and
installs, which kernel list it uses, and holds the parts proven on it. osfact composes them by one rule - lists add up, a
value is set in one place only, and anything set twice is refused naming both - and builds the image for each device the
distribution is asked for, with no image file written by hand. The source of all of it stays **TOML read into osfact's Rust
types** (one definition, schemas generated, references checked); a Rust program that uses osfact as a library is kept as
the named way for the day a declaration needs a computed value, with its price and its first candidate named (§5, §6).

The words (§1), what makes a distribution (§2), how it fits what exists (§3), walleye's modem and NFC for Alpine and Debian
(§4), TOML or a Rust program (§5), a known shape (§6), one distribution for every device (§7), the canon principles (§8), and
one choice left to the author (§9). Written before any code of the part, as the author asked (his turn
2026-11-30-author-approves-osfact-parts-on-a-condition; backlog `osfact-part-unit-design-note`, research
`osfact-part-unit-design` in linux-phone-oco/docs), from the explainer `research/agnostic-layer/2026-11-30/osfact-explained.md`
and osfact 0.11.0 (lab-tools 77d728e). Key names in the examples are proposals; item `osfact-part-unit` settles them in the types.

## 1. The words

Each word has one meaning in osfact, its files, keys and messages. "Others" says what the tools a reader may know call
the same thing; a dash means the tool has no such thing.

| word | means | is not | NixOS | Yocto / OE | postmarketOS | Debian | mkosi |
|---|---|---|---|---|---|---|---|
| **device** | one product model that runs an image: `google-walleye`. Its arch, how it boots (`[boot]`, the dtb with it), how an image gets onto it (`[install]`), which kernel list its images use, and the parts proven on it | one unit of it (that is a serial, `serial_env`); the SoC (a part shared by a SoC family is named by the family, §4) | a host (`nixosConfigurations.HOST`) with a hardware module | `MACHINE` (`conf/machine/*.conf`) | a device (`device-*` package, `deviceinfo`) | - (`flash-kernel`'s machine db comes closest) | - (`Architecture=` only) |
| **board** | not an osfact word. The chips base (docs) says *board* for the product that carries a chip; osfact says *device* for it. What every image of a device needs beyond `[boot]` - the base kernel config - is its **core** part | - | - | the BSP | the `device-*` package | - | - |
| **part** | one declared unit of an image: what one piece of the system needs, listed once - kernel topics and config fragments, dt overlays, firmware sources, packages and services by neutral name, files, health checks, the parts it needs, and the run that proved it. A part with no proving run is **unproven**: it enters an image only when named | a package (a part may later be *packed* as one, decision point 8); a component (docs' `component` is what can work or not, measured; a part is what osfact installs so that it works); a kernel module; the built kernel, ramdisk and dtb files (today's `--parts DIR`, renamed `--built DIR`). Other meanings of "part" in our places today (§9): a device base's `parts` table (a claim per component, `tad q parts`), lab-tools' `[static_builds.NAME]` (a static binary), a boot image recipe's parts (`manifest/src/images.rs`), a piece of hardware (`85-components.sh`), a piece of an attended procedure (`--stage`), a part number in docs' chips | a module (merged) | a kernel feature (`.scc`) + a packagegroup | a package (`msm-modem`) or subpackage | a package with its `Depends` | a drop-in (`mkosi.conf.d/`) |
| **distribution** (keys and flags: `distro`) | an operating system as others make it: its package format and names, init and its base services, filesystem layout, release, mirror, keys, base set - and the parts of its own (a desktop). One tree serves every device | a device's or the lab's choices (those are parts); a release (`release` is one of its values) | NixOS itself (one only) | `DISTRO` (`conf/distro/*.conf`) | Alpine + pmOS (one only) | Debian itself | `Distribution=` |
| **profile** | **retired**. Today's "distro profile" is renamed *distribution*: OpenWrt's profile is a device, mkosi's a variant, Gentoo's a distribution's policy, Nix's a user's environment - four meanings, none ours alone, and sxmo-deviceprofiles' a fifth | - | (a user profile) | - | - | - | `Profiles=` (a variant) |
| **variant** | a distribution based on another that only adds or leaves out parts: `cachy-like/lab` is `cachy-like` plus the lab's part. It sets no value; a distribution that changes a value is a distribution of its own | a copy; a subclass that overrides | a module imported into many hosts | a `DISTRO` that `require`s another | a UI choice | - | a profile |
| **image** | one distribution (or variant) built for one device: the boot image, the root (`rootfs.img`, `root.tar.gz`), their image set (`image-set.json`, of which `image-install` makes `install.toml`), and the health checks to run after the install. Named `DISTRIBUTION@DEVICE`; no file declares it - osfact makes it from the pair | a disk image format (that is the boot adapter's); a declaration; `device.toml [images.NAME]` (one boot image file by sha256, lpoco bringup's: an osfact image holds a boot image) | a system (`system.build.toplevel`) | an image recipe (`core-image-*`) | `pmbootstrap install`'s output | - (debos recipes, by hand) | the image |
| **package** | a distribution's unit of installation in its format (apk, deb). A part names packages by **neutral name**; the distribution maps each to its own | a part; a neutral name (that is the key, the package is what it maps to) | a derivation in `environment.systemPackages` | a recipe's package | an Alpine package | a binary package | `Packages=` |
| **service** | a long-running program the init starts, named neutrally (`modemmanager`); the distribution's init adapter enables it and installs what the init needs for it (OpenRC: the `-openrc` subpackage and a runlevel link; systemd: the unit's preset) | an init script path (`etc/runlevels/...`, what today's profile writes) | `systemd.services.NAME` | `SYSTEMD_SERVICE`, `INITSCRIPT_NAME` | an `-openrc` subpackage | a unit + preset | `mkosi.presets` |
| **firmware** | a blob the hardware loads, by where it comes from: the device's own partitions (never packaged, never in git), a distribution's package (`linux-firmware-*`), or a file a part carries | the kernel; a package (one source of it) | `hardware.firmware` | `linux-firmware` recipes, `MACHINE_FIRMWARE` | `firmware-*` packages | `firmware-*` packages | `Packages=` |
| **file** | a file a part places in the root: config, a udev rule, a UCM file, by path, mode and content or source | a package's file (that is the package's) | `environment.etc` | a recipe's `do_install` | a package's file | a conffile | `ExtraTrees=` |
| **health check** | one check of lab-tools' health suite, by its id (`modem-registered`), run after the install for every part of the image; a part's proof | a build check; a test of osfact itself | a NixOS test (VM) | `ptest`, `testimage` | - | `autopkgtest` | - |
| **needs** | a part's list of the parts it pulls in, once each | `Depends` on packages (those are `packages`) | `imports` | `RDEPENDS` of a packagegroup | `depends` | `Depends` | `Include=` |
| **neutral name** | the word a part uses for a package or a service, mapped by each distribution; usually upstream's project name (`modemmanager`, `rmtfs`) | any one distribution's name | - | - | - | - | - |

Each of these words has its concept row in docs (`concepts`, the vocabulary; practice 23), citing the decision that amends
`2026-11-30-osfact-parts-are-declared-units-profile-is-the-distro`, with the words rejected: `part` over *module*
(the kernel's word, and parts list kernel config), *feature* (docs' `features` are what a person can do; Yocto's are
switches), *layer* (lpoco's device layer and Yocto's layers are collections), *component* (docs' measured thing);
`distribution` over *profile* (above) and *distro* as the word (kept only as the key, as osfact's flags and Yocto's `DISTRO`
have it); `image` over *build* and *target*; `variant` over *profile* and *flavour*; `core` part over *board* and *base*
(`base` is the distribution's base set); `--built` over *artifacts* for the built files; *unproven* over *try* (a try is one attempt on the phone, in the labs).

## 2. What makes a distribution, and where each piece lives in osfact

| what differs between distributions | example: Alpine / Debian | where it lives |
|---|---|---|
| package format and its tool | apk (`apk.static --root`) / deb (`mmdebstrap`) | the distribution's `format`; the format adapter in osfact's code (`pkgformat`, `apk.rs`; `deb` is item `osfact-root-deb`) - the only code that knows a format |
| package names | `eudev` / `udev`; `qrtr` / `qrtr-tools` | the distribution's `[names.packages]`: a neutral name to one or more of its packages. **The one rule for an unmapped name**, packages and services alike: a name with no entry is its own name in that distribution, and `osfact check --index FILES` asks the distribution's index whether that package exists (the unpacked index of every repository it takes packages from, ours included: given, never fetched - decision `2026-12-03-check-reads-the-indexes-it-is-given`) - a name neither mapped nor in the index is refused, naming the part that wants it and the distribution |
| release, mirror, repositories, keys | 3.24, dl-cdn, main+community, `alpine-keys` / trixie, deb.debian.org, main, `debian-archive-keyring` | the distribution (as today's `[distro]`, `[[pin]]`) |
| init and service model | OpenRC runlevels / systemd units and presets | the distribution's `init`; the init adapter in osfact's code (item `osfact-services-and-names-neutral`) turns a part's `services = ["rmtfs"]` into what that init does: on OpenRC it adds the `-openrc` subpackage of the service's package (as Alpine's own `install_if` would) and links the runlevel; on systemd it presets the unit. `[names.services]` maps a service whose init name differs (`modemmanager` → `ModemManager` on systemd), and one that another unit carries to that unit (`lpoco-health` → `lpoco-health.timer`; a name ending in `.timer`, `.socket` or `.path` is that unit, `.service` is never written) |
| base services and their runlevels | udev in sysinit, networking in boot, dbus and sshd in default / systemd's defaults | the distribution's `[services]`: its own base services, each with its runlevel where the init has them (`sysinit = ["udev", "udev-trigger", "udev-settle"]`, `boot = ["networking"]`); a part's services go to the init's default level unless its distribution maps them otherwise |
| install scripts and users | the packages' own scripts make users, groups, links | run, not copied: in the build's user namespace under the distribution's pinned emulator (decision `2026-11-30-osfact-runs-package-scripts-under-qemu-user-in-a-user-namespace`, osfact 0.11.0). A distribution names no users of its own beyond its packages'; the lab's key is the lab part's file |
| filesystem layout | `/lib` beside `/usr/lib` / merged `/usr` | the distribution's `layout` (`usr_merged = true`): where firmware and module files land. A part gives a file's path; a path the layout makes ambiguous is refused |
| per-machine files | `etc/machine-id` | the distribution's `per_machine`, left `empty` or `absent` by its `per_machine_form` |
| kernel and boot conventions | the kernel is the device's, not the distribution's: osfact puts no distribution kernel package in an image of ours, and generates the ramdisk from the parts (item `osfact-ramdisk-from-parts`), not by mkinitfs or initramfs-tools | the device (`[boot]`, its kernel list, its core part) and the parts (`[kernel]`); the distribution only says where modules go (`layout`) |
| its own parts and variants | a desktop, a shell, apps; a lab build | `parts/` and `variants/` in the distribution's tree (§6) |

The rule that keeps it neutral: **a distribution holds no device value and no lab value** (a test refuses one, item
`osfact-profile-is-only-the-distro`), and **a part holds no distribution value** - no format's package name, no init path.
Both are checked by `osfact check` against the maps and the index (a neutral name and a package name are both words, so this
is a check, not a type).

## 3. How it fits what exists: each fact in one home

| fact | its one home | today | what changes |
|---|---|---|---|
| arch, boot numbers, the dtb, install steps, the way back | the device's `device.toml` `[device]`, `[boot]`, `[install]` | there; `relations` checks `[boot] dtb` | nothing |
| which kernel list an image uses | the device's `device.toml`: `kernel.list = "ufs-off"` naming one list of the lab's `kernel/topics.toml` | lists exist, chosen by hand per image | the device names one list (a variant of the lab may name another, §7); the lists' order is the kernel's order |
| the topics in order, which are proven | the lab's `kernel/topics.toml` (rhizoid assemble; decision `2026-11-29-walleye-kernel-work-in-topics-one-proven-list`) | there | a part names its topic branches (`topics = ["topic/walleye-panel-s6e3fa5"]` for the display); `osfact check` refuses a topic that is not a member of the device's list. The order is the list's, never the parts'. osfact never writes the list |
| the base kernel config | `[layer.kernel] config` (`build/walleye.config`) | there | named by the core part; `[layer.kernel] config` goes in the same change |
| a config fragment | the lab's `build/*.config` | there | named by the part that needs it (`config = ["build/walleye-nfc.config"]`). Fragments merge after the core's in the parts' order: `needs` first (a topological sort), ties by part name - so the result never depends on how a list was written |
| a dt overlay | the lab's `dt/*.dtso` | there | named by its part (walleye's NFC node) |
| firmware sources | `device.toml [layer.firmware]` | there, read by nobody | moves into the parts that need it (`[firmware] from_partitions`); `[layer.firmware]` goes when every part names its own |
| packages, services, files a part needs | the part | inside walleye's `rootfs/osfact-alpine.toml` | moves out of the distribution into the parts; walleye's copy of Alpine goes (item `osfact-profile-is-only-the-distro`) |
| the lab's usb0 address, dnsmasq lease, sshd key | the lab's own part `lab/usb-access` in the lab repository | inside walleye's distribution copy | moves; taken only by a lab variant (§7). The address is also in device.toml's lab tables (`addresses`, `shell_address`): §5 names this as the first value data cannot say once |
| what a fresh phone is given (`lpoco lab provision`) | the lab's `parts/lab/` | walleye's `provision/packages.txt` | moves into `parts/lab/` once the lab's images come from osfact |
| the older root's packages, runlevels, overlay | the parts and the distribution | walleye's `rootfs/` | goes with the older install path, under an item of the lab's naming it |
| health checks | lab-tools `health/suite/checks/`, each with its row in docs' `tests`; a device's own under its lab's `tests/health` | there | a part names check ids; `osfact check` refuses an id the suite does not have. The suite stays the checks' home |
| the run that proved a part | docs' `test_results` / the lab's run records | there | a device part names its run (`proven = "RUN-ID"`); a device's declaration names the run of any part, commons parts included, per distribution (`[[composition]] distribution = "alpine"`, `[[composition.part]] name = "health/suite" run = "26"`; a part with no `run` is unproven, a part no tree holds is refused, a run the part's own file sets otherwise is refused naming both); `osfact check` refuses a run that does not exist. Whether it passed is the base's to say |
| packing a part as distribution packages | lpoco-layer (nfpm, `[layer.names.FORMAT]` token map) | there, for the device layer | later (decision point 8): lpoco-layer packs a *part*; its token map becomes the distribution's `[names.packages]`, one map, not two |
| the built kernel, ramdisk, dtb files | a folder outside git, `osfact pack --parts DIR` | there | the flag becomes `--built DIR` (§1), the files unchanged |
| attended procedures (a person at the phone) | the lab's `procedures/` | there, reading `install.toml` | nothing: they read the image's `install.toml` as before |

Nothing in this table is said twice: where a fact moves, its old home goes in the same change that moves it.

## 4. Worked examples: walleye's modem and NFC

The files below are the shape, not final key names. A part's name is its path under a `parts/` folder, without `.toml` -
named by its place, so a part never repeats its own name inside.

```
lab-tools/                                 # the commons: shared by every device and every distribution
  osfact/distributions/alpine/distribution.toml   # osfact's reference distributions, each a tree (§6); they leave with osfact
  osfact/distributions/debian/distribution.toml
  parts/qcom/modem-userland.toml           # qcom/modem-userland: every Qualcomm phone with a modem
  parts/qcom/pd-mapper.toml                # qcom/pd-mapper: the userland mapper, for kernels without QCOM_PD_MAPPER
google-walleye-lab/
  device.toml                              # [device] [boot] [install], kernel.list
  parts/core.toml  display.toml  modem.toml  nfc.toml
  parts/lab/usb-access.toml                # the lab's own; never taken by default
```

**Where a part name is looked up**, in this order: the device's `parts/`, then the distribution's `parts/`, then the
commons' `parts/` (each tree given to osfact, `--device`, `--distro`, `--commons`). A name found in two of them is refused,
naming both files - a device never shadows the commons silently. Homes (the steward's review): the reference distributions
in `osfact/distributions/`, as they leave with osfact; the shared parts in lab-tools' `parts/` (data, not a crate), with
lab-tools' README Map amended in the same change ("one crate per folder, and `parts/`: osfact parts shared by many phones");
a lab's `parts/` gets its row in that lab's README Map in the change that makes it.

`lab-tools/parts/qcom/modem-userland.toml`:

```toml
#:schema https://raw.githubusercontent.com/linux-phone-oco/lab-tools/main/osfact/schema/part.schema.json
for = "Qualcomm's modem userland: the IPC router, the remote file system, TFTP for the DSPs"
packages = ["qrtr", "rmtfs", "tqftpserv"]
services = ["rmtfs", "tqftpserv"]
```

`lab-tools/parts/qcom/pd-mapper.toml` is a part of its own: walleye's kernel has the mapper built in (`QCOM_PD_MAPPER`,
mainline since v6.16, in v7.3 - `build/walleye-modem.config`), so walleye never names it, and today's Alpine root runs
without it. A device on an older kernel names it.

`google-walleye-lab/parts/modem.toml` - keys before the first table, as TOML requires:

```toml
#:schema https://raw.githubusercontent.com/linux-phone-oco/lab-tools/main/osfact/schema/part.schema.json
for = "the Pixel 2's modem: mobile data and SMS through ModemManager"
needs = ["qcom/modem-userland"]
packages = ["modemmanager"]
services = ["modemmanager"]
health = ["modem-seen", "modem-registered"]   # lab-tools health/suite/checks/base/60-modem.sh
# no `proven`: unproven until a run of these checks passes on an image of these parts

[kernel]
topics = []                                   # none yet: the modem's kernel is a whole dts (dt/msm8998-google-walleye-modem.dts)
                                              # and this fragment; it becomes a topic of the list before the part reads (which: NOT KNOWN YET)
config = ["build/walleye-modem.config"]

[firmware]
from_partitions = ["modem", "mba"]            # the phone's own, read at install, never packaged
```

`google-walleye-lab/parts/nfc.toml`:

```toml
#:schema https://raw.githubusercontent.com/linux-phone-oco/lab-tools/main/osfact/schema/part.schema.json
for = "the Pixel 2's NFC controller (NXP PN553 over I2C): nfc0 up"
packages = ["neard"]
services = ["neard"]
health = ["nfc-device"]                       # lab-tools health/suite/checks/base/85-components.sh: /sys/class/nfc has a device

[kernel]
config = ["build/walleye-nfc.config"]         # NFC, NCI, nxp-nci, its i2c part: built in
overlays = ["dt/msm8998-google-walleye-nfc.dtso"]
```

### What a package brings and must not act

A part adds; what a package brings on top of what was wanted, a part switches off by name:

```toml
for = "the phone's sound and modem helpers"
packages = ["qcom-phone-utils"]
services_off = ["qbootctl"]                   # marks an A/B slot good: this phone has none, and the package switches it on
```

- **A service** (`services_off`, by neutral name, mapped by `[names.services]` like `services`) is kept from starting in the
  init's own shape: on systemd its unit is masked, so neither its own install, another unit nor an upgrade of its package
  starts it (`systemctl unmask` undoes it on the device); on OpenRC it is in no runlevel, and another service that needs
  it still starts it. One that no package of the root brings stops the build; one a part or the distribution switches on
  too is refused when composing, naming both. `osfact verify --root` asks for each (`root-service-off`).
- **A file** needs no word of its own: a part's `[[file]]` at the same path takes its place. For a script that a folder
  runs (`etc/kernel/postinst.d/NAME`), a file that only says why, with the default mode 0644, is not run: `run-parts` runs
  executables only. dpkg keeps such a changed file under `/etc` when the package is upgraded, and asks first where it can;
  a file outside `/etc` comes back with the next upgrade.

### An interface's address

A part says the fact, never the file of the program that sets it:

```toml
[[network]]
interface = "usb0"
address = "172.16.43.1/24"
```

The distribution names that program (`[distro] network`: `ifupdown`, `networkd`) and its adapter (`src/netsys.rs`) writes
the file: `etc/network/interfaces`, one for all, or `etc/systemd/network/50-NAME.network`, one an interface, with
`systemd-networkd` switched on and its wait-online unit kept off (it would hold a boot two minutes for a link that must be
online, and fail). Two parts may say the same address of an interface; two different ones are refused naming
both. A part that places a file only another distribution's program reads (`etc/network/interfaces` where networkd sets the
network) is refused by name: it would lie in the root and set nothing. A distribution that names no program is judged on
nothing, and refuses a part that says an address. One fixed IPv4 address an interface is all it can say so far.

The same parts in each distribution (only what concerns them shown):

```toml
# lab-tools/osfact/distributions/alpine/distribution.toml
[distro]
format = "apk"
init = "openrc"
release = "3.24"
[services]                                    # the distribution's own base services, by runlevel
sysinit = ["udev", "udev-trigger", "udev-settle"]
boot = ["networking"]
default = ["udev-postmount", "dbus", "sshd"]
# [names.packages] needs no entry for these parts: qrtr, rmtfs, tqftpserv, modemmanager are Alpine's own names.
# neard is in our own repository, the distribution's [[repository]] (item alpine-neard-packaged), not in Alpine's index.
# The init adapter adds rmtfs-openrc, tqftpserv-openrc, modemmanager-openrc for the services.

# lab-tools/osfact/distributions/debian/distribution.toml
[distro]
format = "deb"
init = "systemd"
release = "trixie"
[names.packages]
qrtr = ["qrtr-tools"]
[names.services]
modemmanager = "ModemManager"
# rmtfs, tqftpserv, modemmanager, neard: Debian's own names (packages.debian.org)
```

What `osfact pack now --distro alpine --device google-walleye` does: reads the device and its proven parts (an unproven part enters
only when named), pulls `qcom/modem-userland` once, composes them (lists add up; anything set twice is refused naming both),
resolves every neutral name. With the modem part named, Alpine maps every name and the root equals today's - the `-openrc`
packages and runlevel links now come from the init adapter and the distribution's `[services]`, not from a hand list. With
the NFC part named it composes too: neard and neard-openrc come from the distribution's `[[repository]]` (ours, with its key); a name no
repository has still **stops**: `PART wants NAME; alpine neither maps it nor has it ([distro] unpackaged)`. The same parts
for Debian resolve every name; its services come from presets (`rmtfs.service`, `ModemManager.service`) - neither init's
form written in a part.

## 5. Where the declaration's source lives: TOML, or a Rust program (the author's point 6)

**The question.** A new configuration language is rejected (Nix's; also Nickel, Dhall, CUE, Pkl, KCL). Could an image's
declaration be a plain Rust program using osfact as a library - typed parts, enums for closed sets, references checked by the
compiler - with osfact emitting TOML for tools that need to read it, as argenv declares a program's surface once in Rust and
publishes its contract as a document (practice 43)? Against: TOML read into Rust types, with generated schemas and `osfact
check`, as today.

**What the world shows.**

| example | source | what it teaches |
|---|---|---|
| Python's `setup.py` → `pyproject.toml` (PEP 518, PEP 621) | code → data | Build needs and metadata in a program could only be known by running it, with the right interpreter and dependencies, so pip, packagers and scanners could not read them. The move made *what the project is* static data and kept *how it is built* in code (build backends). |
| Cargo: `Cargo.toml` + `build.rs` / `cargo xtask` | data + code | What a crate is - name, dependencies, features, targets - is data crates.io, docs.rs and every tool read without compiling; logic goes into `build.rs` or an `xtask` program. Targets are found by place with no declaration at all. |
| Zig: `build.zig` + `build.zig.zon` | code + data | Zig made its build a Zig program - and then gave a package's name, version and dependencies a data file of their own, so the package manager reads them without running the build. |
| AWS CDK, cdk8s; argenv | code → emitted data | **The pattern that works for code:** a typed program builds values; a tool *synthesizes* the data document (CloudFormation, Kubernetes YAML, argenv's contract) that everything else reads and reviewers diff. The data is the contract, the program one way to write it. It works because the emitted document, not the program, is what others depend on. |
| NixOS | a language of its own | Merged modules are the right unit; the language is the cost every contributor pays, and why the author rejects one. |

The same line runs through all of them: **what a thing is - its identity, its needs, its references - is data any tool can
read; logic, where it is needed, is a program, and the program is never the only place static readers learn what the thing
is.** CDK and argenv do not break the line - they keep it by emitting the data; so a Rust declaration is sound exactly when
its emitted TOML is the contract.

**What each costs the people who would write parts and distributions** - porters of other devices (postmarketOS writes
`deviceinfo`, a data file, and APKBUILDs), Debian and Mobian packagers (`debian/control`, data), a person making their own
distribution, and our own labs (which already write Rust: `procedures/*.rs`):

| | TOML read into osfact's types (today, extended) | a Rust program using osfact |
|---|---|---|
| to write a part | a text file; `osfact check` (one binary) says what is wrong, naming the key | a Rust toolchain, a crate, compiling osfact and its dependencies, enough Rust to read type errors. Small for our labs; real for a pmOS or Debian porter |
| to read one (a person, the site, docs' feeds, lpoco, another language) | open the file | read the TOML it emitted - a second artifact CI regenerates and compares to its source |
| references between parts | checked by `osfact check`; the generated schema can list the part names it finds, so an editor flags a wrong one as it is typed | checked by the compiler |
| closed sets (arch, format, init) | enums in the schema, generated from the Rust enums | Rust enums |
| a part from someone outside | inert data: building an image runs no code of theirs | their code runs on the build host (as `build.rs` does) |
| one value used in several places | not sayable without templates (§3: the lab's usb0 address is in device.toml's lab tables, `interfaces` and the dnsmasq range) | a constant used three times |
| repetition across devices and variants | `based_on` and composing (§7) | functions, loops, parameters |
| what osfact must give | what it has: `Deserialize` types, schemas, `check` | `Serialize` on every type, a TOML writer that round-trips, and a public library API with its own semver promise - today every type is `Deserialize` only, and `Declaration` reads just osfact's tables of a device.toml lpoco-manifest shares |
| what can go wrong as it grows | conditions and templates creeping into the data - a configuration language growing inside TOML (GitHub Actions' expressions, Ansible's Jinja) | logic tangled around the declaration, so no two programs read alike (§6) |

**Choice: the source of parts, distributions and devices is TOML in a known tree, read into osfact's Rust types - the one
definition the schemas are generated from - and checked by `osfact check`.** Parts and distributions are leaf values: data
says them whole, a porter of another device or distribution writes them without Rust, every reader reads them without
running anything, and no outside part runs code on our build host. The compiler's gains are taken where data can have them:
enums from the types, part names from the tree into the schema, references resolved by `osfact check` with the near name it
probably meant. §7 shows distribution x device needs no program either.

**The Rust program is the named way for computed values, with its first candidate.** When a value must be computed or said
once and used in several places - which `based_on` and composing cannot say - that need is never met by a condition or a
template in TOML (the DSL the author rejected, grown by accident). It is met by a program of the shape in §6, which builds
the same osfact values and emits the same TOML, and that emitted TOML is what every other tool reads. Its price is osfact's
`Serialize` types and a public API (above). Its first candidate is already here: the lab's usb0 address, typed three times
today. Item `osfact-profile-is-only-the-distro` meets it first; it decides, with a failing test, between keeping the three
places with a new lab test that holds them equal (none does today) and the lab's part as the first program.

Rejected: a Rust program as the only source now (every porter pays a toolchain and Rust for leaf data, osfact pays a public
API before anyone outside uses it, and an outside part becomes code we run - for gains the schema and `osfact check` already
give leaf data); both as equal doors from the start (two ways to write one part, two shapes to learn, before the first
computed value has been met); a configuration language (the author's no); conditions or templates inside TOML (the same
language, grown by accident).

## 6. A known shape (the author's point 7)

Convention over configuration: `osfact init` writes the tree, things are found by where they are, and `osfact check` says
when a tree leaves the shape.

**The tree** - `osfact init --device NAME` or `osfact init --distribution NAME` writes it, each file with its `#:schema` line
and a `for =` to fill:

```
device.toml or distribution.toml   # the tree's root: a device ([device] [boot] [install] kernel.list) or a distribution
parts/core.toml                    # one file per part; the path is the part's name (cargo's src/bin, Next.js's app/ routes)
parts/NAME.toml
parts/lab/NAME.toml                # the lab's parts: never taken by default
variants/NAME.toml                 # a distribution's variants (§7); its name is DISTRIBUTION/NAME
```

**The rules `osfact check` holds**, each refusal naming the file and the rule: a file in `parts/` is a part and nothing else (a folder's `README.md` is its map);
a part names no distribution's package name and no init path; a part has `for`; `needs`, `health`, `proven` and `topics` name
things that exist; a distribution holds no device or lab value; a stray file in the tree is reported, not guessed at. As cargo
finds `tests/` and `examples/` and Rails finds `app/models/`, anyone who knows one tree reads another.

**When the program comes** (§5), it keeps the same shape in Rust - one file per part returning one `Part`, one for the
distribution, one per variant, `main` one call that emits the TOML, written by `osfact init --program` - and the check of
that shape is designed with its first user, not before.

## 7. One distribution, every device (the author's point 8)

**A distribution is one tree, an image is a pair, a variant is a difference of parts.** Someone making a CachyOS-like
distribution writes `distribution.toml` (format, init, release, mirror, keys, name map, base set, base services) and its own
parts (`parts/desktop.toml`). Then:

    osfact pack now --distro cachy-like --device google-walleye --out OUT                     # one image
    osfact pack now --distro cachy-like --device google-walleye --device xiaomi-surya --out OUT  # one per device: OUT/cachy-like@DEVICE/

osfact keeps no registry of devices: the set is the caller's (a lab's CI, or docs' device table read by a script of the
conveyor). Each device brings its own proven parts; only those differ between the images. A variant is a file in `variants/`:

```toml
# cachy-like/variants/lab.toml - the lab's test build of the same distribution
parts = ["lab/usb-access"]                    # added to the distribution's

# cachy-like/variants/gnome.toml - another desktop
without = ["desktop"]                         # a part of the distribution's own, left out
parts = ["gnome"]
```

A variant is always of the distribution whose tree holds it; it sets no value. A distribution that changes a value - another
release, another mirror - is a distribution of its own, written whole (it is a few lines).

**The rules of composing** - one rule set for parts, distributions and variants:

- **Lists add up**, each item once (a duplicate item is dropped). Packages, services, topics, config fragments, health checks.
- **A value is set in one place only.** Parts and distributions share no single-valued key, so a part cannot set what the
  distribution sets; two parts setting the same file path or the same service's level are refused naming both, unless the two
  are byte-equal.
- **`needs`** pulls a part in once; a cycle is refused naming the loop.
- **`without`** names parts of the distribution's own only (never a device's: an image leaves a device part out by not naming
  it, and proven device parts are what make the device); a `without` of a part another kept part `needs`, or of a part the
  distribution does not have, is refused. It is said in a variant only - the command line has no `--without`, so one thing has
  one way to say it.
- **The order** of everything ordered is derived, never written: the kernel list's order for topics, `needs` first then name
  for fragments and files.

**A distribution others build on** is named by its tree - a git URL and a revision - with its `parts/` and `variants/`, never
a single file; it is used as it is (another distribution is a new tree that names its parts).

**What plain data covers, and what a program would add:**

| need | data does it | others do it so |
|---|---|---|
| distribution x device without copying | yes: the pair is the image, `--device` repeated | Yocto keeps `DISTRO` and `MACHINE` apart and combines them per build (multiconfig for many at once); postmarketOS picks device and UI at `pmbootstrap init`; mkosi's `Include=` and `[Match]` |
| a variant without copying | yes: `parts`, `without` | a Yocto distro conf `require`s another; mkosi profiles; NixOS imports one module into many hosts |
| a distribution others use | yes: its tree by URL and revision | NixOS and Rust: a flake or crate imported as a library |
| a value said once and used in several places, a rule over devices, a parameterized family | no - and not to be faked with templates or conditions in TOML | NixOS's functions over a list of hosts; CDK; the program of §5, first candidate the lab's usb0 address |

TOML has no includes of its own (toml-lang/toml issues 36 and 1014: a parser reads only the file it was given); the tree and
its look-up are osfact's, in its types, not a TOML extension.

## 8. The canon principles it follows

- `separation-of-concerns`: device, distribution, part and lab apart - the split Yocto's machine/distro/image makes.
- `parse-dont-validate`, `illegal-states-unrepresentable`, `newtypes`: each file kind is one Rust type, read once at the edge;
  a part name, a topic and a run id are newtypes; a part's proof is `proven: Option<RunId>`, so unproven is the absence of a run,
  never an empty string; parts and distributions share no single-valued field, so a clash between them cannot be written.
  What types cannot tell - a neutral name from a distribution's package name, a name the index lacks - is validated by
  `osfact check`, and the note says so where it is.
- `derive-dont-verify`, `dry`: schemas generated from the types; a part's name from its place; orders derived (§7); one name
  map per distribution (lpoco-layer's token map folds into it); every fact one home (§3).
- `fail-fast`, `least-astonishment`: a value set twice, a name neither mapped nor in the index, a topic outside the device's
  list, a run that does not exist, a shadowed part name - refused at check, naming both sides, before any build.
- `composition-over-inheritance`: an image is composed of parts; a variant only adds or leaves out parts and overrides no
  value, so nothing is inherited and changed.
- `functional-core-imperative-shell`: composing is a pure function of the read trees to one resolved image; building and
  installing stay the shell. `total-functions`: composing returns the resolved image or every refusal found, never a panic.
- `top-layers-decide-which-not-how`: an image says which distribution, device and parts; parts say what they need; adapters
  say how a format or an init does it.
- `names-are-the-persons-words`: the words of §1, chosen with the reader's other tools beside them, and `--parts` renamed
  `--built` so "part" keeps one meaning.
- `kiss`, `yagni`: data now; the program when its first computed value is met, its shape set and its check left to that day.
- `the-why-needs-a-carrier-that-cannot-drift`: every part carries its `for` and its proving run.

## 9. The word "part" (settled by the author, 2026-11-30)

"part" kept one meaning: the declared unit of an image. Each other use went to its owner (lab-tools item
`part-word-renames`): osfact's `--parts DIR` is `--built`, lab-tools' static-binary table is `[static_builds]`, a boot
image recipe's pieces are its inputs (and the `[boot.hooks]` key is `inputs`), an attended procedure's piece is a
`--stage`, and the health suite's hardware check is `85-components.sh`; each old word is refused naming the new one. The
device base's `parts` table is the same nature seen from the other side - a device's claim per component - so a device's
osfact part is named by that component's id where it has one (`nfc`, `modem`), and `osfact check` refuses a device part
whose component the device base does not list; parts that are no component (`core`, `lab/...`, the commons') keep their
own names, and a part number in docs' chips stays. Why: it is the reader's plain word for "the modem part of walleye",
the decision and the explainer already use it, and the other uses were each in one place and narrower. Rejected: another
word for the unit (*piece*, *unit*, *bundle*): *unit* is systemd's, *bundle* says nothing of hardware, *piece* is vague.

## What this amends, and what comes next

It amends decision `2026-11-30-osfact-parts-are-declared-units-profile-is-the-distro` in words and details, not in kind:
"image.toml" is dropped (an image is the pair, §7), "profile" becomes "distribution" with base services of its own, a part's
name is its place, the device names its kernel list, the dtb stays in `[boot]`, a distribution has parts and variants of its
own, an unproven part enters only when named, `qcom/pd-mapper` is its own part, and `--parts` becomes `--built`. Item `osfact-part-unit`
builds the part type, its schema and `osfact check` for it, the tree and `osfact init`, and `osfact pack --distro --device`
with the composing rules, by these words; then `osfact-profile-is-only-the-distro`, `osfact-services-and-names-neutral`,
`osfact-ramdisk-from-parts`, `osfact-root-deb`, `osfact-walleye-two-distros`. The renaming item also updates what still
says "profile" or "parts": lab-tools' README osfact row, osfact/README.md's `src/`, `schema/` and `tests/fixtures/` rows, and
the usage line in osfact/docs/README.md. No code before the author has read this and chosen §9.

## Sources

PEP 518 (build requirements could not be read without running setup.py): https://peps.python.org/pep-0518/ ·
PEP 621 (static project metadata): https://peps.python.org/pep-0621/ ·
Cargo target auto-discovery: https://doc.rust-lang.org/cargo/reference/cargo-targets.html#target-auto-discovery ·
Cargo build scripts: https://doc.rust-lang.org/cargo/reference/build-scripts.html ·
cargo xtask: https://github.com/matklad/cargo-xtask ·
Zig build system and build.zig.zon: https://ziglang.org/learn/build-system/ ·
AWS CDK (synthesizes CloudFormation): https://docs.aws.amazon.com/cdk/v2/guide/home.html ·
cdk8s: https://cdk8s.io/docs/latest/ ·
argenv (one declaration, a published contract): https://github.com/argenv-opencommons/argenv ·
NixOS modules: https://nixos.org/manual/nixos/stable/#sec-writing-modules ·
Yocto MACHINE, DISTRO, multiconfig: https://docs.yoctoproject.org/ref-manual/variables.html ·
postmarketOS deviceinfo: https://wiki.postmarketos.org/wiki/Deviceinfo_reference ·
mkosi (Include=, [Match], mkosi.profiles): https://github.com/systemd/mkosi/blob/main/mkosi/resources/man/mkosi.1.md ·
TOML and includes: https://github.com/toml-lang/toml/issues/36, https://github.com/toml-lang/toml/issues/1014 ·
Rails generators: https://guides.rubyonrails.org/generators.html ·
Next.js file-based routing: https://nextjs.org/docs/app/building-your-application/routing ·
Bevy Plugin: https://docs.rs/bevy/latest/bevy/app/trait.Plugin.html ·
dylint: https://github.com/trailofbits/dylint ·
Debian packages qrtr-tools, rmtfs, tqftpserv: https://packages.debian.org/sid/qrtr-tools ·
our own: docs research `osfact-design-review` and its explainer, decisions `2026-11-27-osfact-own-rust-in-lab-tools`,
`2026-11-19-device-layer-declared-once`, `2026-11-29-walleye-kernel-work-in-topics-one-proven-list`,
`2026-11-30-osfact-runs-package-scripts-under-qemu-user-in-a-user-namespace`; lab-tools osfact 0.11.0 (77d728e),
`health/suite/checks/base/60-modem.sh`, `85-components.sh`; google-walleye-lab `device.toml`, `rootfs/osfact-alpine.toml`,
`kernel/topics.toml`, `build/walleye-modem.config`, `build/walleye-nfc.config`, `build/initramfs-osfact-*`.
