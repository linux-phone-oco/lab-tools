# osfact - os-factory: a device's installable image, for any distro and any device

A Rust crate grown inside lab-tools and kept extractable: it depends on no lpoco crate (lab-tools depends on it,
never the reverse; `tests/boundary.rs`), it has its own version and tag prefix (`osfact-v*`, not yet released),
and its own docs folder (`docs/`). Why it is so, and when it leaves for its own repository: `docs/README.md`.

| folder | what it is |
|---|---|
| `src/` | the crate: `boot` (the boot-format interface; `android_bootimg`, `avb`, `fdt` are its first adapter and its parts), `pack` (one declaration, one distribution and the parts composed to the root image and the boot image, with their sha256; `pinned` is the version of every package a root holds, written into it and given back as the pins of a later pack; `kept` is the folder of those packages' files with their SHA256SUMS, written beside the images and given back as `--kept`; `package_file` is a package that is only a file of the lab, `[package_files]`), `part` (a part: one declared unit of an image), `tree` (the parts found by where they are, in the device's, the distribution's and the commons' `parts/`), `compose` (the pure function of a distribution and parts to one resolved image: lists add, a value set twice is refused naming both, `needs` pulled once), `brought_up` (which unproven parts of a packed root are one change), `composition` (that image as data: what `osfact compose --format json` prints), `verify` (a built root checked against that composition: what `osfact verify --root` prints; `root_tree` is the root read without leaving it), `ramdisk` (the ramdisk of an image generated from the parts' early modules, files and links: a cpio spec and the module list), `netsys` (the network adapter: the file and service that give an interface the address a part says), `init` (the tree of a new device or distribution), `rootfs` (a distribution to a rootless root tree and an ext4 image, built twice and compared; `pkgformat` is its interface, `apk` its first adapter, `distro` the distribution file), the `osfact` command (`cli.rs`, argenv). What a run made it writes down as the image set (the crate `image-set`, `../image-set/`); putting it on a device is `image-install`'s (`../image-install/README.md`), which osfact never needs (`../image-install/tests/sides`) |
| `schema/` | the JSON Schema of each file osfact reads (declaration, distro, part), of the composition it prints and of the image set it writes, generated from the types (`osfact schema --kind K`), held byte-equal by tests/schema.rs; each file pins it in `#:schema`; `osfact check` checks what the files refer to (`relations`) |
| `distributions/` | osfact's reference distributions, each a tree: they are compiled in (`build.rs` lists the folder; `distro::carried`), so `osfact check --device` refuses a `[[composition]]` of a distribution that is neither one of them nor the one given with `--distro`, naming the known ones; `alpine/distribution.toml` is the one Alpine every device is built with - the distribution and nothing else; a file, a service link or a package a part wants in it is refused by `osfact check` and `pack` (`distro::only_the_distro`, `compose`) |
| `tests/` | the boundary, the parts proof (`parts.rs`: walleye's parts and the shared distribution compose to today's profile) and the failing walleye test the first build makes pass |
| `tests/fixtures/` | google-walleye's declaration and its `parts/`, the commons' part, the distribution files the root-build tests read (alpine, debian, alpine-scripts; walleye's profile of today, the one that carries a device's and a lab's values), the tests' inputs |
| `docs/` | osfact's own docs: its shape, boundary and way out, and the design of what it reads |

## A deb root

A deb root is made by `mmdebstrap`, which needs apt, dpkg and Perl, so osfact brings a small system of the
distribution's own and runs it in there, in the user namespace every root is built in. The host needs user namespaces,
`ar`, `tar`, `xz`, `curl` and `mke2fs`, and no apt, dpkg, mmdebstrap or docker. A distribution file says (the
reference, `distributions/debian/distribution.toml`, is one that does):

| key | what it says | renewed by |
|---|---|---|
| `[snapshot]` `url`, `date` | the archive as it stood at one moment: where the root's packages are taken from. The one place the date is said | writing a newer date |
| `[tools]` `arch`, `mirror`, `base`, `packages` | the tool folder: a base system and the packages added to it, one line a file with its sha256; `mirror` is the tools' own dated archive (the keys package and the emulator come from it too) | a newer date in `mirror`, then for each line the `Filename:` and `SHA256:` of the package's stanza in that archive's `Packages` (the security archive's where it holds a newer one); a missing dependency is named by the build (`apt-get check`) |
| `[distro]` `mirror` | the distribution's real server: what the finished root's own `sources.list` names | - |
| `[[release_suite]]` `suffix`, `mirror`, `snapshot` | the release's other suites (`trixie-updates`, `trixie-security`), taken whole beside it at the same date, and named in the root's sources. Without one for `security` the build says so at its end | - |
| `[[from_suite]]` `suite`, `components`, `only` | another suite of the same archive at the same date, forbidden but for the names in `only`, at the build and on the device (the root keeps the preferences file). `only` cannot be left out. A dependency only that suite can meet stops the build | - |

Name another suite by its codename (`forky`), not by `testing`, which moves on to the next release. On the device,
`apt upgrade` takes the named packages from forky alone, whatever trixie holds: a fix that trixie or its security suite
makes for one of them is not taken, and forky's own comes when forky has it. One that needs forky's libc is held back.
Everything else follows trixie.

A `[[repository]]` is one of our own, with its own key, never a suite of the distribution's archive (that is refused,
at the archive's dated addresses too). Its index is read as `dists/SUITE/COMPONENT/binary-ARCH/Packages.xz`, which
`InRelease` must list: a repository that publishes only `Packages.gz` cannot be used.

Before anything is installed, apt lists the whole root (the essential set, apt, the required set and the composition's
packages) from the signed indexes: every name no source gives and every dependency none can meet are named at once.
Each file is fetched once for the pack's two builds, held to the sha256 the signed index says, and kept (`OUT/kept`
here and below is the `kept` of the folder the run wrote into: for a pack, its own folder, named by its content,
`docs/README.md`), so the root can be made again with no network. Proof: `tests/deb_dated_root.rs`,
`tests/rootfs_deb.rs` (its ignored builds are the real ones).

