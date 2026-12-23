//! A plan names the declaration it came from (`[install.declaration]`: its file and the sha256 of the values
//! image-install reads of it), and `run now` refuses it when that file reads differently (item
//! image-install-plan-names-its-declaration; the Top's word 2026-12-23 on reading lab-tools #885: a plan made before
//! a change in device.toml still ran, with a stale way back or partition name, without a word).
//!
//! Where each value comes from:
//! - the declaration: tests/fixtures/walleye-present/device.toml (google-walleye-lab 588f2790), copied into a folder
//!   with one value of its own: the way back waits 1 s, not 240 - a slot plan's failed run waits it out, and there is
//!   no phone to come back;
//! - the plans: made there by `image-install plan now`, never typed; the images are files written here, and their
//!   sums are image_set::digest's, so a run's own read of them passes;
//! - a run that went on: "the run's log:" and install.log, which `run` begins before it touches the device.
//!
//! No phone is reached: a run is given a PATH with nothing on it, so there is no adb and no fastboot to call.

use image_set::digest::sha256;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const DECLARED: &str = include_str!("fixtures/walleye-present/device.toml");

/// The image of walleye's whose plan carries a lease: its set must name it.
const IMAGE: &str = "proven-4-lease";

/// Every plan `plan now` makes of walleye's declaration.
const PLANS: [&str; 3] = [
    "install.toml",
    "install-steps.toml",
    "install-steps-left-to-itself.toml",
];

/// The way back's confirmation as walleye declares it, and another one.
const BACK_ON: &str = "back_on = [\"adb\", \"-s\", \"{serial}\", \"get-state\"]";
const OTHER_BACK_ON: &str = "back_on = [\"adb\", \"-s\", \"{serial}\", \"get-serialno\"]";

/// A folder with a declaration, three image files, their set and the plans `plan now` made of them.
struct Lab {
    dir: PathBuf,
}

impl Lab {
    fn planned(name: &str) -> Lab {
        let quick = DECLARED.replacen("back_wait = 240", "back_wait = 1", 1);
        assert_ne!(quick, DECLARED, "the fixture's back_wait moved");
        Lab::planned_from(name, &quick, Some(IMAGE))
    }

