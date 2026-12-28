//! The procedure on a phone without slots (surya's shape) against a stand-in: the boot partition, the written image
//! from memory, the root's partition, the start from storage; two judgements joined by the images' bytes; every
//! failure ending in the bootloader with what the storage holds said; each row held to what the phone then held.

mod common;

use common::{boot_image, Kind, Lab, SIBLING, WRITTEN};
use serde_json::json;

const BOOT: &str = "image-install run now --plan set/install-write.toml --partition boot";
const MEMORY: &str = "devlab --device device.toml fastboot boot now set/boot.img";
const ROOT: &str = "image-install run now --plan set/install-write.toml --partition userdata";

fn lab(name: &str) -> Lab {
    Lab::new(name, Kind::Partitions)
}

fn refused(lab: &Lab, words: &str) {
    let run = lab.run();
    run.assert_failed_saying(words);
    assert!(lab.untouched(), "{:?}", lab.calls());
}

#[test]
fn the_boot_partition_its_image_from_memory_and_the_root_are_written_in_that_order_and_started() {
    let lab = lab("named-first");
    let run = lab.run();
    run.assert_passed();
    assert_eq!(lab.changes(), [BOOT, MEMORY, ROOT], "{}", run.said);
    let phone = lab.phone();
    assert_eq!(phone["at"], "root", "{phone}");
    assert_eq!(phone["partitions"]["userdata"], "candidate");
    assert!(run
        .said
        .contains("the written boot image and the judged one carry the same kernel"));
    assert!(
        run.said.contains("WRITTEN, not yet PROVEN FROM STORAGE"),
        "{}",
        run.said
    );
    lab.rows_hold();
    assert_eq!(
        lab.row_ids(),
        ["write-boot", "from-memory", "write-root", "start-written"]
    );
    let lost = run.said.split("LOST FOR GOOD").nth(1).unwrap();
    assert!(
        lost.contains("what userdata holds now: restorable only from"),
        "{lost}"
    );
}

#[test]
fn a_written_image_that_does_not_start_from_memory_stops_before_the_root_is_touched() {
    let lab = lab("memory");
    lab.faults(json!({"memory_start_stays": true}));
    let run = lab.run();
    run.assert_failed_saying("did not start from memory");
    assert_eq!(lab.changes(), [BOOT, MEMORY]);
    assert_eq!(lab.phone()["partitions"]["userdata"], "before");
    assert!(
        run.said
            .contains("the phone is in its bootloader and stays there"),
        "{}",
        run.said
    );
    lab.rows_hold();
}

#[test]
fn a_write_cut_in_the_root_leaves_the_phone_in_its_bootloader() {
    let lab = lab("cut");
    lab.faults(json!({"write_dies_in": "userdata"}));
    let run = lab.run();
    run.assert_failed_saying("the run stopped at this step:\nwrite-root:");
    assert_eq!(lab.phone()["at"], "fastboot");
    lab.rows_hold();
}

#[test]
fn an_unhealthy_start_from_storage_ends_in_the_bootloader_by_the_word_with_the_storage_said() {
    let lab = lab("named-unhealthy");
    lab.faults(json!({"unhealthy": true}));
    let run = lab.run();
    run.assert_failed_saying("UNHEALTHY");
    assert_eq!(lab.phone()["at"], "fastboot", "{}", run.said);
    assert!(
        run.said.contains("the storage holds the candidate"),
        "{}",
        run.said
    );
    assert_eq!(
        lab.changes(),
        [BOOT, MEMORY, ROOT],
        "nothing is written back"
    );
    lab.rows_hold();
}

/// A run killed before its first write leaves a phone a restart brings back: the log it leaves says that before it
/// says how to put back what was written.
#[test]
fn before_any_write_the_log_says_a_restart_brings_the_phone_back() {
    let lab = lab("restart-first");
    lab.run().assert_passed();
    let log = std::fs::read_to_string(lab.dir.join("run.log")).unwrap();
    let restart = log
        .find("before image-install has written anything")
        .unwrap_or_else(|| panic!("no word of a restart:\n{log}"));
    assert!(log[restart..].contains("fastboot reboot now"), "{log}");
    assert!(
        restart < log.find("to put back what was written").unwrap(),
        "{log}"
    );
}

