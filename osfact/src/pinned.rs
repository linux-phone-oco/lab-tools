// SPDX-License-Identifier: MIT OR Apache-2.0
//! The versions a root holds, and a later root pinned to them. The root build writes the version of every installed
//! package into the root (`usr/share/osfact/packages`, one line `package NAME VERSION`, by name), read from the
//! format's own database once the install ran; the pack keeps a copy as OUT/packages. Given back to a later pack
//! (`pack now --pins FILE`), the file is the pins: the root build installs those versions and no other, and stops when
//! the root it made does not hold exactly them. So a proven root packs to the same bytes from the same inputs whatever
//! its repositories gained since - or the pack says which version no repository holds any more.
//!
//! The file is beside the root's composition, not in it: the composition's text is known before the build (`osfact
//! compose` gives it, `osfact verify` compares it), the versions only after the first install.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Where the root says the version of every package it holds.
pub const PACKAGES_PATH: &str = "usr/share/osfact/packages";

/// One package at the exact version a root held, in the distribution's own words.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PackageVersion {
    pub name: String,
    pub version: String,
}

/// The packages file of a root whose database gave VERSIONS.
pub fn text(versions: &BTreeMap<String, String>) -> String {
    versions
        .iter()
        .map(|(name, version)| format!("package {name} {version}\n"))
        .collect()
}

/// The pins a packages file holds, in its order. A line that is not `package NAME VERSION`, or a package named
/// twice, is refused: a pin is never guessed.
pub fn read(text: &str) -> Result<Vec<PackageVersion>, String> {
    let mut pins: Vec<PackageVersion> = Vec::new();
    for line in text.lines() {
        let words: Vec<&str> = line.split_whitespace().collect();
        let ["package", name, version] = words[..] else {
            return Err(format!(
                "not a line of a packages file (package NAME VERSION): {line:?}"
            ));
        };
        if pins.iter().any(|p| p.name == name) {
            return Err(format!("package {name} is pinned twice"));
        }
        pins.push(PackageVersion {
            name: name.to_string(),
            version: version.to_string(),
        });
    }
    Ok(pins)
}

/// Whether a root whose database gave INSTALLED holds exactly PINS; every difference is named.
pub fn held(pins: &[PackageVersion], installed: &BTreeMap<String, String>) -> Result<(), String> {
    let mut differences = Vec::new();
    for pin in pins {
        match installed.get(&pin.name) {
            Some(version) if *version == pin.version => {}
            Some(version) => {
                differences.push(format!("{} {version} (pinned {})", pin.name, pin.version))
            }
            None => differences.push(format!(
                "{} {} is pinned and not in the root",
                pin.name, pin.version
            )),
        }
    }
    for (name, version) in installed {
        if !pins.iter().any(|p| p.name == *name) {
            differences.push(format!("{name} {version} is in the root and not pinned"));
        }
    }
    if differences.is_empty() {
        return Ok(());
    }
    Err(format!(
        "the root does not hold exactly its pins: {}",
        differences.join("; ")
    ))
}
