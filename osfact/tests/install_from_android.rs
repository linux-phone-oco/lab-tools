// SPDX-License-Identifier: MIT OR Apache-2.0
//! Item osfact-install-from-android: an install run started with the phone in Android brings it to fastboot first
//! (`adb reboot bootloader`) instead of stopping at step 1, and a phone that never reaches fastboot stops the run
//! naming the bound. The declaration says how: `[install.from_android]` of device.toml, carried by `pack` into the
//! plan, so every test here starts from a device.toml, not from a hand-written plan.
//!
//! Where each expected value comes from (a check names its source):
//! - the declaration: tests/fixtures/google-walleye/device.toml, with the table the item proposes appended below;
//! - the commands: `adb reboot bootloader` and `adb get-state` (adb's own help; `get-state` is the walleye lab's
//!   `back_on` of device.toml), `fastboot getvar product` (the fastboot of the lab, any bootloader answers it);
//! - the failure the item was opened for: google-walleye-lab #1528 (a run started in Android stopped at step 1,
//!   "boot-from-ram needs fastboot"), told in the item's note in linux-phone-oco/docs.
//!
//! The device is a stand-in that is in Android or in fastboot and moves between them as the host commands say.

use osfact::declaration::check;
use osfact::install::{self, Device, Shell, WayBack};
use osfact::pack::{plan_text, Packed};

const FIXTURE: &str = include_str!("fixtures/google-walleye/device.toml");

const TABLE: &str = r#"
[install.from_android]
probe = ["adb", "-s", "{serial}", "get-state"]
reboot = ["adb", "-s", "{serial}", "reboot", "bootloader"]
fastboot = ["fastboot", "-s", "{serial}", "getvar", "product"]
wait = 45
"#;

fn declaration() -> String {
    format!("{FIXTURE}{TABLE}")
}

fn packed() -> Packed {
    Packed {
        rootfs: ("rootfs.img".into(), "2".repeat(64)),
        boot: ("boot.img".into(), "0".repeat(64)),
        root: ("root.tar.gz".into(), "1".repeat(64)),
    }
}

fn plan() -> install::Plan {
    let text =
        plan_text(&declaration(), &packed()).expect("pack makes a plan from the declaration");
    // the images are not on this host: the plan's own files are not read by a run that stops before the push
    install::read(&text).expect("the plan reads")
}

/// Where the stand-in phone is.
#[derive(PartialEq, Clone, Copy)]
enum At {
    Android,
    Fastboot,
    Nowhere,
}

struct Stand {
    ops: Vec<String>,
    at: At,
    /// `adb reboot bootloader` is sent and the phone stays in Android (a bootloader that does not come)
    never_reaches_fastboot: bool,
}

impl Stand {
    fn new(at: At) -> Stand {
        Stand {
            ops: Vec::new(),
            at,
            never_reaches_fastboot: false,
        }
    }
    fn said(&self) -> String {
        self.ops.join("\n")
    }
}

impl Device for Stand {
    fn host(&mut self, argv: &[String], wait_s: u32) -> Result<(), String> {
        self.ops
            .push(format!("host {} within {wait_s}", argv.join(" ")));
        let ok = match (argv[0].as_str(), argv.get(3).map(String::as_str)) {
            ("adb", Some("get-state")) => self.at == At::Android,
            ("adb", Some("reboot")) => {
                if self.at == At::Android && !self.never_reaches_fastboot {
                    self.at = At::Fastboot;
                }
                self.at != At::Nowhere
            }
            ("fastboot", _) => self.at == At::Fastboot,
            _ => panic!("a host command the test did not expect: {argv:?}"),
        };
        if ok {
            Ok(())
        } else {
            Err(format!("{} ended with status 1", argv[0]))
        }
    }
    fn once(&mut self, argv: &[String], _limit_s: u32) -> Result<(), String> {
        self.host(argv, 1)
    }
    fn boot(&mut self, file: &str) -> Result<(), String> {
        self.ops
            .push(format!("boot {}", file.rsplit('/').next().unwrap()));
        if self.at == At::Fastboot {
            Ok(())
        } else {
            Err("fastboot boot: no devices".into())
        }
    }
    fn connect(&mut self, wait_s: u32) -> Result<(), String> {
        self.ops.push(format!("connect within {wait_s}"));
        Err("the test stops after the boot".into())
    }
    fn shell(&mut self, command: &str, _wait_s: u32) -> Result<Shell, String> {
        self.ops.push(format!("shell {command}"));
        Err("the test stops after the boot".into())
    }
    fn send(&mut self, _port: u16, _file: &str, _wait_s: u32) -> Result<u64, String> {
        Err("the test stops after the boot".into())
    }
    fn way_back(&mut self, _back: &WayBack) -> Result<(), String> {
        self.ops.push("way back".into());
        Ok(())
    }
    fn back_on(&mut self, argv: &[String], wait_s: u32) -> Result<(), String> {
        self.ops
            .push(format!("back on {} within {wait_s}", argv.join(" ")));
        Ok(())
    }
}

