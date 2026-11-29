# packaging - how the lpoco family is packaged

`alpine/`: the APKBUILD of lpoco-health and the public key of the signed repository the phones install from;
`conveyor.toml`: the release conveyor's declaration for it.

`neard/`: neard (the NFC daemon, not in Alpine v3.24) with its OpenRC script, a second package of the same signed
repository: its APKBUILD, `neard.initd` and its own `conveyor.toml`; delivered when a `neard-vVERSION` tag (the APKBUILD's
pkgver) is pushed (`.github/workflows/packages.yml`). `osfact/tests/packaged_neard.rs` checks its parts agree.
