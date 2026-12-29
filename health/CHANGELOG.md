# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.0.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.69.0](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.68.0...lpoco-health-v0.69.0) - 2026-12-29

### Added

- *(host)* the lab host's system files are two packages, the public one from [grenudi]

### Fixed

- *(host)* the one local package of before the split is replaced, never taken for the public one

### Other

- *(host)* after the line nothing is left to do, and the PKGBUILD fetches at the release's tag
- *(host)* both packages are installed and taken back in a throwaway Arch

## [0.68.0](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.67.9...lpoco-health-v0.68.0) - 2026-12-29

### Added

- *(host)* [releases] limit declares how long a release landing may take
- *(host)* the lab host's system files are one local package

## [0.67.9](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.67.8...lpoco-health-v0.67.9) - 2026-12-29

### Added

- *(health)* lpoco-day.timer and part health/day sample a root every minute
- *(health)* the health report carries the day's six lines
- *(health)* `day` samples a phone's day by itself and judges it in six lines
- *(image-install)* a put-back plan goes on under the battery floor; an ok word may be declared

### Fixed

- *(image-install)* --help and --version into a closed pipe end with status 0, not a panic

## [0.67.8](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.67.7...lpoco-health-v0.67.8) - 2026-12-29

### Added

- *(manifest)* a gadget's USB link has a label, and its three fields are checked where read

## [0.67.7](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.67.6...lpoco-health-v0.67.7) - 2026-12-29

### Added

- *(image-install)* a declared battery floor is held at the bootloader before anything is sent

### Fixed

