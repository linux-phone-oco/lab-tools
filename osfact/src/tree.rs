// SPDX-License-Identifier: MIT OR Apache-2.0
//! The known tree: parts are found by where they are (design.md section 6). A part's name is its path under a `parts/`
//! folder; the device's folder is looked in first, then the distribution's, then the commons'. A name found in two of
//! them is refused naming both files, so a device never shadows the commons silently.

use crate::part::{self, Part, PartName};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

/// The three folders a part is looked up in, each the folder that holds a `parts/` (the device's own, the
/// distribution's, the commons').
#[derive(Debug, Clone, Default)]
pub struct Roots {
    pub device: Option<PathBuf>,
    pub distro: Option<PathBuf>,
    pub commons: Option<PathBuf>,
}

/// A part read, with where it came from.
#[derive(Debug, Clone)]
pub struct Loaded {
    /// `device`, `distribution` or `commons`.
    pub origin: &'static str,
    pub file: String,
    pub name: PartName,
    pub part: Part,
}

impl Loaded {
    /// A part from its text, as the tree reads it. `origin` is one of the three words.
    pub fn from_text(origin: &str, file: &str, name: &str, text: &str) -> Result<Loaded, String> {
        let origin = match origin {
            "device" => "device",
            "distribution" => "distribution",
            "commons" => "commons",
            other => return Err(format!("no part origin '{other}'")),
        };
        let name = PartName::new(name).map_err(|e| format!("{file}: {e}"))?;
        let part = part::read(text).map_err(|e| format!("{file}: {e}"))?;
        Ok(Loaded {
            origin,
            file: file.to_string(),
            name,
            part,
        })
    }
}

/// Every part of the given folders, or every refusal found: a file that is not a part, a file that does not read, a
/// name found twice.
pub fn load(roots: &Roots) -> Result<Vec<Loaded>, Vec<String>> {
    let mut found: BTreeMap<PartName, Loaded> = BTreeMap::new();
    let mut seen: Vec<PathBuf> = Vec::new();
    let mut refused = Vec::new();
    for (origin, root) in [
        ("device", &roots.device),
        ("distribution", &roots.distro),
        ("commons", &roots.commons),
    ] {
        let Some(root) = root else { continue };
        let same = fs::canonicalize(root).unwrap_or_else(|_| root.clone());
        if seen.contains(&same) {
            continue;
        }
        seen.push(same);
        let parts = root.join("parts");
        for (name, file) in files(&parts, &parts, &mut refused) {
            let shown = file.display().to_string();
            let text = match fs::read_to_string(&file) {
                Ok(t) => t,
                Err(e) => {
                    refused.push(format!("{shown}: {e}"));
                    continue;
                }
            };
            match Loaded::from_text(origin, &shown, &name, &text) {
                Err(e) => refused.push(e),
                Ok(l) => {
                    if let Some(other) = found.get(&l.name) {
                        refused.push(format!(
                            "part {} is in two trees: {} and {} (a device never shadows the commons silently)",
                            l.name.as_str(),
                            other.file,
                            l.file
                        ));
                    } else {
                        found.insert(l.name.clone(), l);
                    }
                }
            }
        }
    }
    if refused.is_empty() {
        Ok(found.into_values().collect())
    } else {
        Err(refused)
    }
}

/// The part files under `dir` with their names; a folder's `README.md` is its map and is passed over, anything else is
/// a refusal. A missing folder holds no parts.
fn files(parts: &Path, dir: &Path, refused: &mut Vec<String>) -> Vec<(String, PathBuf)> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut paths: Vec<PathBuf> = entries.filter_map(|e| e.ok().map(|e| e.path())).collect();
    paths.sort();
    let mut out = Vec::new();
    for path in paths {
        if path.is_dir() {
            out.extend(files(parts, &path, refused));
        } else if path.file_name().is_some_and(|n| n == "README.md") {
            continue;
        } else if path.extension().is_some_and(|x| x == "toml") {
            let rel = path.strip_prefix(parts).unwrap_or(&path).with_extension("");
            out.push((rel.to_string_lossy().into_owned(), path));
        } else {
            refused.push(format!(
                "{}: a file in parts/ is a part (NAME.toml) and nothing else, but a folder's README.md (its map)",
                path.display()
            ));
        }
    }
    out
}
