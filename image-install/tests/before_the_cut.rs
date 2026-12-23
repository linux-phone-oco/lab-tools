//! The device side moved out of osfact and behaves as it did (item image-install-is-a-tool). Every expected text is
//! what osfact's own `pack` and `install` wrote and said at lab-tools 459b1f0f, before the move, captured into
//! fixtures/before-the-cut; the declaration is walleye's present one (google-walleye-lab 588f2790,
//! fixtures/walleye-present), so this also holds that it still reads. Two things may differ, and only they: the
//! command a plan is run with (`osfact install now` is `image-install run now`) and the program a refusal names.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

/// Where the captured plans say the images lie.
const CAPTURED_FOLDER: &str = "/lab/out";

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures")
}

fn read(file: &Path) -> String {
    fs::read_to_string(file).unwrap_or_else(|e| panic!("{}: {e}", file.display()))
}

fn captured(name: &str) -> String {
    read(&fixtures().join("before-the-cut").join(name))
}

fn walleye() -> String {
    read(&fixtures().join("walleye-present/device.toml"))
}

/// The declaration with no [install] table: each table whose header starts with it is left out.
fn without_install(text: &str) -> String {
    let mut dropping = false;
    let mut kept = String::new();
    for line in text.lines() {
        if line.starts_with('[') {
            dropping = line.trim_start_matches('[').starts_with("install");
        }
        if !dropping {
            kept.push_str(line);
            kept.push('\n');
        }
    }
    kept
}

/// A folder with the declaration and the set of the three images the plans were captured with, and `plan now` of it.
fn plan_now(name: &str, declaration: &str, image: Option<&str>) -> (PathBuf, Output) {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("before-the-cut-{name}"));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("device.toml"), declaration).unwrap();
    let file = |name: &str, filename: &str, format: &str, digit: &str| {
        serde_json::json!({
            "name": name, "filename": filename, "format": format, "size": 1, "sha256": digit.repeat(64),
        })
    };
    let mut set = serde_json::json!({
        "version": 2,
        "compatible": "google-walleye",
        "arch": "aarch64",
        "made_by": "osfact",
        "may_not_be_passed_on": [],
        "files": [
            file("rootfs", "rootfs.img", "ext4", "1"),
            file("boot", "boot.img", "android-bootimg", "2"),
            file("root", "root.tar.gz", "tar+gzip", "3"),
        ],
    });
    if let Some(image) = image {
        set["image"] = image.into();
    }
    fs::write(dir.join("image-set.json"), set.to_string()).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_image-install"))
        .args(["plan", "now", "--device"])
        .arg(dir.join("device.toml"))
        .arg("--set")
        .arg(dir.join("image-set.json"))
        .output()
        .expect("image-install runs");
    (dir, out)
}

/// The lines osfact's pack said of the plans of this case (the capture marks where its build ran).
fn captured_said(case: &str) -> String {
    let all = captured("said.txt");
    let section = all
        .split("=== ")
        .find(|s| s.starts_with(case))
        .unwrap_or_else(|| panic!("said.txt has no {case}"));
    section
        .lines()
        .skip(1)
        .filter(|l| *l != "--- after the build")
        .map(|l| {
            format!(
                "{}\n",
                l.replace("osfact install now", "image-install run now")
            )
        })
        .collect()
}

