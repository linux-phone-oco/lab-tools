//! image-install: a device's image files put on the device, from the two things it reads - the image set the files
//! came with (`image-set.json`, the crate `image-set`) and the `[install]` of the device's declaration (device.toml) -
//! and the way back run when a step fails. What made the images is not asked and not named (decision
//! 2026-12-23-osfact-makes-images-image-install-installs-them, in the project docs): tests/sides holds that no crate
//! of osfact's side is in this one's tree, and tests/boundary.rs that no lpoco crate is.
//!
//! `plan` makes install.toml and the plans of the declared steps from a set and a declaration (`install_tables`), and
//! each names that `declaration`, so it is run only while the declaration reads as it did;
//! `install` reads such a plan, lists its commands and runs it (boot from RAM, push the root compressed, enter it;
//! or write to the slot the device is not on, `slot` and `slot_start`; or, on a device without slots, to one
//! partition of a declared partlabel a run, `partition_write`, `partition_run` and `partlabel`), keeping the boot's
//! `lease` and writing the run's `log`; `device` is the real device it runs on.
//! `probe` runs the script a slot write runs on the device against files of its own, never a partition.
//! Where the declaration asks for it, a plan holds the device's battery floor at its bootloader (`battery`).
pub mod battery;
pub mod declaration;
pub mod device;
pub mod install;
pub mod install_tables;
pub mod lease;
pub mod log;
pub mod partition_run;
pub mod partition_write;
pub mod partlabel;
pub mod plan;
pub mod previous_form;
pub mod probe;
pub mod schema;
pub mod slot;
pub mod slot_start;