#[test]
fn a_write_of_the_root_alone_keeps_the_boot_partition_and_holds_it_by_its_sum() {
    let lab = Lab::new("root-alone", Kind::RootOnly);
    let run = lab.run();
    run.assert_passed();
    let written: Vec<String> = lab
        .calls()
        .into_iter()
        .filter(|c| c.starts_with("image-install run now") && !c.contains("--dry-run"))
        .collect();
    assert!(
        written.len() == 1 && written[0].ends_with("--partition userdata"),
        "{written:?}"
    );
    assert_eq!(lab.phone()["partitions"]["userdata"], "candidate");
    assert!(
        run.said
            .contains("after the write of the root: the plan's boot image"),
        "{}",
        run.said
    );
    lab.rows_hold();
}

#[test]
fn a_boot_partition_that_is_not_the_kept_one_after_the_write_of_the_root_is_said() {
    let lab = Lab::new("root-alone-boot-changed", Kind::RootOnly);
    lab.faults(json!({"boot_changes": true}));
    lab.run()
        .assert_failed_saying("the boot partition is not the kept one");
}

/// The table asked with a lab's device.toml is that lab's plan, with its commands and the evidence it declares.
#[test]
fn a_labs_table_names_its_own_commands_and_the_evidence_it_declares() {
    let mut lab = lab("table-of-the-lab");
    lab.set("evidence", "write-root/end=vm:a-record");
    lab.declare();
    let text = lpoco_promote::table::answer(Some(&lab.file("device.toml")), false)
        .unwrap_or_else(|e| panic!("{e}"));
    assert!(text.contains("in a virtual machine (a-record)"), "{text}");
    assert!(text.contains("procedures/put-back.rs"), "{text}");
    let words = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let named = format!("devlab --device {}", lab.file("device.toml").display());
    assert!(words.contains(&named), "{words}");
    assert!(!text.contains("== two slots"), "{text}");
}

/// The way back's file with `change` made to its text.
fn way_back_changed(lab: &Lab, change: impl FnOnce(String) -> String) {
    lab.way_back(2);
    let text = std::fs::read_to_string(lab.file("way-back.toml")).unwrap();
    lab.write("way-back.toml", change(text));
}

#[test]
fn a_way_back_in_one_place_or_whose_copies_differ_or_were_not_read_today_is_refused() {
    let lab = lab("way-back");
    lab.way_back(1);
    refused(&lab, "kept in 1 place(s): it is kept in two");
    // one disk under two names
    way_back_changed(&lab, |text| {
        let here = "[[file.copy]]\nplace = \"the Pixel 2\"\nfile = \"way-back.tar\"\n";
        let cut = text.find("[[file.copy]]\nplace = \"the Pixel 2\"").unwrap();
        let after = text.find("[dry_run]").unwrap();
        format!("{}{here}{}", &text[..cut], &text[after..])
    });
    refused(&lab, "every copy is on one disk");
    // the file on this machine is another one than the sum says
    lab.way_back(2);
    lab.write("way-back.tar", "another archive");
    refused(&lab, "not the way back's: the two copies differ");
    way_back_changed(&lab, |text| {
        let sum = format!("sha256 = \"{}\"\n[dry_run]", lab.sum("way-back.tar"));
        text.replace(
            &sum,
            &format!("sha256 = \"{}\"\n[dry_run]", "ee".repeat(32)),
        )
    });
    refused(&lab, "the record says the copy read eeee");
    way_back_changed(&lab, |text| {
        text.replace(
            &format!("on = \"{}\"", common::today()),
            "on = \"2026-12-24\"",
        )
    });
    refused(&lab, "a copy is read on the day of the write");
    lab.way_back(2);
    lab.write("research/pixel.md", "read on the Pixel 2\n");
    refused(&lab, "research/pixel.md does not hold the sum");
    way_back_changed(&lab, |text| text.replacen(&lab.sum("way-back.tar"), "", 1));
    refused(&lab, "is no sha256");
    way_back_changed(&lab, |text| {
        text.replace("lane = \"walleye\"", "lane = \"the other walleye\"")
    });
    refused(&lab, "another phone's way back puts nothing back here");
    // the run is judged on what it has, so a way back that leaves out a written partition is none
    way_back_changed(&lab, |text| {
        text.replace(&format!(", \"{}\"]", lab.sum("old.img")), "]")
    });
    refused(&lab, "the plan's way back file of userdata");
    // it says it holds what its archive does not
    lab.way_back(2);
    let mut other = tar::Builder::new(Vec::new());
    other
        .append_path_with_name(lab.file("u-boot.img"), "u-boot.img")
        .unwrap();
    lab.write("way-back.tar", other.into_inner().unwrap());
    let text = std::fs::read_to_string(lab.file("way-back.toml")).unwrap();
    let old = text.split('"').nth(3).unwrap().to_string();
    let text = text.replace(&old, &lab.sum("way-back.tar"));
    lab.write("way-back.toml", text);
    lab.write(
        "research/pixel.md",
        format!("{} {}\n", common::today(), lab.sum("way-back.tar")),
    );
    refused(&lab, "and way_back says it does");
}

