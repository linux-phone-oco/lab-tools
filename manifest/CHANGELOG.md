# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.0.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.74.1](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.74.0...lpoco-manifest-v0.74.1) - 2026-12-29

### Other

- updated the following local packages: image-install, osfact

## [0.74.0](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.73.1...lpoco-manifest-v0.74.0) - 2026-12-29

### Added

- *(manifest)* a gadget's USB link has a label, and its three fields are checked where read

## [0.73.1](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.73.0...lpoco-manifest-v0.73.1) - 2026-12-29

### Added

- *(image-install)* a declared battery floor is held at the bootloader before anything is sent

## [0.73.0](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.72.1...lpoco-manifest-v0.73.0) - 2026-12-29

### Added

- *(manifest)* [health] declares a phone's day by itself - its length and limits

## [0.72.1](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.72.0...lpoco-manifest-v0.72.1) - 2026-12-28

### Added

- *(image-install)* the declaration says how long the plan's probe may take, `probe_wait`

### Fixed

- *(image-install)* a probe that fails is named with its time, and no system or adb is assumed

## [0.72.0](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.71.19...lpoco-manifest-v0.72.0) - 2026-12-28

### Added

- *(manifest)* [own_system] declares what the phone's own system is

## [0.71.19](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.71.18...lpoco-manifest-v0.71.19) - 2026-12-28

### Other

- updated the following local packages: image-install

## [0.71.18](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.71.17...lpoco-manifest-v0.71.18) - 2026-12-28

### Added

- *(image-install)* reckon the read-back room from the device's declared piece time
- *(image-install)* let a plan of writes restart a failed check into the bootloader

### Fixed

- *(image-install)* say that fastboot boot failed, not that the image never started
- *(image-install)* count only a finished piece as a long line's progress, and say how far it is
- *(image-install)* give up a read-back only once it stands still

## [0.71.17](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.71.16...lpoco-manifest-v0.71.17) - 2026-12-28

### Other

- updated the following local packages: osfact

## [0.71.16](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.71.15...lpoco-manifest-v0.71.16) - 2026-12-28

### Other

- updated the following local packages: osfact

## [0.71.15](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.71.14...lpoco-manifest-v0.71.15) - 2026-12-28

### Other

- updated the following local packages: image-install, osfact

## [0.71.14](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.71.13...lpoco-manifest-v0.71.14) - 2026-12-28

### Other

- updated the following local packages: osfact

## [0.71.13](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.71.12...lpoco-manifest-v0.71.13) - 2026-12-27

### Added

- *(image-install)* never write the slot the device runs from or keeps

### Fixed

- *(image-install)* run no slot plan that names no target slot

### Other

- *(manifest)* every reader of device.toml reads [install] target_slot

## [0.71.12](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.71.11...lpoco-manifest-v0.71.12) - 2026-12-27

### Other

- updated the following local packages: osfact

## [0.71.11](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.71.10...lpoco-manifest-v0.71.11) - 2026-12-27

### Other

- updated the following local packages: osfact

## [0.71.10](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.71.9...lpoco-manifest-v0.71.10) - 2026-12-25

### Added

- *(osfact)* a pack refuses two unproven changes and says its image's kernel
- *(bringup)* a start image finds its root, enters it by itself, or gives the word

## [0.71.9](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.71.8...lpoco-manifest-v0.71.9) - 2026-12-25

### Other

- updated the following local packages: osfact

## [0.71.8](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.71.7...lpoco-manifest-v0.71.8) - 2026-12-25

### Added

- *(image-install)* a phone without slots enters its root by partlabel
- *(image-install)* a phone without slots gets its images, by partlabel, read back

## [0.71.7](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.71.6...lpoco-manifest-v0.71.7) - 2026-12-24

### Added

- *(manifest)* lpoco-manifest hands on osfact's boot image format, android_bootimg

## [0.71.6](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.71.5...lpoco-manifest-v0.71.6) - 2026-12-24

### Added

- *(bringup)* the cable's DHCP lease lasts as [boot.gadget] dhcp_lease says

## [0.71.5](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.71.4...lpoco-manifest-v0.71.5) - 2026-12-24

### Added

- *(devlab)* lpoco lab judge says whether a composition is proven, no worse than N

## [0.71.4](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.71.3...lpoco-manifest-v0.71.4) - 2026-12-24

### Other

- updated the following local packages: osfact

## [0.71.3](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.71.2...lpoco-manifest-v0.71.3) - 2026-12-23

### Other

- updated the following local packages: image-install

## [0.71.2](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.71.1...lpoco-manifest-v0.71.2) - 2026-12-23

### Other

- updated the following local packages: osfact

## [0.71.1](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.71.0...lpoco-manifest-v0.71.1) - 2026-12-23

### Other

- updated the following local packages: osfact

## [0.71.0](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.70.1...lpoco-manifest-v0.71.0) - 2026-12-23

### Added

