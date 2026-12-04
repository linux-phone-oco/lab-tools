// SPDX-License-Identifier: MIT OR Apache-2.0
//! Item osfact-install-plan-renews-a-lease: a device whose boot image restarts the phone by itself unless a host
//! keeps a lease ahead declares the lease in `[install.lease.IMAGE]` of device.toml, by the image that reads it; `pack` carries it into that image's plan, and
//! `install now` writes it every `period` seconds while its steps run - over the ramdisk's shell, then over the
//! root's ssh once the root has taken over - and stops at the plan's end, so the device falls back by itself.
//! Every test starts from a device.toml, not from a hand-written plan.
//!
//! Where each expected value comes from (a check names its source):
//! - the lease and its rule: google-walleye-lab's decision
//!   2026-12-04-walleye-the-lease-is-an-uptime-deadline-read-by-a-petter-that-enters-the-root (#1876) - one line in
//!   /run/walleye/lease, a deadline in whole seconds of the phone's uptime, written over the shell the plan has at
//!   that moment (telnet in the ramdisk, ssh in the root), only moved ahead, never past a hard limit;
//! - the line written: tools/walleye-petter's own usage (google-walleye-lab at 6383b42d, src/cli.rs `usage`):
//!   `mkdir -p FOLDER && echo $(( $(cut -d. -f1 /proc/uptime) + N )) > FILE`, N short of the petter's reach;
//! - the bounds here (reach 60 s, hard limit 3600 s): the petter's own test limits (src/lib.rs, "an hour's hard
//!   limit and a lease that reaches 60 s"); the period of 1 s is the test's, to see several writes in seconds;
//! - the declaration: tests/fixtures/google-walleye/device.toml with the lines a switch-root needs (as
//!   tests/pack_walleye.rs) and the table this item adds.
//!
//! The device is a stand-in whose push and whose check take seconds, so the writes beside them are counted.

use osfact::install::{self, Device, Shell, WayBack};
use osfact::pack::{plan_text, plan_text_for_image, Packed};
use sha2::{Digest, Sha256};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

const FIXTURE: &str = include_str!("fixtures/google-walleye/device.toml");

/// The line the petter's usage gives, for /run/walleye/lease and 60 s.
const LINE: &str =
    "mkdir -p /run/walleye && echo $(( $(cut -d. -f1 /proc/uptime) + 60 )) > /run/walleye/lease";

const LEASE: &str = r#"
[install.lease.held]
path = "/run/walleye/lease"
reach = 60
period = 1
hard_limit = 3600
"#;

/// The chroot fixture with the lines a switch-root needs: how, [install.root_connection], root_command.
fn switch_root_declaration() -> String {
    let root = "command = \"/sbin/init\"";
    let check = "check = \"test -e /mm/sbin/init\"";
    let way = "[install.way_back]";
    for anchor in [root, check, way] {
        assert!(FIXTURE.contains(anchor), "the fixture's `{anchor}` moved");
    }
    FIXTURE
        .replace(root, &format!("how = \"switch-root\"\n{root}"))
        .replace(check, "check = \"test -e /sbin/init\"")
        .replace(
            way,
            &format!(
                "[install.root_connection]\naddress = \"172.16.43.1\"\nport = 22\nuser = \"root\"\nkey = \"/run/osfact/test-image-key\"\nwait = 60\n\n{way}\nroot_command = \"reboot\""
            ),
        )
}

fn with_lease(lease: &str) -> String {
    format!("{}{lease}", switch_root_declaration())
}

fn hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// A work folder with a boot image and a root image of known bytes, as a pack leaves them.
struct Work {
    dir: PathBuf,
}

