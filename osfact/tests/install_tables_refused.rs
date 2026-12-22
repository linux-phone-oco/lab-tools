//! Every command that reads a device's declaration refuses one whose [install] osfact does not read, whether it
//! makes images or installs them: the making side reads none of [install] and names nothing that does
//! (tests/maker_knows_no_device.rs), so the command reads it too. A misspelled key of the way back is the case:
//! read in silence, it would leave a device with a way back nothing confirms.

mod common;

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

fn fixtures() -> PathBuf {
    common::manifest().join("tests/fixtures")
}

/// The walleye fixture beside its parts, its text changed by `change`, in a folder of its own.
fn declared(name: &str, change: impl Fn(&str) -> String) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("install-refused-{name}"));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(dir.join("root")).expect("scratch");
    let fixture = fs::read_to_string(fixtures().join("google-walleye/device.toml")).expect("read");
    let changed = change(&fixture);
    assert_ne!(changed, fixture, "the fixture's line moved");
    fs::write(dir.join("device.toml"), changed).expect("write");
    let parts = fixtures().join("google-walleye/parts");
    std::os::unix::fs::symlink(parts, dir.join("parts")).expect("parts");
    dir
}

fn misspelled(name: &str) -> PathBuf {
    declared(name, |t| t.replace("back_on =", "back_onn ="))
}

/// Runs `osfact ARGS --device device.toml` in `dir`, with the distribution and the commons the fixture composes with
/// when `composing`; refused with status 2, nothing said before the refusal: what was said on stderr.
fn refused(dir: &Path, args: &[&str], composing: bool) -> String {
    let mut command = Command::new(env!("CARGO_BIN_EXE_osfact"));
    command.current_dir(dir).args(args);
    command.args(["--device", "device.toml"]);
    if composing {
        command.arg("--distro").arg(common::alpine_file());
        command.arg("--commons").arg(fixtures().join("commons"));
    }
    let run = command.output().expect("osfact runs");
    let said = String::from_utf8_lossy(&run.stderr).into_owned();
    assert_eq!(run.status.code(), Some(2), "{args:?}: {said}");
    assert_eq!(
        String::from_utf8_lossy(&run.stdout),
        "",
        "{args:?} said something before it refused"
    );
    said
}

fn names_the_key(said: &str) {
    assert!(
        said.contains("device.toml: the declaration:") && said.contains("unknown field `back_onn`"),
        "{said}"
    );
}

#[test]
fn check_refuses_a_misspelled_way_back_key() {
    let dir = misspelled("check");
    names_the_key(&refused(&dir, &["check"], false));
}

#[test]
fn compose_refuses_a_misspelled_way_back_key() {
    let dir = misspelled("compose");
    names_the_key(&refused(&dir, &["compose", "--format", "json"], true));
}

#[test]
fn verify_refuses_a_misspelled_way_back_key() {
    let dir = misspelled("verify");
    names_the_key(&refused(&dir, &["verify", "--root", "root"], true));
}

#[test]
fn ramdisk_refuses_a_misspelled_way_back_key_and_writes_nothing() {
    let dir = misspelled("ramdisk");
    let args = ["ramdisk", "now", "--release", "7.3.0", "--out", "out"];
    names_the_key(&refused(&dir, &args, true));
    assert!(!dir.join("out").exists(), "ramdisk wrote");
}

/// A dry run says every stage it would run, so a refusal before which nothing is said is one before any build.
#[test]
fn pack_refuses_a_misspelled_way_back_key_before_anything_is_built() {
    let dir = misspelled("pack");
    let args = [
        "pack",
        "now",
        "--built",
        "built",
        "--out",
        "out",
        "--dry-run",
    ];
    names_the_key(&refused(&dir, &args, true));
}

/// The declaration reads, and no plan can be made of it: that too is refused before anything is built.
#[test]
fn pack_refuses_a_declaration_no_plan_can_be_made_from_before_anything_is_built() {
    let dir = declared("noplan", |t| {
        t.replace("command = \"sync; echo b > /proc/sysrq-trigger\"", "")
    });
    let args = [
        "pack",
        "now",
        "--built",
        "built",
        "--out",
        "out",
        "--dry-run",
    ];
    let said = refused(&dir, &args, true);
    assert!(
        said.contains("[install.way_back] declares no command"),
        "{said}"
    );
}