fn run(stand: &mut Stand) -> Result<(), String> {
    install::run(&plan(), stand, &mut |_| {})
}

fn position(s: &Stand, needle: &str) -> usize {
    s.ops
        .iter()
        .position(|o| o.contains(needle))
        .unwrap_or_else(|| panic!("no op `{needle}` in:\n{}", s.said()))
}

#[test]
fn the_pack_carries_the_declared_way_to_fastboot_into_the_plan_with_the_serial_unreplaced() {
    let from = plan()
        .install
        .from_android
        .expect("the plan holds the table");
    assert_eq!(
        from.reboot,
        ["adb", "-s", "{serial}", "reboot", "bootloader"]
    );
    assert_eq!(from.wait, 45);
}

#[test]
fn a_declaration_without_the_table_makes_the_plan_it_made_before() {
    let text = plan_text(FIXTURE, &packed()).expect("the plan");
    assert!(!text.contains("from_android"), "{text}");
}

#[test]
fn a_misspelled_key_of_the_table_is_refused_naming_it() {
    let e = check(&declaration().replace("reboot =", "reboto =")).unwrap_err();
    assert!(e.contains("reboto"), "{e}");
}

#[test]
fn a_phone_in_android_is_taken_to_fastboot_and_the_boot_goes_on_from_there() {
    let mut s = Stand::new(At::Android);
    let _ = run(&mut s); // ends at the stand-in's connect: only the order up to the boot is the proof
    let order = [
        position(&s, "get-state"),
        position(&s, "reboot bootloader"),
        position(&s, "getvar product within 45"),
        position(&s, "boot boot.img"),
    ];
    assert!(
        order.windows(2).all(|p| p[0] < p[1]),
        "out of order: {order:?}\n{}",
        s.said()
    );
}

#[test]
fn a_phone_already_in_fastboot_is_not_rebooted() {
    let mut s = Stand::new(At::Fastboot);
    let _ = run(&mut s);
    assert!(!s.said().contains("reboot bootloader"), "{}", s.said());
    assert!(s.said().contains("boot boot.img"), "{}", s.said());
}

#[test]
fn a_phone_that_never_reaches_fastboot_stops_the_run_naming_the_bound_before_any_boot() {
    let mut s = Stand::new(At::Android);
    s.never_reaches_fastboot = true;
    let e = run(&mut s).unwrap_err();
    assert!(
        e.contains("fastboot") && e.contains("45 s"),
        "the bound is not named: {e}"
    );
    assert!(!s.said().contains("boot boot.img"), "{}", s.said());
}

#[test]
fn a_phone_in_neither_adb_nor_fastboot_stops_the_run_naming_both() {
    let mut s = Stand::new(At::Nowhere);
    let e = run(&mut s).unwrap_err();
    assert!(e.contains("adb") && e.contains("fastboot"), "{e}");
    assert!(!s.said().contains("reboot bootloader"), "{}", s.said());
}

#[test]
fn the_dry_run_says_the_way_to_fastboot_first() {
    let said = install::commands(&plan()).expect("commands");
    assert!(
        said[0].contains("adb") && said[0].contains("reboot") && said[0].contains("bootloader"),
        "{said:?}"
    );
}

#[test]
fn a_table_the_run_could_not_use_is_refused_at_read_naming_the_key() {
    for (from, to, names) in [
        (
            "probe = [\"adb\", \"-s\", \"{serial}\", \"get-state\"]",
            "probe = []",
            "probe",
        ),
        ("reboot = [\"adb\"", "reboot = [\"\"", "reboot"),
        (
            "\"getvar\", \"product\"",
            "\"getvar\", \"pro\\u0007duct\"",
            "fastboot",
        ),
        ("wait = 45", "wait = 0", "wait"),
        ("\"-s\", \"{serial}\", \"reboot\"", "\"reboot\"", "{serial}"),
    ] {
        assert!(TABLE.contains(from), "the table has no `{from}`");
        let text = plan_text(&format!("{FIXTURE}{}", TABLE.replace(from, to)), &packed());
        let e = text
            .err()
            .unwrap_or_else(|| panic!("`{to}` was not refused"));
        assert!(e.contains(names), "the refusal does not name {names}: {e}");
    }
}