## The clock's floor

A device with no time of its own (no battery-backed clock, no network yet) still has to start somewhere, and a
composition keeps nothing across starts, so the image says it: **the root's own declared date** (`[snapshot] date`, or
the one `--pins` say; the `date` line of `usr/share/osfact/packages`) is the mtime of the file the init reads as the
earliest the clock can be. Never the time of packing, so two packs of one root are the same bytes.

| init | the file | what reads it |
|---|---|---|
| systemd | `usr/lib/clock-epoch` (a package's own is kept, else it is empty) | systemd starts the clock no earlier than the newest of its built-in epoch, this mtime and timesyncd's kept file (v257, `clock_apply_epoch`). Its journal line may name the timesync file for a time it took from this one |
| openrc | none | not carried: its `swclock` service reads a file it saved at shutdown, and no root switches it on |

`rootfs` and `pack` say which at the end (`clock floor: ...`); from Rust, `osfact::clock_floor::ClockFloor::of` gives
the same of a composed profile. A floor is not a measurement: a clock that starts at it has not been set. Proof:
`tests/clock_floor.rs`, the tar in `src/rootfs.rs`, and the real build reads it back in `tests/rootfs_deb.rs`.

## A package that is only a file of the lab

A firmware package made from a device's own files, say, is in no repository. A part names it as any other package, and
the device's `device.toml` says which file it is, never the command line:

```toml
[package_files]
dir = "packages"                  # relative to device.toml's folder; a link kept out of git

[package_files.debian.firmware-vendor-model]
file = "firmware-vendor-model_1_all.deb"
sha256 = "..."
may_be_passed_on = false          # left out, it is not said, which counts as may not

[package_files.alpine.own-program]
file = "own-program-1.0.0-r0.apk" # as the lab packs it (nfpm, lpoco layer); it needs no signature, its sum is the trust
sha256 = "..."
```

Of a package the image names, the pack holds the file to its sha256 and stops naming it where it is not there or is
another, so no root is built without it. It serves the lab's files from a source of their own that only the build sees,
and installs them with the others. No source of the finished root names that source, this machine or a folder. The files
are kept with the others in `OUT/kept`, so `--kept` needs the lab's folder no more.

- **deb:** it reads what the file says of itself (`dpkg-deb --field` in the tool folder) and serves it at
  `copy:///srv/lab`; a repository that would give the package in its place stops the build.
- **apk:** it reads the file's `.PKGINFO`, makes a repository of the lab's files alone for each build, indexed by apk
  (`--allow-untrusted` for that one command) and signed with a key made for it and removed. A name that any other source
  of the root carries, or provides, is refused before anything is installed. After the install the root's world holds
  each at its version (`NAME=VERSION`), which `apk upgrade` and `apk upgrade -a` keep to; `-a` would still take a
  repository that later publishes the very same name and version. A service's script is asked for as `NAME-openrc`, so
  a lab packs each service's script under that name.

What may not be passed on is said in three places. For whatever publishes an image to refuse it: the root's packages file
(`file NAME SHA256 may-not-be-passed-on`) and `image-set.json` (`may_not_be_passed_on`, the names). For whoever copies
the kept files: a mark beside the file, `OUT/kept/FILE.may-not-be-passed-on`, listed in `SHA256SUMS`, so a copy that lost
it is refused; a kept folder of an osfact from before the marks is still installed from. A given file whose
package the image does not name is not taken, which the pack says; a package that needs it as a dependency stops the
build rather than take a repository's, so name it in a part. A table of another distribution is not taken, which the pack
says, naming its packages; one of a distribution osfact does not know is
refused, as are pins that have the package from a repository. `check --index` asks no index for a given package. A root
that goes where the file may not (a CI's) is a composition without the part that names the package. Proof:
`tests/package_files.rs` (deb), `tests/package_files_apk.rs` (apk, its ignored test the real one), and of the marks
`tests/pack_kept_packages.rs`.

## Asking osfact what an image holds

osfact models the composition of one device, one distribution and parts: which parts are taken (needs first), each
part's packages and services in the distribution's own names, how the distribution's init switches each service on (a
runlevel link or a preset line), every file placed in the root with its mode and text, the ramdisk, what is asked of the
kernel, and the health ids. A test or a tool asks for it and never reads the parts' TOML (docs decision
2026-12-02-system-relations-are-osfact-s-typed-model):