#[test]
fn the_way_back_is_listed_packed_by_gzip_xz_or_zstd_too() {
    let lab = lab("packed");
    let plain = std::fs::read(lab.file("way-back.tar")).unwrap();
    for (name, pack) in [("gzip", "-z"), ("xz", "-J"), ("zstd", "--zstd")] {
        let out = std::process::Command::new("tar")
            .args(["-cf", "-", pack, "-C"])
            .arg(lab.file(""))
            .args(["u-boot.img", "old.img"])
            .output()
            .unwrap();
        assert!(out.status.success(), "{name}");
        let old = lab.sum("way-back.tar");
        lab.write("way-back.tar", out.stdout);
        let text = std::fs::read_to_string(lab.file("way-back.toml")).unwrap();
        lab.write(
            "way-back.toml",
            text.replace(&old, &lab.sum("way-back.tar")),
        );
        lab.write(
            "research/pixel.md",
            format!("{} {}\n", common::today(), lab.sum("way-back.tar")),
        );
        lab.read_again();
        lab.run().assert_passed();
        // the stand-in phone as it was
        lab.set_phone(|p| {
            p["at"] = json!("fastboot");
            p["partitions"] = json!({"boot": "before", "userdata": "before"});
        });
    }
    assert!(!plain.is_empty());
}

#[test]
fn a_way_back_whose_dry_run_does_not_say_exactly_what_the_plan_puts_back_is_refused() {
    let lab = lab("way-back-dry");
    way_back_changed(&lab, |text| text[..text.find("[dry_run]").unwrap()].into());
    refused(&lab, "way_back says no dry_run");
    lab.way_back(2);
    let with_log = |lab: &Lab| {
        let text = std::fs::read_to_string(lab.file("way-back.toml")).unwrap();
        let head = &text[..text.find("[dry_run]").unwrap()];
        lab.write(
            "way-back.toml",
            format!(
                "{head}[dry_run]\nfile = \"vm/put-back-dry.log\"\nsha256 = \"{}\"\n",
                lab.sum("vm/put-back-dry.log")
            ),
        );
    };
    lab.put_back_dry_run("boot:u-boot.img");
    with_log(&lab);
    refused(&lab, "it does not put back what is written");
    // a run that was not dry is no dry run
    lab.stand_run(
        "put-back-dry",
        &[("STAND_PUTS", "boot:u-boot.img userdata:old.img")],
        &[],
    );
    with_log(&lab);
    refused(&lab, "not `end : all steps walked");
    // yesterday's dry run says nothing of today
    lab.put_back_dry_run("boot:u-boot.img userdata:old.img");
    let log = std::fs::read_to_string(lab.file("vm/put-back-dry.log")).unwrap();
    let then: String = log
        .lines()
        .map(|l| {
            let (secs, rest) = l.split_once(' ').unwrap();
            format!("{} {rest}\n", secs.parse::<i64>().unwrap() - 172800)
        })
        .collect();
    lab.write("vm/put-back-dry.log", then);
    with_log(&lab);
    refused(&lab, "the way back is checked on the day of the write");
    lab.way_back(2);
    lab.read_again();
    lab.run().assert_passed();
}