- *(bringup)* [**breaking**] the init hands the phone over to a full root ([#895](https://github.com/linux-phone-oco/lab-tools/pull/895))

## [0.70.1](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.70.0...lpoco-manifest-v0.70.1) - 2026-12-23

### Other

- updated the following local packages: osfact

## [0.70.0](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.69.3...lpoco-manifest-v0.70.0) - 2026-12-23

### Added

- *(image-install)* [**breaking**] osfact's device side moves to image-install; osfact makes images only ([#885](https://github.com/linux-phone-oco/lab-tools/pull/885))

## [0.69.3](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.69.2...lpoco-manifest-v0.69.3) - 2026-12-23

### Other

- updated the following local packages: osfact

## [0.69.2](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.69.1...lpoco-manifest-v0.69.2) - 2026-12-23

### Other

- updated the following local packages: osfact

## [0.69.1](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.69.0...lpoco-manifest-v0.69.1) - 2026-12-23

### Other

- updated the following local packages: osfact

## [0.69.0](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.68.0...lpoco-manifest-v0.69.0) - 2026-12-23

### Added

- *(bringup)* [**breaking**] the generated init starts each declared [[boot.start]] program ([#872](https://github.com/linux-phone-oco/lab-tools/pull/872))

## [0.68.0](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.67.8...lpoco-manifest-v0.68.0) - 2026-12-23

### Added

- *(osfact)* [**breaking**] a package that is only a file of the lab goes into a root ([#870](https://github.com/linux-phone-oco/lab-tools/pull/870))

## [0.67.8](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.67.7...lpoco-manifest-v0.67.8) - 2026-12-23

### Other

- updated the following local packages: osfact

## [0.67.7](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.67.6...lpoco-manifest-v0.67.7) - 2026-12-23

### Other

- updated the following local packages: osfact

## [0.67.6](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.67.5...lpoco-manifest-v0.67.6) - 2026-12-23

### Other

- updated the following local packages: osfact

## [0.67.5](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.67.4...lpoco-manifest-v0.67.5) - 2026-12-23

### Other

- updated the following local packages: osfact

## [0.67.4](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.67.3...lpoco-manifest-v0.67.4) - 2026-12-23

### Other

- updated the following local packages: osfact

## [0.67.3](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.67.2...lpoco-manifest-v0.67.3) - 2026-12-23

### Other

- updated the following local packages: osfact

## [0.67.2](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.67.1...lpoco-manifest-v0.67.2) - 2026-12-23

### Other

- updated the following local packages: osfact

## [0.67.1](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.67.0...lpoco-manifest-v0.67.1) - 2026-12-23

### Other

- updated the following local packages: osfact

## [0.67.0](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.66.0...lpoco-manifest-v0.67.0) - 2026-12-23

### Other

- *(osfact)* [**breaking**] making an image names nothing that reaches a device ([#839](https://github.com/linux-phone-oco/lab-tools/pull/839))

## [0.66.0](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.65.10...lpoco-manifest-v0.66.0) - 2026-12-20

### Added

- *(osfact)* an image declares its root's sum, and pack holds the packed root to it ([#834](https://github.com/linux-phone-oco/lab-tools/pull/834))

## [0.65.10](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.65.9...lpoco-manifest-v0.65.10) - 2026-12-20

### Added

- *(osfact)* the started image proves the slot it started from before the root is entered ([#832](https://github.com/linux-phone-oco/lab-tools/pull/832))

## [0.65.9](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.65.8...lpoco-manifest-v0.65.9) - 2026-12-20

### Added

- *(osfact)* the way back reaches the bootloader through the started image's own shell ([#824](https://github.com/linux-phone-oco/lab-tools/pull/824))

## [0.65.8](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.65.7...lpoco-manifest-v0.65.8) - 2026-12-20

### Added

- *(osfact)* one declaration packs the hand-over and the start left to itself ([#817](https://github.com/linux-phone-oco/lab-tools/pull/817))

## [0.65.7](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.65.6...lpoco-manifest-v0.65.7) - 2026-12-14

### Added

- *(osfact)* say a slot's tries after its activation; a start with no hand-over ([#811](https://github.com/linux-phone-oco/lab-tools/pull/811))

## [0.65.6](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.65.5...lpoco-manifest-v0.65.6) - 2026-12-13

### Other

- updated the following local packages: osfact

## [0.65.5](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.65.4...lpoco-manifest-v0.65.5) - 2026-12-13

### Other

- updated the following local packages: osfact

## [0.65.4](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.65.3...lpoco-manifest-v0.65.4) - 2026-12-12

### Added

- *(osfact)* start a device from the slot it wrote and enter the root on its partition ([#799](https://github.com/linux-phone-oco/lab-tools/pull/799))

## [0.65.3](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.65.2...lpoco-manifest-v0.65.3) - 2026-12-12

### Added

- *(osfact)* carry out a device's declared install steps ([#796](https://github.com/linux-phone-oco/lab-tools/pull/796))

### Other

- LICENSE ([#794](https://github.com/linux-phone-oco/lab-tools/pull/794))

## [0.65.2](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.65.1...lpoco-manifest-v0.65.2) - 2026-12-09

### Other

- updated the following local packages: osfact

## [0.65.1](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.65.0...lpoco-manifest-v0.65.1) - 2026-12-04

### Added

- *(osfact)* a previous form of device.toml is read one breaking release more, with a warning ([#779](https://github.com/linux-phone-oco/lab-tools/pull/779))

## [0.65.0](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.64.2...lpoco-manifest-v0.65.0) - 2026-12-04

### Added

- *(osfact)* [**breaking**] a boot lease is one image's ([install.lease.IMAGE]); pack is told the image (--image) ([#771](https://github.com/linux-phone-oco/lab-tools/pull/771))

## [0.64.2](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.64.1...lpoco-manifest-v0.64.2) - 2026-12-04

### Other

- updated the following local packages: osfact

## [0.64.1](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.64.0...lpoco-manifest-v0.64.1) - 2026-12-04

### Added

- *(osfact)* an install plan renews a device's boot lease while it works, and lets it lapse ([#767](https://github.com/linux-phone-oco/lab-tools/pull/767))

## [0.64.0](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.63.8...lpoco-manifest-v0.64.0) - 2026-12-03

### Added

- *(manifest)* an image names the one root part it brings up (unproven_part) ([#765](https://github.com/linux-phone-oco/lab-tools/pull/765))

## [0.63.8](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.63.7...lpoco-manifest-v0.63.8) - 2026-12-03

### Other

- updated the following local packages: osfact

## [0.63.7](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.63.6...lpoco-manifest-v0.63.7) - 2026-12-03

### Other

- updated the following local packages: osfact

## [0.63.6](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.63.5...lpoco-manifest-v0.63.6) - 2026-12-03

### Other

- updated the following local packages: osfact

## [0.63.5](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.63.4...lpoco-manifest-v0.63.5) - 2026-12-03

### Other

- updated the following local packages: osfact

## [0.63.4](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.63.3...lpoco-manifest-v0.63.4) - 2026-12-03

### Other

- updated the following local packages: osfact

## [0.63.3](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.63.2...lpoco-manifest-v0.63.3) - 2026-12-03

### Other

- updated the following local packages: osfact

## [0.63.2](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.63.1...lpoco-manifest-v0.63.2) - 2026-12-03

### Other

- updated the following local packages: osfact

## [0.63.1](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.63.0...lpoco-manifest-v0.63.1) - 2026-12-03

### Other

- updated the following local packages: osfact

## [0.63.0](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.62.1...lpoco-manifest-v0.63.0) - 2026-12-02

### Added

- *(manifest)* an image declares what holds its own reboot (self_reboot_hold) ([#737](https://github.com/linux-phone-oco/lab-tools/pull/737))

## [0.62.1](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.62.0...lpoco-manifest-v0.62.1) - 2026-12-02

### Other

- updated the following local packages: osfact

## [0.62.0](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.61.17...lpoco-manifest-v0.62.0) - 2026-12-02

### Added

- *(osfact)* a device's declaration lists each image's parts with the run that proved them ([#727](https://github.com/linux-phone-oco/lab-tools/pull/727))

## [0.61.17](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.61.16...lpoco-manifest-v0.61.17) - 2026-12-02

### Other

- updated the following local packages: osfact

## [0.61.16](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.61.15...lpoco-manifest-v0.61.16) - 2026-12-02

### Other

- updated the following local packages: osfact

## [0.61.15](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.61.14...lpoco-manifest-v0.61.15) - 2026-12-02

### Other

- updated the following local packages: osfact

## [0.61.14](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.61.13...lpoco-manifest-v0.61.14) - 2026-12-02

### Other

- updated the following local packages: osfact

## [0.61.13](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.61.12...lpoco-manifest-v0.61.13) - 2026-12-02

### Other

- updated the following local packages: osfact

## [0.61.12](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.61.11...lpoco-manifest-v0.61.12) - 2026-12-02

### Added

- *(osfact)* a boot-only plan's fastboot way back is confirmed by the declared back_on ([#711](https://github.com/linux-phone-oco/lab-tools/pull/711))

## [0.61.11](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.61.10...lpoco-manifest-v0.61.11) - 2026-12-02

### Other

- updated the following local packages: osfact

## [0.61.10](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.61.9...lpoco-manifest-v0.61.10) - 2026-12-02

### Other

- updated the following local packages: osfact

## [0.61.9](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.61.8...lpoco-manifest-v0.61.9) - 2026-12-02

### Other

- updated the following local packages: osfact

## [0.61.8](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.61.7...lpoco-manifest-v0.61.8) - 2026-12-02

### Other

- updated the following local packages: osfact

## [0.61.7](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.61.6...lpoco-manifest-v0.61.7) - 2026-12-02

### Other

- updated the following local packages: osfact

## [0.61.6](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.61.5...lpoco-manifest-v0.61.6) - 2026-12-02

### Other

- updated the following local packages: osfact

## [0.61.5](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.61.4...lpoco-manifest-v0.61.5) - 2026-12-01

### Other

- updated the following local packages: osfact

## [0.61.4](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.61.3...lpoco-manifest-v0.61.4) - 2026-12-01

### Other

- updated the following local packages: osfact

## [0.61.3](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.61.2...lpoco-manifest-v0.61.3) - 2026-12-01

### Other

- updated the following local packages: osfact

## [0.61.2](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.61.1...lpoco-manifest-v0.61.2) - 2026-12-01

### Other

- updated the following local packages: osfact

## [0.61.1](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.61.0...lpoco-manifest-v0.61.1) - 2026-12-01

### Other

- updated the following local packages: osfact

## [0.61.0](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.60.9...lpoco-manifest-v0.61.0) - 2026-12-01

### Added

- *(health)* the composed-base check lifted into the suite, its kernel mark the device's ([#672](https://github.com/linux-phone-oco/lab-tools/pull/672))

## [0.60.9](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.60.8...lpoco-manifest-v0.60.9) - 2026-12-01

### Other

- updated the following local packages: osfact

## [0.60.8](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.60.7...lpoco-manifest-v0.60.8) - 2026-12-01

### Other

- updated the following local packages: osfact

## [0.60.7](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.60.6...lpoco-manifest-v0.60.7) - 2026-12-01

### Other

- updated the following local packages: osfact

## [0.60.6](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.60.5...lpoco-manifest-v0.60.6) - 2026-12-01

### Other

- updated the following local packages: osfact

## [0.60.5](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.60.4...lpoco-manifest-v0.60.5) - 2026-12-01

### Other

- updated the following local packages: osfact

## [0.60.4](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.60.3...lpoco-manifest-v0.60.4) - 2026-12-01

### Other

- updated the following local packages: osfact

## [0.60.3](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.60.2...lpoco-manifest-v0.60.3) - 2026-12-01

### Other

- updated the following local packages: osfact

## [0.60.2](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.60.1...lpoco-manifest-v0.60.2) - 2026-12-01

### Other

- updated the following local packages: osfact

## [0.60.1](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.60.0...lpoco-manifest-v0.60.1) - 2026-12-01

### Other

- updated the following local packages: osfact

## [0.60.0](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.59.9...lpoco-manifest-v0.60.0) - 2026-12-01

### Added

- *(osfact)* [**breaking**] [layer], [boot], [[install.step]] are typed in osfact, re-exported by lpoco-manifest ([#635](https://github.com/linux-phone-oco/lab-tools/pull/635))

## [0.59.9](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.59.8...lpoco-manifest-v0.59.9) - 2026-12-01

### Other

- updated the following local packages: osfact

## [0.59.8](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.59.7...lpoco-manifest-v0.59.8) - 2026-12-01

### Added

- *(osfact)* a check is one shell line run by sh -c, refused at read when it is not ([#625](https://github.com/linux-phone-oco/lab-tools/pull/625))

## [0.59.7](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.59.6...lpoco-manifest-v0.59.7) - 2026-12-01

### Other

- updated the following local packages: osfact

## [0.59.6](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.59.5...lpoco-manifest-v0.59.6) - 2026-11-30

### Other

- updated the following local packages: osfact

## [0.59.5](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.59.4...lpoco-manifest-v0.59.5) - 2026-11-30

### Other

- updated the following local packages: osfact

## [0.59.4](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.59.3...lpoco-manifest-v0.59.4) - 2026-11-30

### Other

- updated the following local packages: osfact

## [0.59.3](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.59.2...lpoco-manifest-v0.59.3) - 2026-11-30

### Other

- updated the following local packages: osfact

## [0.59.2](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.59.1...lpoco-manifest-v0.59.2) - 2026-11-30

### Other

- updated the following local packages: osfact

## [0.59.1](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.59.0...lpoco-manifest-v0.59.1) - 2026-11-30

### Other

- updated the following local packages: osfact

## [0.59.0](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.58.13...lpoco-manifest-v0.59.0) - 2026-11-30

### Other

- [**breaking**] "part" keeps one meaning (static_builds, inputs, --stage, 85-components.sh) ([#597](https://github.com/linux-phone-oco/lab-tools/pull/597))

## [0.58.13](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.58.12...lpoco-manifest-v0.58.13) - 2026-11-30

### Other

- updated the following local packages: osfact

## [0.58.12](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.58.11...lpoco-manifest-v0.58.12) - 2026-11-30

### Other

- updated the following local packages: osfact

## [0.58.11](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.58.10...lpoco-manifest-v0.58.11) - 2026-11-30

### Added

- *(osfact)* install brings a phone in Android to fastboot first ([#587](https://github.com/linux-phone-oco/lab-tools/pull/587))

## [0.58.10](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.58.9...lpoco-manifest-v0.58.10) - 2026-11-30

### Other

- updated the following local packages: osfact

## [0.58.9](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.58.8...lpoco-manifest-v0.58.9) - 2026-11-30

### Other

- updated the following local packages: osfact

## [0.58.8](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.58.7...lpoco-manifest-v0.58.8) - 2026-11-30

### Other

- updated the following local packages: osfact

## [0.58.7](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.58.6...lpoco-manifest-v0.58.7) - 2026-11-30

### Added

- *(osfact)* the declaration takes [install] after and pack writes it into the plan ([#572](https://github.com/linux-phone-oco/lab-tools/pull/572))

## [0.58.6](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.58.5...lpoco-manifest-v0.58.6) - 2026-11-30

### Other

- updated the following local packages: osfact

## [0.58.5](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.58.4...lpoco-manifest-v0.58.5) - 2026-11-30

### Added

- *(osfact)* pack writes switch-root plans from the device declaration ([#566](https://github.com/linux-phone-oco/lab-tools/pull/566))

## [0.58.4](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.58.3...lpoco-manifest-v0.58.4) - 2026-11-30

### Other

- updated the following local packages: osfact

## [0.58.3](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.58.2...lpoco-manifest-v0.58.3) - 2026-11-30

### Other

- updated the following local packages: osfact

## [0.58.2](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.58.1...lpoco-manifest-v0.58.2) - 2026-11-29

### Other

- updated the following local packages: osfact

## [0.58.1](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.58.0...lpoco-manifest-v0.58.1) - 2026-11-29

### Other

- updated the following local packages: osfact

## [0.58.0](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.57.1...lpoco-manifest-v0.58.0) - 2026-11-29

### Added

- *(manifest)* an image declares its own boot_wait, below its self_reboot_window ([#549](https://github.com/linux-phone-oco/lab-tools/pull/549))

## [0.57.1](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.57.0...lpoco-manifest-v0.57.1) - 2026-11-29

### Other

- updated the following local packages: osfact

## [0.57.0](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.56.10...lpoco-manifest-v0.57.0) - 2026-11-28

### Added

- *(manifest)* an image declares its self_reboot_window; run bounds past it are refused ([#537](https://github.com/linux-phone-oco/lab-tools/pull/537))

## [0.56.10](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.56.9...lpoco-manifest-v0.56.10) - 2026-11-28

### Other

- updated the following local packages: osfact

## [0.56.9](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.56.8...lpoco-manifest-v0.56.9) - 2026-11-28

### Other

- updated the following local packages: osfact

## [0.56.8](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.56.7...lpoco-manifest-v0.56.8) - 2026-11-28

### Added

- *(manifest)* osfact's tables are read by osfact alone ([#518](https://github.com/linux-phone-oco/lab-tools/pull/518))

## [0.56.7](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.56.6...lpoco-manifest-v0.56.7) - 2026-11-28

### Added

- *(osfact)* enter mounts the declared kernel filesystems (binds) into the root before the chroot ([#515](https://github.com/linux-phone-oco/lab-tools/pull/515))

## [0.56.6](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.56.5...lpoco-manifest-v0.56.6) - 2026-11-28

### Other

- updated the following local packages: osfact

## [0.56.5](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.56.4...lpoco-manifest-v0.56.5) - 2026-11-28

### Added

- *(osfact)* enter logs the device's text, the dry run lists its lines, check_wait is declared ([#506](https://github.com/linux-phone-oco/lab-tools/pull/506))

## [0.56.4](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.56.3...lpoco-manifest-v0.56.4) - 2026-11-28

### Other

- updated the following local packages: osfact

## [0.56.3](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.56.2...lpoco-manifest-v0.56.3) - 2026-11-28

### Other

- updated the following local packages: osfact

## [0.56.2](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.56.1...lpoco-manifest-v0.56.2) - 2026-11-28

### Other

- updated the following local packages: osfact

## [0.56.1](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.56.0...lpoco-manifest-v0.56.1) - 2026-11-28

### Added

- *(osfact)* confirm the install way back by back_on and quote every plan value ([#492](https://github.com/linux-phone-oco/lab-tools/pull/492))

## [0.56.0](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.55.0...lpoco-manifest-v0.56.0) - 2026-11-28

### Added

- *(manifest)* read [device] serial_env from osfact's own Identity type ([#487](https://github.com/linux-phone-oco/lab-tools/pull/487))

## [0.55.0](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.54.0...lpoco-manifest-v0.55.0) - 2026-11-28

### Added

- *(manifest)* read [device] arch and the [install] tables from osfact's own types ([#484](https://github.com/linux-phone-oco/lab-tools/pull/484))

## [0.54.0](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.53.0...lpoco-manifest-v0.54.0) - 2026-11-28

### Added

- *(osfact)* the boot-format interface and its android-bootimg adapter, moved from lpoco-bringup ([#476](https://github.com/linux-phone-oco/lab-tools/pull/476))

## [0.53.0](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.52.0...lpoco-manifest-v0.53.0) - 2026-11-27

### Added

- *(bringup)* a part can be a nixpkgs program (busybox), proved by --rebuild ([#470](https://github.com/linux-phone-oco/lab-tools/pull/470))

## [0.52.0](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.51.0...lpoco-manifest-v0.52.0) - 2026-11-27

### Added

- *(bringup)* image ensure builds a static aarch64 binary from a crate at a commit ([#466](https://github.com/linux-phone-oco/lab-tools/pull/466))

## [0.51.0](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.50.0...lpoco-manifest-v0.51.0) - 2026-11-26

### Added

- *(manifest)* [kernels] way_back and back_on declare a phone's way back to its known good ([#452](https://github.com/linux-phone-oco/lab-tools/pull/452))

## [0.50.0](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.49.1...lpoco-manifest-v0.50.0) - 2026-11-26

### Added

- *(attended)* a named connection per system a phone boots ([#448](https://github.com/linux-phone-oco/lab-tools/pull/448))

## [0.49.1](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.49.0...lpoco-manifest-v0.49.1) - 2026-11-24

### Added

- *(layer)* the apk carries its own firmware rule, an OpenRC service and links ([#429](https://github.com/linux-phone-oco/lab-tools/pull/429))

## [0.49.0](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.48.0...lpoco-manifest-v0.49.0) - 2026-11-24

### Added

- *(layer)* the extractor's entry for the phone's firmware, never the vendor blobs ([#417](https://github.com/linux-phone-oco/lab-tools/pull/417))

## [0.48.0](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.47.0...lpoco-manifest-v0.48.0) - 2026-11-24

### Added

- *(health)* suspend cycle --trace switches the manifest's trace sites on across the suspend ([#406](https://github.com/linux-phone-oco/lab-tools/pull/406))

## [0.47.0](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.46.0...lpoco-manifest-v0.47.0) - 2026-11-23

### Added

- *(bringup)* image ensure builds a kernel from an int/ tag in the sandbox ([#373](https://github.com/linux-phone-oco/lab-tools/pull/373))

## [0.46.0](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.45.0...lpoco-manifest-v0.46.0) - 2026-11-23

### Added

- *(bringup)* image ensure - an image by sha256 from Nix's store, a cache or its recipe ([#368](https://github.com/linux-phone-oco/lab-tools/pull/368))

## [0.45.0](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.44.5...lpoco-manifest-v0.45.0) - 2026-11-23

### Added

- *(manifest)* [boot.to_bootloader] and restart2, a RESTART2 helper for the way to the bootloader ([#358](https://github.com/linux-phone-oco/lab-tools/pull/358))

## [0.44.5](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.44.4...lpoco-manifest-v0.44.5) - 2026-11-23

### Added

- *(lpoco)* lpoco-attended is tagged only when it changes ([#342](https://github.com/linux-phone-oco/lab-tools/pull/342))

## [0.44.4](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.44.3...lpoco-manifest-v0.44.4) - 2026-11-23

### Added

- *(host)* follow does not retry a failed release before every has passed ([#340](https://github.com/linux-phone-oco/lab-tools/pull/340))

## [0.44.3](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.44.2...lpoco-manifest-v0.44.3) - 2026-11-23

### Fixed

- *(layer)* boot.img plugin finds Debian's initrd; prove Debian through a real dpkg -i ([#339](https://github.com/linux-phone-oco/lab-tools/pull/339))

## [0.44.2](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.44.1...lpoco-manifest-v0.44.2) - 2026-11-23

### Added

- *(layer)* boot.img trigger per base for android-bootimg layers ([#335](https://github.com/linux-phone-oco/lab-tools/pull/335))

## [0.44.1](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.44.0...lpoco-manifest-v0.44.1) - 2026-11-23

### Added

- *(host)* follow holds every phone's keeper lease while it installs ([#333](https://github.com/linux-phone-oco/lab-tools/pull/333))

## [0.44.0](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.43.0...lpoco-manifest-v0.44.0) - 2026-11-23

### Added

- *(host)* [tools.NAME] installs another project's release binary at its pin, checked by its sha256 ([#331](https://github.com/linux-phone-oco/lab-tools/pull/331))

## [0.43.0](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.42.2...lpoco-manifest-v0.43.0) - 2026-11-23

### Added

- *(bringup)* kernel assemble and publish: record checks, then rhizoid assemble ([#330](https://github.com/linux-phone-oco/lab-tools/pull/330))

### Other

- a map at the top of the README and a README per crate ([#328](https://github.com/linux-phone-oco/lab-tools/pull/328))

## [0.42.2](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.42.1...lpoco-manifest-v0.42.2) - 2026-11-21

### Fixed

- *(host)* follow judges the installed lpoco against the pin ([#326](https://github.com/linux-phone-oco/lab-tools/pull/326))

## [0.42.1](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.42.0...lpoco-manifest-v0.42.1) - 2026-11-21

### Fixed

- *(devlab)* keeper release hardened: no-op when nothing held, tombstone first ([#324](https://github.com/linux-phone-oco/lab-tools/pull/324))

## [0.42.0](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.41.1...lpoco-manifest-v0.42.0) - 2026-11-21

### Added

- *(host)* follow installs only inside the [follow] window ([#321](https://github.com/linux-phone-oco/lab-tools/pull/321))

### Fixed

- *(devlab)* keeper release finds its lease by name from any folder ([#323](https://github.com/linux-phone-oco/lab-tools/pull/323))

## [0.41.1](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.41.0...lpoco-manifest-v0.41.1) - 2026-11-21

### Fixed

- *(host)* follow judges only FAIL lines of a check ([#319](https://github.com/linux-phone-oco/lab-tools/pull/319))

## [0.41.0](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.40.0...lpoco-manifest-v0.41.0) - 2026-11-20

### Added

- *(attended)* boot_once runs declared [kernels] pre_boot gates before fastboot boot ([#317](https://github.com/linux-phone-oco/lab-tools/pull/317))

## [0.40.0](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.39.2...lpoco-manifest-v0.40.0) - 2026-11-20

### Added

- *(devlab)* [connection] login = key reaches the phone by ssh -i its declared identity ([#316](https://github.com/linux-phone-oco/lab-tools/pull/316))

## [0.39.2](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.39.1...lpoco-manifest-v0.39.2) - 2026-11-20

### Added

- *(devlab)* a device with no login finds the suite commands not applicable ([#312](https://github.com/linux-phone-oco/lab-tools/pull/312))

## [0.39.1](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.39.0...lpoco-manifest-v0.39.1) - 2026-11-20

### Added

- *(attended)* boot_once checks the image's sha256 and the gadget's serial ([#310](https://github.com/linux-phone-oco/lab-tools/pull/310))

## [0.39.0](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.38.1...lpoco-manifest-v0.39.0) - 2026-11-20

### Added

- *(attended)* boot_once boots by fastboot from memory where the device says so ([#308](https://github.com/linux-phone-oco/lab-tools/pull/308))

## [0.38.1](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.38.0...lpoco-manifest-v0.38.1) - 2026-11-19

### Fixed

- *(attended)* EOF on stdin is no answer; with no terminal a prompt waits on its answer file ([#306](https://github.com/linux-phone-oco/lab-tools/pull/306))

## [0.38.0](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.37.3...lpoco-manifest-v0.38.0) - 2026-11-19

### Added

- *(lab)* the phone is reached by its declared transport (ssh, telnet, adb) and login ([#304](https://github.com/linux-phone-oco/lab-tools/pull/304))

## [0.37.3](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.37.2...lpoco-manifest-v0.37.3) - 2026-11-19

### Added

- *(attended)* a settling group settles the way backs of finished groups; leave_known_good is one ([#302](https://github.com/linux-phone-oco/lab-tools/pull/302))

## [0.37.2](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.37.1...lpoco-manifest-v0.37.2) - 2026-11-19

### Added

- *(attended)* named step groups with a way back, phone_ready and leave_known_good ([#300](https://github.com/linux-phone-oco/lab-tools/pull/300))

## [0.37.1](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.37.0...lpoco-manifest-v0.37.1) - 2026-11-19

### Added

- *(host)* a follow killed mid-install is stepped back by the next run ([#298](https://github.com/linux-phone-oco/lab-tools/pull/298))

## [0.37.0](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.36.0...lpoco-manifest-v0.37.0) - 2026-11-19

### Added

- *(host)* the follow and clones services read the lab they were prepared from ([#296](https://github.com/linux-phone-oco/lab-tools/pull/296))

## [0.36.0](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.35.1...lpoco-manifest-v0.36.0) - 2026-11-19

### Added

- *(host)* follow and prepare take one flock, so two runs never change the host together ([#293](https://github.com/linux-phone-oco/lab-tools/pull/293))

### Fixed

- *(host)* clones moves only commons places, names any other ([#295](https://github.com/linux-phone-oco/lab-tools/pull/295))

## [0.35.1](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.35.0...lpoco-manifest-v0.35.1) - 2026-11-19

### Added

- *(lab)* a try that no new boot answers reports the host's USB timeline for the phone ([#291](https://github.com/linux-phone-oco/lab-tools/pull/291))

## [0.35.0](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.34.2...lpoco-manifest-v0.35.0) - 2026-11-19

### Added

- *(host)* lpoco host clones fast-forwards the shared clones from a user timer ([#289](https://github.com/linux-phone-oco/lab-tools/pull/289))

## [0.34.2](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.34.1...lpoco-manifest-v0.34.2) - 2026-11-19

### Added

- *(lab)* lpoco-lab manifest check reads a device.toml as the host does, writing nothing ([#287](https://github.com/linux-phone-oco/lab-tools/pull/287))

## [0.34.1](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.34.0...lpoco-manifest-v0.34.1) - 2026-11-19

### Added

- *(attended)* boot_once and back_to_known_good skip when the kernel already runs ([#286](https://github.com/linux-phone-oco/lab-tools/pull/286))
- *(attended)* run --from STEP skips the steps before it; an --until stop names its --from ([#285](https://github.com/linux-phone-oco/lab-tools/pull/285))
- *(attended)* a prompt is filed and its answer file read, the terminal answering too ([#284](https://github.com/linux-phone-oco/lab-tools/pull/284))
- *(attended)* lpoco attended lift flags near-duplicate steps across device repos by body ([#282](https://github.com/linux-phone-oco/lab-tools/pull/282))

## [0.34.0](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.33.0...lpoco-manifest-v0.34.0) - 2026-11-19

### Added

- *(host)* lpoco host follow installs a newer release in a lease-free window and lands its pin ([#280](https://github.com/linux-phone-oco/lab-tools/pull/280))

## [0.33.0](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.32.2...lpoco-manifest-v0.33.0) - 2026-11-19

### Added

- *(host)* install the family's programs from release assets, hash checked, cargo as the fallback ([#278](https://github.com/linux-phone-oco/lab-tools/pull/278))

## [0.32.2](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.32.1...lpoco-manifest-v0.32.2) - 2026-11-19

### Added

- *(attended)* check --host runs the installed devlab on the manifest ([#276](https://github.com/linux-phone-oco/lab-tools/pull/276))

## [0.32.1](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.32.0...lpoco-manifest-v0.32.1) - 2026-11-19

### Added

- *(devlab)* kernel try --cmdline boots an installed kernel once with extra options ([#272](https://github.com/linux-phone-oco/lab-tools/pull/272))
- *(attended)* ship lpoco-attended with the family and refuse a stray word ([#274](https://github.com/linux-phone-oco/lab-tools/pull/274))
- *(attended)* an optional per-call time limit (--call-limit SECONDS) ([#275](https://github.com/linux-phone-oco/lab-tools/pull/275))

## [0.32.0](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.31.1...lpoco-manifest-v0.32.0) - 2026-11-19

### Added

- *(manifest)* homes for the attended keys; lpoco-attended reads dev() and proc() ([#270](https://github.com/linux-phone-oco/lab-tools/pull/270))

## [0.31.1](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.31.0...lpoco-manifest-v0.31.1) - 2026-11-19

### Added

- *(attended)* lpoco-attended new|run|check for a device repo's procedures ([#268](https://github.com/linux-phone-oco/lab-tools/pull/268))

## [0.31.0](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.30.0...lpoco-manifest-v0.31.0) - 2026-11-19

### Added

- *(attended)* boot_once and back_to_known_good read the device's [kernels] ([#267](https://github.com/linux-phone-oco/lab-tools/pull/267))
- *(attended)* physical acts over a Bench, the person by default ([#265](https://github.com/linux-phone-oco/lab-tools/pull/265))

## [0.30.0](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.29.6...lpoco-manifest-v0.30.0) - 2026-11-19

### Added

- *(attended)* wait_for_gadget reads the usb_id the device declares; [[host.gadget]] usb_id ([#264](https://github.com/linux-phone-oco/lab-tools/pull/264))
- *(attended)* the log files what the phone said to a passing step ([#262](https://github.com/linux-phone-oco/lab-tools/pull/262))

## [0.29.6](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.29.5...lpoco-manifest-v0.29.6) - 2026-11-19

### Added

- *(attended)* procedure() loads the named device's device.toml and hands devlab that file ([#260](https://github.com/linux-phone-oco/lab-tools/pull/260))

## [0.29.5](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.29.4...lpoco-manifest-v0.29.5) - 2026-11-19

### Added

- *(health)* suspend cycle --before/--after hooks ([#257](https://github.com/linux-phone-oco/lab-tools/pull/257))
- *(attended)* --until FIRST_PROMPT and --part NAME ([#259](https://github.com/linux-phone-oco/lab-tools/pull/259))

## [0.29.4](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.29.3...lpoco-manifest-v0.29.4) - 2026-11-19

### Added

- *(attended)* wait_for_usb is keyed to bring-up step gadget-enumerates ([#255](https://github.com/linux-phone-oco/lab-tools/pull/255))

## [0.29.3](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.29.2...lpoco-manifest-v0.29.3) - 2026-11-19

### Added

- *(attended)* library steps boot_once and back_to_known_good, tested on a stand-in ([#253](https://github.com/linux-phone-oco/lab-tools/pull/253))

## [0.29.2](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.29.1...lpoco-manifest-v0.29.2) - 2026-11-19

### Added

- *(attended)* library steps read_dmesg and wait_for_usb, tested on a stand-in and a fake bus ([#251](https://github.com/linux-phone-oco/lab-tools/pull/251))

## [0.29.1](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.29.0...lpoco-manifest-v0.29.1) - 2026-11-19

### Added

- *(attended)* library steps dmesg_clean, check_probe, wait_for_phone, tested on a stand-in ([#250](https://github.com/linux-phone-oco/lab-tools/pull/250))

### Other

- *(attended)* the example names the release that carries it ([#248](https://github.com/linux-phone-oco/lab-tools/pull/248))

## [0.29.0](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.28.3...lpoco-manifest-v0.29.0) - 2026-11-19

### Added

- *(attended)* lpoco-attended, a lane's attended procedure as free functions over one Step type ([#247](https://github.com/linux-phone-oco/lab-tools/pull/247))

### Other

- *(bringup)* the attended example names the release that carries it ([#245](https://github.com/linux-phone-oco/lab-tools/pull/245))

## [0.28.3](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.28.2...lpoco-manifest-v0.28.3) - 2026-11-19

### Added

- *(bringup)* attended, a library for a lane's attended procedure as a list of named steps ([#243](https://github.com/linux-phone-oco/lab-tools/pull/243))

## [0.28.2](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.28.1...lpoco-manifest-v0.28.2) - 2026-11-19

### Other

- *(bringup)* the bisect test decodes the kernel frame without the dtb behind it ([#241](https://github.com/linux-phone-oco/lab-tools/pull/241))

## [0.28.1](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.28.0...lpoco-manifest-v0.28.1) - 2026-11-19

### Other

- *(devlab)* the hold test locks a folder of its own, not the lab user's state folder ([#239](https://github.com/linux-phone-oco/lab-tools/pull/239))

## [0.28.0](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.27.3...lpoco-manifest-v0.28.0) - 2026-11-19

### Added

- *(layer)* apk also writes the cmdline to /usr/lib/kernel-cmdline.d/50-NAME.conf ([#237](https://github.com/linux-phone-oco/lab-tools/pull/237))

## [0.27.3](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.27.2...lpoco-manifest-v0.27.3) - 2026-11-19

### Added

- *(layer)* apk gets Nura's /etc/deviceinfo from [boot] and [device] ([#235](https://github.com/linux-phone-oco/lab-tools/pull/235)) ([#235](https://github.com/linux-phone-oco/lab-tools/pull/235))

## [0.27.2](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.27.1...lpoco-manifest-v0.27.2) - 2026-11-19

### Added

- *(layer)* refuse a modules/ symlink that leaves the module tree ([#233](https://github.com/linux-phone-oco/lab-tools/pull/233))

## [0.27.1](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.27.0...lpoco-manifest-v0.27.1) - 2026-11-19

### Added

- *(layer)* apk -boot package with mkinitfs module globs and a feature scriptlet ([#231](https://github.com/linux-phone-oco/lab-tools/pull/231))

## [0.27.0](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.26.1...lpoco-manifest-v0.27.0) - 2026-11-19

### Added

- *(layer)* --kernel-build packs a finished kernel build as linux-NAME for arm64 ([#229](https://github.com/linux-phone-oco/lab-tools/pull/229))

## [0.26.1](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.26.0...lpoco-manifest-v0.26.1) - 2026-11-19

### Other

- *(layer)* pack_run asserts the written postinstall is the one nfpm is given ([#227](https://github.com/linux-phone-oco/lab-tools/pull/227))

## [0.26.0](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.25.0...lpoco-manifest-v0.26.0) - 2026-11-19

### Added

- *(layer)* [layer.names.FORMAT] names a dependency token per package format ([#225](https://github.com/linux-phone-oco/lab-tools/pull/225))

## [0.25.0](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.24.3...lpoco-manifest-v0.25.0) - 2026-11-19

### Added

- *(layer)* lpoco layer pack applies the systemd preset after install, on first install only ([#223](https://github.com/linux-phone-oco/lab-tools/pull/223))

## [0.24.3](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.24.2...lpoco-manifest-v0.24.3) - 2026-11-19

### Other

- lpoco layer pack run against a stand-in nfpm ([#221](https://github.com/linux-phone-oco/lab-tools/pull/221))

## [0.24.2](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.24.1...lpoco-manifest-v0.24.2) - 2026-11-19

### Added

- *(layer)* lpoco layer pack refuses an unpackable layer and removes stale packages ([#219](https://github.com/linux-phone-oco/lab-tools/pull/219))

## [0.24.1](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.24.0...lpoco-manifest-v0.24.1) - 2026-11-19

### Added

- *(layer)* lpoco layer pack - the device layer as nfpm packages for apk, deb, rpm and archlinux ([#217](https://github.com/linux-phone-oco/lab-tools/pull/217))

## [0.24.0](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.23.0...lpoco-manifest-v0.24.0) - 2026-11-19

### Added

- *(manifest)* [layer] table - files, dependency tokens, kernel, boot, firmware, early modules ([#212](https://github.com/linux-phone-oco/lab-tools/pull/212))

## [0.23.0](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.22.2...lpoco-manifest-v0.23.0) - 2026-11-19

### Added

- *(health)* suspend cycle stops and restarts [health] suspend_stop services ([#209](https://github.com/linux-phone-oco/lab-tools/pull/209))

## [0.22.2](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.22.1...lpoco-manifest-v0.22.2) - 2026-11-19

### Added

- *(health)* test-layer-quiet base check, and each report says which layer the phone booted ([#207](https://github.com/linux-phone-oco/lab-tools/pull/207))

## [0.22.1](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.22.0...lpoco-manifest-v0.22.1) - 2026-11-19

### Fixed

- *(bringup)* dt-check's verdict comes from the schema's output, defconfig first, tools baked in ([#205](https://github.com/linux-phone-oco/lab-tools/pull/205))

### Other

- MIT OR Apache-2.0 with LICENSE texts, SPDX headers, REUSE.toml and a licence check ([#203](https://github.com/linux-phone-oco/lab-tools/pull/203))

## [0.22.0](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.21.2...lpoco-manifest-v0.22.0) - 2026-11-19

### Added

- *(host)* name a phone user config that drifts from its default or base copy ([#201](https://github.com/linux-phone-oco/lab-tools/pull/201))

## [0.21.2](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.21.1...lpoco-manifest-v0.21.2) - 2026-11-19

### Added

- *(bringup)* dt-check binding|dtbs, the kernel's devicetree checks in a digest-pinned container ([#199](https://github.com/linux-phone-oco/lab-tools/pull/199))

## [0.21.1](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.21.0...lpoco-manifest-v0.21.1) - 2026-11-19

### Added

- *(bringup)* reference capture and diff, the stock OS against our boot ([#197](https://github.com/linux-phone-oco/lab-tools/pull/197))

## [0.21.0](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.20.1...lpoco-manifest-v0.21.0) - 2026-11-18

### Added

- *(bringup)* [boot.gadget] console = "ffs" makes the init start the FunctionFS ACM helper ([#195](https://github.com/linux-phone-oco/lab-tools/pull/195))

### Other

- *(ffs-acm)* license MIT OR Apache-2.0, like the rest of the lpoco family ([#194](https://github.com/linux-phone-oco/lab-tools/pull/194))

## [0.20.1](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.20.0...lpoco-manifest-v0.20.1) - 2026-11-18

### Added

- *(ffs-acm)* the FunctionFS ACM console helper joins the family ([#192](https://github.com/linux-phone-oco/lab-tools/pull/192))

## [0.20.0](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.19.0...lpoco-manifest-v0.20.0) - 2026-11-18

### Other

- *(manifest)* ShellWord - a gadget word the init cannot carry cannot be held ([#190](https://github.com/linux-phone-oco/lab-tools/pull/190))

## [0.19.0](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.18.3...lpoco-manifest-v0.19.0) - 2026-11-18

### Added

- *(bringup)* [boot.gadget] window - a read-only log LUN in the init ([#188](https://github.com/linux-phone-oco/lab-tools/pull/188))

## [0.18.3](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.18.2...lpoco-manifest-v0.18.3) - 2026-11-18

### Added

- *(bringup)* initramfs files - the init's DHCP and selftest files shipped with it ([#186](https://github.com/linux-phone-oco/lab-tools/pull/186))

## [0.18.2](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.18.1...lpoco-manifest-v0.18.2) - 2026-11-18

### Added

- *(manifest)* a bad [boot.gadget] word is refused when device.toml is read ([#185](https://github.com/linux-phone-oco/lab-tools/pull/185))

## [0.18.1](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.18.0...lpoco-manifest-v0.18.1) - 2026-11-18

### Other

- *(health)* mark the keep-awake as a workaround for sxmo-autosuspend-backoff ([#181](https://github.com/linux-phone-oco/lab-tools/pull/181))

## [0.18.0](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.17.1...lpoco-manifest-v0.18.0) - 2026-11-18

### Added

- *(manifest)* device.toml declared once in Rust, unknown fields refused, schema projected ([#179](https://github.com/linux-phone-oco/lab-tools/pull/179))

## [0.17.1](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-manifest-v0.17.0...lpoco-manifest-v0.17.1) - 2026-11-18

### Added

- device.toml declared once: every table and field, unknown ones refused by devlab, host and bringup alike, its JSON Schema (draft-07) projected and committed
