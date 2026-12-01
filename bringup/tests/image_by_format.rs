// SPDX-License-Identifier: MIT OR Apache-2.0
//! osfact-boot-and-pack: bringup's `image::pack` and `image::check` go through osfact's `BootFormat` trait, by the
//! format a manifest's `[boot]` names (osfact::boot::format), not by a direct call of the android-bootimg adapter.
//! The refusal of an unknown format is a seam of the library (the CLI's `boot::read` refuses it first).
//! Source of the expected words: osfact/src/boot.rs `format()`, which refuses a name it has no adapter for.

use lpoco_bringup::image::{self, Verdict};
use osfact::boot::Boot;

/// A plain `[boot]` table; `format` is the line naming the format, empty for the default.
fn boot(format_line: &str) -> Boot {
    let text = format!(
        "[boot]\n{format_line}\nbase = 0\nkernel_offset = 32768\nramdisk_offset = 16777216\n\
         tags_offset = 256\npagesize = 4096\ncmdline = \"console=ttyMSM0\"\n"
    );
    Boot::from_declaration(&text).expect("a [boot] table")
}

#[test]
fn pack_refuses_a_format_osfact_has_no_adapter_for() {
    let e = image::pack(&boot("format = \"no-such-format\""), b"kernel", b"ramdisk").unwrap_err();
    assert!(
        e.contains("no-such-format") && e.contains("is not one osfact has"),
        "{e}"
    );
}

#[test]
fn check_says_a_format_osfact_has_no_adapter_for_as_one_failed_finding() {
    let found = image::check(b"anything", &boot("format = \"no-such-format\""));
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].name, "boot format");
    assert!(matches!(&found[0].verdict, Verdict::Fail(m) if m.contains("no-such-format")));
}

#[test]
fn the_default_format_and_the_named_android_one_write_the_same_image() {
    let named = image::pack(&boot("format = \"android-bootimg\""), b"kernel", b"ramdisk").unwrap();
    let default = image::pack(&boot(""), b"kernel", b"ramdisk").unwrap();
    assert_eq!(named, default);
    assert_eq!(&named[..8], image::MAGIC);
}

#[test]
fn an_image_packed_by_the_named_format_checks_clean_through_it() {
    let b = boot("format = \"android-bootimg\"");
    let img = image::pack(&b, b"kernel", b"ramdisk").unwrap();
    let found = image::check(&img, &b);
    let failed: Vec<String> = found
        .iter()
        // the stand-in kernel carries no device tree: that one finding is expected, every other must hold
        .filter(|f| f.name != "appended dtb" && matches!(f.verdict, Verdict::Fail(_)))
        .map(|f| f.line())
        .collect();
    assert!(failed.is_empty(), "{failed:?}");
}