#[test]
fn a_virtual_machine_run_that_failed_or_did_not_run_is_refused_however_it_is_recorded() {
    let lab = lab("vm-failed");
    lab.shown("failing", "failing-root", &[("STAND_FAILS", "yes")], &[]);
    lab.read_again();
    refused(&lab, "the run did not pass: its log says FAIL");
    // a dry run walks every step and does none
    lab.shown("failing", "failing-root", &[], &["--dry-run"]);
    refused(&lab, "the run did not pass");
    // the good root's run, named as the failing root's
    lab.records();
    let text = std::fs::read_to_string(lab.file("research/failing.toml")).unwrap();
    let text = text
        .replace("vm/failing.log", "vm/good.log")
        .replace(&lab.sum("vm/failing.log"), &lab.sum("vm/good.log"));
    lab.write("research/failing.toml", text);
    lab.read_again();
    refused(&lab, "does not say it showed failing-root");
    // the log changed since it was recorded
    lab.records();
    let log = std::fs::read_to_string(lab.file("vm/write.log")).unwrap();
    lab.write("vm/write.log", log + "1 end : all steps passed\n");
    refused(&lab, "not the");
    // a record that only says so
    let plan = common::sha256(&std::fs::read(lab.plan_file()).unwrap());
    let said = lab.record("write", &plan);
    let said = said.split("report =").next().unwrap();
    lab.write("research/write.toml", format!("{said}result = \"pass\"\n"));
    refused(&lab, "is no record of a run");
}

#[test]
fn a_reading_counts_only_of_both_each_once_of_every_file_as_it_is_now() {
    let lab = lab("readers");
    let all = |lab: &Lab| -> Vec<String> {
        let text = std::fs::read_to_string(lab.file("research/read.toml")).unwrap();
        text.split("file = \"")
            .skip(1)
            .map(|s| s.split('"').next().unwrap().to_string())
            .collect::<std::collections::BTreeSet<_>>()
            .into_iter()
            .collect()
    };
    let files = all(&lab);
    lab.read_by(&[("lane-coordinator", "one", &files)]);
    refused(&lab, "has 0 readers of the role top-coordinator");
    lab.read_by(&[
        ("lane-coordinator", "Local_A", &files),
        ("top-coordinator", " local_a ", &files),
    ]);
    refused(&lab, "the two readers each name their own session");
    let short: Vec<String> = files
        .iter()
        .filter(|f| *f != "vm/hanging.log")
        .cloned()
        .collect();
    lab.read_by(&[
        ("lane-coordinator", "a", &files),
        ("top-coordinator", "b", &short),
    ]);
    refused(&lab, "the top-coordinator lists no reading of");
    // what the gate is to check and expect is read too
    let unread: Vec<String> = files
        .iter()
        .filter(|f| *f != "device.toml")
        .cloned()
        .collect();
    lab.read_by(&[
        ("lane-coordinator", "a", &files),
        ("top-coordinator", "b", &unread),
    ]);
    refused(&lab, "device.toml (sha256");
    lab.read_again();
    // the judge's report changed after it was read
    let memory = std::fs::read_to_string(lab.file("memory.jsonl")).unwrap();
    lab.write("memory.jsonl", memory + " ");
    refused(&lab, "the reading no longer counts");
}

#[test]
fn a_record_or_a_plan_of_another_phone_is_refused() {
    let lab = lab("other-unit");
    let text = std::fs::read_to_string(lab.file("research/good.toml")).unwrap();
    lab.write(
        "research/good.toml",
        text.replace("lane = \"walleye\"", "lane = \"the other walleye\""),
    );
    lab.read_again();
    refused(&lab, "it shows another phone's write");
    lab.records();
    let declaration = lab
        .declaration(Kind::Partitions)
        .replace("google-walleye", "google-marlin");
    lab.plan_of(&declaration);
    lab.records();
    refused(&lab, "it is another phone's plan");
}

