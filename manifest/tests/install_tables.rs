//! What osfact and image-install own in a device.toml - [device] arch and serial_env, the [install] tables -
//! lpoco-manifest's reader keeps unread (decision 2026-11-28-osfact-s-tables-in-device-toml-are-read-and): their owner
//! alone reads and checks them (`osfact::declaration::check`, and `image_install::install_tables::check` for
//! [install], both called by `lpoco-lab manifest check`), so a key added after this release needs no manifest release.
//! The generated schema still embeds their types.

use lpoco_manifest::{schema, Manifest};

const FIXTURE: &str = include_str!("fixtures/install-tables.toml");

/// A key that osfact adds after this release: no type of lpoco-manifest has ever seen it.
fn with_future_keys() -> String {
    FIXTURE
        .replace(
            "arch = \"aarch64\"",
            "arch = \"aarch64\"\nserial_env = \"WALLEYE_SERIAL\"\nfuture_device_key = 1",
        )
        .replace(
            "size_mib = 400",
            "size_mib = 400\nfuture_root_key = \"x\"\n[install.future_table]\nk = 1",
        )
}

#[test]
fn a_key_osfact_adds_later_is_read_without_error() {
    let m = Manifest::parse(&with_future_keys()).unwrap();
    assert_eq!(m.device.unwrap().codename, "google-walleye");
    assert!(m.install.is_some(), "the install tables are kept, unread");
}

#[test]
fn a_misspelled_osfact_key_is_not_this_readers_to_refuse() {
    // osfact refuses these (osfact/tests/declaration_check.rs, devlab/tests/manifest_check.rs); here they pass
    for (from, to) in [
        ("shell_port", "shell_prot"),
        ("binds", "bindz"),
        ("aarch64", "arm65"),
    ] {
        Manifest::parse(&FIXTURE.replace(from, to))
            .unwrap_or_else(|e| panic!("{to} is refused by the manifest reader: {e}"));
    }
}

#[test]
fn the_generated_schema_still_names_osfacts_keys() {
    let s = schema();
    for word in [
        "\"arch\"",
        "\"serial_env\"",
        "\"install\"",
        "\"way_back\"",
        "\"back_on\"",
        "\"shell_port\"",
        "\"size_mib\"",
        "\"check_wait\"",
        "\"binds\"",
        "\"aarch64\"",
    ] {
        assert!(s.contains(word), "the schema lacks {word}");
    }
}

/// A phone without slots names its boot and its root by their partlabels, in the same tables a slot phone uses: the
/// manifest reader keeps them, and image-install, which owns them, reads them (item
/// partition-root-on-a-one-slot-phone). surya's own declaration, as image-install's tests hold it, with the tables
/// surya would add.
#[test]
fn a_phone_without_slots_is_read_with_its_boot_and_root_named_by_label() {
    const SURYA: &str =
        include_str!("../../image-install/tests/fixtures/surya-present/device.toml");
    let text = format!(
        r#"{SURYA}
[install.partition_write]
allow = ["boot", "userdata"]
port = 9001
send_wait = 300
stall_wait = 60
wait = 300
way_back_files = [
    {{ file = "/lab/way-back/boot.img", sha256 = "{sum}", partlabel = "boot" }},
    {{ file = "/lab/way-back/old.img", sha256 = "{sum}", partlabel = "userdata" }},
]
writer = {{ file = "/lab/writer.img", sha256 = "{sum}", lease = "surya-root" }}

[[install.partition_write.partition]]
write = "boot"
partlabel = "boot"
size = 134217728

[[install.partition_write.partition]]
write = "rootfs"
partlabel = "userdata"
size = 112556126208
ext4_label = "debian"

[install.partition_root]
partition = "userdata"
path = "/mm"
overlay_size_mib = 256
command = "/sbin/init"
check = "test -e /sbin/init"
"#,
        sum = "0".repeat(64)
    );
    Manifest::parse(&text).expect("the manifest reader keeps the tables");
    let read = image_install::install_tables::check(&text).expect("image-install reads them");
    let install = read.install.expect("[install]");
    let root = install.partition_root.expect("the root");
    assert_eq!(root.partition.said(), "userdata");
    let labels: Vec<String> = install
        .partition_write
        .expect("the writes")
        .partition
        .iter()
        .map(|p| p.partlabel().to_string())
        .collect();
    assert_eq!(labels, ["boot", "userdata"]);
}

