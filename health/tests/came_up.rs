//! `lpoco-health came-up`: the one judge of "the default came up well from storage", run on made-up phones under
//! LPOCO_HEALTH_ROOT (phone/mod.rs, where their texts come from). Each test breaks one fact of a phone that is well
//! and reads which fact the answer refuses.

mod phone;

use phone::{fixture, Phone, AHEAD, BOOT, WALLEYE, WINDOW};
use serde_json::Value;

trait Judged {
    /// The exit status and the answer, one line of JSON.
    fn came_up(&self) -> (i32, Value);
    /// Asserts the verdict, its exit status, and that exactly the facts of `refused` are refused.
    fn answers(&self, verdict: &str, refused: &[&str]) -> Value;
}

impl Judged for Phone {
    fn came_up(&self) -> (i32, Value) {
        self.asks(&["came-up"])
    }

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
    phone.qbootctl();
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
    let said = form.answers("cannot_tell", &["slot"]).to_string();
    // a partition's GUID can tell one phone from another: the answer never carries it
    assert!(!said.contains("2b0c-44"), "{said}");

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

/// The day's lines judge a run the phone held by itself (part health/day, health/README.md), and stay in every report
/// until `day end`: they say nothing of how this start came up.
#[test]
fn a_failed_day_says_nothing_of_how_this_start_came_up() {
    let phone = Phone::surya("a-day-failed");
    phone.report(|row| {
        if row["test"] == "root-fills-its-partition" {
            row["test"] = "day-held".into();
            row["outcome"] = "fail".into();
        }
    });
    phone.answers("well", &[]);
    let (code, said) = phone.runs(&["verdict"]);
    assert_eq!(code, 3, "the run's own verdict keeps it: {said}");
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
