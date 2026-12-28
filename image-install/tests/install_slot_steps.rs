//! A device's declared install steps, carried out (item osfact-carries-out-declared-install-steps; decision
//! 2026-12-12-ufs-step-2-by-osfact-carrying-out-declared-steps): from walleye's declaration - `[[install.step]]`
//! rootfs to system_{other} by android-dd, boot to boot_{other} by fastboot, activate {other} - pack makes a plan whose
//! dry run lists each step with its read-back, and whose run writes only the slot the device is not on, reads every
//! write back from the device, and sets the slot back when it takes the way back after an activation.
//! The device here is a stand-in that keeps its partitions and its slot (it is not a phone; a phone's run is its
//! keeper's: tests/common/phone.rs). What it says of its slot is what a phone said: tests/fixtures/slot (SOURCES.md there).

mod common;

use common::phone::{hex, At, Faults, Stand, Work};
use common::walleye::{declaration, keyless, FIXTURE};
use image_install::install;
use image_install::plan::{steps_plan_text, StepsPlan};
use std::process::Command;

/// The plan pack makes of the declared steps.
trait Plans {
    fn plan_text(&self) -> String;
    fn plan(&self) -> install::Plan;
}

impl Plans for Work {
    fn plan_text(&self) -> String {
        match steps_plan_text(&declaration(), &self.packed()) {
            Ok(StepsPlan::Plan(text)) => text,
            other => panic!("pack made no plan of the declared steps: {other:?}"),
        }
    }

    fn plan(&self) -> install::Plan {
        install::read(&self.plan_text()).expect("the plan reads")
    }
}

fn run(work: &Work, stand: &mut Stand) -> Result<(), String> {
    install::run(&work.plan(), stand, &mut |_| {})
}

