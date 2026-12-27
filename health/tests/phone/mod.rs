//! A made-up phone that came up well from its own storage, under LPOCO_HEALTH_ROOT; a test breaks one fact of it.
//!
//! Where each made-up phone's text comes from (tests/fixtures/came-up):
//! - vm-mounts, vm-ext4-options, vm-system_a.uevent, vm-petter.cmdline, vm-kmsg: captured in a virtual machine from
//!   inside a root entered by lpoco-bringup's [boot.root] under lpoco-lease-petter (bringup/tests/root_qemu.rs,
//!   `the_judge_of_a_storage_start...`); a test replaces node names, numbers and the line's values;
//! - walleye-slot-a-cmdline, walleye-slot-b-cmdline: the words that identify nobody of walleye's two captured command
//!   lines (google-walleye-lab procedures/steps/fixtures, stage2-run9-new-slot-read and android-b-cmdline): slot a's
//!   is cut before `androidboot.slot_suffix`, as the bootloader left it;
//! - qbootctl-print: typed from the format qbootctl 0.2.2 prints (qbootctl.c, `dump_info`); no print of a phone is
//!   captured in any lab;
//! - ../report-surya-healthy.jsonl: a report captured on surya; ../up/show-*: what systemctl shows of the writer's
//!   service (tests/up.rs); the lines of walleye's and surya's petter: `--window 300 --hard-limit none
//!   --lease-ahead 660` (surya-lab device.toml, `[procedures.surya-default-boot]`).

// each test file uses the part of it that its command needs
#![allow(dead_code)]

use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

pub const RUNNER: &str = env!("CARGO_BIN_EXE_lpoco-health");
pub const FIXTURES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures");

/// The boot the captured report is of.
pub const BOOT: &str = "f5f9f3a1-4db2-4696-a1bb-0d8216ada113";
pub const WINDOW: u64 = 300;
pub const AHEAD: u64 = 660;

pub fn fixture(name: &str) -> String {
    fs::read_to_string(Path::new(FIXTURES).join(name)).unwrap()
}

/// The known gaps the report was captured under (tests/verdict.rs).
const DECLARED: &str = "surya-health.env";

/// A made-up phone's partition: its node, the number of its entry and its name.
pub type Part = (&'static str, u32, &'static str);

pub const WALLEYE: [Part; 4] = [
    ("sda11", 11, "boot_a"),
    ("sda22", 22, "system_a"),
    ("sda32", 32, "boot_b"),
    ("sda43", 43, "system_b"),
];
pub const SURYA: [Part; 2] = [("sda40", 40, "boot"), ("sda50", 50, "userdata")];

pub struct Phone {
    pub root: PathBuf,
}

