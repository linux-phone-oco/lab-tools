//! `lpoco-health day` (docs item a-phones-day-by-itself; part health/day): does a phone hold a day by itself. Run
//! on made-up phones under LPOCO_HEALTH_ROOT: a mark is made, samples are taken as the files stand, and the six
//! lines are read back.
//!
//! Where each value comes from (a check names its source):
//! - surya's uptimes, MemAvailable, thermal zones and battery words: three notes of a real root, surya-lab
//!   procedures/steps/tests/fixtures/held-hour.cap at ae830ce (fixtures/day/surya-held-hour.cap); the line of
//!   /proc/stat: its proc-stat.cap at ae830ce;
//! - walleye's battery and boot_id: google-walleye-lab research/walleye-bootimage/2026-12-28-debian-8-run-84/
//!   3-gauge.txt at 49e65d7d (fixtures/day/walleye-run-84-gauge.txt);
//! - a charger that says offline: walleye's power supplies under Android, google-walleye-lab
//!   tests/fixtures/phone-text/power-supply-facts-android-b-2026-11-25.cap (fixtures/day/walleye-android-power-supplies.cap);
//!   no root of ours has shown one;
//! - NOT captured, written from the kernel's own ABI and said so where they are used: an IIO temperature channel
//!   (Documentation/ABI/testing/sysfs-bus-iio; the names drivers/iio/adc/qcom-spmi-rradc.c gives at
//!   int/walleye/proven/v7.3/7), a supply's `online` and `scope` (sysfs-class-power);
//! - a value changed from its capture is changed in the test that does it;
//! - the health.env lines: what lpoco-manifest writes (manifest/tests/day_numbers.rs).

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

const RUNNER: &str = env!("CARGO_BIN_EXE_lpoco-health");
const HELD: &str = include_str!("fixtures/day/surya-held-hour.cap");
const PROC_STAT: &str = include_str!("fixtures/day/surya-proc-stat.cap");
const GAUGE: &str = include_str!("fixtures/day/walleye-run-84-gauge.txt");
const ANDROID_SUPPLIES: &str = include_str!("fixtures/day/walleye-android-power-supplies.cap");
const SERVICE: &str = include_str!("../suite/lpoco-day.service");
const TIMER: &str = include_str!("../suite/lpoco-day.timer");
const PART: &str = include_str!("../../parts/health/day.toml");

const SIX: [&str; 6] = [
    "day-held",
    "day-memory",
    "day-temperature",
    "day-charger-online",
    "day-charge-level",
    "day-way-home",
];

const DECLARED: &str = "DAY_MEMORY_MIN_PERCENT='70'\nDAY_TEMP_MAX_C='cpu0-thermal:75 qcom_qg:45'\n\
     DAY_CAPACITY_FALL_MAX='1'\n";

/// A line of `day check`.
#[derive(Debug)]
struct Line {
    outcome: String,
    component: String,
    detail: String,
}

struct Phone {
    root: PathBuf,
}

