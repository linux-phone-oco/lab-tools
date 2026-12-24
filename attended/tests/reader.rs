//! A lab pins lpoco-attended alone (item attended-reexports-the-manifest): device.toml and a boot image are read
//! through `lpoco_attended::manifest` and `lpoco_attended::osfact`, the readers this library is built with. The
//! procedure is the real example (examples/reader.rs), whose one dependency is pointed at this checkout; what it
//! reads is compared with what lpoco-manifest, named directly, reads of the same text.
//!
//! The device.toml is walleye's `[device]` and `[boot]` (tests/fixtures/SOURCES.md), with `hand_over` added as
//! walleye's Debian tool adds it (google-walleye-lab tools/walleye-debian-root/src/ramdisk.rs): the key the lab's
//! second pin, lpoco-manifest 0.70.1, refuses.

mod common;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Output;

const WALLEYE: &str = include_str!("fixtures/walleye-device-boot.toml");

/// The fixture with `line` written into its `[boot]`.
fn with_boot_key(line: &str) -> String {
    let with = WALLEYE.replace("[boot]\n", &format!("[boot]\n{line}\n"));
    assert_ne!(with, WALLEYE, "the fixture has no [boot]");
    with
}

/// A lab's folder: its device.toml, and examples/reader.rs as `script` with its git dependency pointed here.
fn lab(script: &str, device: &str) -> (PathBuf, PathBuf) {
    let dir = std::env::temp_dir().join(format!("lpoco-{script}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("device.toml"), device).unwrap();
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let example = fs::read_to_string(root.join("examples/reader.rs")).unwrap();
    let git = example
        .lines()
        .find(|l| l.starts_with("//! lpoco-attended = { git"))
        .expect("the example depends on lpoco-attended by git tag");
    let local = format!("//! lpoco-attended = {{ path = \"{}\" }}", root.display());
    let file = dir.join(format!("{script}.rs"));
    fs::write(&file, example.replace(git, &local)).unwrap();
    (dir, file)
}

fn run(dir: &Path, file: &Path) -> Output {
    common::quiet("rust-script")
        .arg(file)
        .current_dir(dir)
        .output()
        .expect("rust-script is on the lab machine")
}

fn said(o: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr)
    )
}

/// The package rust-script made of `file`: the lab's steps crate, one dependency and its lock.
fn package_of(file: &Path) -> PathBuf {
    let o = common::quiet("rust-script")
        .arg("--package")
        .arg(file)
        .output()
        .unwrap();
    assert!(o.status.success(), "{}", said(&o));
    PathBuf::from(String::from_utf8(o.stdout).unwrap().trim())
}

/// The sources a lock takes the package `name` from, one line each.
fn locked(lock: &str, name: &str) -> Vec<String> {
    let lock: toml::Table = lock.parse().unwrap();
    lock["package"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|p| p["name"].as_str() == Some(name))
        .map(|p| format!("{} {}", p["version"], p.get("source").unwrap_or(&p["name"])))
        .collect()
}

#[test]
fn a_procedure_with_one_dependency_reads_device_toml_as_lpoco_manifest_does() {
    let device = with_boot_key("hand_over = true");
    let (dir, file) = lab("reader", &device);
    let o = run(&dir, &file);
    assert!(o.status.success(), "{}", said(&o));

    let direct = lpoco_manifest::Manifest::parse(&device).unwrap();
    let boot = direct.boot.clone().unwrap();
    assert!(boot.hand_over);
    let want = format!("[boot] as read: {boot:?}");
    assert!(said(&o).contains(&want), "no '{want}' in:\n{}", said(&o));
    assert!(said(&o).contains("ramdisk read back: stand-in ramdisk"));

    // the re-export is that reader, not another of the same name: the values are of one type, and equal
    let through: lpoco_manifest::Manifest =
        lpoco_attended::manifest::Manifest::parse(&device).unwrap();
    assert_eq!(through, direct);
    let alone: lpoco_manifest::Boot =
        lpoco_attended::osfact::boot::Boot::from_declaration(&device).unwrap();
    assert_eq!(alone, boot);

    // the lab's build holds one of each, however it is reached
    let lock = fs::read_to_string(package_of(&file).join("Cargo.lock")).unwrap();
    for name in ["lpoco-manifest", "osfact"] {
        let found = locked(&lock, name);
        assert_eq!(found.len(), 1, "{name} in the lab's Cargo.lock: {found:?}");
    }
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_key_the_bundled_reader_does_not_know_is_refused_in_the_readers_own_words() {
    let device = with_boot_key("no_such_key = 1");
    let words = lpoco_manifest::Manifest::parse(&device).unwrap_err();
    assert!(words.contains("no_such_key"), "{words}");
    assert_eq!(
        lpoco_attended::manifest::Manifest::parse(&device).unwrap_err(),
        words
    );
    let (dir, file) = lab("reader_refused", &device);
    let o = run(&dir, &file);
    assert_eq!(o.status.code(), Some(2), "{}", said(&o));
    assert!(said(&o).contains(&words), "{}", said(&o));
    let _ = fs::remove_dir_all(&dir);
}
