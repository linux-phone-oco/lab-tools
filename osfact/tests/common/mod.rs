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

/// The one command a format installs an unpinned profile with (a pinned profile takes more, or is refused).
pub fn install_command(
    format: &dyn osfact::pkgformat::PackageFormat,
    profile: &osfact::distro::Profile,
    tools: &osfact::pkgformat::Tools,
    tree: &str,
    arch: &str,
) -> Vec<String> {
    let steps = format
        .root_tree(profile, tools, Path::new(tree), arch, archive())
        .expect("an unpinned profile installs");
    let [osfact::pkgformat::InstallStep::Run(one)] = steps.as_slice() else {
        panic!("one command: {steps:?}")
    };
    one.clone()
}

/// A root installed from the profile's repositories, the files fetched left in /w/cache.
pub fn archive() -> osfact::pkgformat::Source<'static> {
    osfact::pkgformat::Source::Archive {
        cache: Path::new("/w/cache"),
    }
}

pub mod packing;
pub mod phone;
