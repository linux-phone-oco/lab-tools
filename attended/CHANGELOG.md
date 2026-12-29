# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.0.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.48.2](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-attended-v0.48.1...lpoco-attended-v0.48.2) - 2026-12-29

### Other

- *(deps)* lpoco-manifest 0.72.0 -> 0.74.1 ([#1019](https://github.com/linux-phone-oco/lab-tools/pull/1019))

## [0.48.1](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-attended-v0.48.0...lpoco-attended-v0.48.1) - 2026-12-29

### Fixed

- *(attended)* a run holds its own output, so its caller's death ends no step, way back or child

## [0.48.0](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-attended-v0.47.67...lpoco-attended-v0.48.0) - 2026-12-28

### Added

- *(attended)* --hands, a state folder and ended_by() for a way back

## [0.47.67](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-attended-v0.47.66...lpoco-attended-v0.47.67) - 2026-12-28

### Other

- *(deps)* lpoco-manifest 0.71.19 -> 0.72.0 ([#992](https://github.com/linux-phone-oco/lab-tools/pull/992))
- *(deps)* lpoco-manifest 0.71.18 -> 0.71.19 ([#987](https://github.com/linux-phone-oco/lab-tools/pull/987))

## [0.47.66](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-attended-v0.47.65...lpoco-attended-v0.47.66) - 2026-12-28

### Other

- *(deps)* lpoco-manifest 0.71.16 -> 0.71.18 ([#982](https://github.com/linux-phone-oco/lab-tools/pull/982))

## [0.47.65](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-attended-v0.47.64...lpoco-attended-v0.47.65) - 2026-12-28

### Other

- *(deps)* lpoco-manifest 0.71.10 -> 0.71.16 ([#974](https://github.com/linux-phone-oco/lab-tools/pull/974))

## [0.47.64](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-attended-v0.47.63...lpoco-attended-v0.47.64) - 2026-12-28

### Other

- the programs a stand-in calls are found on PATH too
- fail or ignore with the reason instead of skipping

## [0.47.63](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-attended-v0.47.62...lpoco-attended-v0.47.63) - 2026-12-26

### Other

- *(deps)* lpoco-manifest 0.71.8 -> 0.71.10 ([#947](https://github.com/linux-phone-oco/lab-tools/pull/947))

## [0.47.62](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-attended-v0.47.61...lpoco-attended-v0.47.62) - 2026-12-25

### Added

- *(lpoco-promote)* the one procedure that makes a judged candidate a phone's default

### Fixed

- *(promote)* a signal between two states of the phone is finished or put back, hangs end
- *(promote)* a write that began is finished or put back, whatever terminal or signals do

### Other

- *(lpoco-attended)* the changelog is the release's to write

## [0.47.61](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-attended-v0.47.60...lpoco-attended-v0.47.61) - 2026-12-25

### Other

- *(deps)* lpoco-manifest 0.71.7 -> 0.71.8 ([#940](https://github.com/linux-phone-oco/lab-tools/pull/940))

## [0.47.60](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-attended-v0.47.59...lpoco-attended-v0.47.60) - 2026-12-25

### Added

- *(attended)* lpoco_attended::osfact offers android_bootimg, so walleye pins lpoco-attended alone

## [0.47.59](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-attended-v0.47.58...lpoco-attended-v0.47.59) - 2026-12-25

### Other

- *(deps)* lpoco-manifest 0.71.6 -> 0.71.7 ([#936](https://github.com/linux-phone-oco/lab-tools/pull/936))

## [0.47.58](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-attended-v0.47.57...lpoco-attended-v0.47.58) - 2026-12-24

### Added

- *(attended)* lpoco-attended re-exports the lpoco-manifest it is built with, so labs pin it alone

## [0.47.57](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-attended-v0.47.56...lpoco-attended-v0.47.57) - 2026-12-24

### Other

- *(deps)* lpoco-manifest 0.71.5 -> 0.71.6 ([#932](https://github.com/linux-phone-oco/lab-tools/pull/932))

## [0.47.56](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-attended-v0.47.55...lpoco-attended-v0.47.56) - 2026-12-24

### Fixed

- a real phone run held to the agents' CPUs goes on in a scope of its own in app.slice

### Other

- *(attended)* the golden runs say the same whether the test is held to the agents' CPUs or not

## [0.47.55](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-attended-v0.47.54...lpoco-attended-v0.47.55) - 2026-12-24

### Other

- *(deps)* lpoco-manifest 0.71.3 -> 0.71.5 ([#926](https://github.com/linux-phone-oco/lab-tools/pull/926))

## [0.47.54](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-attended-v0.47.53...lpoco-attended-v0.47.54) - 2026-12-24

### Other

- *(attended)* the golden window run's prompt is waited for as long as the other first signs are
- *(attended)* lpoco-attended's lib.rs is its surface only: twelve purpose modules

## [0.47.53](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-attended-v0.47.52...lpoco-attended-v0.47.53) - 2026-12-24

### Other

- *(attended)* a run's first sign is waited for as long as a busy machine needs to build it ([#920](https://github.com/linux-phone-oco/lab-tools/pull/920))

## [0.47.52](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-attended-v0.47.51...lpoco-attended-v0.47.52) - 2026-12-24

### Fixed

- command output that is kept or passed on is never made text lossily ([#915](https://github.com/linux-phone-oco/lab-tools/pull/915))

### Other

- *(deps)* lpoco-manifest 0.71.2 -> 0.71.3 ([#916](https://github.com/linux-phone-oco/lab-tools/pull/916))

## [0.47.51](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-attended-v0.47.50...lpoco-attended-v0.47.51) - 2026-12-23

### Other

- *(deps)* lpoco-manifest 0.71.0 -> 0.71.2 ([#907](https://github.com/linux-phone-oco/lab-tools/pull/907))

## [0.47.50](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-attended-v0.47.49...lpoco-attended-v0.47.50) - 2026-12-23

### Other

- *(deps)* lpoco-manifest 0.70.1 -> 0.71.0 (its gate failed) ([#898](https://github.com/linux-phone-oco/lab-tools/pull/898))

## [0.47.49](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-attended-v0.47.48...lpoco-attended-v0.47.49) - 2026-12-23

### Other

- *(deps)* lpoco-manifest 0.70.0 -> 0.70.1 ([#893](https://github.com/linux-phone-oco/lab-tools/pull/893))

## [0.47.48](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-attended-v0.47.47...lpoco-attended-v0.47.48) - 2026-12-23

### Other

- *(deps)* lpoco-manifest 0.69.1 -> 0.70.0 ([#891](https://github.com/linux-phone-oco/lab-tools/pull/891))

## [0.47.47](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-attended-v0.47.46...lpoco-attended-v0.47.47) - 2026-12-23

### Other

- *(deps)* lpoco-manifest 0.69.0 -> 0.69.1 ([#883](https://github.com/linux-phone-oco/lab-tools/pull/883))

## [0.47.46](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-attended-v0.47.45...lpoco-attended-v0.47.46) - 2026-12-23

### Other

- *(deps)* lpoco-manifest 0.67.4 -> 0.69.0 ([#877](https://github.com/linux-phone-oco/lab-tools/pull/877))

## [0.47.45](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-attended-v0.47.44...lpoco-attended-v0.47.45) - 2026-12-23

### Other

- *(deps)* lpoco-manifest 0.67.1 -> 0.67.4 ([#857](https://github.com/linux-phone-oco/lab-tools/pull/857))

## [0.47.44](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-attended-v0.47.43...lpoco-attended-v0.47.44) - 2026-12-23

### Other

- *(deps)* lpoco-manifest 0.66.0 -> 0.67.1 ([#845](https://github.com/linux-phone-oco/lab-tools/pull/845))

## [0.47.43](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-attended-v0.47.42...lpoco-attended-v0.47.43) - 2026-12-20

### Other

- *(deps)* lpoco-manifest 0.65.9 -> 0.66.0 ([#837](https://github.com/linux-phone-oco/lab-tools/pull/837))

## [0.47.42](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-attended-v0.47.41...lpoco-attended-v0.47.42) - 2026-12-20

### Other

- *(deps)* lpoco-manifest 0.65.8 -> 0.65.9 ([#828](https://github.com/linux-phone-oco/lab-tools/pull/828))

## [0.47.41](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-attended-v0.47.40...lpoco-attended-v0.47.41) - 2026-12-20

### Other

- *(deps)* lpoco-manifest 0.65.7 -> 0.65.8 ([#820](https://github.com/linux-phone-oco/lab-tools/pull/820))

## [0.47.40](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-attended-v0.47.39...lpoco-attended-v0.47.40) - 2026-12-20

### Other

- two checks run together share no cache, no store path and no process match ([#815](https://github.com/linux-phone-oco/lab-tools/pull/815))

## [0.47.39](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-attended-v0.47.38...lpoco-attended-v0.47.39) - 2026-12-14

### Other

- *(deps)* lpoco-manifest 0.65.6 -> 0.65.7 ([#813](https://github.com/linux-phone-oco/lab-tools/pull/813))

## [0.47.38](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-attended-v0.47.37...lpoco-attended-v0.47.38) - 2026-12-13

### Other

- *(deps)* lpoco-manifest 0.65.5 -> 0.65.6 ([#809](https://github.com/linux-phone-oco/lab-tools/pull/809))

## [0.47.37](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-attended-v0.47.36...lpoco-attended-v0.47.37) - 2026-12-13

### Other

- *(deps)* lpoco-manifest 0.65.4 -> 0.65.5 ([#805](https://github.com/linux-phone-oco/lab-tools/pull/805))

## [0.47.36](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-attended-v0.47.35...lpoco-attended-v0.47.36) - 2026-12-12

### Other

- *(deps)* lpoco-manifest 0.65.3 -> 0.65.4 ([#801](https://github.com/linux-phone-oco/lab-tools/pull/801))

## [0.47.35](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-attended-v0.47.34...lpoco-attended-v0.47.35) - 2026-12-12

### Other

- *(deps)* lpoco-manifest 0.65.2 -> 0.65.3 ([#798](https://github.com/linux-phone-oco/lab-tools/pull/798))
- LICENSE ([#794](https://github.com/linux-phone-oco/lab-tools/pull/794))

## [0.47.34](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-attended-v0.47.33...lpoco-attended-v0.47.34) - 2026-12-09

### Other

- *(deps)* lpoco-manifest 0.65.1 -> 0.65.2 ([#791](https://github.com/linux-phone-oco/lab-tools/pull/791))

## [0.47.33](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-attended-v0.47.32...lpoco-attended-v0.47.33) - 2026-12-04

### Other

- *(deps)* lpoco-manifest 0.65.0 -> 0.65.1 ([#781](https://github.com/linux-phone-oco/lab-tools/pull/781))

## [0.47.32](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-attended-v0.47.31...lpoco-attended-v0.47.32) - 2026-12-04

### Other

- *(deps)* lpoco-manifest 0.64.1 -> 0.65.0 ([#777](https://github.com/linux-phone-oco/lab-tools/pull/777))

## [0.47.31](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-attended-v0.47.30...lpoco-attended-v0.47.31) - 2026-12-04

### Other

- *(deps)* lpoco-manifest 0.63.2 -> 0.64.1 ([#772](https://github.com/linux-phone-oco/lab-tools/pull/772))

## [0.47.30](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-attended-v0.47.29...lpoco-attended-v0.47.30) - 2026-12-04

### Other

- *(deps)* lpoco-manifest 0.63.1 -> 0.63.2 ([#769](https://github.com/linux-phone-oco/lab-tools/pull/769))

## [0.47.29](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-attended-v0.47.28...lpoco-attended-v0.47.29) - 2026-12-03

### Fixed

- *(attended)* a boot step keeps the bound it is given as its deadline; bounds tested at the binary ([#751](https://github.com/linux-phone-oco/lab-tools/pull/751))

## [0.47.28](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-attended-v0.47.27...lpoco-attended-v0.47.28) - 2026-12-03

### Other

- *(deps)* lpoco-manifest 0.63.0 -> 0.63.1 ([#746](https://github.com/linux-phone-oco/lab-tools/pull/746))

## [0.47.27](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-attended-v0.47.26...lpoco-attended-v0.47.27) - 2026-12-03

### Added

- *(attended)* a person is never asked inside a running self-reboot window ([#741](https://github.com/linux-phone-oco/lab-tools/pull/741))

## [0.47.26](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-attended-v0.47.25...lpoco-attended-v0.47.26) - 2026-12-02

### Other

- *(deps)* lpoco-manifest 0.62.0 -> 0.63.0 ([#739](https://github.com/linux-phone-oco/lab-tools/pull/739))

## [0.47.25](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-attended-v0.47.24...lpoco-attended-v0.47.25) - 2026-12-02

### Other

- *(deps)* lpoco-manifest 0.61.17 -> 0.62.0 ([#732](https://github.com/linux-phone-oco/lab-tools/pull/732))

## [0.47.24](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-attended-v0.47.23...lpoco-attended-v0.47.24) - 2026-12-02

### Other

- *(deps)* lpoco-manifest 0.61.16 -> 0.61.17 ([#729](https://github.com/linux-phone-oco/lab-tools/pull/729))

## [0.47.23](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-attended-v0.47.22...lpoco-attended-v0.47.23) - 2026-12-02

### Other

- *(deps)* lpoco-manifest 0.61.3 -> 0.61.16 ([#723](https://github.com/linux-phone-oco/lab-tools/pull/723))

## [0.47.22](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-attended-v0.47.21...lpoco-attended-v0.47.22) - 2026-12-02

### Other

- *(deps)* lpoco-manifest 0.61.2 -> 0.61.3 ([#720](https://github.com/linux-phone-oco/lab-tools/pull/720))

## [0.47.21](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-attended-v0.47.20...lpoco-attended-v0.47.21) - 2026-12-01

### Other

- *(deps)* lpoco-manifest 0.61.1 -> 0.61.2 ([#685](https://github.com/linux-phone-oco/lab-tools/pull/685))

## [0.47.20](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-attended-v0.47.19...lpoco-attended-v0.47.20) - 2026-12-01

### Other

- *(deps)* lpoco-manifest 0.61.0 -> 0.61.1 ([#680](https://github.com/linux-phone-oco/lab-tools/pull/680))

## [0.47.19](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-attended-v0.47.18...lpoco-attended-v0.47.19) - 2026-12-01

### Other

- *(deps)* lpoco-manifest 0.60.8 -> 0.61.0 ([#675](https://github.com/linux-phone-oco/lab-tools/pull/675))

## [0.47.18](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-attended-v0.47.17...lpoco-attended-v0.47.18) - 2026-12-01

### Added

- *(health)* the composed-base check lifted into the suite, its kernel mark the device's ([#672](https://github.com/linux-phone-oco/lab-tools/pull/672))

## [0.47.17](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-attended-v0.47.16...lpoco-attended-v0.47.17) - 2026-12-01

### Other

- *(deps)* lpoco-manifest 0.60.8 -> 0.60.9 ([#671](https://github.com/linux-phone-oco/lab-tools/pull/671))

## [0.47.16](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-attended-v0.47.15...lpoco-attended-v0.47.16) - 2026-12-01

### Other

- *(deps)* lpoco-manifest 0.60.6 -> 0.60.8 ([#667](https://github.com/linux-phone-oco/lab-tools/pull/667))

## [0.47.15](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-attended-v0.47.14...lpoco-attended-v0.47.15) - 2026-12-01

### Other

- *(deps)* lpoco-manifest 0.60.5 -> 0.60.6 ([#663](https://github.com/linux-phone-oco/lab-tools/pull/663))

## [0.47.14](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-attended-v0.47.13...lpoco-attended-v0.47.14) - 2026-12-01

### Other

- *(deps)* lpoco-manifest 0.60.4 -> 0.60.5 ([#659](https://github.com/linux-phone-oco/lab-tools/pull/659))

## [0.47.13](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-attended-v0.47.12...lpoco-attended-v0.47.13) - 2026-12-01

### Other

- *(deps)* lpoco-manifest 0.60.0 -> 0.60.4 ([#654](https://github.com/linux-phone-oco/lab-tools/pull/654))

## [0.47.12](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-attended-v0.47.11...lpoco-attended-v0.47.12) - 2026-12-01

### Added

- *(osfact)* a package's file name and release come from the distribution's [package] table ([#647](https://github.com/linux-phone-oco/lab-tools/pull/647))

## [0.47.11](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-attended-v0.47.10...lpoco-attended-v0.47.11) - 2026-12-01

### Other

- *(deps)* lpoco-manifest 0.60.0 -> 0.60.2 ([#646](https://github.com/linux-phone-oco/lab-tools/pull/646))

## [0.47.10](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-attended-v0.47.9...lpoco-attended-v0.47.10) - 2026-12-01

### Other

- *(deps)* lpoco-manifest 0.59.9 -> 0.60.0 ([#637](https://github.com/linux-phone-oco/lab-tools/pull/637))

## [0.47.9](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-attended-v0.47.8...lpoco-attended-v0.47.9) - 2026-12-01

### Added

- *(attended)* a bounded step's deadline also cuts host commands and waits (typed call error) ([#633](https://github.com/linux-phone-oco/lab-tools/pull/633))

## [0.47.8](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-attended-v0.47.7...lpoco-attended-v0.47.8) - 2026-12-01

### Other

- *(deps)* lpoco-manifest 0.59.7 -> 0.59.9 ([#631](https://github.com/linux-phone-oco/lab-tools/pull/631))

## [0.47.7](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-attended-v0.47.6...lpoco-attended-v0.47.7) - 2026-12-01

### Other

- *(deps)* lpoco-manifest 0.59.6 -> 0.59.7 ([#626](https://github.com/linux-phone-oco/lab-tools/pull/626))

## [0.47.6](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-attended-v0.47.5...lpoco-attended-v0.47.6) - 2026-11-30

### Other

- *(deps)* lpoco-manifest 0.59.4 -> 0.59.6 ([#621](https://github.com/linux-phone-oco/lab-tools/pull/621))

## [0.47.5](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-attended-v0.47.4...lpoco-attended-v0.47.5) - 2026-11-30

### Other

- *(deps)* lpoco-manifest 0.59.3 -> 0.59.4 ([#615](https://github.com/linux-phone-oco/lab-tools/pull/615))

## [0.47.4](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-attended-v0.47.3...lpoco-attended-v0.47.4) - 2026-11-30

### Other

- *(deps)* lpoco-manifest 0.59.1 -> 0.59.3 ([#611](https://github.com/linux-phone-oco/lab-tools/pull/611))

## [0.47.3](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-attended-v0.47.2...lpoco-attended-v0.47.3) - 2026-11-30

### Other

- measure osfact's script-running build on a hosted runner ([#603](https://github.com/linux-phone-oco/lab-tools/pull/603))

## [0.47.2](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-attended-v0.47.1...lpoco-attended-v0.47.2) - 2026-11-30

### Other

- *(deps)* lpoco-manifest 0.59.0 -> 0.59.1 ([#604](https://github.com/linux-phone-oco/lab-tools/pull/604))

## [0.47.1](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-attended-v0.47.0...lpoco-attended-v0.47.1) - 2026-11-30

### Other

- *(deps)* lpoco-manifest 0.58.12 -> 0.59.0 ([#599](https://github.com/linux-phone-oco/lab-tools/pull/599))

## [0.47.0](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-attended-v0.46.30...lpoco-attended-v0.47.0) - 2026-11-30

### Other

- [**breaking**] "part" keeps one meaning (static_builds, inputs, --stage, 85-components.sh) ([#597](https://github.com/linux-phone-oco/lab-tools/pull/597))

## [0.46.30](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-attended-v0.46.29...lpoco-attended-v0.46.30) - 2026-11-30

### Other

- *(deps)* lpoco-manifest 0.58.11 -> 0.58.12 ([#592](https://github.com/linux-phone-oco/lab-tools/pull/592))

## [0.46.29](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-attended-v0.46.28...lpoco-attended-v0.46.29) - 2026-11-30

### Other

- *(deps)* lpoco-manifest 0.58.9 -> 0.58.11 ([#589](https://github.com/linux-phone-oco/lab-tools/pull/589))

## [0.46.28](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-attended-v0.46.27...lpoco-attended-v0.46.28) - 2026-11-30

### Other

- *(deps)* lpoco-manifest 0.58.7 -> 0.58.9 ([#582](https://github.com/linux-phone-oco/lab-tools/pull/582))

## [0.46.27](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-attended-v0.46.26...lpoco-attended-v0.46.27) - 2026-11-30

### Other

- *(deps)* lpoco-manifest 0.58.6 -> 0.58.7 ([#575](https://github.com/linux-phone-oco/lab-tools/pull/575))

## [0.46.26](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-attended-v0.46.25...lpoco-attended-v0.46.26) - 2026-11-30

### Other

- *(deps)* lpoco-manifest 0.58.5 -> 0.58.6 ([#573](https://github.com/linux-phone-oco/lab-tools/pull/573))

## [0.46.25](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-attended-v0.46.24...lpoco-attended-v0.46.25) - 2026-11-30

### Other

- *(deps)* lpoco-manifest 0.58.2 -> 0.58.5 ([#568](https://github.com/linux-phone-oco/lab-tools/pull/568))

## [0.46.24](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-attended-v0.46.23...lpoco-attended-v0.46.24) - 2026-11-29

### Added

- *(attended)* a step's bound is its deadline at run time ([#559](https://github.com/linux-phone-oco/lab-tools/pull/559))

## [0.46.23](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-attended-v0.46.22...lpoco-attended-v0.46.23) - 2026-11-29

### Other

- *(deps)* lpoco-manifest 0.58.0 -> 0.58.2 ([#557](https://github.com/linux-phone-oco/lab-tools/pull/557))

## [0.46.22](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-attended-v0.46.21...lpoco-attended-v0.46.22) - 2026-11-29

### Added

- *(attended)* boot_once waits the image's own boot_wait; check_from_within bounds a check ([#551](https://github.com/linux-phone-oco/lab-tools/pull/551))

## [0.46.21](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-attended-v0.46.20...lpoco-attended-v0.46.21) - 2026-11-29

### Other

- *(deps)* lpoco-manifest 0.57.0 -> 0.57.1 ([#545](https://github.com/linux-phone-oco/lab-tools/pull/545))

## [0.46.20](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-attended-v0.46.19...lpoco-attended-v0.46.20) - 2026-11-28

### Added

- *(attended)* bounds past the booted image's self_reboot_window refuse the run (Step::within) ([#541](https://github.com/linux-phone-oco/lab-tools/pull/541))

## [0.46.19](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-attended-v0.46.18...lpoco-attended-v0.46.19) - 2026-11-28

### Other

- *(deps)* lpoco-manifest 0.56.10 -> 0.57.0 ([#539](https://github.com/linux-phone-oco/lab-tools/pull/539))

## [0.46.18](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-attended-v0.46.17...lpoco-attended-v0.46.18) - 2026-11-28

### Other

- *(deps)* lpoco-manifest 0.56.9 -> 0.56.10 ([#535](https://github.com/linux-phone-oco/lab-tools/pull/535))

## [0.46.17](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-attended-v0.46.16...lpoco-attended-v0.46.17) - 2026-11-28

### Other

- *(deps)* lpoco-manifest 0.56.8 -> 0.56.9 ([#529](https://github.com/linux-phone-oco/lab-tools/pull/529))

## [0.46.16](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-attended-v0.46.15...lpoco-attended-v0.46.16) - 2026-11-28

### Fixed

- *(attended)* notify token optional; tests never reach the author's real notify file ([#525](https://github.com/linux-phone-oco/lab-tools/pull/525))

## [0.46.15](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-attended-v0.46.14...lpoco-attended-v0.46.15) - 2026-11-28

### Added

- *(attended)* ask_author also reaches the author through ntfy, his reply is the answer ([#523](https://github.com/linux-phone-oco/lab-tools/pull/523))

## [0.46.14](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-attended-v0.46.13...lpoco-attended-v0.46.14) - 2026-11-28

### Other

- *(deps)* lpoco-manifest 0.56.7 -> 0.56.8 ([#520](https://github.com/linux-phone-oco/lab-tools/pull/520))

## [0.46.13](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-attended-v0.46.12...lpoco-attended-v0.46.13) - 2026-11-28

### Other

- *(deps)* lpoco-manifest 0.56.6 -> 0.56.7 ([#516](https://github.com/linux-phone-oco/lab-tools/pull/516))

## [0.46.12](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-attended-v0.46.11...lpoco-attended-v0.46.12) - 2026-11-28

### Other

- *(deps)* lpoco-manifest 0.56.5 -> 0.56.6 ([#513](https://github.com/linux-phone-oco/lab-tools/pull/513))

## [0.46.11](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-attended-v0.46.10...lpoco-attended-v0.46.11) - 2026-11-28

### Other

- *(deps)* lpoco-manifest 0.56.1 -> 0.56.5 ([#509](https://github.com/linux-phone-oco/lab-tools/pull/509))

## [0.46.10](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-attended-v0.46.9...lpoco-attended-v0.46.10) - 2026-11-28

### Other

- *(deps)* lpoco-manifest 0.56.0 -> 0.56.1 ([#494](https://github.com/linux-phone-oco/lab-tools/pull/494))

## [0.46.9](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-attended-v0.46.8...lpoco-attended-v0.46.9) - 2026-11-28

### Other

- *(deps)* lpoco-manifest 0.55.0 -> 0.56.0 ([#490](https://github.com/linux-phone-oco/lab-tools/pull/490))

## [0.46.8](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-attended-v0.46.7...lpoco-attended-v0.46.8) - 2026-11-28

### Other

- *(deps)* lpoco-manifest 0.54.0 -> 0.55.0 ([#486](https://github.com/linux-phone-oco/lab-tools/pull/486))

## [0.46.7](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-attended-v0.46.6...lpoco-attended-v0.46.7) - 2026-11-28

### Other

- *(deps)* lpoco-manifest 0.52.0 -> 0.54.0 ([#479](https://github.com/linux-phone-oco/lab-tools/pull/479))

## [0.46.6](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-attended-v0.46.5...lpoco-attended-v0.46.6) - 2026-11-27

### Other

- *(deps)* lpoco-manifest 0.51.0 -> 0.52.0 ([#468](https://github.com/linux-phone-oco/lab-tools/pull/468))

## [0.46.5](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-attended-v0.46.4...lpoco-attended-v0.46.5) - 2026-11-26

### Added

- *(attended)* a third signal ends a way back that hangs, naming it left unfinished (exit 3) ([#462](https://github.com/linux-phone-oco/lab-tools/pull/462))

## [0.46.4](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-attended-v0.46.3...lpoco-attended-v0.46.4) - 2026-11-26

### Added

- *(attended)* the output of a call that has ended has a bound to end in (--tail-limit) ([#460](https://github.com/linux-phone-oco/lab-tools/pull/460))

## [0.46.3](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-attended-v0.46.2...lpoco-attended-v0.46.3) - 2026-11-26

### Added

- *(attended)* a signal ends the run through the way backs owed ([#458](https://github.com/linux-phone-oco/lab-tools/pull/458))

## [0.46.2](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-attended-v0.46.1...lpoco-attended-v0.46.2) - 2026-11-26

### Added

- *(attended)* back_to_known_good runs the declared way_back and waits on back_on ([#454](https://github.com/linux-phone-oco/lab-tools/pull/454))

## [0.46.1](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-attended-v0.46.0...lpoco-attended-v0.46.1) - 2026-11-26

### Fixed

- *(attended)* pin lpoco-manifest 0.50.0 so check --host reads [connections] ([#450](https://github.com/linux-phone-oco/lab-tools/pull/450))

## [0.46.0](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-attended-v0.45.8...lpoco-attended-v0.46.0) - 2026-11-26

### Added

- *(attended)* a named connection per system a phone boots ([#448](https://github.com/linux-phone-oco/lab-tools/pull/448))

## [0.45.8](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-attended-v0.45.7...lpoco-attended-v0.45.8) - 2026-11-25

### Added

- *(attended)* lift walleye's install steps: read_slot, mount_is_readonly, adb_write_partition ([#446](https://github.com/linux-phone-oco/lab-tools/pull/446))

## [0.45.7](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-attended-v0.45.6...lpoco-attended-v0.45.7) - 2026-11-25

### Added

- *(attended)* lpoco attended export writes a procedure's checks as a LAVA test definition ([#442](https://github.com/linux-phone-oco/lab-tools/pull/442))

## [0.45.6](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-attended-v0.45.5...lpoco-attended-v0.45.6) - 2026-11-25

### Other

- *(deps)* lpoco-manifest 0.49.0 -> 0.49.1 ([#432](https://github.com/linux-phone-oco/lab-tools/pull/432))

## [0.45.5](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-attended-v0.45.4...lpoco-attended-v0.45.5) - 2026-11-24

### Other

- *(deps)* lpoco-manifest 0.48.0 -> 0.49.0 ([#421](https://github.com/linux-phone-oco/lab-tools/pull/421))

## [0.45.4](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-attended-v0.45.3...lpoco-attended-v0.45.4) - 2026-11-24

### Other

- *(deps)* lpoco-manifest 0.47.0 -> 0.48.0 ([#410](https://github.com/linux-phone-oco/lab-tools/pull/410))

## [0.45.3](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-attended-v0.45.2...lpoco-attended-v0.45.3) - 2026-11-24

### Other

- *(deps)* lpoco-manifest 0.46.0 -> 0.47.0 ([#379](https://github.com/linux-phone-oco/lab-tools/pull/379))

## [0.45.2](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-attended-v0.45.1...lpoco-attended-v0.45.2) - 2026-11-23

### Added

- *(attended)* boot an image by ensure when its recipe is declared and its file is absent ([#375](https://github.com/linux-phone-oco/lab-tools/pull/375))

### Other

- *(deps)* lpoco-manifest 0.46.0 -> 0.47.0 ([#374](https://github.com/linux-phone-oco/lab-tools/pull/374))
- *(deps)* lpoco-manifest 0.45.0 -> 0.46.0 ([#372](https://github.com/linux-phone-oco/lab-tools/pull/372))

## [0.45.1](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-attended-v0.45.0...lpoco-attended-v0.45.1) - 2026-11-23

### Added

- *(attended)* lift sees step groups, flagging a copied group as lift-group ([#366](https://github.com/linux-phone-oco/lab-tools/pull/366))

## [0.45.0](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-attended-v0.44.6...lpoco-attended-v0.45.0) - 2026-11-23

### Added

- *(attended)* [**breaking**] a check names its source, and the dry run refuses one that names none ([#364](https://github.com/linux-phone-oco/lab-tools/pull/364))

## [0.44.6](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-attended-v0.44.5...lpoco-attended-v0.44.6) - 2026-11-23

### Added

- *(attended)* into_fastboot sends the declared [boot.to_bootloader] helper ([#361](https://github.com/linux-phone-oco/lab-tools/pull/361))

### Other

- *(attended)* a helper that cannot be pushed is never run and the step says what the push said ([#363](https://github.com/linux-phone-oco/lab-tools/pull/363))
- *(deps)* lpoco-manifest 0.44.5 -> 0.45.0 ([#360](https://github.com/linux-phone-oco/lab-tools/pull/360))
- *(deps)* lpoco-manifest 0.44.4 -> 0.44.5 ([#357](https://github.com/linux-phone-oco/lab-tools/pull/357))

## [0.44.5](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-attended-v0.44.4...lpoco-attended-v0.44.5) - 2026-11-23

### Added

- *(lpoco)* lpoco-attended is tagged only when it changes ([#342](https://github.com/linux-phone-oco/lab-tools/pull/342))

## [0.44.4](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-attended-v0.44.3...lpoco-attended-v0.44.4) - 2026-11-23

### Added

- *(host)* follow does not retry a failed release before every has passed ([#340](https://github.com/linux-phone-oco/lab-tools/pull/340))

## [0.44.3](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-attended-v0.44.2...lpoco-attended-v0.44.3) - 2026-11-23

### Fixed

- *(layer)* boot.img plugin finds Debian's initrd; prove Debian through a real dpkg -i ([#339](https://github.com/linux-phone-oco/lab-tools/pull/339))

## [0.44.2](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-attended-v0.44.1...lpoco-attended-v0.44.2) - 2026-11-23

### Added

- *(layer)* boot.img trigger per base for android-bootimg layers ([#335](https://github.com/linux-phone-oco/lab-tools/pull/335))

## [0.44.1](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-attended-v0.44.0...lpoco-attended-v0.44.1) - 2026-11-23

### Added

- *(host)* follow holds every phone's keeper lease while it installs ([#333](https://github.com/linux-phone-oco/lab-tools/pull/333))

## [0.44.0](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-attended-v0.43.0...lpoco-attended-v0.44.0) - 2026-11-23

### Added

- *(host)* [tools.NAME] installs another project's release binary at its pin, checked by its sha256 ([#331](https://github.com/linux-phone-oco/lab-tools/pull/331))

## [0.43.0](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-attended-v0.42.2...lpoco-attended-v0.43.0) - 2026-11-23

### Added

- *(bringup)* kernel assemble and publish: record checks, then rhizoid assemble ([#330](https://github.com/linux-phone-oco/lab-tools/pull/330))

### Other

- a map at the top of the README and a README per crate ([#328](https://github.com/linux-phone-oco/lab-tools/pull/328))

## [0.42.2](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-attended-v0.42.1...lpoco-attended-v0.42.2) - 2026-11-21

### Fixed

- *(host)* follow judges the installed lpoco against the pin ([#326](https://github.com/linux-phone-oco/lab-tools/pull/326))

## [0.42.1](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-attended-v0.42.0...lpoco-attended-v0.42.1) - 2026-11-21

### Fixed

- *(devlab)* keeper release hardened: no-op when nothing held, tombstone first ([#324](https://github.com/linux-phone-oco/lab-tools/pull/324))

## [0.42.0](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-attended-v0.41.1...lpoco-attended-v0.42.0) - 2026-11-21

### Added

- *(host)* follow installs only inside the [follow] window ([#321](https://github.com/linux-phone-oco/lab-tools/pull/321))

### Fixed

- *(devlab)* keeper release finds its lease by name from any folder ([#323](https://github.com/linux-phone-oco/lab-tools/pull/323))

## [0.41.1](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-attended-v0.41.0...lpoco-attended-v0.41.1) - 2026-11-21

### Fixed

- *(host)* follow judges only FAIL lines of a check ([#319](https://github.com/linux-phone-oco/lab-tools/pull/319))

## [0.41.0](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-attended-v0.40.0...lpoco-attended-v0.41.0) - 2026-11-20

### Added

- *(attended)* boot_once runs declared [kernels] pre_boot gates before fastboot boot ([#317](https://github.com/linux-phone-oco/lab-tools/pull/317))

## [0.40.0](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-attended-v0.39.2...lpoco-attended-v0.40.0) - 2026-11-20

### Added

- *(devlab)* [connection] login = key reaches the phone by ssh -i its declared identity ([#316](https://github.com/linux-phone-oco/lab-tools/pull/316))

## [0.39.2](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-attended-v0.39.1...lpoco-attended-v0.39.2) - 2026-11-20

### Added

- *(devlab)* a device with no login finds the suite commands not applicable ([#312](https://github.com/linux-phone-oco/lab-tools/pull/312))

## [0.39.1](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-attended-v0.39.0...lpoco-attended-v0.39.1) - 2026-11-20

### Added

- *(attended)* boot_once checks the image's sha256 and the gadget's serial ([#310](https://github.com/linux-phone-oco/lab-tools/pull/310))

## [0.39.0](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-attended-v0.38.1...lpoco-attended-v0.39.0) - 2026-11-20

### Added

- *(attended)* boot_once boots by fastboot from memory where the device says so ([#308](https://github.com/linux-phone-oco/lab-tools/pull/308))

## [0.38.1](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-attended-v0.38.0...lpoco-attended-v0.38.1) - 2026-11-19

### Fixed

- *(attended)* EOF on stdin is no answer; with no terminal a prompt waits on its answer file ([#306](https://github.com/linux-phone-oco/lab-tools/pull/306))

## [0.38.0](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-attended-v0.37.3...lpoco-attended-v0.38.0) - 2026-11-19

### Added

- *(lab)* the phone is reached by its declared transport (ssh, telnet, adb) and login ([#304](https://github.com/linux-phone-oco/lab-tools/pull/304))

## [0.37.3](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-attended-v0.37.2...lpoco-attended-v0.37.3) - 2026-11-19

### Added

- *(attended)* a settling group settles the way backs of finished groups; leave_known_good is one ([#302](https://github.com/linux-phone-oco/lab-tools/pull/302))

## [0.37.2](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-attended-v0.37.1...lpoco-attended-v0.37.2) - 2026-11-19

### Added

- *(attended)* named step groups with a way back, phone_ready and leave_known_good ([#300](https://github.com/linux-phone-oco/lab-tools/pull/300))

## [0.37.1](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-attended-v0.37.0...lpoco-attended-v0.37.1) - 2026-11-19

### Added

- *(host)* a follow killed mid-install is stepped back by the next run ([#298](https://github.com/linux-phone-oco/lab-tools/pull/298))

## [0.37.0](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-attended-v0.36.0...lpoco-attended-v0.37.0) - 2026-11-19

### Added

- *(host)* the follow and clones services read the lab they were prepared from ([#296](https://github.com/linux-phone-oco/lab-tools/pull/296))

## [0.36.0](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-attended-v0.35.1...lpoco-attended-v0.36.0) - 2026-11-19

### Added

- *(host)* follow and prepare take one flock, so two runs never change the host together ([#293](https://github.com/linux-phone-oco/lab-tools/pull/293))

### Fixed

- *(host)* clones moves only commons places, names any other ([#295](https://github.com/linux-phone-oco/lab-tools/pull/295))

## [0.35.1](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-attended-v0.35.0...lpoco-attended-v0.35.1) - 2026-11-19

### Added

- *(lab)* a try that no new boot answers reports the host's USB timeline for the phone ([#291](https://github.com/linux-phone-oco/lab-tools/pull/291))

## [0.35.0](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-attended-v0.34.2...lpoco-attended-v0.35.0) - 2026-11-19

### Added

- *(host)* lpoco host clones fast-forwards the shared clones from a user timer ([#289](https://github.com/linux-phone-oco/lab-tools/pull/289))

## [0.34.2](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-attended-v0.34.1...lpoco-attended-v0.34.2) - 2026-11-19

### Added

- *(lab)* lpoco-lab manifest check reads a device.toml as the host does, writing nothing ([#287](https://github.com/linux-phone-oco/lab-tools/pull/287))

## [0.34.1](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-attended-v0.34.0...lpoco-attended-v0.34.1) - 2026-11-19

### Added

- *(attended)* boot_once and back_to_known_good skip when the kernel already runs ([#286](https://github.com/linux-phone-oco/lab-tools/pull/286))
- *(attended)* run --from STEP skips the steps before it; an --until stop names its --from ([#285](https://github.com/linux-phone-oco/lab-tools/pull/285))
- *(attended)* a prompt is filed and its answer file read, the terminal answering too ([#284](https://github.com/linux-phone-oco/lab-tools/pull/284))
- *(attended)* lpoco attended lift flags near-duplicate steps across device repos by body ([#282](https://github.com/linux-phone-oco/lab-tools/pull/282))

## [0.34.0](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-attended-v0.33.0...lpoco-attended-v0.34.0) - 2026-11-19

### Added

- *(host)* lpoco host follow installs a newer release in a lease-free window and lands its pin ([#280](https://github.com/linux-phone-oco/lab-tools/pull/280))

## [0.33.0](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-attended-v0.32.2...lpoco-attended-v0.33.0) - 2026-11-19

### Added

- *(host)* install the family's programs from release assets, hash checked, cargo as the fallback ([#278](https://github.com/linux-phone-oco/lab-tools/pull/278))

## [0.32.2](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-attended-v0.32.1...lpoco-attended-v0.32.2) - 2026-11-19

### Added

- *(attended)* check --host runs the installed devlab on the manifest ([#276](https://github.com/linux-phone-oco/lab-tools/pull/276))

## [0.32.1](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-attended-v0.32.0...lpoco-attended-v0.32.1) - 2026-11-19

### Added

- *(attended)* an optional per-call time limit (--call-limit SECONDS) ([#275](https://github.com/linux-phone-oco/lab-tools/pull/275))
- *(attended)* ship lpoco-attended with the family and refuse a stray word ([#274](https://github.com/linux-phone-oco/lab-tools/pull/274))
- *(devlab)* kernel try --cmdline boots an installed kernel once with extra options ([#272](https://github.com/linux-phone-oco/lab-tools/pull/272))

## [0.32.0](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-attended-v0.31.1...lpoco-attended-v0.32.0) - 2026-11-19

### Added

- *(manifest)* homes for the attended keys; lpoco-attended reads dev() and proc() ([#270](https://github.com/linux-phone-oco/lab-tools/pull/270))

## [0.31.1](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-attended-v0.31.0...lpoco-attended-v0.31.1) - 2026-11-19

### Added

- *(attended)* lpoco-attended new|run|check for a device repo's procedures ([#268](https://github.com/linux-phone-oco/lab-tools/pull/268))

## [0.31.0](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-attended-v0.30.0...lpoco-attended-v0.31.0) - 2026-11-19

### Added

- *(attended)* boot_once and back_to_known_good read the device's [kernels] ([#267](https://github.com/linux-phone-oco/lab-tools/pull/267))
- *(attended)* physical acts over a Bench, the person by default ([#265](https://github.com/linux-phone-oco/lab-tools/pull/265))

## [0.30.0](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-attended-v0.29.6...lpoco-attended-v0.30.0) - 2026-11-19

### Added

- *(attended)* wait_for_gadget reads the usb_id the device declares; [[host.gadget]] usb_id ([#264](https://github.com/linux-phone-oco/lab-tools/pull/264))
- *(attended)* the log files what the phone said to a passing step ([#262](https://github.com/linux-phone-oco/lab-tools/pull/262))

## [0.29.6](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-attended-v0.29.5...lpoco-attended-v0.29.6) - 2026-11-19

### Added

- *(attended)* procedure() loads the named device's device.toml and hands devlab that file ([#260](https://github.com/linux-phone-oco/lab-tools/pull/260))

## [0.29.5](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-attended-v0.29.4...lpoco-attended-v0.29.5) - 2026-11-19

### Added

- *(attended)* --until FIRST_PROMPT and --part NAME ([#259](https://github.com/linux-phone-oco/lab-tools/pull/259))
- *(health)* suspend cycle --before/--after hooks ([#257](https://github.com/linux-phone-oco/lab-tools/pull/257))

## [0.29.4](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-attended-v0.29.3...lpoco-attended-v0.29.4) - 2026-11-19

### Added

- *(attended)* wait_for_usb is keyed to bring-up step gadget-enumerates ([#255](https://github.com/linux-phone-oco/lab-tools/pull/255))

## [0.29.3](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-attended-v0.29.2...lpoco-attended-v0.29.3) - 2026-11-19

### Added

- *(attended)* library steps boot_once and back_to_known_good, tested on a stand-in ([#253](https://github.com/linux-phone-oco/lab-tools/pull/253))

## [0.29.2](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-attended-v0.29.1...lpoco-attended-v0.29.2) - 2026-11-19

### Added

- *(attended)* library steps read_dmesg and wait_for_usb, tested on a stand-in and a fake bus ([#251](https://github.com/linux-phone-oco/lab-tools/pull/251))

## [0.29.1](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-attended-v0.29.0...lpoco-attended-v0.29.1) - 2026-11-19

### Added

- *(attended)* library steps dmesg_clean, check_probe, wait_for_phone, tested on a stand-in ([#250](https://github.com/linux-phone-oco/lab-tools/pull/250))

### Other

- *(attended)* the example names the release that carries it ([#248](https://github.com/linux-phone-oco/lab-tools/pull/248))

## [0.29.0](https://github.com/linux-phone-oco/lab-tools/compare/lpoco-attended-v0.28.3...lpoco-attended-v0.29.0) - 2026-11-19

### Added

- *(attended)* lpoco-attended, a lane's attended procedure as free functions over one Step type ([#247](https://github.com/linux-phone-oco/lab-tools/pull/247))

## [0.28.3](https://github.com/linux-phone-oco/lab-tools/releases/tag/lpoco-attended-v0.28.3) - 2026-11-19

### Added

- the first slice: procedure, step, check, ask_author, phone, retry and the one Step type, with --dry-run and a log
