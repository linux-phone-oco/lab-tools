# packaging - how the lpoco family is packaged

`build-static.sh PACKAGE BINARY OUT_DIR`: a program a phone runs, built static for aarch64 with its sha256, the
package's tests first; the Assets workflow attaches what it writes to the package's release.

`alpine/`: the APKBUILD of lpoco-health and the public key of the signed repository the phones install from;
`conveyor.toml`: the release conveyor's declaration for it.

`neard/`: neard (the NFC daemon, not in Alpine v3.24) with its OpenRC script, a second package of the same signed
repository: its APKBUILD, `neard.initd` and its own `conveyor.toml`; delivered by a manual run of Packages on main with the tag `neard-vVERSION` (the APKBUILD's
pkgver) as its input (`.github/workflows/packages.yml`; a pushed tag cannot deploy: the pages environment takes main only). `osfact/tests/packaged_neard.rs` checks its parts agree.

`console-scale/`: `lpoco-console-scale`, the console-scale program of the lpoco-ffs-acm crate with its OpenRC script, a third package of the same repository (the part `console/readable` names it): its APKBUILD, `lpoco-console-scale.initd` and its own `conveyor.toml`; delivered by Packages after each Release run whose commit carries the tag `lpoco-ffs-acm-vVERSION` (the conveyor sets the APKBUILD's pkgver and checksums from it); a manual run with the tag as its input redoes one. `osfact/tests/console_readable.rs` checks the part and the recipe agree.

`deb/`: the same three packages as .deb for a systemd root (Debian trixie), packed by nfpm - `lpoco-health.nfpm.yaml`, `lpoco-console-scale.nfpm.yaml` and `neard.nfpm.yaml` - beside their apks, each with its systemd unit (`lpoco-health.service` and `.timer`, `lpoco-awake.service` from `health/suite`; `console-scale/lpoco-console-scale.service` and `neard/neard.service`, the twins of their OpenRC scripts, which stay while Alpine is supported). They are local parts that osfact takes through `--built` (decision 2026-12-02-walleye-debian-beside-alpine-first-on-a-measure); no apt repository. The arm64 .debs of lpoco-health and lpoco-console-scale are assets of each lpoco-health release, attached by the Assets workflow (how a lab names them: `health/README.md`). Run from the lab-tools root with `ARCH` (`arm64` for a phone) and `VERSION` in the environment; the binaries are staged in `target/deb-bin` (`lpoco-health`, `console-scale`) and neard's `make install` tree in `target/deb-neard`, since nfpm expands no variable in a path. `osfact/tests/packaged_deb.rs` checks the declarations; with `-- --ignored` it builds neard in trixie, packs all three for amd64 or arm64 (CI's is arm64) and installs each in a clean `debian:trixie` container.
