//! The suite check of the storage under / (docs backlog storage-check-reads-busybox-df): how full / is, and
//! whether the system fills its partition, read with `df -Pk /`, the form busybox and coreutils both answer.
//! Run here with a made-up phone whose `df` is a stand-in on PATH printing what each program printed.
//!
//! Where each expected value comes from (a check names its source):
//! - busybox's refusal of `--output` and its `df -Pk` lines: tests/fixtures/storage/busybox-1.37.0-*, printed
//!   on the lab machine on 2026-12-23 by busybox 1.37.0 of lab-tools' nixpkgs pin (the version walleye's root has,
//!   1.37.0-r32); the same refusal from the ramdisk's busybox 1.36.1 is google-walleye-lab
//!   research/walleye-bootimage/2026-12-23-root-says-healthy/busybox-df.txt. The disk's own name is replaced by
//!   /dev/mapper/root, nothing else;
//! - coreutils' line: tests/fixtures/storage/coreutils-9.12-df-Pk.stdout, the same disk the same minute;
//! - the columns: POSIX df -P, "Filesystem 1024-blocks Used Available Capacity Mounted on"
//!   (pubs.opengroup.org/onlinepubs/9699919799/utilities/df.html, STDOUT), one line for each file system;
//! - 927 GB: 972549812 blocks of 1024 bytes, shifted by 30;
//! - the output line: suite/lib.sh `say`: `RESULT TEST COMPONENT DETAIL`.

use std::fs;
use std::os::unix::fs::{symlink, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process::Command;

const CHECK: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/suite/checks/base/10-storage.sh"
);
const LIB: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/suite/lib.sh");
const FIXTURES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/storage");

/// The bytes of the partition the fixtures' file system is on, when it fills it: 972549812 KiB.
const PARTITION_BYTES: u64 = 972_549_812 * 1024;

fn script(dir: &Path, name: &str, body: &str) {
    let p = dir.join(name);
    fs::write(&p, format!("#!/bin/sh\n{body}")).unwrap();
    fs::set_permissions(&p, fs::Permissions::from_mode(0o755)).unwrap();
}

/// A `df` that refuses `--output` in busybox's words and answers `-P` with the fixture named.
fn busybox_df(dir: &Path, answer: &str) {
    script(
        dir,
        "df",
        &format!(
            "for a in \"$@\"; do case $a in --*) cat {FIXTURES}/busybox-1.37.0-df-output-pcent.stderr >&2; exit 1;; esac; done\n\
             cat {FIXTURES}/{answer}.stdout\n\
             [ ! -f {FIXTURES}/{answer}.stderr ] || {{ cat {FIXTURES}/{answer}.stderr >&2; exit 1; }}\n"
        ),
    );
}

/// A made-up phone with the tools the check's own lines use and nothing else: no findmnt, no blockdev.
fn phone(name: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!("storage-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    let bin = root.join("bin");
    fs::create_dir_all(&bin).unwrap();
    for tool in ["timeout", "sh", "awk", "tail", "cat", "rm", "tr"] {
        let path = std::env::split_paths(&std::env::var_os("PATH").unwrap())
            .map(|d| d.join(tool))
            .find(|p| p.is_file())
            .unwrap_or_else(|| panic!("{tool} is not on the host's PATH"));
        symlink(path, bin.join(tool)).unwrap();
    }
    root
}

/// The check's lines, one for each test it makes.
fn run(root: &Path) -> Vec<String> {
    let o = Command::new("timeout")
        .args(["20", "sh", CHECK])
        .env("PATH", root.join("bin"))
        .env("LPOCO_HEALTH_LIB", LIB)
        .output()
        .unwrap();
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    String::from_utf8_lossy(&o.stdout)
        .lines()
        .map(str::to_string)
        .collect()
}

fn line<'a>(said: &'a [String], test: &str) -> &'a str {
    said.iter()
        .find(|l| l.split(' ').nth(1) == Some(test))
        .unwrap_or_else(|| panic!("no line for {test} in {said:?}"))
}

