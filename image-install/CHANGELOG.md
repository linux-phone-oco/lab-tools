# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.0.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.9.0](https://github.com/linux-phone-oco/lab-tools/compare/image-install-v0.8.0...image-install-v0.9.0) - 2026-12-29

### Added

- *(image-install)* a put-back plan goes on under the battery floor; an ok word may be declared

### Fixed

- *(image-install)* --help and --version into a closed pipe end with status 0, not a panic

## [0.8.0](https://github.com/linux-phone-oco/lab-tools/compare/image-install-v0.7.1...image-install-v0.8.0) - 2026-12-29

### Added

- *(image-install)* a declared battery floor is held at the bootloader before anything is sent

## [0.7.1](https://github.com/linux-phone-oco/lab-tools/compare/image-install-v0.7.0...image-install-v0.7.1) - 2026-12-29

### Fixed

- *(image-install)* a run holds its own output and logs its failure, whatever becomes of its caller

## [0.7.0](https://github.com/linux-phone-oco/lab-tools/compare/image-install-v0.6.0...image-install-v0.7.0) - 2026-12-28

### Added

- *(image-install)* the declaration says how long the plan's probe may take, `probe_wait`

### Fixed

- *(image-install)* a probe that fails is named with its time, and no system or adb is assumed

## [0.6.0](https://github.com/linux-phone-oco/lab-tools/compare/image-install-v0.5.0...image-install-v0.6.0) - 2026-12-28

### Added

- *(image-install)* probe now runs the write's own script on the phone against its own files

### Other

- *(image-install)* hold a write's scripts and a slot dry run to the text of 0.5.0

## [0.5.0](https://github.com/linux-phone-oco/lab-tools/compare/image-install-v0.4.1...image-install-v0.5.0) - 2026-12-28

### Added

- *(image-install)* say in the dry run whether a piece's time is declared
- *(image-install)* reckon the read-back room from the device's declared piece time
- *(image-install)* let a plan of writes restart a failed check into the bootloader

### Fixed

- *(image-install)* a read whose line ends badly is not read; cat and head -c are asked first
- *(image-install)* refuse in a dry run the writes the lease cannot hold
- *(image-install)* say a read that a dd failed as not read, not as another image
- *(image-install)* count the earlier reads in what a write needs of the lease
- *(image-install)* read each piece in whole blocks, the tools asked first
- *(image-install)* say not read and not known where nothing was heard
- *(image-install)* say restart2 is lacking only where the writer answered so
- *(image-install)* refuse before boot a write the lease can never hold
- *(image-install)* say that an unconfirmed restart by the word restarts plain
- *(image-install)* write no stall wait into a plan at its default
- *(image-install)* say that fastboot boot failed, not that the image never started
- *(image-install)* name a limit only where that limit is what cut a line
- *(image-install)* count only a finished piece as a long line's progress, and say how far it is
- *(image-install)* hold room under the lease for the read-backs of a write
- *(image-install)* give up a read-back only once it stands still

### Other

- *(image-install)* the progress test module goes after the items of install.rs
- *(image-install)* the refusal counts earlier reads; a short dd of status 0 can still say differs
- *(image-install)* pin the piece time where the stall wait is under the default
- *(image-install)* say the refusals before boot, the read-back time and what slot writes lack
- *(image-install)* pin the words past the hard limit, and what the restart test holds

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
