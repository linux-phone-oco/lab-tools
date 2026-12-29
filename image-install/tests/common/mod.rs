//! The helpers more than one test of image-install starts from.
#![allow(dead_code)] // each test crate uses its own few of these

pub mod disk;
pub mod loopback;
pub mod phone;
pub mod vm;
pub mod walleye;
pub mod write;

/// The first line of each plan image-install writes: its schema at the release tag of the image-install that wrote
/// it. The form is ideal-agent's practice schema-from-the-types (raw GitHub at the producer's release tag); this
/// repository tags image-install's releases `image-install-vX.Y.Z` (release-plz.toml).
pub fn plan_schema_line() -> String {
    format!(
        "#:schema https://raw.githubusercontent.com/linux-phone-oco/lab-tools/image-install-v{}/image-install/schema/install.schema.json",
        env!("CARGO_PKG_VERSION")
    )
}
