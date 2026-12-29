# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.0.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.65.8](https://github.com/linux-phone-oco/lab-tools/compare/osfact-v0.65.7...osfact-v0.65.8) - 2026-12-29

### Added

- *(health)* lpoco-day.timer and part health/day sample a root every minute

## [0.65.7](https://github.com/linux-phone-oco/lab-tools/compare/osfact-v0.65.6...osfact-v0.65.7) - 2026-12-29

### Fixed

- *(osfact)* a root's units are switched on by its own systemctl, never the packing machine's ([#1012](https://github.com/linux-phone-oco/lab-tools/pull/1012))

## [0.65.6](https://github.com/linux-phone-oco/lab-tools/compare/osfact-v0.65.5...osfact-v0.65.6) - 2026-12-28

### Other

- *(osfact)* hold what mark-and-restart resolves to, and the restart word

## [0.65.5](https://github.com/linux-phone-oco/lab-tools/compare/osfact-v0.65.4...osfact-v0.65.5) - 2026-12-28

### Added

- *(osfact)* debian parts shutdown-ends/sysrq and shutdown-ends/watchdog

### Fixed

- *(health)* the check of the shutdown legs passes shellcheck
- *(health)* the check of the shutdown legs loads the library itself
- *(osfact)* both shutdown-ends parts place the check of their legs

## [0.65.4](https://github.com/linux-phone-oco/lab-tools/compare/osfact-v0.65.3...osfact-v0.65.4) - 2026-12-28

### Other

- the tests main has since brought follow the same rule
- fail or ignore with the reason instead of skipping
- find programs on PATH, not at fixed places

## [0.65.3](https://github.com/linux-phone-oco/lab-tools/compare/osfact-v0.65.2...osfact-v0.65.3) - 2026-12-28

### Added

- *(parts)* boot/mark-when-well, a root that marks its own slot
- *(health)* mark-when-well, the booted slot marked only after came-up says well
- *(osfact)* a boot image says which image it is, in the word lpoco.image=

## [0.65.2](https://github.com/linux-phone-oco/lab-tools/compare/osfact-v0.65.1...osfact-v0.65.2) - 2026-12-27

### Added

- *(health)* a root writes the petter's lease itself while it is well (part health/up)

## [0.65.1](https://github.com/linux-phone-oco/lab-tools/compare/osfact-v0.65.0...osfact-v0.65.1) - 2026-12-27

### Added

- *(osfact)* the part boot/mark-and-restart brings qbootctl and restart2
- *(ffs-acm)* restart2 reaches a root as lpoco-restart2, a .deb and an apk

## [0.65.0](https://github.com/linux-phone-oco/lab-tools/compare/osfact-v0.64.0...osfact-v0.65.0) - 2026-12-25

### Added

- *(osfact)* a pack refuses two unproven changes and says its image's kernel
- *(bringup)* a start image finds its root, enters it by itself, or gives the word

## [0.64.0](https://github.com/linux-phone-oco/lab-tools/compare/osfact-v0.63.0...osfact-v0.64.0) - 2026-12-25

### Added

- *(osfact)* a part and what only it needs are one unproven change

### Fixed

- *(osfact)* debian names qmi-utils libqmi-utils

## [0.63.0](https://github.com/linux-phone-oco/lab-tools/compare/osfact-v0.62.0...osfact-v0.63.0) - 2026-12-24

### Added

- *(osfact)* [**breaking**] pack each image set into a folder named by its content
- *(osfact)* [**breaking**] an apk root takes a lab's own package from its file, as a deb root does
- *(packaging)* rmtfs-fsg-oem, tqftpserv-git and diag-router in our apk repository
- *(osfact)* debian's own parts no-storage and lab/words-to-the-kernel-log
- *(osfact)* the commons part stays-as-built keeps a Debian root's timers off
- *(osfact)* a root carries its declared date as the clock's floor

## [0.62.0](https://github.com/linux-phone-oco/lab-tools/compare/osfact-v0.61.2...osfact-v0.62.0) - 2026-12-24

### Added

- *(bringup)* the cable's DHCP lease lasts as [boot.gadget] dhcp_lease says

### Fixed

- *(osfact)* a phone partition is mounted so that not one sector of it changes

## [0.61.2](https://github.com/linux-phone-oco/lab-tools/compare/osfact-v0.61.1...osfact-v0.61.2) - 2026-12-24

### Fixed

- command output that is kept or passed on is never made text lossily ([#915](https://github.com/linux-phone-oco/lab-tools/pull/915))

## [0.61.1](https://github.com/linux-phone-oco/lab-tools/compare/osfact-v0.61.0...osfact-v0.61.1) - 2026-12-23

### Added

- *(layer)* pack a device's boot image as its [boot] declares it, and say what a run leaves out ([#902](https://github.com/linux-phone-oco/lab-tools/pull/902))

## [0.61.0](https://github.com/linux-phone-oco/lab-tools/compare/osfact-v0.60.0...osfact-v0.61.0) - 2026-12-23

### Fixed

- *(osfact)* [**breaking**] switch a timed service on by its timer and stop a build on a unit left off ([#900](https://github.com/linux-phone-oco/lab-tools/pull/900))

## [0.60.0](https://github.com/linux-phone-oco/lab-tools/compare/osfact-v0.59.1...osfact-v0.60.0) - 2026-12-23

### Added

- *(bringup)* [**breaking**] the init hands the phone over to a full root ([#895](https://github.com/linux-phone-oco/lab-tools/pull/895))

## [0.59.1](https://github.com/linux-phone-oco/lab-tools/compare/osfact-v0.59.0...osfact-v0.59.1) - 2026-12-23

### Added

- *(health)* the release carries the arm64 .debs of lpoco-health and console-scale ([#890](https://github.com/linux-phone-oco/lab-tools/pull/890))

## [0.59.0](https://github.com/linux-phone-oco/lab-tools/compare/osfact-v0.58.1...osfact-v0.59.0) - 2026-12-23

### Added

- *(image-install)* [**breaking**] osfact's device side moves to image-install; osfact makes images only ([#885](https://github.com/linux-phone-oco/lab-tools/pull/885))

## [0.58.1](https://github.com/linux-phone-oco/lab-tools/compare/osfact-v0.58.0...osfact-v0.58.1) - 2026-12-23

### Added

- *(osfact)* a pack names the [package_files] table it does not take ([#881](https://github.com/linux-phone-oco/lab-tools/pull/881))

## [0.58.0](https://github.com/linux-phone-oco/lab-tools/compare/osfact-v0.57.0...osfact-v0.58.0) - 2026-12-23

### Added

- *(osfact)* a kept file that may not be passed on says so beside itself ([#879](https://github.com/linux-phone-oco/lab-tools/pull/879))

## [0.57.0](https://github.com/linux-phone-oco/lab-tools/compare/osfact-v0.56.0...osfact-v0.57.0) - 2026-12-23

### Fixed

- *(osfact)* [**breaking**] a Debian root has udev and kmod by the distribution file ([#874](https://github.com/linux-phone-oco/lab-tools/pull/874))

## [0.56.0](https://github.com/linux-phone-oco/lab-tools/compare/osfact-v0.55.0...osfact-v0.56.0) - 2026-12-23

### Added

- *(bringup)* [**breaking**] the generated init starts each declared [[boot.start]] program ([#872](https://github.com/linux-phone-oco/lab-tools/pull/872))

## [0.55.0](https://github.com/linux-phone-oco/lab-tools/compare/osfact-v0.54.0...osfact-v0.55.0) - 2026-12-23

### Added

- *(osfact)* [**breaking**] a package that is only a file of the lab goes into a root ([#870](https://github.com/linux-phone-oco/lab-tools/pull/870))

## [0.54.0](https://github.com/linux-phone-oco/lab-tools/compare/osfact-v0.53.1...osfact-v0.54.0) - 2026-12-23

### Fixed

- *(osfact)* a Debian root makes its ssh host keys at its first start ([#862](https://github.com/linux-phone-oco/lab-tools/pull/862))

## [0.53.1](https://github.com/linux-phone-oco/lab-tools/compare/osfact-v0.53.0...osfact-v0.53.1) - 2026-12-23

### Added

- *(osfact)* verify says whether a file can be run as its composition says ([#860](https://github.com/linux-phone-oco/lab-tools/pull/860))

## [0.53.0](https://github.com/linux-phone-oco/lab-tools/compare/osfact-v0.52.0...osfact-v0.53.0) - 2026-12-23

### Added

- *(osfact)* a part says an interface's address; the distribution says what sets it ([#858](https://github.com/linux-phone-oco/lab-tools/pull/858))

## [0.52.0](https://github.com/linux-phone-oco/lab-tools/compare/osfact-v0.51.0...osfact-v0.52.0) - 2026-12-23

### Added

- *(osfact)* a part says which service a package brings must stay off ([#855](https://github.com/linux-phone-oco/lab-tools/pull/855))

## [0.51.0](https://github.com/linux-phone-oco/lab-tools/compare/osfact-v0.50.0...osfact-v0.51.0) - 2026-12-23

### Added

- *(osfact)* a run writes image-set.json; the root and the boot image can each be made alone ([#852](https://github.com/linux-phone-oco/lab-tools/pull/852))

## [0.50.0](https://github.com/linux-phone-oco/lab-tools/compare/osfact-v0.49.0...osfact-v0.50.0) - 2026-12-23

### Other

- *(osfact)* the lease of the whole device, refused since 0.40, leaves the reader ([#849](https://github.com/linux-phone-oco/lab-tools/pull/849))

## [0.49.0](https://github.com/linux-phone-oco/lab-tools/compare/osfact-v0.48.0...osfact-v0.49.0) - 2026-12-23

### Added

- *(osfact)* [**breaking**] a Debian root is built by a Debian of osfact's own, pinned by date ([#847](https://github.com/linux-phone-oco/lab-tools/pull/847))

## [0.48.0](https://github.com/linux-phone-oco/lab-tools/compare/osfact-v0.47.0...osfact-v0.48.0) - 2026-12-23

### Added

- *(osfact)* a pack keeps its package files, and a later pack installs from them ([#843](https://github.com/linux-phone-oco/lab-tools/pull/843))

## [0.47.0](https://github.com/linux-phone-oco/lab-tools/compare/osfact-v0.46.0...osfact-v0.47.0) - 2026-12-23

### Other

- *(osfact)* [**breaking**] making an image names nothing that reaches a device ([#839](https://github.com/linux-phone-oco/lab-tools/pull/839))

## [0.46.0](https://github.com/linux-phone-oco/lab-tools/compare/osfact-v0.45.0...osfact-v0.46.0) - 2026-12-20

### Added

- *(osfact)* an image declares its root's sum, and pack holds the packed root to it ([#834](https://github.com/linux-phone-oco/lab-tools/pull/834))

## [0.45.0](https://github.com/linux-phone-oco/lab-tools/compare/osfact-v0.44.0...osfact-v0.45.0) - 2026-12-20

### Added

- *(osfact)* the started image proves the slot it started from before the root is entered ([#832](https://github.com/linux-phone-oco/lab-tools/pull/832))

## [0.44.0](https://github.com/linux-phone-oco/lab-tools/compare/osfact-v0.43.0...osfact-v0.44.0) - 2026-12-20

### Added

- *(osfact)* the way back reaches the bootloader through the started image's own shell ([#824](https://github.com/linux-phone-oco/lab-tools/pull/824))

## [0.43.0](https://github.com/linux-phone-oco/lab-tools/compare/osfact-v0.42.0...osfact-v0.43.0) - 2026-12-20

### Added

- *(osfact)* one declaration packs the hand-over and the start left to itself ([#817](https://github.com/linux-phone-oco/lab-tools/pull/817))

## [0.42.0](https://github.com/linux-phone-oco/lab-tools/compare/osfact-v0.41.2...osfact-v0.42.0) - 2026-12-14

### Added

- *(osfact)* say a slot's tries after its activation; a start with no hand-over ([#811](https://github.com/linux-phone-oco/lab-tools/pull/811))

## [0.41.2](https://github.com/linux-phone-oco/lab-tools/compare/osfact-v0.41.1...osfact-v0.41.2) - 2026-12-13

### Fixed

- *(osfact)* a switch_root that fails at once ends the run with its status and words ([#807](https://github.com/linux-phone-oco/lab-tools/pull/807))

## [0.41.1](https://github.com/linux-phone-oco/lab-tools/compare/osfact-v0.41.0...osfact-v0.41.1) - 2026-12-13

### Other

- *(osfact)* a refused mount stops the entry at that line with its status ([#803](https://github.com/linux-phone-oco/lab-tools/pull/803))

## [0.41.0](https://github.com/linux-phone-oco/lab-tools/compare/osfact-v0.40.0...osfact-v0.41.0) - 2026-12-12

### Added

- *(osfact)* start a device from the slot it wrote and enter the root on its partition ([#799](https://github.com/linux-phone-oco/lab-tools/pull/799))

## [0.40.0](https://github.com/linux-phone-oco/lab-tools/compare/osfact-v0.39.2...osfact-v0.40.0) - 2026-12-12

### Added

- *(osfact)* carry out a device's declared install steps ([#796](https://github.com/linux-phone-oco/lab-tools/pull/796))

### Other

- LICENSE ([#794](https://github.com/linux-phone-oco/lab-tools/pull/794))

## [0.39.2](https://github.com/linux-phone-oco/lab-tools/compare/osfact-v0.39.1...osfact-v0.39.2) - 2026-12-09

### Fixed

- *(osfact)* apk-tools-static 3.0.9-r0 falls back to our kept copy when the mirror drops it ([#786](https://github.com/linux-phone-oco/lab-tools/pull/786))

### Other

- *(osfact)* the never-listening receiver port is held bound, so no test beside it gets it ([#784](https://github.com/linux-phone-oco/lab-tools/pull/784))
- lab-tools' checks declared once, in the Makefile's land-check; ci.yml runs only make ([#783](https://github.com/linux-phone-oco/lab-tools/pull/783))

## [0.39.1](https://github.com/linux-phone-oco/lab-tools/compare/osfact-v0.39.0...osfact-v0.39.1) - 2026-12-04

### Added

- *(osfact)* a previous form of device.toml is read one breaking release more, with a warning ([#779](https://github.com/linux-phone-oco/lab-tools/pull/779))

## [0.39.0](https://github.com/linux-phone-oco/lab-tools/compare/osfact-v0.38.1...osfact-v0.39.0) - 2026-12-04

### Added

- *(osfact)* [**breaking**] a boot lease is one image's ([install.lease.IMAGE]); pack is told the image (--image) ([#771](https://github.com/linux-phone-oco/lab-tools/pull/771))

## [0.38.1](https://github.com/linux-phone-oco/lab-tools/compare/osfact-v0.38.0...osfact-v0.38.1) - 2026-12-04

### Fixed

- *(osfact)* the emulator pin moves to qemu-aarch64 11.0.5-r0 (Alpine's mirror dropped 11.0.3-r0) ([#774](https://github.com/linux-phone-oco/lab-tools/pull/774))

## [0.38.0](https://github.com/linux-phone-oco/lab-tools/compare/osfact-v0.37.2...osfact-v0.38.0) - 2026-12-04

### Added

- *(osfact)* an install plan renews a device's boot lease while it works, and lets it lapse ([#767](https://github.com/linux-phone-oco/lab-tools/pull/767))

## [0.37.2](https://github.com/linux-phone-oco/lab-tools/compare/osfact-v0.37.1...osfact-v0.37.2) - 2026-12-03

### Fixed

- *(health)* the OpenRC after-boot service is a oneshot, never read as crashed ([#763](https://github.com/linux-phone-oco/lab-tools/pull/763))

## [0.37.1](https://github.com/linux-phone-oco/lab-tools/compare/osfact-v0.37.0...osfact-v0.37.1) - 2026-12-03

### Added

- *(osfact)* check --device refuses a composition of a distribution osfact does not know ([#761](https://github.com/linux-phone-oco/lab-tools/pull/761))

## [0.37.0](https://github.com/linux-phone-oco/lab-tools/compare/osfact-v0.36.0...osfact-v0.37.0) - 2026-12-03

### Added

- *(osfact)* a systemd root's composed units are switched on at build ([#757](https://github.com/linux-phone-oco/lab-tools/pull/757))

## [0.36.0](https://github.com/linux-phone-oco/lab-tools/compare/osfact-v0.35.0...osfact-v0.36.0) - 2026-12-03

### Added

- *(osfact)* check --index refuses a package no given index holds ([#755](https://github.com/linux-phone-oco/lab-tools/pull/755))

## [0.35.0](https://github.com/linux-phone-oco/lab-tools/compare/osfact-v0.34.0...osfact-v0.35.0) - 2026-12-03

### Added

- *(osfact)* check refuses a part's file only another init reads ([#753](https://github.com/linux-phone-oco/lab-tools/pull/753))

## [0.34.0](https://github.com/linux-phone-oco/lab-tools/compare/osfact-v0.33.0...osfact-v0.34.0) - 2026-12-03

### Added

- *(osfact)* a root says its packages' versions, and pack --pins installs exactly them ([#748](https://github.com/linux-phone-oco/lab-tools/pull/748))

## [0.33.0](https://github.com/linux-phone-oco/lab-tools/compare/osfact-v0.32.0...osfact-v0.33.0) - 2026-12-03

### Added

- *(osfact)* verify --root checks a built root against its composition ([#745](https://github.com/linux-phone-oco/lab-tools/pull/745))

## [0.32.0](https://github.com/linux-phone-oco/lab-tools/compare/osfact-v0.31.1...osfact-v0.32.0) - 2026-12-03

### Added

- *(osfact)* [**breaking**] compose --format json prints the resolved composition as data ([#743](https://github.com/linux-phone-oco/lab-tools/pull/743))

## [0.31.1](https://github.com/linux-phone-oco/lab-tools/compare/osfact-v0.31.0...osfact-v0.31.1) - 2026-12-02

### Added

- *(osfact)* console/readable installs on Debian, Terminus found by height ([#734](https://github.com/linux-phone-oco/lab-tools/pull/734))

## [0.31.0](https://github.com/linux-phone-oco/lab-tools/compare/osfact-v0.30.4...osfact-v0.31.0) - 2026-12-02

### Added

- *(osfact)* a device's declaration lists each image's parts with the run that proved them ([#727](https://github.com/linux-phone-oco/lab-tools/pull/727))

## [0.30.4](https://github.com/linux-phone-oco/lab-tools/compare/osfact-v0.30.3...osfact-v0.30.4) - 2026-12-02

### Other

- *(osfact)* pack and install the three .deb for arm64 under qemu-user, with a CI job ([#725](https://github.com/linux-phone-oco/lab-tools/pull/725))

## [0.30.3](https://github.com/linux-phone-oco/lab-tools/compare/osfact-v0.30.2...osfact-v0.30.3) - 2026-12-02

### Added

- *(packaging)* lpoco-health, console-scale and neard as .deb with systemd units ([#719](https://github.com/linux-phone-oco/lab-tools/pull/719))

## [0.30.2](https://github.com/linux-phone-oco/lab-tools/compare/osfact-v0.30.1...osfact-v0.30.2) - 2026-12-02

### Other

- *(osfact)* the Debian gap of an OpenRC-only file, failing until check knows what each init reads ([#717](https://github.com/linux-phone-oco/lab-tools/pull/717))

## [0.30.1](https://github.com/linux-phone-oco/lab-tools/compare/osfact-v0.30.0...osfact-v0.30.1) - 2026-12-02

### Added

- *(health)* lpoco-awake has an OpenRC form ([#715](https://github.com/linux-phone-oco/lab-tools/pull/715))

## [0.30.0](https://github.com/linux-phone-oco/lab-tools/compare/osfact-v0.29.1...osfact-v0.30.0) - 2026-12-02

### Added

- *(osfact)* deb roots: a kept pin copy, the keyring by package, our repository ([#713](https://github.com/linux-phone-oco/lab-tools/pull/713))

## [0.29.1](https://github.com/linux-phone-oco/lab-tools/compare/osfact-v0.29.0...osfact-v0.29.1) - 2026-12-02

### Added

- *(osfact)* a boot-only plan's fastboot way back is confirmed by the declared back_on ([#711](https://github.com/linux-phone-oco/lab-tools/pull/711))

## [0.29.0](https://github.com/linux-phone-oco/lab-tools/compare/osfact-v0.28.0...osfact-v0.29.0) - 2026-12-02

### Added

- *(osfact)* unpack only the emulator program from its deb (osfact-root-deb) ([#709](https://github.com/linux-phone-oco/lab-tools/pull/709))

## [0.28.0](https://github.com/linux-phone-oco/lab-tools/compare/osfact-v0.27.0...osfact-v0.28.0) - 2026-12-02

### Added

- *(osfact)* a foreign-arch deb root, its emulator a .deb (osfact-root-deb) ([#707](https://github.com/linux-phone-oco/lab-tools/pull/707))

## [0.27.0](https://github.com/linux-phone-oco/lab-tools/compare/osfact-v0.26.5...osfact-v0.27.0) - 2026-12-02

### Other

- *(osfact)* the real Debian root build runs on ubuntu-24.04 (osfact-root-deb) ([#705](https://github.com/linux-phone-oco/lab-tools/pull/705))

## [0.26.5](https://github.com/linux-phone-oco/lab-tools/compare/osfact-v0.26.4...osfact-v0.26.5) - 2026-12-02

### Added

- *(osfact)* the deb adapter - a root tree by mmdebstrap (osfact-root-deb, first half) ([#703](https://github.com/linux-phone-oco/lab-tools/pull/703))

## [0.26.4](https://github.com/linux-phone-oco/lab-tools/compare/osfact-v0.26.3...osfact-v0.26.4) - 2026-12-02

### Added

- *(osfact)* the commons part health/suite carries the lpoco-health suite and its OpenRC script ([#701](https://github.com/linux-phone-oco/lab-tools/pull/701))

## [0.26.3](https://github.com/linux-phone-oco/lab-tools/compare/osfact-v0.26.2...osfact-v0.26.3) - 2026-12-02

### Other

- *(osfact)* the manifest dir and the shared distributions come from tests/common/mod.rs ([#699](https://github.com/linux-phone-oco/lab-tools/pull/699))

## [0.26.2](https://github.com/linux-phone-oco/lab-tools/compare/osfact-v0.26.1...osfact-v0.26.2) - 2026-12-01

### Fixed

- *(packaging)* lpoco-console-scale deliverable - pkgver 0.59.13 and the tarball's sha512 ([#695](https://github.com/linux-phone-oco/lab-tools/pull/695))

## [0.26.1](https://github.com/linux-phone-oco/lab-tools/compare/osfact-v0.26.0...osfact-v0.26.1) - 2026-12-01

### Added

- *(osfact)* the commons part console/readable and the lpoco-console-scale package ([#693](https://github.com/linux-phone-oco/lab-tools/pull/693))

## [0.26.0](https://github.com/linux-phone-oco/lab-tools/compare/osfact-v0.25.0...osfact-v0.26.0) - 2026-12-01

### Fixed

- *(osfact)* the firmware service is switched on at a first install only, by the distribution ([#687](https://github.com/linux-phone-oco/lab-tools/pull/687))

## [0.25.0](https://github.com/linux-phone-oco/lab-tools/compare/osfact-v0.24.2...osfact-v0.25.0) - 2026-12-01

### Added

- *(osfact)* the firmware service is the init's own shape (OpenRC script, systemd unit) ([#683](https://github.com/linux-phone-oco/lab-tools/pull/683))

## [0.24.2](https://github.com/linux-phone-oco/lab-tools/compare/osfact-v0.24.1...osfact-v0.24.2) - 2026-12-01

### Added

- *(health)* after-boot and an OpenRC script, the health run once after boot ([#676](https://github.com/linux-phone-oco/lab-tools/pull/676))

## [0.24.1](https://github.com/linux-phone-oco/lab-tools/compare/osfact-v0.24.0...osfact-v0.24.1) - 2026-12-01

### Added

- *(health)* the composed-base check lifted into the suite, its kernel mark the device's ([#672](https://github.com/linux-phone-oco/lab-tools/pull/672))

## [0.24.0](https://github.com/linux-phone-oco/lab-tools/compare/osfact-v0.23.3...osfact-v0.24.0) - 2026-12-01

### Added

- *(osfact)* pack writes the image's composition into the root ([#669](https://github.com/linux-phone-oco/lab-tools/pull/669))

## [0.23.3](https://github.com/linux-phone-oco/lab-tools/compare/osfact-v0.23.2...osfact-v0.23.3) - 2026-12-01

### Other

- *(osfact)* what it writes names osfact, not the caller lpoco ([#665](https://github.com/linux-phone-oco/lab-tools/pull/665))

## [0.23.2](https://github.com/linux-phone-oco/lab-tools/compare/osfact-v0.23.1...osfact-v0.23.2) - 2026-12-01

### Other

- *(osfact)* materialize, kernel_package and bootimg_script tested in osfact ([#661](https://github.com/linux-phone-oco/lab-tools/pull/661))

## [0.23.1](https://github.com/linux-phone-oco/lab-tools/compare/osfact-v0.23.0...osfact-v0.23.1) - 2026-12-01

### Other

- *(osfact)* pin the kernel-install plugin by running it ([#658](https://github.com/linux-phone-oco/lab-tools/pull/658))

## [0.23.0](https://github.com/linux-phone-oco/lab-tools/compare/osfact-v0.22.0...osfact-v0.23.0) - 2026-12-01

### Added

- *(osfact)* the firmware service and the init's preset answer move into osfact (stage 2c) ([#652](https://github.com/linux-phone-oco/lab-tools/pull/652))

## [0.22.0](https://github.com/linux-phone-oco/lab-tools/compare/osfact-v0.21.0...osfact-v0.22.0) - 2026-12-01

### Added

- *(osfact)* a package's glue is a typed mechanism its distribution names (stage 2b) ([#650](https://github.com/linux-phone-oco/lab-tools/pull/650))

## [0.21.0](https://github.com/linux-phone-oco/lab-tools/compare/osfact-v0.20.1...osfact-v0.21.0) - 2026-12-01

### Added

- *(osfact)* a package's file name and release come from the distribution's [package] table ([#647](https://github.com/linux-phone-oco/lab-tools/pull/647))

## [0.20.1](https://github.com/linux-phone-oco/lab-tools/compare/osfact-v0.20.0...osfact-v0.20.1) - 2026-12-01

### Added

- *(osfact)* the nfpm package model moves in from lpoco-layer, formats read as tables ([#643](https://github.com/linux-phone-oco/lab-tools/pull/643))

## [0.20.0](https://github.com/linux-phone-oco/lab-tools/compare/osfact-v0.19.0...osfact-v0.20.0) - 2026-12-01

### Added

- *(osfact)* a distribution's [package] table, stage 1 of osfact-layer-packing-seam ([#641](https://github.com/linux-phone-oco/lab-tools/pull/641))

## [0.19.0](https://github.com/linux-phone-oco/lab-tools/compare/osfact-v0.18.3...osfact-v0.19.0) - 2026-12-01

### Added

- *(osfact)* [**breaking**] [layer], [boot], [[install.step]] are typed in osfact, re-exported by lpoco-manifest ([#635](https://github.com/linux-phone-oco/lab-tools/pull/635))

## [0.18.3](https://github.com/linux-phone-oco/lab-tools/compare/osfact-v0.18.2...osfact-v0.18.3) - 2026-12-01

### Added

- *(osfact)* a [[file]] path out of the root or repeated is refused when read ([#629](https://github.com/linux-phone-oco/lab-tools/pull/629))

## [0.18.2](https://github.com/linux-phone-oco/lab-tools/compare/osfact-v0.18.1...osfact-v0.18.2) - 2026-12-01

### Added

- *(osfact)* a check is one shell line run by sh -c, refused at read when it is not ([#625](https://github.com/linux-phone-oco/lab-tools/pull/625))

## [0.18.1](https://github.com/linux-phone-oco/lab-tools/compare/osfact-v0.18.0...osfact-v0.18.1) - 2026-12-01

### Added

- *(osfact)* the shared Alpine distribution takes our repository, so the nfc part's neard installs ([#623](https://github.com/linux-phone-oco/lab-tools/pull/623))

## [0.18.0](https://github.com/linux-phone-oco/lab-tools/compare/osfact-v0.17.0...osfact-v0.18.0) - 2026-11-30

### Added

- *(osfact)* a profile names one more apk repository with its key; the test root enables neard ([#619](https://github.com/linux-phone-oco/lab-tools/pull/619))

## [0.17.0](https://github.com/linux-phone-oco/lab-tools/compare/osfact-v0.16.1...osfact-v0.17.0) - 2026-11-30

### Added

- *(osfact)* a distribution says if per-machine files are left empty or absent ([#617](https://github.com/linux-phone-oco/lab-tools/pull/617))

## [0.16.1](https://github.com/linux-phone-oco/lab-tools/compare/osfact-v0.16.0...osfact-v0.16.1) - 2026-11-30

### Fixed

- *(osfact)* a parts folder's README.md is its map, not a refused part ([#613](https://github.com/linux-phone-oco/lab-tools/pull/613))

## [0.16.0](https://github.com/linux-phone-oco/lab-tools/compare/osfact-v0.15.0...osfact-v0.16.0) - 2026-11-30

### Added

- *(osfact)* the ramdisk generated from the parts' early modules ([#609](https://github.com/linux-phone-oco/lab-tools/pull/609))

## [0.15.0](https://github.com/linux-phone-oco/lab-tools/compare/osfact-v0.14.1...osfact-v0.15.0) - 2026-11-30

### Added

- *(osfact)* services by an init adapter (openrc, systemd) and packages by neutral name ([#607](https://github.com/linux-phone-oco/lab-tools/pull/607))

## [0.14.1](https://github.com/linux-phone-oco/lab-tools/compare/osfact-v0.14.0...osfact-v0.14.1) - 2026-11-30

### Added

- *(osfact)* a distribution holds only the distribution; one shared Alpine ([#601](https://github.com/linux-phone-oco/lab-tools/pull/601))

## [0.14.0](https://github.com/linux-phone-oco/lab-tools/compare/osfact-v0.13.1...osfact-v0.14.0) - 2026-11-30

### Other

- [**breaking**] "part" keeps one meaning (static_builds, inputs, --stage, 85-components.sh) ([#597](https://github.com/linux-phone-oco/lab-tools/pull/597))

## [0.13.1](https://github.com/linux-phone-oco/lab-tools/compare/osfact-v0.13.0...osfact-v0.13.1) - 2026-11-30

### Other

- osfact walleye's composed-parts root measured equal to today's profile root ([#594](https://github.com/linux-phone-oco/lab-tools/pull/594))

## [0.13.0](https://github.com/linux-phone-oco/lab-tools/compare/osfact-v0.12.0...osfact-v0.13.0) - 2026-11-30

### Added

- *(osfact)* the part, one declared unit of an image, composed with a distribution ([#590](https://github.com/linux-phone-oco/lab-tools/pull/590))

## [0.12.0](https://github.com/linux-phone-oco/lab-tools/compare/osfact-v0.11.1...osfact-v0.12.0) - 2026-11-30

### Added

- *(osfact)* install brings a phone in Android to fastboot first ([#587](https://github.com/linux-phone-oco/lab-tools/pull/587))

## [0.11.1](https://github.com/linux-phone-oco/lab-tools/compare/osfact-v0.11.0...osfact-v0.11.1) - 2026-11-30

### Other

- *(osfact)* the design note - device, distribution, parts, image, and why they are data ([#584](https://github.com/linux-phone-oco/lab-tools/pull/584))

## [0.11.0](https://github.com/linux-phone-oco/lab-tools/compare/osfact-v0.10.1...osfact-v0.11.0) - 2026-11-30

### Added

- *(osfact)* run the packages' install scripts in a user namespace under the profile's emulator ([#579](https://github.com/linux-phone-oco/lab-tools/pull/579))

## [0.10.1](https://github.com/linux-phone-oco/lab-tools/compare/osfact-v0.10.0...osfact-v0.10.1) - 2026-11-30

### Other

- *(osfact)* failing test - a foreign root gets what its packages' scripts make ([#577](https://github.com/linux-phone-oco/lab-tools/pull/577))

## [0.10.0](https://github.com/linux-phone-oco/lab-tools/compare/osfact-v0.9.0...osfact-v0.10.0) - 2026-11-30

### Added

- *(osfact)* the declaration takes [install] after and pack writes it into the plan ([#572](https://github.com/linux-phone-oco/lab-tools/pull/572))

## [0.9.0](https://github.com/linux-phone-oco/lab-tools/compare/osfact-v0.8.0...osfact-v0.9.0) - 2026-11-30

### Added

- *(osfact)* install runs the way back after a good run when the plan says after = way-back ([#570](https://github.com/linux-phone-oco/lab-tools/pull/570))

## [0.8.0](https://github.com/linux-phone-oco/lab-tools/compare/osfact-v0.7.2...osfact-v0.8.0) - 2026-11-30

### Added

- *(osfact)* pack writes switch-root plans from the device declaration ([#566](https://github.com/linux-phone-oco/lab-tools/pull/566))

## [0.7.2](https://github.com/linux-phone-oco/lab-tools/compare/osfact-v0.7.1...osfact-v0.7.2) - 2026-11-30

### Fixed

- *(packaging)* neard is delivered by a manual run on main, a pushed tag cannot deploy ([#563](https://github.com/linux-phone-oco/lab-tools/pull/563))

## [0.7.1](https://github.com/linux-phone-oco/lab-tools/compare/osfact-v0.7.0...osfact-v0.7.1) - 2026-11-30

### Added

- *(packaging)* neard 0.20 packaged with its OpenRC script, delivered beside lpoco-health ([#561](https://github.com/linux-phone-oco/lab-tools/pull/561))

## [0.7.0](https://github.com/linux-phone-oco/lab-tools/compare/osfact-v0.6.0...osfact-v0.7.0) - 2026-11-29

### Added

- *(osfact)* the test root brings usb0 up by a [[file]] table, networking and dnsmasq ([#555](https://github.com/linux-phone-oco/lab-tools/pull/555))

## [0.6.0](https://github.com/linux-phone-oco/lab-tools/compare/osfact-v0.5.0...osfact-v0.6.0) - 2026-11-29

### Added

- *(osfact)* a profile enables services as runlevel links, the test root's services ([#553](https://github.com/linux-phone-oco/lab-tools/pull/553))

## [0.5.0](https://github.com/linux-phone-oco/lab-tools/compare/osfact-v0.4.3...osfact-v0.5.0) - 2026-11-29

### Added

- *(osfact)* install enters a pushed root by switch-root, checked over ssh ([#543](https://github.com/linux-phone-oco/lab-tools/pull/543))

## [0.4.3](https://github.com/linux-phone-oco/lab-tools/compare/osfact-v0.4.2...osfact-v0.4.3) - 2026-11-28

### Added

- *(osfact)* check --device refuses what pack refuses, one shared function ([#533](https://github.com/linux-phone-oco/lab-tools/pull/533))

## [0.4.2](https://github.com/linux-phone-oco/lab-tools/compare/osfact-v0.4.1...osfact-v0.4.2) - 2026-11-28

### Added

- *(osfact)* schemas generated from the types and osfact check for relations ([#527](https://github.com/linux-phone-oco/lab-tools/pull/527))

## [0.4.1](https://github.com/linux-phone-oco/lab-tools/compare/osfact-v0.4.0...osfact-v0.4.1) - 2026-11-28

### Added

- *(manifest)* osfact's tables are read by osfact alone ([#518](https://github.com/linux-phone-oco/lab-tools/pull/518))

## [0.4.0](https://github.com/linux-phone-oco/lab-tools/compare/osfact-v0.3.0...osfact-v0.4.0) - 2026-11-28

### Added

- *(osfact)* enter mounts the declared kernel filesystems (binds) into the root before the chroot ([#515](https://github.com/linux-phone-oco/lab-tools/pull/515))

## [0.3.0](https://github.com/linux-phone-oco/lab-tools/compare/osfact-v0.2.0...osfact-v0.3.0) - 2026-11-28

### Added

- *(osfact)* the root gets the links the packages' install scripts would make ([#511](https://github.com/linux-phone-oco/lab-tools/pull/511))

## [0.2.0](https://github.com/linux-phone-oco/lab-tools/compare/osfact-v0.1.2...osfact-v0.2.0) - 2026-11-28

### Added

- *(osfact)* enter logs the device's text, the dry run lists its lines, check_wait is declared ([#506](https://github.com/linux-phone-oco/lab-tools/pull/506))

## [0.1.2](https://github.com/linux-phone-oco/lab-tools/compare/osfact-v0.1.1...osfact-v0.1.2) - 2026-11-28

### Fixed

- *(osfact)* the push receiver starts with its input closed, so job control does not stop it ([#501](https://github.com/linux-phone-oco/lab-tools/pull/501))

## [0.1.1](https://github.com/linux-phone-oco/lab-tools/compare/osfact-v0.1.0...osfact-v0.1.1) - 2026-11-28

### Fixed

- *(osfact)* a relative --out gave apk a relative keys dir, so every index was untrusted ([#498](https://github.com/linux-phone-oco/lab-tools/pull/498))

## [0.1.0] - 2026-11-28

### Added

- first release: the walking skeleton (pack, rootfs, install) as a prebuilt x86_64 binary with its sha256

## [0.0.0] - 2026-11-27

### Added

- the home of osfact: no code yet; its boundary test and the failing walleye test (two distros, one declaration)
