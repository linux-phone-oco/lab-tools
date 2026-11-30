// SPDX-License-Identifier: MIT OR Apache-2.0
//! The proof of item osfact-ramdisk-from-parts: the ramdisk of an image is generated from the listed parts' early
//! modules and files, not made by hand per combination of parts. The display part and the NFC part (with the core
//! part's base) give the cpio spec and the module list the hand-made display-and-NFC ramdisk had.
//!
//! Where each expected value comes from (a check names its source):
//! the hand spec: tests/fixtures/ramdisk/hand-display-nfc.spec, captured from google-walleye-lab
//!   build/initramfs-osfact-display-nfc/spec at its origin/main 7f803bd6 (2026-11-30);
//! the hand module list: tests/fixtures/ramdisk/hand-display-modules.list, captured from walleye-build
//!   osfact-display-nfc/late/display-modules.list (the file the hand ramdisk's display-load reads);
//! the spec's line shapes: the kernel's gen_init_cpio (dir, nod, file, slink), read by lpoco-bringup's initramfs.rs;
//! the parts: tests/fixtures/ramdisk/walleye/parts, written from those two captures.

use osfact::distro;
use osfact::ramdisk::{self, Ramdisk};
use osfact::tree::{self, Roots};
use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures")
}

/// The ramdisk the parts `named` make, composed with the shared distribution.
fn composed(named: &[&str]) -> Result<Ramdisk, Vec<String>> {
    let loaded = tree::load(&Roots {
        device: Some(fixtures().join("ramdisk/walleye")),
        distro: None,
        commons: None,
    })
    .expect("the parts read");
    let alpine =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("distributions/alpine/distribution.toml");
    let profile = distro::read(&fs::read_to_string(alpine).unwrap()).unwrap();
    let named: Vec<String> = named.iter().map(|n| n.to_string()).collect();
    osfact::compose::image(profile, &loaded, &named).map(|i| i.ramdisk)
}

fn capture(name: &str) -> String {
    fs::read_to_string(fixtures().join("ramdisk").join(name)).unwrap()
}

/// The kernel release of the hand module list (the one its insmod lines name).
fn hand_release(list: &str) -> String {
    list.lines()
        .next()
        .and_then(|l| l.strip_prefix("insmod /lib/modules/"))
        .and_then(|r| r.split('/').next())
        .expect("the hand list names a release")
        .to_string()
}

fn lines(text: &str) -> BTreeSet<String> {
    text.lines().map(String::from).collect()
}

/// The hand specs name the list `/display-modules.list`; the generated one has the neutral name.
fn neutral(spec: &str) -> String {
    spec.replace("display-modules.list", "early-modules.list")
}

#[test]
fn the_core_and_display_parts_generate_the_hand_display_ramdisks_spec_and_list() {
    let hand_list = capture("hand-display-modules.list");
    let release = hand_release(&hand_list);
    let spec = capture("hand-display.spec");
    // the hand spec's own release is the one of its build; the list's is another build's: both are replaced by one
    let spec_release = spec
        .lines()
        .find_map(|l| l.strip_prefix("dir /lib/modules/"))
        .and_then(|r| r.split(' ').next())
        .map(|p| p.split('/').next().unwrap().to_string())
        .expect("the hand spec has a module directory");
    let made = ramdisk::generate(&composed(&["core", "display"]).expect("composes"), &release)
        .expect("generates");

    let want = lines(&neutral(&spec).replace(&spec_release, &release));
    let got = lines(&made.spec);
    assert_eq!(
        got.difference(&want).collect::<Vec<_>>(),
        Vec::<&String>::new(),
        "lines the hand spec lacks"
    );
    assert_eq!(
        want.difference(&got).collect::<Vec<_>>(),
        Vec::<&String>::new(),
        "lines the generated spec lacks"
    );
    assert_eq!(
        made.list, hand_list,
        "the module list, in the hand list's order"
    );
}

