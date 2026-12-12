//! A device's declared install steps, carried out (item osfact-carries-out-declared-install-steps; decision
//! 2026-12-12-ufs-step-2-by-osfact-carrying-out-declared-steps): from walleye's declaration - `[[install.step]]`
//! rootfs to system_{other} by android-dd, boot to boot_{other} by fastboot, activate {other} - pack makes a plan whose
//! dry run lists each step with its read-back, and whose run writes only the slot the device is not on, reads every
//! write back from the device, and sets the slot back when it takes the way back after an activation.
//! The device here is a stand-in that keeps its partitions and its slot (it is not a phone; a phone's run is its
//! keeper's). What it says of its slot is what a phone said: tests/fixtures/slot (SOURCES.md there).

use osfact::install::{self, Device, Shell, WayBack};
use osfact::pack::{steps_plan_text, Packed, StepsPlan};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::process::Command;

const FIXTURE: &str = include_str!("fixtures/google-walleye/device.toml");
const BOOTLOADER_ON_B: &str = include_str!("fixtures/slot/fastboot-slots-on-b.txt");
const ANDROID_ON_B: &str = include_str!("fixtures/slot/android-slot-suffix-on-b.txt");

/// What walleye's declaration gains for its declared steps to be carried out: google-walleye-lab device.toml
/// [install.from_android] (as it is there) and [procedures.install-rootfs-on-the-pixel-2] stage_dir and by_name.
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

/// The fixture with what the steps need, and - as walleye's own device.toml says it - `after = "way-back"`: a run
/// that went through takes the phone back to Android.
fn declaration() -> String {
    let (head, steps) = FIXTURE
        .split_once("[[install.step]]")
        .expect("the fixture declares steps");
    format!("{head}[install]\nafter = \"way-back\"\n\n[[install.step]]{steps}{TABLES}")
}

fn hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// A work folder with a root filesystem image and a boot image of known bytes, each whole 4096-byte blocks.
struct Work {
    dir: PathBuf,
    rootfs: Vec<u8>,
    boot: Vec<u8>,
}

