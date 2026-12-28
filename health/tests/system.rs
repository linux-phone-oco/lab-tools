//! Each report says what it was written on (health/README.md, "What a report was written on"): the set its root
//! was made as, the kernel that runs, and what `/` stands on - what a reader that asks whose report this is
//! decides by. The runner is run whole against a made-up phone under LPOCO_HEALTH_ROOT, with one made-up check.
//!
//! Captured values (tests/fixtures/system), surya's unless said:
//! - composition, packages: the two files of its written set 24b0ede369cb (the lab's root folder), so their sums are
//!   the ones surya-lab's device.toml declares in [procedures.surya-kept-base];
//! - surya-proven-3-notes: `.notes` of that set's kernel (vmlinux of int/surya/proven/fd78d17954a8/3), whose
//!   `readelf -n` says BUILD_ID; RELEASE and VERSION are the strings its Image carries;
//! - surya-root-in-memory-mounts: surya-lab procedures/steps/tests/fixtures/root-in-memory-mounts.cap;
//! - ../came-up/walleye-slot-a-cmdline: walleye's captured command line; its sum is sha256sum's.

mod phone;

use phone::{fixture, Phone, FIXTURES};
use serde_json::{json, Value};
use std::path::Path;
use std::process::Command;

const COMPOSITION_SHA256: &str = "fbb6430f6b310ed646f49041d035f08667dd537675b4def399ad924f79e4bfd5";
const PACKAGES_SHA256: &str = "1ab25d85251a7fc312b1fa9e0bd2ddf5d997963beb3556205b886bc986bb55d6";
const BUILD_ID: &str = "674cfcaff8d2d390c7c2a691c3c1101f54ab8fd8";
const RELEASE: &str = "7.1.0-sm7150-proven-3";
const VERSION: &str = "#1 SMP PREEMPT 2026-12-25 00:00:00 UTC";
const CMDLINE_SHA256: &str = "35cf842ff958850aae192227b94b8dff6dec669ba922b4b0f57d4667c2b78660";

/// Surya's root on userdata, with the kernel and the set of its written one.
fn written(name: &str) -> Phone {
    let phone = Phone::surya(name);
    let bytes = |name: &str| std::fs::read(Path::new(FIXTURES).join(name)).unwrap();
    phone.put_bytes("usr/share/osfact/composition", &bytes("system/composition"));
    phone.put_bytes("usr/share/osfact/packages", &bytes("system/packages"));
    phone.put_bytes("sys/kernel/notes", &bytes("system/surya-proven-3-notes"));
    phone.put("proc/sys/kernel/osrelease", &format!("{RELEASE}\n"));
    phone.put("proc/sys/kernel/version", &format!("{VERSION}\n"));
    phone.put("proc/cmdline", &fixture("came-up/walleye-slot-a-cmdline"));
    phone.put(
        "usr/lib/lpoco-health/checks/base/10-made-up.sh",
        "echo 'pass made-up kernel here'\n",
    );
    phone.put("bin/logger", "#!/bin/sh\n");
    assert!(Command::new("chmod")
        .arg("755")
        .arg(phone.root.join("bin/logger"))
        .status()
        .unwrap()
        .success());
    phone
}

/// Runs the suite on the made-up phone; the one line of its report.
fn line(phone: &Phone) -> Value {
    let o = Command::new("timeout")
        .arg("60")
        .arg(phone::RUNNER)
        .arg("run")
        .env("LPOCO_HEALTH_ROOT", &phone.root)
        .env(
            "PATH",
            format!(
                "{}:{}",
                phone.root.join("bin").display(),
                std::env::var("PATH").unwrap()
            ),
        )
        .output()
        .unwrap();
    assert_eq!(
        o.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&o.stderr)
    );
    let report = phone.read("var/lib/lpoco-health/latest.jsonl").unwrap();
    assert_eq!(report.lines().count(), 1, "{report}");
    serde_json::from_str(&report).unwrap()
}

#[test]
fn a_report_of_a_written_root_says_its_set_its_kernel_and_where_it_stands() {
    let row = line(&written("system-written"));
    assert_eq!(
        row["set_sums"],
        json!({"composition_sha256": COMPOSITION_SHA256, "packages_sha256": PACKAGES_SHA256}),
        "{row}"
    );
    assert_eq!(
        row["root"],
        json!({"kind": "storage", "partition": "userdata"}),
        "{row}"
    );
    assert_eq!(row["kernel"], RELEASE, "{row}");
    assert_eq!(row["kernel_version"], VERSION, "{row}");
    assert_eq!(row["kernel_build_id"], BUILD_ID, "{row}");
    assert_eq!(row["cmdline_sha256"], CMDLINE_SHA256, "{row}");
}

/// A command line can carry the phone's serial number: a report holds its sum and never a word of it.
#[test]
fn a_report_never_says_the_command_line() {
    let phone = written("system-cmdline");
    line(&phone);
    let report = phone.read("var/lib/lpoco-health/latest.jsonl").unwrap();
    for word in fixture("came-up/walleye-slot-a-cmdline").split_whitespace() {
        assert!(!report.contains(word), "{word} in {report}");
    }
}

#[test]
fn a_report_of_a_root_in_memory_says_memory() {
    let phone = written("system-memory");
    phone.put(
        "proc/mounts",
        &fixture("system/surya-root-in-memory-mounts"),
    );
    let row = line(&phone);
    assert_eq!(row["root"], json!({"kind": "memory"}), "{row}");
}

#[test]
fn what_cannot_be_read_is_said_as_not_known_never_guessed() {
    let phone = written("system-not-known");
    phone.put("sys/class/block/sda50/ro", "0\n");
    phone.gone("usr/share/osfact/packages");
    phone.gone("sys/kernel/notes");
    phone.gone("proc/sys/kernel/osrelease");
    let row = line(&phone);
    // an empty word would read as another kernel than the declared one
    assert_eq!(row["kernel"], Value::Null, "{row}");
    assert_eq!(row["root"]["kind"], "not_known", "{row}");
    assert!(
        row["root"]["why"]
            .as_str()
            .is_some_and(|why| why.contains("sda50 is writable")),
        "{row}"
    );
    assert_eq!(
        row["set_sums"],
        Value::Null,
        "one of the two files is no set: {row}"
    );
    assert_eq!(row["kernel_build_id"], Value::Null, "{row}");
}
