//! The firmware service mounts the phone's partitions so that not one sector of them changes (item
//! firmware-mount-ro-noload): the block device read-only first, then a mount that replays nothing. The service's script
//! is run here against folders as partitions, with stand-ins for `blockdev`, `blkid`, `mount` and `mountpoint` that keep
//! what they were asked. The bytes themselves are compared in a virtual machine (bringup/tests/firmware_mount_qemu.rs).
//!
//! Where each expected option comes from (Linux 7.3): ext3 and ext4 `ro,noload` (Documentation/admin-guide/ext4.rst,
//! "ro": "ext4 will replay the journal (and thus write to the partition) even when mounted read only"); ext2 has no
//! journal and refuses `noload` (fs/ext4/super.c, Opt_noload is MOPT_NO_EXT2); f2fs `ro,norecovery`
//! (Documentation/filesystems/f2fs.rst, "norecovery"); FAT has no journal and writes its state only when mounted
//! read-write (fs/fat/inode.c, fat_set_state); squashfs and erofs are read-only filesystems (their rst). The device
//! read-only first: ext4 cleans up orphans and f2fs recovers them on a read-only mount unless bdev_read_only
//! (fs/ext4/orphan.c, ext4_orphan_cleanup; fs/f2fs/checkpoint.c, f2fs_recover_orphan_inodes). The shape of `blkid`'s
//! line is busybox 1.37's, `DEVICE: UUID="..." TYPE="ext4"`, and util-linux's `SEC_TYPE="msdos"` before `TYPE` for FAT.

use osfact::initsys::for_init;
use osfact::layer::Layer;
use osfact::nfpm::{firmware_service, Source};
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

/// Each partition, the filesystem on it, and the options its mount carries (None: it is not mounted).
const PARTITIONS: [(&str, &str, Option<&str>); 8] = [
    ("vendor", "ext4", Some("ro,noload")),
    ("odm", "ext3", Some("ro,noload")),
    ("cache", "ext2", Some("ro")),
    ("persist", "f2fs", Some("ro,norecovery")),
    ("modem", "vfat", Some("ro")),
    ("dsp", "squashfs", Some("ro")),
    ("product", "erofs", Some("ro")),
    ("oem", "btrfs", None),
];

fn layer(partitions: &[&str]) -> Layer {
    let mut t = String::from(
        "name = \"p\"\n[firmware]\nmethod = \"extract-from-partitions\"\ncompatible = \"x,y\"\n",
    );
    for p in partitions {
        t.push_str(&format!(
            "[[firmware.source]]\npartition = \"{p}\"\norigin = \"image\"\ndestination = \"d\"\nfiles = [{{ name = \"{p}.mbn\" }}]\n"
        ));
    }
    toml::from_str(&t).unwrap()
}

fn say(path: &Path, body: &str) {
    fs::write(path, format!("#!/bin/sh\n{body}\n")).unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
}

/// The service's script of a layer with a source on each of `partitions` (name, filesystem), run once in a fake root;
/// `blockdev` fails on a partition named `locked`. What it ended with, and the calls in their order.
fn run(what: &str, partitions: &[(&str, &str)]) -> (Output, Vec<String>, PathBuf) {
    let root = std::env::temp_dir().join(format!("osfact-fw-ro-{what}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    let bin = root.join("bin");
    fs::create_dir_all(&bin).unwrap();
    for (name, filesystem) in partitions {
        let at = root.join("dev/disk/by-partlabel").join(name);
        fs::create_dir_all(at.join("image")).unwrap();
        fs::write(at.join(".type"), filesystem).unwrap();
        fs::write(at.join("image").join(format!("{name}.mbn")), name).unwrap();
    }
    let calls = root.join("calls");
    let log = |name: &str| format!("echo \"{name} $*\" >> {}", calls.display());
    say(
        &bin.join("blockdev"),
        &format!(
            "{}\n[ \"$1\" = --setro ] || exit 64\ncase $2 in */locked) exit 1 ;; esac",
            log("blockdev")
        ),
    );
    say(
        &bin.join("blkid"),
        "t=$(cat \"$1/.type\")\ncase $t in vfat) t='vfat'; s=' SEC_TYPE=\"msdos\"' ;; *) s= ;; esac\n\
         printf '%s: UUID=\"67b7\"%s TYPE=\"%s\"\\n' \"$1\" \"$s\" \"$t\"",
    );
    say(
        &bin.join("mount"),
        &format!(
            "{}\nfor last; do :; done\nshift $(($# - 2))\nrmdir \"$2\"\nln -s \"$1\" \"$2\"",
            log("mount")
        ),
    );
    say(&bin.join("mountpoint"), "[ \"$1\" = -q ] && [ -L \"$2\" ]");
    let names: Vec<&str> = partitions.iter().map(|(n, _)| *n).collect();
    let package = firmware_service(&layer(&names), for_init("openrc").unwrap().as_ref(), None)
        .expect("a source gives a package");
    for item in &package.items {
        let Source::Text(body) = &item.source else {
            continue;
        };
        let at = root.join(item.dst.trim_start_matches('/'));
        fs::create_dir_all(at.parent().unwrap()).unwrap();
        fs::write(at, body).unwrap();
    }
    let out = Command::new("sh")
        .arg(root.join("usr/libexec/p-firmware"))
        .env("OSFACT_FW_ROOT", &root)
        .env(
            "PATH",
            format!("{}:{}", bin.display(), std::env::var("PATH").unwrap()),
        )
        .output()
        .unwrap();
    let prefix = format!("{}", root.display());
    let calls = fs::read_to_string(calls)
        .unwrap_or_default()
        .lines()
        .map(|l| l.replace(&prefix, ""))
        .collect();
    (out, calls, root)
}

#[test]
fn each_partition_is_set_read_only_and_then_mounted_so_that_nothing_is_replayed() {
    let partitions: Vec<(&str, &str)> = PARTITIONS.iter().map(|(n, t, _)| (*n, *t)).collect();
    let (out, calls, _) = run("each", &partitions);
    let mut want = Vec::new();
    for (name, filesystem, options) in PARTITIONS {
        let device = format!("/dev/disk/by-partlabel/{name}");
        want.push(format!("blockdev --setro {device}"));
        if let Some(options) = options {
            want.push(format!(
                "mount -t {filesystem} -o {options} {device} /run/p-firmware/{name}"
            ));
        }
    }
    assert_eq!(calls, want);
    // the filesystem no mount of which is known to write nothing is named, and ends the run
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(
        err.contains("cannot mount partition oem") && err.contains("btrfs"),
        "{err}"
    );
    assert_eq!(out.status.code(), Some(1), "{err}");
}

#[test]
fn a_partition_that_cannot_be_set_read_only_is_not_mounted_and_the_others_are() {
    let (out, calls, root) = run("locked", &[("locked", "ext4"), ("modem", "vfat")]);
    assert_eq!(
        calls,
        [
            "blockdev --setro /dev/disk/by-partlabel/locked",
            "blockdev --setro /dev/disk/by-partlabel/modem",
            "mount -t vfat -o ro /dev/disk/by-partlabel/modem /run/p-firmware/modem",
        ]
    );
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("cannot mount partition locked"), "{err}");
    assert_ne!(out.status.code(), Some(0));
    assert!(root.join("run/p-firmware/modem/image/modem.mbn").is_file());
}
