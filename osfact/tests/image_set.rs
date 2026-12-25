//! Item osfact-writes-its-image-set: a run writes down the files it made (`image-set.json`), the boot image and the root
//! can each be made alone, and a device is not asked how it is brought back before its images are made.
//!
//! Where each expected value comes from: the device and its `[boot]` are tests/fixtures/google-walleye/device.toml
//! (codename, arch, partition_size); the built files are tests/fixtures/boot; sums are `sha256sum`'s and lengths the file
//! system's, never osfact's own word. The set of a whole pack is held in tests/pack_kept_packages.rs, a real build.

mod common;

use common::packing::{built, device, scratch, sha256};
use image_set::{ImageSet, FILE};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn osfact(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_osfact"))
        .args(args)
        .output()
        .expect("osfact runs")
}

fn said(run: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&run.stdout),
        String::from_utf8_lossy(&run.stderr)
    )
}

fn word(path: &Path) -> &str {
    path.to_str().expect("a path in words")
}

/// walleye's declaration without the tables and lines `drop` names, written into DIR beside its parts.
fn device_without(dir: &Path, drop: impl Fn(&str) -> bool) -> PathBuf {
    let text = fs::read_to_string(device()).expect("the fixture");
    let mut table = String::new();
    let kept: String = text
        .lines()
        .filter(|line| {
            if line.starts_with('[') {
                table = line.to_string();
            }
            !drop(&table) && !drop(line)
        })
        .map(|line| format!("{line}\n"))
        .collect();
    assert_ne!(kept, text, "nothing was dropped: the fixture moved");
    let file = dir.join("device.toml");
    fs::write(&file, kept).expect("written");
    file
}

/// `boot now` of `device` as its image `first`, declared by a copy of the declaration beside the built files.
fn boot_now(device: &Path, built: &Path, out: &Path) -> Output {
    let text = fs::read_to_string(device).expect("the declaration");
    let device = built.join("device.toml");
    let declared = format!("{text}\n[images.first]\npath = \"images/first.img\"\n");
    fs::write(&device, declared).expect("written");
    let (device, built, out) = (word(&device), word(built), word(out));
    osfact(&[
        "boot", "now", "--device", device, "--built", built, "--out", out, "--image", "first",
    ])
}

