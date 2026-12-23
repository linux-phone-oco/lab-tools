//! The proof of item lpoco-layer-pack-device-debs-whole: `lpoco-layer pack` of a device whose `[boot]` asks what
//! mkbootimg cannot make (a gzipped kernel, an AVB footer) packs `NAME-bootimg`, holding the image osfact's pack
//! makes of the kernel build and the ramdisk given, and says what a run leaves out.
//!
//! Where each expected value comes from (a check names its source):
//! the declaration: tests/fixtures/walleye-adf4dd56.device.toml, google-walleye-lab's device.toml at that commit
//!   (`partition_size` 33554432, `msm_id`, `kernel_compression`, `avb_footer`, the dtb's name);
//! the kernel, ramdisk and device tree: osfact/tests/fixtures/boot (the tree carries qcom,msm-id 0x124 0x20001);
//! the kernel release 7.3.0-proven-4: google-walleye-lab, research/walleye-bootimage/2026-12-23-deb-parts;
//! the gzip magic 1f 8b: RFC 1952 2.3.1; the footer's magic `AVBf` in the last 64 bytes: libavb's AvbFooter;
//! the parts of the image: the boot image header v0, read back by osfact::android_bootimg::read.

use osfact::android_bootimg;
use osfact::boot::{Boot, Verdict};
use std::fs;
use std::io::Read;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const WALLEYE: &str = include_str!("fixtures/walleye-adf4dd56.device.toml");
const PARTITION: usize = 33_554_432;
const RELEASE: &str = "7.3.0-proven-4";

fn fixture(name: &str) -> Vec<u8> {
    let p = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../osfact/tests/fixtures/boot")
        .join(name);
    fs::read(&p).unwrap_or_else(|e| panic!("{}: {e}", p.display()))
}

/// A run's folder: the declaration, a finished kernel build, a ramdisk and a stand-in nfpm that writes each
/// package's config as the package.
struct Run {
    dir: PathBuf,
}

impl Run {
    fn new(tag: &str, device: &str) -> Run {
        let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("boot-image-{tag}"));
        let _ = fs::remove_dir_all(&dir);
        let build = dir.join("kbuild");
        fs::create_dir_all(build.join("dtbs/qcom")).unwrap();
        fs::write(build.join("Image"), fixture("kernel")).unwrap();
        fs::write(build.join("kernel.release"), format!("{RELEASE}\n")).unwrap();
        fs::write(
            build.join("dtbs/qcom/msm8998-google-walleye.dtb"),
            fixture("appended.dtb"),
        )
        .unwrap();
        fs::write(dir.join("ramdisk"), fixture("ramdisk")).unwrap();
        fs::write(dir.join("device.toml"), device).unwrap();
        let nfpm = dir.join("fake-nfpm");
        fs::write(&nfpm, "#!/bin/sh\ncp \"$5\" \"$7\"\n").unwrap();
        fs::set_permissions(&nfpm, fs::Permissions::from_mode(0o755)).unwrap();
        Run { dir }
    }

    /// `pack --format deb`, with the kernel build and the ramdisk as asked.
    fn pack(&self, build: bool, ramdisk: bool) -> Output {
        let mut c = Command::new(env!("CARGO_BIN_EXE_lpoco-layer"));
        c.args(["pack", "--format", "deb", "--manifest"])
            .arg(self.dir.join("device.toml"))
            .arg("--out")
            .arg(self.dir.join("out"))
            .env_remove("LPOCO_KERNEL_BUILD")
            .env_remove("LPOCO_RAMDISK")
            .env("SOURCE_DATE_EPOCH", "1700000000")
            .env("LPOCO_NFPM", self.dir.join("fake-nfpm"));
        if build {
            c.arg("--kernel-build").arg(self.dir.join("kbuild"));
        }
        if ramdisk {
            c.arg("--ramdisk").arg(self.dir.join("ramdisk"));
        }
        c.output().unwrap()
    }

    /// The package of this name, as the stand-in wrote it: its nfpm config; none when the run made none.
    fn package(&self, file: &str) -> Option<String> {
        fs::read_to_string(self.dir.join("out").join(file)).ok()
    }

    fn image(&self) -> Vec<u8> {
        let p = self
            .dir
            .join("out/stage/google-walleye-bootimg/google-walleye.img");
        fs::read(&p).unwrap_or_else(|e| panic!("{}: {e}", p.display()))
    }
}

