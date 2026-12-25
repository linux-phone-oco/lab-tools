//! The proof of item osfact-pack-alpine-walleye: `osfact pack now` joins the stages (the root file system, the boot
//! image, the root as a device takes it into RAM) for one device declaration and one distro profile, prints the sha256
//! of each image and writes the image set. What is made of the set is image-install's (its tests/plan_walleye.rs).
//!
//! Where each expected value comes from (a check names its source):
//! the declaration and its [boot] facts: tests/fixtures/google-walleye/device.toml (the lab's device.toml at 6ab243c5;
//!   `arch` in [device] is the one key added, proposed by item osfact-device-declaration);
//! the boot image's size, magic and AVB footer: that file's `partition_size` (33554432), the Android boot image magic
//!   `ANDROID!` and avbtool's footer magic `AVBf` 64 bytes before the end (src/avb.rs, add_hash_footer);
//! the parts: tests/fixtures/boot/ (kernel, ramdisk, appended.dtb), the files lpoco-bringup's tests used.
//! The first tests run anywhere. The last builds for real and needs the network, fakeroot, mke2fs, debugfs and sha256sum:
//!     cargo test -p osfact --test pack_walleye -- --ignored

mod common;

use image_set::ImageSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures")
}

fn scratch(name: &str) -> PathBuf {
    std::env::temp_dir().join(format!("osfact-{name}-{}", std::process::id()))
}