/// An editor marks a misspelled key of [install] from this schema: no other committed schema describes the table.
#[test]
fn the_generated_schema_refuses_an_unknown_key_of_the_install_tables() {
    let s: serde_json::Value = serde_json::from_str(&schema()).expect("JSON");
    for table in ["InstallTables", "Root", "WayBackCommand"] {
        let at = &s["definitions"][table]["additionalProperties"];
        assert_eq!(at, &serde_json::Value::Bool(false), "{table}");
    }
}

/// `[install] target_slot` by every way a declaration is read through this crate: `Manifest::parse`, which every
/// lpoco program reads it with (lpoco-lab's commands, bring-up, the attended runs, layer, host), image-install's own
/// check of the table, and the schema an editor holds it to.
#[test]
fn a_named_target_slot_is_read() {
    let text = format!("{FIXTURE}\n[install]\ntarget_slot = \"a\"\n");
    Manifest::parse(&text).expect("the manifest reader keeps the table");
    image_install::install_tables::check(&text).expect("image-install reads the key");
    let s: serde_json::Value = serde_json::from_str(&schema()).expect("JSON");
    assert!(s["definitions"]["InstallTables"]["properties"]["target_slot"].is_object());
}

/// The keys of [device] that osfact reads (its fixture osfact/tests/fixtures/google-walleye/device.toml): the
/// manifest reader accepts each, whatever osfact's types are.
#[test]
fn every_device_key_osfact_pack_reads_is_accepted() {
    const OSFACT_FIXTURE: &str =
        include_str!("../../osfact/tests/fixtures/google-walleye/device.toml");
    let device: toml::Table = toml::from_str(OSFACT_FIXTURE).unwrap();
    let keys: Vec<&String> = device["device"].as_table().unwrap().keys().collect();
    assert!(
        keys.iter().any(|k| *k == "serial_env"),
        "the fixture names serial_env: {keys:?}"
    );
    for key in keys.into_iter().filter(|k| *k != "codename") {
        let text = format!(
            "[device]\ncodename = \"google-walleye\"\n{key} = {}\n\n[connection]\nuser = \"u\"\naddresses = [\"a\"]\n",
            device["device"][key.as_str()]
        );
        Manifest::parse(&text).unwrap_or_else(|e| panic!("[device] {key} is refused: {e}"));
    }
}

/// image-install reads [device] with a type of its own, so that it depends on nothing that makes images: this holds
/// that type to osfact's keys, so a key added to osfact's [device] is not refused by image-install in a lab's file.
#[test]
fn image_install_reads_the_same_device_keys_as_osfact() {
    fn keys(schema: schemars::Schema) -> Vec<String> {
        let mut keys: Vec<String> = schema.as_value()["properties"]
            .as_object()
            .expect("a table has properties")
            .keys()
            .cloned()
            .collect();
        keys.sort();
        keys
    }
    assert_eq!(
        keys(schemars::schema_for!(
            image_install::install_tables::Identity
        )),
        keys(schemars::schema_for!(osfact::declaration::Identity)),
    );
}

#[test]
fn the_boot_and_layer_tables_are_osfacts_types_re_exported() {
    use std::any::TypeId;
    assert_eq!(
        TypeId::of::<lpoco_manifest::Boot>(),
        TypeId::of::<osfact::boot::Boot>()
    );
    assert_eq!(
        TypeId::of::<lpoco_manifest::Layer>(),
        TypeId::of::<osfact::layer::Layer>()
    );
}

#[test]
fn a_layer_names_table_of_a_format_the_lab_does_not_pack_is_refused() {
    let t = "[device]\ncodename = \"x\"\n[layer]\nname = \"x\"\nneeds = [\"qrtr\"]\n[layer.names.debb]\nqrtr = \"qrtr-tools\"\n";
    let e = Manifest::parse(t).unwrap_err();
    assert!(e.contains("names.debb"), "{e}");
}

#[test]
fn a_manifest_without_boot_is_refused_in_words_and_a_boot_key_not_declared_is_refused() {
    assert_eq!(
        lpoco_manifest::boot_of("[device]\ncodename=\"x\"\n").unwrap_err(),
        "manifest has no [boot] table"
    );
    assert!(lpoco_manifest::boot_of("[boot]\nbogus = 1\n").is_err());
}