- by command: `osfact compose --device FILE --distro FILE [--commons DIR] [--with PARTS] [--image NAME] --format
  json`. It composes the parts as `pack` does and builds nothing; a refusal prints no data and ends with status 2.
  `--image` gives the composition of that image's pack: its kernel is the image's. The answer's shape is
  `schema/composition.schema.json` (`osfact schema --kind composition`);
- from Rust: `osfact::composition::of(&osfact::pack::ImageRequest { .. })`, or `of_image(.., Some(NAME))` for one of
  the device's images, gives the same value as a type
  (`Composed`), and `serde_json::from_str::<Composed>` reads the command's output back. A crate outside lab-tools
  depends on osfact by its release tag (`osfact-vX.Y.Z`), as it does on any git dependency.

Not in the answer yet: which init or program reads each file (docs items osfact-check-sees-a-distribution-gap and
osfact-file-names-its-reader). Proof: `tests/composition_as_data.rs`.

## What a packed root says of itself, and what it brings up

`pack` writes two files into the root. `usr/share/osfact/composition`: `kernel TAG` (the `kernel_tag` of the
`[images.NAME]` that `--image` names, else `[layer.kernel] tag`), then one `part NAME RUN` line per composed part, RUN
the run that proved it or `unproven`. `usr/share/osfact/composition-needs`: one line per composed
part, its name and then the parts it needs (`modem qcom/modem-userland`; a name alone needs none).

`brought_up::read(composition, needs)` says which unproven parts are one change: a part, with the unproven parts it
needs that nothing else in the root needs, named by the part on top. A part two unproven parts need leaves two changes;
a part that a proven part needs is in the base and not counted; parts that need each other in a loop count each. Where
the needs file does not name every composed part, what needs what is not known and each unproven part counts. On a
phone, ask `lpoco-health brought-up`.