#[test]
fn a_failed_write_says_each_file_that_puts_it_back_and_the_command_that_does() {
    let lab = lab("put-back-said");
    lab.faults(json!({"write_dies_in": "userdata"}));
    let run = lab.run();
    run.assert_failed_saying("to put back what was written:");
    for (partition, name) in [("boot", "u-boot.img"), ("userdata", "old.img")] {
        let line = format!(
            "{partition}: {} (sha256 {})",
            lab.file(name).display(),
            lab.sum(name)
        );
        assert!(run.said.contains(&line), "no {line:?} in:\n{}", run.said);
    }
    assert!(
        run.said.contains(
            "run, with the phone in its bootloader: procedures/put-back.rs --stage put-back"
        ),
        "{}",
        run.said
    );
}

#[test]
fn a_phone_without_slots_declares_the_command_that_puts_it_back_and_it_is_there() {
    let mut lab = lab("put-back-declared");
    lab.unset("put_back");
    lab.declare();
    lab.run_with(&[])
        .assert_failed_saying("put_back names no command");
    lab.set("put_back", "procedures/gone.rs");
    refused(&lab, "no such file is on this machine");
    lab.set(
        "put_back",
        &format!("procedures/put-back.rs {}", common::SERIAL),
    );
    lab.declare();
    lab.run_with(&[])
        .assert_failed_saying("put_back holds the phone's serial");
}

/// Checks of the phone: two partitions read off it over the root's connection, by the gate, before the first write.
#[test]
fn a_declared_check_of_the_phone_refuses_where_it_does_not_hold_or_cannot_be_measured() {
    let mut lab = lab("checks");
    lab.set(
        "checks",
        "dtbo-empty=zero:dtbo vbmeta-flags=bytes:vbmeta:120:00000003",
    );
    let part = |name: &str, bytes: &[u8]| {
        std::fs::write(lab.dir.join("stand/parts").join(name), bytes).unwrap()
    };
    let vbmeta = |flags: u8| {
        let mut bytes = vec![7u8; 256];
        bytes[120..124].copy_from_slice(&[0, 0, 0, flags]);
        bytes
    };
    part("dtbo", &[0; 4096]);
    part("vbmeta", &vbmeta(3));
    // the phone in its bootloader answers no connection: nothing measured, nothing written
    refused_without_a_write(&lab, "check dtbo-empty could not be measured");
    let running = |lab: &Lab| {
        lab.set_phone(|p| {
            p["at"] = json!("root");
            p["old_root"] = json!(true);
        })
    };
    running(&lab);
    part("dtbo", &[0, 0, 9]);
    refused_without_a_write(&lab, "check dtbo-empty: dtbo is not all zero");
    part("dtbo", &[0; 4096]);
    part("vbmeta", &vbmeta(0));
    running(&lab);
    refused_without_a_write(
        &lab,
        "check vbmeta-flags: vbmeta holds 00000000 at byte 120, not 00000003",
    );
    std::fs::remove_file(lab.dir.join("stand/parts/vbmeta")).unwrap();
    running(&lab);
    refused_without_a_write(&lab, "check vbmeta-flags could not be measured");
    part("vbmeta", &vbmeta(3));
    running(&lab);
    let run = lab.run();
    run.assert_passed();
    assert!(
        run.said.contains("check vbmeta-flags holds"),
        "{}",
        run.said
    );
}

fn refused_without_a_write(lab: &Lab, words: &str) {
    let run = lab.run();
    run.assert_failed_saying(words);
    assert!(lab.changes().is_empty(), "{:?}", lab.calls());
}

#[test]
fn the_report_from_storage_is_of_the_boot_the_phone_is_in() {
    let lab = lab("report-boot");
    lab.faults(json!({"report_of_boot": "boot-from-memory"}));
    lab.run()
        .assert_failed_saying("is not the report of the start the phone is in");
}

