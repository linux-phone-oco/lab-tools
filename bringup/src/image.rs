// SPDX-License-Identifier: MIT OR Apache-2.0
//! Boot images, header v0: the format is osfact's (the boot formats' interface, looked up by the manifest's name); this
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

/// The image the manifest's boot format would write for these parts and its header facts (no second image).
pub fn pack(boot: &Boot, kernel: &[u8], ramdisk: &[u8]) -> Result<Vec<u8>, String> {
    osfact::boot::format(&boot.format)?.pack(&facts(boot), kernel, ramdisk)
}

/// What a boot image must be for the device whose manifest says `boot`; a format osfact has no adapter for is one
/// failed finding.
pub fn check(bytes: &[u8], boot: &Boot) -> Vec<Finding> {
    match osfact::boot::format(&boot.format) {
        Ok(format) => format.check(bytes, &facts(boot)),
        Err(e) => vec![Finding {
            name: "boot format",
            verdict: Verdict::Fail(e),
        }],
    }
}
