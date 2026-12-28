# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.0.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.4.1](https://github.com/linux-phone-oco/lab-tools/compare/image-install-v0.4.0...image-install-v0.4.1) - 2026-12-28

### Other

- boot the virtual machines on a kernel the environment names
- ignore the virtual-machine tests on the runner, which has none
- fail or ignore with the reason instead of skipping
- find programs on PATH, not at fixed places

## [0.4.0](https://github.com/linux-phone-oco/lab-tools/compare/image-install-v0.3.0...image-install-v0.4.0) - 2026-12-27

### Added

- *(image-install)* never write the slot the device runs from or keeps

### Fixed

- *(image-install)* pass no dry run or check of a slot plan without a target
- *(image-install)* run no slot plan that names no target slot
- *(image-install)* refuse an image larger than its partition before writing

## [0.3.0](https://github.com/linux-phone-oco/lab-tools/compare/image-install-v0.2.2...image-install-v0.3.0) - 2026-12-25

### Added

- *(image-install)* a phone without slots enters its root by partlabel
- *(image-install)* a phone without slots gets its images, by partlabel, read back

## [0.2.2](https://github.com/linux-phone-oco/lab-tools/compare/image-install-v0.2.1...image-install-v0.2.2) - 2026-12-24

### Other

- a pack's files are in OUT/SHA12, in the two READMEs outside osfact that said OUT

## [0.2.1](https://github.com/linux-phone-oco/lab-tools/compare/image-install-v0.2.0...image-install-v0.2.1) - 2026-12-24

### Fixed

- a real phone run held to the agents' CPUs goes on in a scope of its own in app.slice

## [0.2.0](https://github.com/linux-phone-oco/lab-tools/compare/image-install-v0.1.0...image-install-v0.2.0) - 2026-12-23

### Added

- *(image-install)* a plan names its declaration, and a run refuses one that reads differently ([#911](https://github.com/linux-phone-oco/lab-tools/pull/911))

## [0.1.0] - 2026-12-23

### Added

- *(image-install)* osfact's install side as its own program: `plan now --device FILE --set FILE` makes the plans from an image set, `run now --plan FILE` runs one, `check` asks a declaration and a plan, `schema --kind install`; README.md, "Coming from osfact's install"