/// A built folder as `pack now --built` reads it: kernel, ramdisk and the declaration's [boot] dtb path.
fn parts(dir: &Path) -> PathBuf {
    let p = dir.join("parts");
    fs::create_dir_all(p.join("qcom")).expect("parts dir");
    fs::copy(fixtures().join("boot/kernel"), p.join("kernel")).expect("kernel");
    fs::copy(fixtures().join("boot/ramdisk"), p.join("ramdisk")).expect("ramdisk");
    fs::copy(
        fixtures().join("boot/appended.dtb"),
        p.join("qcom/msm8998-google-walleye.dtb"),
    )
    .expect("dtb");
    p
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

fn device() -> PathBuf {
    fixtures().join("google-walleye/device.toml")
}

fn sha256(file: &Path) -> String {
    let out = Command::new("sha256sum")
        .arg(file)
        .output()
        .expect("sha256sum runs");
    assert!(out.status.success(), "sha256sum {}", file.display());
    String::from_utf8_lossy(&out.stdout)
        .split_whitespace()
        .next()
        .expect("a sum")
        .to_string()
}

#[test]
fn a_dry_run_lists_the_stages_for_the_devices_arch_and_writes_nothing() {
    let dir = scratch("pack-dry");
    let out = dir.join("out");
    let run = pack(&device(), &dir.join("parts"), &out, &["--dry-run"]);
    let said = String::from_utf8_lossy(&run.stdout);
    assert!(
        run.status.success(),
        "pack now --dry-run failed: {}",
        String::from_utf8_lossy(&run.stderr)
    );
    for want in [
        // stage 1: the root file system, for the arch the declaration's [device] says
        "--arch aarch64",
        " add alpine-base openssh e2fsprogs",
        "check: the two builds are the same bytes",
        // stage 2: the boot image, in the format the declaration's [boot] names
        "boot image: android-bootimg",
        "boot.img",
        // and the set of what was made
        "image set: ",
    ] {
        assert!(said.contains(want), "the dry run lacks `{want}`:\n{said}");
    }
    // packages are installed into the tree; of installing on the device it says nothing
    for no in ["install.toml", "install plan", "install now", "run now"] {
        assert!(!said.contains(no), "a pack says `{no}`:\n{said}");
    }
    assert!(!out.exists(), "a dry run made {}", out.display());
}

#[test]
fn a_declaration_that_says_no_arch_is_refused_naming_the_key() {
    let dir = scratch("pack-noarch");
    fs::create_dir_all(&dir).expect("dir");
    let file = dir.join("device.toml");
    let text = fs::read_to_string(device())
        .expect("fixture")
        .replace("arch = \"aarch64\"", "");
    fs::write(&file, text).expect("write");
    let run = pack(&file, &dir.join("parts"), &dir.join("out"), &["--dry-run"]);
    assert!(
        !run.status.success(),
        "a declaration without arch was packed"
    );
    let said = String::from_utf8_lossy(&run.stderr);
    assert!(
        said.contains("[device]") && said.contains("arch"),
        "the refusal does not name [device] arch: {said}"
    );
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn an_unknown_device_key_is_refused_naming_it() {
    let dir = scratch("pack-unknown-device-key");
    fs::create_dir_all(&dir).expect("dir");
    let file = dir.join("device.toml");
    let text = fs::read_to_string(device())
        .expect("fixture")
        .replace("arch = \"aarch64\"", "arch = \"aarch64\"\nfrobnicate = 1");
    fs::write(&file, text).expect("write");
    let run = pack(&file, &dir.join("parts"), &dir.join("out"), &["--dry-run"]);
    assert!(
        !run.status.success(),
        "a declaration with an unknown [device] key was packed"
    );
    let said = String::from_utf8_lossy(&run.stderr);
    assert!(
        said.contains("frobnicate"),
        "the refusal does not name the key: {said}"
    );
    let _ = fs::remove_dir_all(&dir);
}

#[test]
#[ignore = "builds for real: needs the network, fakeroot, mke2fs, debugfs, gzip and sha256sum"]
fn the_walleye_declaration_packs_an_installable_alpine_image() {
    let dir = scratch("pack-real");
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("dir");
    let parts = parts(&dir);
    let run = pack(&device(), &parts, &dir.join("out"), &[]);
    let said = String::from_utf8_lossy(&run.stdout);
    assert!(
        run.status.success(),
        "osfact pack now failed: {}\n{said}",
        String::from_utf8_lossy(&run.stderr)
    );
    let out = common::packing::pack_folder(&run);

    // the root tree is the device's arch, though this host is not: busybox reads as an AArch64 ELF (e_machine 0xb7)
    let rootfs = out.join("rootfs.img");
    let busybox = Command::new("debugfs")
        .args(["-R", "cat /bin/busybox"])
        .arg(&rootfs)
        .output()
        .expect("debugfs runs");
    let elf = &busybox.stdout;
    assert_eq!(
        elf.get(..4),
        Some(&b"\x7fELF"[..]),
        "/bin/busybox is no ELF"
    );
    assert_eq!(
        elf.get(18..20),
        Some(&[0xb7, 0x00][..]),
        "busybox is not AArch64"
    );

    // the boot image: the device's format, the size of its partition, the AVB footer
    let boot = fs::read(out.join("boot.img")).expect("OUT/boot.img");
    assert_eq!(boot.get(..8), Some(&b"ANDROID!"[..]));
    assert_eq!(
        boot.len(),
        33554432,
        "boot.img is not [boot] partition_size long"
    );
    assert_eq!(
        boot.get(boot.len() - 64..boot.len() - 60),
        Some(&b"AVBf"[..]),
        "boot.img has no AVB footer"
    );

    // the image set names the three files with the sha256 the pack measured
    let text = fs::read_to_string(out.join("image-set.json")).expect("OUT/image-set.json");
    let set = ImageSet::read(&text).expect("the set reads");
    for name in ["rootfs", "boot", "root"] {
        let file = set
            .files
            .iter()
            .find(|f| f.name == name)
            .unwrap_or_else(|| panic!("the set lists no {name}"));
        let sum = sha256(&out.join(file.filename.as_str()));
        assert_eq!(file.sha256.as_str(), sum, "{name}");
        assert!(
            said.lines().any(|l| l.ends_with(&format!(" sha256 {sum}"))),
            "the pack did not print {name}'s sha256:\n{said}"
        );
    }
    let untar = Command::new("sh")
        .arg("-c")
        .arg(format!(
            "gzip -dc {} | tar -t > /dev/null",
            out.join("root.tar.gz").display()
        ))
        .status()
        .expect("sh runs");
    assert!(untar.success(), "root.tar.gz is no gzip of a tar");
    let _ = fs::remove_dir_all(&dir);
}

/// The fixture declaration with one line removed, packed in a dry run: what the refusal says.
fn refused_without(line_start: &str, name: &str) -> String {
    let dir = scratch(name);
    fs::create_dir_all(&dir).expect("dir");
    let file = dir.join("device.toml");
    let text: String = fs::read_to_string(device())
        .expect("fixture")
        .lines()
        .filter(|l| !l.starts_with(line_start))
        .map(|l| format!("{l}\n"))
        .collect();
    fs::write(&file, text).expect("write");
    let run = pack(&file, &dir.join("parts"), &dir.join("out"), &["--dry-run"]);
    assert!(!run.status.success(), "{name}: the declaration was packed");
    let _ = fs::remove_dir_all(&dir);
    String::from_utf8_lossy(&run.stderr).into_owned()
}

#[test]
fn an_avb_footer_without_a_partition_size_is_refused_naming_file_and_key() {
    let said = refused_without("partition_size", "pack-nopart");
    assert!(
        said.contains("device.toml")
            && said.contains("avb_footer")
            && said.contains("partition_size"),
        "{said}"
    );
}
