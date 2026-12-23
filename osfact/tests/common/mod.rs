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

/// The one command a format installs an unpinned profile with, where that is all it takes (apk; a pinned profile takes
/// more, or is refused): a step beside it is a failure.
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

/// The one command that runs the format's installer among the steps of an install that takes several (deb): the
/// installer's own words, whatever it is run through.
pub fn installer_command(
    format: &dyn osfact::pkgformat::PackageFormat,
    profile: &osfact::distro::Profile,
    tools: &osfact::pkgformat::Tools,
    tree: &str,
    arch: &str,
) -> Vec<String> {
    let steps = format
        .root_tree(profile, tools, Path::new(tree), arch, archive())
        .expect("an unpinned profile installs");
    let runs: Vec<Vec<String>> = steps
        .iter()
        .filter_map(|step| match step {
            osfact::pkgformat::InstallStep::Run(command) => command
                .iter()
                .position(|word| Path::new(word) == tools.installer)
                .map(|at| command[at..].to_vec()),
            _ => None,
        })
        .collect();
    let [one] = runs.as_slice() else {
        panic!("one command of the installer: {steps:?}")
    };
    one.clone()
}

/// A root installed from the profile's repositories.
pub fn archive() -> osfact::pkgformat::Source<'static> {
    osfact::pkgformat::Source::Archive
}

pub mod packing;
pub mod phone;
