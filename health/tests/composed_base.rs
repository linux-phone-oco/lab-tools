//! The suite check composed-base (backlog health-lift-composed-base-check): the running image is the composed base -
//! its kernel is the proven list's one kernel and its root says what it composes, at most one part unproven.
//! Run here against a made-up root under LPOCO_HEALTH_ROOT.
//!
//! Where each expected value comes from (a check names its source):
//! - the composition file's shape (`kernel TAG`, then `part NAME RUN|unproven`): osfact/tests/composition.rs
//!   (`composition_text`'s own expected text) and docs decision 2026-12-01-bringup-on-the-composed-base point 2;
//! - the kernel names (release `7.3.0-proven-4`, tag `int/walleye/proven/v7.3/4`): the same osfact test, taken from
//!   walleye's check google-walleye-lab tests/health/base/composed-base.sh (origin/main, 2026-12-01);
//! - the verdicts: that check's own text - one unproven part passes ("brought up now"), two fail, a release
//!   without the mark or with another N than the tag's fails; the one new thing is the mark, which the device's
//!   health.env gives (COMPOSED_KERNEL_MARK, from `[health] composed_kernel_mark`), and a phone that gives none
//!   skips: it declares no composed base, which is not known yet, never broken;
//! - the output line: suite/lib.sh `say`: `RESULT TEST COMPONENT DETAIL`.

use osfact::brought_up::{needs_text, NEEDS_PATH};
use osfact::pack::composition_text;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

const CHECK: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/suite/checks/base/96-composed-base.sh"
);
const LIB: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/suite/lib.sh");

const ONE_UNPROVEN: &str =
    "kernel int/walleye/proven/v7.3/4\npart core run-3\npart display run-19\npart touch unproven\n";
const TWO_UNPROVEN: &str =
    "kernel int/walleye/proven/v7.3/4\npart core run-3\npart touch unproven\npart modem unproven\n";
const ALL_PROVEN: &str = "kernel int/walleye/proven/v7.3/4\npart core run-3\npart display run-19\n";

