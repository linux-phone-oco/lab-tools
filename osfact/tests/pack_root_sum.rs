//! A declaration names the sum of an image's root (`[images.NAME] root_sha256`, the file a `[[install.step]]
//! write = "rootfs"` puts on the partition: pack's OUT/rootfs.img), and `osfact pack` holds the root it packs to
//! it (docs backlog manifest-names-an-image-s-root-sum; raised by google-walleye-lab #1938).
//!
//! Where each expected value comes from: the declaration is tests/fixtures/google-walleye/device.toml with an
//! `[images]` table added by the test; the root is a file of bytes the test makes, its sum computed here (sha2, the
//! crate osfact sums with), never a typed digest of a real root. A real pack's own refusal is the ignored test of
//! tests/pack_walleye.rs's kind:
//!     cargo test -p osfact --test pack_root_sum -- --ignored

mod common;

use osfact::declaration;
use osfact::pack::RootSum;
use sha2::{Digest, Sha256};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const FIXTURE: &str = include_str!("fixtures/google-walleye/device.toml");

/// The image whose root the declaration holds a sum for.
const IMAGE: &str = "proven-4-lease";

fn sum_of(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// The fixture's declaration with an `[images]` table: the lab's `dir`, the image's boot file and its sum, and
/// `root_line` (the key under test, or nothing).
fn declared(root_line: &str) -> String {
    format!(
        "{FIXTURE}\n[images]\ndir = \"images\"\n\n[images.{IMAGE}]\npath = \"images/boot.img\"\nsha256 = \"{}\"\n{root_line}\n",
        sum_of(b"a boot image")
    )
}

fn scratch(name: &str) -> PathBuf {
    std::env::temp_dir().join(format!("osfact-{name}-{}", std::process::id()))
}

fn pack(device: &Path, parts: &Path, out: &Path, extra: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_osfact"))
        .args(["pack", "now", "--device"])
        .arg(device)
        .arg("--distro")
        .arg(common::alpine_file())
        .arg("--built")
        .arg(parts)
        .arg("--out")
        .arg(out)
        .args(extra)
        .output()
        .expect("osfact runs")
}

/// A dry run of pack over `text`, for the image `image`: its stdout and whether it passed.
fn dry_run(text: &str, name: &str, image: Option<&str>) -> (String, String, bool) {
    let dir = scratch(name);
    fs::create_dir_all(&dir).expect("dir");
    let file = dir.join("device.toml");
    fs::write(&file, text).expect("device.toml");
    let mut extra = vec!["--dry-run"];
    if let Some(image) = image {
        extra.extend(["--image", image]);
    }
    let run = pack(&file, &dir.join("parts"), &dir.join("out"), &extra);
    let _ = fs::remove_dir_all(&dir);
    (
        String::from_utf8_lossy(&run.stdout).into_owned(),
        String::from_utf8_lossy(&run.stderr).into_owned(),
        run.status.success(),
    )
}

fn root_of(text: &str, image: Option<&str>) -> RootSum {
    RootSum::of(
        &declaration::check(text).expect("the declaration is read"),
        image,
    )
}

#[test]
fn the_declaration_reads_the_sum_of_an_images_root_and_leaves_the_boot_images_to_the_lab() {
    let root = sum_of(b"a root");
    let d = declaration::check(&declared(&format!("root_sha256 = \"{root}\""))).unwrap();
    assert_eq!(
        d.root_sha256(IMAGE).map(|s| s.as_str()),
        Some(root.as_str())
    );
    assert_eq!(d.root_sha256("another"), None);
}

#[test]
fn a_root_sum_that_is_not_a_sha256_is_refused_naming_it() {
    for bad in ["", "abc", &"AB".repeat(32), &"zz".repeat(32)] {
        let e = declaration::check(&declared(&format!("root_sha256 = \"{bad}\""))).unwrap_err();
        assert!(
            e.contains("64 lowercase hex digits"),
            "the refusal of {bad:?} says what the key holds: {e}"
        );
    }
}

#[test]
fn a_packed_root_equal_to_the_declared_sum_passes_and_says_so() {
    let root = b"the bytes of a root image";
    let sum = sum_of(root);
    let held = root_of(&declared(&format!("root_sha256 = \"{sum}\"")), Some(IMAGE));
    let said = held.hold(&sum_of(root)).expect("an equal sum passes");
    assert!(
        said.contains(IMAGE) && said.contains(&sum),
        "the pass names the image and the sum: {said}"
    );
}

#[test]
fn a_packed_root_that_differs_is_refused_naming_the_image_and_both_sums() {
    let declared_sum = sum_of(b"the root the declaration names");
    let packed = sum_of(b"the root that was packed");
    let held = root_of(
        &declared(&format!("root_sha256 = \"{declared_sum}\"")),
        Some(IMAGE),
    );
    let e = held.hold(&packed).unwrap_err();
    for want in [IMAGE, declared_sum.as_str(), packed.as_str(), "root_sha256"] {
        assert!(e.contains(want), "the refusal lacks `{want}`: {e}");
    }
}

#[test]
fn where_no_sum_is_declared_the_root_is_not_held_and_is_said_not_declared() {
    let text = declared("");
    for image in [Some(IMAGE), Some("an-image-with-no-table"), None] {
        let held = root_of(&text, image);
        let said = held
            .hold(&sum_of(b"any root"))
            .expect("nothing to hold it to");
        assert!(
            said.contains("not declared") && !said.contains("differ"),
            "no sum declared is said as not declared, never as wrong: {said}"
        );
    }
}

#[test]
fn a_pack_that_names_no_image_is_not_held_to_the_sum_another_image_declares() {
    let sum = sum_of(b"a root");
    let held = root_of(&declared(&format!("root_sha256 = \"{sum}\"")), None);
    let said = held.hold(&sum_of(b"another root")).expect("not held");
    assert!(
        said.contains("names no image") && said.contains(IMAGE),
        "the pack says which images declare a sum and that it names none: {said}"
    );
}

#[test]
fn the_dry_run_names_the_declared_sum_and_what_it_will_be_held_to() {
    let sum = sum_of(b"the root of the image");
    let (said, why, passed) = dry_run(
        &declared(&format!("root_sha256 = \"{sum}\"")),
        "root-sum-dry",
        Some(IMAGE),
    );
    assert!(passed, "the dry run failed: {why}");
    assert!(
        said.lines()
            .any(|l| l.contains("root sum") && l.contains(IMAGE) && l.contains(&sum)),
        "the dry run does not name the declared root sum:\n{said}"
    );
}

#[test]
fn the_dry_run_of_an_image_with_no_sum_says_it_is_not_declared() {
    let (said, why, passed) = dry_run(&declared(""), "root-sum-dry-none", Some(IMAGE));
    assert!(passed, "the dry run failed: {why}");
    assert!(
        said.lines()
            .any(|l| l.contains("root sum") && l.contains("not declared")),
        "the dry run does not say the root sum is not declared:\n{said}"
    );
}

/// A scratch folder with the built files of the fixture (apart from the declaration: a `parts/` beside it is the
/// parts of the image), and the declaration `text` in a folder of its own.
fn real_pack_inputs(name: &str, text: &str) -> (PathBuf, PathBuf, PathBuf) {
    let dir = scratch(name);
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(dir.join("device")).expect("dir");
    let built = dir.join("built");
    fs::create_dir_all(built.join("qcom")).expect("built dir");
    let boot = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/boot");
    fs::copy(boot.join("kernel"), built.join("kernel")).expect("kernel");
    fs::copy(boot.join("ramdisk"), built.join("ramdisk")).expect("ramdisk");
    fs::copy(
        boot.join("appended.dtb"),
        built.join("qcom/msm8998-google-walleye.dtb"),
    )
    .expect("dtb");
    let file = dir.join("device/device.toml");
    fs::write(&file, text).expect("device.toml");
    (dir, file, built)
}

#[test]
#[ignore = "builds for real: needs the network, fakeroot, mke2fs, debugfs, gzip and sha256sum"]
fn a_real_pack_whose_root_differs_from_the_declared_sum_is_refused_and_leaves_no_root_image() {
    let declared_sum = sum_of(b"a root this pack does not make");
    let (dir, file, built) = real_pack_inputs(
        "root-sum-real-differs",
        &declared(&format!("root_sha256 = \"{declared_sum}\"")),
    );
    let out = dir.join("out");
    let run = pack(&file, &built, &out, &["--image", IMAGE]);
    assert!(!run.status.success(), "a root of another sum was packed");
    let why = String::from_utf8_lossy(&run.stderr);
    assert!(
        why.contains(IMAGE) && why.contains(&declared_sum),
        "the refusal names the image and the declared sum: {why}"
    );
    for left in fs::read_dir(&out).expect("the root of packs") {
        let left = left.expect("entry").path();
        assert!(
            left.file_name()
                .is_some_and(|n| n.to_string_lossy().starts_with(".packing-")),
            "a refused pack got a folder: {}",
            left.display()
        );
        assert!(
            !left.join("rootfs.img").exists() && !left.join("image-set.json").exists(),
            "a refused pack left a root image or a set in {}",
            left.display()
        );
    }
    let _ = fs::remove_dir_all(&dir);
}

#[test]
#[ignore = "builds for real: needs the network, fakeroot, mke2fs, debugfs, gzip and sha256sum"]
fn a_real_pack_of_the_root_the_declaration_names_passes() {
    // the declared sum is the one a first pack of the same inputs measured (the root is built twice equal)
    let (dir, file, built) = real_pack_inputs("root-sum-real-equal", &declared(""));
    let first = pack(&file, &built, &dir.join("first"), &["--image", IMAGE]);
    assert!(first.status.success(), "the pack without a sum failed");
    let first = common::packing::pack_folder(&first);
    let measured = sum_of(&fs::read(first.join("rootfs.img")).expect("first rootfs.img"));
    fs::write(&file, declared(&format!("root_sha256 = \"{measured}\""))).expect("device.toml");
    let run = pack(&file, &built, &dir.join("out"), &["--image", IMAGE]);
    let said = String::from_utf8_lossy(&run.stdout);
    assert!(
        run.status.success(),
        "the root of the declared sum was refused: {}",
        String::from_utf8_lossy(&run.stderr)
    );
    let folder = common::packing::pack_folder(&run);
    assert!(
        said.contains("is the declared root_sha256") && folder.join("rootfs.img").exists(),
        "the pack does not say it held the root, or left none:\n{said}"
    );
    let _ = fs::remove_dir_all(&dir);
}