#[test]
fn the_boot_image_is_made_alone_and_its_set_says_what_it_is() {
    let dir = scratch("set-boot");
    let out = dir.join("out");
    let run = boot_now(&device(), &built(&dir), &out);
    assert!(run.status.success(), "{}", said(&run));

    let set = ImageSet::read(&fs::read_to_string(out.join(FILE)).expect("the set")).expect("reads");
    assert_eq!(
        (set.compatible.as_str(), set.arch.as_str()),
        ("google-walleye", "aarch64")
    );
    assert_eq!(set.image.as_deref(), Some("first"));
    assert_eq!(set.made_by, format!("osfact {}", env!("CARGO_PKG_VERSION")));
    let [boot] = &set.files[..] else {
        panic!("not the boot image alone: {:?}", set.files);
    };
    let image = out.join("boot.img");
    assert_eq!(
        (boot.name.as_str(), boot.filename.as_str()),
        ("boot", "boot.img")
    );
    assert_eq!(boot.format, "android-bootimg");
    assert_eq!(boot.size, fs::metadata(&image).expect("made").len());
    assert_eq!(boot.size, 33554432, "[boot] partition_size");
    assert_eq!(boot.sha256.as_str(), sha256(&image));
    let mut left: Vec<_> = fs::read_dir(&out)
        .expect("out")
        .map(|e| e.expect("entry").file_name())
        .collect();
    left.sort();
    assert_eq!(
        left,
        ["boot.img", FILE],
        "a root, a plan or a half-written set was left"
    );
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_run_refused_before_it_writes_leaves_the_earlier_set_with_its_files() {
    let dir = scratch("set-stands");
    let (out, built) = (dir.join("out"), built(&dir));
    assert!(boot_now(&device(), &built, &out).status.success());
    let set = fs::read(out.join(FILE)).expect("the set");
    fs::remove_file(built.join("ramdisk")).expect("the ramdisk was there");
    let run = boot_now(&device(), &built, &out);
    assert!(!run.status.success(), "made without a ramdisk");
    assert_eq!(fs::read(out.join(FILE)).expect("still there"), set);
    let _ = fs::remove_dir_all(&dir);
}

/// The set goes before the file it lists is written, so a write that fails leaves none.
#[test]
fn a_boot_image_that_cannot_be_written_leaves_no_set_of_an_earlier_run() {
    let dir = scratch("set-boot-fails");
    let (out, built) = (dir.join("out"), built(&dir));
    assert!(boot_now(&device(), &built, &out).status.success());
    fs::remove_file(out.join("boot.img")).expect("made");
    fs::create_dir(out.join("boot.img")).expect("a folder in its place");
    let run = boot_now(&device(), &built, &out);
    assert!(!run.status.success(), "a file was written over a folder");
    assert!(!out.join(FILE).exists(), "{}", said(&run));
    let _ = fs::remove_dir_all(&dir);
}

/// The set goes before the first of its files does: a build that then fails leaves none.
#[test]
fn a_build_that_fails_leaves_no_set_of_an_earlier_run() {
    let dir = scratch("set-withdrawn");
    let out = dir.join("out");
    fs::create_dir_all(&out).expect("out");
    // the addresses of the distribution's tools and packages, at a port nobody answers
    let text = fs::read_to_string(common::alpine_file()).expect("alpine");
    let nowhere: String = text
        .lines()
        .map(|line| match line.split_once("https://") {
            Some((key, _)) if !line.starts_with('#') => format!("{key}https://127.0.0.1:1\"\n"),
            _ => format!("{line}\n"),
        })
        .collect();
    let distro = dir.join("distribution.toml");
    fs::write(&distro, nowhere).expect("written");
    for args in [["--device", word(&device())], ["--arch", "aarch64"]] {
        fs::write(out.join(FILE), "{}").expect("an earlier set");
        let mut all = vec!["rootfs", "now", "--distro", word(&distro)];
        all.extend(["--out", word(&out)]);
        all.extend(args);
        let run = osfact(&all);
        assert!(!run.status.success(), "built from nowhere: {}", said(&run));
        assert!(said(&run).contains("curl"), "{}", said(&run));
        assert!(!out.join(FILE).exists(), "{args:?}: {}", said(&run));
    }
    let _ = fs::remove_dir_all(&dir);
}

/// Every line of the root's dry run is one of the pack's: the same composition, install, checks and kept files.
#[test]
fn the_root_alone_is_composed_and_built_as_a_pack_does_it_and_asks_for_no_boot() {
    let dir = scratch("set-root");
    let (out, built) = (dir.join("out"), built(&dir));
    let alpine = common::alpine_file();
    let bootless = device_without(&dir, |l| l.starts_with("[boot"));
    let of = |command: &str, device: &Path, more: &[&str]| {
        let mut args = vec![command, "now", "--dry-run", "--device", word(device)];
        args.extend(["--distro", word(&alpine), "--out", word(&out)]);
        args.extend(more);
        osfact(&args)
    };
    let alone = of("rootfs", &bootless, &[]);
    assert!(alone.status.success(), "{}", said(&alone));
    let packed = of("pack", &device(), &["--built", word(&built)]);
    assert!(packed.status.success(), "{}", said(&packed));
    // a pack builds in a folder of its own in OUT (tests/pack_folder.rs): the same lines, said from there
    let (root, whole) = (said(&alone), common::packing::as_in_out(&said(&packed)));
    assert!(root.contains("the two builds are the same bytes"), "{root}");
    for line in root.lines() {
        assert!(whole.lines().any(|l| l == line), "a pack says no `{line}`");
    }
    assert!(said(&alone).contains(&format!("image set: {}", out.join(FILE).display())));
    let refused = of("pack", &bootless, &["--built", word(&built)]);
    assert!(!refused.status.success(), "a pack without a [boot]");
    assert!(!out.exists(), "a dry run wrote");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_root_of_no_device_takes_nothing_that_is_a_device_s() {
    let alpine = common::alpine_file();
    let of = |more: &[&str]| {
        let mut args = vec!["rootfs", "now", "--dry-run", "--out", "out"];
        args.extend(["--distro", word(&alpine)]);
        args.extend(more);
        said(&osfact(&args))
    };
    for flag in ["--commons", "--with", "--pins", "--kept", "--image"] {
        let refusal = of(&["--arch", "aarch64", flag, "x"]);
        assert!(
            refusal.contains(flag) && refusal.contains("needs --device FILE"),
            "{refusal}"
        );
    }
    let both = of(&["--arch", "aarch64", "--device", word(&device())]);
    assert!(both.contains("not both"), "{both}");
    let neither = of(&[]);
    assert!(
        neither.contains("--device FILE or --arch ARCH"),
        "{neither}"
    );
}

/// How a device is brought back is no fact of its images: a device is packed whatever [install] says of it, and
/// whether a plan of the set can be made is image-install's to ask.
#[test]
fn a_device_is_packed_whether_or_not_it_says_how_it_is_installed() {
    let dir = scratch("set-no-plan");
    let built = built(&dir);
    let alpine = common::alpine_file();
    let of = |device: &Path| {
        let (device, distro) = (word(device), word(&alpine));
        let (built, out) = (word(&built), dir.join("out"));
        let pack = osfact(&[
            "pack",
            "now",
            "--dry-run",
            "--device",
            device,
            "--distro",
            distro,
            "--built",
            built,
            "--out",
            word(&out),
        ]);
        (pack, osfact(&["check", "--device", device]))
    };
    let silent = device_without(&dir, |l| {
        l.starts_with("[install") || l.starts_with("[[install") || l.starts_with("back_wait")
    });
    let (pack, check) = of(&silent);
    assert!(pack.status.success(), "{}", said(&pack));
    assert!(check.status.success(), "{}", said(&check));

    let unsaid = device_without(&dir, |l| l.starts_with("back_wait"));
    let (pack, check) = of(&unsaid);
    assert!(pack.status.success(), "{}", said(&pack));
    assert!(check.status.success(), "{}", said(&check));
    let _ = fs::remove_dir_all(&dir);
}
