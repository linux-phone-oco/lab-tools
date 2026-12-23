//! A declaration whose [install] image-install does not read, or that no plan can be made from, is refused by the
//! commands that read it, before anything is built (`check`) and before a plan is written (`plan`). A misspelled key
//! of the way back is the case: read in silence, it would leave a device with a way back nothing confirms. osfact
//! reads none of [install]: a lab that wants the refusal before a build asks `image-install check` first.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

const FIXTURE: &str = include_str!("fixtures/google-walleye/device.toml");

/// The walleye fixture, its text changed by `change`, in a folder of its own.
fn declared(name: &str, change: impl Fn(&str) -> String) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("install-refused-{name}"));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("scratch");
    let changed = change(FIXTURE);
    assert_ne!(changed, FIXTURE, "the fixture's line moved");
    fs::write(dir.join("device.toml"), changed).expect("write");
    dir
}

/// Runs `image-install ARGS --device device.toml` in `dir`; refused with status 2, nothing said before the refusal:
/// what was said on stderr.
fn refused(dir: &Path, args: &[&str]) -> String {
    let run = Command::new(env!("CARGO_BIN_EXE_image-install"))
        .current_dir(dir)
        .args(args)
        .args(["--device", "device.toml"])
        .output()
        .expect("image-install runs");
    let said = String::from_utf8_lossy(&run.stderr).into_owned();
    assert_eq!(run.status.code(), Some(2), "{args:?}: {said}");
    assert_eq!(
        String::from_utf8_lossy(&run.stdout),
        "",
        "{args:?} said something before it refused"
    );
    said
}

#[test]
fn check_and_plan_refuse_a_misspelled_way_back_key_and_nothing_is_written() {
    let dir = declared("misspelled", |t| t.replace("back_on =", "back_onn ="));
    fs::write(
        dir.join("image-set.json"),
        serde_json::json!({
            "version": 2, "compatible": "google-walleye", "arch": "aarch64", "made_by": "osfact",
            "may_not_be_passed_on": [],
            "files": [{"name": "boot", "filename": "boot.img", "format": "android-bootimg", "size": 1,
                       "sha256": "0".repeat(64)}],
        })
        .to_string(),
    )
    .expect("a set");
    for args in [
        &["check"][..],
        &["plan", "now", "--set", "image-set.json"][..],
    ] {
        let said = refused(&dir, args);
        assert!(said.contains("unknown field `back_onn`"), "{said}");
    }
    assert!(!dir.join("install.toml").exists(), "plan wrote");
}

/// The declaration reads, and no plan can be made of it: that too is refused before anything is built.
#[test]
fn check_refuses_a_declaration_no_plan_can_be_made_from() {
    let dir = declared("noplan", |t| {
        t.replace("command = \"sync; echo b > /proc/sysrq-trigger\"", "")
    });
    let said = refused(&dir, &["check"]);
    assert!(
        said.contains("[install.way_back] declares no command"),
        "{said}"
    );
}
