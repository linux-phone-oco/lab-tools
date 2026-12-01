// SPDX-License-Identifier: MIT OR Apache-2.0
//! The JSON Schema of each file osfact reads is generated from the types that read it (one source), committed in
//! schema/ and checked byte-equal here; each fixture pins its schema in the `#:schema` header, so an editor
//! (taplo, even-better-toml) completes the keys and marks a misspelled one. Source of the header: the one
//! device.toml already carries for lpoco-manifest's schema; of the policy (unknown keys refused): the author's
//! requirement, session log 2026-11-28-author-osfact-data-intelligible.

use osfact::schema::Kind;

fn committed(kind: Kind) -> String {
    let file = format!("{}/schema/{}", env!("CARGO_MANIFEST_DIR"), kind.file_name());
    std::fs::read_to_string(&file).unwrap_or_else(|e| panic!("{file} is committed: {e}"))
}

#[test]
fn each_committed_schema_is_the_projection_of_the_types() {
    for kind in Kind::ALL {
        assert_eq!(
            committed(kind),
            osfact::schema::of(kind),
            "regenerate: cargo run -p osfact -- schema --kind {} > osfact/schema/{}",
            kind.name(),
            kind.file_name()
        );
    }
}

#[test]
fn the_declaration_schema_marks_an_unknown_device_or_install_key_an_error() {
    let s: serde_json::Value = serde_json::from_str(&committed(Kind::Declaration)).unwrap();
    for table in ["Identity", "InstallTables", "Root", "WayBackCommand"] {
        let at = &s["definitions"][table]["additionalProperties"];
        assert_eq!(at, &serde_json::Value::Bool(false), "{table}: {s}");
    }
}

#[test]
fn the_distro_and_install_schemas_refuse_an_unknown_key_at_the_top() {
    for (kind, def) in [(Kind::Distro, "Profile"), (Kind::Install, "Plan")] {
        let s: serde_json::Value = serde_json::from_str(&committed(kind)).unwrap();
        let top = if s["additionalProperties"].is_null() {
            &s["definitions"][def]["additionalProperties"]
        } else {
            &s["additionalProperties"]
        };
        assert_eq!(top, &serde_json::Value::Bool(false), "{}", kind.name());
    }
}

#[test]
fn each_fixture_pins_its_schema() {
    let tests = env!("CARGO_MANIFEST_DIR");
    for (file, kind) in [
        (
            "tests/fixtures/google-walleye/device.toml",
            Kind::Declaration,
        ),
        ("distributions/alpine/distribution.toml", Kind::Distro),
        ("distributions/debian/distribution.toml", Kind::Distro),
        ("distributions/fedora/distribution.toml", Kind::Distro),
        ("distributions/archlinux/distribution.toml", Kind::Distro),
        ("tests/fixtures/distros/alpine.toml", Kind::Distro),
        ("tests/fixtures/distros/debian.toml", Kind::Distro),
        ("tests/fixtures/plans/walleye-ram.toml", Kind::Install),
    ] {
        let text = std::fs::read_to_string(format!("{tests}/{file}")).unwrap();
        let pinned = text
            .lines()
            .find_map(|l| l.strip_prefix("#:schema "))
            .unwrap_or_else(|| panic!("{file} has no #:schema line"));
        assert!(pinned.ends_with(&kind.file_name()), "{file} pins {pinned}");
    }
}