impl Work {
    fn new(tag: &str) -> Work {
        let dir = std::env::temp_dir().join(format!("osfact-lease-{tag}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("boot.img"), b"a boot image").unwrap();
        std::fs::write(dir.join("root.tar.gz"), b"a root image").unwrap();
        Work { dir }
    }

    fn packed(&self) -> Packed {
        let file = |name: &str| self.dir.join(name).display().to_string();
        Packed {
            rootfs: (file("rootfs.img"), "2".repeat(64)),
            boot: (file("boot.img"), hex(b"a boot image")),
            root: (file("root.tar.gz"), hex(b"a root image")),
        }
    }

    fn plan(&self, declaration: &str) -> install::Plan {
        let text = plan_text_for_image(declaration, &self.packed(), Some(HELD))
            .expect("pack makes a plan");
        install::read(&text).expect("the plan reads")
    }
}

fn refused(declaration: &str) -> String {
    let w = Work::new("refused");
    plan_text_for_image(declaration, &w.packed(), Some(HELD)).expect_err("refused")
}

/// What the stand-in does wrong, if anything.
#[derive(Clone, Copy, Default)]
struct Faults {
    /// it opens no second connection
    no_second: bool,
    /// every write of the lease fails
    lease_writes_fail: bool,
    /// the root's check never holds
    check_fails: bool,
}

/// A stand-in device and its second connection: both write what they were told into one list, the second's lines
/// marked `lease:`. Its push and its check each take `slow`, so the writes beside them are seen.
struct Stand {
    ops: Arc<Mutex<Vec<String>>>,
    lease: bool,
    slow: Duration,
    faults: Faults,
}

impl Stand {
    fn new(faults: Faults) -> Stand {
        Stand {
            ops: Arc::default(),
            lease: false,
            slow: Duration::from_millis(4000),
            faults,
        }
    }
    fn note(&self, what: String) {
        let who = if self.lease { "lease: " } else { "" };
        self.ops.lock().unwrap().push(format!("{who}{what}"));
    }
    fn ops(&self) -> Vec<String> {
        self.ops.lock().unwrap().clone()
    }
    fn said(&self) -> String {
        self.ops().join("\n")
    }
    fn at(&self, needle: &str) -> usize {
        self.ops()
            .iter()
            .position(|o| o.contains(needle))
            .unwrap_or_else(|| panic!("no op `{needle}` in:\n{}", self.said()))
    }
    /// The places of the lease's writes that went through `by` (`shell`, `ssh`).
    fn writes(&self, by: &str) -> Vec<usize> {
        let want = format!("lease: {by} {LINE}");
        self.ops()
            .iter()
            .enumerate()
            .filter(|(_, o)| **o == want)
            .map(|(n, _)| n)
            .collect()
    }
    fn answer(&self, command: &str) -> Result<Shell, String> {
        if self.lease && self.faults.lease_writes_fail {
            return Err("the link is gone".into());
        }
        let text = if command.starts_with("sha256sum ") {
            format!("{}  /tmp/root.tar.gz\n", hex(b"a root image"))
        } else if command.starts_with("cat ") && command.contains(".status") {
            "0\n".into()
        } else {
            String::new()
        };
        Ok(Shell {
            status: i32::from(command.starts_with("mountpoint ")),
            text,
        })
    }
}

impl Device for Stand {
    fn boot(&mut self, _file: &str) -> Result<(), String> {
        self.note("boot".into());
        Ok(())
    }
    fn connect(&mut self, _wait_s: u32) -> Result<(), String> {
        self.note("connect".into());
        Ok(())
    }
    fn shell(&mut self, command: &str, _wait_s: u32) -> Result<Shell, String> {
        self.note(format!("shell {command}"));
        self.answer(command)
    }
    fn send(&mut self, _port: u16, _file: &str, _wait_s: u32) -> Result<u64, String> {
        self.note("send".into());
        std::thread::sleep(self.slow);
        self.note("sent".into());
        Ok(12)
    }
    fn way_back(&mut self, _back: &WayBack) -> Result<(), String> {
        self.note("way back".into());
        Ok(())
    }
    fn back_on(&mut self, _argv: &[String], _wait_s: u32) -> Result<(), String> {
        self.note("back on".into());
        Ok(())
    }
    fn connect_root(&mut self, _wait_s: u32) -> Result<(), String> {
        self.note("connect_root".into());
        Ok(())
    }
    fn root_shell(&mut self, command: &str, _wait_s: u32) -> Result<Shell, String> {
        self.note(format!("ssh {command}"));
        if !self.lease && command.contains("test -e /sbin/init") {
            std::thread::sleep(self.slow);
            self.note("checked".into());
            if self.faults.check_fails {
                return Ok(Shell {
                    status: 1,
                    text: String::new(),
                });
            }
        }
        self.answer(command)
    }
    fn second(&mut self) -> Result<Box<dyn Device + Send>, String> {
        if self.faults.no_second {
            return Err("this stand-in opens no second connection".into());
        }
        Ok(Box::new(Stand {
            ops: self.ops.clone(),
            lease: true,
            slow: self.slow,
            faults: self.faults,
        }))
    }
}

fn run(plan: &install::Plan, stand: &mut Stand) -> (Result<(), String>, Vec<String>) {
    let mut said = Vec::new();
    let r = install::run(plan, stand, &mut |line| said.push(line.to_string()));
    (r, said)
}

#[test]
fn a_declared_lease_packs_into_the_plan() {
    let w = Work::new("packs");
    let plan = w.plan(&with_lease(LEASE));
    let lease = plan.install.lease.as_ref().expect("the plan has the lease");
    assert_eq!(
        (
            lease.path.as_str(),
            lease.reach,
            lease.period,
            lease.hard_limit
        ),
        ("/run/walleye/lease", 60, 1, 3600)
    );
}

#[test]
fn a_declaration_without_a_lease_packs_into_a_plan_without_one() {
    let w = Work::new("none");
    let text = plan_text(&switch_root_declaration(), &w.packed()).expect("the plan");
    assert!(!text.contains("[install.lease]"), "{text}");
}

#[test]
fn the_dry_run_says_the_line_the_lease_is_written_with_and_where() {
    let w = Work::new("dry");
    let said = install::commands(&w.plan(&with_lease(LEASE)))
        .expect("commands")
        .join("\n");
    assert!(said.contains(LINE), "{said}");
    assert!(
        said.contains("every 1 s") && said.contains("root@172.16.43.1:22"),
        "{said}"
    );
}

#[test]
fn the_lease_is_written_every_period_beside_the_steps_in_the_ramdisk_then_in_the_root() {
    let w = Work::new("renews");
    let mut s = Stand::new(Faults::default());
    let (r, said) = run(&w.plan(&with_lease(LEASE)), &mut s);
    r.unwrap_or_else(|e| panic!("{e}\n{}", s.said()));
    let (shell, ssh) = (s.writes("shell"), s.writes("ssh"));
    // nothing is written before the booted image's shell answers
    assert!(shell[0] > s.at("connect"), "{}", s.said());
    // the push takes 4 s and the period is 1 s: at least two writes lie inside it, over the ramdisk's shell
    let (send, sent) = (s.at("send"), s.at("sent"));
    let beside_push = shell.iter().filter(|n| send < **n && **n < sent).count();
    assert!(
        beside_push >= 2,
        "{beside_push} beside the push:\n{}",
        s.said()
    );
    // the check takes 4 s over ssh: the lease's own writes go over ssh beside it, none over the dead shell
    let (check, checked) = (s.at("ssh sh -c 'test -e /sbin/init'"), s.at("checked"));
    let beside_check = ssh.iter().filter(|n| check < **n && **n < checked).count();
    assert!(
        beside_check >= 2,
        "{beside_check} beside the check:\n{}",
        s.said()
    );
    // one write may have been on its way to the shell as the root took over; none is begun there after it
    let late = shell.iter().filter(|n| **n > s.at("connect_root")).count();
    assert!(
        late <= 1,
        "{late} writes went to the ramdisk's shell after the root answered:\n{}",
        s.said()
    );
    assert!(
        said.iter()
            .any(|l| l.contains("/run/walleye/lease") && l.contains("60 s")),
        "the run does not say the lease lapses: {said:?}"
    );
}

#[test]
fn the_renewals_stop_at_the_plans_end() {
    let w = Work::new("stops");
    let mut s = Stand::new(Faults::default());
    let (r, _) = run(&w.plan(&with_lease(LEASE)), &mut s);
    r.unwrap_or_else(|e| panic!("{e}\n{}", s.said()));
    let at_the_end = s.ops().len();
    std::thread::sleep(Duration::from_millis(2500));
    assert_eq!(
        s.ops().len(),
        at_the_end,
        "the lease was written after the plan's end:\n{}",
        s.said()
    );
}

#[test]
fn the_renewals_stop_before_the_way_back_of_a_failed_step() {
    let w = Work::new("fails");
    let mut s = Stand::new(Faults {
        check_fails: true,
        ..Faults::default()
    });
    // one try of the check: the plan's check_wait is over when it ends
    let declaration = with_lease(LEASE).replace(
        "how = \"switch-root\"",
        "how = \"switch-root\"\ncheck_wait = 1",
    );
    let (r, _) = run(&w.plan(&declaration), &mut s);
    let e = r.expect_err("the check fails");
    assert!(e.contains("step 3"), "{e}");
    let back = s.at("ssh reboot");
    assert!(
        s.writes("ssh").iter().all(|n| *n < back),
        "the lease was written after the way back:\n{}",
        s.said()
    );
}

#[test]
fn a_lease_write_that_fails_does_not_stop_the_run_and_is_said() {
    let w = Work::new("write-fails");
    let mut s = Stand::new(Faults {
        lease_writes_fail: true,
        ..Faults::default()
    });
    let (r, said) = run(&w.plan(&with_lease(LEASE)), &mut s);
    r.unwrap_or_else(|e| panic!("{e}\n{}", s.said()));
    assert!(
        said.iter().any(|l| l.contains("the link is gone")),
        "the failed writes are not said: {said:?}"
    );
    // a shell the handover ended is not opened again: the wait for the root's sshd is not spent on it
    let ops = s.ops();
    let root = s.at("connect_root");
    assert!(
        !ops[root..].iter().any(|o| o == "lease: connect"),
        "the lease's shell was opened again after the handover:\n{}",
        s.said()
    );
}

#[test]
fn a_device_with_no_second_connection_stops_the_run_before_anything_is_booted() {
    let w = Work::new("no-second");
    let mut s = Stand::new(Faults {
        no_second: true,
        ..Faults::default()
    });
    let (r, _) = run(&w.plan(&with_lease(LEASE)), &mut s);
    let e = r.expect_err("refused");
    assert!(
        e.contains("lease") && e.contains("second connection"),
        "{e}"
    );
    assert!(s.ops().is_empty(), "{}", s.said());
}

#[test]
fn a_plan_without_a_lease_asks_for_no_second_connection_and_writes_none() {
    let w = Work::new("without");
    let mut s = Stand::new(Faults {
        no_second: true,
        ..Faults::default()
    });
    let (r, _) = run(&w.plan(&switch_root_declaration()), &mut s);
    r.unwrap_or_else(|e| panic!("{e}\n{}", s.said()));
    assert!(!s.said().contains("lease"), "{}", s.said());
}

#[test]
fn a_lease_that_reaches_the_hard_limit_or_past_it_is_refused_naming_both() {
    let said = refused(&with_lease(&LEASE.replace("reach = 60", "reach = 3600")));
    assert!(
        said.contains("reach") && said.contains("3600") && said.contains("hard_limit"),
        "{said}"
    );
}

#[test]
fn a_plan_whose_bounds_pass_the_hard_limit_is_refused_naming_the_sum() {
    // the fixture's bounds: the connection 60 s, the push 60 s, the root's sshd 60 s, the check 10 s (not declared)
    let said = refused(&with_lease(
        &LEASE.replace("hard_limit = 3600", "hard_limit = 189"),
    ));
    assert!(said.contains("190") && said.contains("189"), "{said}");
    let w = Work::new("fits");
    w.plan(&with_lease(
        &LEASE.replace("hard_limit = 3600", "hard_limit = 190"),
    ));
}

#[test]
fn a_period_that_is_not_short_of_the_reach_is_refused() {
    let said = refused(&with_lease(&LEASE.replace("period = 1", "period = 60")));
    assert!(said.contains("period") && said.contains("reach"), "{said}");
    let said = refused(&with_lease(&LEASE.replace("period = 1", "period = 0")));
    assert!(said.contains("period"), "{said}");
}

/// One write may be lost and one may take its 10 s (src/lease.rs WRITE_S): the deadline before them must still be
/// ahead, so the reach is more than two periods and those 10 s - 12 s here.
#[test]
fn a_reach_that_one_lost_write_would_outlast_is_refused() {
    let said = refused(&with_lease(&LEASE.replace("reach = 60", "reach = 12")));
    assert!(
        said.contains("reach 12") && said.contains("lost write"),
        "{said}"
    );
    let w = Work::new("reach-fits");
    w.plan(&with_lease(&LEASE.replace("reach = 60", "reach = 13")));
}

#[test]
fn the_declarations_own_check_refuses_a_lease_that_cannot_be_kept() {
    let said = osfact::declaration::check(&with_lease(&LEASE.replace("period = 1", "period = 60")))
        .expect_err("refused");
    assert!(
        said.contains("install lease") && said.contains("reach"),
        "{said}"
    );
    osfact::declaration::check(&with_lease(LEASE)).expect("a lease that can be kept");
}

/// The item's "the plan knows the petter holds the root's mount once entered": the dry run says it, and that the
/// device does not stay in the root past its lease.
#[test]
fn the_dry_run_says_the_reader_holds_the_roots_mount_and_that_the_device_falls_back() {
    let w = Work::new("dry-mount");
    let said = install::commands(&w.plan(&with_lease(LEASE)))
        .expect("commands")
        .join("\n");
    assert!(
        said.contains("holds the root's mount once it is entered")
            && said.contains("until its lease lapses"),
        "{said}"
    );
}

#[test]
fn a_lease_path_that_is_not_absolute_is_refused() {
    let said = refused(&with_lease(
        &LEASE.replace("/run/walleye/lease", "run/lease"),
    ));
    assert!(said.contains("path") && said.contains("absolute"), "{said}");
}

#[test]
fn a_lease_on_a_boot_only_declaration_is_refused_naming_the_connection() {
    let from = FIXTURE
        .find("[install.connection]")
        .expect("the fixture's install tables");
    let said = refused(&format!("{}{LEASE}", &FIXTURE[..from]));
    assert!(
        said.contains("lease") && said.contains("[install.connection]"),
        "{said}"
    );
}

#[test]
fn the_runs_log_holds_the_lease_writes_marked_as_the_second_connections() {
    let w = Work::new("logged");
    let mut s = Stand::new(Faults::default());
    let log = w.dir.join("install.log");
    install::run_logged(&w.plan(&with_lease(LEASE)), &mut s, &log, &mut |_| {})
        .unwrap_or_else(|e| panic!("{e}\n{}", s.said()));
    let text = std::fs::read_to_string(&log).unwrap();
    assert!(
        text.contains(&format!("second: > {LINE}"))
            && text.contains(&format!("second: > ssh: {LINE}")),
        "{text}"
    );
}

// Item install-lease-and-hard-limit-per-image: the lease is the image's, `[install.lease.IMAGE]`, and the pack is
// told the image it packs (`--image`). Source: google-walleye-lab's device.toml at 1e2871e1 - the one device
// declares [images.proven-4] (its init has no petter line: the boot ends at its 180 s window whatever is written)
// beside [images.proven-4-lease] (build/initramfs-osfact-lease/init: walleye-petter --hard-limit 900), and with
// the per-device table the plans of both carried the lease (#1879).

/// The image of the test's declaration whose init reads a lease.
const HELD: &str = "held";

#[test]
fn a_plan_packed_for_an_image_that_declares_no_lease_carries_none() {
    let w = Work::new("other-image");
    let text =
        plan_text_for_image(&with_lease(LEASE), &w.packed(), Some("plain")).expect("the plan");
    assert!(
        install::read(&text).expect("reads").install.lease.is_none(),
        "{text}"
    );
}

#[test]
fn each_image_is_held_to_its_own_hard_limit() {
    // the fixture's waits sum to 190 s (a_plan_whose_bounds_pass_the_hard_limit_is_refused_naming_the_sum)
    let short = LEASE
        .replace("lease.held", "lease.short")
        .replace("hard_limit = 3600", "hard_limit = 189");
    let both = format!("{}{short}", with_lease(LEASE));
    let w = Work::new("two-limits");
    let plan = plan_text_for_image(&both, &w.packed(), Some(HELD)).expect("held's 3600 s fits");
    assert_eq!(
        install::read(&plan)
            .unwrap()
            .install
            .lease
            .map(|l| l.hard_limit),
        Some(3600)
    );
    let said = plan_text_for_image(&both, &w.packed(), Some("short")).expect_err("short's 189 s");
    assert!(said.contains("190") && said.contains("189"), "{said}");
}

#[test]
fn a_pack_that_names_no_image_is_refused_where_images_declare_leases() {
    let w = Work::new("no-image");
    let said = plan_text(&with_lease(LEASE), &w.packed()).expect_err("refused");
    assert!(said.contains("--image") && said.contains(HELD), "{said}");
}

#[test]
fn the_per_device_lease_table_is_refused_naming_the_per_image_one() {
    let said = refused(&with_lease(&LEASE.replace("lease.held", "lease")));
    assert!(said.contains("[install.lease.IMAGE]"), "{said}");
}

#[test]
fn a_lease_of_an_image_whose_name_is_not_one_word_is_refused() {
    let said = refused(&with_lease(
        &LEASE.replace("lease.held", "lease.\"two words\""),
    ));
    assert!(said.contains("two words"), "{said}");
}