    fn planned_from(name: &str, declaration: &str, image: Option<&str>) -> Lab {
        let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("declared-{name}"));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("no-tools")).unwrap();
        fs::write(dir.join("device.toml"), declaration).unwrap();
        let file = |name: &str, filename: &str, format: &str| {
            let path = dir.join(filename);
            fs::write(&path, format!("the {name} image")).unwrap();
            serde_json::json!({
                "name": name, "filename": filename, "format": format, "size": 1,
                "sha256": sha256(&path).unwrap(),
            })
        };
        let mut set = serde_json::json!({
            "version": 2,
            "compatible": "google-walleye",
            "arch": "aarch64",
            "made_by": "osfact",
            "may_not_be_passed_on": [],
            "files": [
                file("rootfs", "rootfs.img", "ext4"),
                file("boot", "boot.img", "android-bootimg"),
                file("root", "root.tar.gz", "tar+gzip"),
            ],
        });
        if let Some(image) = image {
            set["image"] = image.into();
        }
        fs::write(dir.join("image-set.json"), set.to_string()).unwrap();
        let lab = Lab { dir };
        // the paths are given relative, from the folder, as a lab gives them: the plan must name the file itself
        let out = Command::new(env!("CARGO_BIN_EXE_image-install"))
            .args([
                "plan",
                "now",
                "--device",
                "device.toml",
                "--set",
                "image-set.json",
            ])
            .current_dir(&lab.dir)
            .output()
            .expect("image-install runs");
        assert!(out.status.success(), "{}", stderr(&out));
        lab
    }

    fn declaration(&self) -> String {
        self.dir.join("device.toml").to_str().unwrap().to_string()
    }

    /// The declaration with `from`, which it holds, replaced by `to`.
    fn declare(&self, from: &str, to: &str) {
        let text = fs::read_to_string(self.declaration()).unwrap();
        assert!(text.contains(from), "the declaration has no `{from}`");
        fs::write(self.declaration(), text.replacen(from, to, 1)).unwrap();
    }

    fn plan(&self, name: &str) -> toml::Value {
        toml::from_str(&fs::read_to_string(self.dir.join(name)).unwrap()).unwrap()
    }

    /// The plan `name` without its `[install.declaration]`: the form before a plan named one.
    fn without_its_declaration(&self, name: &str) -> String {
        let mut plan = self.plan(name);
        plan["install"]
            .as_table_mut()
            .unwrap()
            .remove("declaration")
            .unwrap_or_else(|| panic!("{name} names no declaration"));
        let bare = format!("bare-{name}");
        fs::write(self.dir.join(&bare), toml::to_string(&plan).unwrap()).unwrap();
        bare
    }

    /// `image-install ARGS --plan NAME`, from another folder than the plan's, with no device tool to be found.
    fn image_install(&self, args: &[&str], name: &str) -> Output {
        let _ = fs::remove_file(self.dir.join("install.log"));
        Command::new(env!("CARGO_BIN_EXE_image-install"))
            .args(args)
            .arg("--plan")
            .arg(self.dir.join(name))
            .env("PATH", self.dir.join("no-tools"))
            .env("WALLEYE_SERIAL", "no-such-phone")
            .output()
            .expect("image-install runs")
    }

    fn run(&self, name: &str) -> Output {
        self.image_install(&["run", "now"], name)
    }

    fn dry_run(&self, name: &str) -> Output {
        self.image_install(&["run", "now", "--dry-run"], name)
    }

    fn check(&self, name: &str) -> Output {
        self.image_install(&["check"], name)
    }

    fn began(&self, out: &Output) -> bool {
        stdout(out).contains("the run's log:") && self.dir.join("install.log").exists()
    }

    /// Refused for its declaration, naming the file and saying what to do, before the run began.
    fn assert_refused(&self, out: &Output, name: &str) {
        let said = stderr(out);
        assert_eq!(out.status.code(), Some(2), "{name}: {said}");
        assert!(said.contains(&self.declaration()), "{name}: {said}");
        assert!(said.contains("make the plan again"), "{name}: {said}");
        assert!(
            !stdout(out).contains("the run's log:") && !self.dir.join("install.log").exists(),
            "{name}: a run began"
        );
    }
}

fn stdout(out: &Output) -> String {
    String::from_utf8_lossy(&out.stdout).into_owned()
}

fn stderr(out: &Output) -> String {
    String::from_utf8_lossy(&out.stderr).into_owned()
}

#[test]
fn every_plan_names_the_declaration_it_was_made_from_by_its_absolute_path() {
    let lab = Lab::planned("names");
    for name in PLANS {
        let named = lab.plan(name)["install"]["declaration"].clone();
        let path = named["path"].as_str().expect("a path");
        assert!(Path::new(path).is_absolute(), "{name}: {path}");
        assert_eq!(
            fs::canonicalize(path).unwrap(),
            fs::canonicalize(lab.declaration()).unwrap(),
            "{name}"
        );
    }
}

#[test]
fn a_run_after_the_way_back_changed_is_refused_before_the_device_and_says_make_the_plan_again() {
    let lab = Lab::planned("way-back-changed");
    lab.declare(BACK_ON, OTHER_BACK_ON);
    for name in PLANS {
        lab.assert_refused(&lab.run(name), name);
    }
}

