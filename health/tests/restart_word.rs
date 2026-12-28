//! `lpoco-health restart-word check`, the proof of the commons part `boot/restart-word`: the program that gives the
//! restart its word is in the root and executable. It is not run: only a phone shows that the word reaches its
//! bootloader.
//!
//! Where each expected value comes from (a check names its source):
//! `/usr/bin/restart2`: our two recipes (packaging/restart2/APKBUILD, packaging/deb/lpoco-restart2.nfpm.yaml);
//! the composition's line, `part NAME RUN|unproven`: `osfact::pack::composition_text`, which writes it here.

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;

const PART: &str = "boot/restart-word";
const PROGRAM: &str = "usr/bin/restart2";

/// A made-up root: `composed` says whether its composition names the part, `program` the mode of `/usr/bin/restart2`
/// where it has one.
fn root(name: &str, composed: bool, program: Option<u32>) -> PathBuf {
    let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("restart-word-{name}"));
    let _ = fs::remove_dir_all(&root);
    let put = |path: &str, text: &str| {
        let at = root.join(path);
        fs::create_dir_all(at.parent().unwrap()).unwrap();
        fs::write(&at, text).unwrap();
        at
    };
    let parts = [(PART.to_string(), None)];
    let parts = if composed { &parts[..] } else { &[] };
    let composition = osfact::pack::composition_text("v7.3", parts).unwrap();
    put(osfact::pack::COMPOSITION_PATH, &composition);
    if let Some(mode) = program {
        let at = put(PROGRAM, "not run\n");
        fs::set_permissions(at, fs::Permissions::from_mode(mode)).unwrap();
    }
    root
}

/// The check's lines on that root.
fn check(root: &Path) -> String {
    let out = Command::new(env!("CARGO_BIN_EXE_lpoco-health"))
        .args(["restart-word", "check"])
        .env("LPOCO_HEALTH_ROOT", root)
        .output()
        .expect("lpoco-health runs");
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap()
}

#[test]
fn the_program_there_and_executable_passes() {
    for (name, composed) in [("composed", true), ("not-composed", false)] {
        let said = check(&root(name, composed, Some(0o755)));
        assert!(said.starts_with("pass restart-word fastboot "), "{said}");
    }
}

#[test]
fn a_program_that_cannot_be_executed_fails() {
    let said = check(&root("mode", true, Some(0o644)));
    assert!(said.starts_with("fail restart-word fastboot "), "{said}");
}

#[test]
fn a_root_composed_with_the_part_and_without_the_program_fails() {
    let said = check(&root("missing", true, None));
    assert!(said.starts_with("fail restart-word fastboot "), "{said}");
}

#[test]
fn a_root_with_neither_is_not_measured() {
    let said = check(&root("neither", false, None));
    assert!(said.starts_with("skip restart-word fastboot "), "{said}");
}

/// The judge reads the part's `health` ids in the report: the part names the test this check says.
#[test]
fn the_part_names_the_test_the_check_says() {
    let file = Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("../parts/{PART}.toml"));
    let part = osfact::part::read(&fs::read_to_string(&file).expect("the part")).expect("reads");
    let said = check(&root("id", true, Some(0o755)));
    assert_eq!(
        part.health,
        [said.split(' ').nth(1).expect("the line names its test")]
    );
}