/// A made-up phone: its health.env (`env`), its kernel release (none: no file), its composition (none: no file).
fn phone(name: &str, env: &str, release: Option<&str>, composition: Option<&str>) -> PathBuf {
    let root = std::env::temp_dir().join(format!("composed-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(root.join("etc/lpoco-health")).unwrap();
    fs::create_dir_all(root.join("proc/sys/kernel")).unwrap();
    fs::create_dir_all(root.join("usr/share/osfact")).unwrap();
    fs::write(root.join("etc/lpoco-health/health.env"), env).unwrap();
    if let Some(r) = release {
        fs::write(root.join("proc/sys/kernel/osrelease"), format!("{r}\n")).unwrap();
    }
    if let Some(c) = composition {
        fs::write(root.join("usr/share/osfact/composition"), c).unwrap();
    }
    root
}

/// A part of a made-up root: its name, the run that proved it or none, and the parts it needs.
type Part<'a> = (&'a str, Option<&'a str>, &'a [&'a str]);

/// A phone whose root holds these parts, both of its files written by osfact's own writers.
fn phone_of(name: &str, parts: &[Part]) -> PathBuf {
    let proving: Vec<(String, Option<String>)> = parts
        .iter()
        .map(|(n, run, _)| (n.to_string(), run.map(str::to_string)))
        .collect();
    let needs: Vec<(&str, Vec<String>)> = parts
        .iter()
        .map(|(n, _, needs)| (*n, needs.iter().map(|s| s.to_string()).collect()))
        .collect();
    let composition = composition_text("int/walleye/proven/v7.3/4", &proving).unwrap();
    let root = phone(name, MARK, Some("7.3.0-proven-4"), Some(&composition));
    fs::write(
        root.join(NEEDS_PATH),
        needs_text(needs.iter().map(|(n, needs)| (*n, needs.as_slice()))),
    )
    .unwrap();
    root
}

/// The PATH of a phone whose lpoco-health is the one built here.
fn with_this_runner() -> String {
    let dir = PathBuf::from(env!("CARGO_BIN_EXE_lpoco-health"));
    path_before(dir.parent().unwrap())
}

fn path_before(dir: &Path) -> String {
    format!("{}:{}", dir.display(), std::env::var("PATH").unwrap())
}

/// The check's one line.
fn run(root: &PathBuf) -> String {
    run_on(root, &with_this_runner())
}

fn run_on(root: &PathBuf, path: &str) -> String {
    let o = Command::new("timeout")
        .args(["20", "sh", CHECK])
        .env_remove("COMPOSED_KERNEL_MARK")
        .env("LPOCO_HEALTH_ROOT", root)
        .env("LPOCO_HEALTH_LIB", LIB)
        .env("PATH", path)
        .output()
        .unwrap();
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    String::from_utf8_lossy(&o.stdout).trim().to_string()
}

const MARK: &str = "COMPOSED_KERNEL_MARK='-proven-'\n";

#[test]
fn one_unproven_part_passes_and_is_named() {
    let root = phone("one", MARK, Some("7.3.0-proven-4"), Some(ONE_UNPROVEN));
    let said = run(&root);
    assert!(
        said.starts_with("pass composed-base kernel")
            && said.contains("brought up now: touch")
            && said.contains("int/walleye/proven/v7.3/4"),
        "{said}"
    );
}

#[test]
fn a_root_with_every_part_proven_passes_with_nothing_brought_up() {
    let root = phone("proven", MARK, Some("7.3.0-proven-4"), Some(ALL_PROVEN));
    let said = run(&root);
    assert!(
        said.starts_with("pass composed-base kernel") && !said.contains("brought up now"),
        "{said}"
    );
}

#[test]
fn two_unproven_parts_fail() {
    let root = phone("two", MARK, Some("7.3.0-proven-4"), Some(TWO_UNPROVEN));
    let said = run(&root);
    assert!(
        said.starts_with("fail composed-base kernel")
            && said.contains("more than one unproven")
            && said.contains("touch, modem"),
        "{said}"
    );
}

#[test]
fn a_kernel_line_naming_another_entry_than_the_running_one_fails() {
    let root = phone("other", MARK, Some("7.3.0-proven-5"), Some(ONE_UNPROVEN));
    let said = run(&root);
    assert!(said.starts_with("fail composed-base kernel"), "{said}");
}

#[test]
fn a_release_without_the_mark_fails_and_says_the_mark() {
    let root = phone("nomark", MARK, Some("7.3.0-mainline"), Some(ONE_UNPROVEN));
    let said = run(&root);
    assert!(
        said.starts_with("fail composed-base kernel") && said.contains("-proven-"),
        "{said}"
    );
}

#[test]
fn a_root_with_no_composition_file_fails() {
    let root = phone("nofile", MARK, Some("7.3.0-proven-4"), None);
    let said = run(&root);
    assert!(
        said.starts_with("fail composed-base kernel") && said.contains("no composition"),
        "{said}"
    );
}

#[test]
fn no_release_to_read_is_a_skip_not_known_yet() {
    let root = phone("norelease", MARK, None, Some(ONE_UNPROVEN));
    let said = run(&root);
    assert!(said.starts_with("skip composed-base kernel"), "{said}");
}

#[test]
fn a_phone_that_declares_no_mark_skips_and_says_so() {
    let root = phone("nodecl", "", Some("7.3.0-proven-4"), None);
    let said = run(&root);
    assert!(
        said.starts_with("skip composed-base kernel") && said.contains("composed_kernel_mark"),
        "{said}"
    );
}

/// Walleye's modem part and the userland it needs (lab's parts/modem.toml: needs = ["qcom/modem-userland"]).
#[test]
fn a_part_and_what_only_it_needs_is_one_change_naming_both() {
    let root = phone_of(
        "private",
        &[
            ("core", Some("26"), &[]),
            ("qcom/modem-userland", None, &[]),
            ("modem", None, &["qcom/modem-userland"]),
        ],
    );
    let said = run(&root);
    assert!(
        said.starts_with("pass composed-base kernel")
            && said.contains("brought up now: modem (with qcom/modem-userland)"),
        "{said}"
    );
}

#[test]
fn a_chain_of_needs_that_nothing_else_has_is_one_change() {
    let root = phone_of(
        "chain",
        &[("c", None, &[]), ("b", None, &["c"]), ("a", None, &["b"])],
    );
    let said = run(&root);
    assert!(
        said.starts_with("pass composed-base kernel")
            && said.contains("brought up now: a (with c, b)"),
        "{said}"
    );
}

#[test]
fn two_unproven_parts_that_need_nothing_of_each_other_fail_though_their_needs_are_recorded() {
    let root = phone_of(
        "independent",
        &[
            ("userland", None, &[]),
            ("modem", None, &["userland"]),
            ("nfc", None, &[]),
        ],
    );
    let said = run(&root);
    assert!(
        said.starts_with("fail composed-base kernel")
            && said.contains(
                "more than one unproven part on the base: modem (with userland), nfc (one"
            ),
        "{said}"
    );
}

#[test]
fn a_part_two_unproven_parts_need_is_refused() {
    let root = phone_of(
        "shared",
        &[
            ("userland", None, &[]),
            ("modem", None, &["userland"]),
            ("gps", None, &["userland"]),
        ],
    );
    let said = run(&root);
    assert!(
        said.starts_with("fail composed-base kernel")
            && said.contains("modem (with userland), gps (with userland)"),
        "{said}"
    );
}

#[test]
fn a_part_a_proven_part_needs_is_in_the_base_and_not_counted() {
    let root = phone_of(
        "in-base",
        &[
            ("userland", None, &[]),
            ("modem", Some("61"), &["userland"]),
            ("gps", None, &["userland"]),
        ],
    );
    let said = run(&root);
    assert!(
        said.starts_with("pass composed-base kernel")
            && said.contains(
                "brought up now: gps [in the base already, needed by a proven part: userland]"
            ),
        "{said}"
    );
}

/// A root packed before osfact wrote what each part needs.
#[test]
fn a_root_that_says_nothing_of_its_needs_counts_each_part_and_says_not_known() {
    let composition = "kernel int/walleye/proven/v7.3/4\npart core 26\n\
                       part qcom/modem-userland unproven\npart modem unproven\n";
    let root = phone("no-record", MARK, Some("7.3.0-proven-4"), Some(composition));
    let said = run(&root);
    assert!(
        said.starts_with("fail composed-base kernel")
            && said.contains("qcom/modem-userland, modem")
            && said.contains("not known"),
        "{said}"
    );
}

/// The suite's scripts can be newer than the runner on the phone: an lpoco-health without `brought-up` refuses the
/// word with exit 1 (README, the verdict's table).
#[test]
fn a_runner_that_cannot_say_leaves_each_unproven_part_counted() {
    use std::os::unix::fs::PermissionsExt;
    let parts: &[Part] = &[("userland", None, &[]), ("modem", None, &["userland"])];
    let root = phone_of("old-runner", parts);
    let bin = root.join("bin");
    fs::create_dir_all(&bin).unwrap();
    fs::write(bin.join("lpoco-health"), "#!/bin/sh\nexit 1\n").unwrap();
    fs::set_permissions(bin.join("lpoco-health"), fs::Permissions::from_mode(0o755)).unwrap();
    let said = run_on(&root, &path_before(&bin));
    assert!(
        said.starts_with("fail composed-base kernel")
            && said.contains("userland modem")
            && said.contains("not known"),
        "{said}"
    );
}
