//! The device side moved out of osfact and behaves as it did (item image-install-is-a-tool). Every expected text is
//! what osfact's own `pack` and `install` wrote and said at lab-tools 459b1f0f, before the move, captured into
//! fixtures/before-the-cut; the declaration is walleye's present one (google-walleye-lab 588f2790,
//! fixtures/walleye-present), so this also holds that it still reads. Two things may differ for the cut, and only
//! they: the command a plan is run with (`osfact install now` is `image-install run now`) and the program a refusal
//! names. And since a plan names its declaration (item image-install-plan-names-its-declaration): a made plan has
//! the one table `[install.declaration]` more, and a dry run of a captured plan, which has none, says in one line
//! that it is not checked. And a made plan has one line more, first: the schema it is read by.

mod common;

use common::plan_schema_line;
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

/// A made plan without its schema's line and without the table that names its declaration, both of which are there;
/// the table names the folder's device.toml.
fn without_declaration(made: &str, folder: &Path) -> String {
    let made = made
        .strip_prefix(&format!("{}\n", plan_schema_line()))
        .expect("a made plan names its schema first");
    let (head, rest) = made
        .split_once("[install.declaration]\n")
        .expect("a made plan names its declaration");
    let (table, tail) = rest.split_once("\n\n").expect("more tables follow it");
    let device = folder.join("device.toml");
    assert!(
        table.starts_with(&format!("path = {:?}\n", device.to_str().unwrap())),
        "{table}"
    );
    // and without the slot rule the walleye fixture declares, which the captures are older than
    format!("{head}{tail}")
        .replace("target_slot = \"a\"\n", "")
        .replace("kept_slot = \"b\"\n", "")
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
        let made = |name: &str| {
            without_declaration(&read(&dir.join(name)), &dir).replace(here, CAPTURED_FOLDER)
        };
        for plan in ["install", "install-steps"] {
            assert_eq!(
                made(&format!("{plan}.toml")),
                captured(&format!("plans/{case}-{plan}.txt")),
                "{case}: {plan}.toml"
            );
        }
        assert_eq!(
            made("install-steps-left-to-itself.toml"),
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
    let made = without_declaration(&read(&dir.join("install.toml")), &dir)
        .replace(dir.to_str().unwrap(), CAPTURED_FOLDER);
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

/// What a slot write's line says of the size asked before it.
const NO_SMALLER: &str = "says a size no smaller than the image's (else this step writes nothing)";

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
        // the captures are osfact's; what differs on purpose since is said here: the program's name, and a written
        // root mounted so that nothing is written to it (the node read-only first, ext4 with no journal replay)
        let partition = "system_{other}";
        let before = read(&file)
            .replace(
                "osfact: osfact refuses",
                "image-install: image-install refuses",
            )
            .replace(
                "mount -o ro \"$node\"",
                &format!(
                    "blockdev --setro \"$node\" || {{ echo \"PARTNAME={partition}: $node could not be set read-only: nothing is mounted\"; exit 1; }}; mount -t ext4 -o ro,noload \"$node\""
                ),
            )
            // every image of a slot plan held to its partition before the first write
            .replace(
                "nothing is written before the two agree\n",
                "nothing is written before the two agree\nbefore the first write every image is held to its partition's size, as the device says it where the step writes: one that does not fit writes nothing\n",
            )
            // the one `dd` of a slot write goes in pieces since, each said
            .replace(
                "then one dd of the staged copy to /dev/block/by-name/system_{other}",
                "then the staged copy written by dd to /dev/block/by-name/system_{other}, 16 MiB at a time",
            )
            // the probe's time is said since (5 s where the declaration says no probe_wait), and no system is named
            // that the plan does not
            .replace(
                "ends with status 0 (in Android)",
                "ends with status 0 within 5 s (the running system answers)",
            )
            // and each slot write's partition asked its size before anything is sent to it
            .replace(
                "in Android as root, `adb",
                &format!(
                    "in Android as root, once `adb -s $WALLEYE_SERIAL shell blockdev --getsize64 /dev/block/by-name/system_{{other}}` {NO_SMALLER}, `adb"
                ),
            )
            .replace(
                "in the bootloader, `fastboot -s $WALLEYE_SERIAL flash",
                &format!(
                    "in the bootloader, once `fastboot -s $WALLEYE_SERIAL getvar partition-size:boot_{{other}}` {NO_SMALLER}, `fastboot -s $WALLEYE_SERIAL flash"
                ),
            );
        let said = dry_run(&plan);
        let not_checked = format!(
            "warning: {}: it names no declaration (made by hand, or before a plan named one): it is not checked against a device.toml\n",
            plan.display()
        );
        assert_eq!(
            said.contains(&not_checked),
            before.starts_with("status 0\n"),
            "{name}: a plan that reads says it is not checked: {said}"
        );
        let said = said.replace(&not_checked, "");
        // a slot plan captured then names no target_slot: a run refuses it now, so its dry run says that first and
        // fails, and lists what it listed
        let said = if before.contains("read the slot the device runs from") {
            let (why, listed) = said
                .strip_prefix("status 2\n--- stdout\na run refuses this plan before the device is asked anything: ")
                .and_then(|rest| rest.split_once('\n'))
                .unwrap_or_else(|| panic!("{name}: the refusal is not said first: {said}"));
            assert!(why.contains("names no target_slot"), "{name}: {why}");
            let listed = listed
                .strip_suffix(&format!("image-install: {why}\n"))
                .unwrap_or_else(|| panic!("{name}: the failure is not the refusal: {said}"));
            format!("status 0\n--- stdout\n{listed}")
        } else {
            said
        };
        assert_eq!(said, before, "{name}");
        seen += 1;
    }
    assert_eq!(seen, 11, "dry runs captured");
}