impl Phone {
    /// A phone that came up well: a root over `node` of `parts`, booted long past the petter's window.
    pub fn new(name: &str, parts: &[Part], node: &'static str, cmdline: &str) -> Phone {
        let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("came-up-{name}"));
        let _ = fs::remove_dir_all(&root);
        let phone = Phone { root };
        phone.put("etc/lpoco-health/health.env", &fixture(DECLARED));
        phone.put("proc/sys/kernel/random/boot_id", &format!("{BOOT}\n"));
        phone.put("proc/uptime", "1000.42 7.00\n");
        phone.put("proc/mounts", &fixture("came-up/vm-mounts"));
        phone.put("proc/cmdline", cmdline);
        phone.dir("sys/fs/ext4/features");
        phone.ext4(node);
        let uevent = fixture("came-up/vm-system_a.uevent");
        for (part, number, partname) in parts {
            let said: String = uevent
                .lines()
                .map(|line| match line.split_once('=').unwrap().0 {
                    "DEVNAME" => format!("DEVNAME={part}\n"),
                    "PARTN" => format!("PARTN={number}\n"),
                    "PARTNAME" => format!("PARTNAME={partname}\n"),
                    _ => format!("{line}\n"),
                })
                .collect();
            phone.put(&format!("sys/class/block/{part}/uevent"), &said);
            let read_only = u8::from(*part == node);
            phone.put(
                &format!("sys/class/block/{part}/ro"),
                &format!("{read_only}\n"),
            );
        }
        phone.put(
            "var/lib/lpoco-health/latest.jsonl",
            &fixture("report-surya-healthy.jsonl"),
        );
        phone.petter(345, &[]);
        phone.put("dev/kmsg", &fixture("came-up/vm-kmsg"));
        phone.put(
            "etc/lpoco-health/up.env",
            "LEASE=/run/phone/lease\nWELL=/usr/bin/systemctl is-active --quiet ssh.service\n",
        );
        phone.put("run/phone/lease", "1500\n");
        phone.program("usr/bin/systemctl", "stand-in-systemctl");
        phone.put("usr/bin/state-lpoco-up.timer", "active\n");
        phone.shows("show-wrote");
        phone
    }

    /// Walleye's two slots, booted a: its own captured command line, the root on system_a.
    pub fn walleye(name: &str) -> Phone {
        let cmdline = fixture("came-up/walleye-slot-a-cmdline");
        let phone = Phone::new(name, &WALLEYE, "sda22", &cmdline);
        phone.qbootctl();
        phone
    }

    /// The stand-in qbootctl, which prints the captured format's two slots.
    pub fn qbootctl(&self) {
        self.program("usr/bin/qbootctl", "stand-in-qbootctl");
        self.put("usr/bin/qbootctl-print", &fixture("came-up/qbootctl-print"));
    }

    /// Surya's one root on userdata: no slots.
    pub fn surya(name: &str) -> Phone {
        Phone::new(
            name,
            &SURYA,
            "sda50",
            "androidboot.hardware=qcom rootwait\n",
        )
    }

    pub fn dir(&self, path: &str) {
        fs::create_dir_all(self.root.join(path)).unwrap();
    }

    pub fn put(&self, path: &str, text: &str) {
        self.put_bytes(path, text.as_bytes());
    }

    pub fn put_bytes(&self, path: &str, bytes: &[u8]) {
        let path = self.root.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, bytes).unwrap();
    }

    pub fn read(&self, path: &str) -> Option<String> {
        fs::read_to_string(self.root.join(path)).ok()
    }

    pub fn gone(&self, path: &str) {
        fs::remove_file(self.root.join(path)).unwrap();
    }

    pub fn program(&self, path: &str, stand_in: &str) {
        let path = self.root.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::os::unix::fs::symlink(Path::new(FIXTURES).join(stand_in), path).unwrap();
    }

    /// A filesystem of ext4 on `node`, mounted as the captured root's lower is.
    pub fn ext4(&self, node: &str) {
        self.dir(&format!("sys/fs/ext4/{node}"));
        self.put(
            &format!("proc/fs/ext4/{node}/options"),
            &fixture("came-up/vm-ext4-options"),
        );
    }

    /// The captured petter's line with the default boot's bounds and this phone's lease, and `changed` over them.
    pub fn petter(&self, pid: u32, changed: &[(&str, &str)]) {
        let line = fixture("came-up/vm-petter.cmdline");
        let mut words: Vec<String> = line
            .trim_end_matches('\0')
            .split('\0')
            .map(Into::into)
            .collect();
        let window = WINDOW.to_string();
        let ahead = AHEAD.to_string();
        let ours = [
            ("--window", window.as_str()),
            ("--lease-ahead", ahead.as_str()),
            ("--lease", "/run/phone/lease"),
        ];
        for (flag, value) in ours.iter().chain(changed) {
            let at = words.iter().position(|w| w == flag).unwrap();
            words[at + 1] = value.to_string();
        }
        self.put(
            &format!("proc/{pid}/cmdline"),
            &words.iter().map(|w| format!("{w}\0")).collect::<String>(),
        );
    }

    pub fn shows(&self, shown: &str) {
        self.put(
            "usr/bin/show-lpoco-up.service",
            &fixture(&format!("up/{shown}")),
        );
    }

    pub fn report(&self, change: impl Fn(&mut Value)) {
        let report: String = fixture("report-surya-healthy.jsonl")
            .lines()
            .map(|line| {
                let mut row: Value = serde_json::from_str(line).unwrap();
                change(&mut row);
                format!("{row}\n")
            })
            .collect();
        self.put("var/lib/lpoco-health/latest.jsonl", &report);
    }

    /// Runs a command of lpoco-health on this phone: the exit status and what it printed.
    pub fn runs(&self, args: &[&str]) -> (i32, String) {
        let out = Command::new(RUNNER)
            .args(args)
            .env("LPOCO_HEALTH_ROOT", &self.root)
            .output()
            .unwrap();
        let said = String::from_utf8_lossy(&out.stdout).into_owned();
        let code = out
            .status
            .code()
            .unwrap_or_else(|| panic!("{args:?}: {}", String::from_utf8_lossy(&out.stderr)));
        (code, said)
    }

    /// A command that answers with one line of JSON: its exit status and the answer.
    pub fn asks(&self, args: &[&str]) -> (i32, Value) {
        let (code, said) = self.runs(args);
        assert_eq!(said.trim_end().lines().count(), 1, "{code}: {said}");
        (code, serde_json::from_str(&said).unwrap())
    }
}
