// SPDX-License-Identifier: MIT OR Apache-2.0
//! Which file holds a Terminus font of the chosen height on this distribution. The rule chooses `ter-v24n`, Alpine's
//! font-terminus name (kbd's own, which setfont looks up in its font path). Debian's console-setup-linux ships the same
//! fonts as `Uni3-Terminus24x12.psf.gz` (the width follows the height, except 16: `Uni3-Terminus16`), so the font is found
//! by its height in the font directory; a directory with neither family leaves the name for setfont to look up.

use std::path::Path;

/// The font argument for setfont: the name as it is when the directory holds it (or holds no Terminus), else the path of
/// the directory's Uni3-Terminus font of that height (the plain one, never the Bold).
pub fn resolve(dir: &Path, name: &str) -> String {
    let Some(height) = name
        .strip_prefix("ter-v")
        .and_then(|h| h.strip_suffix('n'))
        .filter(|h| h.parse::<u32>().is_ok())
    else {
        return name.to_string();
    };
    let Ok(entries) = std::fs::read_dir(dir) else {
        return name.to_string();
    };
    let files: Vec<String> = entries
        .filter_map(|e| e.ok()?.file_name().into_string().ok())
        .collect();
    if files.iter().any(|f| f.starts_with(&format!("{name}."))) {
        return name.to_string();
    }
    let family = format!("Uni3-Terminus{height}");
    let mut found: Vec<&String> = files
        .iter()
        .filter(|f| {
            f.strip_prefix(&family)
                .is_some_and(|rest| rest.starts_with('.') || rest.starts_with('x'))
        })
        .collect();
    found.sort();
    match found.first() {
        Some(f) => dir.join(f).display().to_string(),
        None => name.to_string(),
    }
}
