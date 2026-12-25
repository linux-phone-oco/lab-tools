//! `lpoco_manifest::android_bootimg` is osfact's boot image format, handed on so that a reader of device.toml packs
//! and reads an image of its `[boot]` with one pin (item attended-reexports-the-manifest; walleye's procedures
//! use `pack` and `read`).

use lpoco_manifest::{android_bootimg, Manifest};

/// A device that declares what a header needs and no more (as tests/to_bootloader.rs does).
const DEVICE: &str = "[device]\ncodename = \"p\"\n[boot]\nkernel_offset = 0x8000\nramdisk_offset = 0x1000000\ntags_offset = 0x100\npagesize = 4096\ncmdline = \"x\"\n";

/// `pack` as osfact declares it, over osfact's `Boot`.
type Pack = fn(&osfact::boot::Boot, &[u8], &[u8]) -> Result<Vec<u8>, String>;

#[test]
fn a_boot_image_of_the_declared_header_is_packed_and_read_by_osfacts_own_functions() {
    let boot = Manifest::parse(DEVICE).unwrap().boot.unwrap();
    // osfact's own types, not ones that look like them: these lines do not compile otherwise
    let pack: Pack = android_bootimg::pack;
    let image = pack(&boot, b"stand-in kernel", b"stand-in ramdisk").unwrap();
    let back: osfact::android_bootimg::Image = android_bootimg::read(&image).unwrap();
    assert_eq!(back.kernel, b"stand-in kernel");
    assert_eq!(back.ramdisk, b"stand-in ramdisk");
    assert_eq!(
        image,
        osfact::android_bootimg::pack(&boot, b"stand-in kernel", b"stand-in ramdisk").unwrap()
    );
}
