//! The JSON Schema of install.toml is generated from the types that read it (one source), committed in schema/ and
//! checked byte-equal here; a fixture plan pins it in its `#:schema` header, so an editor completes the keys and marks
//! a misspelled one.

mod common;

use common::phone::Work;
use common::plan_schema_line;
use image_install::plan::write_plan;
use image_install::schema::Kind;

/// Walleye's declaration as its lab has it, which makes all three of the plans of a boot and of the declared steps.
const DECLARED: &str = include_str!("fixtures/walleye-present/device.toml");

#[test]
fn each_plan_it_writes_names_its_schema_on_the_first_line() {
    let work = Work::new("schema-line");
    let file = work.dir.join("device.toml");
    std::fs::write(&file, DECLARED).unwrap();
    write_plan(
        &work.dir,
        &file,
        DECLARED,
        &work.packed(),
        Some("proven-4-lease"),
        false,
    )
    .expect("the plans are written");
    for name in [
        "install.toml",
        "install-steps.toml",
        "install-steps-left-to-itself.toml",
    ] {
        let text =
            std::fs::read_to_string(work.dir.join(name)).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert_eq!(
            text.lines().next(),
            Some(plan_schema_line().as_str()),
            "{name}"
        );
    }
}

fn committed(kind: Kind) -> String {
    let file = format!("{}/schema/{}", env!("CARGO_MANIFEST_DIR"), kind.file_name());
    std::fs::read_to_string(&file).unwrap_or_else(|e| panic!("{file} is committed: {e}"))
}

#[test]
fn each_committed_schema_is_the_projection_of_the_types() {
    for kind in Kind::ALL {
        assert_eq!(
            committed(kind),
            image_install::schema::of(kind),
            "regenerate: cargo run -p image-install -- schema --kind {} > image-install/schema/{}",
            kind.name(),
            kind.file_name()
        );
    }
}

#[test]
fn the_install_schema_refuses_an_unknown_key_at_the_top() {
    let s: serde_json::Value = serde_json::from_str(&committed(Kind::Install)).unwrap();
    let top = if s["additionalProperties"].is_null() {
        &s["definitions"]["Plan"]["additionalProperties"]
    } else {
        &s["additionalProperties"]
    };
    assert_eq!(top, &serde_json::Value::Bool(false), "{s}");
}

#[test]
fn a_fixture_plan_pins_its_schema() {
    let file = format!(
        "{}/tests/fixtures/plans/walleye-ram.toml",
        env!("CARGO_MANIFEST_DIR")
    );
    let text = std::fs::read_to_string(&file).unwrap();
    let pinned = text
        .lines()
        .find_map(|l| l.strip_prefix("#:schema "))
        .unwrap_or_else(|| panic!("{file} has no #:schema line"));
    assert!(
        pinned.ends_with(&Kind::Install.file_name()),
        "{file} pins {pinned}"
    );
}
