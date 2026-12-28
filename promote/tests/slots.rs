//! The procedure on a phone with slots (walleye's shape), run as a lab runs it against a stand-in phone: the first
//! default and a candidate held to N, every refusal before the phone is touched, every failure ending in the put-back
//! with its two named writes, and each row of the run held to what the phone then held.

mod common;

use common::{Kind, Lab};
use serde_json::json;

const WRITE: &str = "image-install run now --plan set/install-steps.toml";
const PREVIOUS: &str = "image-install run now --plan previous/install-steps.toml";
const ACTIVATE: &str = "devlab --device device.toml fastboot set-active now a";
const KEEP: &str = "devlab --device device.toml fastboot set-active now b";
const MARK_KEPT: &str = "adb -s SERIAL0001 shell bootctl mark-boot-successful";

fn lab(name: &str) -> Lab {
    Lab::new(name, Kind::Slots)
}

/// The kept slot again, marked, then the previous composition written back to the other, started and marked.
fn put_back(lab: &Lab) {
    let changes = lab.changes();
    assert!(
        changes.ends_with(&[PREVIOUS.to_string(), ACTIVATE.to_string()])
            && changes.contains(&MARK_KEPT.to_string()),
        "the kept slot, then the previous composition: {changes:?}"
    );
    let phone = lab.phone();
    assert_eq!(phone["current"], "a", "{phone}");
    assert_eq!(phone["successful"]["a"], true, "{phone}");
    assert_eq!(phone["partitions"]["system_a"], "previous", "{phone}");
    assert_eq!(phone["partitions"]["boot_a"], "previous", "{phone}");
    assert_eq!(phone["partitions"]["boot_b"], "android", "{phone}");
}

/// The lab's declared target slot is in the plan, which the procedure reads with image-install's own reader.
#[test]
fn a_plan_that_names_its_target_slot_is_read() {
    let lab = lab("target");
    let plan = std::fs::read_to_string(lab.plan_file()).unwrap();
    assert!(plan.contains("target_slot = \"a\""), "{plan}");
    lab.run().assert_passed();
}

#[test]
fn the_first_default_is_written_started_once_from_storage_and_only_then_marked() {
    let lab = lab("first");
    let run = lab.run();
    run.assert_passed();
    assert!(run.said.contains("as the FIRST N"), "{}", run.said);
    assert_eq!(lab.changes(), [WRITE, ACTIVATE], "{}", run.said);
    let scripts = lab.scripts();
    assert!(scripts.contains("qbootctl -m"), "{scripts}");
    assert!(
        scripts.find("lpoco-health verdict").unwrap() < scripts.find("qbootctl -m").unwrap(),
        "marked only after the health: {scripts}"
    );
    let phone = lab.phone();
    assert_eq!(phone["current"], "a");
    assert_eq!(phone["successful"]["a"], true);
    assert_eq!(phone["at"], "root", "started again after the mark");
    assert_eq!(
        phone["partitions"]["boot_b"], "android",
        "the kept slot is never written"
    );
    lab.rows_hold();
    assert_eq!(
        lab.row_ids(),
        [
            "to-bootloader",
            "kept-restart",
            "write",
            "written-to-bootloader",
            "written-active",
            "written-start",
            "written-mark",
            "marked-to-bootloader",
            "marked-restart",
        ]
    );
    assert!(
        run.said.contains("[procedures.promote] default = \"cand\""),
        "{}",
        run.said
    );
    assert!(
        !lab.dir.join("device.toml.default-cand").exists(),
        "no copy of device.toml, which holds the serial"
    );
    assert!(
        !std::fs::read_to_string(lab.file("device.toml"))
            .unwrap()
            .contains("default"),
        "the lab's own file is never written"
    );
    assert!(run.said.contains("WRITTEN, not yet PROVEN FROM STORAGE"));
}

#[test]
fn a_candidate_is_held_to_the_declared_n_and_from_our_own_default_the_kept_system_is_reached_first()
{
    let mut lab = lab("over-n");
    lab.set("default", "n");
    lab.judged(Kind::Slots, Some("n"));
    // the phone runs N from slot a, marked
    lab.set_phone(|p| {
        p["at"] = json!("root");
        p["current"] = json!("a");
        p["successful"]["a"] = json!(true);
        p["successful"]["b"] = json!(false);
    });
    let run = lab.run();
    run.assert_passed();
    assert!(run.said.contains("no worse than n"), "{}", run.said);
    assert_eq!(
        lab.changes(),
        [KEEP, MARK_KEPT, WRITE, ACTIVATE],
        "{}",
        run.said
    );
    lab.rows_hold();
    assert_eq!(
        &lab.row_ids()[..6],
        [
            "to-bootloader",
            "kept-active",
            "kept-start",
            "kept-mark",
            "kept-to-bootloader",
            "kept-restart"
        ]
    );
}

