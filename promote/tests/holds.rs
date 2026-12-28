//! Whatever happens to the lab machine's terminal or to the operator's keys, a write that began is finished and
//! read back or its way back runs, and what puts the phone back stands in the run's log before anything is written.
//! Each shape, against the stand-in phone, with the run's output closed at every row, signals sent mid-write and the
//! run killed.

mod common;

use common::{Kind, Lab, SERIAL};
use serde_json::{json, Value};
use std::os::unix::process::CommandExt;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

/// The longest a run of this file may take: it is what tells a run that is held still from one that ends.
const BOUND: Duration = Duration::from_secs(120);

/// The put-back commands of a phone with slots, as the log holds them, and how to reach the bootloader for them.
const SLOTS_BACK: [&str; 4] = [
    "fastboot set-active now b",
    "adb -s {serial} shell bootctl mark-boot-successful",
    "previous/install-steps.toml",
    "by hand: hold volume down",
];
/// And of one without.
const PARTITIONS_BACK: [&str; 2] = [
    "run, with the phone in its bootloader: procedures/put-back.rs --stage put-back",
    "by hand: hold volume down",
];

fn lab(name: &str, kind: Kind) -> Lab {
    let lab = Lab::new(name, kind);
    lab.declare();
    lab
}

fn faults(lab: &Lab, faults: Value) {
    std::fs::write(lab.stand("faults.json"), faults.to_string()).unwrap();
}

fn log(lab: &Lab) -> String {
    std::fs::read_to_string(lab.dir.join("run.log")).unwrap_or_default()
}

