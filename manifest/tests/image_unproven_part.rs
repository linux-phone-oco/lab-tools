// SPDX-License-Identifier: MIT OR Apache-2.0
//! `[images.NAME] unproven_part`: the one root part an image brings up is a declared key of the image (docs item
//! device-manifest-takes-an-image-s-brought-up-part; docs decision 2026-12-01-bringup-on-the-composed-base, point 1).

use lpoco_manifest::Manifest;

const HEAD: &str = "[device]\ncodename = \"p\"\n[connection]\nuser = \"u\"\naddresses = [\"a\"]\n";

/// walleye's image as its lab declares it (google-walleye-lab device.toml at 7ad148af, `[images.proven-4]`), with
/// the part its tests/host/proven-images.toml named aside (`[proven-4] unproven_part = "ufs"`) as the image's key.
const PROVEN_4: &str = "[images.proven-4]
path = \"images-proven-4/boot-proven-4.img\"
kernel_tag = \"int/walleye/proven/v7.3/4\"
sha256 = \"bfc323a947174364bd8830cfa2e7680ce8d061a235b6f8f1c493b3121bfc33b2\"
self_reboot_window = 180
boot_wait = 10
";

#[test]
fn an_image_names_the_part_it_brings_up() {
    let m = Manifest::parse(&format!("{HEAD}{PROVEN_4}unproven_part = \"ufs\"\n")).unwrap();
    let image = &m.images.as_ref().unwrap().named["proven-4"];
    assert_eq!(
        image.unproven_part.as_ref().map(|p| p.as_str()),
        Some("ufs")
    );
}

#[test]
fn an_image_that_brings_nothing_up_names_no_part() {
    let m = Manifest::parse(&format!("{HEAD}{PROVEN_4}")).unwrap();
    assert_eq!(m.images.unwrap().named["proven-4"].unproven_part, None);
}

#[test]
fn a_part_named_as_a_commons_folder_holds_it_is_read() {
    let m = Manifest::parse(&format!(
        "{HEAD}{PROVEN_4}unproven_part = \"qcom/modem-userland\"\n"
    ))
    .unwrap();
    assert_eq!(
        m.images.unwrap().named["proven-4"]
            .unproven_part
            .as_ref()
            .map(|p| p.as_str()),
        Some("qcom/modem-userland")
    );
}

#[test]
fn a_word_that_is_not_a_part_name_is_refused_naming_it() {
    for bad in ["", "UFS", "parts/ufs.toml", "ufs modem", "/ufs", "ufs/"] {
        let e =
            Manifest::parse(&format!("{HEAD}{PROVEN_4}unproven_part = \"{bad}\"\n")).unwrap_err();
        assert!(
            e.contains("part name"),
            "the refusal of {bad:?} says what the key holds: {e}"
        );
    }
}

#[test]
fn an_unknown_key_of_an_image_is_still_refused() {
    let e = Manifest::parse(&format!("{HEAD}{PROVEN_4}unproven_parts = \"ufs\"\n")).unwrap_err();
    assert!(
        e.contains("unproven_parts"),
        "the refusal names the key: {e}"
    );
    let e = Manifest::parse(&format!(
        "{HEAD}{PROVEN_4}plan = \"research/install-step-1.toml\"\n"
    ))
    .unwrap_err();
    assert!(e.contains("plan"), "the refusal names the key: {e}");
}

#[test]
fn the_key_is_an_image_s_alone() {
    // under [images] a key is an image's name, and an image is a table: the word is refused as one
    assert!(
        Manifest::parse(&format!("{HEAD}[images]\nunproven_part = \"ufs\"\n")).is_err(),
        "not a key of [images]"
    );
    assert!(
        Manifest::parse(&format!("{HEAD}[flash]\nunproven_part = \"ufs\"\n")).is_err(),
        "not a key of another table"
    );
}

#[test]
fn the_schema_declares_the_key() {
    let schema: serde_json::Value = serde_json::from_str(&lpoco_manifest::schema()).unwrap();
    let key = &schema["definitions"]["Image"]["properties"]["unproven_part"];
    assert_eq!(
        key["anyOf"],
        serde_json::json!([{"$ref": "#/definitions/PartName"}, {"type": "null"}]),
        "the key is osfact's part name, or absent: {key}"
    );
    assert_eq!(schema["definitions"]["PartName"]["type"], "string");
}