#[test]
fn a_check_the_memory_start_passed_and_storage_skips_is_caught() {
    let lab = lab("named-skipped");
    lab.faults(json!({"skipped_check": "composed-base"}));
    lab.run()
        .assert_failed_saying("not measured: composed-base");
}

#[test]
fn a_judges_report_that_changed_since_it_was_read_is_not_compared_against() {
    let lab = lab("report-changed");
    lab.faults(json!({"memory_report_changes": true}));
    lab.run()
        .assert_failed_saying("it changed since it was read");
}

#[test]
fn a_plan_that_changed_after_the_gate_passed_it_is_not_written_further() {
    let lab = lab("plan-changed");
    lab.faults(json!({"plan_changes": true}));
    lab.run()
        .assert_failed_saying("it changed since it was read, and nothing more is written");
    assert_eq!(lab.phone()["partitions"]["userdata"], "before");
}

#[test]
fn a_plan_with_nothing_that_puts_the_boot_partition_back_is_refused() {
    let lab = lab("no-boot-way-back");
    let declaration = lab.declaration(Kind::Partitions);
    let at = declaration.find("way_back_files = [").unwrap() + "way_back_files = [".len();
    let boot_ends = at + declaration[at..].find("},").unwrap() + 2;
    let declaration = format!("{}{}", &declaration[..at], &declaration[boot_ends..]).replace(
        "size = 134217728\n",
        "size = 134217728\nnothing_puts_it_back = true\n",
    );
    lab.plan_of(&declaration);
    lab.records();
    refused(&lab, "the plan puts nothing back on boot");
}

#[test]
fn a_copy_in_memory_and_a_record_that_is_the_way_back_itself_are_no_second_place() {
    let lab = lab("no-copy");
    let shm = std::path::PathBuf::from(format!("/dev/shm/lpoco-promote-{}", std::process::id()));
    std::fs::copy(lab.file("way-back.tar"), &shm).unwrap();
    way_back_changed(&lab, |text| {
        text.replace(
            "file = \"way-back.tar\"",
            &format!("file = \"{}\"", shm.display()),
        )
    });
    let run = lab.run();
    std::fs::remove_file(&shm).unwrap();
    run.assert_failed_saying("is on a tmpfs, which is in memory");
    assert!(lab.changes().is_empty(), "{:?}", lab.calls());
    // the way back's own file holds the sum and the day, and was read on no other device
    way_back_changed(&lab, |text| {
        text.replace(
            "record = \"research/pixel.md\"",
            "record = \"way-back.toml\"",
        )
    });
    refused(&lab, "no record of what was read elsewhere");
}

#[test]
fn a_way_back_file_in_a_folder_named_by_the_serial_is_said_without_it() {
    let lab = lab("serial-path");
    std::fs::create_dir(lab.file(common::SERIAL)).unwrap();
    let named = lab.file(common::SERIAL).join("u-boot.img");
    std::fs::copy(lab.file("u-boot.img"), &named).unwrap();
    let declaration = lab.declaration(Kind::Partitions).replace(
        &format!("{:?}", lab.file("u-boot.img")),
        &format!("{named:?}"),
    );
    lab.plan_of(&declaration);
    lab.records();
    lab.faults(json!({"write_dies_in": "userdata"}));
    let run = lab.run();
    run.assert_failed_saying("{serial}/u-boot.img");
    assert!(!run.said.contains(common::SERIAL), "{}", run.said);
}

#[test]
fn what_was_not_counted_is_said() {
    let mut lab = lab("counted");
    let run = lab.run();
    run.assert_passed();
    assert!(
        run.said.contains("what the checks counted was NOT judged"),
        "{}",
        run.said
    );
    lab.set("same", "composed-base");
    lab.set_phone(|p| {
        p["partitions"] = json!({"boot": "before", "userdata": "before"});
        p["at"] = json!("fastboot");
    });
    let run = lab.run();
    run.assert_passed();
    assert!(
        run.said
            .contains("a count that fell in another passing check was NOT judged"),
        "{}",
        run.said
    );
}

