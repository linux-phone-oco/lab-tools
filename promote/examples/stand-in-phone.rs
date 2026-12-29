//! A stand-in phone and the programs that reach it, for the procedure's tests (it is not a phone; a phone's run is
//! its keeper's). One program, named by how it is called: `devlab` (the bootloader, the written root, the judge),
//! `image-install` (the writes) and `adb` (the kept slot's Android). The phone is a JSON file in $STAND_IN; what
//! goes wrong is faults.json beside it. After every call it writes down what it holds then, under the moment the
//! procedure's log last entered, and what its bootloader would start if it died there.
//!
//! Its bootloaders are a model, and only that: with slots, walleye's as docs research fastboot-boot-slot-state and
//! run 39 say it (a marked slot is started for good; an unmarked one spends a try first; a slot out of tries or with
//! an image it refuses is given up for the other); without, surya's as surya-lab procedures/first-write.md says it.
//!
//! A test can stop it inside any step of the table (`stop` of faults.json: the step's id, and `start`, `middle` or
//! `end`): the call then waits, having written what the phone holds, for the test to end the run or let it on.
//! `start` is before anything of the step reaches the phone, `middle` after its change took effect (a write: partly)
//! and before the call returns, `end` at the first call after the change's returned. `cable_gone_in` names a step
//! whose write loses the phone in the middle.

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::io::Read;
use std::path::PathBuf;

/// What a partition holds: `before`, `partial` (nothing that reads as an image), `candidate`, `refused` (an image
/// the bootloader will not start), `android`.
type Partitions = BTreeMap<String, String>;

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Phone {
    /// `android`, `fastboot`, `root` (the written root answers), `old` (what the phone started before), `dead`
    at: String,
    slots: bool,
    current: String,
    tries: BTreeMap<String, u32>,
    successful: BTreeMap<String, bool>,
    unbootable: BTreeMap<String, bool>,
    partitions: Partitions,
    /// without slots: what userdata held before is an earlier default of ours, which a boot image of ours enters
    #[serde(default)]
    old_root: bool,
    /// how often the kept system was asked to mark its slot
    #[serde(default)]
    mark_asks: u64,
    /// the asks still to come before a phone told to go to its bootloader is there (`bootloader_after_asks`)
    #[serde(default)]
    going: u64,
    /// the asks still to come before a system just started answers (`kept_boot_asks`, `root_boot_asks`)
    #[serde(default)]
    booting: u64,
}

/// The line this call sent to the written root, where it is one.
static SCRIPT: std::sync::OnceLock<String> = std::sync::OnceLock::new();

fn home() -> PathBuf {
    PathBuf::from(std::env::var("STAND_IN").expect("$STAND_IN names the stand-in's folder"))
}

fn read_json(name: &str) -> Value {
    std::fs::read_to_string(home().join(name))
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or(Value::Null)
}

fn fault(name: &str) -> bool {
    !read_json("faults.json")[name].is_null() && read_json("faults.json")[name] != json!(false)
}

fn append(name: &str, line: &str) {
    use std::io::Write;
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(home().join(name))
        .expect("the stand-in's folder is written");
    writeln!(file, "{line}").expect("the stand-in's folder is written");
}

impl Phone {
    fn load() -> Phone {
        serde_json::from_value(read_json("phone.json")).expect("phone.json is a phone")
    }

    /// Written whole beside itself and renamed in: a test reads the phone while a run changes it, and must never
    /// read a file cut short.
    fn save(&self) {
        let new = home().join(format!("phone.json.{}", std::process::id()));
        std::fs::write(&new, serde_json::to_string_pretty(self).unwrap())
            .and_then(|()| std::fs::rename(&new, home().join("phone.json")))
            .expect("the stand-in's folder is written");
    }

    fn holds(&self, partition: &str) -> &str {
        self.partitions.get(partition).map_or("", String::as_str)
    }

