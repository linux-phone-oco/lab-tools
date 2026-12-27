//! A phone without slots says where its default's root lives: `[install.partition_root]` names a partition by its
//! partlabel, and `image-install plan` makes install-partition-root.toml of it - the image booted from RAM enters the
//! root on that partition, mounted so that nothing is written to it (item partition-root-on-a-one-slot-phone).
//!
//! Every plan here is made from surya's declaration (tests/fixtures/surya-present/device.toml) with its write table
//! (tests/common/write.rs says where each value comes from) and the table surya would add; the root is on `userdata`,
//! where that table writes `rootfs`.

mod common;

use common::plan_schema_line;
use common::write::{boot_image, root_image, Lab, MIB, SURYA};
use image_install::install::{self, Device, Shell, WayBack};
use std::process::{Command, Output};
use std::sync::{Arc, Mutex};

/// The table surya would add: its new default's init, checked to exist once it runs.
const PARTITION_ROOT: &str = r#"
[install.partition_root]
partition = "userdata"
path = "/mm"
overlay_size_mib = 256
command = "/sbin/init"
check = "test -e /sbin/init"
"#;

fn declared(lab: &Lab, root: &str) -> String {
    format!("{SURYA}{}{root}", lab.table(9001))
}

fn lab(name: &str) -> Lab {
    let lab = Lab::new(name);
    lab.declare(&declared(&lab, PARTITION_ROOT));
    lab.images(&root_image(1, 2 * MIB, "debian"), &boot_image(2, MIB));
    lab
}

fn root_plan(lab: &Lab) -> String {
    lab.write_plan();
    std::fs::read_to_string(lab.dir.join("install-partition-root.toml")).expect("the root plan")
}

fn stderr(out: &Output) -> String {
    String::from_utf8_lossy(&out.stderr).into_owned()
}

#[test]
fn the_write_plan_and_the_root_plan_name_their_schema_on_the_first_line() {
    let lab = lab("root-schema-line");
    for text in [lab.write_plan(), root_plan(&lab)] {
        assert_eq!(
            text.lines().next(),
            Some(plan_schema_line().as_str()),
            "{text}"
        );
    }
}

/// A device that records what it is told, and refuses the line or the check that holds `refuses`.
#[derive(Clone, Default)]
struct Told {
    ops: Arc<Mutex<Vec<String>>>,
    refuses: Option<&'static str>,
}

impl Told {
    fn note(&self, op: String) {
        self.ops.lock().unwrap().push(op);
    }

    fn ops(&self) -> Vec<String> {
        self.ops.lock().unwrap().clone()
    }

    fn answer(&self, line: &str) -> Shell {
        let refused = self.refuses.is_some_and(|word| line.contains(word));
        // not mounted before the run: `mountpoint -q` ends 1
        let status = i32::from(refused || line.starts_with("mountpoint -q"));
        Shell {
            status,
            text: Vec::new(),
        }
    }
}

impl Device for Told {
    fn boot(&mut self, file: &str) -> Result<(), String> {
        self.note(format!("boot {file}"));
        Ok(())
    }
    fn connect(&mut self, _wait_s: u32) -> Result<(), String> {
        self.note("connect".into());
        Ok(())
    }
    fn shell(&mut self, command: &str, _wait_s: u32) -> Result<Shell, String> {
        // the lease is written beside the steps: it is not one of them
        if !command.starts_with("mkdir -p /run/surya ") {
            self.note(format!("shell {command}"));
        }
        Ok(self.answer(command))
    }
    fn send(&mut self, _port: u16, file: &str, _wait_s: u32) -> Result<u64, String> {
        Err(format!("nothing is sent: {file}"))
    }
    fn way_back(&mut self, back: &WayBack) -> Result<(), String> {
        self.note(format!(
            "way back {}",
            back.command.as_deref().unwrap_or_default()
        ));
        Ok(())
    }
    fn back_on(&mut self, _argv: &[String], _wait_s: u32) -> Result<(), String> {
        Ok(())
    }
    fn connect_root(&mut self, _wait_s: u32) -> Result<(), String> {
        self.note("connect to the root".into());
        Ok(())
    }
    fn root_shell(&mut self, command: &str, _wait_s: u32) -> Result<Shell, String> {
        self.note(format!("ssh {command}"));
        Ok(self.answer(command))
    }
    fn second(&mut self) -> Result<Box<dyn Device + Send>, String> {
        Ok(Box::new(self.clone()))
    }
}

