// SPDX-License-Identifier: MIT OR Apache-2.0
//! The paths every osfact test starts from, spelled once: the crate's directory and the shared Alpine distribution.
//! Compile-time `env!` is right here: argenv declares a program's invocation, and a test is not one.
#![allow(dead_code)] // each test crate uses its own few of these

use std::path::{Path, PathBuf};

/// The osfact crate's directory.
pub fn manifest() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).to_path_buf()
}

/// The shared Alpine distribution file, distributions/alpine/distribution.toml.
pub fn alpine_file() -> PathBuf {
    distribution_file("alpine")
}

/// A shipped distribution file by name, distributions/NAME/distribution.toml.
pub fn distribution_file(name: &str) -> PathBuf {
    manifest()
        .join("distributions")
        .join(name)
        .join("distribution.toml")
}