fn wait_for(lab: &Lab, run: &mut Child, file: &str) {
    let until = Instant::now() + BOUND;
    while !lab.stand(file).exists() {
        assert!(
            run.try_wait().unwrap().is_none(),
            "the run ended and no {file}:\n{}",
            log(lab)
        );
        assert!(Instant::now() < until, "no {file}:\n{}", log(lab));
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn end(lab: &Lab, run: &mut Child) -> Option<i32> {
    let until = Instant::now() + BOUND;
    loop {
        if let Some(status) = run.try_wait().unwrap() {
            return status.code();
        }
        if Instant::now() > until {
            let _ = run.kill();
            panic!("the run is held still:\n{}", log(lab));
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// The procedure in a process group of its own, as a terminal's foreground job is, its output in pipes of the test.
fn start(lab: &Lab, piped: bool) -> Child {
    let out = || if piped { Stdio::piped() } else { Stdio::null() };
    lab.command()
        .stdout(out())
        .stderr(out())
        .process_group(0)
        .spawn()
        .unwrap()
}

fn send(run: &Child, signal: &str) {
    let ok = Command::new("kill")
        .args([&format!("-{signal}"), "--", &format!("-{}", run.id())])
        .status()
        .unwrap();
    assert!(ok.success(), "kill -{signal}");
}

fn says_what_puts_it_back(lab: &Lab) {
    let log = log(lab);
    let back: &[&str] = match lab.kind {
        Kind::Slots => &SLOTS_BACK,
        Kind::Partitions | Kind::RootOnly => &PARTITIONS_BACK,
    };
    for command in back {
        assert!(log.contains(command), "no {command:?} in:\n{log}");
    }
}

/// The run whose output goes away at the call `call` of the moment `row`: its exit, with what the phone held then
/// and at the end.
fn closed_at(lab: &Lab, row: &str, call: Option<&str>, both: bool, more: &Value) -> Option<i32> {
    let mut all = more.clone();
    all["lose_output_at"] = json!({ "moment": row, "call": call });
    faults(lab, all);
    lab.prepare();
    let mut run = start(lab, true);
    wait_for(lab, &mut run, "lose-output");
    drop(run.stdout.take());
    let kept = if both {
        drop(run.stderr.take());
        None
    } else {
        run.stderr.take()
    };
    std::fs::write(lab.stand("output-lost"), "").unwrap();
    // what is kept of the error stream is read to its end, so that it never fills
    let reader =
        kept.map(|mut e| std::thread::spawn(move || std::io::copy(&mut e, &mut std::io::sink())));
    let code = end(lab, &mut run);
    drop(reader);
    code
}

/// Every row a healthy run passes, and the call of it at which the output is closed: a row with no call of its own
/// is met at the last one before it.
type Rows = &'static [(&'static str, Option<&'static str>)];

const SLOT_ROWS: Rows = &[
    ("to-bootloader", None),
    ("kept-restart", None),
    ("write", None),
    ("written-to-bootloader", None),
    ("written-active", None),
    // the last read after set_active, before the line of the tries and the next row
    ("written-active", Some("getvar slot-successful:a")),
    ("written-start", None),
    ("written-mark", None),
    ("marked-to-bootloader", None),
    ("marked-restart", None),
];

#[test]
fn a_run_of_a_phone_with_slots_goes_on_to_its_end_whatever_row_its_output_is_closed_at() {
    for (n, (row, call)) in SLOT_ROWS.iter().enumerate() {
        let lab = lab(&format!("closed-slots-{n}"), Kind::Slots);
        let code = closed_at(&lab, row, *call, false, &json!({}));
        let log = log(&lab);
        assert_eq!(code, Some(0), "closed at {row} {call:?}:\n{log}");
        assert_eq!(log.matches("is not read any more").count(), 1, "{log}");
        let phone = lab.phone();
        assert_eq!(phone["current"], "a", "{row}: {phone}");
        assert_eq!(phone["successful"]["a"], true, "{row}: {phone}");
        says_what_puts_it_back(&lab);
    }
}

#[test]
fn a_run_of_a_phone_with_slots_still_puts_back_whatever_row_its_output_is_closed_at() {
    // the reaching of the kept slot, the write, the way back's steps, and what follows it
    let rows: [(&str, Option<&str>, Value); 7] = [
        ("kept-active", None, json!({"unhealthy": true})),
        ("write", None, json!({"unhealthy": true})),
        (
            "written-start",
            Some("phone root"),
            json!({"unhealthy": true}),
        ),
        ("back-active", None, json!({"unhealthy": true})),
        ("previous-write", None, json!({"unhealthy": true})),
        ("previous-start", None, json!({"unhealthy": true})),
        ("write", None, json!({"write_dies_in": "boot"})),
    ];
    for (n, (row, call, more)) in rows.iter().enumerate() {
        let lab = lab(&format!("closed-back-{n}"), Kind::Slots);
        if *row == "kept-active" {
            lab.set_phone(|p| {
                p["at"] = json!("root");
                p["current"] = json!("a");
                p["successful"]["a"] = json!(true);
                p["successful"]["b"] = json!(false);
            });
        }
        let code = closed_at(&lab, row, *call, true, more);
        let log = log(&lab);
        assert_eq!(code, Some(1), "closed at {row} {call:?}:\n{log}");
        assert!(!log.contains("PANIC"), "{log}");
        assert!(!log.contains("FAIL way back"), "{row}: {log}");
        let phone = lab.phone();
        assert_eq!(phone["current"], "a", "{row}: {phone}\n{log}");
        assert_eq!(phone["successful"]["a"], true, "{row}: {phone}\n{log}");
        assert_eq!(phone["partitions"]["system_a"], "previous", "{row}\n{log}");
        says_what_puts_it_back(&lab);
    }
}

#[test]
fn a_run_of_a_phone_without_slots_ends_as_it_would_whatever_row_its_output_is_closed_at() {
    for row in ["write-boot", "from-memory", "write-root", "start-written"] {
        let lab = lab(&format!("closed-parts-{row}"), Kind::Partitions);
        let call = None;
        let code = closed_at(&lab, row, call, false, &json!({}));
        let log = log(&lab);
        assert_eq!(code, Some(0), "closed at {row}:\n{log}");
        assert_eq!(lab.phone()["at"], "root", "{row}: {log}");
        says_what_puts_it_back(&lab);
    }
}

#[test]
fn a_run_of_a_phone_without_slots_still_rests_in_its_bootloader_whatever_row_its_output_is_closed_at(
) {
    for (row, more) in [
        ("write-boot", json!({"write_dies_in": "boot"})),
        ("write-root", json!({"write_dies_in": "userdata"})),
        // the last row before the start from storage is judged, and the row of the way back
        ("start-written", json!({"unhealthy": true})),
        ("unhealthy-to-bootloader", json!({"unhealthy": true})),
    ] {
        let lab = lab(&format!("closed-parts-back-{row}"), Kind::Partitions);
        let code = closed_at(&lab, row, None, true, &more);
        let log = log(&lab);
        assert_eq!(code, Some(1), "closed at {row}:\n{log}");
        assert!(!log.contains("PANIC"), "{log}");
        assert!(!log.contains("FAIL way back"), "{row}: {log}");
        assert_eq!(lab.phone()["at"], "fastboot", "{row}: {log}");
        says_what_puts_it_back(&lab);
    }
}

#[test]
fn a_signal_mid_write_does_not_cut_the_write_and_the_way_back_runs_when_it_ends() {
    for (kind, signal, exit) in [
        (Kind::Slots, "INT", 130),
        (Kind::Slots, "HUP", 129),
        (Kind::Slots, "QUIT", 131),
        (Kind::Partitions, "INT", 130),
    ] {
        let lab = lab(&format!("signal-{signal}-{}", kind as u8), kind);
        faults(&lab, json!({"write_waits": true}));
        lab.prepare();
        let mut run = start(&lab, false);
        wait_for(&lab, &mut run, "writing");
        send(&run, signal);
        std::thread::sleep(Duration::from_millis(600));
        assert!(
            run.try_wait().unwrap().is_none(),
            "{signal}: the run did not wait for the write:\n{}",
            log(&lab)
        );
        std::fs::write(lab.stand("go"), "").unwrap();
        let code = end(&lab, &mut run);
        let log = log(&lab);
        let phone = lab.phone();
        match kind {
            Kind::Slots => {
                // the candidate's write went to its end, and then the previous composition's over it
                let wrote = std::fs::read_to_string(lab.stand("wrote")).unwrap_or_default();
                assert_eq!(wrote.lines().count(), 2, "{signal}: a write was cut\n{log}");
                assert_eq!(
                    phone["partitions"]["boot_a"], "previous",
                    "the way back ran: {log}"
                );
                assert_eq!(phone["current"], "a", "{log}");
                assert_eq!(phone["successful"]["a"], true, "{log}");
            }
            Kind::Partitions | Kind::RootOnly => {
                assert_eq!(
                    phone["partitions"]["boot"], "candidate",
                    "{signal}: the write was cut\n{log}"
                );
                assert_eq!(phone["partitions"]["userdata"], "before", "{log}");
                assert_eq!(phone["at"], "fastboot", "the way back ran: {log}");
            }
        }
        assert!(log.contains("the write is not cut"), "{log}");
        assert_eq!(code, Some(exit), "{log}");
        says_what_puts_it_back(&lab);
    }
}

/// A run held at the call `at` names and sent `signal` there: its exit, and what it said on standard error.
fn signalled_at(lab: &Lab, at: Value, more: Value, signal: &str) -> (Option<i32>, String) {
    let mut all = more;
    all["hold_at"] = at;
    faults(lab, all);
    lab.prepare();
    let said = lab.dir.join("stderr");
    let mut run = lab
        .command()
        .stdout(Stdio::null())
        .stderr(std::fs::File::create(&said).unwrap())
        .process_group(0)
        .spawn()
        .unwrap();
    wait_for(lab, &mut run, "holding");
    send(&run, signal);
    let code = end(lab, &mut run);
    (code, std::fs::read_to_string(said).unwrap())
}

#[test]
fn a_signal_while_the_kept_slot_is_kept_ends_with_it_marked_and_current() {
    // our own default runs, or the phone rests in its bootloader on it: the kept slot is made active and marked
    for (n, (from, call, more, signal, exit)) in [
        ("root", "mark-boot-successful", json!({}), "INT", 130),
        // the kept system still starting when the signal comes
        (
            "root",
            "get-state",
            json!({"kept_boot_asks": 2}),
            "HUP",
            129,
        ),
        (
            "root",
            "get-state",
            json!({"kept_boot_asks": 2}),
            "TERM",
            143,
        ),
        ("fastboot", "mark-boot-successful", json!({}), "INT", 130),
    ]
    .into_iter()
    .enumerate()
    {
        let lab = lab(&format!("keeping-{n}"), Kind::Slots);
        lab.set_phone(|p| {
            p["at"] = json!(from);
            p["current"] = json!("a");
            p["successful"]["a"] = json!(true);
            p["successful"]["b"] = json!(false);
        });
        let row = if call == "get-state" {
            "kept-start"
        } else {
            "kept-mark"
        };
        let at = json!({"moment": row, "call": call});
        let (code, said) = signalled_at(&lab, at, more, signal);
        let log = log(&lab);
        assert_eq!(code, Some(exit), "{call} {signal}:\n{log}");
        let phone = lab.phone();
        assert_eq!(phone["current"], "b", "{call} {signal}: {phone}\n{log}");
        assert_eq!(phone["successful"]["b"], true, "{call}: {phone}\n{log}");
        // and its system is started, as the step itself would have left it
        assert_eq!(phone["at"], "android", "{call} {signal}: {phone}\n{log}");
        assert!(!log.contains("FAIL way back"), "{log}");
        // what the step failed for reaches the terminal, not the log alone; and it gives nothing to type while the
        // way back does it again
        assert!(said.contains("DO NOT RESTART"), "{call} {signal}:\n{said}");
        assert!(!said.contains("set_active b"), "{call} {signal}:\n{said}");
    }
}

#[test]
fn a_signal_while_the_written_slot_is_still_starting_ends_with_the_previous_composition_back() {
    let lab = lab("written-starting", Kind::Slots);
    let at = json!({"moment": "written-start", "call": "phone root"});
    let (code, _) = signalled_at(&lab, at, json!({"root_boot_asks": 2}), "INT");
    let log = log(&lab);
    assert_eq!(code, Some(130), "{log}");
    let phone = lab.phone();
    assert_eq!(phone["current"], "a", "{phone}\n{log}");
    assert_eq!(phone["partitions"]["system_a"], "previous", "{log}");
    assert_eq!(phone["successful"]["b"], true, "{phone}\n{log}");
    assert_eq!(phone["at"], "root", "{phone}\n{log}");
    assert!(!log.contains("FAIL way back"), "{log}");
}

#[test]
fn a_signal_that_cuts_the_read_of_the_kept_slots_mark_writes_nothing() {
    // the slot is marked: a read the signal cut says nothing of it
    let lab = lab("cut-read", Kind::Slots);
    let at = json!({"call": "getvar slot-successful:b"});
    let (code, _) = signalled_at(&lab, at, json!({}), "INT");
    let log = log(&lab);
    assert_eq!(code, Some(130), "{log}");
    assert_eq!(lab.changes(), Vec::<String>::new(), "{log}");
    assert_eq!(lab.phone()["at"], "android", "{log}");
}

#[test]
fn a_signal_while_the_marked_kept_system_is_waited_for_is_not_recorded_as_its_failure() {
    // the restart itself cut: the phone is still in its bootloader, and the way back starts it
    let lab = lab("cut-restart", Kind::Slots);
    let at = json!({"moment": "kept-restart", "call": "fastboot reboot now"});
    let (code, said) = signalled_at(&lab, at, json!({}), "INT");
    let log = log(&lab);
    assert_eq!(code, Some(130), "{log}");
    assert_eq!(lab.phone()["at"], "android", "{log}");
    assert!(!log.contains("did not come up"), "{log}");
    assert!(!said.contains("did not come up"), "{said}");
}

#[test]
fn a_word_to_the_bootloader_the_signal_cut_before_it_arrived_fails_no_way_back() {
    // the phone never leaves its system, so no bootloader comes
    let lab = lab("word-cut", Kind::Slots);
    let at = json!({"call": "reboot bootloader"});
    let (code, _) = signalled_at(&lab, at, json!({}), "INT");
    let log = log(&lab);
    assert_eq!(code, Some(130), "{log}");
    assert_eq!(lab.phone()["at"], "android", "{log}");
    assert!(!log.contains("FAIL way back"), "{log}");
}

#[test]
fn a_way_back_waits_for_the_bootloader_the_signal_came_on_the_way_to() {
    // (the shape, whether the phone runs our own default, where it is to end: as it was found)
    for (n, (kind, ours, found)) in [
        (Kind::Slots, false, "android"),
        (Kind::Slots, true, "root"),
        (Kind::Partitions, true, "old"),
    ]
    .into_iter()
    .enumerate()
    {
        let lab = lab(&format!("on-the-way-{n}"), kind);
        if ours {
            lab.set_phone(|p| {
                p["at"] = json!("root");
                if kind == Kind::Slots {
                    p["current"] = json!("a");
                    p["successful"]["a"] = json!(true);
                }
            });
        }
        // the first look for a phone that was told to go and is not there yet
        let at = json!({"call": "fastboot state", "at": "going"});
        let (code, _) = signalled_at(&lab, at, json!({"bootloader_after_asks": 3}), "INT");
        let log = log(&lab);
        assert_eq!(code, Some(130), "{log}");
        // it came there and was started again, as it was found
        assert_eq!(lab.phone()["at"], found, "{log}");
        assert!(!log.contains("FAIL way back"), "{log}");
    }
}

#[test]
fn a_root_call_that_hangs_is_waited_for_by_the_clock() {
    // the first ask of the written root after its start is never let go: root_wait is 4 s
    let lab = lab("root-hangs", Kind::Slots);
    faults(
        &lab,
        json!({"hold_at": {"moment": "written-start", "call": "phone root"}}),
    );
    let began = Instant::now();
    let run = lab.run_with(&[]);
    assert_eq!(run.code, 1, "{}", run.said);
    assert!(run.said.contains("did not come within 4 s"), "{}", run.said);
    assert!(began.elapsed() < Duration::from_secs(40), "{}", run.said);
    assert_eq!(
        lab.phone()["partitions"]["system_a"],
        "previous",
        "{}",
        run.said
    );
}

#[test]
fn what_the_writer_left_holding_its_output_does_not_hold_the_run() {
    let lab = lab("left-child", Kind::Slots);
    faults(&lab, json!({"write_leaves_a_child": true}));
    let began = Instant::now();
    let run = lab.run_with(&[]);
    let took = began.elapsed();
    // the child is the test's to end
    if let Ok(pid) = std::fs::read_to_string(lab.stand("child-pid")) {
        let _ = Command::new("kill").args(["-KILL", &pid]).status();
    }
    run.assert_passed();
    assert!(took < Duration::from_secs(45), "{took:?}:\n{}", run.said);
}

#[test]
fn a_run_killed_at_the_first_block_leaves_what_puts_the_phone_back_in_its_log() {
    for kind in [Kind::Slots, Kind::Partitions] {
        let lab = lab(&format!("killed-{}", kind as u8), kind);
        faults(&lab, json!({"write_waits": true}));
        lab.prepare();
        let mut run = start(&lab, false);
        wait_for(&lab, &mut run, "writing");
        // no handler sees this one: only what is already on the disk is left
        run.kill().unwrap();
        run.wait().unwrap();
        says_what_puts_it_back(&lab);
        // the writer is not the run's to kill: let it end before the test does
        std::fs::write(lab.stand("go"), "").unwrap();
        let until = Instant::now() + BOUND;
        while !lab.stand("wrote").exists() && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(lab.stand("wrote").exists(), "the writer ended");
    }
}

#[test]
fn nothing_is_written_where_what_puts_the_phone_back_cannot_be_put_on_the_disk() {
    for kind in [Kind::Slots, Kind::Partitions] {
        let lab = lab(&format!("full-{}", kind as u8), kind);
        lab.prepare();
        let out = lab
            .command_logged("/dev/full".as_ref())
            .env_remove("STAND_IN_LOG")
            .output()
            .unwrap();
        let said = String::from_utf8_lossy(&out.stderr);
        assert_eq!(out.status.code(), Some(1), "{said}");
        assert!(said.contains("is not on the disk"), "{said}");
        assert_eq!(lab.changes(), Vec::<String>::new(), "{said}");
    }
}

#[test]
fn a_system_that_does_not_come_up_after_a_way_back_restarts_it_is_said_with_do_not_restart() {
    for (name, more) in [
        // the put-back's own last restart, and the restart of a phone found where nothing was written
        (
            "back",
            json!({"unhealthy": true, "kept_does_not_come_back": "after_write"}),
        ),
        (
            "found",
            json!({"product": "another", "kept_does_not_come_back": true}),
        ),
    ] {
        let lab = lab(&format!("gone-{name}"), Kind::Slots);
        faults(&lab, more);
        let run = lab.run_with(&[]);
        let log = log(&lab);
        assert_eq!(run.code, 1, "{}", run.said);
        assert!(log.contains("DO NOT RESTART IT"), "{name}:\n{log}");
        assert!(log.contains("hold volume down"), "{name}:\n{log}");
    }
}

#[test]
fn a_phone_said_not_to_restart_is_not_restarted_by_the_way_back_after_it() {
    // the kept system fails and the phone comes back to its bootloader, where a way back could restart it
    let lab = lab("drops-back", Kind::Slots);
    faults(&lab, json!({"kept_does_not_come_back": "drops_back"}));
    let run = lab.run_with(&[]);
    let log = log(&lab);
    assert_eq!(run.code, 1, "{}", run.said);
    assert!(log.contains("DO NOT RESTART IT"), "{log}");
    let restarts = lab
        .calls()
        .iter()
        .filter(|c| c.contains("fastboot reboot now"))
        .count();
    assert_eq!(restarts, 1, "{log}");
}

#[test]
fn a_probe_of_android_that_hangs_does_not_hold_the_run() {
    let lab = lab("probe-hangs", Kind::Slots);
    faults(&lab, json!({"probe_hangs": true}));
    let began = Instant::now();
    let run = lab.run_with(&[]);
    assert_eq!(run.code, 1, "{}", run.said);
    assert!(
        began.elapsed() < Duration::from_secs(40),
        "held by the probe:\n{}",
        log(&lab)
    );
    assert_eq!(lab.changes(), Vec::<String>::new(), "{}", log(&lab));
}

#[test]
fn an_export_reaches_no_phone_and_logs_the_checks_scripts() {
    let mut lab = lab("export", Kind::Partitions);
    lab.set("checks", "dtbo-empty=zero:dtbo");
    lab.declare();
    let run = lab.run_with(&["--export"]);
    run.assert_passed();
    let calls = lab.calls().join("\n");
    assert!(!calls.contains("phone root"), "{calls}");
    assert!(!calls.contains("fastboot"), "{calls}");
    let log = log(&lab);
    assert!(
        log.lines()
            .any(|l| l.contains(" script ") && l.contains("by-partlabel")),
        "{log}"
    );
}

#[test]
fn a_run_asked_for_one_stage_cannot_show_a_kind_of_run() {
    let lab = Lab::new("stage", Kind::Slots);
    let plan = lab.plan_file().display().to_string();
    lab.stand_run(
        "part",
        &[
            ("STAND_STAGES", "1"),
            ("STAND_SHOWN", "write"),
            ("STAND_PLAN", &plan),
        ],
        &["--stage", "boot-only"],
    );
    let log = std::fs::read_to_string(lab.file("vm/part.log")).unwrap();
    assert!(!log.contains("shown write"), "{log}");
}

#[test]
fn no_file_beside_the_log_holds_the_serial() {
    let lab = lab("serial", Kind::Slots);
    lab.run().assert_passed();
    for entry in std::fs::read_dir(&lab.dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_file() {
            let held = String::from_utf8_lossy(&std::fs::read(&path).unwrap()).into_owned();
            assert!(!held.contains(SERIAL), "{} holds it", path.display());
        }
    }
}
