//! The firmware service's mount line leaves a partition's bytes as they were (item firmware-mount-ro-noload): the
//! script osfact makes (`osfact::nfpm::firmware_service`) run in a virtual machine on the host's kernel, each partition
//! a disk of the machine, and each disk's sha256 compared before and after. Two disks are controls, so that the images
//! are shown to be ones a mount would write: the script's earlier line, `mount -o ro`, on an ext4 image with an
//! unreplayed journal; and `ro,noload` on a device that is not read-only, on an ext4 image with an orphan list.
//!
//! What the bytes prove is ext4's two ways of writing. The FAT and f2fs images are clean: they show that the kernel
//! takes the service's line and keeps their bytes, not that another line would write them (their lines are pinned by
//! their sources in osfact/tests/firmware_mount_readonly.rs).
//!
//! The images are made with no mount: mke2fs's `-d`, and debugfs's `journal_write` (the journal needs recovery) and
//! `set_super_value last_orphan` (debugfs(8)); FAT by mkfs.vfat and mtools; f2fs by mkfs.f2fs and sload.f2fs. Needs
//! those on the host beside what tests/common needs; without one it says so and is not known yet -
//! BRINGUP_INIT_QEMU=required makes that a failure.

mod common;

use common::{lpoco, Parts};
use sha2::{Digest, Sha256};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

/// The disks the service mounts, each a partition of this name.
const MOUNTED: [&str; 4] = ["journal", "orphan", "modem", "persist"];
/// The disks mounted the ways that write.
const CONTROLS: [&str; 2] = ["control-journal", "control-orphan"];
/// The block of the ext4 images the unreplayed transaction writes (8 MiB of 1 KiB blocks, unused after `-d`).
const BLOCK: &str = "6000";

