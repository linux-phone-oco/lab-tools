# packaging - how the lpoco family is packaged

`alpine/`: the APKBUILD of lpoco-health and the public key of the signed repository the phones install from;
`conveyor.toml`: the release conveyor's declaration for it.

`neard/`: neard (the NFC daemon, not in Alpine v3.24) with its OpenRC script, a second package of the same signed
repository: its APKBUILD, `neard.initd` and its own `conveyor.toml`; delivered by a manual run of Packages on main with the tag `neard-vVERSION` (the APKBUILD's
pkgver) as its input (`.github/workflows/packages.yml`; a pushed tag cannot deploy: the pages environment takes main only). `osfact/tests/packaged_neard.rs` checks its parts agree.

`console-scale/`: `lpoco-console-scale`, the console-scale program of the lpoco-ffs-acm crate with its OpenRC script, a third package of the same repository (the part `console/readable` names it): its APKBUILD, `lpoco-console-scale.initd` and its own `conveyor.toml`; delivered by a manual run of Packages on main with the tag `lpoco-ffs-acm-vVERSION` (the APKBUILD's pkgver) as its input. The package lags main: every family release tags lpoco-ffs-acm, the apk follows only a manual run. `osfact/tests/console_readable.rs` checks the part and the recipe agree.