#[test]
fn a_change_in_any_table_that_is_read_is_refused() {
    for (tag, from, to) in [
        ("arch", "arch = \"aarch64\"", "arch = \"armv7\""),
        ("back-wait", "back_wait = 1", "back_wait = 2"),
        (
            "partition",
            "to = \"boot_{other}\"",
            "to = \"vbmeta_{other}\"",
        ),
        // the header's own line: a comment names the table first
        ("way-back-gone", "\n[install.way_back]\n", "\n[lab_only]\n"),
        // the same two writes in the other order: a list's order is a value
        (
            "steps-swapped",
            "write = \"rootfs\"\nto = \"system_{other}\"\nvia = \"android-dd\"\n\n[[install.step]]\nwrite = \"boot\"\nto = \"boot_{other}\"\nvia = \"fastboot\"\n",
            "write = \"boot\"\nto = \"boot_{other}\"\nvia = \"fastboot\"\n\n[[install.step]]\nwrite = \"rootfs\"\nto = \"system_{other}\"\nvia = \"android-dd\"\n",
        ),
    ] {
        let lab = Lab::planned(tag);
        lab.declare(from, to);
        let out = lab.run("install-steps.toml");
        lab.assert_refused(&out, tag);
        assert!(
            stderr(&out).contains("reads differently"),
            "{tag}: {}",
            stderr(&out)
        );
    }
}

/// A file that is there and cannot be read is not one that is not there: nothing says what it holds.
#[test]
fn a_declaration_that_is_there_and_cannot_be_read_is_refused() {
    let lab = Lab::planned("unreadable");
    fs::remove_file(lab.declaration()).unwrap();
    fs::create_dir(lab.declaration()).unwrap();
    lab.assert_refused(&lab.run("install.toml"), "install.toml");
}

#[test]
fn a_declaration_that_no_longer_reads_is_refused_naming_why() {
    let lab = Lab::planned("no-longer-reads");
    lab.declare("back_on =", "back_no =");
    let out = lab.run("install.toml");
    lab.assert_refused(&out, "install.toml");
    assert!(stderr(&out).contains("back_no"), "{}", stderr(&out));
}

#[test]
fn an_unchanged_declaration_runs_as_before() {
    let lab = Lab::planned("unchanged");
    for name in PLANS {
        let out = lab.run(name);
        assert!(lab.began(&out), "{name}: {}{}", stdout(&out), stderr(&out));
        assert!(
            stdout(&out).contains("reads as when the plan was made"),
            "{name}: {}",
            stdout(&out)
        );
    }
}

/// A comment, the order of a table's keys, and every table and `[boot]` key image-install does not read.
#[test]
fn what_is_not_read_refuses_nothing() {
    let lab = Lab::planned("not-read");
    lab.declare(
        "\n[install.way_back]\n",
        "\n[install.way_back]\n# a new word\n",
    );
    lab.declare("adb = \"adb\"", "adb = \"/opt/adb\"");
    lab.declare("pagesize = 4096", "pagesize = 2048");
    lab.declare(
        "[connection]\n",
        "[lab_only]\nanything = 1\n\n[connection]\n",
    );
    lab.declare(
        "stage = \"/data/local/tmp\"\nby_name = \"/dev/block/by-name\"\n",
        "by_name = '/dev/block/by-name'\nstage = \"/data/local/tmp\"\n",
    );
    for name in PLANS {
        let out = lab.run(name);
        assert!(lab.began(&out), "{name}: {}{}", stdout(&out), stderr(&out));
    }
}

#[test]
fn where_the_declaration_is_not_there_the_run_says_so_and_goes_on() {
    let lab = Lab::planned("not-there");
    fs::remove_file(lab.declaration()).unwrap();
    for name in PLANS {
        let out = lab.run(name);
        assert!(lab.began(&out), "{name}: {}{}", stdout(&out), stderr(&out));
        let said = stdout(&out);
        assert!(
            said.contains(&lab.declaration()) && said.contains("not checked"),
            "{name}: {said}"
        );
    }
}

