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
    let ids: Vec<String> = lab.rows().into_iter().map(|r| r.id).collect();
    assert_eq!(ids, ["P0", "P1", "P2", "P3", "P4", "P5"]);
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
    run.assert_failed_saying("moment P3");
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

#[test]
fn a_way_back_on_one_device_or_whose_copies_differ_is_refused_and_another_labs_phone_is_not_asked()
{
    let lab = lab("way-back");
    lab.way_back(1);
    refused(&lab, "read on 1 device(s): it is kept on two");
    // the file on this machine is another one than the sum says
    lab.way_back(2);
    lab.write("way-back.tar", "another archive");
    refused(&lab, "does not print the sum");
    // the second device's record saw another sum
    lab.way_back(2);
    let both = std::fs::read_to_string(lab.file("way-back.toml")).unwrap();
    let at = both.rfind("sha256 = ").unwrap();
    lab.write(
        "way-back.toml",
        format!("{}sha256 = \"{}\"\n", &both[..at], "ee".repeat(32)),
    );
    refused(&lab, "the two copies differ");
    lab.way_back(2);
    let pixel = "[[file.copy]]\ncommand = [\"adb\", \"-s\", \"ANOTHERPHONE\", \"shell\", \"sha256sum\", \"/data/local/tmp/x\"]\n";
    let both = std::fs::read_to_string(lab.file("way-back.toml")).unwrap();
    lab.write("way-back.toml", both + pixel);
    refused(&lab, "reaches a device that is not this phone's serial");
    assert!(
        lab.calls().iter().all(|c| !c.starts_with("adb ")),
        "another lab's phone is never asked: {:?}",
        lab.calls()
    );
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
