//! The condition (conditions/10-modem.sh) and the check (checks/base/60-modem.sh) ask ModemManager for one settled
//! answer (lib.sh `modem_answer`): at a start it lists a modem only when its initialisation ends, and a failed state
//! that gives no reason is not an answer yet. Both wait for it, bounded, and judge "no SIM card" by one predicate,
//! so a modem that comes only during the check's own wait is still judged as the condition would have.
//!
//! Where each text and number comes from:
//! - fixtures/walleye-mmcli-m0-sim-missing.cap: `mmcli -m 0` of a walleye with no SIM card, run 42
//!   (modem-boot-20261223-005640/mmcli.txt on the lab disk, the block `---mmcli-m0`), its device id, equipment id
//!   and IMEI turned to zeros; the kept text has mmcli's colour codes without their ESC byte, put back here;
//! - the other states are that capture with its reason taken out or changed (`sim-error` is a
//!   MMModemStateFailedReason of ModemManager's reference manual);
//! - `No modems were found`: the same file's `---mmcli-tries`;
//! - the `-K` keys: `modem.generic.state` and `-failed-reason` from mmcli(1) "Key-value output";
//!   `modem.generic.sim : --` is no primary SIM, as the capture's SIM section lists none;
//! - 10 s: the longest from a modem's failed state to its listing with the reason, google-walleye-lab
//!   research/walleye-bootimage/2026-12-25-debian-4d-go-8-row-run-75/run.txt (10.01 s), whose starts 5 and 8 said
//!   `fail modem-registered ... modem state: failed` with the conditions `no-modem`;
//! - the skip's words: the report of that lab's run 67 (research/walleye-bootimage, debian-4 hour, run.txt).

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;

const SUITE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/suite");
const CAPTURE: &str = include_str!("fixtures/walleye-mmcli-m0-sim-missing.cap");
/// Never reached: a modem that does not come.
const NEVER: u32 = 100_000;

