//! `[boot] fall_back`: where a start that gives up sends the phone - `restart`, as when not declared, or the
//! `bootloader` by that word, so a default boot that failed is not started again in a circle.

use sha2::{Digest, Sha256};
use std::fs;
use std::path::PathBuf;
use std::process::{Command, Output};

/// walleye's manifest with a [[boot.start]] table whose program restarts the phone when it ends.
const DEVICE: &str = include_str!("fixtures/start/device.toml");

fn folder(name: &str) -> PathBuf {
    let d = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("fall-back-{name}"));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    d
}

/// The fixture with these lines added to its `[boot]`.
fn with(boot_lines: &str) -> String {
    let with = DEVICE.replace("\n[boot]\n", &format!("\n[boot]\n{boot_lines}"));
    assert!(boot_lines.is_empty() || with != DEVICE);
    with
}

fn run_init(name: &str, device: &str) -> Output {
    let p = folder(name).join("device.toml");
    fs::write(&p, device).unwrap();
    Command::new(env!("CARGO_BIN_EXE_lpoco-bringup"))
        .args(["initramfs", "init", "--device"])
        .arg(&p)
        .output()
        .unwrap()
}

fn init(name: &str, device: &str) -> String {
    let o = run_init(name, device);
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    String::from_utf8(o.stdout).unwrap()
}

fn sha256(text: &str) -> String {
    Sha256::digest(text)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// The sha256 of the fixture's init, without and with a hand-over, as the generator made it before the key existed
/// (lab-tools fe56d194); a deliberate change of the init's template moves them.
const BEFORE: [(&str, &str); 2] = [
    (
        "",
        "8fe14ffc9b9d8c1fd9422a1f7da56f047da2b547b4d36c7a914b7955b4ae8c23",
    ),
    (
        "hand_over = true\n",
        "42eac6b170b00a7168d1b2b4887e9b805cd665056d3de41b02c822befac705f3",
    ),
];

#[test]
fn with_no_fall_back_or_a_plain_one_the_init_is_byte_for_byte_the_one_it_was() {
    for (lines, before) in BEFORE {
        assert_eq!(sha256(&init("absent", &with(lines))), before, "{lines:?}");
        let restart = format!("{lines}fall_back = \"restart\"\n");
        assert_eq!(sha256(&init("restart", &with(&restart))), before);
    }
}

#[test]
fn a_fall_back_is_restart_or_bootloader_and_another_word_is_refused_naming_it() {
    for word in ["restart", "bootloader"] {
        let o = run_init(word, &with(&format!("fall_back = \"{word}\"\n")));
        assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    }
    for word in ["recovery", "Bootloader", ""] {
        let o = run_init("wrong", &with(&format!("fall_back = \"{word}\"\n")));
        let e = String::from_utf8_lossy(&o.stderr);
        assert!(!o.status.success(), "{word:?} was accepted");
        assert!(e.contains(&format!("unknown variant `{word}`")), "{e}");
        assert!(e.contains("fall_back"), "{e}");
    }
}