const BOOTIMG: &str = "google-walleye-bootimg_0.1.0_arm64.deb";
const LINUX: &str = "linux-google-walleye_0.1.0_arm64.deb";

fn said(o: &Output) -> String {
    String::from_utf8_lossy(&o.stderr).into_owned()
}

fn packed(o: &Output) {
    assert_eq!(o.status.code(), Some(0), "{}", said(o));
}

fn refused(o: &Output, words: &[&str]) {
    assert_eq!(o.status.code(), Some(2), "{}", said(o));
    for w in words {
        assert!(said(o).contains(w), "{w:?} not said: {}", said(o));
    }
}

#[test]
fn the_image_of_walleyes_boot_table_is_gzipped_footed_and_fills_the_partition() {
    let run = Run::new("walleye", WALLEYE);
    packed(&run.pack(true, true));
    let image = run.image();
    assert_eq!(image.len(), PARTITION);
    assert_eq!(&image[PARTITION - 64..][..4], b"AVBf");
    let boot = Boot::from_declaration(WALLEYE).unwrap();
    let failed: Vec<String> = android_bootimg::check(&image, &boot)
        .iter()
        .filter(|f| matches!(f.verdict, Verdict::Fail(_)))
        .map(|f| f.line())
        .collect();
    assert!(failed.is_empty(), "{failed:?}");
    let parts = android_bootimg::read(&image).unwrap();
    let dtb = fixture("appended.dtb");
    assert_eq!(parts.dtb(), Some(&dtb[..]));
    let compressed = &parts.kernel[..parts.kernel.len() - dtb.len()];
    assert_eq!(compressed[..2], [0x1f, 0x8b]);
    let mut kernel = Vec::new();
    flate2::read::GzDecoder::new(compressed)
        .read_to_end(&mut kernel)
        .unwrap();
    assert_eq!(kernel, fixture("kernel"));
    assert_eq!(parts.ramdisk, fixture("ramdisk"));
}

#[test]
fn the_image_is_a_package_of_its_own_for_arm64_that_needs_the_kernel_package() {
    let run = Run::new("package", WALLEYE);
    packed(&run.pack(true, true));
    let config = run.package(BOOTIMG).expect("NAME-bootimg is packed");
    for want in [
        "name: google-walleye-bootimg\n",
        "arch: arm64\n",
        "- linux-google-walleye\n",
        "dst: \"/boot/google-walleye.img\"\n",
    ] {
        assert!(config.contains(want), "{want:?} missing from:\n{config}");
    }
}

#[test]
fn equal_inputs_give_equal_images() {
    let run = Run::new("twice", WALLEYE);
    packed(&run.pack(true, true));
    let first = run.image();
    let again = run.pack(true, true);
    packed(&again);
    assert!(first == run.image(), "two packs of the same inputs differ");
    // nothing of the run before is stale: every package it left is one this run writes
    assert!(!said(&again).contains("stale"), "{}", said(&again));
}

#[test]
fn a_boot_hook_on_the_inputs_is_refused_and_not_left_unrun() {
    // [boot.hooks] inputs: a program lpoco-bringup runs on the kernel and ramdisk before packing (osfact boot.rs)
    let run = Run::new(
        "hooks",
        &format!("{WALLEYE}\n[boot.hooks]\ninputs = \"hooks/inputs\"\n"),
    );
    refused(&run.pack(true, true), &["boot.hooks", "inputs"]);
}

#[test]
fn walleye_gets_no_on_phone_script_and_the_run_says_why() {
    let run = Run::new("noscript", WALLEYE);
    let o = run.pack(true, true);
    packed(&o);
    assert_eq!(run.package("google-walleye-boot_0.1.0_all.deb"), None);
    for w in ["no on-phone boot image script", "avb_footer"] {
        assert!(said(&o).contains(w), "{w:?} not said: {}", said(&o));
    }
}

#[test]
fn without_a_ramdisk_no_image_is_packed_and_the_run_says_how_to_get_one() {
    let run = Run::new("noramdisk", WALLEYE);
    let o = run.pack(true, false);
    packed(&o);
    assert!(run.package(LINUX).is_some());
    assert_eq!(run.package(BOOTIMG), None);
    for w in ["no boot image", "--ramdisk", "google-walleye-bootimg"] {
        assert!(said(&o).contains(w), "{w:?} not said: {}", said(&o));
    }
}

#[test]
fn a_run_that_would_pack_nothing_says_why_before_it_stops() {
    let run = Run::new("nothing", WALLEYE);
    refused(
        &run.pack(false, false),
        &["no boot image", "--ramdisk", "holds no file to pack"],
    );
}

