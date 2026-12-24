//! A part that mounts a partition of the phone's storage is refused unless not one sector of it can change (item
//! firmware-mount-ro-noload): read-only, with nothing replayed, and the block device read-only first where the
//! filesystem's driver writes without that. The rules and their sources are osfact/src/mounts.rs.
//!
//! Where each text comes from: the Debian script is captured (tests/fixtures/mounts/, the file
//! usr/libexec/tqftpserv/populate-readwrite.sh of tqftpserv_1.3-1_arm64.deb as snapshot.debian.org had it on
//! 2026-12-18); the fstab lines are fstab(5)'s fields and the unit is systemd.mount(5)'s [Mount].

use osfact::part;

/// A part whose one file is `content` at `path`.
fn read(path: &str, content: &str) -> Result<(), String> {
    let text = format!("for = \"x\"\n[[file]]\npath = \"{path}\"\ncontent = '''\n{content}'''\n");
    part::read(&text).map(|_| ())
}

fn refused(path: &str, content: &str, why: &[&str]) {
    let said = read(path, content).expect_err(&format!("accepted:\n{content}"));
    for w in why.iter().chain([&path]) {
        assert!(said.contains(w), "{said:?} does not say {w:?}:\n{content}");
    }
}

fn accepted(path: &str, content: &str) {
    if let Err(said) = read(path, content) {
        panic!("refused: {said}\n{content}");
    }
}

#[test]
fn an_ext4_partition_mounted_read_only_without_noload_is_refused() {
    refused(
        "etc/fstab",
        "PARTLABEL=vendor /vendor ext4 ro 0 0\n",
        &["vendor", "noload"],
    );
    refused(
        "usr/libexec/x",
        "#!/bin/sh\nmount -t ext4 -o ro /dev/disk/by-partlabel/vendor /mnt\n",
        &["vendor", "noload"],
    );
    refused(
        "etc/systemd/system/mnt-persist.mount",
        "[Mount]\nWhat=/dev/disk/by-partlabel/persist\nWhere=/mnt/persist\nType=ext4\nOptions=ro\n",
        &["persist", "noload"],
    );
}

#[test]
fn noload_alone_is_refused_where_the_driver_writes_unless_the_device_is_read_only() {
    refused(
        "etc/fstab",
        "PARTLABEL=vendor /vendor ext4 ro,noload 0 0\n",
        &["vendor", "blockdev --setro"],
    );
    refused(
        "usr/libexec/x",
        "#!/bin/sh\nmount -t f2fs -o ro,norecovery /dev/sda12 /mnt\nblockdev --setro /dev/sda12\n",
        &["/dev/sda12", "blockdev --setro"],
    );
}

#[test]
fn a_read_write_mount_or_one_of_no_said_filesystem_is_refused() {
    refused(
        "etc/fstab",
        "/dev/disk/by-partlabel/modem /modem vfat defaults 0 0\n",
        &["modem", "read-write"],
    );
    refused(
        "etc/fstab",
        "PARTLABEL=modem /modem auto ro,noload 0 0\n",
        &["modem", "filesystem"],
    );
    refused(
        "usr/libexec/x",
        "#!/bin/sh\nif ! mount -o ro \"$root/dev/disk/by-partlabel/$part\" \"$mnt/$part\"; then :; fi\n",
        &["$part"],
    );
}