#[test]
fn adding_the_nfc_part_adds_only_its_one_file() {
    let release = "7.3.0-test";
    let display = ramdisk::generate(&composed(&["core", "display"]).unwrap(), release).unwrap();
    let both = ramdisk::generate(&composed(&["core", "display", "nfc"]).unwrap(), release).unwrap();
    // the hand display-and-NFC spec holds the display spec's lines (but the module files, which its late step adds)
    // and the NFC part's one more, which is all the NFC part adds here as well
    let hand_both = capture("hand-display-nfc.spec");
    let hand_display = capture("hand-display.spec");
    let only_nfc: Vec<String> = lines(&hand_both)
        .difference(&lines(&hand_display))
        .filter(|l| !l.contains("lib/modules"))
        .cloned()
        .collect();
    assert_eq!(
        only_nfc,
        vec!["file /bin/walleye-nfc-up walleye-nfc-up 755 0 0".to_string()]
    );
    let added: Vec<String> = lines(&both.spec)
        .difference(&lines(&display.spec))
        .cloned()
        .collect();
    assert_eq!(added, only_nfc);
    assert_eq!(both.list, display.list);
}

#[test]
fn every_directory_is_made_before_what_is_in_it() {
    let made = ramdisk::generate(
        &composed(&["core", "display", "nfc"]).unwrap(),
        "7.3.0-test",
    )
    .unwrap();
    let mut seen: BTreeSet<&str> = BTreeSet::new();
    for line in made.spec.lines() {
        let f: Vec<&str> = line.split_whitespace().collect();
        if f[0] == "dir" {
            seen.insert(f[1]);
        } else if let Some((parent, _)) = f[1].rsplit_once('/') {
            assert!(
                parent.is_empty() || seen.contains(parent),
                "{line}: its directory {parent} is not made yet"
            );
        }
    }
}

#[test]
fn a_part_without_early_modules_adds_no_list_and_no_module_directory() {
    let made = ramdisk::generate(&composed(&["core"]).unwrap(), "7.3.0-test").unwrap();
    assert_eq!(made.list, "");
    assert!(!made.spec.contains("early-modules.list"));
    assert!(!made.spec.contains("/lib/modules/"));
}

#[test]
fn a_module_wanted_by_two_parts_is_loaded_once_where_the_first_part_puts_it() {
    let image = composed(&["core", "display", "nfc"]).unwrap();
    let one = image.modules.len();
    let mut twice = image.clone();
    twice.modules.extend(image.modules.clone());
    let made = ramdisk::generate(&twice, "7.3.0-test").unwrap();
    assert_eq!(made.list.lines().count(), one);
}

#[test]
fn a_ramdisk_path_set_two_ways_by_two_parts_is_refused_naming_both() {
    let dir = std::env::temp_dir().join(format!("osfact-ramdisk-{}", std::process::id()));
    let parts = dir.join("parts");
    fs::create_dir_all(&parts).unwrap();
    let part = |from: &str| {
        format!("for = \"x\"\n[ramdisk]\nfile = [{{ path = \"bin/tool\", from = \"{from}\" }}]\n")
    };
    fs::write(parts.join("one.toml"), part("tool-a")).unwrap();
    fs::write(parts.join("two.toml"), part("tool-b")).unwrap();
    let loaded = tree::load(&Roots {
        device: Some(dir.clone()),
        distro: None,
        commons: None,
    })
    .unwrap();
    let alpine =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("distributions/alpine/distribution.toml");
    let profile = distro::read(&fs::read_to_string(alpine).unwrap()).unwrap();
    let refused = osfact::compose::image(profile, &loaded, &["one".into(), "two".into()])
        .expect_err("two sources for one path");
    fs::remove_dir_all(&dir).ok();
    let said = refused.join("\n");
    assert!(
        said.contains("bin/tool") && said.contains("part one") && said.contains("part two"),
        "{said}"
    );
}

