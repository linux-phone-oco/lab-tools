//! Where droid-juicer extracts the firmware (deb, rpm, archlinux), the partitions it mounts are read-only devices
//! before it does (item firmware-mount-ro-noload): its mount is `MS_RDONLY` alone, under which ext4 replays a dirty
//! journal onto the partition (droid-juicer 0.4.3, gitlab.com/mobian1/droid-juicer, src/firmware.rs `mount_part`; it
//! takes no mount options). The order it looks for a partition in - /dev/mapper/NAME, NAME_a, NAME_b, then the same
//! under /dev/disk/by-partlabel - is that function's; its service's name is its own droid-juicer.service; a drop-in's
//! and `ExecStartPre=`'s meaning is systemd.unit(5) and systemd.service(5), the rule's keys udev(7).

use lpoco_layer::{materialize, packages, Format};
use lpoco_manifest::Manifest;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::process::Command;

const DEVICE: &str = r#"
[layer]
name = "p"

[layer.firmware]
method = "extract-from-partitions"
compatible = "x,y"

[[layer.firmware.source]]
partition = "vendor"
origin = "firmware"
destination = "d"
files = [{ name = "a.mbn" }]

[[layer.firmware.source]]
partition = "modem"
origin = "image"
destination = "d"
files = [{ name = "modem.mdt" }]
"#;

const SCRIPT: &str = "/usr/libexec/p-firmware-readonly";

fn unique(what: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("lpoco-fw-guard-{what}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    d
}

/// Each file of `format`'s packages: where, its text, its mode.
fn files(format: Format, what: &str) -> Vec<(String, String, u32)> {
    let dir = unique(what);
    let m = Manifest::parse(DEVICE).unwrap();
    packages(m.layer.as_ref().unwrap(), format)
        .iter()
        .flat_map(|p| materialize(p, &dir, &dir.join("stage")).unwrap())
        .map(|e| {
            (
                e.dst,
                fs::read_to_string(&e.src).unwrap_or_default(),
                e.mode,
            )
        })
        .collect()
}

fn text(files: &[(String, String, u32)], at: &str) -> String {
    files
        .iter()
        .find(|(d, _, _)| d == at)
        .unwrap_or_else(|| panic!("{at} is in no package"))
        .1
        .clone()
}

#[test]
fn the_extractor_starts_only_once_its_partitions_are_read_only_devices() {
    for format in [Format::Deb, Format::Rpm, Format::Archlinux] {
        let got = files(format, "order");
        let drop_in = text(
            &got,
            "/usr/lib/systemd/system/droid-juicer.service.d/10-p-firmware-readonly.conf",
            // the folder systemd reads a service's drop-ins from (systemd.unit(5))
        );
        let lines: Vec<&str> = drop_in.lines().filter(|l| !l.starts_with('#')).collect();
        // no leading `-`: a partition that cannot be set read-only keeps the extractor from starting
        // after udev has run the rules of the devices that are there
        assert_eq!(
            lines,
            [
                "[Service]",
                "ExecStartPre=udevadm settle --timeout=30",
                "ExecStartPre=/usr/libexec/p-firmware-readonly"
            ]
        );
        let rule = text(&got, "/usr/lib/udev/rules.d/60-p-firmware-readonly.rules");
        let lines: Vec<&str> = rule.lines().filter(|l| !l.starts_with('#')).collect();
        assert_eq!(
            lines,
            ["ACTION!=\"remove\", SUBSYSTEM==\"block\", ENV{PARTNAME}==\"vendor|vendor_a|vendor_b|modem|modem_a|modem_b\", RUN+=\"/bin/sh -c 'exec blockdev --setro /dev/%k'\""]
        );
        let script = got.iter().find(|(d, _, _)| d == SCRIPT).unwrap();
        assert_eq!(script.2, 0o755);
    }
    assert!(files(Format::Apk, "apk")
        .iter()
        .all(|(d, _, _)| !d.contains("droid-juicer") && !d.ends_with("-firmware-readonly")));
}

#[test]
fn every_device_the_extractor_would_mount_is_set_read_only_and_a_failure_is_the_scripts() {
    let script = text(&files(Format::Deb, "script"), SCRIPT);
    let root = unique("run");
    let there = [
        "dev/mapper/vendor",
        "dev/disk/by-partlabel/vendor_a",
        "dev/disk/by-partlabel/vendor_b",
        "dev/disk/by-partlabel/modem",
    ];
    for dev in there {
        fs::create_dir_all(root.join(dev).parent().unwrap()).unwrap();
        fs::write(root.join(dev), "").unwrap();
    }
    fs::write(root.join("script"), script).unwrap();
    let calls = root.join("calls");
    let run = |fails_on: &str| {
        let bin = root.join("bin");
        fs::create_dir_all(&bin).unwrap();
        fs::write(
            bin.join("blockdev"),
            format!(
                "#!/bin/sh\necho \"$*\" >> {}\ncase $2 in */{fails_on}) exit 1 ;; esac\n",
                calls.display()
            ),
        )
        .unwrap();
        fs::set_permissions(bin.join("blockdev"), fs::Permissions::from_mode(0o755)).unwrap();
        let _ = fs::remove_file(&calls);
        let status = Command::new("sh")
            .arg(root.join("script"))
            .env("OSFACT_FW_ROOT", &root)
            .env(
                "PATH",
                format!("{}:{}", bin.display(), std::env::var("PATH").unwrap()),
            )
            .status()
            .unwrap();
        let said = fs::read_to_string(&calls)
            .unwrap_or_default()
            .replace(&root.display().to_string(), "");
        (status.success(), said)
    };
    let (ok, said) = run("none");
    assert!(ok);
    assert_eq!(
        said,
        there.map(|d| format!("--setro /{d}\n")).join(""),
        "every one that is there, and no other"
    );
    assert!(!run("vendor_b").0);
}
