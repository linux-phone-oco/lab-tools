// SPDX-License-Identifier: MIT OR Apache-2.0
//! The proof of item osfact-parts-root-measured-equal: the root tree built from walleye's composed parts is equal,
//! file for file, to the root tree built from the profile walleye builds from today.
//!
//! Where each expected value comes from (a check names its source):
//! the profile today: tests/fixtures/walleye-today/osfact-alpine.toml (google-walleye-lab rootfs/osfact-alpine.toml at
//!   its origin/main ff6e148a, 2026-11-30);
//! the parts and the shared distribution: tests/parts.rs (the same trees and the same named parts);
//! the tree to compare: OUT/work/tree-1.tar, which `osfact rootfs now` keeps (rootfs.rs root_tar).
//! Both profiles are given the emulator, its pin and per_machine of tests/fixtures/distros/alpine.toml (the lab adds them
//! with walleye-profile-drops-script-glue, which stays open: the glue is not proven from parts here). Beyond parts.rs
//! (packages, links, files) this compares the whole built tree: pins, repositories, keys, required paths, content.
//! It builds for real: the network, unshare with subordinate ids, Linux >= 6.7 (no per-namespace binfmt_misc before it,
//! docs research osfact-install-scripts-under-qemu), tar:
//!     cargo test -p osfact --test parts_root -- --ignored

use osfact::compose;
use osfact::distro;
use osfact::tree::{self, Roots};
use std::path::{Path, PathBuf};
use std::process::Command;

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures")
}

fn scratch(name: &str) -> PathBuf {
    std::env::temp_dir().join(format!("osfact-{name}-{}", std::process::id()))
}

/// The root tree of a profile file, as the tar listing with owners, modes, sizes, links and content sums.
fn build_listing(profile_file: &Path, out: &Path) -> Vec<String> {
    let run = Command::new(env!("CARGO_BIN_EXE_osfact"))
        .args(["rootfs", "now", "--distro"])
        .arg(profile_file)
        .args(["--arch", "aarch64", "--out"])
        .arg(out)
        .output()
        .expect("osfact runs");
    assert!(
        run.status.success(),
        "osfact rootfs now failed: {}\n{}",
        String::from_utf8_lossy(&run.stderr),
        String::from_utf8_lossy(&run.stdout)
    );
    let tar = osfact::rootfs::root_tar(out);
    let list = Command::new("tar")
        .args(["--numeric-owner", "-tvf"])
        .arg(&tar)
        .output()
        .expect("tar lists");
    assert!(list.status.success(), "tar -t {}", tar.display());
    let mut lines: Vec<String> = String::from_utf8_lossy(&list.stdout)
        .lines()
        .map(str::to_string)
        .collect();
    // content: one sum per regular file, by name; a file this user cannot read is named, so it is compared too
    let dir = out.join("work/extracted");
    std::fs::create_dir_all(&dir).expect("dir");
    let x = Command::new("tar")
        .args(["--no-same-owner", "-xf"])
        .arg(&tar)
        .arg("-C")
        .arg(&dir)
        .output()
        .expect("tar extracts");
    assert!(
        x.status.success(),
        "tar -x {}: {}",
        tar.display(),
        String::from_utf8_lossy(&x.stderr)
    );
    lines.extend(sums_of(&dir, &dir));
    assert!(
        lines.iter().any(|l| l.contains("sbin/init")),
        "the listing has no sbin/init: {} lines",
        lines.len()
    );
    lines.sort();
    lines
}

/// `SUM  ./path` for each regular file under DIR (relative to ROOT), `unreadable  ./path` for one that cannot be read.
fn sums_of(root: &Path, dir: &Path) -> Vec<String> {
    use sha2::{Digest, Sha256};
    let mut lines = Vec::new();
    for entry in std::fs::read_dir(dir).expect("reads dir").flatten() {
        let path = entry.path();
        let kind = entry.file_type().expect("file type");
        if kind.is_dir() {
            lines.extend(sums_of(root, &path));
        } else if kind.is_file() {
            let name = format!("./{}", path.strip_prefix(root).unwrap().display());
            match std::fs::read(&path) {
                Ok(bytes) => {
                    let sum: String = Sha256::digest(bytes)
                        .iter()
                        .map(|b| format!("{b:02x}"))
                        .collect();
                    lines.push(format!("{sum}  {name}"));
                }
                Err(_) => lines.push(format!("unreadable  {name}")),
            }
        }
    }
    lines
}