A lab proves one change at a time, so `pack` (and `rootfs` of a device) asks this of the two files before it builds,
says it (`brought up: modem (with qcom/modem-userland)`, or `brought up: none`), and refuses more than one change,
naming them: nothing is built. A part is proven by its run (`[[composition]]`, or the part's own `proven`); one named
with `--with` and given no run is unproven. A root with no kernel tag gets no composition, and nothing is asked.

"In the base" is read from what proven parts need now. A proven part may have gained a need since its run, and the
phone cannot know: whoever holds N's parts asks `BroughtUp::held_to`, by which such a part is a change of its own.
`lpoco lab judge` does, with N's kept starts. Proof: `tests/composition.rs`, `../health/tests/composed_base.rs`,
`../devlab/tests/judge.rs`.

## Asking osfact whether a built root is its composition

`osfact verify --root DIR|TARBALL (--composition FILE | --device FILE --distro FILE [--commons DIR] [--with PARTS]
[--image NAME])`
checks a built root - a folder, or a tar of one such as `pack`'s `root.tar.gz` - against its composition: the JSON
`compose` printed, or the one composed here from the same arguments `compose` takes. It only reads (a tar is unpacked
beside the host's temporary files and removed), and a host test calls it once and reads no more than its status (docs
decision 2026-12-02-system-relations-are-osfact-s-typed-model, points 2 and 3). It prints one line of the health
contract per thing asked, `pass|fail TEST COMPONENT detail`, and ends with status 2 when any fails:

| TEST | COMPONENT | passes when |
|---|---|---|
| `root-os-release` | the distribution's name | the root's os-release (`etc/os-release`, else `usr/lib/os-release`) says `ID=` that name |
| `root-package` | each package, in the distribution's name | the format's own database lists it as installed: apk's `lib/apk/db/installed` (`P:NAME`), dpkg's `var/lib/dpkg/status` (`Status: install ok installed`); each adapter of `pkgformat` reads its own |
| `root-package-file` | each package the declaration gives as a file (`[package_files]`) | the root's packages file (`usr/share/osfact/packages`) says it was installed from that file, with the same word on passing it on |
| `root-service` | each service, by the init's name | it is switched on in the init's own shape (`initsys`): for OpenRC the runlevel link is in the root, points where the composition says and its init script is there; for systemd the preset file has the line, the unit is in the root's unit path, and a link of the root starts it - in a `.wants`, `.requires` or `.upholds` folder of `etc/systemd/system`, in such a folder of a target in any unit path, or, for a unit whose `[Install]` says `Alias=` alone, another name of it in `etc/systemd/system` - or none does yet in a root whose next boot is its first (no `etc/machine-id`, or `uninitialized`: only then is a preset applied). A unit that is masked, that no link starts and whose `[Install]` section is missing or names nothing that starts it, or that no link starts in a root past its first boot fails. No `systemctl` is asked, so the answer is the same on every host. The root build runs the root's own `systemctl`, reads the word `is-enabled` says of each unit it switches on and stops on any other than enabled, before an image is written. A service that a timer, socket or path carries is that unit in the distribution's `[names.services]` (`lpoco-health.timer`) |
| `root-service-off` | each service kept off (`services_off`), by the init's name | its package brought it and the init does not start it: on systemd its unit is masked, on OpenRC it is in no runlevel (another service that needs it still starts it) |
| `root-file` | each file's path | the file is in the root with the composition's text, and can be run only where the composition's mode says so |

Links are followed inside the root, never into the host. From Rust: `osfact::verify::root(&composed, &RootTree::open(path)?)`
gives the same answers as values (`verify::Line`).

What it does not say: that the root boots or a service starts; the owner of a file, or its mode beyond whether it can be run; whether a preset file read before the image's own says otherwise of a unit; anything no composition
names (a user a package's script makes, the init's own program, a file's reader - docs item
osfact-file-names-its-reader); and for a distribution whose os-release `ID` is not its name here, the first line
fails until the distribution file says its `ID`. Proof: `tests/verify_root.rs`.

## `[[boot.start]]`: read and checked, not acted on

A declaration's `[boot]` may name programs the bring-up init starts (`after`, `run`, `on_exit`; `boot::Start`).
osfact reads and checks them with the rest of `[boot]` - an argument vector whose first word is an absolute path, no
control character in a word, a module's name in `after`, `on_exit` one of `restart` and `nothing` - and does nothing
else with them: `lpoco bringup initramfs init` writes the lines (the repository README says how).

`[boot] hand_over = true` is read the same way: the bring-up init then hands over to a full root when its shell says
`switch_root ROOT COMMAND` (`bringup/README.md`, "Handing over to a root").

`[boot] fall_back`, `restart` or `bootloader`, is read the same way: where a start that gives up sends the phone.
Not declared, it is a plain restart. With `bootloader` the bring-up image gives that word to the reboot, so a default
boot that failed stops in the bootloader and is not started again (`bringup/README.md`, "Where a start that gives up
sends the phone").

`[boot.root]` (`partlabel`, `ext4_label`, `path`, `command`, `listen_wait`, `port`; `boot::Root`) is read the same
way: the root of ours a default boot enters by itself (`bringup/README.md`, "Entering the root of ours").