#[test]
fn on_a_busybox_root_the_room_is_read_and_passes() {
    let root = phone("busybox");
    busybox_df(&root.join("bin"), "busybox-1.37.0-df-Pk");
    let said = run(&root);
    assert_eq!(
        line(&said, "root-has-room"),
        "pass root-has-room kernel / is 81% full"
    );
}

#[test]
fn coreutils_line_is_read_the_same_way() {
    let root = phone("coreutils");
    script(
        &root.join("bin"),
        "df",
        &format!("cat {FIXTURES}/coreutils-9.12-df-Pk.stdout\n"),
    );
    let said = run(&root);
    assert_eq!(
        line(&said, "root-has-room"),
        "pass root-has-room kernel / is 82% full"
    );
}

#[test]
fn a_root_at_ninety_percent_fails_with_its_number() {
    // coreutils' own line with its capacity column set to 90: the bound itself
    let root = phone("full");
    let text = fs::read_to_string(format!("{FIXTURES}/coreutils-9.12-df-Pk.stdout")).unwrap();
    assert!(text.contains(" 82% /"));
    let full = root.join("full.stdout");
    fs::write(&full, text.replace(" 82% /", " 90% /")).unwrap();
    script(
        &root.join("bin"),
        "df",
        &format!("cat {}\n", full.display()),
    );
    let said = run(&root);
    assert_eq!(
        line(&said, "root-has-room"),
        "fail root-has-room kernel / is 90% full"
    );
}

#[test]
fn a_df_that_reads_no_number_is_not_known_never_a_failure() {
    // busybox's answer where it finds no mount point: the heading alone, and its word on standard error
    let root = phone("nonumber");
    busybox_df(&root.join("bin"), "busybox-1.37.0-df-Pk-no-mount");
    let said = run(&root);
    let room = line(&said, "root-has-room");
    assert!(
        room.starts_with("skip root-has-room kernel not known:"),
        "{room}"
    );
    // root-writable is left out: it writes one file under the host's /var/tmp, which the tests here share
    assert!(
        line(&said, "root-fills-its-partition").starts_with("skip "),
        "{said:?}"
    );
}

#[test]
fn with_no_df_at_all_the_room_is_not_known() {
    let root = phone("nodf");
    let said = run(&root);
    assert!(
        line(&said, "root-has-room").starts_with("skip root-has-room kernel not known:"),
        "{said:?}"
    );
}

#[test]
fn without_findmnt_and_blockdev_the_partition_is_not_measured() {
    let root = phone("nopart");
    busybox_df(&root.join("bin"), "busybox-1.37.0-df-Pk");
    let said = run(&root);
    assert!(
        line(&said, "root-fills-its-partition").starts_with("skip root-fills-its-partition kernel"),
        "{said:?}"
    );
}

#[test]
fn a_system_that_fills_its_partition_passes_by_busybox_df_too() {
    let root = phone("fills");
    let bin = root.join("bin");
    busybox_df(&bin, "busybox-1.37.0-df-Pk");
    script(&bin, "findmnt", "echo /dev/mapper/root\n");
    script(&bin, "blockdev", &format!("echo {PARTITION_BYTES}\n"));
    let said = run(&root);
    assert_eq!(
        line(&said, "root-fills-its-partition"),
        "pass root-fills-its-partition kernel the system is 927 GB on a partition of 927 GB"
    );
}

#[test]
fn a_system_left_at_half_its_partition_fails() {
    let root = phone("half");
    let bin = root.join("bin");
    busybox_df(&bin, "busybox-1.37.0-df-Pk");
    script(&bin, "findmnt", "echo /dev/mapper/root\n");
    script(&bin, "blockdev", &format!("echo {}\n", PARTITION_BYTES * 2));
    let said = run(&root);
    assert_eq!(
        line(&said, "root-fills-its-partition"),
        "fail root-fills-its-partition kernel the system is 927 GB on a partition of 1854 GB"
    );
}