impl Phone {
    /// Where the sampler's timer is active, as part health/day leaves a root (systemctl(1), the stand-in).
    fn new(name: &str) -> Phone {
        let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("day-{name}"));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("usr/bin")).unwrap();
        std::os::unix::fs::symlink(
            Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/stand-in-systemctl"),
            root.join("usr/bin/systemctl"),
        )
        .unwrap();
        let phone = Phone { root };
        phone.timer_is("active");
        phone
    }

    fn timer_is(&self, state: &str) {
        self.put("usr/bin/state-lpoco-day.timer", state);
    }

    /// Surya as its root stands at the capture's first note: a charger on the cable (ABI) and the root's own lease.
    fn surya(name: &str) -> Phone {
        let phone = Phone::new(name);
        phone.boot("11111111-2222-3333-4444-555555555555");
        phone.put("proc/stat", PROC_STAT);
        phone.supply("pm6150-charger", &[("type", "USB"), ("online", "1")]);
        phone.put(
            "etc/lpoco-health/up.env",
            "LEASE=/run/surya/lease\nWELL=/bin/true\n",
        );
        phone.declares(DECLARED);
        phone.note(0);
        phone
    }

    /// Walleye as run 84's gauge read found it: its two supplies and no thermal zone.
    fn walleye(name: &str) -> Phone {
        let phone = Phone::new(name);
        let said = |key: &str| {
            GAUGE
                .lines()
                .find_map(|l| l.strip_prefix(key))
                .unwrap_or_else(|| panic!("the capture says no {key}"))
        };
        phone.boot(said("== boot_id "));
        phone.uptime(
            said("== uptime ")
                .split('.')
                .next()
                .unwrap()
                .parse()
                .unwrap(),
        );
        for line in GAUGE.lines() {
            let Some(attr) = line.strip_prefix("/sys/class/power_supply/") else {
                continue;
            };
            let (path, value) = attr.split_once(" = ").unwrap();
            phone.put(
                &format!("sys/class/power_supply/{path}"),
                &format!("{}\n", value.trim_end_matches(';')),
            );
        }
        // NOT captured: the gauge read says no memory and names no charger (proc(5), sysfs-class-power)
        phone.memory(5_000_000);
        phone.supply("pmi8998-charger", &[("type", "USB"), ("online", "1")]);
        phone
    }

    /// Note `n` of surya's capture: the uptime, MemAvailable, the thermal zones and the battery's two words.
    fn note(&self, n: usize) -> u64 {
        let note = HELD.split("@up=").nth(n + 1).expect("the capture's note");
        let mut lines = note.lines();
        let up: u64 = lines.next().unwrap().parse().unwrap();
        self.uptime(up);
        for line in lines {
            if let Some(kb) = line.strip_prefix("@mem=") {
                self.memory(kb.trim_end_matches(" kB").parse().unwrap());
            } else if let Some(zones) = line.strip_prefix("@temp=") {
                for (i, zone) in zones.split_whitespace().enumerate() {
                    let (name, milli) = zone.split_once(':').unwrap();
                    self.put(
                        &format!("sys/class/thermal/thermal_zone{i}/type"),
                        &format!("{name}\n"),
                    );
                    self.put(
                        &format!("sys/class/thermal/thermal_zone{i}/temp"),
                        &format!("{milli}\n"),
                    );
                }
            } else if let Some(words) = line.strip_prefix("@battery=") {
                let word = |key: &str| {
                    words
                        .split_whitespace()
                        .find_map(|w| w.strip_prefix(key))
                        .unwrap()
                };
                self.supply(
                    "qcom_qg",
                    &[
                        ("type", "Battery"),
                        ("capacity", word("POWER_SUPPLY_CAPACITY=")),
                        ("temp", word("POWER_SUPPLY_TEMP=")),
                    ],
                );
            }
        }
        self.put("run/surya/lease", &format!("{}\n", up + 600));
        up
    }

    fn put(&self, path: &str, text: &str) {
        let path = self.root.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    fn gone(&self, path: &str) {
        let path = self.root.join(path);
        if path.is_dir() {
            fs::remove_dir_all(path).unwrap();
        } else {
            fs::remove_file(path).unwrap();
        }
    }

    fn read(&self, path: &str) -> Option<String> {
        fs::read_to_string(self.root.join(path)).ok()
    }

    fn boot(&self, id: &str) {
        self.put("proc/sys/kernel/random/boot_id", &format!("{id}\n"));
    }

    fn uptime(&self, s: u64) {
        self.put("proc/uptime", &format!("{s}.42 7.00\n"));
    }

    /// proc(5)'s line.
    fn memory(&self, kb: u64) {
        self.put(
            "proc/meminfo",
            &format!("MemTotal:        7000000 kB\nMemAvailable:    {kb} kB\n"),
        );
    }

    fn supply(&self, name: &str, attributes: &[(&str, &str)]) {
        for (attribute, value) in attributes {
            self.put(
                &format!("sys/class/power_supply/{name}/{attribute}"),
                &format!("{value}\n"),
            );
        }
    }

    fn declares(&self, day: &str) {
        self.put(
            "etc/lpoco-health/health.env",
            &format!("DEVICE='made-up'\n{day}"),
        );
    }

    fn run(&self, args: &[&str]) -> (i32, String) {
        let out = Command::new(RUNNER)
            .args(args)
            .env("LPOCO_HEALTH_ROOT", &self.root)
            .output()
            .unwrap();
        let said = format!(
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        (out.status.code().unwrap(), said)
    }

    fn day(&self, args: &[&str]) {
        let mut all = vec!["day"];
        all.extend(args);
        let (code, said) = self.run(&all);
        assert_eq!(code, 0, "day {args:?}: {said}");
    }

    /// The six lines, each by its test.
    fn check(&self) -> BTreeMap<String, Line> {
        let (code, said) = self.run(&["day", "check"]);
        assert_eq!(code, 0, "{said}");
        let lines: BTreeMap<String, Line> = said
            .lines()
            .map(|l| {
                let mut w = l.splitn(4, ' ');
                let mut word = || w.next().unwrap_or_default().to_string();
                let (outcome, test, component, detail) = (word(), word(), word(), word());
                let line = Line {
                    outcome,
                    component,
                    detail,
                };
                (test, line)
            })
            .collect();
        let tests: Vec<&str> = lines.keys().map(String::as_str).collect();
        let mut six = SIX.to_vec();
        six.sort_unstable();
        assert_eq!(tests, six, "{said}");
        lines
    }

    fn samples(&self) -> Vec<serde_json::Value> {
        self.read("var/lib/lpoco-health/day/samples.jsonl")
            .unwrap_or_default()
            .lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect()
    }

    /// A day of the capture's three notes (136, 199 and 262 s), asked to be `asked` seconds long.
    fn three_notes(&self, asked: &str) {
        self.note(0);
        self.day(&["start", "--for", asked]);
        self.note(1);
        self.day(&["sample"]);
        self.note(2);
        self.day(&["sample"]);
    }
}

#[track_caller]
fn is(lines: &BTreeMap<String, Line>, test: &str, outcome: &str, says: &str) {
    let line = &lines[test];
    assert_eq!(line.outcome, outcome, "{test}: {line:?}");
    assert!(
        line.detail.contains(says),
        "{test} should say {says:?}: {line:?}"
    );
}

#[test]
fn a_day_that_held_passes_all_six_and_says_the_length_it_was_asked() {
    let phone = Phone::surya("held");
    phone.three_notes("120");
    let lines = phone.check();
    for test in SIX {
        is(&lines, test, "pass", "");
    }
    is(&lines, "day-held", "pass", "asked 120 s");
    is(&lines, "day-charger-online", "pass", "on the cable");
    is(&lines, "day-charge-level", "pass", "on the cable");
    for (test, component) in [
        ("day-held", "kernel"),
        ("day-memory", "kernel"),
        ("day-temperature", "kernel"),
        ("day-charger-online", "battery"),
        ("day-charge-level", "battery"),
        ("day-way-home", "kernel"),
    ] {
        assert_eq!(lines[test].component, component, "{test}");
    }
    // fetched hours later the day reads the same: what came after it is not the day's
    phone.uptime(40_000);
    for test in SIX {
        is(&phone.check(), test, "pass", "");
    }
}

#[test]
fn before_the_asked_length_is_sampled_nothing_passes() {
    let phone = Phone::surya("young");
    phone.three_notes("86400");
    let lines = phone.check();
    for test in SIX {
        is(&lines, test, "skip", "not known yet");
    }
    is(&lines, "day-held", "skip", "asked 86400 s");
}

#[test]
fn a_length_the_lab_declared_needs_no_saying() {
    let phone = Phone::surya("declared-length");
    phone.declares(&format!("DAY_S='600'\n{DECLARED}"));
    phone.day(&["start"]);
    is(&phone.check(), "day-held", "skip", "asked 600 s");

    let phone = Phone::surya("no-length");
    let (code, said) = phone.run(&["day", "start"]);
    assert_eq!(code, 2, "{said}");
    assert!(said.contains("day_s"), "{said}");
    assert!(phone.read("var/lib/lpoco-health/day/mark.json").is_none());
}

#[test]
fn a_phone_with_no_mark_says_the_run_is_not_known() {
    let phone = Phone::surya("no-mark");
    let lines = phone.check();
    for test in SIX {
        is(
            &lines,
            test,
            "skip",
            "no mark: the run's start is not known",
        );
    }
}

#[test]
fn a_restart_inside_the_run_fails_it() {
    let phone = Phone::surya("restart");
    phone.note(0);
    phone.day(&["start", "--for", "86400"]);
    phone.note(1);
    phone.day(&["sample"]);
    phone.boot("99999999-2222-3333-4444-555555555555");
    phone.uptime(30);
    // the timer of the next boot samples nothing into the old run
    phone.day(&["sample"]);
    assert_eq!(phone.samples().len(), 2);
    let lines = phone.check();
    is(&lines, "day-held", "fail", "restarted 63 s into the run");
    for test in &SIX[1..] {
        is(&lines, test, "skip", "not known yet");
    }
}

#[test]
fn a_restart_after_the_day_was_sampled_whole_takes_nothing_from_it() {
    let phone = Phone::surya("restart-after");
    phone.three_notes("120");
    phone.boot("99999999-2222-3333-4444-555555555555");
    phone.uptime(30);
    let lines = phone.check();
    is(&lines, "day-held", "pass", "asked 120 s");
    // an old day's pass is not read as this boot's
    for test in SIX {
        is(&lines, test, "pass", "an earlier boot's day");
    }
}

#[test]
fn a_day_is_not_started_where_nothing_would_sample_it() {
    let phone = Phone::surya("no-timer");
    phone.timer_is("inactive");
    let (code, said) = phone.run(&["day", "start", "--for", "600"]);
    assert_eq!(code, 2, "{said}");
    assert!(said.contains("lpoco-day.timer is inactive"), "{said}");
    assert!(phone.read("var/lib/lpoco-health/day/mark.json").is_none());
}

#[test]
fn a_beat_that_cannot_sample_says_why_at_a_level_the_journal_keeps() {
    let phone = Phone::surya("broken-mark");
    phone.put("var/lib/lpoco-health/day/mark.json", "{\n");
    let (code, said) = phone.run(&["day", "sample"]);
    assert_eq!(code, 2, "{said}");
    // sd-daemon(3): the unit's LogLevelMax=notice drops a line without a level
    assert!(said.starts_with("<3>"), "{said}");
}

#[test]
fn a_line_that_is_no_sample_leaves_the_others_nothing_to_pass_by() {
    let phone = Phone::surya("damaged");
    phone.three_notes("120");
    let path = "var/lib/lpoco-health/day/samples.jsonl";
    let kept = phone.read(path).unwrap();
    let (first, rest) = kept.split_once('\n').unwrap();
    phone.put(path, &format!("{first}\n{{\"cut\n{rest}"));
    let lines = phone.check();
    is(&lines, "day-held", "pass", "1 lines of the samples file");
    for test in &SIX[1..] {
        is(&lines, test, "skip", "not known yet");
    }
}

#[test]
fn a_silence_longer_than_two_beats_and_a_half_fails_it() {
    let phone = Phone::surya("gap");
    phone.note(0);
    phone.day(&["start", "--for", "86400"]);
    phone.note(1);
    phone.day(&["sample"]);
    // nothing since: what the check finds at its own time
    phone.uptime(500);
    is(&phone.check(), "day-held", "fail", "301 s");
    // and between two samples, though the sampler came back
    phone.uptime(400);
    phone.day(&["sample"]);
    is(&phone.check(), "day-held", "fail", "201 s");

    let phone = Phone::surya("no-sample");
    phone.day(&["start", "--for", "600"]);
    phone.gone("var/lib/lpoco-health/day/samples.jsonl");
    phone.uptime(200);
    is(&phone.check(), "day-held", "skip", "not known yet");
    phone.uptime(500);
    is(&phone.check(), "day-held", "fail", "364 s");
}

#[test]
fn memory_below_the_declared_share_of_the_first_fails() {
    let phone = Phone::surya("leak");
    phone.note(0);
    phone.day(&["start", "--for", "86400"]);
    phone.note(1);
    // the captured 4996860 kB, changed to 60 % of the first
    phone.memory(3_000_000);
    phone.day(&["sample"]);
    is(&phone.check(), "day-memory", "fail", "60 %");

    phone.declares("");
    is(&phone.check(), "day-memory", "skip", "not declared");

    let phone = Phone::surya("no-meminfo");
    phone.note(0);
    phone.day(&["start", "--for", "120"]);
    phone.note(1);
    phone.gone("proc/meminfo");
    phone.day(&["sample"]);
    phone.note(2);
    phone.day(&["sample"]);
    is(&phone.check(), "day-memory", "skip", "read in 2 of 3");
}

#[test]
fn a_sensor_over_its_declared_limit_fails_as_soon_as_it_is_read() {
    let phone = Phone::surya("hot");
    // the capture's cpu0 reads 37.2 then 39.1 C
    phone.declares("DAY_TEMP_MAX_C='cpu0-thermal:38'\n");
    phone.note(0);
    phone.day(&["start", "--for", "86400"]);
    is(&phone.check(), "day-temperature", "skip", "not known yet");
    phone.note(1);
    phone.day(&["sample"]);
    is(
        &phone.check(),
        "day-temperature",
        "fail",
        "cpu0-thermal 39.1 C",
    );

    phone.declares("DAY_TEMP_MAX_C='cpu0-thermal:75 no-such-sensor:40'\n");
    is(&phone.check(), "day-temperature", "skip", "no-such-sensor");

    phone.declares("");
    // every zone of the capture: cpu0 is the hottest of the two notes
    is(
        &phone.check(),
        "day-temperature",
        "skip",
        "cpu0-thermal 39.1 C",
    );
}

#[test]
fn a_name_that_is_a_thermal_zone_and_a_supply_is_the_zone() {
    let phone = Phone::surya("same-name");
    phone.declares("DAY_TEMP_MAX_C='qcom_qg:45'\n");
    phone.note(0);
    // the supply's captured 30.8 C, changed to 46.0; the zone of the same name stays at its captured 30.8
    phone.supply("qcom_qg", &[("temp", "460")]);
    phone.day(&["start", "--for", "1"]);
    phone.uptime(138);
    phone.day(&["sample"]);
    is(&phone.check(), "day-temperature", "pass", "qcom_qg 30.8 C");
}

#[test]
fn walleyes_temperatures_are_its_battery_and_its_adcs_channels() {
    let phone = Phone::walleye("adc");
    // NOT a capture (ABI): a channel reads (raw + offset) * scale millidegrees; here 31.0 C
    for (file, text) in [
        ("name", "pmi8998-rradc"),
        ("in_temp1_label", "pmi8998_skin"),
        ("in_temp1_raw", "810"),
        ("in_temp1_offset", "-500"),
        ("in_temp1_scale", "100.000000"),
    ] {
        phone.put(
            &format!("sys/bus/iio/devices/iio:device0/{file}"),
            &format!("{text}\n"),
        );
    }
    phone.declares("DAY_TEMP_MAX_C='pmi8998-rradc/pmi8998_skin:45 qcom-battery:45'\n");
    phone.day(&["start", "--for", "1"]);
    phone.uptime(162);
    phone.day(&["sample"]);
    let lines = phone.check();
    is(
        &lines,
        "day-temperature",
        "pass",
        "pmi8998-rradc/pmi8998_skin 31.0 C",
    );
    // the captured temp = 298
    is(&lines, "day-temperature", "pass", "qcom-battery 29.8 C");

    phone.declares("DAY_TEMP_MAX_C='pmi8998-rradc/pmi8998_skin:30'\n");
    is(&phone.check(), "day-temperature", "fail", "31.0 C");
}

#[test]
fn a_charger_that_goes_offline_fails_and_one_that_says_nothing_is_not_known() {
    let phone = Phone::surya("charger");
    phone.gone("sys/class/power_supply/pm6150-charger");
    // walleye's supplies under Android: dc and pc_port offline, usb online
    for block in ANDROID_SUPPLIES.split("== ").skip(1) {
        let mut lines = block.lines();
        let name = lines.next().unwrap();
        let attributes: Vec<(&str, &str)> = lines.filter_map(|l| l.split_once('=')).collect();
        phone.supply(&format!("android-{name}"), &attributes);
    }
    // the capture's battery stands in the same files under another name; surya's own is the one judged
    for name in ["battery", "bms"] {
        phone.gone(&format!("sys/class/power_supply/android-{name}"));
    }
    phone.three_notes("120");
    is(&phone.check(), "day-charger-online", "pass", "");

    phone.supply("android-usb", &[("online", "0")]);
    phone.uptime(300);
    phone.day(&["start", "--for", "86400"]);
    is(
        &phone.check(),
        "day-charger-online",
        "fail",
        "offline 0 s into the run",
    );

    for name in ["usb", "dc", "pc_port"] {
        phone.gone(&format!("sys/class/power_supply/android-{name}/online"));
    }
    phone.day(&["start", "--for", "86400"]);
    is(&phone.check(), "day-charger-online", "skip", "not known");
}

#[test]
fn a_battery_that_falls_further_than_declared_fails() {
    let phone = Phone::walleye("fall");
    phone.declares("DAY_CAPACITY_FALL_MAX='1'\n");
    phone.day(&["start", "--for", "86400"]);
    phone.uptime(220);
    // the captured capacity is 99
    phone.supply("qcom-battery", &[("capacity", "98")]);
    phone.day(&["sample"]);
    is(&phone.check(), "day-charge-level", "skip", "not known yet");
    phone.uptime(280);
    phone.supply("qcom-battery", &[("capacity", "97")]);
    phone.day(&["sample"]);
    is(
        &phone.check(),
        "day-charge-level",
        "fail",
        "qcom-battery fell 2",
    );

    phone.declares("");
    is(&phone.check(), "day-charge-level", "skip", "not declared");

    let phone = Phone::walleye("no-capacity");
    phone.declares("DAY_CAPACITY_FALL_MAX='1'\n");
    phone.gone("sys/class/power_supply/qcom-battery/capacity");
    phone.day(&["start", "--for", "1"]);
    phone.uptime(162);
    phone.day(&["sample"]);
    is(&phone.check(), "day-charge-level", "skip", "not known");
}

#[test]
fn the_way_home_is_the_lease_of_every_sample() {
    let phone = Phone::surya("lapsed");
    phone.note(0);
    phone.day(&["start", "--for", "86400"]);
    phone.note(1);
    phone.put("run/surya/lease", "150\n");
    phone.day(&["sample"]);
    is(&phone.check(), "day-way-home", "fail", "63 s into the run");

    let phone = Phone::surya("unread");
    phone.note(0);
    phone.gone("run/surya/lease");
    phone.day(&["start", "--for", "86400"]);
    is(&phone.check(), "day-way-home", "fail", "not read");

    let phone = Phone::surya("no-writer");
    phone.gone("etc/lpoco-health/up.env");
    phone.three_notes("120");
    is(&phone.check(), "day-way-home", "skip", "no up.env");
}

#[test]
fn a_declared_limit_that_cannot_be_read_fails_its_check() {
    let phone = Phone::surya("garbled");
    phone.declares("DAY_TEMP_MAX_C='cpu0-thermal'\nDAY_MEMORY_MIN_PERCENT='most'\n");
    phone.three_notes("120");
    let lines = phone.check();
    is(&lines, "day-temperature", "fail", "DAY_TEMP_MAX_C");
    is(&lines, "day-memory", "fail", "DAY_MEMORY_MIN_PERCENT");
    is(&lines, "day-held", "pass", "");
}

#[test]
fn the_sampler_writes_only_inside_a_run_and_a_new_start_forgets_the_old() {
    let phone = Phone::surya("window");
    phone.day(&["sample"]);
    assert!(phone
        .read("var/lib/lpoco-health/day/samples.jsonl")
        .is_none());

    // the start takes its own sample; the day asked is 120 s from 136
    phone.day(&["start", "--for", "120"]);
    assert_eq!(phone.samples().len(), 1);
    for up in [262, 323, 500] {
        phone.uptime(up);
        phone.day(&["sample"]);
    }
    let ups: Vec<u64> = phone
        .samples()
        .iter()
        .map(|s| s["up_s"].as_u64().unwrap())
        .collect();
    assert_eq!(ups, [136, 262, 323]);

    phone.uptime(1000);
    phone.day(&["start", "--for", "60"]);
    assert_eq!(phone.samples().len(), 1);

    phone.day(&["end"]);
    assert!(phone.read("var/lib/lpoco-health/day/mark.json").is_none());
    phone.day(&["sample"]);
    assert_eq!(
        phone.samples().len(),
        1,
        "the samples are kept for the keeper"
    );
    is(&phone.check(), "day-held", "skip", "no mark");
}

#[test]
fn a_sample_says_the_kernels_own_words_and_names_nobody() {
    let phone = Phone::surya("identity");
    // ABI, not a capture: a keyboard paired over Bluetooth reports its own battery under its address, scope Device
    phone.supply(
        "hid-00:00:5e:00:53:07-battery",
        &[
            ("type", "Battery"),
            ("scope", "Device"),
            ("capacity", "5"),
            ("online", "0"),
        ],
    );
    phone.supply(
        "qcom_qg",
        &[
            ("serial_number", "stand-in-serial"),
            ("model_name", "stand-in-model"),
            ("manufacturer", "stand-in-maker"),
        ],
    );
    phone.day(&["start", "--for", "86400"]);
    let kept = phone
        .read("var/lib/lpoco-health/day/samples.jsonl")
        .unwrap();
    for mark in ["00:00:5e", "stand-in", "hid-"] {
        assert!(!kept.contains(mark), "{mark}: {kept}");
    }
    let sample = &phone.samples()[0];
    assert_eq!(sample["boot"], "11111111-2222-3333-4444-555555555555");
    assert_eq!(sample["up_s"], 136);
    assert_eq!(sample["mem_available_kb"], 4_994_736_u64);
    assert_eq!(sample["thermal"]["cpu0-thermal"], "37200");
    assert_eq!(sample["power_supply"]["qcom_qg"]["capacity"], "100");
    assert_eq!(sample["power_supply"]["qcom_qg"]["temp"], "308");
    assert_eq!(sample["lease"]["left_s"], 600);
    assert_eq!(sample["stat_cpu"], PROC_STAT.lines().next().unwrap());
    let schema = sample["$schema"].as_str().unwrap();
    assert!(
        schema.ends_with("/health/schema/day-sample.schema.json"),
        "{schema}"
    );
}

#[test]
fn the_timer_samples_every_minute_and_a_sample_that_hangs_is_ended() {
    for line in [
        "Type=oneshot",
        "ExecStart=/usr/bin/lpoco-health day sample",
        "TimeoutStartSec=25s",
        "LogLevelMax=notice",
    ] {
        assert!(SERVICE.lines().any(|l| l == line), "{line}");
    }
    for line in [
        "OnActiveSec=1s",
        "OnUnitActiveSec=60s",
        "AccuracySec=1s",
        "WantedBy=timers.target",
    ] {
        assert!(TIMER.lines().any(|l| l == line), "{line}");
    }
    // a condition that stops the first start would leave OnUnitActiveSec= with nothing to count from
    assert!(
        !SERVICE.lines().any(|l| l.starts_with("Condition")),
        "{SERVICE}"
    );
}

#[test]
fn the_part_names_the_timers_service_and_the_checks_the_runner_prints() {
    let part = osfact::part::read(PART).unwrap();
    assert_eq!(part.packages, ["lpoco-health"]);
    assert_eq!(part.services, ["lpoco-day"]);
    assert_eq!(part.health, SIX);
}
