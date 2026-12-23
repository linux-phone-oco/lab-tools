//! What a reader of an image set refuses: the set is the one thing that crosses from what makes images to what puts
//! them on a device, so it is trusted whole or not at all. That a maker's set is one this reads is osfact's
//! tests/image_set.rs.

use image_set::ImageSet;

const SET: &str = r#"{
  "version": 2,
  "compatible": "vendor-model",
  "arch": "aarch64",
  "made_by": "a maker",
  "may_not_be_passed_on": ["firmware-a"],
  "files": [
    { "name": "boot", "filename": "boot.img", "format": "android-bootimg", "size": 4, "sha256": "SUM" },
    { "name": "rootfs", "filename": "rootfs.img", "format": "ext4", "size": 4, "sha256": "SUM" }
  ]
}"#;

#[test]
fn a_set_that_cannot_be_trusted_whole_is_refused_saying_why() {
    let sound = SET.replace("SUM", &"0".repeat(64));
    let set = ImageSet::read(&sound).expect("the sound one");
    assert_eq!(
        ImageSet::read(&set.text()),
        Ok(set),
        "it reads what it writes"
    );
    for (from, to, why) in [
        // another version is refused as that, whatever else it says
        (
            "\"version\": 2,",
            "\"version\": 3, \"new\": 1,",
            "version 3",
        ),
        ("\"version\": 2,", "\"version\": 1,", "version 1"),
        ("\"version\": 2,", "", "says no version"),
        // a set that does not say which packages may not be passed on is not one
        (
            "\"may_not_be_passed_on\": [\"firmware-a\"],",
            "",
            "missing field `may_not_be_passed_on`",
        ),
        (
            "\"firmware-a\"",
            "\"firmware a\"",
            "may_not_be_passed_on \"firmware a\" is not one word",
        ),
        (
            "\"firmware-a\"",
            "\"firmware-a\", \"firmware-a\"",
            "firmware-a is listed twice",
        ),
        // two devices in one set: neither is the one meant
        (
            "\"compatible\"",
            "\"compatible\": \"another\", \"compatible\"",
            "duplicate field `compatible`",
        ),
        (
            "\"vendor-model\"",
            "\"\"",
            "compatible \"\" is not one word",
        ),
        ("\"ext4\"", "\"\"", "format \"\" is not one word"),
        ("\"arch\"", "\"machine\"", "machine"),
        ("\"boot.img\"", "\"../boot.img\"", "no plain file name"),
        ("\"boot.img\"", "\"-boot.img\"", "no plain file name"),
        ("\"boot.img\"", "\"boot img\"", "no plain file name"),
        (
            "\"boot.img\"",
            "\"rootfs.img\"",
            "rootfs.img is listed twice",
        ),
        (
            "\"name\": \"boot\"",
            "\"name\": \"rootfs\"",
            "rootfs is listed twice",
        ),
        ("\"sha256\": \"00", "\"sha256\": \"zz", "is not a sha256"),
    ] {
        let bad = sound.replacen(from, to, 1);
        assert_ne!(bad, sound, "`{from}` moved");
        let refusal = ImageSet::read(&bad).expect_err(to);
        assert!(refusal.contains(why), "{to}: {refusal}");
    }
    let start = sound.find("\"files\"").expect("files");
    let none = format!("{}\"files\": []}}", &sound[..start]);
    let refusal = ImageSet::read(&none).expect_err("no file");
    assert!(refusal.contains("lists no file"), "{refusal}");
}
