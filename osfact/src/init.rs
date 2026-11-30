// SPDX-License-Identifier: MIT OR Apache-2.0
//! `osfact init`: writes the known tree of a new device or distribution (design.md section 6), each file with its
//! `#:schema` line and a `for` to fill. It writes what is not there and refuses a file that is: nothing is replaced.

use std::fs;
use std::path::Path;

const RAW: &str = "https://raw.githubusercontent.com/linux-phone-oco/lab-tools/main/osfact/schema";

/// What a new tree holds: the files, each by its path in the tree and its text.
pub fn tree(kind: Kind, name: &str) -> Vec<(&'static str, String)> {
    let core = format!(
        "#:schema {RAW}/part.schema.json\nfor = \"TODO: what every image of {name} needs beyond [boot]: the base kernel config\"\n\n[kernel]\nconfig = []\n"
    );
    match kind {
        Kind::Device => vec![
            (
                "device.toml",
                format!(
                    "#:schema {RAW}/declaration.schema.json\n# {name}: how it boots ([boot]) and how an image gets onto it ([install]); its parts are in parts/.\n[device]\ncodename = \"{name}\"\n# arch = \"aarch64\"   # TODO: the machine kind of its packages\n"
                ),
            ),
            ("parts/core.toml", core),
        ],
        Kind::Distribution => vec![
            (
                "distribution.toml",
                format!(
                    "#:schema {RAW}/distro.schema.json\n# {name}: how its own OS does things; its parts are in parts/.\n[distro]\nname = \"{name}\"\nformat = \"\"       # TODO: the package format osfact has an adapter for (apk)\nrelease = \"\"      # TODO\nmirror = \"\"       # TODO\nrepositories = []\ninit = \"\"         # TODO: openrc\npackages = []     # its base set\n"
                ),
            ),
        ],
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Device,
    Distribution,
}

/// Writes the tree of `name` under `out`; every refusal is found before any file is written.
pub fn write(kind: Kind, name: &str, out: &Path) -> Result<Vec<String>, String> {
    if name.is_empty() || name.contains(['/', '"', '\\']) || name.chars().any(char::is_control) {
        return Err(format!(
            "'{name}' is not a name for a tree (no /, quote or line break)"
        ));
    }
    let files = tree(kind, name);
    let there: Vec<String> = files
        .iter()
        .map(|(rel, _)| out.join(rel))
        .filter(|p| p.exists())
        .map(|p| p.display().to_string())
        .collect();
    if !there.is_empty() {
        return Err(format!(
            "init writes no file over another: {} exists",
            there.join(", ")
        ));
    }
    let mut written = Vec::new();
    for (rel, text) in files {
        let at = out.join(rel);
        if let Some(dir) = at.parent() {
            fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        }
        fs::write(&at, text).map_err(|e| format!("{}: {e}", at.display()))?;
        written.push(at.display().to_string());
    }
    fs::create_dir_all(out.join("parts")).map_err(|e| format!("{}/parts: {e}", out.display()))?;
    Ok(written)
}
