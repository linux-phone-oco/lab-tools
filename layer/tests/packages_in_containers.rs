//! The packages `lpoco-layer pack` writes, installed by each base's own package manager in a container
//! (proof: lpoco-layer-pack, bootimg-trigger-per-base): the real nfpm builds an apk, a deb, an rpm and an
//! archlinux package of one fixture layer; apk, apt, dnf and pacman install them; the files stand where the layer
//! put them, with their modes, and - for the three that write a preset - the boot package's postinstall ran
//! `systemctl preset` for the layer's unit (a stub systemctl in the container logs its arguments).
//! Needs docker, the network, nfpm on PATH (the lab host has it), so it is ignored until asked:
//!
//!   cargo test -p lpoco-layer --test packages_in_containers -- --ignored
//!
//! Ignored by CI but one: the device debs' install in an arm64 trixie runs in the job osfact-deb-arm64; the rest
//! are run by hand on the lab. Not covered: a real kernel package's scriptlets, the boot.img trigger
//! running after these installs (bootimg_containers.rs runs it on the same files copied in).

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

const DEVICE: &str = r#"
[device]
codename = "test-phone"

[boot]
base = 0
kernel_offset = 0x00008000
ramdisk_offset = 0x01000000
tags_offset = 0x00000100
pagesize = 4096
os_version = "11.0.0"
os_patch_level = "2021-01"
cmdline = "console=ttyMSM0,115200n8"
msm_id = [0x124, 0x20001]

[layer]
name = "test-phone"

[layer.kernel]
tree = "https://example.org/linux"
tag = "v7.1"
dtbs = ["qcom/test-phone.dtb"]

[layer.boot]
method = "android-bootimg"

[[layer.file]]
from = "ucm/HiFi.conf"
to = "/usr/share/alsa/ucm2/Test/phone/HiFi.conf"
kind = "data"

[[layer.file]]
from = "units/test-phone-glue.service"
to = "/usr/lib/systemd/system/test-phone-glue.service"
kind = "unit"
"#;

fn run(cmd: &mut Command) -> String {
    let o = cmd.output().unwrap();
    let all = format!(
        "{}{}",
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr)
    );
    assert!(o.status.success(), "{cmd:?}:\n{all}");
    all
}

