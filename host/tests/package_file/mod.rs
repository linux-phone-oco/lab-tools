//! The package `prepare now` wrote into a test's HOME, read back.

use std::collections::BTreeMap;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

/// The one package file under `home`.
pub fn file(home: &Path) -> PathBuf {
    let dir = home.join(".cache/lpoco-host/package");
    fs::read_dir(&dir)
        .unwrap_or_else(|e| panic!("{}: {e}", dir.display()))
        .next()
        .unwrap_or_else(|| panic!("no package in {}", dir.display()))
        .unwrap()
        .path()
}

/// (path as the archive names it, mode, content) of each entry that is no folder.
fn entries(home: &Path) -> Vec<(String, u32, String)> {
    let file = fs::File::open(file(home)).unwrap();
    let mut a = tar::Archive::new(flate2::read::GzDecoder::new(file));
    let mut entries = Vec::new();
    for e in a.entries().unwrap() {
        let mut e = e.unwrap();
        let path = e.path().unwrap().to_string_lossy().into_owned();
        if e.header().entry_type().is_dir() {
            continue;
        }
        let mode = e.header().mode().unwrap();
        // the .MTREE is gzipped, so not text
        let mut bytes = Vec::new();
        e.read_to_end(&mut bytes).unwrap();
        entries.push((path, mode, String::from_utf8_lossy(&bytes).into_owned()));
    }
    entries
}

/// (mode, content) of each file the package installs.
pub fn packaged(home: &Path) -> BTreeMap<String, (u32, String)> {
    entries(home)
        .into_iter()
        .filter(|(path, ..)| !path.starts_with('.'))
        .map(|(path, mode, content)| (format!("/{path}"), (mode, content)))
        .collect()
}

/// The package's `.PKGINFO`; not every test that reads a package asks for it.
#[allow(dead_code)]
pub fn pkginfo(home: &Path) -> String {
    let found = entries(home)
        .into_iter()
        .find(|(path, ..)| path == ".PKGINFO");
    found.expect("a .PKGINFO").2
}