/// The mount line's end, in its order: the node read-only, then ext4 with no journal replay.
const MOUNTED_UNWRITTEN: &str = "blockdev --setro \"$node\" || { echo \"PARTNAME=userdata: $node could not be set read-only: nothing is mounted\"; exit 1; }; mount -t ext4 -o ro,noload \"$node\" /mm.lower )";

#[test]
fn a_one_slot_phone_s_plan_boots_its_image_from_memory_and_enters_the_root_on_the_label() {
    let lab = lab("root-plan");
    let made = install::read(&root_plan(&lab))
        .expect("the plan reads")
        .install;
    let images: Vec<&str> = made.image.iter().map(|m| m.name.as_str()).collect();
    assert_eq!(
        images,
        ["boot"],
        "nothing but the image started from memory"
    );
    assert_eq!(made.step.len(), 1);
    assert!(made.partition_write.is_none(), "it writes nothing");
    assert_eq!(
        made.partition_root
            .as_ref()
            .expect("the root")
            .partition
            .said(),
        "userdata"
    );
    // the writes stay their own plan, to exactly the two labels
    let written = install::read(&lab.write_plan()).unwrap().install;
    let labels: Vec<String> = written
        .partition_write
        .expect("writes")
        .partition
        .iter()
        .map(|p| p.partlabel().to_string())
        .collect();
    assert_eq!(labels, ["boot", "userdata"]);
    // and a start from memory alone enters no root
    let ram = std::fs::read_to_string(lab.dir.join("install.toml")).unwrap();
    assert!(!ram.contains("partition_root"), "{ram}");

    let out = Command::new(env!("CARGO_BIN_EXE_image-install"))
        .args(["check", "--plan", "install-partition-root.toml"])
        .current_dir(&lab.dir)
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", stderr(&out));
}

#[test]
fn the_dry_run_lists_the_boot_the_mount_and_the_hand_over() {
    let lab = lab("root-dry-run");
    let plan = install::read(&root_plan(&lab)).unwrap();
    let said = install::commands(&plan).expect("commands").join("\n");
    let at = |word: &str| {
        said.find(word)
            .unwrap_or_else(|| panic!("no `{word}` in:\n{said}"))
    };
    let order = [
        at("boot "),
        at("the lease /run/surya/lease"),
        at("enter the root on userdata"),
        at("on the device: mkdir -p /mm.lower /mm.overlay /mm"),
        at("PARTNAME=userdata"),
        // a partition the image has mounted already is not touched
        at("/proc/self/mountinfo"),
        at(MOUNTED_UNWRITTEN),
        at("mount -t overlay"),
        at("switch_root /mm /sbin/init"),
        at("test -e /sbin/init"),
    ];
    assert!(order.is_sorted(), "{order:?}\n{said}");
    // the lab's own folder is under the checkout, whose name is anyone's
    let without = said.replace(&lab.dir.display().to_string(), "DIR");
    assert!(!without.contains("slot"), "{said}");
}

#[test]
fn the_run_enters_the_root_and_writes_nothing() {
    let lab = lab("root-run");
    let plan = install::read(&root_plan(&lab)).unwrap();
    let mut device = Told::default();
    install::run(&plan, &mut device, &mut |_| {}).expect("the run");
    let ops = device.ops();
    let at = |word: &str| {
        ops.iter()
            .position(|o| o.contains(word))
            .unwrap_or_else(|| panic!("no `{word}` in:\n{}", ops.join("\n")))
    };
    let order = [
        at("boot "),
        at("connect"),
        at("shell mkdir -p /mm.lower"),
        at(MOUNTED_UNWRITTEN),
        at("shell mount -t tmpfs"),
        at("shell mount -t overlay"),
        at("shell switch_root /mm /sbin/init"),
        at("connect to the root"),
        at("ssh sh -c 'test -e /sbin/init'"),
    ];
    assert!(order.is_sorted(), "{order:?}\n{}", ops.join("\n"));
    assert!(
        !ops.iter().any(|o| o.contains("way back")),
        "after = \"stay\""
    );
    assert!(
        !ops.iter()
            .any(|o| o.contains(" dd ") || o.contains("of=/dev/")),
        "{}",
        ops.join("\n")
    );
}

