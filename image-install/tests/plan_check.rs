//! `image-install check`: a plan's images are files of the sha256 it names, and a declaration that has [install] says
//! how long its way back waits and can be planned from - failing with the file and field named. `run` asks the first
//! of a plan before it touches a device. The plan is tests/fixtures/plans/walleye-ram.toml (its header names its
//! sources), the declaration google-walleye's (tests/fixtures/google-walleye).

use image_install::plan::{check_declaration, check_plan, way_back_waits};
use std::path::Path;
use std::process::Command;

const DEVICE: &str = include_str!("fixtures/google-walleye/device.toml");
const PLAN: &str = include_str!("fixtures/plans/walleye-ram.toml");

/// A plan made before its images were made again: `run` refuses it, with no serial named and so before any device.
#[test]
fn a_run_of_a_plan_whose_image_is_no_longer_the_file_it_names_is_refused() {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("run-stale-plan");
    std::fs::create_dir_all(&dir).unwrap();
    let img = dir.join("boot.img");
    std::fs::write(&img, b"made again").unwrap();
    let file = dir.join("install.toml");
    let text = PLAN.replace(
        "file = \"boot.img\"",
        &format!("file = {:?}", img.to_str().unwrap()),
    );
    assert_ne!(text, PLAN);
    std::fs::write(&file, text).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_image-install"))
        .args(["run", "now", "--plan"])
        .arg(&file)
        .env_remove("WALLEYE_SERIAL")
        .output()
        .expect("image-install runs");
    let said = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(2), "{said}");
    assert!(
        said.contains("install.image[boot].sha256") && said.contains("boot.img"),
        "{said}"
    );
    assert!(!dir.join("install.log").exists(), "a run began");
}

/// Where the device declares a lease, check needs no image's name to find what would keep a plan from being made.
#[test]
fn check_without_an_image_refuses_a_declaration_with_a_lease_that_cannot_be_planned_from() {
    let lease = "\n[install.lease.proven-4-lease]\npath = \"/run/walleye/lease\"\nreach = 90\nperiod = 30\nhard_limit = 900\n";
    let leased = format!("{DEVICE}{lease}");
    check_declaration("device.toml", &leased, None).expect("the sound one");
    let bad = leased.replace("command = \"sync; echo b > /proc/sysrq-trigger\"", "");
    assert_ne!(bad, leased, "the fixture moved");
    let e = check_declaration("device.toml", &bad, None).unwrap_err();
    assert!(e.contains("[install.way_back] declares no command"), "{e}");
}

#[test]
fn an_image_whose_sha256_is_not_its_files_is_refused() {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("check-plan");
    std::fs::create_dir_all(&dir).unwrap();
    let img = dir.join("boot.img");
    let text = PLAN.replace(
        "file = \"boot.img\"",
        &format!("file = {:?}", img.to_str().unwrap()),
    );
    std::fs::write(&img, b"not the zero digest").unwrap();
    let e = check_plan("install.toml", &text).unwrap_err();
    assert!(
        e.contains("install.image") && e.contains("boot") && e.contains("sha256"),
        "{e}"
    );
    std::fs::remove_file(&img).unwrap();
    let e = check_plan("install.toml", &text).unwrap_err();
    assert!(e.contains("boot.img"), "a missing file is named: {e}");
}

#[test]
fn an_install_without_back_wait_is_refused_naming_the_field() {
    let bad = DEVICE.replace("back_wait = 240", "");
    assert_ne!(bad, DEVICE);
    let e = way_back_waits("device.toml", &bad).unwrap_err();
    assert!(
        e.contains("device.toml") && e.contains("boot.back_wait"),
        "{e}"
    );
}