#[test]
fn the_dry_run_lists_every_moment_the_plans_lines_and_what_is_lost_and_touches_nothing() {
    let lab = lab("dry");
    lab.declare();
    let run = lab.run_with(&["--dry-run"]);
    run.assert_passed();
    for words in [
        "kept-active:",
        "written-start:",
        "previous-restart:",
        "killed:  way back KEPT+PREVIOUS",
        "once the write tool has ended",
        "LOST FOR GOOD",
        "what system_a holds now",
        "what boot_a holds now",
    ] {
        assert!(run.said.contains(words), "no {words:?} in:\n{}", run.said);
    }
    assert!(run.said.contains("dry run of"), "{}", run.said);
    assert!(
        run.said.contains(
            "put back: slot b again, then the previous composition written back to slot a"
        ),
        "{}",
        run.said
    );
    assert!(
        lab.calls().iter().all(|c| c.ends_with("--dry-run")),
        "{:?}",
        lab.calls()
    );
}

/// Each refusal of the gate, by name, with the phone untouched.
#[test]
fn what_the_judge_did_not_accept_for_this_write_is_refused_before_the_phone_is_touched() {
    let mut lab = lab("judge");
    let refused = |lab: &Lab, words: &str| {
        let run = lab.run();
        run.assert_failed_saying(words);
        assert!(lab.untouched(), "{:?}", lab.calls());
    };
    lab.set("candidate", "other");
    refused(&lab, "the judge did not accept other");
    lab.set("candidate", "cand");
    lab.set("default", "n");
    refused(
        &lab,
        "was judged as the first N, and [procedures.promote] default declares n",
    );
    lab.judged(Kind::Slots, Some("m"));
    refused(
        &lab,
        "was judged against m, and [procedures.promote] default declares n",
    );
    lab.unset("default");
    refused(&lab, "declares no default");
    lab.judged(Kind::Slots, None);
    // another root packed since the judgement
    let mut judge: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(lab.dir.join("stand/judge.json")).unwrap())
            .unwrap();
    judge["cand"]["root_sha256"] = json!("ab".repeat(32));
    std::fs::write(lab.dir.join("stand/judge.json"), judge.to_string()).unwrap();
    refused(&lab, "not the root that was judged");
}

#[test]
fn a_plan_that_writes_an_unnamed_partition_or_activates_is_refused_before_the_phone_is_touched() {
    let mut lab = lab("plan");
    lab.set("writes", "boot_{other}");
    let run = lab.run();
    run.assert_failed_saying(
        "the plan writes system_{other}, which [procedures.promote] writes does not name",
    );
    assert!(lab.untouched(), "{:?}", lab.calls());
    lab.set("writes", "boot_{other} system_{other}");
    let declaration = lab.declaration(Kind::Slots)
        + "[[install.step]]\nactivate = \"{other}\"\nvia = \"fastboot\"\n";
    lab.plan_of(&declaration);
    lab.records();
    lab.run()
        .assert_failed_saying("the plan activates the slot it writes");
    assert!(lab.untouched(), "{:?}", lab.calls());
}

/// image-install runs no such plan: the procedure says so when it reads it, not at the write, after it has restarted
/// the phone.
#[test]
fn a_plan_that_names_no_target_slot_is_refused_before_the_phone_is_touched() {
    let lab = lab("no-target");
    let declaration = lab.declaration(Kind::Slots);
    assert!(declaration.contains("target_slot = \"a\"\n"));
    lab.plan_of(&declaration.replace("target_slot = \"a\"\n", ""));
    lab.records();
    lab.run().assert_failed_saying("names no target_slot");
    assert!(lab.untouched(), "{:?}", lab.calls());
}

#[test]
fn a_missing_or_stale_virtual_machine_run_and_one_reader_are_refused_by_name() {
    let mut lab = lab("records");
    let refused = |lab: &Lab, words: &str| {
        let run = lab.run();
        run.assert_failed_saying(words);
        assert!(lab.untouched(), "{:?}", lab.calls());
    };
    lab.unset("shown_write");
    refused(&lab, "shown_write names no record");
    lab.set("shown_write", "research/write.toml");
    lab.unset("shown_hanging_root");
    refused(&lab, "shown_hanging_root names no record");
    lab.set("shown_hanging_root", "research/hanging.toml");
    // a run of another plan
    lab.write(
        "research/failing.toml",
        lab.record("failing-root", &"cd".repeat(32)),
    );
    refused(&lab, "shown_failing_root");
    refused(&lab, "it shows another write");
    lab.records();
    lab.read_by(&[("lane-coordinator", "one", &[])]);
    refused(&lab, "has 0 readers of the role top-coordinator");
}