impl Work {
    fn new(tag: &str) -> Work {
        let dir = std::env::temp_dir().join(format!("osfact-slot-{tag}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let rootfs: Vec<u8> = (0..3 * 4096u32).map(|i| (i % 251) as u8).collect();
        let boot: Vec<u8> = (0..2 * 4096u32).map(|i| (i % 13) as u8).collect();
        std::fs::write(dir.join("rootfs.img"), &rootfs).unwrap();
        std::fs::write(dir.join("boot.img"), &boot).unwrap();
        Work { dir, rootfs, boot }
    }

    fn file(&self, name: &str) -> String {
        self.dir.join(name).display().to_string()
    }

    fn packed(&self) -> Packed {
        Packed {
            rootfs: (self.file("rootfs.img"), hex(&self.rootfs)),
            boot: (self.file("boot.img"), hex(&self.boot)),
            root: (self.file("root.tar.gz"), "1".repeat(64)),
        }
    }

    /// The plan pack makes of the declared steps, as text.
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

#[derive(Clone, Copy, PartialEq, Debug)]
enum At {
    Android,
    Bootloader,
}

#[derive(Default)]
struct Faults {
    /// the flash ends well and the partition holds other bytes
    flash_writes_other_bytes: bool,
    /// Android says another slot than the bootloader
    android_names_the_other_slot: bool,
    /// `set_active` to the new slot ends well and the slot stays
    activation_does_not_take: bool,
    /// the first `set_active` loses its answer after the slot changed
    activation_loses_its_answer: bool,
    /// a production build: `adb root` ends with status 0 and says it cannot
    adbd_will_not_be_root: bool,
    /// every `set_active` after the first ends well and the slot stays: the way back cannot set the slot again
    set_back_does_not_take: bool,
    /// Android names the other slot from its second answer on: the phone is no longer where it was read
    slot_changes_after_reading: bool,
}

/// A stand-in phone on slot b: it keeps where it is, its active slot, its partitions and what is staged on it, and
/// answers the host commands osfact runs as adb and fastboot do for these.
struct Stand {
    ops: Vec<String>,
    at: At,
    active: char,
    partitions: BTreeMap<String, Vec<u8>>,
    staged: BTreeMap<String, Vec<u8>>,
    faults: Faults,
    set_actives: u32,
    /// how often Android was asked its slot
    slot_asked: u32,
}

impl Stand {
    fn new(at: At, faults: Faults) -> Stand {
        let partitions = ["system_a", "system_b", "boot_a", "boot_b"]
            .into_iter()
            .map(|p| (p.to_string(), format!("stock {p}").into_bytes()))
            .collect();
        Stand {
            ops: Vec::new(),
            at,
            active: 'b',
            partitions,
            staged: BTreeMap::new(),
            faults,
            set_actives: 0,
            slot_asked: 0,
        }
    }

    fn said(&self) -> String {
        self.ops.join("\n")
    }

    fn pos(&self, needle: &str) -> usize {
        self.ops
            .iter()
            .position(|o| o.contains(needle))
            .unwrap_or_else(|| panic!("no op `{needle}` in:\n{}", self.said()))
    }

    fn answer(&mut self, argv: &[String]) -> Result<Shell, String> {
        let ok = |text: &str| {
            Ok(Shell {
                status: 0,
                text: text.to_string(),
            })
        };
        let words: Vec<&str> = argv.iter().map(String::as_str).collect();
        match (self.at, words.as_slice()) {
            (At::Bootloader, ["fastboot", "-s", "{serial}", "getvar", "current-slot"]) => {
                ok(&BOOTLOADER_ON_B
                    .replace("current-slot:b", &format!("current-slot:{}", self.active)))
            }
            (At::Bootloader, ["fastboot", "-s", "{serial}", "getvar", "product"]) => {
                ok("product: walleye")
            }
            (At::Bootloader, ["fastboot", "-s", "{serial}", "flash", partition, file]) => {
                let mut bytes = std::fs::read(file).map_err(|e| format!("{file}: {e}"))?;
                if self.faults.flash_writes_other_bytes {
                    bytes[0] ^= 1;
                }
                self.partitions.insert(partition.to_string(), bytes);
                ok("Finished.")
            }
            (At::Bootloader, ["fastboot", "-s", "{serial}", "set_active", slot]) => {
                self.set_actives += 1;
                let first = self.set_actives == 1;
                let stays = match first {
                    true => self.faults.activation_does_not_take,
                    false => self.faults.set_back_does_not_take,
                };
                if !stays {
                    self.active = slot.chars().next().unwrap();
                }
                if first && self.faults.activation_loses_its_answer {
                    return Err("fastboot did not end within 15 s".into());
                }
                ok("Setting current slot")
            }
            (At::Bootloader, ["fastboot", "-s", "{serial}", "reboot"]) => {
                self.at = At::Android;
                ok("Rebooting")
            }
            (At::Android, ["adb", "-s", "{serial}", "get-state"]) => ok("device"),
            (At::Android, ["adb", "-s", "{serial}", "root"]) => {
                match self.faults.adbd_will_not_be_root {
                    true => ok("adbd cannot run as root in production builds"),
                    false => ok("adbd is already running as root"),
                }
            }
            (At::Android, ["adb", "-s", "{serial}", "wait-for-device"]) => ok(""),
            (At::Android, ["adb", "-s", "{serial}", "shell", "id -u"]) => ok("0\n"),
            (At::Android, ["adb", "-s", "{serial}", "reboot", "bootloader"]) => {
                self.at = At::Bootloader;
                ok("")
            }
            (At::Android, ["adb", "-s", "{serial}", "push", file, staged]) => {
                let bytes = std::fs::read(file).map_err(|e| format!("{file}: {e}"))?;
                self.staged.insert(staged.to_string(), bytes);
                ok("1 file pushed")
            }
            (At::Android, ["adb", "-s", "{serial}", "shell", line]) => self.android_shell(line),
            _ => Ok(Shell {
                status: 1,
                text: format!(
                    "the phone is in {:?}: no answer to {}",
                    self.at,
                    words.join(" ")
                ),
            }),
        }
    }

    /// The few lines osfact runs in Android's root shell, answered as the phone's toybox does for these.
    fn android_shell(&mut self, line: &str) -> Result<Shell, String> {
        let say = |text: String| Ok(Shell { status: 0, text });
        if line == "getprop ro.boot.slot_suffix" {
            self.slot_asked += 1;
            let other = self.faults.android_names_the_other_slot
                || (self.faults.slot_changes_after_reading && self.slot_asked > 1);
            let slot = match (other, self.active) {
                (false, slot) => slot,
                (true, 'b') => 'a',
                (true, _) => 'b',
            };
            return say(ANDROID_ON_B.replace("_b", &format!("_{slot}")));
        }
        if let Some(staged) = line.strip_prefix("rm -f ") {
            self.staged.remove(staged);
            return say(String::new());
        }
        let word_after = |key: &str| {
            line.split_whitespace()
                .find_map(|w| w.strip_prefix(key))
                .map(|w| w.trim_end_matches(';').to_string())
        };
        let node = word_after("if=/dev/block/by-name/").or(word_after("of=/dev/block/by-name/"));
        // the write: dd if=STAGED of=NODE, then the read-back
        if let (Some(staged), Some(partition)) = (
            word_after("if=/data/local/tmp/"),
            word_after("of=/dev/block/by-name/"),
        ) {
            let bytes = self
                .staged
                .get(&format!("/data/local/tmp/{staged}"))
                .ok_or("nothing is staged")?
                .clone();
            let read = hex(&bytes);
            self.partitions.insert(partition, bytes);
            return say(format!("{read}\n"));
        }
        // the read-back alone
        if let Some(partition) = node {
            let held = self.partitions.get(&partition).ok_or("no such partition")?;
            return say(format!("{}\n", hex(held)));
        }
        Ok(Shell {
            status: 127,
            text: format!("not a line of this stand-in: {line}"),
        })
    }
}

impl Device for Stand {
    fn boot(&mut self, _file: &str) -> Result<(), String> {
        panic!("a plan of slot steps boots nothing from RAM")
    }
    fn connect(&mut self, _wait_s: u32) -> Result<(), String> {
        panic!("a plan of slot steps opens no shell")
    }
    fn shell(&mut self, _command: &str, _wait_s: u32) -> Result<Shell, String> {
        panic!("a plan of slot steps opens no shell")
    }
    fn send(&mut self, _port: u16, _file: &str, _wait_s: u32) -> Result<u64, String> {
        panic!("a plan of slot steps pushes nothing")
    }
    fn way_back(&mut self, _back: &WayBack) -> Result<(), String> {
        self.ops.push("way back: fastboot reboot".into());
        match self.at {
            At::Bootloader => {
                self.at = At::Android;
                Ok(())
            }
            At::Android => Err("no device in the bootloader".into()),
        }
    }
    fn back_on(&mut self, argv: &[String], _wait_s: u32) -> Result<(), String> {
        self.ops.push(format!("back on: {}", argv.join(" ")));
        match self.at {
            At::Android => Ok(()),
            At::Bootloader => Err("adb does not answer".into()),
        }
    }
    fn said(&mut self, argv: &[String], _limit_s: u32) -> Result<Shell, String> {
        self.ops.push(argv.join(" "));
        self.answer(argv)
    }
    fn once(&mut self, argv: &[String], _limit_s: u32) -> Result<(), String> {
        self.host(argv, 0)
    }
    fn host(&mut self, argv: &[String], _wait_s: u32) -> Result<(), String> {
        self.ops.push(argv.join(" "));
        match self.answer(argv)? {
            s if s.status == 0 => Ok(()),
            s => Err(s.text),
        }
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
    let out = Command::new(env!("CARGO_BIN_EXE_osfact"))
        .args(["install", "now", "--dry-run", "--plan"])
        .arg(&plan)
        .output()
        .expect("osfact runs");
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
    assert!(why.contains("an activation is the last slot step"), "{why}");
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
        why.contains("slot step 1") && why.contains("was on b at the start: nothing is written"),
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
        why.contains("a plan of slot steps has no other step"),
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

#[test]
fn a_declaration_with_steps_and_no_android_table_packs_no_steps_plan() {
    let work = Work::new("no-android");
    match steps_plan_text(FIXTURE, &work.packed()).expect("the declaration reads") {
        StepsPlan::NotMade(why) => assert!(why.contains("[install.android]"), "{why}"),
        StepsPlan::Plan(_) => panic!("a plan was made without [install.android]"),
    }
}
