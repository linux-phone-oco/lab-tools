// SPDX-License-Identifier: MIT OR Apache-2.0
//! Boot images, header v0: the format is osfact's (its android-bootimg adapter, the boot-format interface); this
//! module hands it the header facts of a device's manifest ([boot], read by lpoco-manifest) and keeps the names
//! bring-up's callers use.

use lpoco_manifest::Boot;
pub use osfact::android_bootimg::{pad_to, read, v0_id, Image, MAGIC};
pub use osfact::boot::{Finding, Verdict};

/// The header facts osfact packs and counts by, taken from the manifest's `[boot]`.
fn facts(boot: &Boot) -> Boot {
    Boot {
        // bringup adds the footer itself, and reads the dtb and the waits from the manifest
        dtb: None,
        avb_footer: false,
        back_wait: None,
        ..boot.clone()
    }
}

/// The image mkbootimg would write for these parts and the manifest's header facts (no second image).
pub fn pack(boot: &Boot, kernel: &[u8], ramdisk: &[u8]) -> Result<Vec<u8>, String> {
    osfact::android_bootimg::pack(&facts(boot), kernel, ramdisk)
}

/// What a boot image must be for the device whose manifest says `boot`.
pub fn check(bytes: &[u8], boot: &Boot) -> Vec<Finding> {
    osfact::android_bootimg::check(bytes, &facts(boot))
}