#[test]
fn a_kept_system_that_does_not_come_up_says_not_to_restart() {
    for (name, fault) in [
        (
            "kept-gone",
            json!({"unhealthy": true, "kept_system_does_not_come": true}),
        ),
        (
            "kept-stays",
            json!({"unhealthy": true, "kept_mark_does_not_take": true, "kept_reboot_refused": true}),
        ),
    ] {
        let lab = lab(name);
        // the phone already rests on the kept slot's system: only the put-back reboots it
        lab.faults(fault);
        let run = lab.run();
        run.assert_failed_saying("DO NOT RESTART IT");
        assert!(run.said.contains("HANDS: hold volume down"), "{}", run.said);
    }
}

#[test]
fn a_command_that_is_not_to_this_phone_is_refused_before_anything() {
    let mut lab = lab("to-phone");
    lab.set("mark_kept", "sh -c true");
    lab.declare();
    let run = lab.run_with(&[]);
    run.assert_failed_saying("is no command to this phone");
    assert!(lab.calls().is_empty(), "{:?}", lab.calls());
}

#[test]
fn a_root_without_the_programs_the_lines_name_is_refused_before_the_write() {
    let mut lab = lab("programs");
    lab.set("mark", "bootctl mark-boot-successful");
    let run = lab.run();
    run.assert_failed_saying("holds no bootctl");
    assert!(lab.untouched(), "{:?}", lab.calls());
}

#[test]
fn a_start_from_storage_that_is_unhealthy_or_loses_a_check_is_put_back() {
    for (name, fault, words) in [
        ("unhealthy", json!({"unhealthy": true}), "UNHEALTHY"),
        (
            "skipped",
            json!({"skipped_check": "composed-base"}),
            "not measured: composed-base",
        ),
        (
            "no-program",
            json!({"no_program": "qbootctl"}),
            "the written root has no qbootctl",
        ),
        (
            "unmarked",
            json!({"mark_does_not_take": true}),
            "the slot is not marked",
        ),
    ] {
        let lab = lab(name);
        lab.faults(fault);
        let run = lab.run();
        run.assert_failed_saying(words);
        assert!(
            run.said.contains("the run stopped at this step"),
            "{}",
            run.said
        );
        put_back(&lab);
        lab.rows_hold();
    }
}

/// A check can pass while what it counted fell: where the lab names it, its words must stay.
#[test]
fn a_count_that_fell_in_a_passing_check_is_caught_where_the_lab_names_it() {
    let mut lab = lab("fewer");
    lab.faults(json!({"fewer": "composed-base"}));
    lab.run().assert_passed();
    let lab_named = {
        lab = Lab::new("fewer-named", Kind::Slots);
        lab.set("same", "composed-base");
        lab.faults(json!({"fewer": "composed-base"}));
        lab
    };
    let run = lab_named.run();
    run.assert_failed_saying("says otherwise: composed-base");
    put_back(&lab_named);
}

#[test]
fn a_refusal_before_the_write_starts_our_own_default_again() {
    let lab = lab("low-on-default");
    lab.set_phone(|p| {
        p["at"] = json!("root");
        p["current"] = json!("a");
        p["successful"]["a"] = json!(true);
    });
    lab.faults(json!({"battery_mv": 3500}));
    lab.run()
        .assert_failed_saying("below [health] battery_floor_mv");
    assert_eq!(
        lab.phone()["at"],
        "root",
        "started again, not left in its bootloader"
    );
    assert!(lab.changes().is_empty(), "{:?}", lab.calls());
}

#[test]
fn a_difference_the_lab_declares_is_expected_and_said() {
    let mut lab = lab("expected");
    lab.faults(json!({"skipped_check": "root-fills-its-partition"}));
    lab.set("expected", "root-fills-its-partition");
    let run = lab.run();
    run.assert_passed();
    assert!(
        run.said
            .contains("expected to differ from storage: root-fills-its-partition"),
        "{}",
        run.said
    );
}

#[test]
fn a_boot_image_the_bootloader_refuses_ends_on_the_kept_slot_and_is_put_back() {
    let lab = lab("refused-image");
    lab.faults(json!({"boot_image_refused": true}));
    let run = lab.run();
    run.assert_failed_saying("the written root's answer did not come");
    put_back(&lab);
    lab.rows_hold();
}

#[test]
fn a_slot_given_more_tries_than_one_is_still_one_the_rows_hold_for() {
    for tries in [1, 3] {
        let lab = lab(&format!("tries-{tries}"));
        lab.faults(json!({"tries": tries}));
        let run = lab.run();
        run.assert_passed();
        assert!(
            run.said.contains(&format!("retry count {tries}")),
            "{}",
            run.said
        );
        lab.rows_hold();
    }
}