#[test]
fn a_bootimg_package_an_earlier_run_left_is_removed_when_no_ramdisk_is_given_now() {
    let run = Run::new("stale", WALLEYE);
    packed(&run.pack(true, true));
    assert!(run.package(BOOTIMG).is_some());
    packed(&run.pack(true, false));
    assert_eq!(run.package(BOOTIMG), None);
}

#[test]
fn an_image_past_the_boot_partition_is_refused_with_a_footer_and_without_one() {
    for (tag, device) in [
        ("toobig-footed", WALLEYE.to_string()),
        (
            "toobig-bare",
            WALLEYE.replace("avb_footer = true", "avb_footer = false"),
        ),
    ] {
        let run = Run::new(tag, &device);
        fs::write(run.dir.join("ramdisk"), vec![0u8; PARTITION]).unwrap();
        refused(&run.pack(true, true), &["33554432"]);
        assert_eq!(run.package(BOOTIMG), None);
    }
}

#[test]
fn a_device_tree_without_the_declared_msm_id_is_refused() {
    let run = Run::new(
        "msmid",
        &WALLEYE.replace("msm_id = [0x124, 0x20001]", "msm_id = [0x124, 0x20002]"),
    );
    refused(&run.pack(true, true), &["qcom,msm-id"]);
}

#[test]
fn a_kernel_compression_other_than_gzip_is_refused_by_name() {
    let run = Run::new(
        "lz4",
        &WALLEYE.replace(
            "kernel_compression = \"gzip\"",
            "kernel_compression = \"lz4\"",
        ),
    );
    refused(&run.pack(true, true), &["kernel_compression", "lz4"]);
}

#[test]
fn a_ramdisk_is_refused_without_a_kernel_build_or_an_android_boot_image_to_go_into() {
    let run = Run::new("nobuild", WALLEYE);
    refused(&run.pack(false, true), &["--ramdisk", "--kernel-build"]);
    let efi = WALLEYE.replace(
        "method = \"android-bootimg\"",
        "method = \"efi-kernel-install\"",
    );
    let run = Run::new("efi", &efi);
    refused(&run.pack(true, true), &["--ramdisk", "android-bootimg"]);
}

#[test]
fn the_kernel_package_carries_the_builds_modules_and_a_build_without_them_is_said() {
    let run = Run::new("modules", WALLEYE);
    let o = run.pack(true, false);
    packed(&o);
    for w in ["linux-google-walleye holds no modules", "modules/"] {
        assert!(said(&o).contains(w), "{w:?} not said: {}", said(&o));
    }
    fs::create_dir_all(run.dir.join("kbuild/modules/kernel")).unwrap();
    fs::write(run.dir.join("kbuild/modules/modules.order"), "").unwrap();
    let o = run.pack(true, false);
    packed(&o);
    assert!(!said(&o).contains("holds no modules"), "{}", said(&o));
    let config = run.package(LINUX).unwrap();
    let tree = format!("dst: \"/usr/lib/modules/{RELEASE}\"\n  type: tree\n");
    assert!(config.contains(&tree), "{tree:?} missing from:\n{config}");
}

#[test]
fn the_config_package_is_the_layers_declared_files_and_a_layer_with_none_is_said_to_get_none() {
    let run = Run::new("noconfig", WALLEYE);
    let o = run.pack(true, true);
    packed(&o);
    assert_eq!(run.package("google-walleye-config_0.1.0_all.deb"), None);
    assert!(
        said(&o).contains("no google-walleye-config") && said(&o).contains("[[layer.file]]"),
        "{}",
        said(&o)
    );
    let with_a_file = format!(
        "{WALLEYE}\n[[layer.file]]\nfrom = \"modules.conf\"\nto = \"/usr/lib/modules-load.d/walleye.conf\"\nkind = \"config\"\n"
    );
    let run = Run::new("config", &with_a_file);
    fs::write(run.dir.join("modules.conf"), "usb_f_ncm\n").unwrap();
    let o = run.pack(true, true);
    packed(&o);
    assert!(
        !said(&o).contains("no google-walleye-config"),
        "{}",
        said(&o)
    );
    let config = run
        .package("google-walleye-config_0.1.0_all.deb")
        .expect("NAME-config is packed");
    assert!(
        config.contains("dst: \"/usr/lib/modules-load.d/walleye.conf\""),
        "{config}"
    );
}
