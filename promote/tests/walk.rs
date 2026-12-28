//! The table walked on the stand-in phone: the procedure stopped at the start, the middle and the end of every row of
//! every plan and killed there by Ctrl-C, by a hang-up and by `kill -9`, and the writing rows by the cable too. What
//! the phone then holds is held against the row's cell for that moment, and the cell's way back is taken and must
//! bring the phone back. A row no run reaches fails, and so does a call that changes the phone outside a row.

mod common;

use common::{holds, Kind, Lab, SERIAL};
use lpoco_promote::rows::{Cell, Ends, Plan, Row, Way};
use serde_json::{json, Value};
use std::collections::{BTreeMap, VecDeque};
use std::io::Write as _;
use std::os::unix::process::CommandExt;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::process::{Child, Command, Stdio};
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// A run of the procedure that passes rows: how the phone stands before it, and what goes wrong in it.
struct Scenario {
    name: &'static str,
    kind: Kind,
    phone: fn(&mut Value),
    faults: fn() -> Value,
}

/// Slot a is our own default, running.
fn our_default(phone: &mut Value) {
    phone["at"] = json!("root");
    phone["current"] = json!("a");
    phone["successful"]["a"] = json!(true);
    phone["successful"]["b"] = json!(false);
}

/// Without slots: an earlier default of ours is what the phone runs.
fn earlier_default(phone: &mut Value) {
    phone["at"] = json!("root");
    phone["old_root"] = json!(true);
}

fn as_it_stands(_: &mut Value) {}

fn healthy() -> Value {
    json!({})
}

fn unhealthy() -> Value {
    json!({"unhealthy": true})
}

fn no_battery() -> Value {
    json!({"battery_mv": 3000})
}

fn scenarios() -> Vec<Scenario> {
    let one = |name, kind, phone, faults| Scenario {
        name,
        kind,
        phone,
        faults,
    };
    vec![
        one("slots-default", Kind::Slots, our_default, healthy),
        one("slots-android", Kind::Slots, as_it_stands, unhealthy),
        one("slots-default-back", Kind::Slots, our_default, unhealthy),
        // sent to its bootloader and refused there: started again as it was found
        one(
            "slots-default-battery",
            Kind::Slots,
            our_default,
            no_battery,
        ),
        one("parts", Kind::Partitions, earlier_default, healthy),
        one(
            "parts-unhealthy",
            Kind::Partitions,
            earlier_default,
            unhealthy,
        ),
        one(
            "parts-battery",
            Kind::Partitions,
            earlier_default,
            no_battery,
        ),
        one("root-only", Kind::RootOnly, as_it_stands, healthy),
        one(
            "root-only-unhealthy",
            Kind::RootOnly,
            as_it_stands,
            unhealthy,
        ),
        one(
            "root-only-battery",
            Kind::RootOnly,
            as_it_stands,
            no_battery,
        ),
    ]
}

fn plan_of(kind: Kind) -> Plan {
    match kind {
        Kind::Slots => Plan::Slots,
        Kind::Partitions => Plan::BootAndRoot,
        Kind::RootOnly => Plan::RootOnly,
    }
}

const POINTS: [&str; 3] = ["start", "middle", "end"];

#[derive(Debug, Clone, Copy, PartialEq)]
enum Death {
    CtrlC,
    HangUp,
    Kill,
    Cable,
}

/// The rows that write a partition: the only ones a cable can be lost in the middle of.
const WRITING: [&str; 4] = ["write", "previous-write", "write-boot", "write-root"];
/// The rows that only read: their middle is after their first read.
const READING: [&str; 3] = ["boot-sum-before", "boot-sum-after", "start-written"];
/// The rows these scenarios run only in a way back, beside the `back-` and `previous-` ones.
const WAY_BACK: [&str; 3] = [
    "found-restart",
    "restart-unwritten",
    "unhealthy-to-bootloader",
];

#[derive(Clone)]
struct Job {
    scenario: usize,
    row: String,
    point: usize,
    death: Death,
}

