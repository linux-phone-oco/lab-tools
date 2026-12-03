// SPDX-License-Identifier: MIT OR Apache-2.0
//! The ramdisk of an image, generated from its parts (item osfact-ramdisk-from-parts): each part lists what it needs
//! in the ramdisk - the modules the kernel loads early, the files and links - and composing joins the lists; this
//! module turns the union into the cpio spec (gen_init_cpio's lines, read by lpoco-bringup's initramfs build) and the
//! list of `insmod` lines the ramdisk's init reads. Nothing is read from disk here: the spec names its sources
//! relative to the folder the build is given, and the kernel's release is the one value the part files cannot know.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

/// Where the generated list sits in the ramdisk and in the build's folder.
pub const LIST: &str = "early-modules.list";

/// The mode of a ramdisk file that names none.
pub const DEFAULT_MODE: u32 = 0o755;

/// What a part asks of the ramdisk.
#[derive(Debug, Clone, Default, Deserialize, Serialize, PartialEq, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Ramdisk {
    /// Modules loaded before the root, in load order: each a path under the kernel's `lib/modules/RELEASE/`
    /// (`kernel/drivers/gpu/drm/drm.ko`). A module listed by two parts is loaded once, where the first lists it.
    #[serde(default)]
    pub modules: Vec<String>,
    /// Files: PATH in the ramdisk, FROM a file of the folder the ramdisk is built from, and the mode (default 755).
    #[serde(default)]
    pub file: Vec<RamdiskFile>,
    /// Symbolic links: PATH in the ramdisk pointing at TARGET.
    #[serde(default)]
    pub link: Vec<RamdiskLink>,
}

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq, Eq, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RamdiskFile {
    /// Its path in the ramdisk, relative to the root of it.
    pub path: String,
    /// Its name in the folder the ramdisk is built from.
    pub from: String,
    /// The mode, written 0o644 (default 0o755).
    pub mode: Option<u32>,
}

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq, Eq, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RamdiskLink {
    pub path: String,
    pub target: String,
}

/// The two files of the build: the cpio spec and the module list (empty when no part lists a module).
#[derive(Debug, PartialEq)]
pub struct Generated {
    pub spec: String,
    pub list: String,
}

fn plain(path: &str) -> bool {
    !path.is_empty()
        && path
            .split('/')
            .all(|s| !s.is_empty() && s != "." && s != ".." && !s.contains(char::is_whitespace))
}

/// What the spec itself writes: a part's path may not be one of these.
const FIXED: [&str; 12] = [
    "bin",
    "sbin",
    "etc",
    "dev",
    "proc",
    "sys",
    "tmp",
    "run",
    "lib",
    "dev/console",
    "dev/null",
    LIST,
];

/// Every value of `ramdisk` is one the spec can hold, or the first that is not is the refusal.
pub fn check(ramdisk: &Ramdisk) -> Result<(), String> {
    for l in &ramdisk.link {
        if !plain(&l.path) || !plain(&l.target) {
            return Err(format!("link {} -> {}: not plain", l.path, l.target));
        }
    }
    for f in &ramdisk.file {
        if !plain(&f.path) || !plain(&f.from) || f.from.contains('/') {
            return Err(format!(
                "file {} from {}: a path of plain names, from one name in the build's folder",
                f.path, f.from
            ));
        }
        if f.mode.is_some_and(|m| m > 0o7777) {
            return Err(format!(
                "file {}: mode {:o} is no mode",
                f.path,
                f.mode.unwrap_or(0)
            ));
        }
    }
    for p in ramdisk
        .file
        .iter()
        .map(|f| &f.path)
        .chain(ramdisk.link.iter().map(|l| &l.path))
    {
        if FIXED.contains(&p.as_str()) {
            return Err(format!("ramdisk path {p} is written by the spec itself"));
        }
    }
    for m in &ramdisk.modules {
        if !plain(m) || !m.ends_with(".ko") {
            return Err(format!(
                "module '{m}': a path of plain names under lib/modules/RELEASE/, ending .ko"
            ));
        }
    }
    Ok(())
}

/// The spec's lines, directories made before what is in them.
struct Spec {
    text: String,
    dirs: BTreeSet<String>,
}

impl Spec {
    fn line(&mut self, s: &str) {
        self.text.push_str(s);
        self.text.push('\n');
    }

    /// Every directory above `path`, each once.
    fn parents(&mut self, path: &str) {
        let parts: Vec<&str> = path.split('/').collect();
        let mut at = String::new();
        for p in &parts[..parts.len() - 1] {
            if !at.is_empty() {
                at.push('/');
            }
            at.push_str(p);
            if self.dirs.insert(at.clone()) {
                self.line(&format!("dir /{at} 755 0 0"));
            }
        }
    }
}

/// The spec and list of `ramdisk` for a kernel of `release`; the first thing wrong is the refusal.
pub fn generate(ramdisk: &Ramdisk, release: &str) -> Result<Generated, String> {
    if !plain(release) || release.contains('/') {
        return Err(format!("'{release}' is not a kernel release"));
    }
    check(ramdisk)?;
    let mut spec = Spec {
        text: String::new(),
        dirs: BTreeSet::new(),
    };
    for d in [
        "bin", "sbin", "etc", "dev", "proc", "sys", "tmp", "run", "lib",
    ] {
        spec.dirs.insert(d.to_string());
        spec.line(&format!("dir /{d} 755 0 0"));
    }
    spec.line("nod /dev/console 600 0 0 c 5 1");
    spec.line("nod /dev/null 666 0 0 c 1 3");
    for l in &ramdisk.link {
        if !plain(&l.path) || !plain(&l.target) {
            return Err(format!("link {} -> {}: not plain", l.path, l.target));
        }
        spec.parents(&l.path);
        spec.line(&format!("slink /{} {} 777 0 0", l.path, l.target));
    }
    for f in &ramdisk.file {
        if !plain(&f.path) || !plain(&f.from) || f.from.contains('/') {
            return Err(format!(
                "file {} from {}: a path of plain names, from one name in the build's folder",
                f.path, f.from
            ));
        }
        spec.parents(&f.path);
        spec.line(&format!(
            "file /{} {} {:o} 0 0",
            f.path,
            f.from,
            f.mode.unwrap_or(DEFAULT_MODE)
        ));
    }
    let mut seen: BTreeSet<&str> = BTreeSet::new();
    let modules: Vec<&String> = ramdisk.modules.iter().filter(|m| seen.insert(m)).collect();
    for m in &modules {
        if !plain(m) || !m.ends_with(".ko") {
            return Err(format!(
                "module '{m}': a path of plain names under lib/modules/{release}/, ending .ko"
            ));
        }
    }
    let mut list = String::new();
    if !modules.is_empty() {
        spec.line(&format!("file /{LIST} {LIST} 644 0 0"));
        for m in modules {
            let at = format!("lib/modules/{release}/{m}");
            spec.parents(&at);
            spec.line(&format!("file /{at} {at} 644 0 0"));
            list.push_str(&format!("insmod /{at}\n"));
        }
    }
    Ok(Generated {
        spec: spec.text,
        list,
    })
}
