//! Item pack-folder-named-by-content: each pack has a folder of its own, named by its content, and a finished one is
//! never written again - so the files a plan names by path and sha256 stay the ones it was made of.
//!
//! Where each expected value comes from: a folder's name is the first 12 hex digits of its `image-set.json`'s sha256,
//! as `sha256sum` says it (the name surya's lab gave its packs by hand, xiaomi-surya-lab procedures/steps/src/root.rs
//! `version_of`); the images are real boot images of tests/fixtures, made by `osfact boot now` with no network, into
//! the folder `PackFolder` gives a pack to build in - the whole root's build, which needs one, is tests/
//! pack_pins_versions.rs's ignored one. `install.toml` beside a set is where `image-install plan now` leaves a plan
//! (image-install/README.md); osfact reads none of it.

mod common;

use common::packing::{built, device, scratch, sha256};
use image_set::FILE;
use osfact::pack_folder::PackFolder;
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

fn boot_now(built: &Path, out: &Path) -> Output {
    let (device, built, out) = (device(), word(built), word(out));
    osfact(&[
        "boot",
        "now",
        "--device",
        word(&device),
        "--built",
        built,
        "--out",
        out,
    ])
}

/// One pack's folder in ROOT of the boot image made from BUILT, and whether it was there before.
fn packed(root: &Path, built: &Path) -> (PathBuf, bool) {
    let folder = PackFolder::new(root).expect("a root of packs");
    let run = boot_now(built, folder.building());
    assert!(run.status.success(), "{}", said(&run));
    let named = folder.name().expect("named");
    (named.folder, named.was_there)
}

fn folders(root: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(root)
        .expect("the root")
        .map(|e| {
            e.expect("an entry")
                .file_name()
                .to_string_lossy()
                .into_owned()
        })
        .collect();
    names.sort();
    names
}

