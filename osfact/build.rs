// SPDX-License-Identifier: MIT OR Apache-2.0
//! Writes the list of the distribution files osfact carries - every `distributions/NAME/distribution.toml` - for
//! `distro::carried` to compile in. The list is derived from the folder, so a distribution added there is carried,
//! and osfact's source names none (tests/no_names_in_source.rs).

use std::path::{Path, PathBuf};
use std::{env, fs};

fn main() {
    let tree = Path::new(&env::var("CARGO_MANIFEST_DIR").expect("cargo sets CARGO_MANIFEST_DIR"))
        .join("distributions");
    println!("cargo:rerun-if-changed={}", tree.display());
    let mut files: Vec<PathBuf> = fs::read_dir(&tree)
        .expect("osfact's distributions/ reads")
        .map(|entry| {
            entry
                .expect("an entry of distributions/")
                .path()
                .join("distribution.toml")
        })
        .filter(|file| file.is_file())
        .collect();
    files.sort();
    assert!(
        !files.is_empty(),
        "distributions/ holds no distribution.toml"
    );
    let includes: String = files
        .iter()
        .map(|file| format!("    include_str!({:?}),\n", file.display().to_string()))
        .collect();
    let out = Path::new(&env::var("OUT_DIR").expect("cargo sets OUT_DIR")).join("carried.rs");
    fs::write(&out, format!("[\n{includes}]\n"))
        .expect("the list of carried distributions is written");
}