/// The lab of a scenario as a worker holds it: made once, its phone stood again for each run.
fn stand_again(lab: &Lab, scenario: &Scenario, stop: Value) {
    lab.stand_phone();
    lab.set_phone(scenario.phone);
    let mut faults = (scenario.faults)();
    for (key, value) in stop.as_object().into_iter().flatten() {
        faults[key] = value.clone();
    }
    lab.faults(faults);
    lab.prepare();
}

fn start(lab: &Lab) -> Child {
    lab.command()
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .process_group(0)
        .spawn()
        .unwrap()
}

fn log(lab: &Lab) -> String {
    std::fs::read_to_string(lab.dir.join("run.log")).unwrap_or_default()
}

/// The run's end, waited for no longer than a run of the stand-in takes.
fn end(lab: &Lab, run: &mut Child) -> std::process::ExitStatus {
    let until = Instant::now() + Duration::from_secs(120);
    loop {
        if let Some(status) = run.try_wait().unwrap() {
            return status;
        }
        if Instant::now() > until {
            let _ = run.kill();
            panic!("the run did not end:\n{}", log(lab));
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// The pid of the call the stand-in holds, once it does; `None` where the run ended first.
fn held(lab: &Lab, run: &mut Child) -> Option<u32> {
    let until = Instant::now() + Duration::from_secs(90);
    loop {
        if let Ok(pid) = std::fs::read_to_string(lab.stand("holding")) {
            if let Ok(pid) = pid.trim().parse() {
                return Some(pid);
            }
        }
        if run.try_wait().unwrap().is_some() {
            return None;
        }
        assert!(Instant::now() < until, "no call was held:\n{}", log(lab));
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn send(pid: &str, signal: &str) {
    let done = Command::new("kill")
        .args([&format!("-{signal}"), "--", pid])
        .stderr(Stdio::null())
        .status()
        .unwrap();
    assert!(done.success() || signal == "KILL", "kill -{signal} {pid}");
}

fn alive(pid: u32) -> bool {
    std::fs::read_to_string(format!("/proc/{pid}/stat"))
        .is_ok_and(|stat| !stat.rsplit(')').next().unwrap_or("").starts_with(" Z"))
}

fn gone(pid: u32) {
    let until = Instant::now() + Duration::from_secs(60);
    while alive(pid) {
        assert!(Instant::now() < until, "the call {pid} did not end");
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn release(lab: &Lab) {
    std::fs::write(lab.stand("go-on"), "").unwrap();
}

/// The row the run logged last under this id.
fn row_of(lab: &Lab, id: &str) -> Row {
    lab.rows()
        .into_iter()
        .rev()
        .find(|r| r.id() == id)
        .unwrap_or_else(|| panic!("no row {id} in the log:\n{}", log(lab)))
}

/// The phone held against the row's cell for the point the run died at.
fn cell_holds(lab: &Lab, cell: &Cell, snap: &Value) {
    if let Err(why) = holds(cell, snap, lab.kind, &lab.start()) {
        panic!("{why}\n{snap}");
    }
}

/// The phone as the stand-in holds it now, in the shape a cell is held against.
fn now(lab: &Lab) -> Value {
    lab.phone()
}

fn in_a_system(phone: &Value) -> bool {
    ["android", "root", "old"].contains(&phone["at"].as_str().unwrap_or(""))
}

/// Where the run's own way backs ended, against what the row says Ctrl-C and a hang-up end in.
fn ends_as_said(lab: &Lab, ends: Ends) {
    let (phone, start) = (now(lab), lab.start());
    let slots = lab.kind == Kind::Slots;
    let ok = match ends {
        Ends::AsFound => {
            phone["partitions"] == start["partitions"]
                && phone["at"] == start["at"]
                && (!slots || phone["current"] == start["current"])
        }
        Ends::Kept => {
            phone["at"] == "android" && phone["current"] == "b" && phone["successful"]["b"] == true
        }
        Ends::Previous => {
            phone["at"] == "root"
                && phone["current"] == "a"
                && phone["successful"]["a"] == true
                && phone["partitions"]["system_a"] == "previous"
                && phone["partitions"]["boot_a"] == "previous"
        }
        Ends::Bootloader => phone["at"] == "fastboot",
        Ends::Marked => {
            (phone["at"] == "fastboot" || phone["at"] == "root")
                && phone["current"] == "a"
                && phone["successful"]["a"] == true
                && phone["partitions"]["system_a"] == "candidate"
                && phone["partitions"]["boot_a"] == "candidate"
        }
    };
    assert!(
        ok,
        "the row says it ends in {ends:?}; the phone: {phone}\n{}",
        log(lab)
    );
}

/// A command of the way back, as a person at the lab machine gives it.
fn by_hand(lab: &Lab, line: &[&str], stdin: &str) {
    let path = format!(
        "{}:{}",
        lab.dir.join("bin").display(),
        std::env::var("PATH").unwrap()
    );
    let mut command = Command::new(lab.dir.join("bin").join(line[0]));
    command
        .args(&line[1..])
        .current_dir(lab.file(""))
        .env("PATH", path)
        .env("STAND_IN", lab.dir.join("stand"))
        .env("STAND_IN_LOG", "/nonexistent/no-log")
        .env("GOOGLE_WALLEYE_SERIAL", SERIAL)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    let mut child = command.spawn().unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(stdin.as_bytes())
        .unwrap();
    let out = child.wait_with_output().unwrap();
    // a word that restarts a root ends the connection that carried it
    let restart = stdin.starts_with("restart2");
    assert!(
        out.status.success() || restart,
        "{line:?}: {}\n{}",
        String::from_utf8_lossy(&out.stderr),
        now(lab)
    );
}

fn devlab(lab: &Lab, words: &[&str]) {
    let device = lab.file("device.toml").display().to_string();
    let mut line = vec!["devlab", "--device", &device];
    line.extend_from_slice(words);
    by_hand(lab, &line, "");
}

/// The hands bring the phone to its bootloader: the buttons, from wherever it is.
fn hands_to_the_bootloader(lab: &Lab) {
    lab.set_phone(|p| {
        p["at"] = json!("fastboot");
        p["going"] = json!(0);
        p["booting"] = json!(0);
    });
}

fn restart(lab: &Lab) {
    hands_to_the_bootloader(lab);
    devlab(lab, &["fastboot", "reboot", "now"]);
    lab.set_phone(|p| p["booting"] = json!(0));
}

fn kept_again(lab: &Lab) {
    hands_to_the_bootloader(lab);
    devlab(lab, &["fastboot", "set-active", "now", "b"]);
    restart(lab);
    by_hand(
        lab,
        &[
            "adb",
            "-s",
            SERIAL,
            "shell",
            "bootctl",
            "mark-boot-successful",
        ],
        "",
    );
}

/// The cell's way back, taken, and the phone it must bring back.
fn takes_back(lab: &Lab, cell: &Cell) {
    // the way back is given to a phone nothing stands in the way of
    lab.faults(json!({}));
    let _ = std::fs::remove_file(lab.stand("armed"));
    let started = lab.start();
    match cell.back {
        // nothing is done: the phone must be in a system, or starting one, as it is
        Way::Nothing => lab.set_phone(|p| p["booting"] = json!(0)),
        Way::Restart => restart(lab),
        Way::Kept => kept_again(lab),
        Way::KeptThenPrevious => {
            kept_again(lab);
            let previous = lab
                .file("previous/install-steps.toml")
                .display()
                .to_string();
            by_hand(
                lab,
                &["image-install", "run", "now", "--plan", &previous],
                "",
            );
            by_hand(lab, &["adb", "-s", SERIAL, "reboot", "bootloader"], "");
            devlab(lab, &["fastboot", "set-active", "now", "a"]);
            restart(lab);
            let device = lab.file("device.toml").display().to_string();
            by_hand(
                lab,
                &[
                    "devlab",
                    "--device",
                    &device,
                    "phone",
                    "root",
                    "--connection",
                    "root",
                ],
                "qbootctl -m",
            );
        }
        Way::PutBack => {
            // the lab's own procedure writes the dumps of before from the bootloader: stood in for by the bytes
            hands_to_the_bootloader(lab);
            lab.set_phone(|p| p["partitions"] = started["partitions"].clone());
            restart(lab);
        }
        Way::Unknown => panic!("a plan passed through a cell whose way back is not known"),
        // a row's `failure` alone may name a person: no death the walk makes is a failure of a step
        Way::Hands => panic!("a cell's way back is a person's alone"),
    }
    let phone = now(lab);
    assert!(
        in_a_system(&phone),
        "{:?} leaves no system: {phone}",
        cell.back
    );
    let untouched = phone["partitions"] == started["partitions"];
    match cell.back {
        // no way back that writes is named: the phone holds what it held, or a whole default the run had accepted
        Way::Nothing | Way::Restart => assert!(
            untouched || (lab.kind == Kind::Slots && on_a_marked_default(&phone)),
            "{:?} leaves a phone nothing has put back: {phone}",
            cell.back
        ),
        Way::Kept => {
            assert!(untouched, "{phone}");
            assert_eq!(phone["current"], "b", "{phone}");
            assert_eq!(phone["successful"]["b"], true, "{phone}");
        }
        Way::KeptThenPrevious => {
            assert_eq!(phone["current"], "a", "{phone}");
            assert_eq!(phone["successful"]["a"], true, "{phone}");
            assert_eq!(phone["partitions"]["system_a"], "previous", "{phone}");
            assert_eq!(phone["partitions"]["boot_a"], "previous", "{phone}");
        }
        Way::PutBack | Way::Hands | Way::Unknown => {}
    }
}

/// The written slot is the default: current, marked, and each of its partitions whole, of one composition.
fn on_a_marked_default(phone: &Value) -> bool {
    let (system, boot) = (
        &phone["partitions"]["system_a"],
        &phone["partitions"]["boot_a"],
    );
    phone["current"] == "a"
        && phone["successful"]["a"] == true
        && system == boot
        && (*system == "candidate" || *system == "previous")
}

/// One death: the run stopped at the row's point and ended there, the phone held against the cell, then what ends
/// the run by the death's kind, and the way back.
fn die(lab: &Lab, scenario: &Scenario, job: &Job) {
    if job.death == Death::Cable {
        return lose_the_cable(lab, scenario, job);
    }
    let reads = READING.contains(&job.row.as_str());
    let stop = json!({"row": job.row, "point": POINTS[job.point], "reads": reads});
    stand_again(lab, scenario, json!({ "stop": stop }));
    let mut run = start(lab);
    let Some(call) = held(lab, &mut run) else {
        // the end of the run's last change: no call follows it, so the run ends there by itself
        assert_eq!(
            job.point,
            2,
            "the run ended and never came to this point of the row:\n{}",
            log(lab)
        );
        lab.rows_hold();
        let cell = row_of(lab, &job.row).cells[job.point].clone();
        assert_eq!(
            lab.row_ids().last(),
            Some(&job.row),
            "the run ended after the row and never came to its end:\n{}",
            log(lab)
        );
        return takes_back(lab, &cell);
    };
    let snap = lab
        .trace()
        .into_iter()
        .rev()
        .find(|s| s["after"] == "held")
        .expect("the held call left its snapshot");
    let row = row_of(lab, &job.row);
    // a step's end is the first call after its change returned: where the step makes no more, that call is the next
    // step's, and the run's own way back is that step's
    let at_row = snap["moment"].as_str().unwrap_or("").to_string();
    assert!(
        at_row == job.row || job.point == 2,
        "held under another row\n{snap}"
    );
    let dies_in = row_of(lab, &at_row);
    let cell = row.cells[job.point].clone();
    cell_holds(lab, &cell, &snap);
    // the write tool is not cut: neither by a signal to the run nor by the run's death
    let writes = lab
        .calls()
        .last()
        .is_some_and(|c| c.starts_with("image-install run now"));
    if job.death == Death::Kill {
        send(&run.id().to_string(), "KILL");
        end(lab, &mut run);
        if writes {
            assert!(alive(call), "kill -9 of the run ended the write tool");
            assert!(
                cell.wait_for_writer,
                "the row does not say the write runs on"
            );
            release(lab);
            gone(call);
        } else {
            send(&call.to_string(), "KILL");
            gone(call);
        }
        lab.rows_hold();
        takes_back(lab, &cell);
        return;
    }
    let (signal, exit) = match job.death {
        Death::CtrlC => ("INT", 130),
        _ => ("HUP", 129),
    };
    send(&format!("-{}", run.id()), signal);
    std::thread::sleep(Duration::from_millis(200));
    if writes {
        assert!(
            run.try_wait().unwrap().is_none(),
            "the run did not wait for the write:\n{}",
            log(lab)
        );
    }
    // a call the signal did not cut - the write, or a call of a way back under way - is let go
    release(lab);
    let status = end(lab, &mut run);
    // a signal that comes while the way back runs does not change how that run ends
    let way_back = at_row.starts_with("back-")
        || at_row.starts_with("previous-")
        || WAY_BACK.contains(&at_row.as_str());
    if way_back {
        assert!(!status.success(), "{}", log(lab));
    } else {
        assert_eq!(status.code(), Some(exit), "{}", log(lab));
    }
    lab.rows_hold();
    ends_as_said(lab, dies_in.ctrl_c);
}

fn lose_the_cable(lab: &Lab, scenario: &Scenario, job: &Job) {
    stand_again(lab, scenario, json!({"cable_gone_in": job.row}));
    let mut run = start(lab);
    let status = end(lab, &mut run);
    assert!(!status.success(), "{}", log(lab));
    let phone = now(lab);
    assert_eq!(phone["at"], "gone", "the row was never written: {phone}");
    let row = row_of(lab, &job.row);
    let cell = row.cells[1].clone();
    lab.rows_hold();
    // the cable is put back: the phone is where its write left it
    lab.set_phone(|p| {
        p["at"] = json!(if scenario.kind == Kind::Slots {
            "android"
        } else {
            "fastboot"
        });
    });
    cell_holds_what_it_wrote(lab, &job.row);
    takes_back(lab, &cell);
}

/// The partitions after a cut write: the row's own is left in part, and what it does not write is as it was.
fn cell_holds_what_it_wrote(lab: &Lab, row: &str) {
    let (phone, start) = (now(lab), lab.start());
    let (written, untouched): (&[&str], &[&str]) = match row {
        "write" | "previous-write" => (&["system_a", "boot_a"], &["system_b", "boot_b"]),
        "write-boot" => (&["boot"], &["userdata"]),
        "write-root" => (&["userdata"], &[]),
        other => panic!("no write is known of the row {other}"),
    };
    assert!(
        written.iter().any(|p| phone["partitions"][p] == "partial"),
        "a cut write of {row} leaves a part of {written:?}: {phone}"
    );
    for p in untouched {
        assert_eq!(
            phone["partitions"][p], start["partitions"][p],
            "{row} does not write {p}: {phone}"
        );
    }
}

/// The rows a scenario's run passes, undisturbed.
fn passes(lab: &Lab, scenario: &Scenario) -> Vec<String> {
    stand_again(lab, scenario, json!({}));
    let mut run = start(lab);
    end(lab, &mut run);
    lab.rows_hold();
    lab.row_ids()
}

fn jobs_of(scenarios: &[Scenario]) -> Vec<Job> {
    let mut reached: BTreeMap<(usize, String), usize> = BTreeMap::new();
    let plans = [Kind::Slots, Kind::Partitions, Kind::RootOnly];
    for (n, scenario) in scenarios.iter().enumerate() {
        let lab = Lab::new(&format!("walk-{}", scenario.name), scenario.kind);
        let kind = plans.iter().position(|k| *k == scenario.kind).unwrap();
        for row in passes(&lab, scenario) {
            reached.entry((kind, row)).or_insert(n);
        }
    }
    let mut jobs = Vec::new();
    let mut unreached = Vec::new();
    for (kind, shape) in plans.iter().enumerate() {
        for change in plan_of(*shape).changes() {
            let id = change.id();
            let Some(&scenario) = reached.get(&(kind, id.clone())) else {
                unreached.push(format!("{shape:?}: {id}"));
                continue;
            };
            for point in 0..POINTS.len() {
                for death in [Death::CtrlC, Death::HangUp, Death::Kill] {
                    jobs.push(Job {
                        scenario,
                        row: id.clone(),
                        point,
                        death,
                    });
                }
            }
            if WRITING.contains(&id.as_str()) {
                jobs.push(Job {
                    scenario,
                    row: id.clone(),
                    point: 1,
                    death: Death::Cable,
                });
            }
        }
    }
    assert!(unreached.is_empty(), "no run reaches: {unreached:#?}");
    jobs
}

#[test]
fn the_run_dies_at_every_point_of_every_row_and_the_table_holds() {
    let began = Instant::now();
    let scenarios = scenarios();
    let jobs = jobs_of(&scenarios);
    let count = jobs.len();
    let only = std::env::var("PROMOTE_WALK").unwrap_or_default();
    let jobs: VecDeque<Job> = jobs
        .into_iter()
        .filter(|j| format!("{}/{}", scenarios[j.scenario].name, j.row).contains(&only))
        .collect();
    assert!(!jobs.is_empty(), "PROMOTE_WALK={only:?} walks no death");
    let jobs = Mutex::new(jobs);
    let failed = Mutex::new(Vec::new());
    let workers = std::thread::available_parallelism().map_or(4, |n| n.get().min(12));
    std::thread::scope(|scope| {
        for worker in 0..workers {
            let (jobs, failed, scenarios) = (&jobs, &failed, &scenarios);
            scope.spawn(move || {
                let mut labs: BTreeMap<usize, Lab> = BTreeMap::new();
                loop {
                    let next = jobs.lock().unwrap().pop_front();
                    let Some(job) = next else {
                        return;
                    };
                    let scenario = &scenarios[job.scenario];
                    let lab = labs.entry(job.scenario).or_insert_with(|| {
                        Lab::new(&format!("walk-{worker}-{}", scenario.name), scenario.kind)
                    });
                    let at = format!(
                        "{} {} {} {:?}",
                        scenario.name, job.row, POINTS[job.point], job.death
                    );
                    let began = Instant::now();
                    let done = catch_unwind(AssertUnwindSafe(|| die(lab, scenario, &job)));
                    if began.elapsed() > Duration::from_secs(20) {
                        println!("walk: {at} took {} s", began.elapsed().as_secs());
                    }
                    if let Err(why) = done {
                        let why = why
                            .downcast_ref::<String>()
                            .cloned()
                            .or_else(|| why.downcast_ref::<&str>().map(|s| s.to_string()))
                            .unwrap_or_default();
                        // said at once: a walk cut short by its time limit still shows what failed
                        println!(
                            "WALK {at}: {}",
                            why.lines().take(3).collect::<Vec<_>>().join(" | ")
                        );
                        failed.lock().unwrap().push(at);
                        // a stand-in call left holding is let go before the lab is used again
                        release(lab);
                        std::thread::sleep(Duration::from_millis(200));
                    }
                }
            });
        }
    });
    let failed = failed.into_inner().unwrap();
    println!(
        "walked {count} deaths in {} s with {workers} workers",
        began.elapsed().as_secs()
    );
    assert!(
        failed.is_empty(),
        "{} of {count} deaths do not hold:\n{}",
        failed.len(),
        failed.join("\n")
    );
}