#[test]
fn the_same_content_gives_the_same_folder_and_other_content_a_new_one() {
    let dir = scratch("pack-folder");
    let (root, built) = (dir.join("root"), built(&dir));
    let (first, was_there) = packed(&root, &built);
    assert!(!was_there);
    let name = &sha256(&first.join(FILE))[..12];
    assert_eq!(first, root.join(name));
    // what a keeper's plan would leave there, and a second pack must not touch
    fs::write(first.join("install.toml"), "planned").expect("a plan");
    let (again, was_there) = packed(&root, &built);
    assert_eq!(again, first);
    assert!(was_there);
    assert_eq!(folders(&root), [name], "the second pack left a folder");
    assert!(first.join("install.toml").exists());

    let ramdisk = built.join("ramdisk");
    let mut other = fs::read(&ramdisk).expect("the fixture's ramdisk");
    other.push(0);
    fs::write(&ramdisk, other).expect("changed");
    let boot = fs::read(first.join("boot.img")).expect("made");
    let (changed, was_there) = packed(&root, &built);
    assert!(!was_there);
    assert_ne!(changed, first);
    assert_eq!(changed, root.join(&sha256(&changed.join(FILE))[..12]));
    assert_eq!(
        fs::read(first.join("boot.img")).expect("still there"),
        boot,
        "the first pack's image was written again"
    );
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_folder_that_is_no_longer_what_its_set_says_is_refused_and_not_written() {
    let dir = scratch("pack-folder-altered");
    let (root, built) = (dir.join("root"), built(&dir));
    let (first, _) = packed(&root, &built);
    fs::write(first.join("boot.img"), "altered by hand").expect("altered");
    let folder = PackFolder::new(&root).expect("a root of packs");
    assert!(boot_now(&built, folder.building()).status.success());
    let building = folder.building().to_path_buf();
    let why = folder.name().expect_err("the folder is not the pack");
    for want in [word(&first), "boot.img", word(&building)] {
        assert!(why.contains(want), "{why}");
    }
    assert_eq!(
        fs::read_to_string(first.join("boot.img")).expect("left"),
        "altered by hand"
    );
    assert!(
        building.join(FILE).exists(),
        "the pack just made was thrown away"
    );
    let _ = fs::remove_dir_all(&dir);
}

/// A folder `image-install plan` planned from holds the set it read: given to a pack as where its packs go, it is
/// refused by name before anything is built, a dry run included.
#[test]
fn a_pack_into_a_folder_a_plan_names_is_refused_by_name() {
    let dir = scratch("pack-folder-planned");
    let (planned, built) = (dir.join("planned"), built(&dir));
    assert!(boot_now(&built, &planned).status.success());
    fs::write(planned.join("install.toml"), "planned").expect("a plan");
    let before = folders(&planned);
    let (device, alpine) = (device(), common::alpine_file());
    for dry_run in [&["--dry-run"][..], &[]] {
        let mut args = vec!["pack", "now", "--device", word(&device)];
        args.extend(["--distro", word(&alpine), "--built", word(&built)]);
        args.extend(["--out", word(&planned)]);
        args.extend(dry_run);
        let run = osfact(&args);
        assert!(!run.status.success(), "{}", said(&run));
        for want in [word(&planned), FILE, "never written again"] {
            assert!(said(&run).contains(want), "{}", said(&run));
        }
        assert_eq!(folders(&planned), before);
    }
    let _ = fs::remove_dir_all(&dir);
}

/// The boot image alone or the root alone into the finished folder of a pack would write what a plan names.
#[test]
fn no_run_writes_into_the_finished_folder_of_a_pack() {
    let dir = scratch("pack-folder-finished");
    let (root, built) = (dir.join("root"), built(&dir));
    let (first, _) = packed(&root, &built);
    let boot = fs::read(first.join("boot.img")).expect("made");
    let run = boot_now(&built, &first);
    assert!(!run.status.success(), "{}", said(&run));
    assert!(
        said(&run).contains(word(&first)) && said(&run).contains("never written again"),
        "{}",
        said(&run)
    );
    let (device, alpine) = (device(), common::alpine_file());
    let rootfs = osfact(&[
        "rootfs",
        "now",
        "--dry-run",
        "--device",
        word(&device),
        "--distro",
        word(&alpine),
        "--out",
        word(&first),
    ]);
    assert!(!rootfs.status.success(), "{}", said(&rootfs));
    assert!(
        said(&rootfs).contains("never written again"),
        "{}",
        said(&rootfs)
    );
    // the root of a distribution file alone takes an earlier set out of its OUT: never a finished pack's
    let of_no_device = osfact(&[
        "rootfs",
        "now",
        "--dry-run",
        "--distro",
        word(&alpine),
        "--arch",
        "aarch64",
        "--out",
        word(&first),
    ]);
    assert!(!of_no_device.status.success(), "{}", said(&of_no_device));
    assert_eq!(fs::read(first.join("boot.img")).expect("left"), boot);
    assert!(first.join(FILE).exists(), "the set was taken out");
    let _ = fs::remove_dir_all(&dir);
}

/// A dry run of a pack says where the pack would be built and how its folder is named, and writes nothing.
#[test]
fn a_dry_run_says_the_folder_the_pack_gets_and_makes_none() {
    let dir = scratch("pack-folder-dry");
    let (root, built) = (dir.join("root"), built(&dir));
    let (device, alpine) = (device(), common::alpine_file());
    let run = osfact(&[
        "pack",
        "now",
        "--dry-run",
        "--device",
        word(&device),
        "--distro",
        word(&alpine),
        "--built",
        word(&built),
        "--out",
        word(&root),
    ]);
    assert!(run.status.success(), "{}", said(&run));
    let last = said(&run);
    let last = last.lines().last().expect("a line");
    assert!(
        last.starts_with(&format!("pack folder: in {}, ", root.display()))
            && last.contains("12 hex digits of its image-set.json's sha256"),
        "{last}"
    );
    assert!(!root.exists(), "a dry run wrote");
    let _ = fs::remove_dir_all(&dir);
}
