// SPDX-License-Identifier: MIT OR Apache-2.0
//! What a root made without running the packages' install scripts still needs: the links such a script would make
//! (the root is built on one machine kind for another, so no script of it can run). The profile names each list a
//! package ships (`[[link_list]]`: the list's path in the root and the target every listed path links to) and the
//! paths the root must have (`required_paths`), and the links that switch a service on (`[[enable]]`, shape in tests/services.rs); this module only reads, links and checks. Source of the first
//! list's shape and target: tests/root_links.rs (its header).

use serde::{Deserialize, Serialize};
use std::fs;
use std::os::unix::fs::symlink;
use std::path::{Component, Path, PathBuf};

/// One list of paths a package ships, each becoming a link to `target`.
#[derive(Deserialize, Serialize, Debug, Clone, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct LinkList {
    /// The list's path in the root, relative to it; one path per line, relative to the root.
    pub list: String,
    /// What every listed path links to, an absolute path in the root.
    pub target: String,
}

/// Links every path of the list to the target, leaving a path that already exists; returns how many it made.
pub fn apply(tree: &Path, spec: &LinkList) -> Result<usize, String> {
    let list = inside(tree, &spec.list)?;
    let text = fs::read_to_string(&list)
        .map_err(|e| format!("the link list {} of the root: {e}", spec.list))?;
    let mut made = 0;
    for rel in text.lines().map(str::trim).filter(|l| !l.is_empty()) {
        let at = inside(tree, rel)?;
        if fs::symlink_metadata(&at).is_ok() {
            continue;
        }
        if let Some(parent) = at.parent() {
            fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
        }
        symlink(&spec.target, &at).map_err(|e| format!("{}: {e}", at.display()))?;
        made += 1;
    }
    Ok(made)
}

/// Every required path exists in the root (a link counts, whatever it points to); the first one missing is named.
pub fn require(tree: &Path, paths: &[String]) -> Result<(), String> {
    for rel in paths {
        if fs::symlink_metadata(inside(tree, rel)?).is_err() {
            return Err(format!(
                "the root lacks /{}: the profile requires it",
                rel.trim_start_matches('/')
            ));
        }
    }
    Ok(())
}

/// A path in the root: plain names only, relative - the one rule `inside`, `check_file_paths` and compose apply.
pub fn plain(rel: &str) -> bool {
    let mut parts = Path::new(rel).components().peekable();
    parts.peek().is_some() && parts.all(|c| matches!(c, Component::Normal(_)))
}

/// TREE/REL where REL is a relative path of plain names and no directory above it is a link that leaves the root
/// (an absolute one, or one holding `..`): anything else is refused naming the path, so a list can never make the
/// build touch the machine it runs on.
fn inside(tree: &Path, rel: &str) -> Result<PathBuf, String> {
    let mut at = tree.to_path_buf();
    if !plain(rel) {
        return Err(format!(
            "{rel:?} is not a path of plain names relative to the root"
        ));
    }
    let parts: Vec<Component> = Path::new(rel).components().collect();
    for (n, part) in parts.iter().enumerate() {
        if n > 0 {
            if let Ok(target) = fs::read_link(&at) {
                let leaves = target
                    .components()
                    .any(|c| !matches!(c, Component::Normal(_) | Component::CurDir));
                if leaves {
                    return Err(format!(
                        "{rel:?} passes a link that leaves the root: {}",
                        at.display()
                    ));
                }
            }
        }
        at.push(part);
    }
    Ok(at)
}

/// One link the profile declares for the root: a service switched on in a runlevel is the link its init system's
/// own tool (`rc-update add`) would make, so the profile says it as data - the link's path in the root and what it
/// points to - and osfact knows no init system.
#[derive(Deserialize, Serialize, Debug, Clone, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Enable {
    /// The link's path in the root, relative to it (e.g. etc/runlevels/default/sshd).
    pub path: String,
    /// What it points to, an absolute path in the root (e.g. /etc/init.d/sshd).
    pub target: String,
}

/// Makes the link; returns whether it made one. A path that already is a link to the target is left (false); anything
/// else already there is refused naming it, so a service is never left unwired to the script the profile named.
pub fn enable(tree: &Path, spec: &Enable) -> Result<bool, String> {
    let at = inside(tree, &spec.path)?;
    if fs::symlink_metadata(&at).is_ok() {
        return match fs::read_link(&at) {
            Ok(t) if t == Path::new(&spec.target) => Ok(false),
            _ => Err(format!(
                "{} exists in the root and is not a link to {}",
                spec.path, spec.target
            )),
        };
    }
    if let Some(parent) = at.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
    }
    symlink(&spec.target, &at).map_err(|e| format!("{}: {e}", at.display()))?;
    Ok(true)
}

fn plain_mode() -> u32 {
    0o644
}

/// One file the profile puts in the root that no package ships (the distro's own tools would write it at install or
/// by hand): its path, its text and its mode. A file a package did ship is replaced, so the profile's is the one the
/// root boots with.
#[derive(Deserialize, Serialize, Debug, Clone, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct File {
    /// The file's path in the root, relative to it (e.g. etc/network/interfaces): plain names, no `..`, listed once.
    pub path: String,
    /// What the file holds.
    pub content: String,
    /// Its permission bits (default 0o644).
    #[serde(default = "plain_mode")]
    pub mode: u32,
}

/// Writes the file; returns whether it changed anything. A file already holding the text with the mode is left (false).
pub fn place(tree: &Path, spec: &File) -> Result<bool, String> {
    use std::os::unix::fs::PermissionsExt;
    let at = inside(tree, &spec.path)?;
    let plain = fs::symlink_metadata(&at).is_ok_and(|m| m.is_file());
    let same = plain
        && fs::read_to_string(&at).is_ok_and(|t| t == spec.content)
        && fs::metadata(&at).is_ok_and(|m| m.permissions().mode() & 0o7777 == spec.mode);
    if same {
        return Ok(false);
    }
    if let Some(parent) = at.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
    }
    // replace, never write through a link a package left there
    if fs::symlink_metadata(&at).is_ok() {
        fs::remove_file(&at).map_err(|e| format!("{}: {e}", at.display()))?;
    }
    fs::write(&at, &spec.content).map_err(|e| format!("{}: {e}", at.display()))?;
    fs::set_permissions(&at, fs::Permissions::from_mode(spec.mode))
        .map_err(|e| format!("{}: {e}", at.display()))?;
    Ok(true)
}

/// Every path of the `[[file]]` list is a relative path of plain names (as `inside` asks of it when the file is
/// placed) and no path is listed twice: the first one wrong is named, so a profile or a part is refused when it is
/// read, not when the build is half done.
pub fn check_file_paths(files: &[File]) -> Result<(), String> {
    let mut seen: Vec<PathBuf> = Vec::new();
    for f in files {
        if !plain(&f.path) {
            return Err(format!(
                "[[file]] {:?} is not a path of plain names relative to the root",
                f.path
            ));
        }
        // one file by its components: etc/a, etc/./a and etc//a are the same path
        let same: PathBuf = Path::new(&f.path).components().collect();
        if seen.contains(&same) {
            return Err(format!("[[file]] {} is placed twice", f.path));
        }
        seen.push(same);
    }
    Ok(())
}
