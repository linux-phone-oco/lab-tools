# osfact - os-factory: a device's installable image, for any distro and any device

A Rust crate grown inside lab-tools and kept extractable: it depends on no lpoco crate (lab-tools depends on it,
never the reverse; `tests/boundary.rs`), it has its own version and tag prefix (`osfact-v*`, not yet released),
and its own docs folder (`docs/`). Why it is so, and when it leaves for its own repository: `docs/README.md`.

| folder | what it is |
|---|---|
| `src/` | the crate: `boot` (the boot-format interface; `android_bootimg`, `avb`, `fdt` are its first adapter and its parts), `install` (install.toml read, listed and run: boot from RAM, push the root image compressed with its sha256 checked on the device, enter it by chroot, the declared way back on a failure; a plan that flashes is refused; `device` is the real device it runs on), `pack` (one declaration, one distribution and the parts composed to the root image, the boot image and install.toml, with their sha256 and the install command), `part` (a part: one declared unit of an image), `tree` (the parts found by where they are, in the device's, the distribution's and the commons' `parts/`), `compose` (the pure function of a distribution and parts to one resolved image: lists add, a value set twice is refused naming both, `needs` pulled once), `init` (the tree of a new device or distribution), `rootfs` (a distribution to a rootless root tree and an ext4 image, built twice and compared; `pkgformat` is its interface, `apk` its first adapter, `distro` the distribution file), the `osfact` command (`cli.rs`, argenv) |
| `schema/` | the JSON Schema of each file osfact reads (declaration, distro, install, part), generated from the types (`osfact schema --kind K`), held byte-equal by tests/schema.rs; each file pins it in `#:schema`; `osfact check` checks what the files refer to (`relations`) |
| `distributions/` | osfact's reference distributions, each a tree: `alpine/distribution.toml` is the one Alpine every device is built with - the distribution and nothing else; a file, a service link or a package a part wants in it is refused by `osfact check` and `pack` (`distro::only_the_distro`, `compose`) |
| `tests/` | the boundary, the parts proof (`parts.rs`: walleye's parts and the shared distribution compose to today's profile) and the failing walleye test the first build makes pass |
| `tests/fixtures/` | google-walleye's declaration and its `parts/`, the commons' part, the distribution files the root-build tests read (alpine, debian, alpine-scripts; walleye's profile of today, the one that carries a device's and a lab's values), and `plans/` (install.toml cases, each refused one named so), the tests' inputs |
| `docs/` | osfact's own docs: its shape, boundary and way out, and the design of what it reads |
