//! What the bootloader says of a slot it was told to start from, and a start that hands nothing over (item
//! osfact-says-the-slot-s-retry-count; raised by google-walleye-lab #1959, research slot-fallback-prepared):
//! after its `set_active` osfact asks the bootloader the slot's retry count, unbootable and successful, so the
//! run's log holds them as the bootloader printed them and the run says them; and a declared start with
//! `hand_over = false` starts the device from the slot written, hears its image answer and leaves it alone - no
//! lease, no root entered, nothing sent - which the dry run lists.
//! The device is the stand-in of tests/common/phone.rs (it is not a phone; a phone's run is its keeper's). What it
//! says of a slot's flags is what a phone printed after a `set_active a`: tests/fixtures/slot (SOURCES.md there).

mod common;

use common::phone::{At, Faults, Stand, Work, BOOTLOADER_AFTER_SET_ACTIVE_A};
use common::walleye::{KEPT, TARGET};
use image_install::install;
use image_install::plan::{steps_plan_text, StepsPlan};
use std::process::Command;

const FIXTURE: &str = include_str!("fixtures/google-walleye/device.toml");

/// What walleye's declaration gains for its declared steps to be carried out (as tests/install_slot_steps.rs).
const TABLES: &str = r#"
[install.from_android]
probe = ["adb", "-s", "{serial}", "get-state"]
reboot = ["adb", "-s", "{serial}", "reboot", "bootloader"]
fastboot = ["fastboot", "-s", "{serial}", "getvar", "product"]
wait = 60

[install.android]
stage = "/data/local/tmp"
by_name = "/dev/block/by-name"
wait = 120
write_wait = 1800
"#;

/// A start of the slot written that hands nothing over, as a device declares it.
const START_AND_STAY: &str = r#"
[[install.step]]
start = "{other}"
via = "fastboot"
hand_over = false
"#;

/// The fixture with `[install] after` and, after its declared steps, `more`.
fn declaration(after: &str, more: &str) -> String {
    let (head, steps) = FIXTURE
        .split_once("[[install.step]]")
        .expect("the fixture declares steps");
    format!(
        "{head}[install]\n{TARGET}after = \"{after}\"\n\n[[install.step]]{steps}{more}{TABLES}{KEPT}"
    )
}

fn plan_text(work: &Work, declaration: &str) -> String {
    match steps_plan_text(declaration, &work.packed()) {
        Ok(StepsPlan::Plan(text)) => text,
        other => panic!("pack made no plan of the declared steps: {other:?}"),
    }
}

/// The plan's run on the stand-in, logged: how it ended, what it said, and the log's text.
fn run(work: &Work, text: &str, phone: &mut Stand) -> (Result<(), String>, Vec<String>, String) {
    let plan = install::read(text).expect("the plan reads");
    let log = work.dir.join("install.log");
    let mut said = Vec::new();
    let r = install::run_logged(&plan, phone, &log, &mut |line| said.push(line.to_string()));
    (r, said, std::fs::read_to_string(&log).unwrap())
}