#[test]
fn a_step_reached_alone_writes_nothing() {
    let lab = lab("named-from");
    lab.declare();
    let run = lab.run_with(&[
        "--from",
        "image-install writes the root's partition and reads it back",
    ]);
    run.assert_failed_saying(
        "out of order: the step \"the written boot image starts from memory\"",
    );
    assert!(lab.changes().is_empty(), "{:?}", lab.calls());
}

#[test]
fn a_start_from_memory_changes_what_runs_and_is_listed_as_a_step() {
    let lab = lab("memory-kind");
    lab.declare();
    let run = lab.run_with(&["--dry-run"]);
    run.assert_passed();
    let listed = run
        .said
        .lines()
        .find(|l| l.contains("the written boot image, started from memory, comes"))
        .unwrap();
    assert!(listed.trim_start().starts_with("step "), "{listed}");
}

#[test]
fn no_serial_is_printed_or_logged_and_the_lane_names_the_phone() {
    let lab = lab("serial");
    lab.declare();
    let dry = lab.run_with(&["--dry-run"]);
    dry.assert_passed();
    let run = lab.run();
    run.assert_passed();
    let log = std::fs::read_to_string(lab.dir.join("run.log")).unwrap();
    for said in [&dry.said, &run.said, &log] {
        assert!(!said.contains(common::SERIAL), "{said}");
    }
    assert!(run.said.contains("writing to {serial}"), "{}", run.said);
    assert!(run.said.contains("{serial}: sending"), "{}", run.said);
    assert!(run.said.contains("lane walleye"), "{}", run.said);
}

#[test]
fn without_the_runs_of_the_write_and_of_the_fall_backs_nothing_is_written() {
    let mut lab = lab("named-records");
    for key in [
        "shown_write",
        "shown_failing_root",
        "shown_lapse",
        "shown_killed_petter",
    ] {
        let kept = lab.table.clone();
        lab.unset(key);
        refused(&lab, &format!("{key} names no record"));
        lab.table = kept;
    }
}

#[test]
fn the_written_image_is_judged_by_itself_and_differs_from_the_judged_one_only_where_declared() {
    let mut lab = lab("join");
    lab.unset("word");
    refused(&lab, "[procedures.promote] word names its own judgement");
    lab.set("word", "word");
    lab.set("join_differs", "etc/other");
    refused(
        &lab,
        "differ in files [procedures.promote] join_differs does not name: init",
    );
    lab.set("join_differs", "init");
    lab.write("images/cand.img", boot_image("another kernel", &SIBLING));
    lab.judged(Kind::Partitions, None);
    refused(&lab, "carry different kernels");
    lab.write("images/cand.img", boot_image("kernel", &WRITTEN));
    lab.judged(Kind::Partitions, None);
    lab.run().assert_passed();
}

/// The phone runs an earlier default: the written boot image finds its root, after its write and from memory, and is
/// sent back to the bootloader by the word each time.
#[test]
fn a_later_default_is_written_over_the_one_that_runs() {
    let mut lab = lab("named-later");
    lab.set("default", "n");
    lab.judged(Kind::Partitions, Some("n"));
    lab.set_phone(|p| {
        p["at"] = json!("root");
        p["old_root"] = json!(true);
    });
    let run = lab.run();
    run.assert_passed();
    assert_eq!(lab.changes(), [BOOT, MEMORY, ROOT], "{}", run.said);
    assert!(run.said.contains("a pair never judged"), "{}", run.said);
    lab.rows_hold();
}

#[test]
fn another_phone_or_a_low_battery_is_not_written() {
    let lab = lab("phone");
    for (fault, words) in [
        (json!({"product": "walleye"}), "says product walleye"),
        (
            json!({"battery_mv": 3500}),
            "below [health] battery_floor_mv",
        ),
    ] {
        lab.faults(fault);
        lab.run().assert_failed_saying(words);
        assert!(lab.changes().is_empty(), "{:?}", lab.calls());
    }
}
