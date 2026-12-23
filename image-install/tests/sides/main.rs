//! The two sides of the cut stay apart (data.rs says which): read from `cargo metadata`, so every kind of dependency
//! counts, through as many crates of the workspace as lie between.

mod data;

use data::{KNOWN, NEVER_NEEDS, SIDES};
use std::collections::{BTreeMap, BTreeSet};
use std::process::Command;

/// Each crate of the workspace with the crates it declares a dependency on, of any kind.
type Declared = BTreeMap<String, Vec<String>>;

fn declared() -> Declared {
    let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".into());
    let out = Command::new(cargo)
        .args(["metadata", "--format-version", "1", "--no-deps"])
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .output()
        .expect("cargo metadata runs");
    assert!(
        out.status.success(),
        "cargo metadata failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let said: serde_json::Value = serde_json::from_slice(&out.stdout).expect("JSON");
    let name = |v: &serde_json::Value| v["name"].as_str().expect("a name").to_string();
    said["packages"]
        .as_array()
        .expect("packages")
        .iter()
        .map(|p| {
            let needs = p["dependencies"].as_array().expect("dependencies");
            (name(p), needs.iter().map(name).collect())
        })
        .collect()
}

/// Every crate `from` needs, through the crates of the workspace.
fn tree<'a>(of: &'a Declared, from: &str) -> BTreeSet<&'a str> {
    let mut seen = BTreeSet::new();
    let mut next: Vec<&str> = vec![from];
    while let Some(one) = next.pop() {
        for needed in of.get(one).into_iter().flatten() {
            if seen.insert(needed.as_str()) {
                next.push(needed);
            }
        }
    }
    seen
}

fn crates_of(side: &str) -> &'static [&'static str] {
    SIDES
        .iter()
        .find(|(name, _)| *name == side)
        .unwrap_or_else(|| panic!("no side {side}"))
        .1
}

/// The (crate, crate it needs) pairs that go a forbidden way.
fn crossing(of: &Declared) -> BTreeSet<(&'static str, &'static str)> {
    let mut found = BTreeSet::new();
    for (side, never) in NEVER_NEEDS {
        for from in crates_of(side) {
            let needs = tree(of, from);
            for to in crates_of(never) {
                if needs.contains(to) {
                    found.insert((*from, *to));
                }
            }
        }
    }
    found
}

#[test]
fn no_side_needs_one_it_may_not() {
    let found = crossing(&declared());
    let known: BTreeSet<_> = KNOWN.iter().copied().collect();
    assert_eq!(found, known, "ties across the sides (crate, what it needs)");
}

#[test]
fn every_crate_a_side_lists_is_one_of_the_workspace_and_is_on_one_side() {
    let of = declared();
    let mut seen = BTreeSet::new();
    for (side, crates) in SIDES {
        for name in *crates {
            assert!(
                of.contains_key(*name),
                "{side} lists {name}, which is no crate"
            );
            assert!(seen.insert(*name), "{name} is on two sides");
        }
    }
}

#[test]
fn a_tie_is_found_through_another_crate() {
    let of: Declared = [("osfact", "between"), ("between", "image-install")]
        .into_iter()
        .map(|(from, to)| (from.to_string(), vec![to.to_string()]))
        .collect();
    assert_eq!(crossing(&of), BTreeSet::from([("osfact", "image-install")]));
}