    /// Told to go to its bootloader: there at once, or after the asks `bootloader_after_asks` names.
    fn go_to_the_bootloader(&mut self) {
        self.going = read_json("faults.json")["bootloader_after_asks"]
            .as_u64()
            .unwrap_or(0);
        self.at = if self.going == 0 { "fastboot" } else { "going" }.into();
    }

    /// The bootloader starts what it has: where the phone then is.
    fn start(&mut self) -> String {
        if !self.slots {
            return match (self.holds("boot"), self.holds("userdata")) {
                ("partial", _) => "fastboot",
                ("candidate", "candidate") => "root",
                // the written boot image enters an earlier default's root where one stands, else gives up by its word
                ("candidate", "before") if self.old_root => "root",
                ("candidate", _) => "fastboot",
                (_, "before") if self.old_root => "root",
                (_, "before") => "old",
                _ => "dead",
            }
            .into();
        }
        for _ in 0..3 {
            let slot = self.current.clone();
            let other = if slot == "a" { "b" } else { "a" }.to_string();
            if self.unbootable[&slot] {
                if self.unbootable[&other] {
                    return "fastboot".into();
                }
                self.current = other;
                continue;
            }
            let boot = self.holds(&format!("boot_{slot}")).to_string();
            if boot == "refused" || boot == "partial" {
                self.unbootable.insert(slot, true);
                self.current = other;
                continue;
            }
            if !self.successful[&slot] {
                if self.tries[&slot] == 0 {
                    self.unbootable.insert(slot, true);
                    self.current = other;
                    continue;
                }
                let spent = self.tries[&slot] - 1;
                self.tries.insert(slot.clone(), spent);
            }
            return match (boot.as_str(), self.holds(&format!("system_{slot}"))) {
                ("android", _) => "android",
                // the root its boot image was written with: the candidate's, or the earlier default's
                ("candidate", "candidate") | ("before", "before") | ("previous", "previous") => {
                    "root"
                }
                // our boot image with no root of its own: it gives up to the bootloader by the word
                _ => "fastboot",
            }
            .into();
        }
        "fastboot".into()
    }

    /// What it would start, restart after restart, if it died now and nobody came.
    fn if_it_died(&self) -> Value {
        let mut phone = self.clone();
        if !self.slots {
            return json!({ "starts": phone.start() });
        }
        let mut starts = Vec::new();
        for _ in 0..12 {
            phone.start();
            // both given up: the bootloader starts nothing and stays
            let none = phone.unbootable["a"] && phone.unbootable["b"];
            starts.push(if none {
                "-".to_string()
            } else {
                phone.current.clone()
            });
        }
        json!({ "slots": starts })
    }
}

/// The moment the procedure's log last entered.
fn moment() -> Option<String> {
    let log = std::env::var("STAND_IN_LOG").unwrap_or_default();
    std::fs::read_to_string(log)
        .unwrap_or_default()
        .lines()
        .rev()
        .find_map(|l| {
            let mut words = l.splitn(3, ' ');
            let (_, what, rest) = (words.next()?, words.next()?, words.next()?);
            (what == "row").then(|| rest.split(':').next().unwrap_or("").to_string())
        })
}

