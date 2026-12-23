//! osfact (os-factory): one installable image of a device and the one command that installs it, made from three
//! inputs - the device's declaration (for a phone its device.toml: kernel, firmware, boot format, install steps),
//! a distro profile (its base, package format and package set) and the proven parts - for any distro and any
//! device, developed from phones first (decision 2026-11-27-osfact-own-rust-in-lab-tools, in the project docs).
//!
//! Built so far: `verify` (a built root checked against its composition, read through `root_tree`), `pack` (the images of one device and one distro, made together or the root or the boot image alone), `image_set` (the files a run made, written down for whatever installs them), `plan` (how those images reach the device, as `install_tables`, the declaration's [install], says), `digest` (the sha256 of a file), `boot` (the boot-format interface and its android-bootimg adapter, with avb and fdt), `install` (an install.toml read, its commands listed, and run: boot from RAM, push the root compressed, enter it; `device` is the real device it runs on), `rootfs` (a distro profile to a rootless root tree and an ext4 image, built twice and compared; `pkgformat` is its interface, `apk` its first adapter, `deb` its second, `distro` the profile). tests/boundary.rs holds the boundary (no lpoco
//! crate in this crate's tree); tests/no_names_in_source.rs holds the seams (no distro or device name in src/); the first-pack test is the ignored one in tests/.
pub mod after_scripts;
pub mod android_bootimg;
pub mod apk;
pub mod avb;
pub mod boot;
pub mod compose;
pub mod composition;
pub mod deb;
pub mod declaration;
pub mod device;
mod digest;
pub mod distro;
pub mod fdt;
pub mod image_set;
pub mod init;
pub mod initsys;
pub mod install;
pub mod install_tables;
pub mod kept;
pub mod layer;
pub mod lease;
pub mod log;
pub mod mechanism;
pub mod namespace;
pub mod netsys;
pub mod nfpm;
pub mod pack;
pub mod package_file;
pub mod part;
pub mod pinned;
pub mod pkgformat;
pub mod plan;
pub mod previous_form;
pub mod ramdisk;
pub mod relations;
pub mod root_links;
pub mod root_tree;
pub mod rootfs;
pub mod schema;
pub mod slot;
pub mod slot_start;
pub mod tree;
pub mod verify;
