//! lpoco-bringup (library): the host side of bringing a phone up. It makes files on the host; devlab puts
//! them on the phone.
//!
//! A device repository can use these parts from a rust-script step (see `examples/step.rs`):
//!
//! - [`boot::read`], [`boot::Boot`]: the `[boot]` table of a device manifest, read and checked;
//! - [`image::pack`]: kernel and ramdisk to the image of the manifest's boot format, looked up in osfact;
//! - [`image::read`], [`image::check`]: an image read back, and counted against the manifest;
//! - [`pin::check`]: stop when the manifest pins another family version;
//! - [`hooks::run`]: call a manifest-named step executable.

pub use osfact::{avb, fdt};
pub mod bisect;
pub mod boot;
pub mod dt_check;
pub mod ensure;
mod handover;
pub mod hooks;
pub mod image;
pub mod init;
pub mod initramfs;
pub mod kernel;
mod petter;
pub mod pin;
pub mod propose;
pub mod reference;
mod root;
mod start;
pub mod swap;