#[test]
fn the_dry_run_lists_each_declared_step_with_its_read_back() {
    let work = Work::new("dry");
    let plan = work.dir.join("install-steps.toml");
    std::fs::write(&plan, work.plan_text()).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_image-install"))
        .args(["run", "now", "--dry-run", "--plan"])
        .arg(&plan)
        .output()
        .expect("image-install runs");
    let said = String::from_utf8_lossy(&out.stdout);
    assert!(
        out.status.success(),
        "the dry run failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let lines: Vec<&str> = said.lines().collect();
    let at = |needle: &str| {
        lines
            .iter()
            .position(|l| l.contains(needle))
            .unwrap_or_else(|| panic!("no line with `{needle}` in:\n{said}"))
    };
    let steps = [
        at("write rootfs to system_{other} (android-dd)"),
        at("write boot to boot_{other} (fastboot)"),
        at("activate {other} (fastboot)"),
    ];
    assert!(
        steps.is_sorted(),
        "the steps are not in their order:\n{said}"
    );
    for step in steps {
        assert!(
            lines[step + 1].starts_with("read back:"),
            "no read-back after `{}`:\n{said}",
            lines[step]
        );
    }
    assert!(lines[at("read the slot")].contains("must name the same slot"));
    assert!(
        lines[steps[0] + 1].contains(&hex(&work.rootfs))
            && lines[steps[1] + 1].contains(&hex(&work.boot)),
        "a read-back does not name its image's sha256:\n{said}"
    );
    assert!(
        lines[at("way back once an activation was sent")].contains("set_active"),
        "the way back does not set the slot again:\n{said}"
    );
    // walleye's declaration says after = "way-back": a run that went through returns the phone to Android
    at("after the last step: the way back below is run");
}

#[test]
fn a_plan_that_names_a_place_of_no_slot_or_of_a_named_slot_is_refused() {
    let work = Work::new("places");
    let text = work.plan_text();
    assert!(text.contains("to = \"system_{other}\"") && text.contains("to = \"boot_{other}\""));
    for place in [
        "system_b",
        "system_a",
        "userdata",
        "boot_{current}",
        "{other}",
    ] {
        let changed = text.replace("system_{other}", place);
        let why = install::read(&changed)
            .err()
            .unwrap_or_else(|| panic!("a plan that writes {place} was read"));
        assert!(
            why.contains(place) && why.contains("NAME_{other}"),
            "the refusal of {place} does not name it: {why}"
        );
    }
    let named = text.replace("activate = \"{other}\"", "activate = \"a\"");
    assert_ne!(named, text);
    let why = install::read(&named).err().expect("activate = a was read");
    assert!(why.contains("only {other}"), "{why}");
}

#[test]
fn a_plan_whose_activation_is_not_last_or_that_writes_a_place_twice_is_refused() {
    let work = Work::new("order");
    let text = work.plan_text();
    let twice = text.replace("boot_{other}", "system_{other}");
    let why = install::read(&twice)
        .err()
        .expect("a place written twice was read");
    assert!(why.contains("written twice"), "{why}");
    let extra =
        "\n[[install.slot_step]]\nwrite = \"boot\"\nto = \"vendor_{other}\"\nvia = \"fastboot\"\n";
    let (head, tail) = text
        .split_once("\n[install.way_back]")
        .expect("the plan has a way back");
    let after = format!("{head}{extra}\n[install.way_back]{tail}");
    let why = install::read(&after)
        .err()
        .expect("a write after the activation was read");
    assert!(why.contains("only a start follows an activation"), "{why}");
}

#[test]
fn the_run_writes_only_the_other_slot_and_reads_every_write_back() {
    let work = Work::new("run");
    let mut phone = Stand::new(At::Android, Faults::default());
    run(&work, &mut phone).unwrap_or_else(|e| panic!("{e}\n{}", phone.said()));
    // the phone is on b: only a's partitions hold the images, b's are as they were
    assert_eq!(phone.partitions["system_a"], work.rootfs);
    assert_eq!(phone.partitions["boot_a"], work.boot);
    assert_eq!(phone.partitions["system_b"], b"stock system_b");
    assert_eq!(phone.partitions["boot_b"], b"stock boot_b");
    assert!(
        phone.staged.is_empty(),
        "the staged copy was left on the phone"
    );
    // both readings of the slot come before the first write
    let first_write = phone.pos("push");
    assert!(phone.pos("getvar current-slot") < first_write);
    assert!(phone.pos("getprop ro.boot.slot_suffix") < first_write);
    // the flash, its read-back in Android, then the activation and its read-back
    let flash = phone.pos("flash boot_a");
    let activate = phone.pos("set_active a");
    assert!(first_write < flash && flash < activate, "{}", phone.said());
    assert!(
        phone.ops[flash..activate]
            .iter()
            .any(|o| o.contains("if=/dev/block/by-name/boot_a")),
        "the flash was not read back before the activation:\n{}",
        phone.said()
    );
    assert!(phone.ops[activate + 1].contains("getvar current-slot"));
    // after = way-back: the slot is set back, read back, and the phone is on Android again
    let back = phone.pos("set_active b");
    assert!(
        activate < back && back < phone.pos("back on:"),
        "{}",
        phone.said()
    );
    assert_eq!((phone.active, phone.at), ('b', At::Android));
}

/// Neither script on the phone has a total: each says its pieces and is held to standing still (`stall_wait`, 60 s
/// where not said). The sends say nothing while they run: `write_wait` holds each whole. A read-back under one total
/// with the write before it would be cut on a slow or busy host.
#[test]
fn the_scripts_on_the_phone_are_held_to_standing_still_and_the_sends_to_write_wait() {
    let work = Work::new("stall");
    let mut said = Stand::new(At::Android, Faults::default());
    run(&work, &mut said).unwrap_or_else(|e| panic!("{e}\n{}", said.said()));
    let waited = |word: &str| -> Vec<u32> {
        said.waits
            .iter()
            .filter(|(line, _)| line.contains(word))
            .map(|(_, wait)| *wait)
            .collect()
    };
    assert_eq!(waited("push "), [1800], "{:#?}", said.waits);
    assert_eq!(waited("flash boot_a"), [1800]);
    // the write with its read-back, and the read-back of the flash
    assert_eq!(waited("| sha256sum"), [60, 60], "{:#?}", said.waits);
    for (line, _) in said
        .waits
        .iter()
        .filter(|(line, _)| line.contains("| sha256sum"))
    {
        assert!(line.contains("echo PIECE >&3"), "{line}");
    }
    // at its default the key is not written: the plan is byte for byte the one a tool without the key reads
    let text = work.plan_text();
    assert!(!text.contains("stall_wait"), "{text}");
    let said = |wait: u32| {
        let written = "write_wait = 1800\n";
        let declared = declaration().replace(written, &format!("{written}stall_wait = {wait}\n"));
        assert!(declared.contains("stall_wait"), "{declared}");
        match steps_plan_text(&declared, &work.packed()) {
            Ok(StepsPlan::Plan(text)) => text,
            other => panic!("pack made no plan of the declared steps: {other:?}"),
        }
    };
    assert_eq!(said(60), text);
    let other = said(90);
    assert!(other.contains("stall_wait = 90\n"), "{other}");
    let none = other.replace("stall_wait = 90\n", "stall_wait = 0\n");
    let why = install::read(&none).err().expect("a wait of none was read");
    assert!(why.contains("stall_wait"), "{why}");
}

/// A send or a script cut short names its limit only where the limit is what cut it, never for a connection that
/// closed.
#[test]
fn a_cut_send_or_script_names_its_limit_only_where_the_limit_cut_it() {
    let work = Work::new("cut");
    for (words, limit) in [
        (" push ", "`[install.android] write_wait` = 1800 s"),
        ("| sha256sum", "`[install.android] stall_wait` = 60 s"),
    ] {
        for by_limit in [true, false] {
            let faults = Faults {
                cut: Some((words, by_limit)),
                ..Faults::default()
            };
            let mut phone = Stand::new(At::Android, faults);
            let why = run(&work, &mut phone).expect_err("cut");
            assert_eq!(why.contains(limit), by_limit, "{words}, {by_limit}: {why}");
        }
    }
}

#[test]
fn a_run_started_in_the_bootloader_reads_the_slot_the_same() {
    let work = Work::new("from-bootloader");
    let mut phone = Stand::new(At::Bootloader, Faults::default());
    run(&work, &mut phone).unwrap_or_else(|e| panic!("{e}\n{}", phone.said()));
    assert_eq!(phone.partitions["system_a"], work.rootfs);
    assert_eq!((phone.active, phone.at), ('b', At::Android));
}

#[test]
fn a_plan_that_stays_leaves_the_phone_in_its_bootloader_on_the_slot_written() {
    let work = Work::new("stay");
    let text = work.plan_text().replace("after = \"way-back\"\n", "");
    let plan = install::read(&text).expect("the plan reads");
    let mut phone = Stand::new(At::Android, Faults::default());
    let mut said = Vec::new();
    install::run(&plan, &mut phone, &mut |line| said.push(line.to_string()))
        .unwrap_or_else(|e| panic!("{e}\n{}", phone.said()));
    assert_eq!((phone.active, phone.at), ('a', At::Bootloader));
    assert_eq!(phone.set_actives, 1);
    assert!(
        said.last()
            .unwrap()
            .contains("starts from the slot written next"),
        "{said:?}"
    );
}

#[test]
fn slots_that_disagree_stop_the_run_before_anything_is_written() {
    let work = Work::new("disagree");
    let faults = Faults {
        android_names_the_other_slot: true,
        ..Faults::default()
    };
    let mut phone = Stand::new(At::Android, faults);
    let why = run(&work, &mut phone).expect_err("the run went on");
    assert!(
        why.contains("nothing is written while they disagree"),
        "{why}"
    );
    assert_eq!(phone.partitions["system_a"], b"stock system_a");
    assert_eq!(phone.partitions["boot_a"], b"stock boot_a");
    assert!(!phone.said().contains("push") && !phone.said().contains("flash"));
    assert_eq!(phone.at, At::Android, "the phone was not left on Android");
}

/// A host command's answer that is kept - the slot Android runs from - is its bytes' own text or the run stops: a
/// byte that is no text is never made one, and nothing is written.
#[test]
fn a_kept_answer_that_is_no_text_stops_the_run_before_anything_is_written() {
    let work = Work::new("no-text");
    let faults = Faults {
        android_says_no_text: true,
        ..Faults::default()
    };
    let mut phone = Stand::new(At::Android, faults);
    let why = run(&work, &mut phone).expect_err("the run went on");
    assert!(
        why.contains("getprop ro.boot.slot_suffix") && why.contains("no text (byte 2)"),
        "{why}"
    );
    assert_eq!(phone.partitions["system_a"], b"stock system_a");
    assert!(!phone.said().contains("push") && !phone.said().contains("flash"));
}

#[test]
fn a_slot_that_cannot_be_set_back_is_never_restarted_into() {
    let work = Work::new("no-set-back");
    let faults = Faults {
        set_back_does_not_take: true,
        ..Faults::default()
    };
    let mut phone = Stand::new(At::Android, faults);
    // every step goes through; after = way-back then has to set the slot again, and cannot
    let why = run(&work, &mut phone).expect_err("the run said the phone was taken back");
    assert!(
        why.contains("the slot was NOT set back")
            && why.contains("by hand, in the bootloader: fastboot set_active b"),
        "{why}"
    );
    assert!(!why.contains("the device is back"), "{why}");
    // the run went through: what it left on the phone is said with the failed way back
    assert!(
        why.contains("written by this run: system_a new, boot_a new; set_active a was sent"),
        "{why}"
    );
    // a restart would start the slot just written: none is sent, the phone waits in its bootloader
    let set_back = phone
        .ops
        .iter()
        .rposition(|o| o.contains("set_active b"))
        .unwrap();
    assert!(
        !phone.ops[set_back..]
            .iter()
            .any(|o| o.contains("reboot") || o.contains("way back") || o.contains("back on")),
        "something was sent after the slot stayed:\n{}",
        phone.said()
    );
    assert_eq!((phone.active, phone.at), ('a', At::Bootloader));
}

#[test]
fn a_phone_found_on_another_slot_than_the_one_read_is_not_written() {
    let work = Work::new("moved");
    let faults = Faults {
        slot_changes_after_reading: true,
        ..Faults::default()
    };
    let mut phone = Stand::new(At::Android, faults);
    let why = run(&work, &mut phone).expect_err("the run went on");
    assert!(
        why.contains("slot step 1")
            && why.contains("was on b at the start: this step writes nothing"),
        "{why}"
    );
    assert!(!phone.said().contains("push") && !phone.said().contains("flash"));
    assert!(!phone.said().contains("set_active"), "{}", phone.said());
    assert_eq!(phone.partitions["system_a"], b"stock system_a");
}

#[test]
fn a_plan_whose_image_has_no_sha256_or_that_boots_an_image_too_is_refused() {
    let work = Work::new("refused");
    let text = work.plan_text();
    let upper = text.replace(&hex(&work.rootfs), &hex(&work.rootfs).to_uppercase());
    assert_ne!(upper, text);
    let why = install::read(&upper)
        .err()
        .expect("an uppercase sha256 was read");
    assert!(why.contains("not a sha256"), "{why}");
    let (head, tail) = text
        .split_once("\n[install.way_back]")
        .expect("the plan has a way back");
    let ram = "\n[[install.step]]\ndo = \"boot-from-ram\"\nwrite = \"boot\"\nvia = \"fastboot\"\n";
    let both = format!("{head}{ram}\n[install.way_back]{tail}");
    let why = install::read(&both)
        .err()
        .expect("a plan of both kinds was read");
    assert!(
        why.contains("a plan of slot steps has no step of a boot from RAM"),
        "{why}"
    );
}

#[test]
fn an_android_that_will_not_be_root_stops_the_run_before_anything_is_written() {
    let work = Work::new("no-root");
    let faults = Faults {
        adbd_will_not_be_root: true,
        ..Faults::default()
    };
    let mut phone = Stand::new(At::Android, faults);
    let why = run(&work, &mut phone).expect_err("the run went on");
    assert!(why.contains("adb root was refused"), "{why}");
    assert!(!phone.said().contains("push") && !phone.said().contains("flash"));
    assert_eq!(phone.partitions["system_a"], b"stock system_a");
}

#[test]
fn a_flash_that_reads_back_as_other_bytes_stops_before_the_activation() {
    let work = Work::new("readback");
    let faults = Faults {
        flash_writes_other_bytes: true,
        ..Faults::default()
    };
    let mut phone = Stand::new(At::Android, faults);
    let why = run(&work, &mut phone).expect_err("the run went on");
    assert!(
        why.contains("slot step 2") && why.contains("boot_a read back as"),
        "{why}"
    );
    assert!(!phone.said().contains("set_active"), "{}", phone.said());
    assert!(why.contains("the device is back"), "{why}");
    assert_eq!((phone.active, phone.at), ('b', At::Android));
    // the error says what the run wrote: the earlier partition is new, and the one sent is not known
    for word in [
        "written by this run: system_a new, boot_a not known",
        "nothing activated",
    ] {
        assert!(why.contains(word), "no `{word}` in: {why}");
    }
}

/// The image is held to the plan's sum again right before the bootloader opens it, and the refusal of this later step
/// says what the earlier one wrote.
#[test]
fn a_boot_image_made_again_before_its_flash_is_not_flashed() {
    let work = Work::new("rebuilt");
    let faults = Faults {
        rebuilt_when_sized_again: Some(work.file("boot.img").into()),
        ..Faults::default()
    };
    let mut phone = Stand::new(At::Android, faults);
    let why = run(&work, &mut phone).expect_err("another image than the plan's was flashed");
    for word in [
        "slot step 2",
        "is not the plan's image",
        "written by this run: system_a new, boot_a as before; nothing activated",
    ] {
        assert!(why.contains(word), "no `{word}` in: {why}");
    }
    assert!(!phone.said().contains("flash"), "{}", phone.said());
    assert_eq!(phone.partitions["boot_a"], b"stock boot_a");
}

#[test]
fn an_activation_that_does_not_take_fails_and_one_that_lost_its_answer_is_set_back() {
    let work = Work::new("activation");
    let mut phone = Stand::new(
        At::Android,
        Faults {
            activation_does_not_take: true,
            ..Faults::default()
        },
    );
    let why = run(&work, &mut phone).expect_err("the run went on");
    assert!(
        why.contains("slot step 3") && why.contains("the bootloader's current slot is b"),
        "{why}"
    );
    assert!(
        why.contains("written by this run: system_a new, boot_a new; set_active a was sent"),
        "{why}"
    );
    assert_eq!((phone.active, phone.at), ('b', At::Android));

    let mut phone = Stand::new(
        At::Android,
        Faults {
            activation_loses_its_answer: true,
            ..Faults::default()
        },
    );
    let why = run(&work, &mut phone).expect_err("the run went on");
    assert!(
        why.contains("slot b is the active one again") && why.contains("the device is back"),
        "{why}"
    );
    assert_eq!((phone.active, phone.at), ('b', At::Android));
    assert_eq!(
        phone.set_actives,
        2,
        "the slot was not set back:\n{}",
        phone.said()
    );
}

/// The partition holds one block less than the image: the run ends before anything is sent to it, naming the
/// partition and both sizes, and the partition is as it was.
#[test]
fn an_image_one_block_larger_than_its_partition_is_refused_before_anything_is_sent_to_it() {
    let work = Work::new("too-large");
    // by android-dd: not even the staged copy is pushed
    let mut phone = Stand::new(At::Android, Faults::default());
    let (image, room) = (work.rootfs.len() as u64, work.rootfs.len() as u64 - 4096);
    phone.sizes.insert("system_a".into(), room);
    let why = run(&work, &mut phone).expect_err("an image larger than system_a was written");
    for word in [
        "slot step 1",
        "system_a",
        &format!("is {image} bytes"),
        &format!("({room} bytes"),
        "nothing is written",
    ] {
        assert!(why.contains(word), "no `{word}` in: {why}");
    }
    assert!(
        !phone.said().contains("push") && !phone.said().contains("flash"),
        "{}",
        phone.said()
    );
    assert_eq!(phone.partitions["system_a"], b"stock system_a");

    // by fastboot: nothing is flashed, no slot is activated over what was not written, and the earlier step's
    // image is not written either: every size is asked before the first write
    let mut phone = Stand::new(At::Android, Faults::default());
    let (image, room) = (work.boot.len() as u64, work.boot.len() as u64 - 4096);
    phone.sizes.insert("boot_a".into(), room);
    let why = run(&work, &mut phone).expect_err("an image larger than boot_a was flashed");
    for word in [
        "slot step 2",
        "boot_a",
        &format!("is {image} bytes"),
        &format!("({room} bytes"),
        "nothing is written",
    ] {
        assert!(why.contains(word), "no `{word}` in: {why}");
    }
    for sent in ["push", "flash", "set_active"] {
        assert!(!phone.said().contains(sent), "{}", phone.said());
    }
    assert_eq!(phone.partitions["system_a"], b"stock system_a");
    assert_eq!(phone.partitions["boot_a"], b"stock boot_a");
}

/// The same where the later step is written from Android too: its partition is asked before the first write.
#[test]
fn a_later_android_dd_image_that_does_not_fit_leaves_the_earlier_partition_unwritten() {
    let work = Work::new("later-too-large");
    let boot_step = "to = \"boot_{other}\"\nvia = \"fastboot\"\n";
    let text = declaration();
    assert!(text.contains(boot_step));
    let text = text.replace(boot_step, "to = \"boot_{other}\"\nvia = \"android-dd\"\n");
    let mut phone = Stand::new(At::Android, Faults::default());
    let room = work.boot.len() as u64 - 4096;
    phone.sizes.insert("boot_a".into(), room);
    refused_before_anything(&work, &text, &mut phone, &["slot step 2", "boot_a"]);
}

#[test]
fn an_image_as_large_as_its_partition_is_written() {
    let work = Work::new("equal");
    let mut phone = Stand::new(At::Android, Faults::default());
    phone
        .sizes
        .insert("system_a".into(), work.rootfs.len() as u64);
    phone.sizes.insert("boot_a".into(), work.boot.len() as u64);
    run(&work, &mut phone).unwrap_or_else(|e| panic!("{e}\n{}", phone.said()));
    assert_eq!(phone.partitions["system_a"], work.rootfs);
    assert_eq!(phone.partitions["boot_a"], work.boot);
}

/// A size the device does not say is no size: a partition is not written unmeasured, whichever way.
#[test]
fn a_partition_whose_size_is_not_said_is_not_written() {
    let work = Work::new("unsized");
    let mut phone = Stand::new(At::Android, Faults::default());
    phone.sizes.remove("system_a");
    let why = run(&work, &mut phone).expect_err("system_a was written unmeasured");
    assert!(
        why.contains("the size of system_a was not said") && why.contains("nothing is written"),
        "{why}"
    );
    assert!(!phone.said().contains("push"), "{}", phone.said());

    let mut phone = Stand::new(At::Android, Faults::default());
    phone.sizes.remove("boot_a");
    let why = run(&work, &mut phone).expect_err("boot_a was flashed unmeasured");
    assert!(
        why.contains("the size of boot_a was not said")
            && why.contains("GetVar Variable Not found"),
        "{why}"
    );
    assert!(!phone.said().contains("flash"), "{}", phone.said());
    assert_eq!(phone.partitions["boot_a"], b"stock boot_a");
}

#[test]
fn a_declaration_with_steps_and_no_android_table_packs_no_steps_plan() {
    let work = Work::new("no-android");
    match steps_plan_text(FIXTURE, &work.packed()).expect("the declaration reads") {
        StepsPlan::NotMade(why) => assert!(why.contains("[install.android]"), "{why}"),
        StepsPlan::Plan(_) => panic!("a plan was made without [install.android]"),
    }
}

// The slot a plan means to write, and the slot that is never written: `[install] target_slot` and the
// `[procedures.promote] kept_slot` a lab declares for lpoco-promote (its one declaration of the kept slot).

/// Walleye's declaration with a named target slot, a kept slot, both or neither.
fn declaring(target: Option<&str>, kept: Option<&str>) -> String {
    let mut text = keyless();
    if let Some(slot) = target {
        let after = "after = \"way-back\"\n";
        assert!(text.contains(after));
        text = text.replace(after, &format!("{after}target_slot = \"{slot}\"\n"));
    }
    if let Some(slot) = kept {
        text.push_str(&format!("\n[procedures.promote]\nkept_slot = \"{slot}\"\n"));
    }
    text
}

fn plan_of(work: &Work, declaration: &str) -> Result<install::Plan, String> {
    match steps_plan_text(declaration, &work.packed())? {
        StepsPlan::Plan(text) => install::read(&text),
        StepsPlan::NotMade(why) => Err(why),
    }
}

/// A run that must be refused before anything is pushed, flashed or activated, naming each of `words`.
fn refused_before_anything(work: &Work, declaration: &str, phone: &mut Stand, words: &[&str]) {
    let plan = plan_of(work, declaration).expect("the plan is made");
    let why = install::run(&plan, phone, &mut |_| {}).expect_err("the run went on");
    for word in words {
        assert!(why.contains(word), "no `{word}` in: {why}");
    }
    assert!(why.contains("written by this run:"), "{why}");
    assert!(!why.contains(" new"), "{why}");
    for sent in ["push", "flash", "set_active", " of=/dev/block"] {
        assert!(!phone.said().contains(sent), "{}", phone.said());
    }
    for partition in ["system_a", "system_b", "boot_a", "boot_b"] {
        assert_eq!(
            phone.partitions[partition],
            format!("stock {partition}").into_bytes(),
            "{partition}"
        );
    }
}

/// Without a named target the run would write whichever slot the phone does not run from, with a kept slot or
/// without one: it is not run at all, and the dry run a lab reviews says so.
#[test]
fn a_slot_plan_that_names_no_target_is_not_run_and_the_phone_is_asked_nothing() {
    for kept in [None, Some("b")] {
        let work = Work::new("no-target");
        let mut phone = Stand::new(At::Android, Faults::default());
        let plan = plan_of(&work, &declaring(None, kept)).expect("the plan is made");
        let why = install::run(&plan, &mut phone, &mut |_| {}).expect_err("it was run");
        assert!(why.contains("`[install] target_slot`"), "{why}");
        assert!(phone.ops.is_empty(), "{}", phone.said());
        let dry = install::commands_for(&plan, None).expect("it is said");
        assert!(dry[0].starts_with("a run refuses this plan"), "{dry:?}");
    }
}

/// What `run` refuses before the phone is asked anything, its dry run and `check` refuse too: neither passes a plan
/// that would not be run.
#[test]
fn the_dry_run_and_check_of_a_plan_that_names_no_target_fail() {
    for (target, passes) in [(Some("a"), true), (None, false)] {
        let work = Work::new(if passes { "said-target" } else { "said-none" });
        let file = work.dir.join("device.toml");
        let declared = declaring(target, Some("b"));
        std::fs::write(&file, &declared).unwrap();
        image_install::plan::write_steps_plans(&work.dir, &file, &declared, &work.packed(), None)
            .expect("the plan is written");
        let said = |args: &[&str]| {
            let out = Command::new(env!("CARGO_BIN_EXE_image-install"))
                .args(args)
                .arg("--plan")
                .arg(work.dir.join("install-steps.toml"))
                .output()
                .expect("image-install runs");
            (
                out.status.success(),
                String::from_utf8_lossy(&out.stdout).into_owned(),
                String::from_utf8_lossy(&out.stderr).into_owned(),
            )
        };
        let (ok, out, err) = said(&["run", "now", "--dry-run"]);
        assert_eq!(ok, passes, "{out}{err}");
        assert_eq!(out.starts_with("a run refuses this plan"), !passes, "{out}");
        assert!(out.contains("bring the phone to fastboot"), "{out}");
        assert_eq!(err.contains("names no target_slot"), !passes, "{err}");
        let (ok, out, err) = said(&["check"]);
        assert_eq!(ok, passes, "{out}{err}");
        assert_eq!(err.contains("names no target_slot"), !passes, "{err}");
    }
}

#[test]
fn a_plan_whose_target_is_the_slot_the_phone_runs_from_writes_nothing() {
    let work = Work::new("target-current");
    let mut phone = Stand::new(At::Android, Faults::default());
    phone.active = 'a';
    refused_before_anything(
        &work,
        &declaring(Some("a"), None),
        &mut phone,
        &[
            "target is slot a",
            "runs from slot a",
            "kept slot is not declared",
        ],
    );
    assert_eq!((phone.active, phone.at), ('a', At::Android));
}

#[test]
fn a_rerun_from_the_target_slot_writes_nothing_over_the_kept_one() {
    // the bare rerun of a plan that wrote a, once a is current, would overwrite b
    let work = Work::new("kept");
    let mut phone = Stand::new(At::Android, Faults::default());
    phone.active = 'a';
    refused_before_anything(
        &work,
        &declaring(Some("a"), Some("b")),
        &mut phone,
        &["target is slot a", "runs from slot a", "kept slot is b"],
    );
}

#[test]
fn a_target_or_kept_slot_is_never_written_where_the_current_slot_is_not_read() {
    let work = Work::new("target-unread");
    let faults = Faults {
        android_says_no_text: true,
        ..Faults::default()
    };
    let mut phone = Stand::new(At::Android, faults);
    refused_before_anything(
        &work,
        &declaring(Some("a"), Some("b")),
        &mut phone,
        &["no text"],
    );
}

#[test]
fn a_named_target_is_written_with_a_kept_slot_beside_it_or_none() {
    for kept in [Some("b"), None] {
        let work = Work::new("target-written");
        let mut phone = Stand::new(At::Android, Faults::default());
        let plan = plan_of(&work, &declaring(Some("a"), kept)).expect("the plan is made");
        install::run(&plan, &mut phone, &mut |_| {})
            .unwrap_or_else(|e| panic!("{e}\n{}", phone.said()));
        assert_eq!(phone.partitions["system_a"], work.rootfs);
        assert_eq!(phone.partitions["boot_a"], work.boot);
        assert_eq!(phone.partitions["system_b"], b"stock system_b");
    }
}

#[test]
fn a_plan_whose_target_is_the_kept_slot_is_not_made_and_not_read() {
    let work = Work::new("target-kept");
    let why = plan_of(&work, &declaring(Some("b"), Some("b")))
        .err()
        .expect("a plan that targets the kept slot was made");
    assert!(why.contains("the kept slot"), "{why}");
    // nor one a hand changed
    let StepsPlan::Plan(text) =
        steps_plan_text(&declaring(Some("a"), Some("b")), &work.packed()).expect("it is made")
    else {
        panic!("no plan")
    };
    assert!(
        text.contains("target_slot = \"a\"") && text.contains("kept_slot = \"b\""),
        "{text}"
    );
    let changed = text.replace("target_slot = \"a\"", "target_slot = \"b\"");
    let why = install::read(&changed)
        .err()
        .expect("a plan that targets the kept slot was read");
    assert!(why.contains("the kept slot"), "{why}");
}

/// The sum is of the declaration, not of the plan, which a hand can change: a plan of slot steps whose slot rules are
/// not the declaration's is refused. The plan of the second install carries them too.
#[test]
fn a_plan_whose_slot_rules_were_edited_is_refused() {
    let work = Work::new("rules-edited");
    let declared = declaring(Some("a"), Some("b"));
    let file = work.dir.join("device.toml");
    std::fs::write(&file, &declared).unwrap();
    image_install::plan::write_steps_plans(&work.dir, &file, &declared, &work.packed(), None)
        .expect("the plan is written");
    let text = std::fs::read_to_string(work.dir.join("install-steps.toml")).unwrap();
    image_install::plan::check_plan("install-steps.toml", &text).expect("it reads as made");
    for line in ["target_slot = \"a\"\n", "kept_slot = \"b\"\n"] {
        assert!(text.contains(line), "{text}");
        let why = image_install::plan::check_plan("install-steps.toml", &text.replace(line, ""))
            .expect_err("a plan without a slot rule passed");
        assert!(
            why.contains("target_slot") && why.contains("kept_slot"),
            "{why}"
        );
    }
}

/// The kept slot is the declaration's: a plan made before it was changed is made again.
#[test]
fn a_plan_is_refused_once_the_declaration_keeps_another_slot() {
    let work = Work::new("kept-changed");
    let file = work.dir.join("device.toml");
    let made = declaring(Some("a"), Some("b"));
    std::fs::write(&file, &made).unwrap();
    image_install::plan::write_steps_plans(&work.dir, &file, &made, &work.packed(), None)
        .expect("the plan is written");
    let plan_file = work.dir.join("install-steps.toml");
    let text = std::fs::read_to_string(&plan_file).unwrap();
    image_install::plan::check_plan("install-steps.toml", &text).expect("it reads as made");
    std::fs::write(&file, declaring(Some("b"), Some("a"))).unwrap();
    let why = image_install::plan::check_plan("install-steps.toml", &text)
        .expect_err("a plan of another kept slot passed");
    assert!(why.contains("reads differently"), "{why}");
}
