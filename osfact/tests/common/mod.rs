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

/// walleye's device folder (declaration and parts) copied into `dir`, its declaration saying each of `proven` ran in
/// an alpine image: a pack refuses more than one unproven change, and the fixture itself proves no part.
pub fn walleye_with_proven(dir: &Path, proven: &[&str]) -> PathBuf {
    let from = manifest().join("tests/fixtures/google-walleye");
    copy_folder(&from.join("parts"), &dir.join("parts"));
    let mut text = std::fs::read_to_string(from.join("device.toml")).expect("the fixture");
    text.push_str("\n[[composition]]\ndistribution = \"alpine\"\n");
    for name in proven {
        text.push_str(&format!(
            "[[composition.part]]\nname = \"{name}\"\nrun = \"a-test-run\"\n"
        ));
    }
    let device = dir.join("device.toml");
    std::fs::write(&device, text).expect("device.toml");
    device
}

/// The files of `from`, its folders among them, into `to`.
fn copy_folder(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).expect("folder");
    for entry in std::fs::read_dir(from).expect("a folder") {
        let entry = entry.expect("entry");
        let (at, into) = (entry.path(), to.join(entry.file_name()));
        if at.is_dir() {
            copy_folder(&at, &into);
        } else {
            std::fs::copy(&at, &into).expect("copied");
        }
    }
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

/// Runs what COMMAND, one the build runs inside the tree at ROOT, says to systemctl by this machine's own, on the same
/// root (systemctl(1), `--root`). For a captured root, which holds no program to run: it shows that the words switch on
/// what they should and nothing else. That the build runs the root's own is rootfs_deb.rs's to prove.
pub fn by_this_machines_systemctl(root: &Path, command: &[String]) -> std::process::Output {
    let at = command
        .iter()
        .position(|word| word == "systemctl")
        .expect("a systemctl command");
    let ["--root=/", words @ ..] = &command[at + 1..]
        .iter()
        .map(String::as_str)
        .collect::<Vec<_>>()[..]
    else {
        panic!("not said of the root it runs in: {command:?}")
    };
    std::process::Command::new("systemctl")
        .arg("--root")
        .arg(root)
        .args(words)
        .output()
        .expect("this test needs systemctl")
}

/// A root installed from the profile's repositories.
pub fn archive() -> osfact::pkgformat::Source<'static> {
    osfact::pkgformat::Source::Archive
}

pub mod packing;
