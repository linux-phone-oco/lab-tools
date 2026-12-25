//! osfact (os-factory): the images of a device, made from three inputs - the device's declaration (for a phone its
//! device.toml: kernel, firmware, boot format), a distro profile (its base, package format and package set) and the
//! proven parts - for any distro and any device, developed from phones first (decision
//! 2026-11-27-osfact-own-rust-in-lab-tools, in the project docs). A run writes the image set (the crate `image-set`);
//! putting those files on the device is `image-install`'s (decision
//! 2026-12-23-osfact-makes-images-image-install-installs-them), which osfact never needs (image-install/tests/sides).
//!
//! Built so far: `verify` (a built root checked against its composition, read through `root_tree`), `pack` (the images of one device and one distro, made together or the root or the boot image alone), `boot` (the boot-format interface and its android-bootimg adapter, with avb and fdt), `rootfs` (a distro profile to a rootless root tree and an ext4 image, built twice and compared; `pkgformat` is its interface, `apk` its first adapter, `deb` its second, `distro` the profile). tests/boundary.rs holds the boundary (no lpoco
//! crate in this crate's tree); tests/no_names_in_source.rs holds the seams (no distro or device name in src/); the first-pack test is the ignored one in tests/.
pub mod after_scripts;
pub mod android_bootimg;
pub mod apk;
pub mod avb;
pub mod boot;
pub mod brought_up;
pub mod clock_floor;
pub mod compose;
pub mod composition;
pub mod deb;
pub mod declaration;
pub mod distro;
pub mod fdt;
pub mod init;
pub mod initsys;
pub mod kept;
pub mod layer;
pub mod mechanism;
pub mod mounts;
pub mod namespace;
pub mod netsys;
pub mod nfpm;
pub mod pack;
pub mod pack_folder;
pub mod package_file;
pub mod part;
pub mod pinned;
pub mod pkgformat;
pub mod ramdisk;
pub mod relations;
pub mod root_links;
pub mod root_tree;
pub mod rootfs;
pub mod schema;
pub mod tree;
pub mod verify;
