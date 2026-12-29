//! The package `prepare now` wrote into a test's HOME, read back.

use std::collections::BTreeMap;
use std::fs;
use std::io::Read;
use std::path::Path;

/// (mode, content) of each file in the one package under `home`.
pub fn packaged(home: &Path) -> BTreeMap<String, (u32, String)> {
    let dir = home.join(".cache/lpoco-host/package");
    let file = fs::read_dir(&dir)
        .unwrap_or_else(|e| panic!("{}: {e}", dir.display()))
        .next()
        .unwrap_or_else(|| panic!("no package in {}", dir.display()))
        .unwrap()
        .path();
    let mut a = tar::Archive::new(flate2::read::GzDecoder::new(fs::File::open(file).unwrap()));
    let mut files = BTreeMap::new();
    for e in a.entries().unwrap() {
        let mut e = e.unwrap();
        let path = e.path().unwrap().to_string_lossy().into_owned();
        if path.starts_with('.') || e.header().entry_type().is_dir() {
            continue;
        }
        let mode = e.header().mode().unwrap();
        let mut content = String::new();
        e.read_to_string(&mut content).unwrap();
        files.insert(format!("/{path}"), (mode, content));
    }
    files
}