fn dry_run(work: &Work, text: &str) -> String {
    let plan = work.dir.join("install-steps.toml");
    std::fs::write(&plan, text).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_image-install"))
        .args(["run", "now", "--dry-run", "--plan"])
        .arg(&plan)
        .output()
        .expect("image-install runs");
    assert!(
        out.status.success(),
        "the dry run failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).into_owned()
}

const FLAGS: [&str; 3] = ["slot-retry-count", "slot-unbootable", "slot-successful"];

#[test]
fn after_an_activation_the_log_holds_the_slots_flags_as_the_bootloader_printed_them() {
    let work = Work::new("flags");
    let mut phone = Stand::new(At::Android, Faults::default());
    let (r, said, log) = run(
        &work,
        &plan_text(&work, &declaration("stay", "")),
        &mut phone,
    );
    r.expect("the run went through");

    let activated = phone.pos("set_active a");
    for flag in FLAGS {
        let asked = phone.pos(&format!("fastboot -s {{serial}} getvar {flag}:a"));
        assert!(
            asked > activated,
            "{flag}:a was asked before the activation:\n{}",
            phone.said()
        );
        // the line the phone printed after its set_active a, whole, is in the log
        let printed = BOOTLOADER_AFTER_SET_ACTIVE_A
            .lines()
            .find(|l| l.starts_with(&format!("{flag}:a:")))
            .expect("the captured text names the flag");
        assert!(log.contains(printed), "the log has no `{printed}`:\n{log}");
    }
    let line = "slot a after set_active: retry count 1, unbootable no, successful no";
    assert!(
        said.iter().any(|l| l.contains(line)),
        "the run did not say `{line}`:\n{}",
        said.join("\n")
    );
}

#[test]
fn a_run_reads_a_bootloader_that_answers_as_getvar_all_says_it() {
    let work = Work::new("getvar-all");
    let faults = Faults {
        bootloader_answers_as_getvar_all: true,
        ..Faults::default()
    };
    let mut phone = Stand::new(At::Android, faults);
    let (r, said, log) = run(
        &work,
        &plan_text(&work, &declaration("stay", "")),
        &mut phone,
    );
    r.expect("the slot, the sizes and the flags were read");
    assert!(
        log.contains("(bootloader) current-slot:"),
        "the bootloader was not asked in that shape:\n{log}"
    );
    assert!(
        said.iter()
            .any(|l| l.contains("retry count 1, unbootable no, successful no")),
        "the flags were not read:\n{}",
        said.join("\n")
    );
}

#[test]
fn a_bootloader_that_names_no_flag_is_said_not_known_and_the_activation_holds() {
    let work = Work::new("no-flags");
    let faults = Faults {
        bootloader_names_no_flags: true,
        ..Faults::default()
    };
    let mut phone = Stand::new(At::Android, faults);
    let (r, said, _) = run(
        &work,
        &plan_text(&work, &declaration("stay", "")),
        &mut phone,
    );
    r.expect("an activation read back holds whatever the bootloader says of the slot's tries");
    let line = "slot a after set_active: retry count not known, unbootable not known, successful not known";
    assert!(
        said.iter().any(|l| l.contains(line)),
        "the run did not say `{line}`:\n{}",
        said.join("\n")
    );
    assert_eq!(phone.active, 'a');
}

#[test]
fn the_dry_run_lists_the_read_of_the_slots_flags_after_the_activation() {
    let work = Work::new("flags-dry");
    let said = dry_run(&work, &plan_text(&work, &declaration("stay", "")));
    let lines: Vec<&str> = said.lines().collect();
    let activate = lines
        .iter()
        .position(|l| l.contains("activate {other} (fastboot)"))
        .unwrap_or_else(|| panic!("no activation in:\n{said}"));
    let flags = lines[activate..]
        .iter()
        .find(|l| l.contains("the tries the bootloader gives {other}"))
        .unwrap_or_else(|| panic!("no line of the slot's tries after the activation:\n{said}"));
    for flag in FLAGS {
        assert!(
            flags.contains(&format!("getvar {flag}:{{other}}")),
            "the line after the activation's read-back does not ask {flag}:\n{said}"
        );
    }
}

#[test]
fn a_declared_start_with_no_hand_over_starts_the_slot_and_sends_nothing() {
    let work = Work::new("stay");
    let text = plan_text(&work, &declaration("stay", START_AND_STAY));
    assert!(text.contains("hand_over = false"), "{text}");
    for table in [
        "[install.lease]",
        "[install.root_connection]",
        "[install.partition_root]",
        "[install.way_back.to_bootloader]",
    ] {
        assert!(!text.contains(table), "the plan carries {table}:\n{text}");
    }

    let listed = dry_run(&work, &text);
    let line = "start from {other} with no hand-over (fastboot)";
    assert!(
        listed.contains(line),
        "the dry run lists no `{line}`:\n{listed}"
    );
    assert!(
        listed.contains("nothing is sent"),
        "the dry run does not say the image is left alone:\n{listed}"
    );

    let mut phone = Stand::new(At::Android, Faults::default());
    let (r, said, _) = run(&work, &text, &mut phone);
    r.expect("the run went through");
    assert_eq!(
        phone.at,
        At::Image,
        "the phone is not in the image of the slot written"
    );
    assert_eq!(phone.active, 'a');
    assert!(
        phone.sent.is_empty(),
        "something was sent: {:?}",
        phone.sent.keys()
    );
    assert!(
        phone.lease.lock().unwrap().is_empty(),
        "a lease was written"
    );
    let start = phone
        .ops
        .iter()
        .rposition(|o| o == "fastboot -s {serial} reboot")
        .expect("the phone was started out of its bootloader");
    let after_the_start: Vec<&String> = phone.ops[start + 1..]
        .iter()
        .filter(|o| *o != "connect") // the wait for the image's answer: a connection made, nothing said
        .collect();
    assert!(
        after_the_start.is_empty(),
        "the host ran a command after the start: {after_the_start:?}"
    );
    assert!(
        said.last()
            .is_some_and(|l| l.contains("stays in the image of the slot written")),
        "{}",
        said.join("\n")
    );
}

#[test]
fn a_start_with_no_hand_over_whose_image_never_answers_sends_nothing_and_says_the_hand_step() {
    let work = Work::new("stay-silent");
    let faults = Faults {
        image_does_not_answer: true,
        ..Faults::default()
    };
    let mut phone = Stand::new(At::Android, faults);
    let text = plan_text(&work, &declaration("stay", START_AND_STAY));
    let why = run(&work, &text, &mut phone)
        .0
        .expect_err("the run went on");
    assert!(
        why.contains("slot step 4 (start from {other} with no hand-over) failed")
            && why.contains("the image of slot a did not answer")
            && why.contains("hands nothing over (hand_over = false)")
            && why.contains("fastboot set_active b"),
        "{why}"
    );
    assert!(
        phone.sent.is_empty(),
        "something was sent: {:?}",
        phone.sent.keys()
    );
    assert_eq!(
        phone.count("way back: fastboot reboot"),
        0,
        "the device was restarted before its slot was set back:\n{}",
        phone.said()
    );
}

#[test]
fn a_start_with_no_hand_over_is_refused_what_a_hand_over_needs() {
    let work = Work::new("stay-refused");
    // a run that takes the way back after it would send the started image something
    let why = steps_plan_text(&declaration("way-back", START_AND_STAY), &work.packed())
        .expect_err("a plan was made");
    assert!(
        why.contains("hand_over = false") && why.contains("after = \"way-back\""),
        "{why}"
    );

    // a declared root to enter is a hand-over's: pack refuses it by its name
    let with_root = format!(
        "{START_AND_STAY}\n[install.partition_root]\npartition = \"system_{{other}}\"\npath = \"/mm\"\noverlay_size_mib = 256\ncommand = \"/sbin/init\"\ncheck = \"test -e /sbin/init\"\n"
    );
    let why = steps_plan_text(&declaration("stay", &with_root), &work.packed())
        .expect_err("a plan was made");
    assert!(
        why.contains("[install.partition_root]") && why.contains("hand_over = false"),
        "{why}"
    );

    // a device's activation says none
    let on_an_activation = declaration("stay", "").replacen(
        "activate = \"{other}\"",
        "activate = \"{other}\"\nhand_over = false",
        1,
    );
    let why = steps_plan_text(&on_an_activation, &work.packed()).expect_err("a plan was made");
    assert!(
        why.contains("`hand_over`") && why.contains("start"),
        "{why}"
    );

    // in a plan, a table of a hand-over (here the lease) is refused by its name
    let plan = plan_text(&work, &declaration("stay", START_AND_STAY));
    let with_lease = format!(
        "{plan}\n[install.lease]\npath = \"/run/lease\"\nreach = 90\nperiod = 30\nhard_limit = 900\n"
    );
    let why = install::read(&with_lease).err().expect("the plan was read");
    assert!(
        why.contains("[install.lease]") && why.contains("hand_over = false"),
        "{why}"
    );

    // and only a start says it
    let on_a_write = plan.replacen(
        "via = \"android-dd\"",
        "via = \"android-dd\"\nhand_over = false",
        1,
    );
    let why = install::read(&on_a_write).err().expect("the plan was read");
    assert!(why.contains("hand_over"), "{why}");
}