/// The node that cannot be set read-only, or the mount the image refuses, ends the run before any hand-over, by name,
/// and takes the way back over the image's shell; a root that does not answer its check takes it over ssh.
#[test]
fn a_root_that_is_not_entered_takes_the_way_back() {
    let lab = lab("root-refused");
    let plan = install::read(&root_plan(&lab)).unwrap();
    let mut device = Told {
        refuses: Some("blockdev --setro"),
        ..Told::default()
    };
    let why = install::run(&plan, &mut device, &mut |_| {}).expect_err("refused");
    assert!(
        why.contains("the entry of the root on userdata failed")
            && why.contains("could not be set read-only"),
        "{why}"
    );
    let ops = device.ops();
    assert!(!ops.iter().any(|o| o.contains("switch_root")), "{ops:?}");
    assert!(
        ops.iter()
            .any(|o| o == "way back sync; echo b > /proc/sysrq-trigger"),
        "{ops:?}"
    );

    let mut device = Told {
        refuses: Some("test -e /sbin/init"),
        ..Told::default()
    };
    let why = install::run(&plan, &mut device, &mut |_| {}).expect_err("the check");
    assert!(why.contains("test -e /sbin/init"), "{why}");
    assert!(
        device.ops().iter().any(|o| o == "ssh reboot"),
        "{:?}",
        device.ops()
    );
}

#[test]
fn what_a_root_on_a_label_is_not_made_of_is_refused_naming_why() {
    let lab = lab("root-declared-refused");
    let sound = declared(&lab, PARTITION_ROOT);
    let with = |from: &str, to: &str| {
        assert!(sound.contains(from), "no `{from}`");
        sound.replacen(from, to, 1)
    };
    let root = |to: &str| {
        with(
            "partition = \"userdata\"\npath",
            &format!("partition = {to:?}\npath"),
        )
    };
    let cases = [
        (root("/dev/sda16"), "never by a path"),
        (root("persist"), "nobody writes it"),
        (root("system_a"), "NAME_{other}"),
        // written, but not with a root
        (root("boot"), "writes no rootfs to it"),
        (root("cache"), "writes no rootfs to it"),
        (root("system_{other}"), "install.step"),
        (
            format!("{sound}\n[[install.step]]\nwrite = \"boot\"\nto = \"boot_{{other}}\"\nvia = \"fastboot\"\n"),
            "[[install.step]]",
        ),
        (with("check = \"test -e /sbin/init\"\n", "check = \"test -e /mm/sbin/init\"\n"), "looks at /mm"),
    ];
    for (declaration, word) in cases {
        lab.declare(&declaration);
        let out = lab.plan();
        let said = stderr(&out);
        assert_eq!(out.status.code(), Some(2), "{word}: {said}");
        assert!(said.contains(word), "no `{word}` in: {said}");
    }
}

/// A plan changed by hand to name a device node, a slot or another thing to do is refused where it is read.
#[test]
fn a_root_plan_changed_by_hand_is_refused_at_read() {
    let lab = lab("root-by-hand");
    let made = root_plan(&lab);
    for (from, to, word) in [
        (
            "partition = \"userdata\"",
            "partition = \"/dev/sda16\"",
            "never by a path",
        ),
        (
            "partition = \"userdata\"",
            "partition = \"system_{other}\"",
            "slot",
        ),
        (
            "write = \"boot\"",
            "write = \"boot\"\nbinds = [\"proc\"]",
            "binds",
        ),
    ] {
        let changed = made.replacen(from, to, 1);
        assert_ne!(changed, made, "the plan has no `{from}`");
        let e = install::read(&changed).err().expect("refused");
        assert!(e.contains(word), "no `{word}` in: {e}");
    }
    let (before, rest) = made
        .split_once("[install.root_connection]")
        .expect("the root's ssh");
    let after = rest.split_once("\n\n").expect("its end").1;
    let e = install::read(&format!("{before}{after}"))
        .err()
        .expect("refused");
    assert!(e.contains("root_connection"), "{e}");
}