#[test]
fn a_module_that_leaves_the_modules_folder_or_is_no_module_is_refused() {
    for bad in ["../x.ko", "/abs/x.ko", "kernel/x.txt", "", "kernel//x.ko"] {
        let r = Ramdisk {
            modules: vec![bad.to_string()],
            ..Ramdisk::default()
        };
        assert!(
            ramdisk::generate(&r, "7.3.0-test").is_err(),
            "{bad:?} was accepted"
        );
    }
}

#[test]
fn the_command_writes_the_spec_and_the_list_the_library_makes() {
    let out = std::env::temp_dir().join(format!("osfact-ramdisk-cmd-{}", std::process::id()));
    let run = std::process::Command::new(env!("CARGO_BIN_EXE_osfact"))
        .args([
            "ramdisk",
            "now",
            "--release",
            "7.3.0-test",
            "--with",
            "core,display,nfc",
        ])
        .arg("--device")
        .arg(fixtures().join("ramdisk/walleye/device.toml"))
        .arg("--distro")
        .arg(Path::new(env!("CARGO_MANIFEST_DIR")).join("distributions/alpine/distribution.toml"))
        .arg("--out")
        .arg(&out)
        .output()
        .unwrap();
    assert!(
        run.status.success(),
        "{}",
        String::from_utf8_lossy(&run.stderr)
    );
    let want = ramdisk::generate(
        &composed(&["core", "display", "nfc"]).unwrap(),
        "7.3.0-test",
    )
    .unwrap();
    assert_eq!(
        fs::read_to_string(out.join("ramdisk.spec")).unwrap(),
        want.spec
    );
    assert_eq!(
        fs::read_to_string(out.join("early-modules.list")).unwrap(),
        want.list
    );
    fs::remove_dir_all(&out).ok();
    // without the release it refuses naming the flag
    let run = std::process::Command::new(env!("CARGO_BIN_EXE_osfact"))
        .args(["ramdisk", "now", "--with", "core"])
        .output()
        .unwrap();
    assert!(!run.status.success());
}

#[test]
fn compose_refuses_what_the_spec_cannot_hold_naming_the_part() {
    let dir = std::env::temp_dir().join(format!("osfact-ramdisk-bad-{}", std::process::id()));
    fs::create_dir_all(dir.join("parts")).unwrap();
    for (name, body) in [
        ("up", "modules = [\"kernel/../x.ko\"]"),
        ("fixed", "file = [{ path = \"dev/null\", from = \"n\" }]"),
        (
            "mode",
            "file = [{ path = \"bin/t\", from = \"t\", mode = 0o17777 }]",
        ),
        (
            "list",
            "file = [{ path = \"early-modules.list\", from = \"l\" }]",
        ),
    ] {
        fs::write(
            dir.join("parts").join(format!("{name}.toml")),
            format!("for = \"x\"\n[ramdisk]\n{body}\n"),
        )
        .unwrap();
    }
    let alpine =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("distributions/alpine/distribution.toml");
    for name in ["up", "fixed", "mode", "list"] {
        let loaded = tree::load(&Roots {
            device: Some(dir.clone()),
            distro: None,
            commons: None,
        })
        .unwrap();
        let profile = distro::read(&fs::read_to_string(&alpine).unwrap()).unwrap();
        let said = osfact::compose::image(profile, &loaded, &[name.to_string()])
            .expect_err(name)
            .join("\n");
        assert!(said.contains(&format!("part {name}")), "{name}: {said}");
    }
    fs::remove_dir_all(&dir).ok();
}

#[test]
fn the_command_without_a_release_says_so() {
    let run = std::process::Command::new(env!("CARGO_BIN_EXE_osfact"))
        .args(["ramdisk", "now", "--out", "/nonexistent-out"])
        .output()
        .unwrap();
    assert!(String::from_utf8_lossy(&run.stderr).contains("--release"));
}