#[test]
fn the_plans_and_what_is_said_of_them_are_the_ones_from_before_the_cut() {
    for (case, image) in [
        ("lease-image", "proven-4-lease"),
        ("other-image", "proven-1"),
    ] {
        let (dir, out) = plan_now(case, &walleye(), Some(image));
        assert!(
            out.status.success(),
            "{case}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        let here = dir.to_str().unwrap();
        for plan in ["install", "install-steps"] {
            let made = read(&dir.join(format!("{plan}.toml"))).replace(here, CAPTURED_FOLDER);
            assert_eq!(
                made,
                captured(&format!("plans/{case}-{plan}.txt")),
                "{case}: {plan}.toml"
            );
        }
        assert_eq!(
            read(&dir.join("install-steps-left-to-itself.toml")).replace(here, CAPTURED_FOLDER),
            captured("plans/left-to-itself.txt"),
            "{case}: the start left to itself"
        );
        assert_eq!(
            String::from_utf8_lossy(&out.stdout).replace(here, "OUT"),
            captured_said(case),
            "{case}: what was said"
        );
    }
}

#[test]
fn a_set_that_names_no_image_is_refused_as_it_was_and_nothing_is_written() {
    let (dir, out) = plan_now("no-image", &walleye(), None);
    assert_eq!(out.status.code(), Some(2));
    let refused = captured("plans/no-image-install.txt");
    let why = refused
        .trim()
        .strip_prefix("REFUSED: ")
        .expect("the capture");
    let said = String::from_utf8_lossy(&out.stderr);
    assert!(said.contains(why), "{said}\nbefore: {why}");
    assert!(!dir.join("install.toml").exists(), "a refusal wrote a plan");
}

#[test]
fn a_declaration_without_install_makes_the_boot_only_plan_it_made() {
    let (dir, out) = plan_now("boot-only", &without_install(&walleye()), None);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let made = read(&dir.join("install.toml")).replace(dir.to_str().unwrap(), CAPTURED_FOLDER);
    assert_eq!(made, captured("plans/boot-only-install.txt"));
    assert!(!dir.join("install-steps.toml").exists());
    let said = String::from_utf8_lossy(&out.stdout);
    assert!(
        said.contains("declared steps plan: none (the declaration declares no [[install.step]])"),
        "{said}"
    );
}

/// A device that says nothing of being installed (no [install], no [boot] back_wait) has no plan, and that is no
/// failure; one that has [install] and no back_wait is refused.
#[test]
fn a_device_that_says_no_install_gets_no_plan_and_one_that_half_says_it_is_refused() {
    let silent: String = without_install(&walleye())
        .lines()
        .filter(|l| !l.starts_with("back_wait"))
        .map(|l| format!("{l}\n"))
        .collect();
    let (dir, out) = plan_now("silent", &silent, None);
    let said = String::from_utf8_lossy(&out.stdout);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(said.contains("install plan: none"), "{said}");
    assert!(!dir.join("install.toml").exists());

    let unsaid: String = walleye()
        .lines()
        .filter(|l| !l.starts_with("back_wait"))
        .map(|l| format!("{l}\n"))
        .collect();
    assert_ne!(unsaid, walleye(), "walleye's declaration says no back_wait");
    let (dir, out) = plan_now("unsaid", &unsaid, Some("proven-4-lease"));
    let said = String::from_utf8_lossy(&out.stderr);
    assert!(!out.status.success(), "{said}");
    assert!(said.contains("back_wait"), "{said}");
    assert!(!dir.join("install.toml").exists());
}

/// What a dry run answered, in the shape it was captured in.
fn dry_run(plan: &Path) -> String {
    let out = Command::new(env!("CARGO_BIN_EXE_image-install"))
        .args(["run", "now", "--dry-run", "--plan"])
        .arg(plan)
        .output()
        .expect("image-install runs");
    format!(
        "status {}\n--- stdout\n{}--- stderr\n{}",
        out.status.code().expect("an exit status"),
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    )
}

#[test]
fn every_dry_run_lists_what_it_listed_before_the_cut() {
    let runs = fixtures().join("before-the-cut/dry-runs");
    let mut seen = 0;
    for entry in fs::read_dir(&runs).unwrap() {
        let file = entry.unwrap().path();
        let name = file.file_stem().unwrap().to_str().unwrap();
        let made = fixtures().join(format!("before-the-cut/plans/{name}.txt"));
        let plan = if made.exists() {
            made
        } else {
            fixtures().join(format!("plans/{name}.toml"))
        };
        let before = read(&file).replace(
            "osfact: osfact refuses",
            "image-install: image-install refuses",
        );
        assert_eq!(dry_run(&plan), before, "{name}");
        seen += 1;
    }
    assert_eq!(seen, 11, "dry runs captured");
}