#[test]
fn a_slot_the_bootloader_leaves_marked_after_set_active_is_not_started() {
    let lab = lab("keeps-mark");
    // slot a was marked by an earlier run, and set_active does not take the mark
    lab.set_phone(|p| p["successful"]["a"] = json!(true));
    lab.faults(json!({"set_active_keeps_the_mark": true}));
    let run = lab.run();
    run.assert_failed_saying("its start would not be counted");
    assert!(
        !lab.row_ids().contains(&"written-start".to_string()),
        "{}",
        run.said
    );
}

#[test]
fn a_write_that_fails_has_the_previous_composition_written_back() {
    let lab = lab("write-fails");
    lab.faults(json!({"write_dies_in": "boot"}));
    let run = lab.run();
    run.assert_failed_saying("the write of boot_a failed");
    assert_eq!(lab.changes(), [WRITE, PREVIOUS, ACTIVATE], "{}", run.said);
    let phone = lab.phone();
    assert_eq!(phone["partitions"]["boot_a"], "previous", "{phone}");
    assert_eq!(phone["current"], "a");
    lab.rows_hold();
}

#[test]
fn without_the_pack_that_writes_the_previous_composition_back_nothing_is_written() {
    let refused = |lab: &Lab, words: &str| {
        let run = lab.run();
        run.assert_failed_saying(words);
        assert!(lab.untouched(), "{:?}", lab.calls());
    };
    let mut none = lab("no-previous");
    none.unset("previous_plan");
    refused(
        &none,
        "no way back from it is known: nothing is written (the write of a slot destroys",
    );
    let changed = lab("previous-changed");
    changed.write("previous/boot.img", "another image");
    refused(
        &changed,
        "previous_plan, which writes the previous composition back",
    );
}

#[test]
fn a_previous_pack_that_is_the_candidate_brings_nothing_back_and_nothing_is_written() {
    let lab = lab("previous-is-the-candidate");
    std::fs::copy(lab.file("set/boot.img"), lab.file("previous/boot.img")).unwrap();
    lab.previous_plan_made();
    lab.read_again();
    lab.run()
        .assert_failed_saying("writes the very images of this candidate");
    assert!(lab.untouched(), "{:?}", lab.calls());
}

#[test]
fn the_readers_read_the_pack_that_writes_the_previous_composition_back() {
    let lab = lab("previous-read");
    let run = lab.run();
    run.assert_passed();
    for file in ["install-steps.toml", "boot.img", "rootfs.img"] {
        let read = format!(
            "the evidence read: {}",
            lab.file(&format!("previous/{file}")).display()
        );
        assert!(run.said.contains(&read), "{read}:\n{}", run.said);
    }
}

#[test]
fn a_step_reached_alone_refuses_by_name_and_changes_nothing() {
    let lab = lab("from");
    lab.declare();
    // the phone rests in its bootloader on the slot an earlier run wrote: nothing restarts it
    lab.set_phone(|p| {
        p["at"] = json!("fastboot");
        p["current"] = json!("a");
    });
    let run = lab.run_with(&["--from", "set_active a, its tries and flags read back"]);
    run.assert_failed_saying("out of order: the step \"the other slot is written\"");
    assert!(
        run.said.contains("nothing was changed by this run"),
        "{}",
        run.said
    );
    assert!(lab.changes().is_empty(), "{:?}", lab.calls());
    assert!(
        lab.calls().iter().all(|c| !c.contains("fastboot reboot")),
        "{:?}",
        lab.calls()
    );
}

#[test]
fn the_kept_slots_mark_is_asked_again_while_its_system_comes_up() {
    let lab = lab("mark-late");
    lab.faults(json!({"unhealthy": true, "mark_refused_times": 1}));
    lab.run().assert_failed_saying("UNHEALTHY");
    put_back(&lab);
    assert_eq!(lab.phone()["successful"]["b"], true);
}

#[test]
fn a_kept_slot_that_cannot_be_marked_leaves_the_phone_in_its_bootloader_and_says_not_to_restart() {
    let lab = lab("mark-never");
    lab.faults(json!({"unhealthy": true, "kept_mark_does_not_take": true}));
    let run = lab.run();
    run.assert_failed_saying("DO NOT RESTART IT");
    assert_eq!(lab.phone()["at"], "fastboot", "{}", run.said);
    assert_eq!(lab.phone()["current"], "b");
    // a run again gives the kept slot its try and its mark, then goes on
    lab.faults(json!({}));
    let again = lab.run();
    again.assert_passed();
    lab.rows_hold();
}

#[test]
fn a_phone_whose_slots_may_not_be_switched_is_refused_before_anything() {
    let lab = lab("no-switch");
    lab.declare();
    let text = std::fs::read_to_string(lab.file("device.toml")).unwrap();
    lab.write("device.toml", text.replace("slot_switch = true\n", ""));
    let run = lab.run_with(&[]);
    run.assert_failed_saying("slot_switch = true");
    assert!(lab.calls().is_empty(), "{:?}", lab.calls());
}