/// The forms a script or a unit writes a command in: a prefix of `Exec*=` (systemd.service(5), "Command lines"), a
/// subshell, a substitution, `sh -c`, and a name given by `local` or `export` (sh(1)).
#[test]
fn a_mount_is_seen_however_its_command_is_written() {
    let persist = "/dev/disk/by-partlabel/persist";
    for command in [
        format!("ExecStart=mount -o ro -t ext4 {persist} /x\n"),
        format!("ExecStartPre=-/bin/mount -o ro -t ext4 {persist} /x\n"),
        format!("(mount -o ro -t ext4 {persist} /x)\n"),
        format!("said=$(mount -o ro -t ext4 {persist} /x)\n"),
        format!("sh -c 'mount -o ro -t ext4 {persist} /x'\n"),
        format!("f() {{ local dev={persist}; mount -o ro -t ext4 \"$dev\" /x; }}\n"),
        format!("export DEV={persist}\nmount -o ro -t ext4 $DEV /x\n"),
    ] {
        refused("usr/libexec/x", &command, &["persist", "noload"]);
    }
    // set writable again before the mount is not read-only
    refused(
        "usr/libexec/x",
        &format!("blockdev --setro {persist}\nblockdev --setrw {persist}\nmount -t ext4 -o ro,noload {persist} /x\n"),
        &["blockdev --setro"],
    );
}

#[test]
fn a_message_that_says_mount_is_no_mount_and_what_is_mounted_as_the_root_is_the_root() {
    accepted(
        "usr/libexec/x",
        "#!/bin/sh\ndev=/dev/disk/by-partlabel/vendor\nblockdev --setro \"$dev\"\nmount -t ext4 -o ro,noload \"$dev\" /mnt || echo \"cannot mount $dev; see the log\" >&2\n",
    );
    accepted(
        "etc/fstab",
        "/dev/mmcblk1p2 / ext4 rw 0 1\n/dev/mapper/root / ext4 rw 0 1\n",
    );
}

/// Debian's tqftpserv mounts the phone's calibration partition `ro,noatime`, naming it by a variable.
#[test]
fn the_captured_script_of_debians_tqftpserv_is_refused() {
    refused(
        "usr/libexec/tqftpserv/populate-readwrite.sh",
        include_str!("fixtures/mounts/tqftpserv-1.3-1-populate-readwrite.sh"),
        &["persist"],
    );
}

/// The shared modem part brings the package of that script, so it sets the device the script mounts read-only, as the
/// device appears: udev says a device is there (and systemd starts the unit, which requires it) only once the rule's
/// `RUN` has ended (udev(7)).
#[test]
fn the_shared_modem_part_makes_the_calibration_partition_a_read_only_device() {
    let file =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../parts/qcom/modem-userland.toml");
    let part = part::read(&std::fs::read_to_string(file).unwrap()).unwrap();
    let rules: Vec<&str> = part
        .file
        .iter()
        .filter(|f| f.path.starts_with("etc/udev/rules.d/"))
        .flat_map(|f| f.content.lines())
        .filter(|l| !l.starts_with('#'))
        .collect();
    assert_eq!(
        rules,
        ["ACTION!=\"remove\", SUBSYSTEM==\"block\", ENV{PARTNAME}==\"persist\", RUN+=\"/bin/sh -c 'exec blockdev --setro /dev/%k'\""]
    );
}

#[test]
fn a_mount_that_cannot_write_is_accepted() {
    accepted(
        "usr/libexec/x",
        "#!/bin/sh\ndev=/dev/disk/by-partlabel/vendor\nblockdev --setro \"$dev\"\nmount -t ext4 -o ro,noload \"$dev\" /mnt\n",
    );
    accepted(
        "etc/fstab",
        "# PARTLABEL=vendor /vendor ext4 rw 0 0\nPARTLABEL=modem /modem vfat ro 0 0\n/dev/disk/by-partlabel/dsp /dsp squashfs ro,nosuid 0 0\n",
    );
    // the partition the root is installed on is ours to write; what is no partition of the storage is not judged
    accepted(
        "etc/fstab",
        "PARTLABEL=userdata / ext4 rw,noatime 0 1\ntmpfs /tmp tmpfs rw 0 0\n",
    );
    accepted(
        "usr/libexec/x",
        "#!/bin/sh\nmount -t proc proc /proc\nmount --move /dev /mm/dev\necho \"cannot mount the partition\"\nmountpoint -q /dev/disk/by-partlabel/vendor\n",
    );
}