const INIT: &str = "#!/bin/busybox sh
/bin/busybox --install -s /bin
export PATH=/bin
mount -t proc proc /proc
mount -t sysfs sys /sys
mount -t devtmpfs dev /dev
while read -r m; do insmod \"$m\"; done < /modules.list
mkdir -p /dev/disk/by-partlabel /run /mnt
n=0; while [ \"$(ls /sys/block | grep -c vd)\" -lt 6 ] && [ $n -lt 30 ]; do sleep 1; n=$((n+1)); done
for d in /sys/block/vd*; do ln -s \"/dev/${d##*/}\" \"/dev/disk/by-partlabel/$(cat \"$d/serial\")\"; done
sh /usr/libexec/t-firmware
echo \"SERVICE ended $?\"
for p in journal orphan modem persist; do
    while read -r _ at type options _; do
        [ \"$at\" != \"/run/t-firmware/$p\" ] || echo \"MOUNTED $p $type ${options%%,*}\"
    done < /proc/mounts
    echo \"READONLY $p $(cat /sys/class/block/$(basename $(readlink /dev/disk/by-partlabel/$p))/ro)\"
    umount /run/t-firmware/$p
done
mount -t ext4 -o ro /dev/disk/by-partlabel/control-journal /mnt && echo 'CONTROL journal mounted' && umount /mnt
mount -t ext4 -o ro,noload /dev/disk/by-partlabel/control-orphan /mnt && echo 'CONTROL orphan mounted' && umount /mnt
sync
poweroff -f
";

fn sh(folder: &Path, script: &str) {
    let o = Command::new("sh")
        .args(["-ec", script])
        .current_dir(folder)
        .output()
        .unwrap();
    assert!(
        o.status.success(),
        "{script}: {}",
        String::from_utf8_lossy(&o.stderr)
    );
}

fn there(tool: &str) -> bool {
    Command::new("sh")
        .args(["-c", "command -v \"$1\" > /dev/null", "sh", tool])
        .status()
        .is_ok_and(|s| s.success())
}

fn parts() -> Option<Parts> {
    for tool in [
        "mke2fs",
        "debugfs",
        "mkfs.vfat",
        "mmd",
        "mcopy",
        "mkfs.f2fs",
        "sload.f2fs",
    ] {
        if !there(tool) {
            let line = format!("skip firmware-mount-qemu host no {tool}: not known yet");
            assert!(
                std::env::var("BRINGUP_INIT_QEMU").as_deref() != Ok("required"),
                "{line}"
            );
            eprintln!("{line}");
            return None;
        }
    }
    common::parts(&["virtio_blk", "virtio_pci", "ext4", "vfat", "f2fs"])
}

/// The six disk images in `folder`, NAME.img each.
fn images(folder: &Path) {
    let layout = "mkdir -p tree/image && echo fw > tree/image/fw.mbn";
    sh(folder, layout);
    fs::write(folder.join("block"), [0x5a; 1024]).unwrap();
    fs::write(
        folder.join("journal.cmds"),
        format!("journal_open\njournal_write -b {BLOCK} block\njournal_close\n"),
    )
    .unwrap();
    sh(
        folder,
        "for n in journal orphan; do truncate -s 8M $n.img; mke2fs -q -t ext4 -b 1024 -d tree $n.img; done\n\
         debugfs -w -f journal.cmds journal.img > /dev/null\n\
         dumpe2fs -h journal.img 2>/dev/null | grep -q needs_recovery\n\
         inode=$(debugfs -R 'stat /image/fw.mbn' orphan.img 2>/dev/null | sed -n 's/^Inode: *\\([0-9]*\\).*/\\1/p')\n\
         debugfs -w -R \"set_super_value last_orphan $inode\" orphan.img > /dev/null\n\
         dumpe2fs -h orphan.img 2>/dev/null | grep -q '^First orphan inode'\n\
         cp journal.img control-journal.img\n\
         cp orphan.img control-orphan.img\n\
         truncate -s 8M modem.img && mkfs.vfat modem.img > /dev/null\n\
         mmd -i modem.img ::image && mcopy -i modem.img tree/image/fw.mbn ::image/fw.mbn\n\
         truncate -s 64M persist.img && mkfs.f2fs -q persist.img > /dev/null\n\
         sload.f2fs -f tree persist.img > /dev/null",
    );
}

fn sum(path: &Path) -> Vec<u8> {
    Sha256::digest(fs::read(path).unwrap()).to_vec()
}

/// The service's script and table in `folder`, as osfact packs them for OpenRC.
fn service(folder: &Path) {
    let mut layer = String::from(
        "name = \"t\"\n[firmware]\nmethod = \"extract-from-partitions\"\ncompatible = \"x,y\"\n",
    );
    for p in MOUNTED {
        layer.push_str(&format!(
            "[[firmware.source]]\npartition = \"{p}\"\norigin = \"image\"\ndestination = \"d\"\nfiles = [{{ name = \"fw.mbn\" }}]\n"
        ));
    }
    let layer: osfact::layer::Layer = toml::from_str(&layer).unwrap();
    let init = osfact::initsys::for_init("openrc").unwrap();
    let package = osfact::nfpm::firmware_service(&layer, init.as_ref(), None).unwrap();
    for (dst, file) in [
        ("/usr/libexec/t-firmware", "firmware"),
        ("/etc/t-firmware/sources", "sources"),
    ] {
        let item = package.items.iter().find(|i| i.dst == dst).unwrap();
        let osfact::nfpm::Source::Text(body) = &item.source else {
            panic!("{dst} is text")
        };
        fs::write(folder.join(file), body).unwrap();
    }
}

#[test]
fn the_firmware_services_mounts_change_no_byte_of_a_partition_that_the_other_ways_write() {
    let Some(parts) = parts() else { return };
    let folder = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("firmware-mount-qemu");
    let _ = fs::remove_dir_all(&folder);
    fs::create_dir_all(&folder).unwrap();
    images(&folder);
    service(&folder);
    fs::copy(&parts.busybox, folder.join("busybox")).unwrap();
    fs::write(folder.join("init"), INIT).unwrap();

    let mut spec = String::new();
    for dir in [
        "bin",
        "dev",
        "etc",
        "etc/t-firmware",
        "lib",
        "lib/modules",
        "proc",
        "sys",
        "usr",
        "usr/libexec",
    ] {
        spec.push_str(&format!("dir /{dir} 755 0 0\n"));
    }
    spec.push_str(
        "file /init init 755 0 0\n\
         file /bin/busybox busybox 755 0 0\n\
         file /usr/libexec/t-firmware firmware 755 0 0\n\
         file /etc/t-firmware/sources sources 644 0 0\n\
         file /modules.list modules.list 644 0 0\n",
    );
    let (lines, list) = common::modules(&parts, &folder);
    spec.push_str(&lines);
    fs::write(folder.join("modules.list"), list.join("\n") + "\n").unwrap();
    fs::write(folder.join("spec"), spec).unwrap();
    lpoco(
        &["initramfs", "build", "--spec", "spec", "--out", "ramdisk"],
        &folder,
    );

    let disks: Vec<&str> = MOUNTED.into_iter().chain(CONTROLS).collect();
    let img = |name: &str| folder.join(format!("{name}.img"));
    let before: Vec<Vec<u8>> = disks.iter().map(|d| sum(&img(d))).collect();
    let mut more = Vec::new();
    for (n, name) in disks.iter().enumerate() {
        more.push("-drive".into());
        more.push(format!(
            "if=none,id=d{n},format=raw,file={}",
            img(name).display()
        ));
        more.push("-device".into());
        // the serial a disk says is at most 20 bytes (virtio-blk): each name fits
        more.push(format!("virtio-blk-pci,drive=d{n},serial={name}"));
    }
    let seen = common::run(&parts, &folder, "", &more);
    let console = &seen.console;
    assert!(seen.ended_by_itself, "the machine hung:\n{console}");
    let changed: Vec<&str> = disks
        .iter()
        .zip(&before)
        .filter(|(d, before)| &&sum(&img(d)) != before)
        .map(|(d, _)| *d)
        .collect();
    assert_eq!(
        changed, CONTROLS,
        "the disks whose bytes changed:\n{console}"
    );
    let said = |line: &str| console.lines().any(|l| l.ends_with(line));
    assert!(said("SERVICE ended 0"), "{console}");
    for (name, filesystem) in MOUNTED.into_iter().zip(["ext4", "ext4", "vfat", "f2fs"]) {
        assert!(
            said(&format!("MOUNTED {name} {filesystem} ro")),
            "{console}"
        );
        assert!(said(&format!("READONLY {name} 1")), "{console}");
    }
    for control in ["journal", "orphan"] {
        assert!(said(&format!("CONTROL {control} mounted")), "{console}");
    }
}
