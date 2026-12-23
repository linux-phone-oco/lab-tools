//! The JSON Schema of install.toml is generated from the types that read it (one source), committed in schema/ and
//! checked byte-equal here; a fixture plan pins it in its `#:schema` header, so an editor completes the keys and marks
//! a misspelled one.

use image_install::schema::Kind;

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
