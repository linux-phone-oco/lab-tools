//! The proof of item osfact-image-says-its-composition: an image composed from parts with and without proving runs
//! says what it composes in the root, in the file walleye's composed-base check reads.
//!
//! Where each expected value comes from (a check names its source):
//! the file's shape: the check lab-tools health/suite/checks/base/96-composed-base.sh (lifted from google-walleye-lab
//!   tests/health/base/composed-base.sh, 2026-12-01), and docs decision 2026-12-01-bringup-on-the-composed-base point 2:
//!   a line `kernel TAG` and one `part NAME RUN|unproven` per composed part, composed order;
//! the kernel tag: `[layer.kernel] tag` of tests/fixtures/google-walleye/device.toml;
//! the check's verdicts: its own text - one unproven part passes ("brought up now"), two fail, a release without
//!   `-proven-N` or with another N than the tag's fails;
//! the output line of a check: health/suite/lib.sh `say`: `RESULT TEST COMPONENT DETAIL`.

mod common;

use osfact::brought_up;
use osfact::pack::{self, ImageRequest};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures")
}

fn scratch(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("osfact-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).expect("scratch");
    d
}

/// A device folder: walleye's declaration and the named parts, each `(name, proven run or none)`.
fn device_with(dir: &Path, parts: &[(&str, Option<&str>)]) -> PathBuf {
    fs::create_dir_all(dir.join("parts")).expect("parts");
    fs::copy(
        fixtures().join("google-walleye/device.toml"),
        dir.join("device.toml"),
    )
    .expect("device.toml");
    for (name, run) in parts {
        let proven = run
            .map(|r| format!("proven = \"{r}\"\n"))
            .unwrap_or_default();
        fs::write(
            dir.join("parts").join(format!("{name}.toml")),
            format!("for = \"{name}, a part of the test\"\n{proven}"),
        )
        .expect("part");
    }
    dir.join("device.toml")
}

fn composed(device: &Path, with: &[&str]) -> osfact::compose::Image {
    pack::compose_image(&ImageRequest {
        device_file: device.to_path_buf(),
        distro_file: common::alpine_file(),
        commons: None,
        with: with.iter().map(|s| s.to_string()).collect(),
    })
    .expect("composes")
}

/// The check run on a root holding `composition` and the kernel release `rel`; its one line.
fn check(dir: &Path, composition: &str, rel: &str) -> String {
    let root = dir.join("root");
    fs::create_dir_all(root.join("usr/share/osfact")).expect("dirs");
    fs::create_dir_all(root.join("proc/sys/kernel")).expect("dirs");
    fs::write(root.join(pack::COMPOSITION_PATH), composition).expect("composition");
    fs::write(root.join("proc/sys/kernel/osrelease"), format!("{rel}\n")).expect("release");
    let out = Command::new("sh")
        .arg(
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../health/suite/checks/base/96-composed-base.sh"),
        )
        .env("COMPOSED_KERNEL_MARK", "-proven-")
        .env(
            "LPOCO_HEALTH_LIB",
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../health/suite/lib.sh"),
        )
        .env("LPOCO_HEALTH_ROOT", &root)
        .output()
        .expect("sh runs");
    assert!(out.status.success(), "the check ended badly");
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

const TAG: &str = "topic/pmic-wdt-wake-in-suspend";

#[test]
fn the_composition_names_the_kernel_and_each_part_in_composed_order_with_its_run() {
    let dir = scratch("composition-lines");
    let device = device_with(
        &dir,
        &[
            ("display", Some("run-19")),
            ("core", Some("run-3")),
            ("touch", None),
        ],
    );
    let image = composed(&device, &["touch"]);
    let text = pack::composition_text(TAG, &image.proving).expect("text");
    assert_eq!(
        text,
        format!("kernel {TAG}\npart core run-3\npart display run-19\npart touch unproven\n")
    );
}

#[test]
fn an_unproven_part_the_image_does_not_name_is_not_in_the_composition() {
    let dir = scratch("composition-unnamed");
    let device = device_with(&dir, &[("core", Some("run-3")), ("touch", None)]);
    let text = pack::composition_text(TAG, &composed(&device, &[]).proving).expect("text");
    assert_eq!(text, format!("kernel {TAG}\npart core run-3\n"));
}

#[test]
fn a_run_that_is_not_one_word_is_refused_naming_the_part() {
    let err = pack::composition_text(TAG, &[("core".into(), Some("run 3".into()))]).unwrap_err();
    assert!(
        err.contains("part core") && err.contains("one word"),
        "{err}"
    );
    let err = pack::composition_text(TAG, &[("core".into(), Some("unproven".into()))]).unwrap_err();
    assert!(err.contains("part core"), "{err}");
}

#[test]
fn the_composed_base_check_passes_with_one_unproven_part_and_fails_with_two() {
    let dir = scratch("composition-check");
    let tag = "int/walleye/proven/v7.3/4";
    let release = "7.3.0-proven-4";
    let one = device_with(
        &dir.join("one"),
        &[("core", Some("run-3")), ("touch", None)],
    );
    let text = pack::composition_text(tag, &composed(&one, &["touch"]).proving).expect("text");
    let said = check(&dir.join("one"), &text, release);
    assert!(
        said.starts_with("pass composed-base kernel") && said.contains("brought up now: touch"),
        "{said}"
    );
    let two = device_with(
        &dir.join("two"),
        &[("core", Some("run-3")), ("touch", None), ("modem", None)],
    );
    let text =
        pack::composition_text(tag, &composed(&two, &["touch", "modem"]).proving).expect("text");
    let said = check(&dir.join("two"), &text, release);
    assert!(
        said.starts_with("fail composed-base kernel") && said.contains("more than one unproven"),
        "{said}"
    );
}

/// The pack's two files of an image of a proven `core`, a `modem` that needs its `userland`, and an `nfc` alone.
fn packed(dir: &Path, with: &[&str]) -> (String, String) {
    let device = device_with(
        dir,
        &[
            ("core", Some("run-3")),
            ("userland", None),
            ("modem", None),
            ("nfc", None),
        ],
    );
    let modem = dir.join("parts/modem.toml");
    let text = fs::read_to_string(&modem).expect("part");
    fs::write(&modem, format!("{text}needs = [\"userland\"]\n")).expect("part");
    let mut image = composed(&device, with);
    pack::add_composition(&mut image, Some(TAG)).expect("added");
    let file = |path: &str| {
        image
            .profile
            .file
            .iter()
            .find(|f| f.path == path)
            .unwrap_or_else(|| panic!("the pack writes {path}"))
            .content
            .clone()
    };
    (file(pack::COMPOSITION_PATH), file(brought_up::NEEDS_PATH))
}

/// Docs item composed-base-counts-a-part-once: the record of what each part needs stands beside the composition, whose
/// own lines stay as they are, and from the two a part and what only it needs are one change.
#[test]
fn the_pack_writes_what_each_part_needs_and_a_part_with_its_own_needs_is_one_change() {
    let (composition, needs) = packed(&scratch("composition-needs"), &["modem"]);
    assert_eq!(
        composition,
        format!("kernel {TAG}\npart core run-3\npart userland unproven\npart modem unproven\n")
    );
    assert_eq!(needs, "core\nuserland\nmodem userland\n");
    let up = brought_up::read(&composition, &needs);
    assert_eq!(up.to_string(), "modem (with userland)");
    assert!(up.needs_known);
    assert_eq!(up.changes.len(), 1);

    let (composition, needs) = packed(&scratch("composition-needs-two"), &["modem", "nfc"]);
    let up = brought_up::read(&composition, &needs);
    // the changes stand in the composed order of the parts on top: needs first, then name
    assert_eq!(up.to_string(), "nfc, modem (with userland)");
    assert_eq!(up.changes.len(), 2);
}

/// Never a guess: a record that is not there, or says nothing of one of the parts, leaves every unproven part counted.
#[test]
fn needs_that_are_not_recorded_for_every_part_are_not_known() {
    let (composition, needs) = packed(&scratch("composition-needs-unknown"), &["modem"]);
    for record in ["", &needs.replace("core\n", "")] {
        let up = brought_up::read(&composition, record);
        assert!(!up.needs_known, "{record:?}");
        assert_eq!(up.to_string(), "userland, modem", "{record:?}");
    }
}

/// A loop composing refuses has no part on top: from a record that holds one anyway, each part of it is counted.
#[test]
fn parts_that_need_each_other_are_each_counted() {
    let composition = format!("kernel {TAG}\npart a unproven\npart b unproven\n");
    let up = brought_up::read(&composition, "a b\nb a\n");
    assert_eq!(up.to_string(), "a, b");
}

#[test]
fn a_root_whose_kernel_line_names_another_proven_list_entry_fails_the_check() {
    let dir = scratch("composition-kernel");
    let device = device_with(&dir, &[("core", Some("run-3"))]);
    let text = pack::composition_text("int/walleye/proven/v7.3/3", &composed(&device, &[]).proving)
        .expect("text");
    let said = check(&dir, &text, "7.3.0-proven-4");
    assert!(said.starts_with("fail composed-base kernel"), "{said}");
}

#[test]
fn the_pack_says_it_writes_the_composition_into_the_root() {
    let dir = scratch("composition-pack");
    let device = device_with(&dir, &[("core", Some("run-3"))]);
    let run = Command::new(env!("CARGO_BIN_EXE_osfact"))
        .args(["pack", "now", "--dry-run", "--device"])
        .arg(&device)
        .arg("--distro")
        .arg(common::alpine_file())
        .arg("--built")
        .arg(dir.join("built"))
        .arg("--out")
        .arg(dir.join("out"))
        .output()
        .expect("osfact runs");
    let said = String::from_utf8_lossy(&run.stdout);
    assert!(
        run.status.success(),
        "{said}{}",
        String::from_utf8_lossy(&run.stderr)
    );
    assert!(
        said.contains(&format!(
            "composition: {}, kernel {TAG}, 1 parts",
            pack::COMPOSITION_PATH
        )),
        "{said}"
    );
}

#[test]
fn the_composition_reaches_the_written_distribution_and_a_part_placing_its_path_is_refused() {
    let dir = scratch("composition-written");
    let device = device_with(&dir, &[("core", Some("run-3"))]);
    let mut image = composed(&device, &[]);
    pack::add_composition(&mut image, Some(TAG)).expect("added");
    let written = osfact::distro::write(&image.profile).expect("written");
    let back = osfact::distro::read(&written).expect("read back");
    let file = back
        .file
        .iter()
        .find(|f| f.path == pack::COMPOSITION_PATH)
        .expect("the file is in the distribution");
    assert_eq!(file.content, format!("kernel {TAG}\npart core run-3\n"));
    let err = pack::add_composition(&mut image, Some(TAG)).unwrap_err();
    assert!(err.contains(pack::COMPOSITION_PATH), "{err}");
}