- *(osfact)* a root's units are switched on by its own systemctl, never the packing machine's ([#1012](https://github.com/linux-phone-oco/lab-tools/pull/1012))

### Other

- update Cargo.lock dependencies

## [0.67.6](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.67.5...lpoco-health-v0.67.6) - 2026-12-29

### Added

- *(manifest)* [health] declares a phone's day by itself - its length and limits

## [0.67.5](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.67.4...lpoco-health-v0.67.5) - 2026-12-28

### Added

- *(image-install)* the declaration says how long the plan's probe may take, `probe_wait`

### Fixed

- *(image-install)* a probe that fails is named with its time, and no system or adb is assumed

## [0.67.4](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.67.3...lpoco-health-v0.67.4) - 2026-12-28

### Added

- *(hang-shutdown)* a test module that makes the kernel's device shutdown hang, built per kernel

### Fixed

- *(host)* no rule file, and no root step, for a device whose gadgets ask no rule

### Other

- *(health)* seen on surya, the watchdog ends a hung restart and a hung poweroff

## [0.67.3](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.67.2...lpoco-health-v0.67.3) - 2026-12-28

### Added

- *(devlab)* the door says its ending in one declared last line on standard error
- *(devlab)* --within bounds phone sh and root
- *(devlab)* phone sh and root exit with the command's status, the door's endings named
- *(devlab)* phone sh and root pass output as it comes

### Fixed

- *(devlab)* --within keeps a telnet phone's last output, and a full standard error changes nothing
- *(devlab)* the door where this machine fails, a telnet phone restarts or output is no text

## [0.67.2](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.67.1...lpoco-health-v0.67.2) - 2026-12-28

### Added

- *(health)* a report says which set, kernel build and root it was written on
- *(devlab)* watch keeps what it saw, answers status and tries again
- *(host)* check says what a device's watcher could not file or name
- *(manifest)* [own_system] declares what the phone's own system is

### Fixed

- *(health)* a kernel release that cannot be read is null, not an empty word
- *(devlab)* unread declaration owns no start; kept word stands; land's words kept
- *(devlab)* file reports by system, ping only for own, drop tad render
- *(host)* what a watcher's check line embeds cannot form a failing line

### Other

- *(health)* the shutdown bound as walleye showed it, and what a held hook does not show

## [0.67.1](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.67.0...lpoco-health-v0.67.1) - 2026-12-28

### Added

- *(image-install)* probe now runs the write's own script on the phone against its own files

### Other

- *(image-install)* hold a write's scripts and a slot dry run to the text of 0.5.0

## [0.67.0](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.66.11...lpoco-health-v0.67.0) - 2026-12-28

### Added

- *(image-install)* reckon the read-back room from the device's declared piece time
- *(image-install)* let a plan of writes restart a failed check into the bootloader
- *(image-install)* say in the dry run whether a piece's time is declared

### Fixed

- *(host)* follow does not judge whose a reworded fault is, and says what its rule cannot tell
- *(host)* follow refuses a release only for what it made worse
- *(image-install)* say that fastboot boot failed, not that the image never started
- *(image-install)* count only a finished piece as a long line's progress, and say how far it is
- *(image-install)* give up a read-back only once it stands still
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
- *(image-install)* name a limit only where that limit is what cut a line
- *(image-install)* hold room under the lease for the read-backs of a write

### Other

- *(image-install)* the progress test module goes after the items of install.rs
- *(image-install)* the refusal counts earlier reads; a short dd of status 0 can still say differs
- *(image-install)* pin the piece time where the stall wait is under the default
- *(image-install)* say the refusals before boot, the read-back time and what slot writes lack
- *(image-install)* pin the words past the hard limit, and what the restart test holds

## [0.66.11](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.66.10...lpoco-health-v0.66.11) - 2026-12-28

### Added

- *(health)* check that the restart word's program is there
- *(parts)* name the restart word alone, boot/restart-word

### Other

- *(osfact)* hold what mark-and-restart resolves to, and the restart word

## [0.66.10](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.66.9...lpoco-health-v0.66.10) - 2026-12-28

### Added

- *(health)* a shutdown that hangs is ended by sysrq, and the watchdog leg is checked
- *(osfact)* debian parts shutdown-ends/sysrq and shutdown-ends/watchdog

### Fixed

- *(health)* the check of the shutdown legs passes shellcheck
- *(health)* arm nothing under an exitrd, and call an unread record not known
- *(health)* the check of the shutdown legs loads the library itself
- *(health)* arm only while the system shuts down, and say what was not bounded
- *(osfact)* both shutdown-ends parts place the check of their legs

### Other

- *(health)* no arm under an exitrd, an unread record, and a container not covered
- *(health)* what was read in which version, seen where, and owed to a phone
- *(health)* the hook run on made-up phones, and the three shutdown lines
- *(bringup)* a hung poweroff needs sysrq b after o, and the test says so
- *(bringup)* a hung driver shutdown in QEMU is ended only with the hook
- *(lease-petter)* another program can leave a process of its own

## [0.66.9](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.66.8...lpoco-health-v0.66.9) - 2026-12-28

### Other

- find programs on PATH, not at fixed places
- the tests main has since brought follow the same rule
- stand for a phone's kernel where the host's keeps parts as modules
- boot the virtual machines on a kernel the environment names
- ignore the virtual-machine tests on the runner, which has none
- fail or ignore with the reason instead of skipping
- the programs a stand-in calls are found on PATH too

## [0.66.8](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.66.7...lpoco-health-v0.66.8) - 2026-12-28

### Added

- *(health)* mark-when-well, the booted slot marked only after came-up says well
- *(bringup)* a swapped image carries its own image word
- *(parts)* boot/mark-when-well, a root that marks its own slot
- *(osfact)* a boot image says which image it is, in the word lpoco.image=

### Fixed

- *(health)* the slot's write is claimed in one act and its note trusted only whole
- *(health)* the slot is written once a start and marked only when whole

### Other

- *(health)* partly_written, the deadline's floor and the hand run that writes
- *(health)* images are stamped from lpoco-bringup 0.66.8
- *(health)* what a lab keeps and sees around the slot mark

## [0.66.7](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.66.6...lpoco-health-v0.66.7) - 2026-12-27

### Fixed

- *(health)* came-up never quotes a partition's GUID

## [0.66.6](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.66.5...lpoco-health-v0.66.6) - 2026-12-27

### Added

- *(health)* came-up, the one judge of a default start from storage

## [0.66.5](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.66.4...lpoco-health-v0.66.5) - 2026-12-27

### Added

- *(image-install)* never write the slot the device runs from or keeps

### Fixed

- *(image-install)* run no slot plan that names no target slot
- *(image-install)* pass no dry run or check of a slot plan without a target
- *(image-install)* refuse an image larger than its partition before writing

### Other

- *(manifest)* every reader of device.toml reads [install] target_slot

## [0.66.4](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.66.3...lpoco-health-v0.66.4) - 2026-12-27

### Added

- *(health)* a root writes the petter's lease itself while it is well (part health/up)

## [0.66.3](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.66.2...lpoco-health-v0.66.3) - 2026-12-27

### Added

- *(ffs-acm)* restart2 reaches a root as lpoco-restart2, a .deb and an apk
- *(osfact)* the part boot/mark-and-restart brings qbootctl and restart2

### Other

- *(host)* follow's tests tell a stub that ran from a word in a path

## [0.66.2](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.66.1...lpoco-health-v0.66.2) - 2026-12-26

### Fixed

- *(lpoco-lab)* one phone no longer waits for the other's lease

## [0.66.1](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.66.0...lpoco-health-v0.66.1) - 2026-12-25

### Fixed

- *(health)* the modem's condition and check wait for one settled answer

### Other

- *(lpoco-lab)* the two-unproven refusal reads the same with either count

## [0.66.0](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.65.14...lpoco-health-v0.66.0) - 2026-12-25

### Added

- *(bringup)* a start image finds its root, enters it by itself, or gives the word
- *(osfact)* a pack refuses two unproven changes and says its image's kernel

## [0.65.14](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.65.13...lpoco-health-v0.65.14) - 2026-12-25

### Added

- *(osfact)* a part and what only it needs are one unproven change
- *(lpoco-promote)* the one procedure that makes a judged candidate a phone's default

### Fixed

- *(osfact)* debian names qmi-utils libqmi-utils

## [0.65.13](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.65.12...lpoco-health-v0.65.13) - 2026-12-25

### Added

- *(devlab)* lpoco lab judge answers what it accepted, compares two reports, judges a boot word
- *(image-install)* a phone without slots enters its root by partlabel
- *(image-install)* a phone without slots gets its images, by partlabel, read back

### Other

- *(devlab)* the hold test waits for the lock to be free, to a bound

## [0.65.12](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.65.11...lpoco-health-v0.65.12) - 2026-12-24

### Added

- *(manifest)* lpoco-manifest hands on osfact's boot image format, android_bootimg
- *(osfact)* [**breaking**] pack each image set into a folder named by its content
- *(osfact)* [**breaking**] an apk root takes a lab's own package from its file, as a deb root does
- *(packaging)* rmtfs-fsg-oem, tqftpserv-git and diag-router in our apk repository
- *(osfact)* debian's own parts no-storage and lab/words-to-the-kernel-log
- *(osfact)* the commons part stays-as-built keeps a Debian root's timers off
- *(osfact)* a root carries its declared date as the clock's floor

### Fixed

- *(devlab)* the judge carries the commons part stays-as-built

### Other

- a pack's files are in OUT/SHA12, in the two READMEs outside osfact that said OUT

## [0.65.11](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.65.10...lpoco-health-v0.65.11) - 2026-12-24

### Added

- *(health)* lpoco-health verdict exits by this start's latest report, so a check reads no words
- *(health)* each report line says what its clock rests on: measured, by whom and when, or floor
- *(lease-petter)* the petter restarts by its line however its petting process ends
- *(bringup)* the cable's DHCP lease lasts as [boot.gadget] dhcp_lease says

### Fixed

- *(health)* reports carry no addresses
- *(osfact)* a phone partition is mounted so that not one sector of it changes
- *(devlab)* a boot of one phone waits on the lab machine's USB while another phone's keeper has it
- a real phone run held to the agents' CPUs goes on in a scope of its own in app.slice

## [0.65.10](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.65.9...lpoco-health-v0.65.10) - 2026-12-24

### Other

- land-check runs the tests a change can break, side by side, the whole when in doubt ([#928](https://github.com/linux-phone-oco/lab-tools/pull/928))

## [0.65.9](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.65.8...lpoco-health-v0.65.9) - 2026-12-24

### Added

- *(text-tidy)* a check that tracked text uses stand-ins
- *(root-finder)* lpoco-root-finder, is there a root of ours on the partition of a name
- *(devlab)* lpoco lab phone outside-login reads what a phone's sshd offers
- *(devlab)* lpoco lab judge says whether a composition is proven, no worse than N

### Other

- *(bringup)* each probe of the root writes its init in a folder of its own

## [0.65.8](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.65.7...lpoco-health-v0.65.8) - 2026-12-24

### Fixed

- *(devlab)* gather keeps the phone's reports on the lab machine, never in a lab's repository ([#922](https://github.com/linux-phone-oco/lab-tools/pull/922))

## [0.65.7](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.65.6...lpoco-health-v0.65.7) - 2026-12-24

### Fixed

- command output that is kept or passed on is never made text lossily ([#915](https://github.com/linux-phone-oco/lab-tools/pull/915))

## [0.65.6](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.65.5...lpoco-health-v0.65.6) - 2026-12-24

### Fixed

- *(devlab)* phone sh and root pass the phone's output on byte for byte ([#913](https://github.com/linux-phone-oco/lab-tools/pull/913))

## [0.65.5](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.65.4...lpoco-health-v0.65.5) - 2026-12-23

### Added

- *(image-install)* a plan names its declaration, and a run refuses one that reads differently ([#911](https://github.com/linux-phone-oco/lab-tools/pull/911))

## [0.65.4](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.65.3...lpoco-health-v0.65.4) - 2026-12-23

### Fixed

- *(health)* the storage check reads df -Pk, which busybox answers, and says not known for no number ([#909](https://github.com/linux-phone-oco/lab-tools/pull/909))

## [0.65.3](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.65.2...lpoco-health-v0.65.3) - 2026-12-23

### Fixed

- *(health)* lab-pieces asks dpkg on a Debian root, and says not known instead of missing ([#905](https://github.com/linux-phone-oco/lab-tools/pull/905))

## [0.65.2](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.65.1...lpoco-health-v0.65.2) - 2026-12-23

### Added

- *(layer)* pack a device's boot image as its [boot] declares it, and say what a run leaves out ([#902](https://github.com/linux-phone-oco/lab-tools/pull/902))

## [0.65.1](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.65.0...lpoco-health-v0.65.1) - 2026-12-23

### Fixed

- *(osfact)* [**breaking**] switch a timed service on by its timer and stop a build on a unit left off ([#900](https://github.com/linux-phone-oco/lab-tools/pull/900))

## [0.65.0](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.64.2...lpoco-health-v0.65.0) - 2026-12-23

### Added

- *(bringup)* [**breaking**] the init hands the phone over to a full root ([#895](https://github.com/linux-phone-oco/lab-tools/pull/895))

### Other

- *(devlab)* the notify test waits for a curl shim that is still open for writing ([#896](https://github.com/linux-phone-oco/lab-tools/pull/896))

## [0.64.2](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.64.1...lpoco-health-v0.64.2) - 2026-12-23

### Added

- *(health)* the release carries the arm64 .debs of lpoco-health and console-scale ([#890](https://github.com/linux-phone-oco/lab-tools/pull/890))

## [0.64.1](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.64.0...lpoco-health-v0.64.1) - 2026-12-23

### Fixed

- *(health)* with no declaration the parts say not measured, never failing ([#888](https://github.com/linux-phone-oco/lab-tools/pull/888))

## [0.64.0](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.63.3...lpoco-health-v0.64.0) - 2026-12-23

### Added

- *(image-install)* [**breaking**] osfact's device side moves to image-install; osfact makes images only ([#885](https://github.com/linux-phone-oco/lab-tools/pull/885))

## [0.63.3](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.63.2...lpoco-health-v0.63.3) - 2026-12-23

### Added

- *(osfact)* a pack names the [package_files] table it does not take ([#881](https://github.com/linux-phone-oco/lab-tools/pull/881))

## [0.63.2](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.63.1...lpoco-health-v0.63.2) - 2026-12-23

### Added

- *(osfact)* a kept file that may not be passed on says so beside itself ([#879](https://github.com/linux-phone-oco/lab-tools/pull/879))

## [0.63.1](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.63.0...lpoco-health-v0.63.1) - 2026-12-23

### Fixed

- *(osfact)* [**breaking**] a Debian root has udev and kmod by the distribution file ([#874](https://github.com/linux-phone-oco/lab-tools/pull/874))

## [0.63.0](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.62.11...lpoco-health-v0.63.0) - 2026-12-23

### Added

- *(bringup)* [**breaking**] the generated init starts each declared [[boot.start]] program ([#872](https://github.com/linux-phone-oco/lab-tools/pull/872))

## [0.62.11](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.62.10...lpoco-health-v0.62.11) - 2026-12-23

### Added

- *(osfact)* [**breaking**] a package that is only a file of the lab goes into a root ([#870](https://github.com/linux-phone-oco/lab-tools/pull/870))

## [0.62.10](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.62.9...lpoco-health-v0.62.10) - 2026-12-23

### Added

- *(ffs-acm)* restart2 released as a static aarch64 binary with its sha256 ([#867](https://github.com/linux-phone-oco/lab-tools/pull/867))

## [0.62.9](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.62.8...lpoco-health-v0.62.9) - 2026-12-23

### Added

- *(lease-petter)* walleye's petter becomes the shared lpoco-lease-petter ([#865](https://github.com/linux-phone-oco/lab-tools/pull/865))

## [0.62.8](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.62.7...lpoco-health-v0.62.8) - 2026-12-23

### Fixed

- *(osfact)* a Debian root makes its ssh host keys at its first start ([#862](https://github.com/linux-phone-oco/lab-tools/pull/862))

## [0.62.7](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.62.6...lpoco-health-v0.62.7) - 2026-12-23

### Added

- *(osfact)* verify says whether a file can be run as its composition says ([#860](https://github.com/linux-phone-oco/lab-tools/pull/860))

## [0.62.6](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.62.5...lpoco-health-v0.62.6) - 2026-12-23

### Added

- *(osfact)* a part says an interface's address; the distribution says what sets it ([#858](https://github.com/linux-phone-oco/lab-tools/pull/858))

## [0.62.5](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.62.4...lpoco-health-v0.62.5) - 2026-12-23

### Added

- *(osfact)* a part says which service a package brings must stay off ([#855](https://github.com/linux-phone-oco/lab-tools/pull/855))

## [0.62.4](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.62.3...lpoco-health-v0.62.4) - 2026-12-23

### Added

- *(osfact)* a run writes image-set.json; the root and the boot image can each be made alone ([#852](https://github.com/linux-phone-oco/lab-tools/pull/852))

## [0.62.3](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.62.2...lpoco-health-v0.62.3) - 2026-12-23

### Other

- *(osfact)* the lease of the whole device, refused since 0.40, leaves the reader ([#849](https://github.com/linux-phone-oco/lab-tools/pull/849))

## [0.62.2](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.62.1...lpoco-health-v0.62.2) - 2026-12-23

### Added

- *(osfact)* [**breaking**] a Debian root is built by a Debian of osfact's own, pinned by date ([#847](https://github.com/linux-phone-oco/lab-tools/pull/847))

## [0.62.1](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.62.0...lpoco-health-v0.62.1) - 2026-12-23

### Added

- *(osfact)* a pack keeps its package files, and a later pack installs from them ([#843](https://github.com/linux-phone-oco/lab-tools/pull/843))

## [0.62.0](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.61.6...lpoco-health-v0.62.0) - 2026-12-23

### Other

- *(osfact)* [**breaking**] making an image names nothing that reaches a device ([#839](https://github.com/linux-phone-oco/lab-tools/pull/839))

## [0.61.6](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.61.5...lpoco-health-v0.61.6) - 2026-12-20

### Added

- *(osfact)* an image declares its root's sum, and pack holds the packed root to it ([#834](https://github.com/linux-phone-oco/lab-tools/pull/834))

## [0.61.5](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.61.4...lpoco-health-v0.61.5) - 2026-12-20

### Added

- *(osfact)* the started image proves the slot it started from before the root is entered ([#832](https://github.com/linux-phone-oco/lab-tools/pull/832))

## [0.61.4](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.61.3...lpoco-health-v0.61.4) - 2026-12-20

### Other

- *(devlab)* every lpoco-lab command is declared once; a missing mapping fails the tests ([#830](https://github.com/linux-phone-oco/lab-tools/pull/830))

## [0.61.3](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.61.2...lpoco-health-v0.61.3) - 2026-12-20

### Other

- *(host)* lpoco-host's main.rs is the dispatcher: one module per verb ([#827](https://github.com/linux-phone-oco/lab-tools/pull/827))

## [0.61.2](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.61.1...lpoco-health-v0.61.2) - 2026-12-20

### Added

- *(osfact)* the way back reaches the bootloader through the started image's own shell ([#824](https://github.com/linux-phone-oco/lab-tools/pull/824))

## [0.61.1](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.61.0...lpoco-health-v0.61.1) - 2026-12-20

### Fixed

- *(ci)* e2fsprogs comes from the first of two sources that gives the pinned file ([#825](https://github.com/linux-phone-oco/lab-tools/pull/825))

### Other

- *(host)* lpoco-host's lib.rs is its surface only: thirteen purpose modules ([#822](https://github.com/linux-phone-oco/lab-tools/pull/822))

## [0.61.0](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.60.10...lpoco-health-v0.61.0) - 2026-12-20

### Other

- *(host)* one timer module for the follow, clones and releases units ([#819](https://github.com/linux-phone-oco/lab-tools/pull/819))

## [0.60.10](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.60.9...lpoco-health-v0.60.10) - 2026-12-20

### Added

- *(osfact)* one declaration packs the hand-over and the start left to itself ([#817](https://github.com/linux-phone-oco/lab-tools/pull/817))

## [0.60.9](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.60.8...lpoco-health-v0.60.9) - 2026-12-20

### Other

- two checks run together share no cache, no store path and no process match ([#815](https://github.com/linux-phone-oco/lab-tools/pull/815))

## [0.60.8](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.60.7...lpoco-health-v0.60.8) - 2026-12-14

### Added

- *(osfact)* say a slot's tries after its activation; a start with no hand-over ([#811](https://github.com/linux-phone-oco/lab-tools/pull/811))

## [0.60.7](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.60.6...lpoco-health-v0.60.7) - 2026-12-13

### Fixed

- *(osfact)* a switch_root that fails at once ends the run with its status and words ([#807](https://github.com/linux-phone-oco/lab-tools/pull/807))

## [0.60.6](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.60.5...lpoco-health-v0.60.6) - 2026-12-13

### Other

- *(osfact)* a refused mount stops the entry at that line with its status ([#803](https://github.com/linux-phone-oco/lab-tools/pull/803))

## [0.60.5](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.60.4...lpoco-health-v0.60.5) - 2026-12-12

### Added

- *(osfact)* start a device from the slot it wrote and enter the root on its partition ([#799](https://github.com/linux-phone-oco/lab-tools/pull/799))

## [0.60.4](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.60.3...lpoco-health-v0.60.4) - 2026-12-12

### Added

- *(osfact)* carry out a device's declared install steps ([#796](https://github.com/linux-phone-oco/lab-tools/pull/796))

### Other

- LICENSE ([#794](https://github.com/linux-phone-oco/lab-tools/pull/794))

## [0.60.3](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.60.2...lpoco-health-v0.60.3) - 2026-12-09

### Fixed

- *(host)* default lab.toml is ~/Projects/grenudi/lab-machine/lab.toml ([#789](https://github.com/linux-phone-oco/lab-tools/pull/789))

## [0.60.2](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.60.1...lpoco-health-v0.60.2) - 2026-12-09

### Fixed

- *(osfact)* apk-tools-static 3.0.9-r0 falls back to our kept copy when the mirror drops it ([#786](https://github.com/linux-phone-oco/lab-tools/pull/786))

### Other

- lab-tools' checks declared once, in the Makefile's land-check; ci.yml runs only make ([#783](https://github.com/linux-phone-oco/lab-tools/pull/783))
- *(osfact)* the never-listening receiver port is held bound, so no test beside it gets it ([#784](https://github.com/linux-phone-oco/lab-tools/pull/784))

## [0.60.1](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.60.0...lpoco-health-v0.60.1) - 2026-12-04

### Added

- *(osfact)* a previous form of device.toml is read one breaking release more, with a warning ([#779](https://github.com/linux-phone-oco/lab-tools/pull/779))

## [0.60.0](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.59.43...lpoco-health-v0.60.0) - 2026-12-04

### Added

- *(osfact)* [**breaking**] a boot lease is one image's ([install.lease.IMAGE]); pack is told the image (--image) ([#771](https://github.com/linux-phone-oco/lab-tools/pull/771))

## [0.59.43](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.59.42...lpoco-health-v0.59.43) - 2026-12-04

### Fixed

- *(osfact)* the emulator pin moves to qemu-aarch64 11.0.5-r0 (Alpine's mirror dropped 11.0.3-r0) ([#774](https://github.com/linux-phone-oco/lab-tools/pull/774))

## [0.59.42](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.59.41...lpoco-health-v0.59.42) - 2026-12-04

### Added

- *(osfact)* an install plan renews a device's boot lease while it works, and lets it lapse ([#767](https://github.com/linux-phone-oco/lab-tools/pull/767))

## [0.59.41](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.59.40...lpoco-health-v0.59.41) - 2026-12-03

### Added

- *(manifest)* an image names the one root part it brings up (unproven_part) ([#765](https://github.com/linux-phone-oco/lab-tools/pull/765))

## [0.59.40](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.59.39...lpoco-health-v0.59.40) - 2026-12-03

### Fixed

- *(health)* the OpenRC after-boot service is a oneshot, never read as crashed ([#763](https://github.com/linux-phone-oco/lab-tools/pull/763))

## [0.59.39](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.59.38...lpoco-health-v0.59.39) - 2026-12-03

### Added

- *(osfact)* check --device refuses a composition of a distribution osfact does not know ([#761](https://github.com/linux-phone-oco/lab-tools/pull/761))

## [0.59.38](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.59.37...lpoco-health-v0.59.38) - 2026-12-03

### Fixed

- *(bringup)* the kernel record check reads every base --records names ([#759](https://github.com/linux-phone-oco/lab-tools/pull/759))

## [0.59.37](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.59.36...lpoco-health-v0.59.37) - 2026-12-03

### Added

- *(osfact)* a systemd root's composed units are switched on at build ([#757](https://github.com/linux-phone-oco/lab-tools/pull/757))

## [0.59.36](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.59.35...lpoco-health-v0.59.36) - 2026-12-03

### Added

- *(osfact)* check --index refuses a package no given index holds ([#755](https://github.com/linux-phone-oco/lab-tools/pull/755))

## [0.59.35](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.59.34...lpoco-health-v0.59.35) - 2026-12-03

### Added

- *(osfact)* check refuses a part's file only another init reads ([#753](https://github.com/linux-phone-oco/lab-tools/pull/753))

## [0.59.34](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.59.33...lpoco-health-v0.59.34) - 2026-12-03

### Added

- *(osfact)* a root says its packages' versions, and pack --pins installs exactly them ([#748](https://github.com/linux-phone-oco/lab-tools/pull/748))

## [0.59.33](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.59.32...lpoco-health-v0.59.33) - 2026-12-03

### Added

- *(osfact)* verify --root checks a built root against its composition ([#745](https://github.com/linux-phone-oco/lab-tools/pull/745))

## [0.59.32](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.59.31...lpoco-health-v0.59.32) - 2026-12-03

### Added

- *(osfact)* [**breaking**] compose --format json prints the resolved composition as data ([#743](https://github.com/linux-phone-oco/lab-tools/pull/743))

## [0.59.31](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.59.30...lpoco-health-v0.59.31) - 2026-12-02

### Added

- *(manifest)* an image declares what holds its own reboot (self_reboot_hold) ([#737](https://github.com/linux-phone-oco/lab-tools/pull/737))

## [0.59.30](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.59.29...lpoco-health-v0.59.30) - 2026-12-02

### Added

- *(osfact)* console/readable installs on Debian, Terminus found by height ([#734](https://github.com/linux-phone-oco/lab-tools/pull/734))

## [0.59.29](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.59.28...lpoco-health-v0.59.29) - 2026-12-02

### Added

- *(devlab)* suite, health and watch take --connection ([#731](https://github.com/linux-phone-oco/lab-tools/pull/731))

## [0.59.28](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.59.27...lpoco-health-v0.59.28) - 2026-12-02

### Added

- *(osfact)* a device's declaration lists each image's parts with the run that proved them ([#727](https://github.com/linux-phone-oco/lab-tools/pull/727))

## [0.59.27](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.59.26...lpoco-health-v0.59.27) - 2026-12-02

### Other

- *(osfact)* pack and install the three .deb for arm64 under qemu-user, with a CI job ([#725](https://github.com/linux-phone-oco/lab-tools/pull/725))

## [0.59.26](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.59.25...lpoco-health-v0.59.26) - 2026-12-02

### Added

- *(packaging)* lpoco-health, console-scale and neard as .deb with systemd units ([#719](https://github.com/linux-phone-oco/lab-tools/pull/719))

## [0.59.25](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.59.24...lpoco-health-v0.59.25) - 2026-12-02

### Other

- *(osfact)* the Debian gap of an OpenRC-only file, failing until check knows what each init reads ([#717](https://github.com/linux-phone-oco/lab-tools/pull/717))

## [0.59.24](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.59.23...lpoco-health-v0.59.24) - 2026-12-02

### Added

- *(health)* lpoco-awake has an OpenRC form ([#715](https://github.com/linux-phone-oco/lab-tools/pull/715))

## [0.59.23](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.59.22...lpoco-health-v0.59.23) - 2026-12-02

### Added

- *(osfact)* deb roots: a kept pin copy, the keyring by package, our repository ([#713](https://github.com/linux-phone-oco/lab-tools/pull/713))

## [0.59.22](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.59.21...lpoco-health-v0.59.22) - 2026-12-02

### Added

- *(osfact)* a boot-only plan's fastboot way back is confirmed by the declared back_on ([#711](https://github.com/linux-phone-oco/lab-tools/pull/711))

## [0.59.21](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.59.20...lpoco-health-v0.59.21) - 2026-12-02

### Added

- *(osfact)* unpack only the emulator program from its deb (osfact-root-deb) ([#709](https://github.com/linux-phone-oco/lab-tools/pull/709))

## [0.59.20](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.59.19...lpoco-health-v0.59.20) - 2026-12-02

### Added

- *(osfact)* a foreign-arch deb root, its emulator a .deb (osfact-root-deb) ([#707](https://github.com/linux-phone-oco/lab-tools/pull/707))

## [0.59.19](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.59.18...lpoco-health-v0.59.19) - 2026-12-02

### Other

- *(osfact)* the real Debian root build runs on ubuntu-24.04 (osfact-root-deb) ([#705](https://github.com/linux-phone-oco/lab-tools/pull/705))

## [0.59.18](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.59.17...lpoco-health-v0.59.18) - 2026-12-02

### Added

- *(osfact)* the deb adapter - a root tree by mmdebstrap (osfact-root-deb, first half) ([#703](https://github.com/linux-phone-oco/lab-tools/pull/703))

## [0.59.17](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.59.16...lpoco-health-v0.59.17) - 2026-12-02

### Added

- *(osfact)* the commons part health/suite carries the lpoco-health suite and its OpenRC script ([#701](https://github.com/linux-phone-oco/lab-tools/pull/701))

## [0.59.16](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.59.15...lpoco-health-v0.59.16) - 2026-12-02

### Other

- *(osfact)* the manifest dir and the shared distributions come from tests/common/mod.rs ([#699](https://github.com/linux-phone-oco/lab-tools/pull/699))

## [0.59.15](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.59.14...lpoco-health-v0.59.15) - 2026-12-01

### Other

- *(packages)* a Release run delivers lpoco-console-scale's apk ([#697](https://github.com/linux-phone-oco/lab-tools/pull/697))

## [0.59.14](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.59.13...lpoco-health-v0.59.14) - 2026-12-01

### Fixed

- *(packaging)* lpoco-console-scale deliverable - pkgver 0.59.13 and the tarball's sha512 ([#695](https://github.com/linux-phone-oco/lab-tools/pull/695))

## [0.59.13](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.59.12...lpoco-health-v0.59.13) - 2026-12-01

### Added

- *(osfact)* the commons part console/readable and the lpoco-console-scale package ([#693](https://github.com/linux-phone-oco/lab-tools/pull/693))

## [0.59.12](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.59.11...lpoco-health-v0.59.12) - 2026-12-01

### Added

- *(ffs-acm)* console-scale sets the console font from the panel's own size by phoc's rule ([#691](https://github.com/linux-phone-oco/lab-tools/pull/691))

## [0.59.11](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.59.10...lpoco-health-v0.59.11) - 2026-12-01

### Added

- *(health)* console-readable, a row of tty1 at least 2.2 mm from the panel's own size ([#689](https://github.com/linux-phone-oco/lab-tools/pull/689))

## [0.59.10](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.59.9...lpoco-health-v0.59.10) - 2026-12-01

### Fixed

- *(osfact)* the firmware service is switched on at a first install only, by the distribution ([#687](https://github.com/linux-phone-oco/lab-tools/pull/687))

## [0.59.9](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.59.8...lpoco-health-v0.59.9) - 2026-12-01

### Added

- *(osfact)* the firmware service is the init's own shape (OpenRC script, systemd unit) ([#683](https://github.com/linux-phone-oco/lab-tools/pull/683))

## [0.59.8](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.59.7...lpoco-health-v0.59.8) - 2026-12-01

### Added

- *(devlab)* watch publishes a change of the phone's health through the notify file ([#679](https://github.com/linux-phone-oco/lab-tools/pull/679))

## [0.59.7](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.59.6...lpoco-health-v0.59.7) - 2026-12-01

### Added

- *(health)* after-boot and an OpenRC script, the health run once after boot ([#676](https://github.com/linux-phone-oco/lab-tools/pull/676))

## [0.59.6](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.59.5...lpoco-health-v0.59.6) - 2026-12-01

### Added

- *(health)* the composed-base check lifted into the suite, its kernel mark the device's ([#672](https://github.com/linux-phone-oco/lab-tools/pull/672))

## [0.59.5](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.59.4...lpoco-health-v0.59.5) - 2026-12-01

### Added

- *(osfact)* pack writes the image's composition into the root ([#669](https://github.com/linux-phone-oco/lab-tools/pull/669))

## [0.59.4](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.59.3...lpoco-health-v0.59.4) - 2026-12-01

### Other

- *(osfact)* what it writes names osfact, not the caller lpoco ([#665](https://github.com/linux-phone-oco/lab-tools/pull/665))

## [0.59.3](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.59.2...lpoco-health-v0.59.3) - 2026-12-01

### Other

- *(osfact)* materialize, kernel_package and bootimg_script tested in osfact ([#661](https://github.com/linux-phone-oco/lab-tools/pull/661))

## [0.59.2](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.59.1...lpoco-health-v0.59.2) - 2026-12-01

### Other

- *(osfact)* pin the kernel-install plugin by running it ([#658](https://github.com/linux-phone-oco/lab-tools/pull/658))

## [0.59.1](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.59.0...lpoco-health-v0.59.1) - 2026-12-01

### Other

- *(layer)* refusals of a table lacking a mechanism, and join_scripts, tested at the layer ([#656](https://github.com/linux-phone-oco/lab-tools/pull/656))

## [0.59.0](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.58.2...lpoco-health-v0.59.0) - 2026-12-01

### Added

- *(osfact)* the firmware service and the init's preset answer move into osfact (stage 2c) ([#652](https://github.com/linux-phone-oco/lab-tools/pull/652))

## [0.58.2](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.58.1...lpoco-health-v0.58.2) - 2026-12-01

### Added

- *(osfact)* a package's glue is a typed mechanism its distribution names (stage 2b) ([#650](https://github.com/linux-phone-oco/lab-tools/pull/650))

## [0.58.1](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.58.0...lpoco-health-v0.58.1) - 2026-12-01

### Added

- *(osfact)* a package's file name and release come from the distribution's [package] table ([#647](https://github.com/linux-phone-oco/lab-tools/pull/647))

## [0.58.0](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.57.2...lpoco-health-v0.58.0) - 2026-12-01

### Added

- *(osfact)* the nfpm package model moves in from lpoco-layer, formats read as tables ([#643](https://github.com/linux-phone-oco/lab-tools/pull/643))

## [0.57.2](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.57.1...lpoco-health-v0.57.2) - 2026-12-01

### Added

- *(osfact)* a distribution's [package] table, stage 1 of osfact-layer-packing-seam ([#641](https://github.com/linux-phone-oco/lab-tools/pull/641))

## [0.57.1](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.57.0...lpoco-health-v0.57.1) - 2026-12-01

### Added

- *(bringup)* image pack and check go through osfact's BootFormat by the manifest's format ([#639](https://github.com/linux-phone-oco/lab-tools/pull/639))

## [0.57.0](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.56.9...lpoco-health-v0.57.0) - 2026-12-01

### Added

- *(osfact)* [**breaking**] [layer], [boot], [[install.step]] are typed in osfact, re-exported by lpoco-manifest ([#635](https://github.com/linux-phone-oco/lab-tools/pull/635))

## [0.56.9](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.56.8...lpoco-health-v0.56.9) - 2026-12-01

### Added

- *(osfact)* a [[file]] path out of the root or repeated is refused when read ([#629](https://github.com/linux-phone-oco/lab-tools/pull/629))

## [0.56.8](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.56.7...lpoco-health-v0.56.8) - 2026-12-01

### Added

- *(osfact)* a check is one shell line run by sh -c, refused at read when it is not ([#625](https://github.com/linux-phone-oco/lab-tools/pull/625))

## [0.56.7](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.56.6...lpoco-health-v0.56.7) - 2026-12-01

### Added

- *(osfact)* the shared Alpine distribution takes our repository, so the nfc part's neard installs ([#623](https://github.com/linux-phone-oco/lab-tools/pull/623))

## [0.56.6](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.56.5...lpoco-health-v0.56.6) - 2026-11-30

### Added

- *(osfact)* a profile names one more apk repository with its key; the test root enables neard ([#619](https://github.com/linux-phone-oco/lab-tools/pull/619))

## [0.56.5](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.56.4...lpoco-health-v0.56.5) - 2026-11-30

### Added

- *(osfact)* a distribution says if per-machine files are left empty or absent ([#617](https://github.com/linux-phone-oco/lab-tools/pull/617))

## [0.56.4](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.56.3...lpoco-health-v0.56.4) - 2026-11-30

### Fixed

- *(osfact)* a parts folder's README.md is its map, not a refused part ([#613](https://github.com/linux-phone-oco/lab-tools/pull/613))

## [0.56.3](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.56.2...lpoco-health-v0.56.3) - 2026-11-30

### Added

- *(osfact)* the ramdisk generated from the parts' early modules ([#609](https://github.com/linux-phone-oco/lab-tools/pull/609))

## [0.56.2](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.56.1...lpoco-health-v0.56.2) - 2026-11-30

### Added

- *(osfact)* services by an init adapter (openrc, systemd) and packages by neutral name ([#607](https://github.com/linux-phone-oco/lab-tools/pull/607))

## [0.56.1](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.56.0...lpoco-health-v0.56.1) - 2026-11-30

### Added

- *(osfact)* a distribution holds only the distribution; one shared Alpine ([#601](https://github.com/linux-phone-oco/lab-tools/pull/601))

## [0.56.0](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.55.18...lpoco-health-v0.56.0) - 2026-11-30

### Other

- [**breaking**] "part" keeps one meaning (static_builds, inputs, --stage, 85-components.sh) ([#597](https://github.com/linux-phone-oco/lab-tools/pull/597))

## [0.55.18](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.55.17...lpoco-health-v0.55.18) - 2026-11-30

### Other

- osfact walleye's composed-parts root measured equal to today's profile root ([#594](https://github.com/linux-phone-oco/lab-tools/pull/594))

## [0.55.17](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.55.16...lpoco-health-v0.55.17) - 2026-11-30

### Added

- *(osfact)* the part, one declared unit of an image, composed with a distribution ([#590](https://github.com/linux-phone-oco/lab-tools/pull/590))

## [0.55.16](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.55.15...lpoco-health-v0.55.16) - 2026-11-30

### Added

- *(osfact)* install brings a phone in Android to fastboot first ([#587](https://github.com/linux-phone-oco/lab-tools/pull/587))

## [0.55.15](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.55.14...lpoco-health-v0.55.15) - 2026-11-30

### Other

- *(osfact)* the design note - device, distribution, parts, image, and why they are data ([#584](https://github.com/linux-phone-oco/lab-tools/pull/584))

## [0.55.14](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.55.13...lpoco-health-v0.55.14) - 2026-11-30

### Added

- *(osfact)* run the packages' install scripts in a user namespace under the profile's emulator ([#579](https://github.com/linux-phone-oco/lab-tools/pull/579))

## [0.55.13](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.55.12...lpoco-health-v0.55.13) - 2026-11-30

### Other

- *(osfact)* failing test - a foreign root gets what its packages' scripts make ([#577](https://github.com/linux-phone-oco/lab-tools/pull/577))

## [0.55.12](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.55.11...lpoco-health-v0.55.12) - 2026-11-30

### Added

- *(osfact)* the declaration takes [install] after and pack writes it into the plan ([#572](https://github.com/linux-phone-oco/lab-tools/pull/572))

## [0.55.11](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.55.10...lpoco-health-v0.55.11) - 2026-11-30

### Added

- *(osfact)* install runs the way back after a good run when the plan says after = way-back ([#570](https://github.com/linux-phone-oco/lab-tools/pull/570))

## [0.55.10](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.55.9...lpoco-health-v0.55.10) - 2026-11-30

### Added

- *(osfact)* pack writes switch-root plans from the device declaration ([#566](https://github.com/linux-phone-oco/lab-tools/pull/566))

## [0.55.9](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.55.8...lpoco-health-v0.55.9) - 2026-11-30

### Fixed

- *(packaging)* neard is delivered by a manual run on main, a pushed tag cannot deploy ([#563](https://github.com/linux-phone-oco/lab-tools/pull/563))

## [0.55.8](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.55.7...lpoco-health-v0.55.8) - 2026-11-30

### Added

- *(packaging)* neard 0.20 packaged with its OpenRC script, delivered beside lpoco-health ([#561](https://github.com/linux-phone-oco/lab-tools/pull/561))

## [0.55.7](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.55.6...lpoco-health-v0.55.7) - 2026-11-29

### Added

- *(osfact)* the test root brings usb0 up by a [[file]] table, networking and dnsmasq ([#555](https://github.com/linux-phone-oco/lab-tools/pull/555))

## [0.55.6](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.55.5...lpoco-health-v0.55.6) - 2026-11-29

### Added

- *(osfact)* a profile enables services as runlevel links, the test root's services ([#553](https://github.com/linux-phone-oco/lab-tools/pull/553))

## [0.55.5](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.55.4...lpoco-health-v0.55.5) - 2026-11-29

### Added

- *(manifest)* an image declares its own boot_wait, below its self_reboot_window ([#549](https://github.com/linux-phone-oco/lab-tools/pull/549))

## [0.55.4](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.55.3...lpoco-health-v0.55.4) - 2026-11-29

### Added

- *(bringup)* kernel propose gates a topic into the proven list ([#547](https://github.com/linux-phone-oco/lab-tools/pull/547))

## [0.55.3](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.55.2...lpoco-health-v0.55.3) - 2026-11-29

### Added

- *(osfact)* install enters a pushed root by switch-root, checked over ssh ([#543](https://github.com/linux-phone-oco/lab-tools/pull/543))

## [0.55.2](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.55.1...lpoco-health-v0.55.2) - 2026-11-28

### Added

- *(manifest)* an image declares its self_reboot_window; run bounds past it are refused ([#537](https://github.com/linux-phone-oco/lab-tools/pull/537))

## [0.55.1](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.55.0...lpoco-health-v0.55.1) - 2026-11-28

### Added

- *(osfact)* check --device refuses what pack refuses, one shared function ([#533](https://github.com/linux-phone-oco/lab-tools/pull/533))

## [0.55.0](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.54.13...lpoco-health-v0.55.0) - 2026-11-28

### Added

- *(host)* lpoco host releases lands a waiting release PR by a user timer ([#531](https://github.com/linux-phone-oco/lab-tools/pull/531))

## [0.54.13](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.54.12...lpoco-health-v0.54.13) - 2026-11-28

### Added

- *(osfact)* schemas generated from the types and osfact check for relations ([#527](https://github.com/linux-phone-oco/lab-tools/pull/527))

## [0.54.12](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.54.11...lpoco-health-v0.54.12) - 2026-11-28

### Added

- *(manifest)* osfact's tables are read by osfact alone ([#518](https://github.com/linux-phone-oco/lab-tools/pull/518))

## [0.54.11](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.54.10...lpoco-health-v0.54.11) - 2026-11-28

### Added

- *(osfact)* enter mounts the declared kernel filesystems (binds) into the root before the chroot ([#515](https://github.com/linux-phone-oco/lab-tools/pull/515))

## [0.54.10](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.54.9...lpoco-health-v0.54.10) - 2026-11-28

### Added

- *(osfact)* the root gets the links the packages' install scripts would make ([#511](https://github.com/linux-phone-oco/lab-tools/pull/511))

## [0.54.9](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.54.8...lpoco-health-v0.54.9) - 2026-11-28

### Added

- *(osfact)* enter logs the device's text, the dry run lists its lines, check_wait is declared ([#506](https://github.com/linux-phone-oco/lab-tools/pull/506))

## [0.54.8](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.54.7...lpoco-health-v0.54.8) - 2026-11-28

### Fixed

- *(osfact)* the push receiver starts with its input closed, so job control does not stop it ([#501](https://github.com/linux-phone-oco/lab-tools/pull/501))

## [0.54.7](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.54.5...lpoco-health-v0.54.7) - 2026-11-28

### Fixed

- *(release)* every family member includes osfact, so a dependency-only release moves all ([#503](https://github.com/linux-phone-oco/lab-tools/pull/503))

### Other

- update Cargo.lock dependencies

## [0.54.6](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.54.5...lpoco-health-v0.54.6) - 2026-11-28

### Other

- the family's one version: release #499 moved the members that depend on lpoco-manifest and left this one at 0.54.5 (release-plz.toml: every member includes osfact)

## [0.54.5](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.54.4...lpoco-health-v0.54.5) - 2026-11-28

### Added

- *(osfact)* first release osfact-v0.1.0 with binary and sha256 assets ([#496](https://github.com/linux-phone-oco/lab-tools/pull/496))

### Other

- update Cargo.lock dependencies

## [0.54.4](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.54.3...lpoco-health-v0.54.4) - 2026-11-28

### Added

- *(osfact)* confirm the install way back by back_on and quote every plan value ([#492](https://github.com/linux-phone-oco/lab-tools/pull/492))

## [0.54.3](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.54.2...lpoco-health-v0.54.3) - 2026-11-28

### Added

- *(manifest)* read [device] serial_env from osfact's own Identity type ([#487](https://github.com/linux-phone-oco/lab-tools/pull/487))

## [0.54.2](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.54.1...lpoco-health-v0.54.2) - 2026-11-28

### Added

- *(manifest)* read [device] arch and the [install] tables from osfact's own types ([#484](https://github.com/linux-phone-oco/lab-tools/pull/484))

## [0.54.1](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.54.0...lpoco-health-v0.54.1) - 2026-11-28

### Added

- *(osfact)* pack now joins the root image, boot image and install.toml of a device ([#481](https://github.com/linux-phone-oco/lab-tools/pull/481))

## [0.54.0](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.53.9...lpoco-health-v0.54.0) - 2026-11-28

### Added

- *(osfact)* the boot-format interface and its android-bootimg adapter, moved from lpoco-bringup ([#476](https://github.com/linux-phone-oco/lab-tools/pull/476))

## [0.53.9](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.53.8...lpoco-health-v0.53.9) - 2026-11-27

### Other

- *(osfact)* the home of os-factory and its failing test - one walleye declaration, two distros ([#473](https://github.com/linux-phone-oco/lab-tools/pull/473))

## [0.53.8](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.53.7...lpoco-health-v0.53.8) - 2026-11-27

### Added

- *(bringup)* a part can be a nixpkgs program (busybox), proved by --rebuild ([#470](https://github.com/linux-phone-oco/lab-tools/pull/470))

## [0.53.7](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.53.6...lpoco-health-v0.53.7) - 2026-11-27

### Added

- *(bringup)* image ensure builds a static aarch64 binary from a crate at a commit ([#466](https://github.com/linux-phone-oco/lab-tools/pull/466))

## [0.53.6](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.53.5...lpoco-health-v0.53.6) - 2026-11-26

### Added

- *(host)* check names a stray lpoco program no pin holds, prepare removes it ([#464](https://github.com/linux-phone-oco/lab-tools/pull/464))

## [0.53.5](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.53.4...lpoco-health-v0.53.5) - 2026-11-26

### Added

- *(devlab)* an adb connection with user = root runs adb root and waits once ([#456](https://github.com/linux-phone-oco/lab-tools/pull/456))

## [0.53.4](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.53.3...lpoco-health-v0.53.4) - 2026-11-26

### Added

- *(manifest)* [kernels] way_back and back_on declare a phone's way back to its known good ([#452](https://github.com/linux-phone-oco/lab-tools/pull/452))

## [0.53.3](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.53.2...lpoco-health-v0.53.3) - 2026-11-26

### Added

- *(attended)* a named connection per system a phone boots ([#448](https://github.com/linux-phone-oco/lab-tools/pull/448))

## [0.53.2](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.53.1...lpoco-health-v0.53.2) - 2026-11-25

### Other

- *(tone)* no recording in the repository top or crate; refused command lines write nothing ([#444](https://github.com/linux-phone-oco/lab-tools/pull/444))

## [0.53.1](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.53.0...lpoco-health-v0.53.1) - 2026-11-25

### Fixed

- *(layer)* an apk says its release, so its pkgver, file name and index agree ([#441](https://github.com/linux-phone-oco/lab-tools/pull/441))

### Other

- *(layer)* -boot packages proved against Fedora, Debian and Arch real kernel packages ([#439](https://github.com/linux-phone-oco/lab-tools/pull/439))

## [0.53.0](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.52.0...lpoco-health-v0.53.0) - 2026-11-25

### Added

- *(bringup)* image ensure --rebuild also proves each input that has a recipe ([#437](https://github.com/linux-phone-oco/lab-tools/pull/437))

## [0.52.0](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.51.1...lpoco-health-v0.52.0) - 2026-11-25

### Added

- *(host)* a release archive pinned by its own sha256 ([#435](https://github.com/linux-phone-oco/lab-tools/pull/435))

## [0.51.1](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.51.0...lpoco-health-v0.51.1) - 2026-11-25

### Added

- *(bringup)* image ensure --rebuild --changed-since REV ([#434](https://github.com/linux-phone-oco/lab-tools/pull/434))

## [0.51.0](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.50.0...lpoco-health-v0.51.0) - 2026-11-24

### Added

- *(layer)* the apk drops /etc/deviceinfo and the cmdline file, nothing on plain Alpine reads them ([#430](https://github.com/linux-phone-oco/lab-tools/pull/430))

## [0.50.0](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.49.4...lpoco-health-v0.50.0) - 2026-11-24

### Added

- *(layer)* the apk carries its own firmware rule, an OpenRC service and links ([#429](https://github.com/linux-phone-oco/lab-tools/pull/429))

## [0.49.4](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.49.3...lpoco-health-v0.49.4) - 2026-11-24

### Added

- *(layer)* the apk writes boot.img after a kernel install through a kernel-hooks.d script ([#425](https://github.com/linux-phone-oco/lab-tools/pull/425))

## [0.49.3](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.49.2...lpoco-health-v0.49.3) - 2026-11-24

### Added

- *(bringup)* image ensure --rebuild proves a declared sha256 against its recipe ([#423](https://github.com/linux-phone-oco/lab-tools/pull/423))

## [0.49.2](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.49.1...lpoco-health-v0.49.2) - 2026-11-24

### Added

- *(layer)* lpoco layer export writes a source tarball with an Asahi-style Makefile ([#419](https://github.com/linux-phone-oco/lab-tools/pull/419))

## [0.49.1](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.49.0...lpoco-health-v0.49.1) - 2026-11-24

### Added

- *(layer)* the extractor's entry for the phone's firmware, never the vendor blobs ([#417](https://github.com/linux-phone-oco/lab-tools/pull/417))

## [0.49.0](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.48.14...lpoco-health-v0.49.0) - 2026-11-24

### Added

- *(bringup)* init scripts pass shellcheck, selftest checks the console, ffs-acm builds in CI ([#415](https://github.com/linux-phone-oco/lab-tools/pull/415))

## [0.48.14](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.48.13...lpoco-health-v0.48.14) - 2026-11-24

### Added

- *(host)* follow reads the newest family tag with git ls-remote, the API only as a fallback ([#413](https://github.com/linux-phone-oco/lab-tools/pull/413))

## [0.48.13](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.48.12...lpoco-health-v0.48.13) - 2026-11-24

### Added

- *(host)* a default gadget group, and lpoco host targets for health/build.sh ([#411](https://github.com/linux-phone-oco/lab-tools/pull/411))

## [0.48.12](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.48.11...lpoco-health-v0.48.12) - 2026-11-24

### Added

- *(health)* suspend cycle --trace switches the manifest's trace sites on across the suspend ([#406](https://github.com/linux-phone-oco/lab-tools/pull/406))

### Fixed

- *(host)* a watcher whose state cannot be read is said not measured, not taken for running ([#408](https://github.com/linux-phone-oco/lab-tools/pull/408))

### Other

- update Cargo.lock dependencies
- release ([#407](https://github.com/linux-phone-oco/lab-tools/pull/407))

## [0.48.11](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.48.10...lpoco-health-v0.48.11) - 2026-11-24

### Other

- *(layer)* the real packages installed by apt, dnf, pacman and apk in containers ([#404](https://github.com/linux-phone-oco/lab-tools/pull/404))

## [0.48.10](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.48.9...lpoco-health-v0.48.10) - 2026-11-24

### Added

- *(layer)* lpoco layer pack gives nfpm SOURCE_DATE_EPOCH so the same layer packs to the same bytes ([#402](https://github.com/linux-phone-oco/lab-tools/pull/402))

## [0.48.9](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.48.8...lpoco-health-v0.48.9) - 2026-11-24

### Added

- *(host)* follow installs what the new host's family adds before it is judged ([#400](https://github.com/linux-phone-oco/lab-tools/pull/400))

## [0.48.8](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.48.7...lpoco-health-v0.48.8) - 2026-11-24

### Added

- *(layer)* lpoco-layer is released as an asset and installed by the host like the family ([#398](https://github.com/linux-phone-oco/lab-tools/pull/398))

## [0.48.7](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.48.6...lpoco-health-v0.48.7) - 2026-11-24

### Fixed

- *(host)* follow skips a gone family member and ignores only a tool found off its pin ([#396](https://github.com/linux-phone-oco/lab-tools/pull/396))

## [0.48.6](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.48.5...lpoco-health-v0.48.6) - 2026-11-24

### Fixed

- *(release)* a chore(deps) bump releases the crate it moves ([#394](https://github.com/linux-phone-oco/lab-tools/pull/394))

## [0.48.5](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.48.4...lpoco-health-v0.48.5) - 2026-11-24

### Fixed

- *(host)* follow gives gh auth token 10 seconds, then asks anonymous ([#392](https://github.com/linux-phone-oco/lab-tools/pull/392))

## [0.48.4](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.48.3...lpoco-health-v0.48.4) - 2026-11-23

### Fixed

- *(host)* follow retries anonymous when the gh token gets a 401 ([#390](https://github.com/linux-phone-oco/lab-tools/pull/390))

## [0.48.3](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.48.2...lpoco-health-v0.48.3) - 2026-11-23

### Added

- *(host)* follow asks GitHub with gh's token when GITHUB_TOKEN is not given ([#388](https://github.com/linux-phone-oco/lab-tools/pull/388))

## [0.48.2](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.48.1...lpoco-health-v0.48.2) - 2026-11-23

### Added

- *(host)* check fails when follow's last success is stale ([#386](https://github.com/linux-phone-oco/lab-tools/pull/386))

## [0.48.1](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.48.0...lpoco-health-v0.48.1) - 2026-11-23

### Added

- *(host)* follow is not stopped by a tool it installs itself, and asks GitHub with the token ([#384](https://github.com/linux-phone-oco/lab-tools/pull/384))

## [0.48.0](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.47.1...lpoco-health-v0.48.0) - 2026-11-23

### Added

- *(host)* a release tool may ship a tar.gz and a checksums file (nfpm) ([#382](https://github.com/linux-phone-oco/lab-tools/pull/382))

## [0.47.1](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.47.0...lpoco-health-v0.47.1) - 2026-11-23

### Added

- *(layer)* a path two files or two packages of a layer both write is refused before packing ([#380](https://github.com/linux-phone-oco/lab-tools/pull/380))

## [0.47.0](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.46.5...lpoco-health-v0.47.0) - 2026-11-23

### Added

- *(bringup)* write the AVB hash footer in Rust, no avbtool in swap, bisect or the recipe sandbox ([#377](https://github.com/linux-phone-oco/lab-tools/pull/377))

## [0.46.5](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.46.4...lpoco-health-v0.46.5) - 2026-11-23

### Added

- *(attended)* boot an image by ensure when its recipe is declared and its file is absent ([#375](https://github.com/linux-phone-oco/lab-tools/pull/375))

## [0.46.4](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.46.3...lpoco-health-v0.46.4) - 2026-11-23

### Added

- *(bringup)* image ensure builds a kernel from an int/ tag in the sandbox ([#373](https://github.com/linux-phone-oco/lab-tools/pull/373))
- *(devlab)* the kernel try's hook leaves a heartbeat on the ESP from its first second ([#370](https://github.com/linux-phone-oco/lab-tools/pull/370))

## [0.46.3](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.46.2...lpoco-health-v0.46.3) - 2026-11-23

### Added

- *(bringup)* image ensure - an image by sha256 from Nix's store, a cache or its recipe ([#368](https://github.com/linux-phone-oco/lab-tools/pull/368))

## [0.46.2](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.46.1...lpoco-health-v0.46.2) - 2026-11-23

### Added

- *(manifest)* [boot.to_bootloader] and restart2, a RESTART2 helper for the way to the bootloader ([#358](https://github.com/linux-phone-oco/lab-tools/pull/358))

## [0.46.1](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.46.0...lpoco-health-v0.46.1) - 2026-11-23

### Added

- *(host)* follow installs a moved host-only tool without waiting for a keeper's lease ([#355](https://github.com/linux-phone-oco/lab-tools/pull/355))

## [0.46.0](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.45.0...lpoco-health-v0.46.0) - 2026-11-23

### Added

- *(host)* prepare writes the user timers a release-pinned tool ships ([#353](https://github.com/linux-phone-oco/lab-tools/pull/353))

## [0.45.0](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.44.8...lpoco-health-v0.45.0) - 2026-11-23

### Added

- *(bringup)* kernel assemble takes --reproduces and archive/ branches ([#351](https://github.com/linux-phone-oco/lab-tools/pull/351))

## [0.44.8](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.44.7...lpoco-health-v0.44.8) - 2026-11-23

### Added

- *(host)* follow installs a declared tool whose lab.toml pin moved ([#348](https://github.com/linux-phone-oco/lab-tools/pull/348))

## [0.44.7](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.44.6...lpoco-health-v0.44.7) - 2026-11-23

### Other

- *(host)* follow builds a release that has no binaries with cargo ([#346](https://github.com/linux-phone-oco/lab-tools/pull/346))

## [0.44.6](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.44.5...lpoco-health-v0.44.6) - 2026-11-23

### Added

- *(lpoco)* lpoco-manifest is tagged only when manifest/ changes ([#344](https://github.com/linux-phone-oco/lab-tools/pull/344))

## [0.44.5](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.44.4...lpoco-health-v0.44.5) - 2026-11-23

### Added

- *(lpoco)* lpoco-attended is tagged only when it changes ([#342](https://github.com/linux-phone-oco/lab-tools/pull/342))

## [0.44.4](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.44.3...lpoco-health-v0.44.4) - 2026-11-23

### Added

- *(host)* follow does not retry a failed release before every has passed ([#340](https://github.com/linux-phone-oco/lab-tools/pull/340))

## [0.44.3](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.44.2...lpoco-health-v0.44.3) - 2026-11-23

### Fixed

- *(layer)* boot.img plugin finds Debian's initrd; prove Debian through a real dpkg -i ([#339](https://github.com/linux-phone-oco/lab-tools/pull/339))

## [0.44.2](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.44.1...lpoco-health-v0.44.2) - 2026-11-23

### Added

- *(layer)* boot.img trigger per base for android-bootimg layers ([#335](https://github.com/linux-phone-oco/lab-tools/pull/335))

## [0.44.1](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.44.0...lpoco-health-v0.44.1) - 2026-11-23

### Added

- *(host)* follow holds every phone's keeper lease while it installs ([#333](https://github.com/linux-phone-oco/lab-tools/pull/333))

## [0.44.0](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.43.0...lpoco-health-v0.44.0) - 2026-11-23

### Added

- *(host)* [tools.NAME] installs another project's release binary at its pin, checked by its sha256 ([#331](https://github.com/linux-phone-oco/lab-tools/pull/331))

## [0.43.0](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.42.2...lpoco-health-v0.43.0) - 2026-11-23

### Added

- *(bringup)* kernel assemble and publish: record checks, then rhizoid assemble ([#330](https://github.com/linux-phone-oco/lab-tools/pull/330))

### Other

- a map at the top of the README and a README per crate ([#328](https://github.com/linux-phone-oco/lab-tools/pull/328))

## [0.42.2](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.42.1...lpoco-health-v0.42.2) - 2026-11-21

### Fixed

- *(host)* follow judges the installed lpoco against the pin ([#326](https://github.com/linux-phone-oco/lab-tools/pull/326))

## [0.42.1](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.42.0...lpoco-health-v0.42.1) - 2026-11-21

### Fixed

- *(devlab)* keeper release hardened: no-op when nothing held, tombstone first ([#324](https://github.com/linux-phone-oco/lab-tools/pull/324))

## [0.42.0](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.41.1...lpoco-health-v0.42.0) - 2026-11-21

### Added

- *(host)* follow installs only inside the [follow] window ([#321](https://github.com/linux-phone-oco/lab-tools/pull/321))

### Fixed

- *(devlab)* keeper release finds its lease by name from any folder ([#323](https://github.com/linux-phone-oco/lab-tools/pull/323))

## [0.41.1](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.41.0...lpoco-health-v0.41.1) - 2026-11-21

### Fixed

- *(host)* follow judges only FAIL lines of a check ([#319](https://github.com/linux-phone-oco/lab-tools/pull/319))

## [0.41.0](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.40.0...lpoco-health-v0.41.0) - 2026-11-20

### Added

- *(attended)* boot_once runs declared [kernels] pre_boot gates before fastboot boot ([#317](https://github.com/linux-phone-oco/lab-tools/pull/317))

## [0.40.0](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.39.2...lpoco-health-v0.40.0) - 2026-11-20

### Added

- *(devlab)* [connection] login = key reaches the phone by ssh -i its declared identity ([#316](https://github.com/linux-phone-oco/lab-tools/pull/316))

## [0.39.2](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.39.1...lpoco-health-v0.39.2) - 2026-11-20

### Added

- *(devlab)* a device with no login finds the suite commands not applicable ([#312](https://github.com/linux-phone-oco/lab-tools/pull/312))

## [0.39.1](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.39.0...lpoco-health-v0.39.1) - 2026-11-20

### Added

- *(attended)* boot_once checks the image's sha256 and the gadget's serial ([#310](https://github.com/linux-phone-oco/lab-tools/pull/310))

## [0.39.0](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.38.1...lpoco-health-v0.39.0) - 2026-11-20

### Added

- *(attended)* boot_once boots by fastboot from memory where the device says so ([#308](https://github.com/linux-phone-oco/lab-tools/pull/308))

## [0.38.1](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.38.0...lpoco-health-v0.38.1) - 2026-11-19

### Fixed

- *(attended)* EOF on stdin is no answer; with no terminal a prompt waits on its answer file ([#306](https://github.com/linux-phone-oco/lab-tools/pull/306))

## [0.38.0](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.37.3...lpoco-health-v0.38.0) - 2026-11-19

### Added

- *(lab)* the phone is reached by its declared transport (ssh, telnet, adb) and login ([#304](https://github.com/linux-phone-oco/lab-tools/pull/304))

## [0.37.3](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.37.2...lpoco-health-v0.37.3) - 2026-11-19

### Added

- *(attended)* a settling group settles the way backs of finished groups; leave_known_good is one ([#302](https://github.com/linux-phone-oco/lab-tools/pull/302))

## [0.37.2](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.37.1...lpoco-health-v0.37.2) - 2026-11-19

### Added

- *(attended)* named step groups with a way back, phone_ready and leave_known_good ([#300](https://github.com/linux-phone-oco/lab-tools/pull/300))

## [0.37.1](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.37.0...lpoco-health-v0.37.1) - 2026-11-19

### Added

- *(host)* a follow killed mid-install is stepped back by the next run ([#298](https://github.com/linux-phone-oco/lab-tools/pull/298))

## [0.37.0](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.36.0...lpoco-health-v0.37.0) - 2026-11-19

### Added

- *(host)* the follow and clones services read the lab they were prepared from ([#296](https://github.com/linux-phone-oco/lab-tools/pull/296))

## [0.36.0](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.35.1...lpoco-health-v0.36.0) - 2026-11-19

### Added

- *(host)* follow and prepare take one flock, so two runs never change the host together ([#293](https://github.com/linux-phone-oco/lab-tools/pull/293))

### Fixed

- *(host)* clones moves only commons places, names any other ([#295](https://github.com/linux-phone-oco/lab-tools/pull/295))

## [0.35.1](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.35.0...lpoco-health-v0.35.1) - 2026-11-19

### Added

- *(lab)* a try that no new boot answers reports the host's USB timeline for the phone ([#291](https://github.com/linux-phone-oco/lab-tools/pull/291))

## [0.35.0](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.34.2...lpoco-health-v0.35.0) - 2026-11-19

### Added

- *(host)* lpoco host clones fast-forwards the shared clones from a user timer ([#289](https://github.com/linux-phone-oco/lab-tools/pull/289))

## [0.34.2](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.34.1...lpoco-health-v0.34.2) - 2026-11-19

### Added

- *(lab)* lpoco-lab manifest check reads a device.toml as the host does, writing nothing ([#287](https://github.com/linux-phone-oco/lab-tools/pull/287))

## [0.34.1](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.34.0...lpoco-health-v0.34.1) - 2026-11-19

### Added

- *(attended)* boot_once and back_to_known_good skip when the kernel already runs ([#286](https://github.com/linux-phone-oco/lab-tools/pull/286))
- *(attended)* run --from STEP skips the steps before it; an --until stop names its --from ([#285](https://github.com/linux-phone-oco/lab-tools/pull/285))
- *(attended)* a prompt is filed and its answer file read, the terminal answering too ([#284](https://github.com/linux-phone-oco/lab-tools/pull/284))
- *(attended)* lpoco attended lift flags near-duplicate steps across device repos by body ([#282](https://github.com/linux-phone-oco/lab-tools/pull/282))

## [0.34.0](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.33.0...lpoco-health-v0.34.0) - 2026-11-19

### Added

- *(host)* lpoco host follow installs a newer release in a lease-free window and lands its pin ([#280](https://github.com/linux-phone-oco/lab-tools/pull/280))

## [0.33.0](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.32.2...lpoco-health-v0.33.0) - 2026-11-19

### Added

- *(host)* install the family's programs from release assets, hash checked, cargo as the fallback ([#278](https://github.com/linux-phone-oco/lab-tools/pull/278))

## [0.32.2](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.32.1...lpoco-health-v0.32.2) - 2026-11-19

### Added

- *(attended)* check --host runs the installed devlab on the manifest ([#276](https://github.com/linux-phone-oco/lab-tools/pull/276))

## [0.32.1](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.32.0...lpoco-health-v0.32.1) - 2026-11-19

### Added

- *(devlab)* kernel try --cmdline boots an installed kernel once with extra options ([#272](https://github.com/linux-phone-oco/lab-tools/pull/272))
- *(attended)* ship lpoco-attended with the family and refuse a stray word ([#274](https://github.com/linux-phone-oco/lab-tools/pull/274))
- *(attended)* an optional per-call time limit (--call-limit SECONDS) ([#275](https://github.com/linux-phone-oco/lab-tools/pull/275))

## [0.32.0](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.31.1...lpoco-health-v0.32.0) - 2026-11-19

### Added

- *(manifest)* homes for the attended keys; lpoco-attended reads dev() and proc() ([#270](https://github.com/linux-phone-oco/lab-tools/pull/270))

## [0.31.1](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.31.0...lpoco-health-v0.31.1) - 2026-11-19

### Added

- *(attended)* lpoco-attended new|run|check for a device repo's procedures ([#268](https://github.com/linux-phone-oco/lab-tools/pull/268))

## [0.31.0](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.30.0...lpoco-health-v0.31.0) - 2026-11-19

### Added

- *(attended)* boot_once and back_to_known_good read the device's [kernels] ([#267](https://github.com/linux-phone-oco/lab-tools/pull/267))
- *(attended)* physical acts over a Bench, the person by default ([#265](https://github.com/linux-phone-oco/lab-tools/pull/265))

## [0.30.0](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.29.6...lpoco-health-v0.30.0) - 2026-11-19

### Added

- *(attended)* wait_for_gadget reads the usb_id the device declares; [[host.gadget]] usb_id ([#264](https://github.com/linux-phone-oco/lab-tools/pull/264))
- *(attended)* the log files what the phone said to a passing step ([#262](https://github.com/linux-phone-oco/lab-tools/pull/262))

## [0.29.6](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.29.5...lpoco-health-v0.29.6) - 2026-11-19

### Added

- *(attended)* procedure() loads the named device's device.toml and hands devlab that file ([#260](https://github.com/linux-phone-oco/lab-tools/pull/260))

## [0.29.5](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.29.4...lpoco-health-v0.29.5) - 2026-11-19

### Added

- *(health)* suspend cycle --before/--after hooks ([#257](https://github.com/linux-phone-oco/lab-tools/pull/257))
- *(attended)* --until FIRST_PROMPT and --part NAME ([#259](https://github.com/linux-phone-oco/lab-tools/pull/259))

## [0.29.4](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.29.3...lpoco-health-v0.29.4) - 2026-11-19

### Added

- *(attended)* wait_for_usb is keyed to bring-up step gadget-enumerates ([#255](https://github.com/linux-phone-oco/lab-tools/pull/255))

## [0.29.3](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.29.2...lpoco-health-v0.29.3) - 2026-11-19

### Added

- *(attended)* library steps boot_once and back_to_known_good, tested on a stand-in ([#253](https://github.com/linux-phone-oco/lab-tools/pull/253))

## [0.29.2](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.29.1...lpoco-health-v0.29.2) - 2026-11-19

### Added

- *(attended)* library steps read_dmesg and wait_for_usb, tested on a stand-in and a fake bus ([#251](https://github.com/linux-phone-oco/lab-tools/pull/251))

## [0.29.1](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.29.0...lpoco-health-v0.29.1) - 2026-11-19

### Added

- *(attended)* library steps dmesg_clean, check_probe, wait_for_phone, tested on a stand-in ([#250](https://github.com/linux-phone-oco/lab-tools/pull/250))

### Other

- *(attended)* the example names the release that carries it ([#248](https://github.com/linux-phone-oco/lab-tools/pull/248))

## [0.29.0](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.28.3...lpoco-health-v0.29.0) - 2026-11-19

### Added

- *(attended)* lpoco-attended, a lane's attended procedure as free functions over one Step type ([#247](https://github.com/linux-phone-oco/lab-tools/pull/247))

### Other

- *(bringup)* the attended example names the release that carries it ([#245](https://github.com/linux-phone-oco/lab-tools/pull/245))

## [0.28.3](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.28.2...lpoco-health-v0.28.3) - 2026-11-19

### Added

- *(bringup)* attended, a library for a lane's attended procedure as a list of named steps ([#243](https://github.com/linux-phone-oco/lab-tools/pull/243))

## [0.28.2](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.28.1...lpoco-health-v0.28.2) - 2026-11-19

### Other

- *(bringup)* the bisect test decodes the kernel frame without the dtb behind it ([#241](https://github.com/linux-phone-oco/lab-tools/pull/241))

## [0.28.1](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.28.0...lpoco-health-v0.28.1) - 2026-11-19

### Other

- *(devlab)* the hold test locks a folder of its own, not the lab user's state folder ([#239](https://github.com/linux-phone-oco/lab-tools/pull/239))

## [0.28.0](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.27.3...lpoco-health-v0.28.0) - 2026-11-19

### Added

- *(layer)* apk also writes the cmdline to /usr/lib/kernel-cmdline.d/50-NAME.conf ([#237](https://github.com/linux-phone-oco/lab-tools/pull/237))

## [0.27.3](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.27.2...lpoco-health-v0.27.3) - 2026-11-19

### Added

- *(layer)* apk gets Nura's /etc/deviceinfo from [boot] and [device] ([#235](https://github.com/linux-phone-oco/lab-tools/pull/235)) ([#235](https://github.com/linux-phone-oco/lab-tools/pull/235))

## [0.27.2](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.27.1...lpoco-health-v0.27.2) - 2026-11-19

### Added

- *(layer)* refuse a modules/ symlink that leaves the module tree ([#233](https://github.com/linux-phone-oco/lab-tools/pull/233))

## [0.27.1](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.27.0...lpoco-health-v0.27.1) - 2026-11-19

### Added

- *(layer)* apk -boot package with mkinitfs module globs and a feature scriptlet ([#231](https://github.com/linux-phone-oco/lab-tools/pull/231))

## [0.27.0](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.26.1...lpoco-health-v0.27.0) - 2026-11-19

### Added

- *(layer)* --kernel-build packs a finished kernel build as linux-NAME for arm64 ([#229](https://github.com/linux-phone-oco/lab-tools/pull/229))

## [0.26.1](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.26.0...lpoco-health-v0.26.1) - 2026-11-19

### Other

- *(layer)* pack_run asserts the written postinstall is the one nfpm is given ([#227](https://github.com/linux-phone-oco/lab-tools/pull/227))

## [0.26.0](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.25.0...lpoco-health-v0.26.0) - 2026-11-19

### Added

- *(layer)* [layer.names.FORMAT] names a dependency token per package format ([#225](https://github.com/linux-phone-oco/lab-tools/pull/225))

## [0.25.0](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.24.3...lpoco-health-v0.25.0) - 2026-11-19

### Added

- *(layer)* lpoco layer pack applies the systemd preset after install, on first install only ([#223](https://github.com/linux-phone-oco/lab-tools/pull/223))

## [0.24.3](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.24.2...lpoco-health-v0.24.3) - 2026-11-19

### Other

- lpoco layer pack run against a stand-in nfpm ([#221](https://github.com/linux-phone-oco/lab-tools/pull/221))

## [0.24.2](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.24.1...lpoco-health-v0.24.2) - 2026-11-19

### Added

- *(layer)* lpoco layer pack refuses an unpackable layer and removes stale packages ([#219](https://github.com/linux-phone-oco/lab-tools/pull/219))

## [0.24.1](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.24.0...lpoco-health-v0.24.1) - 2026-11-19

### Added

- *(layer)* lpoco layer pack - the device layer as nfpm packages for apk, deb, rpm and archlinux ([#217](https://github.com/linux-phone-oco/lab-tools/pull/217))

## [0.24.0](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.23.0...lpoco-health-v0.24.0) - 2026-11-19

### Added

- *(manifest)* [layer] table - files, dependency tokens, kernel, boot, firmware, early modules ([#212](https://github.com/linux-phone-oco/lab-tools/pull/212))

## [0.23.0](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.22.2...lpoco-health-v0.23.0) - 2026-11-19

### Added

- *(health)* suspend cycle stops and restarts [health] suspend_stop services ([#209](https://github.com/linux-phone-oco/lab-tools/pull/209))

## [0.22.2](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.22.1...lpoco-health-v0.22.2) - 2026-11-19

### Added

- *(health)* test-layer-quiet base check, and each report says which layer the phone booted ([#207](https://github.com/linux-phone-oco/lab-tools/pull/207))

## [0.22.1](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.22.0...lpoco-health-v0.22.1) - 2026-11-19

### Fixed

- *(bringup)* dt-check's verdict comes from the schema's output, defconfig first, tools baked in ([#205](https://github.com/linux-phone-oco/lab-tools/pull/205))

### Other

- MIT OR Apache-2.0 with LICENSE texts, SPDX headers, REUSE.toml and a licence check ([#203](https://github.com/linux-phone-oco/lab-tools/pull/203))

## [0.22.0](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.21.2...lpoco-health-v0.22.0) - 2026-11-19

### Added

- *(host)* name a phone user config that drifts from its default or base copy ([#201](https://github.com/linux-phone-oco/lab-tools/pull/201))

## [0.21.2](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.21.1...lpoco-health-v0.21.2) - 2026-11-19

### Added

- *(bringup)* dt-check binding|dtbs, the kernel's devicetree checks in a digest-pinned container ([#199](https://github.com/linux-phone-oco/lab-tools/pull/199))

## [0.21.1](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.21.0...lpoco-health-v0.21.1) - 2026-11-19

### Added

- *(bringup)* reference capture and diff, the stock OS against our boot ([#197](https://github.com/linux-phone-oco/lab-tools/pull/197))

## [0.21.0](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.20.1...lpoco-health-v0.21.0) - 2026-11-18

### Added

- *(bringup)* [boot.gadget] console = "ffs" makes the init start the FunctionFS ACM helper ([#195](https://github.com/linux-phone-oco/lab-tools/pull/195))

### Other

- *(ffs-acm)* license MIT OR Apache-2.0, like the rest of the lpoco family ([#194](https://github.com/linux-phone-oco/lab-tools/pull/194))

## [0.20.1](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.20.0...lpoco-health-v0.20.1) - 2026-11-18

### Added

- *(ffs-acm)* the FunctionFS ACM console helper joins the family ([#192](https://github.com/linux-phone-oco/lab-tools/pull/192))

## [0.20.0](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.19.0...lpoco-health-v0.20.0) - 2026-11-18

### Other

- *(manifest)* ShellWord - a gadget word the init cannot carry cannot be held ([#190](https://github.com/linux-phone-oco/lab-tools/pull/190))

## [0.19.0](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.18.3...lpoco-health-v0.19.0) - 2026-11-18

### Added

- *(bringup)* [boot.gadget] window - a read-only log LUN in the init ([#188](https://github.com/linux-phone-oco/lab-tools/pull/188))

## [0.18.3](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.18.2...lpoco-health-v0.18.3) - 2026-11-18

### Added

- *(bringup)* initramfs files - the init's DHCP and selftest files shipped with it ([#186](https://github.com/linux-phone-oco/lab-tools/pull/186))

## [0.18.2](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.18.1...lpoco-health-v0.18.2) - 2026-11-18

### Added

- *(manifest)* a bad [boot.gadget] word is refused when device.toml is read ([#185](https://github.com/linux-phone-oco/lab-tools/pull/185))

## [0.18.1](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.18.0...lpoco-health-v0.18.1) - 2026-11-18

### Other

- *(health)* mark the keep-awake as a workaround for sxmo-autosuspend-backoff ([#181](https://github.com/linux-phone-oco/lab-tools/pull/181))

## [0.18.0](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.17.1...lpoco-health-v0.18.0) - 2026-11-18

### Added

- *(manifest)* device.toml declared once in Rust, unknown fields refused, schema projected ([#179](https://github.com/linux-phone-oco/lab-tools/pull/179))

## [0.17.1](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.17.0...lpoco-health-v0.17.1) - 2026-11-18

### Fixed

- *(host)* restore the per-device phone share ([#164](https://github.com/linux-phone-oco/lab-tools/pull/164)) and the 0.14.2 changelogs that #165 reverted ([#177](https://github.com/linux-phone-oco/lab-tools/pull/177))

## [0.17.0](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.16.0...lpoco-health-v0.17.0) - 2026-11-18

### Added

- *(host)* a passing share check records the rule it proved, so the first plan asks no sudo ([#175](https://github.com/linux-phone-oco/lab-tools/pull/175))

## [0.16.0](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.15.1...lpoco-health-v0.16.0) - 2026-11-18

### Added

- *(host)* record each root file prepare installs, so plan reads an unreadable one as up to date ([#173](https://github.com/linux-phone-oco/lab-tools/pull/173))

## [0.15.1](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.15.0...lpoco-health-v0.15.1) - 2026-11-18

### Added

- *(lab)* a health run names a phone-side piece off main, from the report it reads back ([#170](https://github.com/linux-phone-oco/lab-tools/pull/170))

## [0.15.0](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.14.1...lpoco-health-v0.15.0) - 2026-11-18

### Added

- *(host)* check names a stale phone-side piece from the phone's last gathered report ([#165](https://github.com/linux-phone-oco/lab-tools/pull/165))

## [0.14.1](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.14.0...lpoco-health-v0.14.1) - 2026-11-18

### Fixed

- *(host)* prepare installs tools by writing a new file and renaming it over the old ([#162](https://github.com/linux-phone-oco/lab-tools/pull/162))

## [0.14.0](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.13.0...lpoco-health-v0.14.0) - 2026-11-18

### Added

- lpoco-host check exercises the share, prepare ends with it, revoke now removes the grant ([#160](https://github.com/linux-phone-oco/lab-tools/pull/160))

## [0.13.0](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.12.2...lpoco-health-v0.13.0) - 2026-11-18

### Added

- root is asked only by prepare behind sudo; the phone share is a polkit-started unit ([#159](https://github.com/linux-phone-oco/lab-tools/pull/159))
- lpoco-lab flash bakes the image without root or a mount (debugfs and mtools) ([#156](https://github.com/linux-phone-oco/lab-tools/pull/156))

## [0.12.2](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.12.1...lpoco-health-v0.12.2) - 2026-11-18

### Added

- *(health)* lab-pieces check reports each declared file's blob id and package version ([#150](https://github.com/linux-phone-oco/lab-tools/pull/150))
- lpoco-lab job: a long job is its own user unit that holds the lab awake while it runs ([#153](https://github.com/linux-phone-oco/lab-tools/pull/153))

### Fixed

- devlab watch no longer files a board task: the verdict is a journal line ([#152](https://github.com/linux-phone-oco/lab-tools/pull/152))

## [0.12.1](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.12.0...lpoco-health-v0.12.1) - 2026-11-18

### Added

- *(health)* lpoco-health awake, the lab phone's keep-awake as a package unit ([#148](https://github.com/linux-phone-oco/lab-tools/pull/148))

## [0.12.0](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.11.0...lpoco-health-v0.12.0) - 2026-11-18

### Fixed

- *(host)* start an enabled watcher that is stopped ([#146](https://github.com/linux-phone-oco/lab-tools/pull/146))

## [0.11.0](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.10.0...lpoco-health-v0.11.0) - 2026-11-18

### Added

- *(host)* gadget net_address - the host's link config for the named USB network ([#144](https://github.com/linux-phone-oco/lab-tools/pull/144))

## [0.10.0](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.9.0...lpoco-health-v0.10.0) - 2026-11-18

### Added

- *(host)* gadget net_name - a stable interface name by serial ([#142](https://github.com/linux-phone-oco/lab-tools/pull/142))

## [0.9.0](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.8.0...lpoco-health-v0.9.0) - 2026-11-18

### Added

- *(host)* [host] targets - plan names each cross target, check fails a missing one ([#140](https://github.com/linux-phone-oco/lab-tools/pull/140))

## [0.8.0](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.7.1...lpoco-health-v0.8.0) - 2026-11-18

### Added

- *(host)* [host] commands - plan names each, check fails a missing one, nothing installed ([#138](https://github.com/linux-phone-oco/lab-tools/pull/138))

## [0.7.1](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.7.0...lpoco-health-v0.7.1) - 2026-11-18

### Added

- *(host)* plan and check name foreign udev rules that could cross ours ([#136](https://github.com/linux-phone-oco/lab-tools/pull/136))

## [0.7.0](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.6.1...lpoco-health-v0.7.0) - 2026-11-18

### Added

- *(host)* watchers only for devices whose [host] says watch = true ([#135](https://github.com/linux-phone-oco/lab-tools/pull/135))
- *(host)* devlab-watch@ user units per device, enabled and restarted by prepare ([#133](https://github.com/linux-phone-oco/lab-tools/pull/133))

## [0.6.1](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.6.0...lpoco-health-v0.6.1) - 2026-11-18

### Added

- *(host)* check names a gadget that enumerated with a serial no device declares ([#131](https://github.com/linux-phone-oco/lab-tools/pull/131))

## [0.6.0](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.5.0...lpoco-health-v0.6.0) - 2026-11-18

### Added

- *(host)* gadget_group in lab.toml gives each gadget node a group and mode 0660 ([#129](https://github.com/linux-phone-oco/lab-tools/pull/129))

## [0.5.0](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.4.1...lpoco-health-v0.5.0) - 2026-11-18

### Fixed

- *(host)* lpoco host reads lab.toml from origin/main, naming the rev ([#127](https://github.com/linux-phone-oco/lab-tools/pull/127))

## [0.4.1](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.4.0...lpoco-health-v0.4.1) - 2026-11-18

### Added

- *(health)* lpoco-health suspend plan|cycle, one controlled suspend counted ([#125](https://github.com/linux-phone-oco/lab-tools/pull/125))

## [0.4.0](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.3.8...lpoco-health-v0.4.0) - 2026-11-18

### Added

- *(bringup)* image bisect SERIES, a declared series of swaps counted against the control ([#123](https://github.com/linux-phone-oco/lab-tools/pull/123))

## [0.3.8](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.3.7...lpoco-health-v0.3.8) - 2026-11-18

### Fixed

- *(release)* every member lists the others in changelog_include, one PR writes all changelogs ([#121](https://github.com/linux-phone-oco/lab-tools/pull/121))

### Other

- release v0.3.7 ([#120](https://github.com/linux-phone-oco/lab-tools/pull/120))

## [0.3.7](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.3.6...lpoco-health-v0.3.7) - 2026-11-18

### Other

- release v0.3.6 ([#117](https://github.com/linux-phone-oco/lab-tools/pull/117))

## [0.3.6](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.3.5...lpoco-health-v0.3.6) - 2026-11-18

### Other

- release v0.3.6 ([#115](https://github.com/linux-phone-oco/lab-tools/pull/115))

## [0.3.5](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.3.4...lpoco-health-v0.3.5) - 2026-11-18

### Other

- release v0.3.4 ([#109](https://github.com/linux-phone-oco/lab-tools/pull/109))

## [0.3.4](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.3.3...lpoco-health-v0.3.4) - 2026-11-18

### Other

- release v0.3.4 ([#107](https://github.com/linux-phone-oco/lab-tools/pull/107))

## [0.3.3](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.3.2...lpoco-health-v0.3.3) - 2026-11-18

### Added

- suite check suspend-irq-quiet, interrupts across one suspended cycle ([#106](https://github.com/linux-phone-oco/lab-tools/pull/106))

## [0.3.1](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.3.0...lpoco-health-v0.3.1) - 2026-11-18

### Other

- the mark and the health service say lpoco, kept so by a test (names-sweep) ([#100](https://github.com/linux-phone-oco/lab-tools/pull/100))

## [0.2.2](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.2.1...lpoco-health-v0.2.2) - 2026-11-17

### Added

- --help and -h print the usage in lpoco, lpoco-host, lpoco-bringup and lpoco-health ([#93](https://github.com/linux-phone-oco/lab-tools/pull/93))

## [0.2.0](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.1.7...lpoco-health-v0.2.0) - 2026-11-17

### Added

- devlab becomes lpoco-lab and tone lpoco-tone, old names kept as second binaries ([#86](https://github.com/linux-phone-oco/lab-tools/pull/86))

### Other

- lpoco dispatcher ([#83](https://github.com/linux-phone-oco/lab-tools/pull/83))

## [0.1.7](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-health-v0.1.6...lpoco-health-v0.1.7) - 2026-11-17

### Fixed

- *(lpoco-health)* keep no_sim and the old library path for the phone's own checks ([#76](https://github.com/linux-phone-oco/lab-tools/pull/76))

## [0.1.6](https://github.com/linux-phone-oco/lab-tools/compare/devlab-health-v0.1.5...devlab-health-v0.1.6) - 2026-11-17

### Added

- *(health)* no_sim helper; mobile data and modem-registered skip 'no SIM card' ([#73](https://github.com/linux-phone-oco/lab-tools/pull/73))

## [0.1.5](https://github.com/linux-phone-oco/lab-tools/compare/devlab-health-v0.1.4...devlab-health-v0.1.5) - 2026-11-17

### Added

- sensors counted through iio-sensor-proxy too; proximity-reads ([#68](https://github.com/linux-phone-oco/lab-tools/pull/68))

## [0.1.4](https://github.com/linux-phone-oco/lab-tools/compare/devlab-health-v0.1.3...devlab-health-v0.1.4) - 2026-11-17

### Fixed

- mobile-data measures the data bearer, never the IMS one beside it ([#62](https://github.com/linux-phone-oco/lab-tools/pull/62))

## [0.1.3](https://github.com/linux-phone-oco/lab-tools/compare/devlab-health-v0.1.2...devlab-health-v0.1.3) - 2026-11-17

### Added

- mobile-data in the generic suite, its bytes counted against a monthly budget ([#60](https://github.com/linux-phone-oco/lab-tools/pull/60))

## [0.1.2](https://github.com/linux-phone-oco/lab-tools/compare/devlab-health-v0.1.1...devlab-health-v0.1.2) - 2026-11-17

### Added

- devlab-health tone make|find: the tone crate on the phone, for checks that listen ([#57](https://github.com/linux-phone-oco/lab-tools/pull/57))

## [0.1.1](https://github.com/linux-phone-oco/lab-tools/compare/devlab-health-v0.1.0...devlab-health-v0.1.1) - 2026-11-17

### Added

- the telephony layer: checks that cost something, at most once a day ([#56](https://github.com/linux-phone-oco/lab-tools/pull/56))

### Other

- *(devlab-health)* release v0.1.0 ([#49](https://github.com/linux-phone-oco/lab-tools/pull/49))

## [0.1.0](https://github.com/linux-phone-oco/lab-tools/releases/tag/devlab-health-v0.1.0) - 2026-11-17

### Added

- Deep sleep's check: soc-sleeps reads the SoC's own counters after every boot ([#39](https://github.com/linux-phone-oco/lab-tools/pull/39))
- The phone checks its own health after every boot: devlab-health and devlab suite ([#29](https://github.com/linux-phone-oco/lab-tools/pull/29))

### Fixed

- Test sounds are quiet: a level and volume per phone, -40 dBFS at 25% by default ([#45](https://github.com/linux-phone-oco/lab-tools/pull/45))
