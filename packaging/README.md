# packaging - how the lpoco family is packaged

`alpine/`: the APKBUILD of lpoco-health and the public key of the signed repository the phones install from;
`conveyor.toml`: the release conveyor's declaration for it.

`neard/`: neard (the NFC daemon, not in Alpine v3.24) with its OpenRC script, a second package of the same signed
repository: its APKBUILD, `neard.initd` and its own `conveyor.toml`; delivered by a manual run of Packages on main with the tag `neard-vVERSION` (the APKBUILD's
pkgver) as its input (`.github/workflows/packages.yml`; a pushed tag cannot deploy: the pages environment takes main only). `osfact/tests/packaged_neard.rs` checks its parts agree.
