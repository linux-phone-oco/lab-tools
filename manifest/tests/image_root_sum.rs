//! `[images.NAME] root_sha256`: the sum of the root image osfact packs for that image, declared beside the boot
//! image's `sha256` (docs backlog manifest-names-an-image-s-root-sum; raised by google-walleye-lab #1938, research
//! step-2-plan-packed: walleye kept it in a lab file because the manifest had no key for it).
//!
//! The sums here are made up by the test (a word of 64 hex digits); none stands for a real root.

use lpoco_manifest::Manifest;

const HEAD: &str = "[device]\ncodename = \"p\"\n[connection]\nuser = \"u\"\naddresses = [\"a\"]\n";

/// An image as a lab declares it (the shape of walleye's `[images.proven-4-lease]`), its boot image's sum the one
/// word and its root's the other.
fn image(root_line: &str) -> String {
    format!(
        "{HEAD}[images.proven-4-lease]\npath = \"images/boot.img\"\nsha256 = \"{}\"\n{root_line}",
        "ab".repeat(32)
    )
}

#[test]
fn an_image_names_the_sum_of_its_root_beside_its_boot_images() {
    let root = "cd".repeat(32);
    let m = Manifest::parse(&image(&format!("root_sha256 = \"{root}\"\n"))).unwrap();
    let image = &m.images.as_ref().unwrap().named["proven-4-lease"];
    assert_eq!(
        image.root_sha256.as_ref().map(|s| s.as_str()),
        Some(root.as_str())
    );
    assert_eq!(
        image.sha256.as_deref(),
        Some("ab".repeat(32).as_str()),
        "the boot image's sum is the other key"
    );
}

#[test]
fn an_image_that_names_no_root_sum_has_none() {
    let m = Manifest::parse(&image("")).unwrap();
    assert_eq!(m.images.unwrap().named["proven-4-lease"].root_sha256, None);
}

#[test]
fn a_root_sum_that_is_not_a_sha256_is_refused_naming_it() {
    for bad in [
        "".to_string(),
        "abc".to_string(),
        "AB".repeat(32),
        "zz".repeat(32),
        "ab".repeat(33),
    ] {
        let e = Manifest::parse(&image(&format!("root_sha256 = \"{bad}\"\n"))).unwrap_err();
        assert!(
            e.contains("64 lowercase hex digits"),
            "the refusal of {bad:?} says what the key holds: {e}"
        );
    }
}

#[test]
fn the_manifest_and_osfacts_declaration_read_the_same_sum() {
    let text = image(&format!("root_sha256 = \"{}\"\n", "cd".repeat(32)));
    let in_manifest = Manifest::parse(&text).unwrap();
    let in_declaration = osfact::declaration::check(&text).unwrap();
    assert_eq!(
        in_declaration
            .root_sha256("proven-4-lease")
            .map(|s| s.as_str()),
        in_manifest.images.as_ref().unwrap().named["proven-4-lease"]
            .root_sha256
            .as_ref()
            .map(|s| s.as_str())
    );
}

#[test]
fn the_committed_schema_has_the_key_in_the_image_table() {
    let schema: serde_json::Value = serde_json::from_str(&lpoco_manifest::schema()).unwrap();
    assert!(
        schema["definitions"]["Image"]["properties"]["root_sha256"].is_object(),
        "the image table's schema lacks root_sha256"
    );
}