/// The fixture layer, packed in `format` by the real nfpm into `dir/out`.
fn packed(format: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("lpoco-pkg-ct-{format}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(dir.join("ucm")).unwrap();
    fs::create_dir_all(dir.join("units")).unwrap();
    fs::write(dir.join("ucm/HiFi.conf"), "Syntax 4\n").unwrap();
    fs::write(
        dir.join("units/test-phone-glue.service"),
        "[Unit]\nDescription=glue\n[Service]\nExecStart=/bin/true\n[Install]\nWantedBy=multi-user.target\n",
    )
    .unwrap();
    fs::write(dir.join("device.toml"), DEVICE).unwrap();
    run(Command::new(env!("CARGO_BIN_EXE_lpoco-layer"))
        .args(["pack", "--format", format, "--manifest"])
        .arg(dir.join("device.toml"))
        .arg("--out")
        .arg(dir.join("out"))
        .env("SOURCE_DATE_EPOCH", "1700000000"));
    dir
}

fn in_container(image: &str, dir: &Path, script: &str) -> String {
    run(Command::new("docker")
        .args(["run", "--rm", "-v"])
        .arg(format!("{}:/w", dir.display()))
        .args([image, "sh", "-ec", script]))
}

/// What every base must show after its manager installed the packages (the stub systemctl logs to /tmp/systemctl).
const CHECK_FILES: &str = "test -f /usr/share/alsa/ucm2/Test/phone/HiFi.conf\n\
     test -f /usr/lib/systemd/system/test-phone-glue.service\n\
     test -x /usr/libexec/test-phone-bootimg\n";
const STUB_SYSTEMCTL: &str =
    "printf '#!/bin/sh\\necho \"$@\" >> /tmp/systemctl\\n' > /usr/bin/systemctl && chmod +x /usr/bin/systemctl\n";
const CHECK_PRESET: &str = "grep -qx 'preset test-phone-glue.service' /tmp/systemctl\n";

#[test]
#[ignore = "needs docker, the network and nfpm"]
fn debian_installs_the_deb_packages_and_presets_the_unit() {
    let dir = packed("deb");
    in_container(
        "debian:trixie",
        &dir,
        &format!(
            "{STUB_SYSTEMCTL}apt-get update -qq >/dev/null && apt-get install -y -qq /w/out/*.deb >/dev/null\n{CHECK_FILES}{CHECK_PRESET}"
        ),
    );
}

#[test]
#[ignore = "needs docker, the network and nfpm"]
fn fedora_installs_the_rpm_packages_and_presets_the_unit() {
    let dir = packed("rpm");
    in_container(
        "fedora:latest",
        &dir,
        &format!(
            "{STUB_SYSTEMCTL}dnf install -y -q /w/out/*.rpm >/dev/null\n{CHECK_FILES}{CHECK_PRESET}"
        ),
    );
}

#[test]
#[ignore = "needs docker, the network and nfpm"]
fn arch_installs_the_archlinux_packages_and_presets_the_unit() {
    // the stub goes in after the upgrade: it brings systemd, whose own systemctl would replace it
    let dir = packed("archlinux");
    in_container(
        "archlinux:latest",
        &dir,
        &format!(
            "pacman -Syu --noconfirm >/dev/null 2>&1\n{STUB_SYSTEMCTL}pacman -U --noconfirm /w/out/*.pkg.tar.zst >/dev/null\n{CHECK_FILES}{CHECK_PRESET}"
        ),
    );
}

#[test]
#[ignore = "needs docker, the network and nfpm"]
fn alpine_installs_the_apk_packages() {
    // apk writes no systemd preset (Alpine runs OpenRC): the files only
    let dir = packed("apk");
    in_container(
        "alpine:3.24",
        &dir,
        "apk add --allow-untrusted /w/out/*.apk >/dev/null\n\
         test -f /usr/share/alsa/ucm2/Test/phone/HiFi.conf\n\
         test ! -e /etc/deviceinfo\n",
    );
}

#[test]
#[ignore = "needs nfpm"]
fn the_kernel_package_carries_arm64_in_each_formats_own_word() {
    // source: nfpm names the architecture per format (arm64 for deb, aarch64 for rpm and archlinux); the
    // apk's .PKGINFO says aarch64 too. Seen with nfpm 2.49.0 on the lab, 2026-11-24.
    let dir = packed("deb");
    let kb = dir.join("kb");
    fs::create_dir_all(kb.join("dtbs/qcom")).unwrap();
    fs::write(kb.join("Image"), vec![7u8; 2048]).unwrap();
    fs::write(kb.join("kernel.release"), "6.1.0-test\n").unwrap();
    fs::write(kb.join("dtbs/qcom/test-phone.dtb"), vec![1u8; 512]).unwrap();
    for (format, file) in [
        ("deb", "linux-test-phone_0.1.0_arm64.deb"),
        ("rpm", "linux-test-phone-0.1.0-1.aarch64.rpm"),
        ("archlinux", "linux-test-phone-0.1.0-1-aarch64.pkg.tar.zst"),
        ("apk", "linux-test-phone-0.1.0-r0.apk"),
    ] {
        let out = dir.join(format!("k-{format}"));
        run(Command::new(env!("CARGO_BIN_EXE_lpoco-layer"))
            .args(["pack", "--format", format, "--manifest"])
            .arg(dir.join("device.toml"))
            .arg("--out")
            .arg(&out)
            .arg("--kernel-build")
            .arg(&kb)
            .env("SOURCE_DATE_EPOCH", "1700000000"));
        assert!(out.join(file).exists(), "{format}: no {file} in {out:?}");
    }
    let pkginfo = run(Command::new("sh").arg("-c").arg(format!(
        "gzip -dc {} | tar -xO --ignore-zeros .PKGINFO",
        dir.join("k-apk/linux-test-phone-0.1.0-r0.apk").display()
    )));
    assert!(pkginfo.contains("arch = aarch64"), "{pkginfo}");
}

/// Walleye's [layer] and [boot] (tests/fixtures/walleye-adf4dd56.device.toml), with one declared file added so a
/// config package is made too: walleye itself declares none.
const WALLEYE: &str = include_str!("fixtures/walleye-adf4dd56.device.toml");
const WALLEYE_FILE: &str = "\n[[layer.file]]\nfrom = \"modules.conf\"\nto = \"/usr/lib/modules-load.d/walleye.conf\"\nkind = \"config\"\n";

/// A kernel build of walleye's layer with a module tree, a ramdisk and the three .debs packed of them (kernel,
/// boot image, config), from osfact's boot fixtures (the tree carries walleye's qcom,msm-id); the release is
/// google-walleye-lab's research 2026-12-23-deb-parts.
fn walleye_debs() -> PathBuf {
    let dir = std::env::temp_dir().join(format!("lpoco-pkg-ct-walleye-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    let fixture = |n: &str| {
        Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("../osfact/tests/fixtures/boot/{n}"))
    };
    let build = dir.join("kbuild");
    fs::create_dir_all(build.join("dtbs/qcom")).unwrap();
    fs::create_dir_all(build.join("modules/kernel")).unwrap();
    fs::copy(fixture("kernel"), build.join("Image")).unwrap();
    fs::write(build.join("kernel.release"), "7.3.0-proven-4\n").unwrap();
    fs::copy(
        fixture("appended.dtb"),
        build.join("dtbs/qcom/msm8998-google-walleye.dtb"),
    )
    .unwrap();
    fs::write(build.join("modules/modules.order"), "").unwrap();
    fs::write(dir.join("modules.conf"), "usb_f_ncm\n").unwrap();
    fs::write(dir.join("device.toml"), format!("{WALLEYE}{WALLEYE_FILE}")).unwrap();
    run(Command::new(env!("CARGO_BIN_EXE_lpoco-layer"))
        .args(["pack", "--format", "deb", "--manifest"])
        .arg(dir.join("device.toml"))
        .arg("--out")
        .arg(dir.join("out"))
        .arg("--kernel-build")
        .arg(&build)
        .arg("--ramdisk")
        .arg(fixture("ramdisk"))
        .env("SOURCE_DATE_EPOCH", "1700000000"));
    dir
}

#[test]
#[ignore = "needs nfpm, docker with qemu-user registered (docker/setup-qemu-action) and the network"]
fn the_devices_debs_install_in_an_arm64_trixie_under_qemu() {
    let dir = walleye_debs();
    // the image's size is walleye's [boot] partition_size: an AVB footer fills the partition
    run(Command::new("docker")
        .args(["run", "--rm", "--init", "--platform", "linux/arm64", "-v"])
        .arg(format!("{}:/w:ro", dir.display()))
        .args([
            "debian:trixie",
            "sh",
            "-ec",
            "test \"$(dpkg --print-architecture)\" = arm64\n\
             apt-get update -qq >/dev/null && apt-get install -y -qq /w/out/*.deb >/dev/null\n\
             test -f /usr/lib/modules/7.3.0-proven-4/vmlinuz\n\
             test -f /usr/lib/modules/7.3.0-proven-4/modules.order\n\
             test -f /usr/lib/modules-load.d/walleye.conf\n\
             test \"$(stat -c %s /boot/google-walleye.img)\" = 33554432\n",
        ]));
}

/// The job osfact-deb-arm64 runs the install above (its Makefile target holds the steps).
#[test]
fn ci_installs_the_devices_debs_in_an_arm64_trixie() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../Makefile");
    let make = fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let target = make
        .split("\nland-check-osfact-deb-arm64:")
        .nth(1)
        .and_then(|t| t.split("\n\n").next())
        .expect("a Makefile target land-check-osfact-deb-arm64");
    assert!(
        target.contains("-p lpoco-layer --test packages_in_containers")
            && target.contains("the_devices_debs_install_in_an_arm64_trixie_under_qemu"),
        "{target}"
    );
    // cargo passes a filter that names no test: the named one is a test of this file (a real line break before
    // `fn`, which only the definition has)
    assert!(include_str!("packages_in_containers.rs")
        .contains("\nfn the_devices_debs_install_in_an_arm64_trixie_under_qemu()"));
}