/// What is only on one side of two sorted listings (a line repeated on one side counts).
fn difference(a: &[String], b: &[String]) -> (Vec<String>, Vec<String>) {
    let (mut only_a, mut only_b) = (Vec::new(), Vec::new());
    let (mut i, mut j) = (0, 0);
    while i < a.len() || j < b.len() {
        match (a.get(i), b.get(j)) {
            (Some(x), Some(y)) if x == y => {
                i += 1;
                j += 1;
            }
            (Some(x), Some(y)) if x < y => {
                only_a.push(x.clone());
                i += 1;
            }
            (Some(_), Some(y)) => {
                only_b.push(y.clone());
                j += 1;
            }
            (Some(x), None) => {
                only_a.push(x.clone());
                i += 1;
            }
            (None, Some(y)) => {
                only_b.push(y.clone());
                j += 1;
            }
            (None, None) => break,
        }
    }
    (only_a, only_b)
}

/// The comparison can fail: a file that differs by one byte, and a line repeated on one side, are both found.
#[test]
fn the_comparison_finds_a_changed_file_and_a_repeated_line() {
    let a = vec!["aa  ./x".to_string(), "bb  ./y".to_string()];
    let changed = vec!["aa  ./x".to_string(), "bc  ./y".to_string()];
    assert_eq!(
        difference(&a, &changed),
        (vec!["bb  ./y".to_string()], vec!["bc  ./y".to_string()])
    );
    let repeated = vec![
        "aa  ./x".to_string(),
        "aa  ./x".to_string(),
        "bb  ./y".to_string(),
    ];
    assert_eq!(
        difference(&a, &repeated),
        (vec![], vec!["aa  ./x".to_string()])
    );
    assert_eq!(difference(&a, &a), (vec![], vec![]));
}

#[test]
#[ignore = "builds for real, twice: needs the network, unshare with subordinate ids, Linux >= 6.7, tar"]
fn the_root_of_the_composed_parts_equals_the_root_of_todays_profile() {
    let roots = Roots {
        device: Some(fixtures().join("google-walleye")),
        distro: None,
        commons: Some(fixtures().join("commons")),
    };
    let loaded = tree::load(&roots).expect("the trees read");
    let shared = distro::read(
        &std::fs::read_to_string(fixtures().join("distros/alpine-shared.toml")).unwrap(),
    )
    .unwrap();
    let names: Vec<String> = ["core", "display", "modem", "lab/usb-access"]
        .iter()
        .map(|n| n.to_string())
        .collect();
    let image = compose::image(shared, &loaded, &names).expect("composes");
    let dir = scratch("parts-root");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    // Neither captured profile names the emulator the scripts of an aarch64 root need on this host, nor the machine id
    // the scripts make (the lab adds them
    // when walleye-profile-drops-script-glue lands), so both are given those of tests/fixtures/distros/alpine.toml.
    let alpine =
        distro::read(&std::fs::read_to_string(fixtures().join("distros/alpine.toml")).unwrap())
            .unwrap();
    let with_emulator = |mut p: distro::Profile| {
        p.emulator = alpine.emulator.clone();
        p.distro.per_machine = alpine.distro.per_machine.clone();
        p.distro.per_machine_form = alpine.distro.per_machine_form;
        p.pin.extend(
            alpine
                .pin
                .iter()
                .filter(|x| x.name == "qemu-aarch64")
                .cloned(),
        );
        p
    };
    let composed_file = dir.join("composed.toml");
    std::fs::write(
        &composed_file,
        distro::write(&with_emulator(image.profile)).expect("written"),
    )
    .unwrap();
    let today_file = dir.join("today.toml");
    let today = distro::read(
        &std::fs::read_to_string(fixtures().join("walleye-today/osfact-alpine.toml")).unwrap(),
    )
    .unwrap();
    std::fs::write(
        &today_file,
        distro::write(&with_emulator(today)).expect("written"),
    )
    .unwrap();

    let composed = build_listing(&composed_file, &dir.join("composed"));
    let today = build_listing(&today_file, &dir.join("today"));

    let (only_composed, only_today) = difference(&composed, &today);
    assert!(
        only_composed.is_empty() && only_today.is_empty(),
        "the roots differ.\nonly in the composed root: {only_composed:#?}\nonly in today's root: {only_today:#?}"
    );
    eprintln!("equal: {} entries", composed.len());
    let _ = std::fs::remove_dir_all(&dir);
}
