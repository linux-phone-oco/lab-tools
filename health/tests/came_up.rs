//! `lpoco-health came-up`: the one judge of "the default came up well from storage", run on made-up phones under
//! LPOCO_HEALTH_ROOT. Each test breaks one fact of a phone that is well and reads which fact the answer refuses.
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

use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

const RUNNER: &str = env!("CARGO_BIN_EXE_lpoco-health");
const FIXTURES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures");

/// The boot the captured report is of.
const BOOT: &str = "f5f9f3a1-4db2-4696-a1bb-0d8216ada113";
const WINDOW: u64 = 300;
const AHEAD: u64 = 660;

fn fixture(name: &str) -> String {
    fs::read_to_string(Path::new(FIXTURES).join(name)).unwrap()
}

/// The known gaps the report was captured under (tests/verdict.rs).
const DECLARED: &str = "surya-health.env";

/// A made-up phone's partition: its node, the number of its entry and its name.
type Part = (&'static str, u32, &'static str);

const WALLEYE: [Part; 4] = [
    ("sda11", 11, "boot_a"),
    ("sda22", 22, "system_a"),
    ("sda32", 32, "boot_b"),
    ("sda43", 43, "system_b"),
];
const SURYA: [Part; 2] = [("sda40", 40, "boot"), ("sda50", 50, "userdata")];

struct Phone {
    root: PathBuf,
}

