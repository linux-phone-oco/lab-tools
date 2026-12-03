// SPDX-License-Identifier: MIT OR Apache-2.0
//! A built root on the host, read without leaving it: a folder, or a tar of one unpacked for the time it is read.
//! A root's links are followed inside the root - an absolute target (`/etc/init.d/sshd`) is the root's own file, never
//! the host's - so what a reader finds is what the booted system would. Nothing in the root is changed; an unpacked
//! copy is removed when its `RootTree` is dropped.

use std::fs;
use std::path::{Component, Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};

/// The links one path may pass through before it is taken for a loop (Linux's own bound: path_resolution(7)).
const MAX_LINKS: usize = 40;

/// A built root: the folder its files are in.
pub struct RootTree {
    dir: PathBuf,
    /// The folder is this value's own copy (a tar unpacked): removed on drop.
    unpacked: bool,
}

impl RootTree {
    /// The root at GIVEN: a folder as it is, a tar (compressed or not) unpacked beside the host's temporary files.
    pub fn open(given: &Path) -> Result<RootTree, String> {
        let meta = fs::metadata(given).map_err(|e| format!("{}: {e}", given.display()))?;
        if meta.is_dir() {
            return Ok(RootTree {
                dir: given.to_path_buf(),
                unpacked: false,
            });
        }
        let dir = own_folder()?;
        // owned from here: a failed unpack removes what it left
        let root = RootTree {
            dir,
            unpacked: true,
        };
        unpack(given, &root.dir)?;
        Ok(root)
    }

    /// The folder the root's files are in.
    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// Where PATH (relative to the root, or absolute in it) is on the host, every link followed inside the root; None
    /// when the root has no such file.
    pub fn find(&self, path: &str) -> Option<PathBuf> {
        self.resolve(path, true)
    }

    /// The target of the link at PATH itself (the folders above it resolved); None when it is no link.
    pub fn link(&self, path: &str) -> Option<String> {
        let at = self.resolve(path, false)?;
        let target = fs::read_link(at).ok()?;
        Some(target.to_string_lossy().into_owned())
    }

    /// The text of the file at PATH.
    pub fn read(&self, path: &str) -> Result<String, String> {
        let at = self
            .find(path)
            .ok_or_else(|| format!("{path} is not in the root"))?;
        fs::read_to_string(&at).map_err(|e| format!("{path}: {e}"))
    }

    /// PATH walked a name at a time from the root; LAST says whether a link in the last place is followed too.
    fn resolve(&self, path: &str, last: bool) -> Option<PathBuf> {
        let mut todo: Vec<String> = names(Path::new(path));
        todo.reverse();
        let mut at: Vec<String> = Vec::new();
        let mut links = 0;
        while let Some(name) = todo.pop() {
            if name == ".." {
                at.pop();
                continue;
            }
            let here = self.dir.join(at.join("/")).join(&name);
            let meta = fs::symlink_metadata(&here).ok()?;
            if !meta.file_type().is_symlink() || (todo.is_empty() && !last) {
                at.push(name);
                continue;
            }
            links += 1;
            if links > MAX_LINKS {
                return None;
            }
            let target = fs::read_link(&here).ok()?;
            if target.is_absolute() {
                at.clear();
            }
            todo.extend(names(&target).into_iter().rev());
        }
        Some(self.dir.join(at.join("/")))
    }
}

impl Drop for RootTree {
    fn drop(&mut self) {
        if self.unpacked {
            // a root's own folders may be closed to their owner: opened before they are removed
            let _ = Command::new("chmod")
                .args(["-R", "u+rwx"])
                .arg(&self.dir)
                .status();
            let _ = fs::remove_dir_all(&self.dir);
        }
    }
}

/// A new folder of this value's own among the host's temporary files: named by the process and a count, so two roots
/// open at once in one process each get theirs, and one a killed run left under the same name is passed over.
fn own_folder() -> Result<PathBuf, String> {
    static OPENED: AtomicUsize = AtomicUsize::new(0);
    loop {
        let dir = std::env::temp_dir().join(format!(
            "osfact-root-{}-{}",
            std::process::id(),
            OPENED.fetch_add(1, Ordering::Relaxed)
        ));
        match fs::create_dir(&dir) {
            Ok(()) => return Ok(dir),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(format!("{}: {e}", dir.display())),
        }
    }
}

/// The names of a path, in order: `..` kept, the root and `.` dropped.
fn names(path: &Path) -> Vec<String> {
    path.components()
        .filter_map(|c| match c {
            Component::Normal(n) => Some(n.to_string_lossy().into_owned()),
            Component::ParentDir => Some("..".to_string()),
            Component::RootDir | Component::CurDir | Component::Prefix(_) => None,
        })
        .collect()
}

/// Unpacks the tar at FILE into DIR with the host's tar, which reads the compression from the file. The host's user
/// owns what is unpacked: a root's owners are not read here.
fn unpack(file: &Path, dir: &Path) -> Result<(), String> {
    let out = Command::new("tar")
        .arg("-xf")
        .arg(file)
        .arg("-C")
        .arg(dir)
        .arg("--no-same-owner")
        .output()
        .map_err(|e| format!("tar: {e}"))?;
    if out.status.success() {
        Ok(())
    } else {
        Err(format!(
            "{} is not a folder and tar could not unpack it: {}",
            file.display(),
            String::from_utf8_lossy(&out.stderr).trim()
        ))
    }
}