/// What the made-up ModemManager says of its one modem, once it says it whole.
#[derive(Clone, Copy)]
enum Says {
    Failed(&'static str),
    State(&'static str),
}

/// `mmcli -m 0` for it: the capture, its Status section as `says` has it. `reason` none: the line is not there.
fn human(state: &str, reason: Option<&str>) -> String {
    CAPTURE
        .lines()
        .filter_map(|l| {
            if l.contains("failed reason:") {
                return reason.map(|r| l.replace("sim-missing", r));
            }
            if l.contains("state: [31m") {
                return Some(l.replace("failed", state));
            }
            Some(l.to_string())
        })
        .map(|l| l.replace("[31m", "\u{1b}[31m").replace("[0m", "\u{1b}[0m") + "\n")
        .collect()
}

fn keyvalue(state: &str, reason: &str, sim: &str) -> String {
    format!(
        "modem.generic.state                             : {state}\n\
         modem.generic.state-failed-reason               : {reason}\n\
         modem.generic.sim                               : {sim}\n"
    )
}

/// A made-up phone whose time passes only while a script waits: `sleep` counts, and what ModemManager says goes
/// by that count - no modem before `listed_at` seconds, a failed state with no reason before `whole_at`.
struct Phone(PathBuf);

impl Phone {
    fn new(
        name: &str,
        listed_at: u32,
        whole_at: u32,
        says: Says,
        bare_line: Option<&str>,
    ) -> Phone {
        let root = std::env::temp_dir().join(format!("modem-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("etc/lpoco-health")).unwrap();
        fs::create_dir_all(root.join("bin")).unwrap();
        fs::write(
            root.join("etc/lpoco-health/health.env"),
            "DEVICE='made-up'\n",
        )
        .unwrap();
        let (state, reason, sim) = match says {
            Says::Failed("sim-missing") => ("failed", Some("sim-missing"), "--"),
            Says::Failed(r) => ("failed", Some(r), "/org/freedesktop/ModemManager1/SIM/0"),
            Says::State(s) => (s, None, "/org/freedesktop/ModemManager1/SIM/0"),
        };
        for (file, text) in [
            ("whole", human(state, reason)),
            ("whole.kv", keyvalue(state, reason.unwrap_or("--"), sim)),
            ("bare", human("failed", bare_line)),
            (
                "bare.kv",
                keyvalue("failed", bare_line.unwrap_or("--"), "--"),
            ),
        ] {
            fs::write(root.join(file), text).unwrap();
        }
        let d = root.display().to_string();
        let mmcli = format!(
            r#"now=0; for s in $(cat {d}/slept 2>/dev/null); do now=$((now + s)); done
if [ "$now" -lt {listed_at} ]; then
	[ "$1" = -L ] && echo "No modems were found" && exit 0
	exit 1
fi
said=whole; [ "$now" -ge {whole_at} ] || said=bare
case "$*" in
-L) echo "    /org/freedesktop/ModemManager1/Modem/0 [QUALCOMM INCORPORATED] 0" ;;
*-K) cat {d}/$said.kv ;;
*) cat {d}/$said ;;
esac"#
        );
        for (tool, does) in [
            ("mmcli", mmcli),
            ("sleep", format!("echo \"$1\" >> {d}/slept")),
        ] {
            let p = root.join("bin").join(tool);
            fs::write(&p, format!("#!/bin/sh\n{does}\n")).unwrap();
            fs::set_permissions(&p, fs::Permissions::from_mode(0o755)).unwrap();
        }
        Phone(root)
    }

    fn run(&self, script: &str, conditions: &str) -> String {
        let lib = format!("{SUITE}/lib.sh");
        let text = fs::read_to_string(Path::new(SUITE).join(script))
            .unwrap()
            .replace("/usr/lib/lpoco-health/lib.sh", &lib);
        let o = Command::new("timeout")
            .args(["20", "sh", "-c", &text])
            .env("LPOCO_HEALTH_ROOT", &self.0)
            .env("LPOCO_CONDITIONS", conditions)
            .env(
                "PATH",
                format!(
                    "{}:{}",
                    self.0.join("bin").display(),
                    std::env::var("PATH").unwrap()
                ),
            )
            .output()
            .unwrap();
        String::from_utf8_lossy(&o.stdout).into_owned()
    }

    /// One run as the runner makes it: the condition first, then the check with what the condition found.
    fn health(&self) -> (String, Vec<String>) {
        let condition = self.run("conditions/10-modem.sh", "");
        let check = self.run("checks/base/60-modem.sh", &condition);
        (condition, check.lines().map(str::to_string).collect())
    }

    fn waited(&self) -> u32 {
        fs::read_to_string(self.0.join("slept"))
            .unwrap_or_default()
            .lines()
            .map(|s| s.parse::<u32>().unwrap())
            .sum()
    }
}

impl Drop for Phone {
    fn drop(&mut self) {
        if !std::thread::panicking() {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
}

const SEEN: &str = "pass modem-seen modem-data ModemManager: /Modem/0";
const NO_SIM: &str =
    "skip modem-registered modem-data no SIM card (modem state: failed, sim-missing)";

#[test]
fn no_sim_and_a_modem_listed_only_after_the_run_began_is_skipped_by_both() {
    let phone = Phone::new("late", 10, 10, Says::Failed("sim-missing"), None);
    let (condition, check) = phone.health();
    assert_eq!(check, [SEEN, NO_SIM]);
    assert_eq!(condition, "no-sim no SIM card\n");
    assert_eq!(phone.waited(), 10);
}

#[test]
fn no_sim_on_a_modem_listed_after_the_conditions_wait_is_still_skipped_by_the_check() {
    let phone = Phone::new("later", 40, 40, Says::Failed("sim-missing"), None);
    let (condition, check) = phone.health();
    assert_eq!(condition, "no-modem no modem seen by ModemManager\n");
    assert_eq!(check, [SEEN, NO_SIM]);
}

#[test]
fn no_sim_whose_reason_comes_within_the_bound_is_skipped_by_both() {
    for (name, bare) in [("reason-late", None), ("reason-none", Some("none"))] {
        let phone = Phone::new(name, 0, 10, Says::Failed("sim-missing"), bare);
        let (condition, check) = phone.health();
        assert_eq!(check, [SEEN, NO_SIM], "{name}");
        assert_eq!(condition, "no-sim no SIM card\n", "{name}");
        assert_eq!(phone.waited(), 10, "{name}");
    }
}

#[test]
fn a_modem_failed_with_no_reason_to_the_end_fails_and_says_how_long_it_waited() {
    for (name, bare) in [("bare", None), ("bare-none", Some("none"))] {
        let phone = Phone::new(name, 0, NEVER, Says::Failed("sim-missing"), bare);
        let (condition, check) = phone.health();
        assert_eq!(
            check,
            [
                SEEN,
                "fail modem-registered modem-data modem state: failed, no reason after waiting 30 s"
            ],
            "{name}"
        );
        assert_eq!(condition, "", "{name}");
        // the condition's wait and the check's own, each 30 s and no more
        assert_eq!(phone.waited(), 60, "{name}");
    }
}

#[test]
fn a_real_failure_with_a_sim_stays_red_and_nothing_is_waited_for() {
    for (name, says, state) in [
        ("sim-error", Says::Failed("sim-error"), "failed"),
        ("searching", Says::State("searching"), "searching"),
    ] {
        let phone = Phone::new(name, 0, 0, says, None);
        let (condition, check) = phone.health();
        assert_eq!(condition, "", "{name}");
        assert_eq!(
            check,
            [
                SEEN,
                &format!("fail modem-registered modem-data modem state: {state}")
            ],
            "{name}"
        );
        assert_eq!(phone.waited(), 0, "{name}");
    }
}

#[test]
fn a_registered_modem_passes_with_no_wait() {
    let phone = Phone::new("registered", 0, 0, Says::State("registered"), None);
    let (condition, check) = phone.health();
    assert_eq!(condition, "");
    assert_eq!(
        check,
        [
            SEEN,
            "pass modem-registered modem-data modem state: registered"
        ]
    );
    assert_eq!(phone.waited(), 0);
}

#[test]
fn a_modem_that_never_comes_is_no_modem_and_a_failed_modem_seen() {
    let phone = Phone::new("none", NEVER, NEVER, Says::State("registered"), None);
    let (condition, check) = phone.health();
    assert_eq!(condition, "no-modem no modem seen by ModemManager\n");
    assert_eq!(
        check,
        ["fail modem-seen modem-data ModemManager: no modem after 30 s"]
    );
}