/// Tell the test `said` and wait until it answers by the file `answer`; a test that does not is not waited for long.
fn meet(said: &str, answer: &str) {
    append(said, &std::process::id().to_string());
    let until = std::time::Instant::now() + std::time::Duration::from_secs(60);
    while !home().join(answer).exists() && std::time::Instant::now() < until {
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
}

/// Whether the test asks to stop at this point of the step the run is in.
fn stops(point: &str) -> bool {
    let stop = read_json("faults.json")["stop"].clone();
    stop["point"] == point
        && stop["row"]
            .as_str()
            .is_some_and(|r| moment().as_deref() == Some(r))
}

/// Wait here for the test, once: the phone and what it holds written first, so that a call ended here has had its
/// effect.
fn stop_here(phone: &Phone) {
    if home().join("holding").exists() {
        return;
    }
    phone.save();
    snapshot(phone, "held");
    meet("holding", "go-on");
}

/// Before a call does anything: the start of a step, or the first call after a step's change.
fn stop_before(phone: &Phone) {
    if stops("start") || home().join("armed").exists() {
        stop_here(phone);
    }
}

/// After a call changed the phone, or started it: the middle of the step; its end is the next call.
fn changed(phone: &Phone) {
    if stops("middle") {
        stop_here(phone);
    }
    if stops("end") {
        append("armed", "");
    }
}

/// The terminal of the run goes away at the first call of the moment `lose_output_at` names, of those that hold its
/// `call` where it names one: the test closes the run's output while this call waits.
fn lose_output(called: &str) {
    let at = read_json("faults.json")["lose_output_at"].clone();
    let here = at["moment"]
        .as_str()
        .is_some_and(|m| moment().as_deref() == Some(m))
        && at["call"].as_str().is_none_or(|c| called.contains(c));
    if here && !home().join("lose-output").exists() {
        meet("lose-output", "output-lost");
    }
}

/// The first call that `hold_at` names - by its `call`, and by `moment` or where the phone is (`at`) where given -
/// waits, before it does anything, for the test: which sends the run a signal there, or lets it wait.
fn hold(phone: &Phone, called: &str) {
    let hold = read_json("faults.json")["hold_at"].clone();
    let here = hold["call"].as_str().is_some_and(|c| called.contains(c))
        && hold["moment"]
            .as_str()
            .is_none_or(|m| moment().as_deref() == Some(m))
        && hold["at"].as_str().is_none_or(|at| phone.at == at);
    if here && !home().join("holding").exists() {
        meet("holding", "go-on");
    }
}

/// A write that lasts until the test says go, where `write_waits` asks: what comes to the writer meanwhile ends it
/// as it ends image-install, which handles no signal.
fn a_write_lasts() {
    if fault("write_waits") {
        meet("writing", "go");
    }
}

/// A step that only reads stops as if its first call were its change.
fn reads_only() -> bool {
    read_json("faults.json")["stop"]["reads"] == json!(true)
}

/// The write of this run has begun or ended: something of the candidate is on the phone.
fn written(phone: &Phone) -> bool {
    phone.partitions.values().any(|v| v == "partial") || phone.holds("system_a") == "candidate"
}

/// What the phone holds now, under the moment the procedure's log last entered.
fn snapshot(phone: &Phone, after: &str) {
    let moment = moment();
    append(
        "trace.jsonl",
        &json!({
            "after": after,
            "moment": moment,
            "at": phone.at,
            "partitions": phone.partitions,
            "current": phone.current,
            "marked": phone.successful.get(&phone.current),
            "successful": phone.successful,
            "given_up": phone.unbootable.iter().filter(|(_, is)| **is).map(|(s, _)| s).collect::<Vec<_>>(),
            "if_it_died": phone.if_it_died(),
        })
        .to_string(),
    );
}

fn main() {
    let mut argv: Vec<String> = std::env::args().collect();
    let name = PathBuf::from(argv.remove(0))
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    append("calls", &format!("{name} {}", argv.join(" ")));
    lose_output(&format!("{name} {}", argv.join(" ")));
    let mut phone = Phone::load();
    hold(&phone, &format!("{name} {}", argv.join(" ")));
    // the judge's answers and the tool's version are of this machine: no call of the phone
    let of_the_phone = !argv
        .iter()
        .any(|a| a == "judge" || a == "--version" || a == "--dry-run");
    if of_the_phone {
        stop_before(&phone);
    }
    let code = match name.as_str() {
        "devlab" => devlab(&mut phone, &argv),
        "image-install" => image_install(&mut phone, &argv),
        "adb" => adb(&mut phone, &argv),
        other => {
            eprintln!("the stand-in is not called {other}");
            2
        }
    };
    phone.save();
    // what was sent to the written root says more than how the call was made
    let after = match SCRIPT.get() {
        Some(script) => format!("root: {script}"),
        None => format!("{name} {}", argv.join(" ")),
    };
    snapshot(&phone, &after);
    if of_the_phone && reads_only() {
        changed(&phone);
    }
    std::process::exit(code);
}

fn fastboot_only(phone: &Phone) -> bool {
    if phone.at != "fastboot" {
        eprintln!("the phone is not in fastboot now");
    }
    phone.at == "fastboot"
}

fn devlab(phone: &mut Phone, argv: &[String]) -> i32 {
    let mut words: Vec<&str> = argv.iter().map(String::as_str).collect();
    // --device FILE before the command
    words.drain(..2);
    match words.as_slice() {
        ["judge", "accepted", name] => match read_json("judge.json")[*name].clone() {
            Value::Null => {
                eprintln!("{name} is not accepted: it has no judgement");
                1
            }
            accepted => {
                println!("{accepted}");
                0
            }
        },
        ["judge", "compare", before, after, rest @ ..] => compare(before, after, rest),
        ["fastboot", "state"] => {
            if phone.at == "going" {
                phone.going = phone.going.saturating_sub(1);
                if phone.going == 0 {
                    phone.at = "fastboot".into();
                }
            }
            let is = if phone.at == "fastboot" {
                "is"
            } else {
                "is not"
            };
            println!(
                "stand-in: SERIAL0001 {is} in fastboot{}",
                if phone.at == "fastboot" { "" } else { " now" }
            );
            0
        }
        ["fastboot", "getvar", name] => {
            if !fastboot_only(phone) {
                return 1;
            }
            let (flag, slot) = name.split_once(':').unwrap_or((name, ""));
            let yes =
                |held: &BTreeMap<String, bool>| if held[slot] { "yes" } else { "no" }.to_string();
            let value = match flag {
                "product" => read_json("faults.json")["product"]
                    .as_str()
                    .unwrap_or("standin")
                    .to_string(),
                // `battery_mv_once_written`: what it says once a write was sent, as a battery that sags
                "battery-voltage" => {
                    let faults = read_json("faults.json");
                    faults["battery_mv_once_written"]
                        .as_u64()
                        .filter(|_| home().join("wrote").is_file())
                        .or_else(|| faults["battery_mv"].as_u64())
                        .unwrap_or(4100)
                        .to_string()
                }
                "current-slot" => phone.current.clone(),
                "slot-retry-count" => phone.tries[slot].to_string(),
                "slot-successful" => yes(&phone.successful),
                "slot-unbootable" => yes(&phone.unbootable),
                other => {
                    eprintln!("the stand-in knows no variable {other}");
                    return 1;
                }
            };
            println!("{value}");
            0
        }
        ["fastboot", "set-active", "now", slot] => {
            if !fastboot_only(phone) {
                return 1;
            }
            // as devlab refuses it where the manifest does not allow it
            if !std::fs::read_to_string(&argv[1])
                .is_ok_and(|device| device.contains("slot_switch = true"))
            {
                eprintln!("device.toml does not say [fastboot] slot_switch = true");
                return 1;
            }
            let tries = read_json("faults.json")["tries"].as_u64().unwrap_or(1) as u32;
            phone.current = slot.to_string();
            phone.tries.insert(slot.to_string(), tries);
            // a bootloader that keeps the mark over set_active would start that slot for good
            if !fault("set_active_keeps_the_mark") {
                phone.successful.insert(slot.to_string(), false);
            }
            phone.unbootable.insert(slot.to_string(), false);
            println!("after: current-slot={slot}");
            changed(phone);
            0
        }
        ["fastboot", "reboot", "now"] => {
            if !fastboot_only(phone) {
                return 1;
            }
            // the word to restart the slot just marked does not reach the bootloader
            if fault("marked_reboot_refused")
                && phone.successful.get(&phone.current) == Some(&true)
                && phone.holds(&format!("system_{}", phone.current)) == "candidate"
            {
                eprintln!("fastboot: usb write failed");
                return 1;
            }
            phone.at = phone.start();
            let asks = match phone.at.as_str() {
                "android" => "kept_boot_asks",
                _ => "root_boot_asks",
            };
            phone.booting = read_json("faults.json")[asks].as_u64().unwrap_or(0);
            // the kept system, its slot marked, does not come up: always, or once something was written
            let lost = &read_json("faults.json")["kept_does_not_come_back"];
            let marked_kept = phone.current == "b" && phone.successful.get("b") == Some(&true);
            // the candidate's root, its slot just marked, does not come up: it hangs, or comes back to the bootloader
            let marked_new = phone.successful.get(&phone.current) == Some(&true)
                && phone.holds(&format!("system_{}", phone.current)) == "candidate";
            match read_json("faults.json")["marked_default"].as_str() {
                Some("hangs") if marked_new => phone.at = "dead".into(),
                Some("drops_back") if marked_new => phone.at = "fastboot".into(),
                _ => {}
            }
            // or it starts, fails and leaves the phone in its bootloader again
            if marked_kept && *lost == json!("drops_back") {
                phone.at = "fastboot".into();
            }
            if marked_kept
                && (*lost == json!(true) || (*lost == json!("after_write") && written(phone)))
            {
                phone.at = "dead".into();
            }
            println!("SERIAL0001 reboots");
            changed(phone);
            0
        }
        ["fastboot", "boot", "now", _] => {
            if !fastboot_only(phone) {
                return 1;
            }
            if fault("memory_start_stays") {
                println!("still in fastboot after a minute: it did not start");
                return 0;
            }
            // the written image from memory: it enters a root of ours where one stands, else comes back by the word
            let ours = phone.holds("userdata") == "candidate"
                || (phone.holds("userdata") == "before" && phone.old_root);
            phone.at = if ours { "root" } else { "fastboot" }.into();
            println!("left fastboot after 1 s");
            changed(phone);
            0
        }
        // the written root is reached by its own connection, never the default one
        ["phone", "root", "--connection", "root"] => root_shell(phone),
        other => {
            eprintln!("the stand-in devlab has no {other:?}");
            2
        }
    }
}

/// The written root over its connection: the lines the procedure sends it.
fn root_shell(phone: &mut Phone) -> i32 {
    let mut script = String::new();
    std::io::stdin().read_to_string(&mut script).unwrap();
    if phone.at != "root" || fault("root_does_not_answer") {
        eprintln!("ssh: connect to host: no route");
        return 255;
    }
    // a root still starting answers nothing; each ask of it is one nearer
    if phone.booting > 0 {
        phone.booting -= 1;
        eprintln!("ssh: connect to host: not yet");
        return 255;
    }
    let script = script.trim();
    append("scripts", script);
    let _ = SCRIPT.set(script.to_string());
    if script.contains("/dev/disk/by-partlabel") {
        return read_partitions(script);
    }
    if let Some(program) = script.strip_prefix("command -v ") {
        return i32::from(read_json("faults.json")["no_program"] == json!(program));
    }
    match script {
        "true" => 0,
        "lpoco-health verdict; echo \"verdict=$?\"" => {
            // the candidate's root is the unhealthy one: a previous composition written back is not
            let root = if phone.slots {
                format!("system_{}", phone.current)
            } else {
                "userdata".to_string()
            };
            let unhealthy = fault("unhealthy") && phone.holds(&root) == "candidate";
            println!("verdict={}", if unhealthy { 3 } else { 0 });
            0
        }
        "cat /proc/sys/kernel/random/boot_id" => {
            println!("boot-from-storage");
            0
        }
        "cat /var/lib/lpoco-health/latest.jsonl" => {
            let skipped = read_json("faults.json")["skipped_check"].clone();
            let boot = read_json("faults.json")["report_of_boot"]
                .as_str()
                .unwrap_or("boot-from-storage")
                .to_string();
            for check in ["boot-warnings", "composed-base", "root-fills-its-partition"] {
                let outcome = if skipped == json!(check) {
                    "skip"
                } else {
                    "pass"
                };
                println!(
                    "{}",
                    json!({"boot": boot, "component": "kernel", "test": check, "outcome": outcome,
                        // what a check counted stands only in its words
                        "detail": if read_json("faults.json")["fewer"] == json!(check) { "counted 1" } else { "counted 3" }})
                );
            }
            0
        }
        "restart2 --command bootloader" => {
            phone.go_to_the_bootloader();
            changed(phone);
            255
        }
        "qbootctl -m" => {
            // the candidate's mark is the one that does not take
            if !(fault("mark_does_not_take") && phone.holds("system_a") == "candidate") {
                let current = phone.current.clone();
                phone.successful.insert(current, true);
            }
            changed(phone);
            0
        }
        other => {
            eprintln!("the stand-in root has no {other:?}");
            127
        }
    }
}

/// A declared check's script, run by a shell on the files that stand for the partitions ($STAND_IN/parts).
fn read_partitions(script: &str) -> i32 {
    let parts = home().join("parts").display().to_string();
    let script = script
        .replace("/dev/disk/by-partlabel", &parts)
        .replace("/dev/block/by-name", "/nonexistent/by-name");
    std::process::Command::new("sh")
        .args(["-c", &script])
        .status()
        .ok()
        .and_then(|s| s.code())
        .unwrap_or(126)
}

/// The judge's compare, in its declared shape: what passed before and does not now, or says otherwise where asked
/// to say the same.
fn compare(before: &str, after: &str, rest: &[&str]) -> i32 {
    let checks = |file: &str| -> Vec<[String; 3]> {
        std::fs::read_to_string(file)
            .unwrap()
            .lines()
            .map(|l| {
                let v: Value = serde_json::from_str(l).unwrap();
                ["test", "outcome", "detail"].map(|k| v[k].as_str().unwrap_or("").to_string())
            })
            .collect()
    };
    let flag = |name: &str| -> Vec<String> {
        rest.windows(2)
            .find(|w| w[0] == name)
            .map(|w| w[1].split_whitespace().map(str::to_string).collect())
            .unwrap_or_default()
    };
    let (expected, same) = (flag("--expected"), flag("--same"));
    let after = checks(after);
    let mut lists: [Vec<String>; 4] = Default::default();
    let [gone, skipped, differs, meant] = &mut lists;
    for [test, _, detail] in checks(before).iter().filter(|[_, o, _]| o == "pass") {
        let lost = match after.iter().find(|[t, _, _]| t == test) {
            None => Some(&mut *gone),
            Some([_, o, _]) if o != "pass" => Some(&mut *skipped),
            Some([_, _, d]) if d != detail && same.contains(test) => Some(&mut *differs),
            Some(_) => None,
        };
        match lost {
            Some(_) if expected.contains(test) => meant.push(test.clone()),
            Some(list) => list.push(test.clone()),
            None => {}
        }
    }
    let [gone, skipped, differs, meant] = lists;
    let holds = gone.is_empty() && skipped.is_empty() && differs.is_empty();
    println!(
        "{}",
        json!({"gone": gone, "skipped": skipped, "worse": [], "differs": differs, "expected": meant})
    );
    i32::from(!holds)
}

fn adb(phone: &mut Phone, argv: &[String]) -> i32 {
    let words: Vec<&str> = argv.iter().map(String::as_str).collect();
    // a system still starting answers nothing; each ask of it is one nearer
    let starting = phone.at == "android" && phone.booting > 0;
    if starting && words.ends_with(&["get-state"]) {
        phone.booting -= 1;
    }
    let up = phone.at == "android" && !starting;
    // the kept system once its slot lost its mark: it does not come up, or does not go to its bootloader again
    let unmarked = !phone.successful.get("b").copied().unwrap_or(false);
    let gone = fault("kept_system_does_not_come") && unmarked;
    let stays = fault("kept_reboot_refused") && unmarked;
    match words.as_slice() {
        ["-s", _, "get-state"] => {
            // a connection that neither answers nor ends
            if up && fault("probe_hangs") {
                std::thread::sleep(std::time::Duration::from_secs(60));
            }
            i32::from(!up || gone)
        }
        ["-s", _, "reboot", "bootloader"] if up && !stays => {
            phone.go_to_the_bootloader();
            changed(phone);
            0
        }
        ["-s", _, "shell", "bootctl", "mark-boot-successful"] if up => {
            // a system still coming up refuses the first asks
            phone.mark_asks += 1;
            if phone.mark_asks
                <= read_json("faults.json")["mark_refused_times"]
                    .as_u64()
                    .unwrap_or(0)
                || fault("kept_mark_does_not_take")
            {
                eprintln!("bootctl: not ready");
                return 1;
            }
            let current = phone.current.clone();
            phone.successful.insert(current, true);
            changed(phone);
            0
        }
        _ => {
            eprintln!("adb: no device");
            1
        }
    }
}

/// The plan and the declaration it names, read by image-install's library; `writer_reads_no_put_back` is a program
/// from before a plan could say what it does under the floor.
fn read_as_image_install(plan: &str) -> Result<(), String> {
    let text = std::fs::read_to_string(plan).map_err(|e| format!("{plan}: {e}"))?;
    if fault("writer_reads_no_put_back") && text.contains("not_passed") {
        return Err("TOML parse error: unknown field `not_passed`".into());
    }
    let read = image_install::install::read(&text)?;
    image_install::declaration::still_reads(plan, &read.install).map(drop)
}

fn image_install(phone: &mut Phone, argv: &[String]) -> i32 {
    let words: Vec<&str> = argv.iter().map(String::as_str).collect();
    let (plan, partition, dry) = match words.as_slice() {
        ["--version"] => {
            println!("image-install 0.2.0");
            return 0;
        }
        ["run", "now", "--plan", plan] => (*plan, None, false),
        ["run", "now", "--plan", plan, "--dry-run"] => (*plan, None, true),
        ["run", "now", "--plan", plan, "--partition", label] => (*plan, Some(*label), false),
        ["run", "now", "--plan", plan, "--partition", label, "--dry-run"] => {
            (*plan, Some(*label), true)
        }
        other => {
            eprintln!("the stand-in image-install has no {other:?}");
            return 2;
        }
    };
    if dry {
        // as image-install: a dry run refuses what the run would refuse of the plan and its declaration
        let read = match plan.contains("/previous/") {
            true => read_as_image_install(plan),
            false => Ok(()),
        };
        if let Err(why) = read {
            eprintln!("image-install: {why}");
            return 2;
        }
        println!("dry run of {plan} {}", partition.unwrap_or(""));
        // as image-install: its lines name the phone by its serial
        println!("fastboot -s SERIAL0001 getvar product");
        return 0;
    }
    // as image-install: the phone's serial from the variable its plan names, and no other phone's
    if std::env::var("GOOGLE_WALLEYE_SERIAL").as_deref() != Ok("SERIAL0001") {
        eprintln!("run now needs the device's serial in $GOOGLE_WALLEYE_SERIAL");
        return 1;
    }
    // somebody changes the judge's report while the write runs
    if fault("memory_report_changes") {
        let report = home().join("../lab/memory.jsonl");
        let had = std::fs::read_to_string(&report).unwrap_or_default();
        // one of its lines a second time: still a report the judge reads
        let again = had.lines().next().unwrap_or_default();
        let _ = std::fs::write(&report, format!("{had}{again}\n"));
    }
    // somebody rebuilds the plan while the write runs: it is another file for what follows
    if fault("plan_changes") {
        let had = std::fs::read_to_string(plan).unwrap_or_default();
        let _ = std::fs::write(plan, had + "\n");
    }
    println!("writing to SERIAL0001");
    eprintln!("SERIAL0001: sending");
    // something the writer started outlives it, holding its output open
    if fault("write_leaves_a_child") {
        std::process::Command::new("sh")
            .args(["-c", "sleep 60 & echo $! > \"$0\""])
            .arg(home().join("child-pid"))
            .status()
            .expect("sh runs");
    }
    // the pack of the previous composition writes that, the candidate's its own
    let of = if plan.contains("/previous/") {
        "previous"
    } else {
        "candidate"
    };
    let code = match partition {
        None => write_slot(phone, of),
        Some(label) => write_partition(phone, label),
    };
    append("wrote", "");
    if code == 0 {
        changed(phone);
    }
    code
}

/// The cable is gone in the middle of a write where `cable_gone_in` names the step: the phone is not reached again.
fn cable_goes(phone: &mut Phone) -> bool {
    let gone = read_json("faults.json")["cable_gone_in"]
        .as_str()
        .is_some_and(|row| moment().as_deref() == Some(row));
    if gone {
        phone.at = "gone".into();
        eprintln!("image-install: the phone is gone");
    }
    gone
}

/// The write of the slot the phone is not on, from Android: each partition partial, then whole.
fn write_slot(phone: &mut Phone, of: &str) -> i32 {
    if phone.at != "android" {
        eprintln!("the kept system does not answer");
        return 1;
    }
    let other = if phone.current == "a" { "b" } else { "a" };
    let image = if fault("boot_image_refused") && of == "candidate" {
        "refused"
    } else {
        of
    };
    for (partition, holds) in [("system", of), ("boot", image)] {
        let name = format!("{partition}_{other}");
        phone.partitions.insert(name.clone(), "partial".into());
        phone.save();
        snapshot(phone, "a write begun");
        a_write_lasts();
        if stops("middle") {
            stop_here(phone);
        }
        if cable_goes(phone) {
            return 1;
        }
        if read_json("faults.json")["write_dies_in"] == json!(partition) && of == "candidate" {
            eprintln!("image-install: the write of {name} failed");
            return 1;
        }
        phone.partitions.insert(name.clone(), holds.into());
        if partition == "boot" {
            // the bytes a root reads of it
            let pack = if of == "previous" { "previous" } else { "set" };
            std::fs::create_dir_all(home().join("parts"))
                .expect("the stand-in's folder is written");
            std::fs::copy(format!("{pack}/boot.img"), home().join("parts").join(&name))
                .expect("the pack's boot image");
        }
        snapshot(phone, "a write ended");
    }
    0
}

/// One partition by its name, from the bootloader: the writer, the first block cleared, the rest, the first block;
/// then the writer's lease lapses and the bootloader starts what stands.
fn write_partition(phone: &mut Phone, label: &str) -> i32 {
    if !fastboot_only(phone) {
        return 1;
    }
    // a write of the root alone keeps a boot image of ours
    if label == "userdata" && phone.holds("boot") != "candidate" {
        eprintln!("the partition named boot does not hold the plan's image (write it first)");
        return 1;
    }
    phone.partitions.insert(label.into(), "partial".into());
    phone.save();
    snapshot(phone, "a write begun");
    a_write_lasts();
    if stops("middle") {
        stop_here(phone);
    }
    if cable_goes(phone) {
        return 1;
    }
    // something else writes the kept boot partition while the root is written
    if label == "userdata" && fault("boot_changes") {
        let boot = home().join("parts/boot");
        let mut held = std::fs::read(&boot).expect("the kept boot partition");
        held[0] ^= 1;
        std::fs::write(boot, held).expect("the stand-in's folder is written");
    }
    if read_json("faults.json")["write_dies_in"] == json!(label) {
        eprintln!("image-install: writing {label} failed: it holds no image or part of one");
        return 1;
    }
    phone.partitions.insert(label.into(), "candidate".into());
    snapshot(phone, "a write ended");
    phone.at = phone.start();
    0
}