/// The form before this key: a plan made by hand, or by image-install 0.1.0. It is read and run, never as checked.
#[test]
fn a_plan_that_names_no_declaration_runs_and_says_it_is_not_checked() {
    let lab = Lab::planned("names-none");
    for name in PLANS {
        let bare = lab.without_its_declaration(name);
        for out in [lab.run(&bare), lab.dry_run(&bare), lab.check(&bare)] {
            let said = stdout(&out);
            assert!(
                said.contains("names no declaration") && said.contains("not checked"),
                "{name}: {said}{}",
                stderr(&out)
            );
        }
        assert!(lab.began(&lab.run(&bare)), "{name}");
    }
}

#[test]
fn a_dry_run_lists_the_same_and_says_what_the_declaration_reads() {
    let lab = Lab::planned("dry-run");
    for name in PLANS {
        let checked = lab.dry_run(name);
        let bare = lab.without_its_declaration(name);
        let not_checked = lab.dry_run(&bare);
        assert!(checked.status.success(), "{name}: {}", stderr(&checked));
        // the listing is every line but the one about the declaration
        let listed = |out: &Output, about: &str| -> Vec<String> {
            let (said, listed): (Vec<String>, Vec<String>) = stdout(out)
                .lines()
                .map(String::from)
                .partition(|l| l.contains(about));
            assert_eq!(said.len(), 1, "{name}: {said:?}");
            listed
        };
        assert_eq!(
            listed(&checked, "reads as when the plan was made"),
            listed(&not_checked, "names no declaration"),
            "{name}"
        );
    }
    lab.declare(BACK_ON, OTHER_BACK_ON);
    for name in PLANS {
        lab.assert_refused(&lab.dry_run(name), name);
    }
}

#[test]
fn check_of_a_plan_says_what_the_declaration_reads() {
    let lab = Lab::planned("check");
    for name in PLANS {
        let out = lab.check(name);
        assert!(out.status.success(), "{name}: {}", stderr(&out));
        assert!(
            stdout(&out).contains("reads as when the plan was made"),
            "{name}: {}",
            stdout(&out)
        );
    }
    lab.declare(BACK_ON, OTHER_BACK_ON);
    for name in PLANS {
        lab.assert_refused(&lab.check(name), name);
    }
}

/// A plan made by one release is read by the next, so the form summed is held here: the values read - `[device]`,
/// `[boot] back_wait`, `[install]` - as JSON, each table's keys in order.
#[test]
fn the_sum_is_of_the_values_read_in_one_form() {
    let declared = "[device]\nserial_env = \"W\"\ncodename = \"google-walleye\" # a comment\n\n[boot]\nbase = 0x0\nback_wait = 0xf0\n";
    let lab = Lab::planned_from("form", declared, None);
    let canonical = lab.dir.join("canonical.json");
    fs::write(
        &canonical,
        r#"{"boot":{"back_wait":240},"device":{"codename":"google-walleye","serial_env":"W"}}"#,
    )
    .unwrap();
    assert_eq!(
        lab.plan("install.toml")["install"]["declaration"]["values_sha256"].as_str(),
        Some(sha256(&canonical).unwrap().as_str())
    );
}

/// A relative path would be looked for from wherever the run stands, and not found: the plan would run unchecked.
#[test]
fn a_plan_that_names_its_declaration_by_a_relative_path_is_refused_at_read() {
    let lab = Lab::planned("relative");
    let mut plan = lab.plan("install.toml");
    plan["install"]["declaration"]["path"] = "device.toml".into();
    fs::write(
        lab.dir.join("relative.toml"),
        toml::to_string(&plan).unwrap(),
    )
    .unwrap();
    let out = lab.run("relative.toml");
    let said = stderr(&out);
    assert_eq!(out.status.code(), Some(2), "{said}");
    assert!(
        said.contains("[install.declaration]") && said.contains("absolute"),
        "{said}"
    );
    assert!(!lab.dir.join("install.log").exists(), "a run began");
}