#[test]
#[ignore = "needs docker, the network and nfpm"]
fn an_unsigned_nfpm_apk_signed_in_a_container_installs_from_a_signed_repository_without_allow_untrusted(
) {
    // proof: layer-apk-via-nfpm. The conveyor's way, in miniature: nfpm packs the apk unsigned (here, on the
    // host); a fresh Alpine 3.24 container that alone holds the key signs it, indexes the repository and signs
    // the index; a second clean 3.24 container trusts only the public key and installs from that repository
    // by name, at the layer's version, without --allow-untrusted.
    // source: abuild-sign(1) and apk-tools 3 on alpine:3.24, read on the lab 2026-11-25.
    let dir = packed("apk");
    let repo = dir.join("repo/aarch64");
    fs::create_dir_all(&repo).unwrap();
    for f in fs::read_dir(dir.join("out")).unwrap() {
        let p = f.unwrap().path();
        if p.extension().is_some_and(|e| e == "apk") {
            fs::copy(&p, repo.join(p.file_name().unwrap())).unwrap();
        }
    }
    in_container(
        "alpine:3.24",
        &dir,
        "apk add -q abuild >/dev/null\n\
         openssl genrsa -out /w/key.rsa 2048 2>/dev/null\n\
         openssl rsa -in /w/key.rsa -pubout -out /w/key.rsa.pub 2>/dev/null\n\
         cd /w/repo/aarch64\n\
         for a in *.apk; do abuild-sign -k /w/key.rsa $a; done\n\
         apk index -q --allow-untrusted --rewrite-arch aarch64 -o APKINDEX.tar.gz *.apk\n\
         abuild-sign -k /w/key.rsa APKINDEX.tar.gz\n",
    );
    // an aarch64 root on the x86 lab: no scripts run; only the public key is trusted
    in_container(
        "alpine:3.24",
        &dir,
        "mkdir -p /keys /r\n\
         cp /w/key.rsa.pub /keys/\n\
         apk add -q --root /r --initdb --arch aarch64 --keys-dir /keys --repository /w/repo --no-scripts test-phone-config\n\
         test -f /r/usr/share/alsa/ucm2/Test/phone/HiFi.conf\n\
         apk list --root /r -I | grep -q '^test-phone-config-0.1.0-r0 aarch64 '\n",
    );
}