impl Phone {
    /// A phone that came up well: a root over `node` of `parts`, booted long past the petter's window.
    fn new(name: &str, parts: &[Part], node: &'static str, cmdline: &str) -> Phone {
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
    fn walleye(name: &str) -> Phone {
        let cmdline = fixture("came-up/walleye-slot-a-cmdline");
        let phone = Phone::new(name, &WALLEYE, "sda22", &cmdline);
        phone.program("usr/bin/qbootctl", "stand-in-qbootctl");
        phone.put("usr/bin/qbootctl-print", &fixture("came-up/qbootctl-print"));
        phone
    }

    /// Surya's one root on userdata: no slots.
    fn surya(name: &str) -> Phone {
        Phone::new(
            name,
            &SURYA,
            "sda50",
            "androidboot.hardware=qcom rootwait\n",
        )
    }

    fn dir(&self, path: &str) {
        fs::create_dir_all(self.root.join(path)).unwrap();
    }

    fn put(&self, path: &str, text: &str) {
        let path = self.root.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    fn gone(&self, path: &str) {
        fs::remove_file(self.root.join(path)).unwrap();
    }

    fn program(&self, path: &str, stand_in: &str) {
        let path = self.root.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::os::unix::fs::symlink(Path::new(FIXTURES).join(stand_in), path).unwrap();
    }

    /// A filesystem of ext4 on `node`, mounted as the captured root's lower is.
    fn ext4(&self, node: &str) {
        self.dir(&format!("sys/fs/ext4/{node}"));
        self.put(
            &format!("proc/fs/ext4/{node}/options"),
            &fixture("came-up/vm-ext4-options"),
        );
    }

    /// The captured petter's line with the default boot's bounds and this phone's lease, and `changed` over them.
    fn petter(&self, pid: u32, changed: &[(&str, &str)]) {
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

    fn shows(&self, shown: &str) {
        self.put(
            "usr/bin/show-lpoco-up.service",
            &fixture(&format!("up/{shown}")),
        );
    }

    fn report(&self, change: impl Fn(&mut Value)) {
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

    /// The exit status and the answer, one line of JSON.
    fn came_up(&self) -> (i32, Value) {
        let out = Command::new(RUNNER)
            .arg("came-up")
            .env("LPOCO_HEALTH_ROOT", &self.root)
            .output()
            .unwrap();
        let said = String::from_utf8_lossy(&out.stdout).into_owned();
        let errors = String::from_utf8_lossy(&out.stderr);
        assert_eq!(said.trim_end().lines().count(), 1, "{said}{errors}");
        (
            out.status.code().unwrap(),
            serde_json::from_str(&said).unwrap(),
        )
    }

    /// Asserts the verdict, its exit status, and that exactly the facts of `refused` are refused.
    fn answers(&self, verdict: &str, refused: &[&str]) -> Value {
        let (code, answer) = self.came_up();
        let facts: Vec<&str> = answer["refused"]
            .as_array()
            .unwrap()
            .iter()
            .map(|r| r["fact"].as_str().unwrap())
            .collect();
        assert_eq!(facts, refused, "{}: {answer:#}", self.root.display());
        assert_eq!(answer["verdict"], verdict, "{answer:#}");
        let expected = match verdict {
            "well" => 0,
            "not_well" => 3,
            "not_yet" => 4,
            _ => 2,
        };
        assert_eq!(code, expected, "{answer:#}");
        answer
    }
}

#[test]
fn a_slot_phone_that_came_up_from_storage_is_well() {
    let phone = Phone::walleye("walleye");
    let answer = phone.answers("well", &[]);
    assert_eq!(answer["boot_id"], BOOT);
    assert_eq!(answer["uptime_s"], 1000);
    assert_eq!(answer["root"]["node"], "sda22");
    assert_eq!(answer["root"]["partlabel"], "system_a");
    assert_eq!(answer["has_slots"], true);
    assert_eq!(answer["slot"]["letter"], "a");
    assert_eq!(
        answer["slot"]["sources"],
        serde_json::json!(["root_partuuid"])
    );
    assert_eq!(answer["slot"]["successful"], false);
    assert_eq!(answer["slot"]["active"], true);
    assert_eq!(answer["petter"]["window_s"], WINDOW);
    assert_eq!(answer["petter"]["lease_ahead_s"], AHEAD);
    assert_eq!(answer["up"]["lease_deadline_s"], 1500);
    assert!(answer["$schema"]
        .as_str()
        .unwrap()
        .ends_with("came-up.schema.json"));
}

#[test]
fn the_second_slot_is_read_from_both_its_sources() {
    let cmdline = fixture("came-up/walleye-slot-b-cmdline");
    let phone = Phone::new("walleye-b", &WALLEYE, "sda43", &cmdline);
    phone.program("usr/bin/qbootctl", "stand-in-qbootctl");
    phone.put("usr/bin/qbootctl-print", &fixture("came-up/qbootctl-print"));
    let answer = phone.answers("well", &[]);
    assert_eq!(answer["slot"]["letter"], "b");
    assert_eq!(
        answer["slot"]["sources"],
        serde_json::json!(["cmdline_slot_suffix", "root_partuuid"])
    );
    assert_eq!(answer["slot"]["successful"], true);
    assert_eq!(answer["slot"]["active"], false);
}

#[test]
fn a_phone_with_no_slots_is_well_with_no_slot_facts() {
    let answer = Phone::surya("surya").answers("well", &[]);
    assert_eq!(answer["has_slots"], false);
    assert!(answer.get("slot").is_none(), "{answer:#}");
    assert_eq!(answer["root"]["partlabel"], "userdata");
}

#[test]
fn a_root_that_is_not_an_overlay_over_a_read_only_partition_is_not_from_storage() {
    let memory = Phone::surya("memory");
    memory.put(
        "proc/mounts",
        "rootfs / rootfs rw 0 0\ntmpfs / tmpfs rw,relatime 0 0\n",
    );
    memory.answers("not_well", &["root"]);

    let written = Phone::surya("lower-written");
    let options = fixture("came-up/vm-ext4-options").replace("norecovery\n", "");
    written.put("proc/fs/ext4/sda50/options", &options);
    written.answers("not_well", &["root"]);

    let two = Phone::surya("two-lowers");
    two.ext4("sda40");
    two.answers("cannot_tell", &["root"]);

    let writable = Phone::surya("writable-node");
    writable.put("sys/class/block/sda50/ro", "0\n");
    writable.answers("not_well", &["root"]);

    let unnamed = Phone::surya("no-partition");
    unnamed.gone("sys/class/block/sda50/uevent");
    unnamed.answers("cannot_tell", &["root"]);
}

#[test]
fn the_booted_slot_is_told_only_when_its_sources_say_one() {
    let none = Phone::walleye("no-source");
    none.put("proc/cmdline", "androidboot.hardware=walleye rootwait\n");
    none.answers("cannot_tell", &["slot"]);

    let split = Phone::walleye("sources-disagree");
    let cmdline = fixture("came-up/walleye-slot-a-cmdline");
    split.put(
        "proc/cmdline",
        &format!("{} androidboot.slot_suffix=_b\n", cmdline.trim_end()),
    );
    split.answers("cannot_tell", &["slot"]);

    let other = Phone::walleye("no-system-partition");
    other.put(
        "proc/cmdline",
        "root=PARTUUID=0000000b-0000-0000-0000-000000000000\n",
    );
    other.answers("cannot_tell", &["slot"]);

    let form = Phone::walleye("partuuid-form");
    form.put("proc/cmdline", "root=PARTUUID=2b0c-44\n");
    form.answers("cannot_tell", &["slot"]);

    let tree = Phone::walleye("device-tree-disagrees");
    tree.put("proc/device-tree/firmware/android/slot_suffix", "_b\0");
    tree.answers("cannot_tell", &["slot"]);

    let across = Phone::walleye("root-of-the-other-slot");
    across.put(
        "proc/cmdline",
        "androidboot.slot_suffix=_b root=PARTUUID=0000002b-0000-0000-0000-000000000000\n",
    );
    across.answers("not_well", &["slot"]);

    let dumb = Phone::walleye("no-qbootctl");
    dumb.gone("usr/bin/qbootctl");
    dumb.answers("cannot_tell", &["slot"]);

    let mute = Phone::walleye("qbootctl-says-nothing");
    mute.put("usr/bin/qbootctl-print", "");
    mute.answers("cannot_tell", &["slot"]);
}

#[test]
fn the_health_report_of_this_start_must_be_healthy() {
    let earlier = Phone::surya("earlier-report");
    earlier.report(|row| row["boot"] = "an-earlier-start".into());
    earlier.answers("not_yet", &["health"]);

    let unmade = Phone::surya("no-report");
    unmade.gone("var/lib/lpoco-health/latest.jsonl");
    unmade.answers("not_yet", &["health"]);

    let unhealthy = Phone::surya("unhealthy");
    unhealthy.put("etc/lpoco-health/health.env", "GAPS=''\n");
    unhealthy.answers("not_well", &["health"]);

    let broken = Phone::surya("no-json");
    broken.put("var/lib/lpoco-health/latest.jsonl", "{\n");
    broken.answers("cannot_tell", &["health"]);
}

#[test]
fn the_roots_own_beat_must_have_written_a_lease_ahead() {
    let silent = Phone::surya("no-up-env");
    silent.gone("etc/lpoco-health/up.env");
    silent.answers("not_well", &["up"]);

    let stopped = Phone::surya("timer-inactive");
    stopped.put("usr/bin/state-lpoco-up.timer", "inactive\n");
    stopped.answers("not_well", &["up"]);

    let early = Phone::surya("no-beat-yet");
    early.shows("show-none");
    early.answers("not_yet", &["up"]);

    for (name, shown) in [
        ("beat-unwell", "show-unwell"),
        ("beat-failed", "show-failed"),
    ] {
        let phone = Phone::surya(name);
        phone.shows(shown);
        phone.answers("not_well", &["up"]);
    }

    let lapsed = Phone::surya("lease-behind");
    lapsed.put("run/phone/lease", "900\n");
    lapsed.answers("not_well", &["up"]);

    let empty = Phone::surya("no-lease");
    empty.gone("run/phone/lease");
    empty.answers("not_well", &["up"]);
}

#[test]
fn the_petter_that_holds_the_boot_must_hold_it_by_a_lease_it_takes() {
    let gone = Phone::surya("no-petter");
    gone.gone("proc/345/cmdline");
    gone.answers("not_well", &["petter"]);

    let short = Phone::surya("reach-past-the-line");
    short.petter(345, &[("--lease-ahead", "600")]);
    short.answers("not_well", &["petter"]);

    let elsewhere = Phone::surya("another-lease");
    elsewhere.petter(345, &[("--lease", "/run/lab/lease")]);
    elsewhere.answers("not_well", &["petter"]);

    let two = Phone::surya("two-lines");
    two.petter(346, &[("--window", "900")]);
    two.answers("cannot_tell", &["petter"]);

    let pair = Phone::surya("a-pair");
    pair.petter(346, &[]);
    pair.answers("well", &[]);

    let unguarded = Phone::surya("unguarded");
    let log = format!(
        "{}12,500,99,-;lpoco-lease-petter: UNGUARDED: no watchdog - ...\n",
        fixture("came-up/vm-kmsg")
    );
    unguarded.put("dev/kmsg", &log);
    unguarded.answers("not_well", &["petter"]);

    let unsaid = Phone::surya("no-guard-line");
    unsaid.put("dev/kmsg", "6,1,1,-;booting\n");
    unsaid.answers("cannot_tell", &["petter"]);

    let inside = Phone::surya("inside-the-window");
    inside.put("proc/uptime", "200.00 7.00\n");
    inside.put("run/phone/lease", "800\n");
    inside.answers("not_yet", &["petter"]);

    let odd = Phone::surya("odd-line");
    odd.put("proc/345/cmdline", "/bin/lpoco-lease-petter\0--unheard\0");
    odd.answers("cannot_tell", &["petter"]);
}

#[test]
fn a_fact_that_is_wrong_outweighs_one_that_is_early_or_untold() {
    let phone = Phone::surya("outweighed");
    phone.put("proc/uptime", "200.00 7.00\n");
    phone.put("run/phone/lease", "800\n");
    phone.put("etc/lpoco-health/health.env", "GAPS=''\n");
    let answer = phone.answers("not_well", &["health", "petter"]);
    assert_eq!(answer["refused"][1]["kind"], "not_yet");
    assert!(answer["refused"][1]["why"]
        .as_str()
        .unwrap()
        .contains("200"));
}

#[test]
fn a_start_that_cannot_be_named_is_not_judged_well() {
    let phone = Phone::surya("no-boot-id");
    phone.put("proc/sys/kernel/random/boot_id", "");
    let (code, answer) = phone.came_up();
    assert_eq!(code, 2, "{answer:#}");
    assert_eq!(answer["refused"][0]["fact"], "boot", "{answer:#}");
}
