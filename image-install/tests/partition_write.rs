//! A finished image gets onto a phone without slots: `[install.partition_write]`, its images written to partitions
//! named by their partlabel by a writer started from memory, one partition a run, and read back (item
//! osfact-writes-a-phone-without-slots; surya-lab item surya-write-read-back and procedures/first-write.md). What is
//! refused, what is said and what each partition reads as after every step, on the stand-in of tests/common/disk.rs;
//! the same writes on a machine's real disks are tests/partition_write_vm.rs.
//!
//! Every plan here is `image-install plan`'s, from surya's declaration with the table it would add; tests/common/write.rs
//! names where each value comes from. The stand-in's partitions are surya's read-off: `boot` sde46 and `userdata`
//! sda16, each of its size there.

mod common;

use common::disk::{hex_sha256, Disk, Faults, Holds, Leaves, Stand};
use common::write::{
    boot_image, pattern, root_image, Lab, BOOT, IMAGE, MIB, SURYA, USERDATA, WAY_BACK,
};
use image_install::install;
use std::io::Write;
use std::process::{Command, Output};
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

/// A lease written every second, so a hold that ends by the device going quiet ends soon.
fn surya() -> String {
    let quick = SURYA.replacen(
        "period = 10\nhard_limit = 4500",
        "period = 1\nhard_limit = 4500",
        1,
    );
    assert_ne!(quick, SURYA, "surya's [install.lease.surya-root] moved");
    quick
}

/// Two and a half MiB: a first MiB and more behind it.
fn rootfs() -> Vec<u8> {
    root_image(0x5eed_0001, 2 * MIB + MIB / 2 + 777, "debian")
}

fn boot_bytes() -> Vec<u8> {
    boot_image(0x5eed_0002, MIB + 5)
}

/// What the old system has on a partition, as far as these tests ask: something that reads as an image of its kind.
fn old_boot() -> Vec<u8> {
    boot_image(0x01d, 2 * MIB)
}

fn old_root() -> Vec<u8> {
    root_image(0x01d0, 3 * MIB, "pmOS_root")
}

/// A lab with surya's declaration, its write table and its images.
fn lab(name: &str) -> Lab {
    lab_with(name, |declaration| declaration)
}

fn lab_with(name: &str, change: impl Fn(String) -> String) -> Lab {
    let lab = Lab::new(name);
    lab.declare(&change(format!("{}{}", surya(), lab.table(9001))));
    lab.images(&rootfs(), &boot_bytes());
    lab
}

fn plan(lab: &Lab) -> install::Plan {
    install::read(&lab.write_plan()).expect("the plan reads")
}

/// surya's phone with the old system on it, its two partitions watched.
fn phone() -> Stand {
    let mut stand = Stand::surya();
    stand.watch("boot", old_boot(), boot_bytes(), (0, b"ANDROID!"));
    stand.watch("userdata", old_root(), rootfs(), (1080, &[0x53, 0xef]));
    stand
}

fn faulty(faults: Faults) -> Stand {
    let mut stand = phone();
    stand.faults = faults;
    stand
}

fn run(lab: &Lab, partition: &str, stand: &mut Stand) -> Result<(), String> {
    install::run_partition(&plan(lab), partition, stand, &mut |_| {})
}

/// `boot` written first, as surya's order has it.
fn booted(lab: &Lab) -> Stand {
    let mut stand = phone();
    run(lab, "boot", &mut stand).expect("boot is written");
    stand.ops.clear();
    stand.seen.clear();
    stand
}

fn contains_all(said: &str, words: &[&str]) {
    for word in words {
        assert!(said.contains(word), "no `{word}` in: {said}");
    }
}

fn stderr(out: &Output) -> String {
    String::from_utf8_lossy(&out.stderr).into_owned()
}

fn stdout(out: &Output) -> String {
    String::from_utf8_lossy(&out.stdout).into_owned()
}

fn image_install(args: &[&str], plan: &str) -> Output {
    Command::new(env!("CARGO_BIN_EXE_image-install"))
        .args(args)
        .arg("--plan")
        .arg(plan)
        .env("PATH", "/nowhere")
        .env("XIAOMI_SURYA_SERIAL", "no-such-phone")
        .output()
        .expect("image-install runs")
}

#[test]
fn the_plan_boots_the_writer_keeps_its_lease_and_writes_the_sets_images_boot_first() {
    let lab = lab("plan");
    let made = plan(&lab).install;
    let written = made.partition_write.expect("the plan writes");
    let pairs: Vec<(&str, String, u64)> = written
        .partition
        .iter()
        .map(|p| (p.write(), p.partlabel().to_string(), p.size()))
        .collect();
    assert_eq!(
        pairs,
        [
            ("boot", "boot".to_string(), BOOT),
            ("rootfs", "userdata".to_string(), USERDATA)
        ]
    );
    let files: Vec<(&str, &str)> = made
        .image
        .iter()
        .map(|m| (m.name.as_str(), m.file.as_str()))
        .collect();
    assert_eq!(
        files,
        [
            ("writer", lab.file("writer.img").as_str()),
            ("boot", lab.file("boot.img").as_str()),
            ("rootfs", lab.file("rootfs.img").as_str()),
        ]
    );
    assert_eq!(made.step[0].write, "writer");
    assert_eq!(made.after, install::After::Stay);
    // the lease named by the writer, whatever the set's image is called
    let lease = made.lease.expect("a lease");
    assert_eq!(
        (lease.path.as_str(), lease.hard_limit),
        ("/run/surya/lease", 4500),
        "surya's [install.lease.{IMAGE}]"
    );
    // and a start from memory still writes nothing: install.toml has no write
    let ram = std::fs::read_to_string(lab.dir.join("install.toml")).unwrap();
    assert!(!ram.contains("partition_write"), "{ram}");
}

#[test]
fn a_plan_that_writes_the_writers_own_image_is_refused() {
    let lab = Lab::new("writer-written");
    lab.declare(&format!("{}{}", surya(), lab.table(9001)));
    let writer = std::fs::read(lab.dir.join("writer.img")).unwrap();
    lab.images(&rootfs(), &writer);
    let out = lab.plan();
    assert_eq!(out.status.code(), Some(2), "{}", stderr(&out));
    contains_all(&stderr(&out), &["writer's own image", "boot"]);
    // a refusal of this plan names this plan's file
    contains_all(&stderr(&out), &["refuses this install-write.toml:"]);
    assert!(!lab.dir.join("install-write.toml").exists());
}

/// The sources of the labels nobody writes, in partlabel.rs: surya-lab's read-off list (persist, modemst1, modemst2,
/// fsg, fsc), google-walleye-lab boot-chain.toml `[boot_chain] ab_stems` and surya's own partition table. Here: that
/// a declaration which allows one is still refused; the whole table is the next test's.
#[test]
fn only_a_listed_partition_that_is_written_at_all_can_be_declared() {
    for never in ["persist", "modemst1", "xbl_config", "tzbak", "aop", "modem"] {
        let lab = lab("never-written");
        let allowed = format!("allow = [\"boot\", \"userdata\", \"{never}\"]");
        let text = format!("{}{}", surya(), lab.table(9001))
            .replace("allow = [\"boot\", \"userdata\"]", &allowed)
            .replace(
                "partlabel = \"userdata\"",
                &format!("partlabel = \"{never}\""),
            );
        lab.declare(&text);
        let out = lab.plan();
        assert_eq!(out.status.code(), Some(2), "{never}: {}", stderr(&out));
        contains_all(&stderr(&out), &["nobody writes it", never]);
    }
}

/// The declaration's sum says the declaration is the one the plan was made from, not that the plan is: a plan changed
/// by hand to write another partition, or to keep another lease, is refused where it would be run.
#[test]
fn a_plan_of_writes_that_does_not_say_what_its_declaration_says_is_refused() {
    let lab = lab("hand-changed");
    let made = lab.write_plan();
    for (from, to, table) in [
        // wherever the plan names it: the allow-list, the partition and the way back's file
        ("\"userdata\"", "\"super\"", "[install.partition_write]"),
        ("hard_limit = 4500", "hard_limit = 9999", "[install.lease]"),
        (
            "address = \"172.16.44.1\"",
            "address = \"172.16.44.2\"",
            "[install.connection]",
        ),
        // another phone's, and a way back said to be confirmed by anything
        (
            "device = \"xiaomi-surya\"",
            "device = \"google-walleye\"",
            "[install.device]",
        ),
        (
            "serial_env = \"XIAOMI_SURYA_SERIAL\"",
            "serial_env = \"WALLEYE_SERIAL\"",
            "[install.serial_env]",
        ),
        ("\"find\"", "\"devices\"", "[install.way_back]"),
    ] {
        assert!(made.contains(from), "the plan has no `{from}`:\n{made}");
        let text = made.replace(from, to);

        std::fs::write(lab.dir.join("changed.toml"), text).unwrap();
        for args in [
            &["check"][..],
            &["run", "now", "--dry-run"],
            &["run", "now", "--partition", "boot"],
        ] {
            let out = image_install(args, &lab.file("changed.toml"));
            assert_eq!(out.status.code(), Some(2), "{args:?}: {}", stdout(&out));
            contains_all(&stderr(&out), &[table, "is not what the declaration makes"]);
        }
    }
    assert!(!lab.dir.join("install.log").exists(), "a run began");
}

/// The second guard beside the allow-list, against surya's own partition table: of its 75 names these, and no other,
/// are ones a declaration could allow. None of them is boot chain, radio or calibration by the sources partlabel.rs
/// names; a name added to surya's table or dropped from the never-written list is seen here.
#[test]
fn of_surya_s_partition_table_only_these_can_ever_be_declared() {
    let table = include_str!("fixtures/surya-present/by-name.txt");
    let names: Vec<&str> = table
        .lines()
        .filter_map(|l| l.split_once(" -> "))
        .filter_map(|(before, _)| before.split_whitespace().last())
        .collect();
    assert_eq!(names.len(), 75, "the captured table");
    let can: Vec<&str> = names
        .into_iter()
        .filter(|n| image_install::partlabel::Partlabel::parse(n).is_ok())
        .collect();
    assert_eq!(
        can.join(" "),
        "ALIGN_TO_128K_1 ALIGN_TO_128K_2 boot cache catecontentfv catefv cateloader cust dip dtbo exaid ffu frp gsort logdump logfs metadata minidump misc recovery splash super userdata vbmeta vbmeta_system"
    );
}

#[test]
fn a_declaration_no_write_can_be_made_from_is_refused_naming_why() {
    let lab = Lab::new("refused");
    lab.images(&rootfs(), &boot_bytes());
    let table = lab.table(9001);
    let sound = format!("{}{table}", surya());
    let with = |from: &str, to: &str| {
        assert!(sound.contains(from), "the declaration has no `{from}`");
        sound.replace(from, to)
    };
    let label = |to: &str| with("partlabel = \"userdata\"", &format!("partlabel = {to:?}"));
    let cases = [
        (label("/dev/sda16"), "never by a path"),
        (label("/dev/disk/by-partlabel/userdata"), "never by a path"),
        (label("userdata;reboot"), "never by a path"),
        (label("user data"), "never by a path"),
        // a slot's partition is written by [[install.step]], which never writes the running slot
        (label("boot_a"), "boot_a"),
        (label("boot"), "twice"),
        (label("cache"), "not on the list `allow`"),
        (with("write = \"rootfs\"", "write = \"root\""), "tar+gzip"),
        (with("write = \"rootfs\"", "write = \"vendor\""), "vendor"),
        (with(&format!("\nsize = {BOOT}"), "\nsize = 512"), "under 1 MiB"),
        (with("lease = \"surya-root\"", "lease = \"no-such\""), "without a lease"),
        (with("port = 9001\nsend_wait", "port = 23\nsend_wait"), "shell_port"),
        (with("port = 9001\nsend_wait", "port = 22\nsend_wait"), "root_connection"),
        (with("send_wait = 300", "send_wait = 0"), "send_wait"),
        // each way back file says which partition it puts back, and each partition written has one or says none
        (
            with(", partlabel = \"boot\" },", " },"),
            "missing field `partlabel`",
        ),
        (
            with("partlabel = \"boot\" },", "partlabel = \"super\" },"),
            "which is not written",
        ),
        (
            with("partlabel = \"userdata\" },", "partlabel = \"boot\" },"),
            "no file of way_back_files puts it back",
        ),
        (
            with("discard = true\n", "discard = true\nnothing_puts_it_back = true\n"),
            "says nothing_puts_it_back",
        ),
        // a root's image is found by its label: it is declared and held to it
        (
            with("ext4_label = \"debian\"\n", ""),
            "declares no ext4_label",
        ),
        (with("stall_wait = 60", "stall_wait = 0"), "stall_wait"),
        (
            with("ready_log = \"lpoco-lease-petter: GUARDED: \"", "ready_log = \"\""),
            "ready_log",
        ),
        // a write runs no line of the lab's: there is no receiver to declare
        (
            with("port = 9001\nsend_wait", "port = 9001\nreceive = \"nc -l -p 9001\"\nsend_wait"),
            "unknown field `receive`",
        ),
        // the lease writes a number into the file it names: in a plan of writes, a file in RAM
        (with("path = \"/run/surya/lease\"", "path = \"/dev/sda2\""), "under /run or /tmp"),
        (with("path = \"/run/surya/lease\"", "path = \"//dev/sda2\""), "under /run or /tmp"),
        (with("path = \"/run/surya/lease\"", "path = \"/run/../dev/sda2\""), "under /run or /tmp"),
        (
            format!("{sound}\n[[install.step]]\nwrite = \"boot\"\nto = \"boot_{{other}}\"\nvia = \"fastboot\"\n"),
            "[[install.step]]",
        ),
    ];
    for (declaration, word) in cases {
        lab.declare(&declaration);
        let out = lab.plan();
        let said = stderr(&out);
        assert_eq!(out.status.code(), Some(2), "{word}: {said}");
        assert!(said.contains(word), "no `{word}` in: {said}");
        assert!(!lab.dir.join("install-write.toml").exists(), "{word}");
    }
    let (before, rest) = table.split_once("way_back_files = [").expect("the list");
    let after = rest.split_once("]\n").expect("its end").1;
    for files in ["way_back_files = []\n", ""] {
        lab.declare(&format!("{}{before}{files}{after}", surya()));
        let out = lab.plan();
        assert_eq!(out.status.code(), Some(2), "{}", stderr(&out));
        contains_all(&stderr(&out), &["way_back_files"]);
    }
}

#[test]
fn a_plan_made_or_changed_by_hand_is_refused_at_read() {
    let lab = lab("by-hand");
    let made = lab.write_plan();
    let writer_sum = made
        .split_once("name = \"writer\"")
        .and_then(|(_, rest)| rest.split_once("sha256 = \""))
        .map(|(_, rest)| rest[..64].to_string())
        .expect("the writer's sum");
    for (from, to, word) in [
        (
            "partlabel = \"userdata\"",
            "partlabel = \"/dev/sda16\"",
            "never by a path",
        ),
        (
            "partlabel = \"userdata\"",
            "partlabel = \"persist\"",
            "nobody writes it",
        ),
        (
            "serial_env = ",
            "after = \"way-back\"\nserial_env = ",
            "after",
        ),
        ("port = 9001\n", "port = 23\n", "shell_port"),
        (
            "command = \"sync; echo b > /proc/sysrq-trigger\"",
            "command = \"cd /dev && dd of=sda2\"",
            "no other line",
        ),
        (
            "write = \"writer\"",
            "write = \"boot\"",
            "the image `writer`",
        ),
        (writer_sum.as_str(), &"0".repeat(64), "not that file"),
    ] {
        let changed = made.replacen(from, to, 1);
        assert_ne!(changed, made, "the plan has no `{from}`");
        let e = install::read(&changed).err().expect("refused");
        assert!(e.contains(word), "no `{word}` in: {e}");
    }
    let (before, rest) = made.split_once("[install.lease]").expect("the lease");
    let after = rest.split_once("\n\n").expect("its end").1;
    let e = install::read(&format!("{before}{after}"))
        .err()
        .expect("refused");
    assert!(e.contains("needs a lease"), "{e}");
}

/// The text is one quoted word of the line: run by this host's `sh` over that text, it holds, and nothing in it runs.
#[test]
fn the_ready_line_says_a_text_with_quotes_and_a_command_as_a_literal() {
    let text = "a' $(touch ran) \"b\" ;";
    let lab = lab_with("ready-quoted", |d| {
        d.replace(
            "ready_log = \"lpoco-lease-petter: GUARDED: \"",
            &format!("ready_log = {}", toml::Value::from(text)),
        )
    });
    let listed = install::commands_for(&plan(&lab), Some("boot")).expect("commands");
    let line = listed
        .iter()
        .find_map(|l| l.strip_prefix("on the device: dmesg "))
        .expect("the ready line");
    std::fs::write(lab.dir.join("log"), format!("x {text} y\n")).unwrap();
    let ran = Command::new("sh")
        .args(["-c", &format!("dmesg() {{ cat log; }}; dmesg {line}")])
        .current_dir(&lab.dir)
        .status()
        .expect("sh runs");
    assert!(ran.success(), "the line did not find its text: {line}");
    assert!(!lab.dir.join("ran").exists(), "a command in the text ran");
}

#[test]
fn check_of_the_declaration_refuses_a_write_no_plan_can_be_made_of() {
    let lab = Lab::new("check-device");
    let sound = format!("{}{}", surya(), lab.table(9001));
    let check = |declaration: &str| {
        lab.declare(declaration);
        Command::new(env!("CARGO_BIN_EXE_image-install"))
            .args(["check", "--device"])
            .arg(lab.dir.join("device.toml"))
            .output()
            .expect("image-install runs")
    };
    let out = check(&sound);
    assert!(out.status.success(), "{}", stderr(&out));
    let out = check(&sound.replace("write = \"rootfs\"", "write = \"vendor\""));
    assert!(!out.status.success());
    contains_all(&stderr(&out), &["vendor"]);
}

/// Overwriting cannot be undone, so a plan of writes is run or passed by `check` only where its declaration is read
/// again: not there, or not named, is a refusal, not a word.
#[test]
fn a_plan_of_writes_whose_declaration_cannot_be_read_again_is_refused() {
    let lab = lab("declaration");
    let made = lab.write_plan();
    let file = lab.file("install-write.toml");
    let out = image_install(&["check"], &file);
    assert!(out.status.success(), "{}", stderr(&out));

    let changed = format!("{}{}", surya(), lab.table(9001))
        .replace(&format!("\nsize = {BOOT}"), "\nsize = 1048576");
    lab.declare(&changed);
    for args in [&["check"][..], &["run", "now", "--partition", "boot"]] {
        let out = image_install(args, &file);
        assert_eq!(out.status.code(), Some(2), "{args:?}");
        contains_all(&stderr(&out), &["reads differently", "make the plan again"]);
    }
    assert!(!lab.dir.join("install.log").exists(), "a run began");

    std::fs::remove_file(lab.dir.join("device.toml")).unwrap();
    let (before, rest) = made.split_once("[install.declaration]").expect("named");
    let bare = format!("{before}{}", rest.split_once("\n\n").expect("its end").1);
    std::fs::write(lab.dir.join("bare.toml"), bare).unwrap();
    for plan in [file.clone(), lab.file("bare.toml")] {
        for args in [
            &["check"][..],
            &["run", "now", "--dry-run"],
            &["run", "now", "--partition", "boot"],
        ] {
            let out = image_install(args, &plan);
            assert_eq!(
                out.status.code(),
                Some(2),
                "{args:?} {plan}: {}",
                stdout(&out)
            );
            contains_all(&stderr(&out), &["only where its declaration is read again"]);
        }
    }
}

#[test]
fn check_of_the_plan_reads_the_way_back_s_files_the_writer_and_the_images() {
    let lab = lab("check-plan");
    lab.write_plan();
    let file = lab.file("install-write.toml");
    for name in [WAY_BACK[0], "writer.img", "rootfs.img"] {
        let kept = std::fs::read(lab.dir.join(name)).unwrap();
        std::fs::write(lab.dir.join(name), "another file").unwrap();
        let out = image_install(&["check"], &file);
        assert_eq!(out.status.code(), Some(2), "{name}");
        contains_all(&stderr(&out), &[name, "sha256"]);
        std::fs::write(lab.dir.join(name), kept).unwrap();
    }
}

#[test]
fn a_run_writes_the_one_partition_it_names() {
    let lab = lab("one-by-name");
    lab.write_plan();
    let file = lab.file("install-write.toml");
    let out = image_install(&["run", "now"], &file);
    assert_eq!(out.status.code(), Some(2), "{}", stdout(&out));
    contains_all(
        &stderr(&out),
        &["one partition a run", "boot, userdata, in this order"],
    );
    let out = image_install(
        &["run", "now", "--dry-run", "--partition", "recovery"],
        &file,
    );
    assert_eq!(out.status.code(), Some(2));
    contains_all(&stderr(&out), &["no partition named \"recovery\""]);
    let listed = stdout(&image_install(&["run", "now", "--dry-run"], &file));
    let (boot, userdata) = (
        listed.find("with --partition boot:").expect("boot"),
        listed.find("with --partition userdata:").expect("userdata"),
    );
    assert!(boot < userdata, "{listed}");
    let only = stdout(&image_install(
        &["run", "now", "--dry-run", "--partition", "boot"],
        &file,
    ));
    assert!(!only.contains("PARTNAME=userdata"), "{only}");

    let mut stand = phone();
    let e = install::run(&plan(&lab), &mut stand, &mut |_| {}).expect_err("no name");
    assert!(e.contains("--partition"), "{e}");
    assert!(stand.ops.is_empty(), "{}", stand.said());
    run(&lab, "boot", &mut stand).expect("boot");
    assert_eq!(stand.seen["userdata"], [Holds::Old], "{}", stand.said());
}

/// The dry run is the run's own procedure written down: its lines, with each partition's node, are the lines sent.
#[test]
fn the_dry_run_lists_every_line_a_run_sends_in_order() {
    let lab = lab("dry-run");
    let made = plan(&lab);
    let mut stand = phone();
    for (partition, node) in [("boot", "/dev/sde46"), ("userdata", "/dev/sda16")] {
        stand.ops.clear();
        run(&lab, partition, &mut stand).expect("written");
        let listed = install::commands_for(&made, Some(partition)).expect("commands");
        let said: Vec<String> = listed
            .iter()
            .filter(|l| l.starts_with("on the device: ") || l.starts_with("send "))
            .map(|l| {
                l.replace("on the device: ", "shell ")
                    .replace("{boot}", "/dev/sde46")
                    .replace("{userdata}", node)
            })
            .collect();
        let sent: Vec<String> = stand
            .ops
            .iter()
            .filter(|o| o.starts_with("shell ") || o.starts_with("send "))
            .cloned()
            .collect();
        assert_eq!(said, sent, "{partition}");
        contains_all(
            &listed.join("\n"),
            &[
                "on the lab machine: the way back's",
                "on the lab machine: the writer's",
                "from here on the storage changes",
                "once the storage changed, a failure takes nothing back",
            ],
        );
        // busybox's line editing keeps 1023 characters of a line
        assert!(sent.iter().all(|l| l.len() < 1000), "a line is too long");
    }
}

#[test]
fn boot_is_written_and_read_back_and_the_device_left_in_the_writer() {
    let lab = lab("boot-written");
    let mut stand = phone();
    run(&lab, "boot", &mut stand).expect("the run");
    let image = boot_bytes();
    assert_eq!(stand.disk("boot").read(0, image.len() as u64), image);
    assert_eq!(stand.seen["userdata"], [Holds::Old]);
    assert!(!stand.was_taken_back(), "{}", stand.said());
    assert!(
        !stand.said().contains("blkid"),
        "boot declares no filesystem"
    );
}

#[test]
fn userdata_is_written_only_once_boot_holds_its_image() {
    let lab = lab("order");
    let mut stand = phone();
    let e = run(&lab, "userdata", &mut stand).expect_err("boot holds the old image");
    contains_all(
        &e,
        &[
            "declared before userdata",
            "does not hold the plan's image (write it first, by its name)",
            "nothing was written by this run",
            // the restart starts what the storage holds: the earlier partition's way back is named
            "written by earlier runs where they passed: boot",
            &lab.file(WAY_BACK[0]),
        ],
    );
    assert!(!stand.touched(), "{}", stand.said());
    assert!(stand.was_taken_back(), "{}", stand.said());

    let mut stand = booted(&lab);
    run(&lab, "userdata", &mut stand).expect("after boot");
    let image = rootfs();
    assert_eq!(stand.disk("userdata").read(0, image.len() as u64), image);
    assert_eq!(stand.seen["boot"], [Holds::New]);
    contains_all(
        &stand.said(),
        &["blkdiscard /dev/sda16", "blkid /dev/sda16"],
    );
    // nothing on it names an image any more when the discard begins
    let at = |word: &str| stand.ops.iter().position(|o| o.contains(word));
    assert!(
        at("of=/dev/sda16 bs=1048576 count=1") < at("blkdiscard /dev/sda16"),
        "{}",
        stand.said()
    );

    assert!(
        !stand.said().contains("blkdiscard /dev/sde46"),
        "boot declares no discard"
    );
}

/// The state after every step a partition can be left in by a write ended there: its old content, nothing that reads
/// as an image, or the new image - in that order and no other.
#[test]
fn a_partition_reads_as_a_whole_image_or_none_after_every_step() {
    let lab = lab("whole-or-none");
    let mut stand = phone();
    run(&lab, "boot", &mut stand).expect("boot");
    assert_eq!(
        stand.seen["boot"],
        [Holds::Old, Holds::Nothing, Holds::New],
        "{}",
        stand.said()
    );
    stand.seen.clear();
    run(&lab, "userdata", &mut stand).expect("userdata");
    assert_eq!(
        stand.seen["userdata"],
        [Holds::Old, Holds::Nothing, Holds::New],
        "{}",
        stand.said()
    );
}

#[test]
fn every_read_back_follows_a_flush_of_what_was_written_and_a_failed_fsync_is_a_failed_write() {
    let lab = lab("flush");
    let mut stand = booted(&lab);
    run(&lab, "userdata", &mut stand).expect("userdata");
    for node in ["/dev/sda16", "/dev/sde46"] {
        let (mut flushed, mut read) = (false, 0);
        for op in &stand.ops {
            if op.contains(&format!("of={node} ")) {
                flushed = false;
            }
            if op.ends_with(&format!("fsync {node} && blockdev --flushbufs {node}")) {
                flushed = true;
            }
            if op.contains(node) && op.contains("| sha256sum") {
                assert!(
                    flushed,
                    "read back with no flush since the last write: {op}\n{}",
                    stand.said()
                );
                read += 1;
            }
        }
        assert!(read > 0, "{node} was not read back: {}", stand.said());
    }
    // a node that cannot be flushed is found out before anything is cleared
    let mut stand = faulty(Faults {
        fsync_fails: true,
        ..Faults::default()
    });
    let e = run(&lab, "boot", &mut stand).expect_err("fsync fails");
    contains_all(
        &e,
        &[
            "fsync /dev/sde46",
            "ended with status 1",
            "nothing was written",
        ],
    );
    assert!(!stand.touched(), "{}", stand.said());
}

#[test]
fn a_busybox_without_blkdiscard_is_said_and_both_ends_are_still_cleared() {
    let lab = lab("no-discard");
    let mut stand = booted(&lab);
    stand.faults.no_blkdiscard = true;
    let tail = vec![0xaa; MIB];
    stand.disk("userdata").write(USERDATA - MIB as u64, &tail);
    let mut told = Vec::new();
    install::run_partition(&plan(&lab), "userdata", &mut stand, &mut |l| {
        told.push(l.to_string())
    })
    .expect("written");
    contains_all(
        &told.join("\n"),
        &["could not be discarded", "blkdiscard: not found"],
    );
    assert_eq!(
        stand
            .disk("userdata")
            .read(USERDATA - MIB as u64, MIB as u64),
        vec![0; MIB]
    );
}

/// Refused on the lab machine, before anything: the image is not the filesystem its partition is declared to get.
#[test]
fn an_image_that_is_not_the_labelled_ext4_is_refused_before_anything() {
    for (name, image) in [
        ("other-label", root_image(1, 2 * MIB, "pmOS_root")),
        ("no-ext4", pattern(2, 2 * MIB)),
    ] {
        let lab = Lab::new(name);
        lab.declare(&format!("{}{}", surya(), lab.table(9001)));
        lab.images(&image, &boot_bytes());
        let mut stand = phone();
        let e = run(&lab, "boot", &mut stand).expect_err("refused");
        contains_all(&e, &["labelled \"debian\"", "userdata"]);
        assert!(stand.ops.is_empty(), "{}", stand.said());
    }
}

#[test]
fn a_blkid_that_says_otherwise_after_the_read_back_fails_the_write() {
    let lab = lab("blkid");
    for (label, kind) in [(Some("cache"), None), (None, Some("ext2"))] {
        let mut stand = booted(&lab);
        stand.faults.blkid_label = label;
        stand.faults.blkid_type = kind;
        stand.uptimes = vec![100, 4400];
        let e = run(&lab, "userdata", &mut stand).expect_err("another label or type");
        contains_all(
            &e,
            &[
                "does not say one ext4 filesystem labelled \"debian\"",
                "userdata holds the image, read back equal, and is not proven",
            ],
        );
    }
}

/// surya's harness: a write cut after the first MiB and before the read-back ended leaves the image whole. What is
/// said of it is neither success nor that it holds no image.
#[test]
fn a_whole_partition_whose_read_back_did_not_end_is_said_written_and_not_proven() {
    let lab = lab("written-unproven");
    let image = rootfs();
    let sum = hex_sha256(&image);
    let cases: [(Faults, &[&str]); 2] = [
        (
            Faults {
                read_back_unheard: Some("/dev/sda16"),
                ..Faults::default()
            },
            &[
                "userdata is written whole and not proven: the write completed, the read-back did not",
                "read it back on the device: `fsync /dev/sda16 && blockdev --flushbufs /dev/sda16 && [ -b /dev/sda16 ] && head -c",
                &sum,
                "PARTNAME=userdata",
            ],
        ),
        (
            Faults {
                first_block_unheard: true,
                ..Faults::default()
            },
            &[
                "the line that writes its first block was sent and its end not heard",
                "either nothing that reads as an image or the whole image",
                &sum,
            ],
        ),
    ];
    for (faults, words) in cases {
        let mut stand = booted(&lab);
        stand.faults = faults;
        stand.uptimes = vec![100, 4400];
        let e = run(&lab, "userdata", &mut stand).expect_err("not read back");
        contains_all(&e, words);
        assert!(!e.contains("holds no image or part of one"), "{e}");
        assert!(!e.contains("written and read back"), "{e}");
        assert!(!e.contains("the phone stopped answering"), "{e}");
        assert!(!stand.was_taken_back(), "{}", stand.said());
        // it is whole, as said
        assert_eq!(stand.disk("userdata").read(0, image.len() as u64), image);
    }
}

/// A failure the device says once the first block is written - another sum read back, or a flush that fails - clears
/// that block again, so no restart boots a header over bytes that are not proven; where the clearing fails too, it
/// is said.
#[test]
fn a_read_back_or_flush_the_device_fails_clears_the_first_block_again() {
    let lab = lab("cleared-again");
    let cases: [(Faults, &str, bool); 3] = [
        (
            Faults {
                read_back_differs: Some("/dev/sde46"),
                ..Faults::default()
            },
            "boot's header is cleared again: it holds no image",
            true,
        ),
        (
            Faults {
                flush_fails_once_written: 1,
                ..Faults::default()
            },
            "boot's header is cleared again: it holds no image",
            true,
        ),
        // the flush after the clearing fails as well
        (
            Faults {
                flush_fails_once_written: 2,
                ..Faults::default()
            },
            "clearing its first block failed too",
            false,
        ),
    ];
    for (faults, words, cleared) in cases {
        let mut stand = phone();
        stand.faults = faults;
        stand.uptimes = vec![100, 4400];
        let e = run(&lab, "boot", &mut stand).expect_err("not proven");
        contains_all(&e, &["boot is not proven", words]);
        assert!(!e.contains("holds no image or part of one"), "{e}");
        assert!(!stand.was_taken_back(), "{}", stand.said());
        if cleared {
            assert_eq!(
                stand.disk("boot").read(0, 4096),
                vec![0; 4096],
                "{}",
                stand.said()
            );
        }
    }
}

/// The first MiB but its first block is read back before that block is written: where it reads otherwise, the block
/// is never written.
#[test]
fn the_rest_of_the_first_mib_is_read_back_before_the_first_block_is_written() {
    let lab = lab("body");
    let mut stand = booted(&lab);
    stand.faults.body_reads_otherwise = Some("/dev/sda16");
    stand.uptimes = vec![100, 4400];
    let e = run(&lab, "userdata", &mut stand).expect_err("reads otherwise");
    contains_all(
        &e,
        &[
            "the first MiB behind its first block",
            "userdata is not proven: it holds no image or part of one",
        ],
    );
    assert!(
        !stand
            .ops
            .iter()
            .any(|o| o.contains("of=/dev/sda16 bs=4096 count=1 ") && o.contains("write.head")),
        "{}",
        stand.said()
    );
    assert_eq!(stand.disk("userdata").read(0, 4096), vec![0; 4096]);
}

/// A clearing cut short leaves no old header over blocks already cleared: the first block is cleared by itself.
#[test]
fn a_clearing_cut_short_leaves_no_old_header() {
    let lab = lab("clear-cut");
    let mut stand = phone();
    stand.faults.clear_cut = true;
    stand.uptimes = vec![100, 4400];
    let e = run(&lab, "boot", &mut stand).expect_err("cut");
    contains_all(&e, &["boot is not proven", "did not end in time"]);
    // watched: old, or nothing - never part of an image behind a good start
    assert_eq!(
        stand.seen["boot"].last(),
        Some(&Holds::Nothing),
        "{}",
        stand.said()
    );
}

/// An independent review: an empty boot.img, or any file named as the boot image, was written and said written and
/// read back. An image is more than the block written last, and `boot`'s is an Android boot image.
#[test]
fn a_boot_image_that_is_none_is_refused_before_anything() {
    for (name, boot, word) in [
        (
            "empty-boot",
            Vec::new(),
            "0 bytes: no image of 4 KiB or less",
        ),
        ("short-boot", boot_image(1, 4096), "4096 bytes: no image"),
        ("not-boot", pattern(2, MIB), "not an Android boot image"),
    ] {
        let lab = Lab::new(name);
        lab.declare(&format!("{}{}", surya(), lab.table(9001)));
        lab.images(&rootfs(), &boot);
        let mut stand = phone();
        let e = run(&lab, "boot", &mut stand).expect_err("refused");
        contains_all(&e, &["boot.img", word]);
        assert!(stand.ops.is_empty(), "{}", stand.said());
    }
}

/// The clearing of the first block again gets a `wait` of its own, not what the read-back left of the last one.
#[test]
fn the_first_block_is_cleared_again_with_a_wait_of_its_own() {
    let lab = lab_with("own-wait", |d| {
        let short = d.replacen(
            "stall_wait = 60\nwait = 300",
            "stall_wait = 60\nwait = 3",
            1,
        );
        assert_ne!(short, d);
        short
    });
    let mut stand = phone();
    stand.faults.read_back_differs = Some("/dev/sde46");
    stand.faults.read_back_slow = Some(Duration::from_millis(2500));
    stand.uptimes = vec![100, 4400];
    run(&lab, "boot", &mut stand).expect_err("reads otherwise");
    let again = stand
        .waits
        .iter()
        .rev()
        .find(|(line, _)| line.starts_with("dd if=/dev/zero of=/dev/sde46 bs=4096 count=1 "))
        .expect("cleared again");
    assert!(again.1 >= 2, "{} s left for it", again.1);
}

/// A first clearing the device refuses leaves what was there: it is not said that there is no image.
#[test]
fn a_clearing_the_device_refuses_is_not_said_to_leave_no_image() {
    let lab = lab("clear-refused");
    let mut stand = phone();
    stand.faults.clear_refused = true;
    stand.uptimes = vec![100, 4400];
    let e = run(&lab, "boot", &mut stand).expect_err("refused");
    contains_all(
        &e,
        &[
            "Read-only file system",
            "holds what it held or nothing that reads as an image",
        ],
    );
    assert!(!e.contains("holds no image or part of one"), "{e}");
    assert_eq!(stand.seen["boot"], [Holds::Old]);
}

/// One lost first write of the lease is followed by the next: the run waits for it, it does not take the phone to
/// have left.
#[test]
fn a_lost_first_write_of_the_lease_fails_no_good_write() {
    let lab = lab("first-lease");
    let mut stand = phone();
    stand.faults.first_lease_write_lost = true;
    run(&lab, "boot", &mut stand).expect("written");
}

/// After a send that failed, a receiver that never ends is waited for the few seconds that say, not the whole `wait`.
#[test]
fn after_a_failed_send_the_receiver_is_not_waited_for_the_whole_wait() {
    let lab = lab("failed-send");
    let mut stand = faulty(Faults {
        send_fails: true,
        receiver_never_ends: true,
        ..Faults::default()
    });
    stand.uptimes = vec![100, 4400];
    let began = Instant::now();
    let e = run(&lab, "boot", &mut stand).expect_err("the send failed");
    contains_all(&e, &["the connection was reset", "may still be writing"]);
    assert!(
        began.elapsed() < Duration::from_secs(60),
        "{:?}",
        began.elapsed()
    );
}

/// A later partition's run whose image from memory does not start restarts the device over what earlier runs wrote:
/// that is named, with what puts it back. The first partition's run has nothing before it to name.
#[test]
fn a_writer_that_does_not_start_names_what_earlier_runs_wrote() {
    let lab = lab("no-writer");
    for (label, named) in [("userdata", true), ("boot", false)] {
        let mut stand = faulty(Faults {
            boot_refused: true,
            ..Faults::default()
        });
        let e = run(&lab, label, &mut stand).expect_err("no writer");
        contains_all(
            &e,
            &["step 1 (boot the writer) failed", "nothing was written"],
        );
        assert_eq!(e.contains("written by earlier runs"), named, "{e}");
        assert_eq!(e.contains("u-boot.img"), named, "{e}");
    }
}

/// One look at the count of bytes that does not answer in time is asked again, as the status's is.
#[test]
fn a_slow_count_of_bytes_fails_no_good_write() {
    let lab = lab("slow-count");
    let mut stand = phone();
    stand.faults.slow_count = 2;
    run(&lab, "boot", &mut stand).expect("written");
}

/// What the write needs of the image from memory is asked before anything is cleared.
#[test]
fn a_tool_that_is_not_there_refuses_before_anything_changes() {
    let lab = lab("tool");
    for tool in [
        "fsync",
        "blockdev",
        "nc",
        "tee",
        "sha256sum",
        "mkfifo",
        "cat",
        "head with -c",
        "dd with iflag=fullblock",
    ] {
        let mut stand = phone();
        stand.faults.missing_tool = Some(tool);
        let e = run(&lab, "boot", &mut stand).expect_err(tool);
        contains_all(&e, &[&format!("NO {tool}"), "nothing was written"]);
        assert!(!stand.touched(), "{}", stand.said());
        assert!(stand.was_taken_back(), "{}", stand.said());
    }
}

/// surya's harness: an I/O error on userdata was said as "the receiver ended with status 1" alone. What the device's
/// tools said is said too, on one line and no longer than 300 characters, beside what is and is not proven. The words
/// are busybox `dd`'s on a failed write, and its count of records after it.
#[test]
fn a_receiver_that_fails_says_what_the_device_s_tools_said() {
    let lab = lab("receiver-error");
    let long: &'static str = Box::leak("x".repeat(1000).into_boxed_str());
    for (error, said) in [
        (
            "dd: error writing '/dev/sda16': I/O error\n0+0 records in\n",
            "the device said: \"dd: error writing '/dev/sda16': I/O error 0+0 records in\""
                .to_string(),
        ),
        (long, format!("the device said: \"{}\"", "x".repeat(300))),
    ] {
        let mut stand = booted(&lab);
        stand.faults.receiver_error = Some(error);
        stand.uptimes = vec![100, 4400];
        let e = run(&lab, "userdata", &mut stand).expect_err("an I/O error");
        contains_all(
            &e,
            &[
                "the receiver ended with status 1",
                &said,
                "userdata is not proven: it holds no image or part of one",
            ],
        );
        assert!(!e.contains(&"x".repeat(301)), "{e}");
    }
}

/// surya's harness: a phone that left while userdata was written was sat out for `send_wait` (300 s). The lease's
/// writes not being taken for `stall_wait` says it is gone, during the send and while the receiver's end is waited
/// for; the run says so at once, by name, and what is and is not proven.
#[test]
fn a_phone_that_leaves_during_the_write_is_said_to_by_name_within_stall_wait() {
    for leaves in [Leaves::InTheSend, Leaves::AfterTheSend] {
        let lab = lab_with("leaves", |d| {
            let quick = short_reach(d).replace("stall_wait = 60", "stall_wait = 15");
            assert!(quick.contains("stall_wait = 15"));
            quick
        });
        let mut stand = booted(&lab);
        stand.faults.leaves = Some(leaves);
        let began = Instant::now();
        let mut told = Vec::new();
        let e = install::run_partition(&plan(&lab), "userdata", &mut stand, &mut |l| {
            told.push(l.to_string())
        })
        .expect_err("gone");
        // a phone that left is not said to be where it was
        let holding = told
            .iter()
            .find(|l| l.starts_with("holding:"))
            .expect("held");
        contains_all(
            holding,
            &["whether the device is still in the image from memory is not known"],
        );
        assert!(!holding.contains("the device stays"), "{holding}");
        // soon after stall_wait's 15 s: a run that did not ask during the send, or while it waits for the receiver,
        // would take 60 s (the stand-in's send) or 300 (`wait`)
        assert!(
            began.elapsed() < Duration::from_secs(45),
            "{leaves:?}: {:?}",
            began.elapsed()
        );
        assert!(!e.contains("never asked"), "{e}");
        contains_all(
            &e,
            &[
                "the phone stopped answering",
                "s into the send of userdata (its lease has not been taken for",
                "userdata is not proven: it holds no image or part of one",
                "Written before and held: boot",
                "no restart is sent",
            ],
        );
        assert!(!e.contains("nothing was written"), "{e}");
        // the receiver's end was not heard because the phone left, not because a `wait` ran out
        assert!(!e.contains("of the send's end"), "{e}");
    }
}

/// One way the stand-in's phone differs from the declared one.
type Differs = Box<dyn Fn(&mut Stand)>;

/// Every partition of the run is looked up and checked before anything changes, the earlier one and the written one.
#[test]
fn a_partition_that_is_not_the_declared_one_is_refused_before_anything_is_written() {
    let lab = lab("not-the-one");
    let boot_sde = |stand: &mut Stand| stand.disks.retain(|d| d.name != "boot");
    let cases: Vec<(&str, Differs, Vec<&str>)> = vec![
        (
            "missing",
            Box::new(boot_sde),
            vec!["no partition is named boot"],
        ),
        (
            "size",
            Box::new(|s: &mut Stand| s.disk("boot").size -= 512),
            vec!["134217216", "134217728"],
        ),
        (
            "two",
            Box::new(|s: &mut Stand| s.disks.push(Disk::new("boot", "/dev/sdf46", BOOT))),
            vec!["2 partitions are named boot", "/dev/sde46", "/dev/sdf46"],
        ),
        // a prompt before the first answer's line hides neither of two partitions of one name
        (
            "two-behind-a-prompt",
            Box::new(|s: &mut Stand| {
                s.disks.push(Disk::new("boot", "/dev/sdf46", BOOT));
                s.faults.prompt = true;
            }),
            vec!["2 partitions are named boot", "/dev/sde46"],
        ),
        (
            "mounted",
            Box::new(|s: &mut Stand| s.faults.in_use = Some(("/dev/sde46", "1 0 0 0"))),
            vec!["is mounted"],
        ),
        (
            "held",
            Box::new(|s: &mut Stand| s.faults.in_use = Some(("/dev/sde46", "0 1 0 0"))),
            vec!["held by another device"],
        ),
        (
            "swap",
            Box::new(|s: &mut Stand| s.faults.in_use = Some(("/dev/sde46", "0 0 1 0"))),
            vec!["is a swap"],
        ),
        (
            "loop",
            Box::new(|s: &mut Stand| s.faults.in_use = Some(("/dev/sde46", "0 0 0 1"))),
            vec!["behind a loop device"],
        ),
        (
            "not-block",
            Box::new(|s: &mut Stand| s.faults.not_block = Some("/dev/sde46")),
            vec!["no block device"],
        ),
    ];
    for (name, change, words) in cases {
        let mut stand = phone();
        stand.watched.clear();
        change(&mut stand);
        let e = run(&lab, "boot", &mut stand).expect_err(name);
        contains_all(&e, &words);
        contains_all(&e, &["nothing was written"]);
        assert_eq!(stand.sent(), 0, "{name}: {}", stand.said());
        assert!(!stand.touched(), "{name}: {}", stand.said());
        assert!(stand.was_taken_back(), "{name}: {}", stand.said());
    }
}

/// The node is looked up again just before the clearing: a label that now names another node is refused.
#[test]
fn a_partition_that_moves_between_the_looks_is_refused() {
    let lab = lab("moves");
    let mut stand = faulty(Faults {
        moves: Some(("boot", "/dev/sdf46")),
        ..Faults::default()
    });
    stand.disks.push(Disk::new("other", "/dev/sdf46", BOOT));
    let e = run(&lab, "boot", &mut stand).expect_err("it moved");
    contains_all(
        &e,
        &[
            "was /dev/sde46 and is now /dev/sdf46",
            "nothing was written",
        ],
    );
    assert!(!stand.touched(), "{}", stand.said());
}

#[test]
fn a_node_the_device_says_that_is_no_node_s_name_is_refused_before_anything_is_sent() {
    let lab = lab("node-name");
    for node in [
        "/dev/sde46;reboot",
        "/dev/sde46/../sda2",
        "/dev/$(cat)",
        "/sde46",
    ] {
        let mut stand = Stand::surya();
        stand.disk("boot").node = node;
        let e = run(&lab, "boot", &mut stand).expect_err(node);
        assert!(e.contains("not a device node's name"), "{e}");
        assert_eq!(stand.sent(), 0, "{}", stand.said());
    }
}

/// The gate to a first write (docs decision 2026-12-23-the-gate-to-the-first-write-is-quality, point 5: the plan
/// writes nothing but the named partitions). The stand-in holds partitions of surya's read-off that are never
/// written beside the two declared: no line of a run or of a dry run names a node or a label but the declared ones -
/// a lookup's own `${d##*/}` is what the device fills in, and /dev/null and /dev/zero are no partitions.
#[test]
fn no_line_the_device_is_told_names_a_partition_but_the_declared_ones() {
    let lab = lab("only-declared");
    let mut stand = phone();
    stand.disks.extend([
        Disk::new("persist", "/dev/sda2", 33554432),
        Disk::new("modemst1", "/dev/sdf2", 2097152),
        Disk::new("xbl", "/dev/sdb1", 7340032),
    ]);
    run(&lab, "boot", &mut stand).expect("boot");
    run(&lab, "userdata", &mut stand).expect("userdata");
    let listed = install::commands(&plan(&lab)).expect("commands");
    let told = stand.ops.iter().filter(|o| o.starts_with("shell "));
    let on_the_device = listed.iter().filter(|l| l.starts_with("on the device: "));
    let mut seen = 0;
    for line in told.chain(on_the_device) {
        for (at, _) in line.match_indices("/dev/") {
            let name: String = line[at + 5..]
                .chars()
                .take_while(|c| !c.is_whitespace() && !"\"';)]".contains(*c))
                .collect();
            assert!(
                ["sda16", "sde46", "${d##*/}", "null", "zero"].contains(&name.as_str()),
                "/dev/{name} in: {line}"
            );
            seen += 1;
        }
        for (at, _) in line.match_indices("PARTNAME=") {
            let label = line[at + 9..].split(' ').next().unwrap();
            assert!(["userdata", "boot"].contains(&label), "{label} in: {line}");
        }
    }
    assert!(seen > 20, "no device line was looked at: {}", stand.said());
}

/// Each refused while the storage is as it was: nothing is sent to a partition, and the phone is taken back.
#[test]
fn a_writer_that_is_not_ready_to_write_is_written_by_nothing() {
    let lab = lab_with("not-ready", |d| {
        let soon = d.replacen("shell_port = 23\nwait = 60", "shell_port = 23\nwait = 1", 1);
        assert_ne!(soon, d);
        soon
    });
    let cases: [(Faults, &[u64], &[&str]); 5] = [
        (
            Faults {
                unready: true,
                ..Faults::default()
            },
            &[100],
            &["not ready", "GUARDED", "within 1 s"],
        ),
        (
            Faults {
                lease_refused: true,
                ..Faults::default()
            },
            &[100],
            &["lease", "was not written"],
        ),
        // surya's hard limit 4500 s; a write may take seven looks of 15 s, the receiver and the connect of 1 s each
        // here, 300 s of send and 60 of a stall, and three times 300: 1367 s. Its two read-backs of `boot`, one piece
        // of 16 MiB each, are held 11 s a piece more
        (
            Faults::default(),
            &[3112],
            &[
                "3112 s up",
                "4500 s",
                "a write is given 1389 s",
                "1367 s of its lines' own limits",
                "22 s for its two read-backs, 2 pieces of 16 MiB at 11 s each",
                "the default for a phone nobody has measured",
            ],
        ),
        (
            Faults {
                port_taken: true,
                ..Faults::default()
            },
            &[100],
            &["something already listens on port 9001"],
        ),
        (
            Faults {
                deaf: true,
                ..Faults::default()
            },
            &[100],
            &["does not listen on port 9001", "nothing is sent"],
        ),
    ];
    for (faults, uptimes, words) in cases {
        let mut stand = faulty(faults);
        stand.uptimes = uptimes.to_vec();
        let e = run(&lab, "boot", &mut stand).expect_err("refused");
        contains_all(&e, words);
        contains_all(&e, &["nothing was written"]);
        // at most the first MiB, into the writer's RAM
        assert!(
            stand
                .ops
                .iter()
                .all(|o| !o.starts_with("send ") || o.starts_with("send bytes 0..1048576 ")),
            "{}",
            stand.said()
        );
        assert!(!stand.touched(), "{}", stand.said());
        assert!(stand.was_taken_back(), "{}", stand.said());
    }
    // one second short of the hard limit is room enough
    let mut stand = phone();
    stand.uptimes = vec![3111];
    run(&lab, "boot", &mut stand).expect("fits");
}

/// The lease ends under a read-back, the phone restarting by itself: in the first, the first block is not yet written
/// and the partition holds no image; in the last, it holds the whole image, which nothing has proven. This pins what
/// the report says of the partition then; that a write whose lease cannot hold its read-backs never gets there is
/// what `a_write_the_lease_can_never_hold_is_refused_before_the_writer_is_booted` and the room check's refusal hold.
#[test]
fn a_phone_that_restarts_under_a_read_back_leaves_what_the_report_says() {
    let lab = lab_with("restart-in-read-back", short_reach);
    let cases: [(bool, Holds, &str); 2] = [
        (
            true,
            Holds::Nothing,
            "userdata is not proven: it holds no image or part of one",
        ),
        (
            false,
            Holds::New,
            "userdata is written whole and not proven: the write completed, the read-back did not",
        ),
    ];
    for (of_the_rest, left, words) in cases {
        let mut stand = booted(&lab);
        stand.faults.restarts_in_read_back = Some(("/dev/sda16", of_the_rest));
        stand.uptimes = vec![100, 4400];
        let e = run(&lab, "userdata", &mut stand).expect_err("the phone restarted");
        contains_all(&e, &[words, "the shell closed the connection"]);
        assert_eq!(stand.seen["userdata"].last(), Some(&left), "{e}");
    }
}

/// Once the storage changed nothing is undone, no restart is sent and the device is held in the writer, whatever
/// failed; the report says which partition is not proven, what was written before and the way back.
#[test]
fn a_failure_once_the_storage_changed_sends_no_restart_and_holds_the_device() {
    let lab = lab("after-the-clearing");
    let rest = rootfs().len() - MIB;
    let nothing = format!("0 of {rest} bytes arrived");
    let short = format!("10 of {rest} bytes arrived");
    let cases: [(Faults, Vec<&str>); 4] = [
        (
            Faults {
                short: Some(10),
                ..Faults::default()
            },
            vec!["short write", &short],
        ),
        // the receiver ran and nothing arrived: it is not said that nothing was written
        (
            Faults {
                short: Some(0),
                ..Faults::default()
            },
            vec!["short write", &nothing],
        ),
        (
            Faults {
                send_fails: true,
                ..Faults::default()
            },
            vec!["the connection was reset"],
        ),
        (
            Faults {
                reads_otherwise: Some("userdata"),
                ..Faults::default()
            },
            vec!["says sha256", "what follows the first MiB"],
        ),
    ];
    for (faults, words) in cases {
        let mut stand = booted(&lab);
        stand.faults = faults;
        // the second look at the uptime, the hold's first, is near the lease's hard limit
        stand.uptimes = vec![100, 4400];
        let mut told = Vec::new();
        let e = install::run_partition(&plan(&lab), "userdata", &mut stand, &mut |l| {
            told.push(l.to_string())
        })
        .expect_err("refused");
        contains_all(&e, &words);
        contains_all(
            &e,
            &[
                "writing userdata failed",
                "userdata is not proven",
                "Written before and held: boot",
                "not touched: none",
                "no restart is sent",
                "hard limit",
                &lab.file(WAY_BACK[0]),
                &lab.file(WAY_BACK[1]),
            ],
        );
        assert!(!e.contains("nothing was written"), "{e}");
        assert!(!stand.was_taken_back(), "{}", stand.said());
        assert_ne!(stand.seen["userdata"].last(), Some(&Holds::New));
        // the report is said before the hold, which may be long
        let report = told
            .iter()
            .position(|l| l.contains("writing userdata failed"));
        let holding = told.iter().position(|l| l.starts_with("holding:"));
        assert!(report.is_some() && report < holding, "{told:?}");
        // the phone answers: it is said to be where it is
        contains_all(
            &told[holding.expect("held")],
            &["the device stays in the image from memory"],
        );
    }
}

/// surya's lease reaching 13 s, the shortest its period allows, so that a test can see it go unwritten.
fn short_reach(declaration: String) -> String {
    let short = declaration.replacen("reach = 115\nperiod = 1", "reach = 13\nperiod = 1", 1);
    assert_ne!(
        short, declaration,
        "surya's [install.lease.surya-root] moved"
    );
    short
}

/// A hold the device may be repaired in ends where the device has left: no shell of it answers and its lease has not
/// been taken for the reach, so it has restarted by itself.
#[test]
fn a_hold_ends_once_the_lease_has_not_been_taken_for_its_reach() {
    let lab = lab_with("gone", short_reach);
    // boot has 5 bytes behind its first MiB
    let mut stand = faulty(Faults {
        short: Some(2),
        ..Faults::default()
    });
    let device = stand.lease.clone();
    let e = install::run_partition(&plan(&lab), "boot", &mut stand, &mut |line| {
        if line.starts_with("holding:") {
            device.gone.store(true, Ordering::SeqCst);
        }
    })
    .expect_err("short");
    contains_all(&e, &["short write", "the lease has not been taken for"]);
}

/// The reviewer's reproduction: the run's shell stays busy with the line that failed, or its connection drops, while
/// the device and the lease's own connection are fine. The hold outlasts it and the lease is written all along.
#[test]
fn a_hold_outlasts_a_shell_that_does_not_answer_and_keeps_writing_the_lease() {
    let lab = lab("busy-shell");
    let mut stand = faulty(Faults {
        short: Some(2),
        silent_looks: 6,
        ..Faults::default()
    });
    stand.uptimes = vec![100, 4400];
    let device = stand.lease.clone();
    let mut held_at = 0;
    let e = install::run_partition(&plan(&lab), "boot", &mut stand, &mut |line| {
        if line.starts_with("holding:") && held_at == 0 {
            held_at = device.writes.load(Ordering::SeqCst).max(1);
        }
    })
    .expect_err("short");
    contains_all(&e, &["short write", "the lease's hard limit"]);
    let writes = stand.lease.writes.load(Ordering::SeqCst);
    assert!(
        writes >= held_at + 4,
        "written {held_at} times when the hold began, {writes} at its end"
    );
}

/// A discard that has not answered may still be running: nothing further is told, and it is not taken for a busybox
/// without `blkdiscard`.
#[test]
fn a_discard_that_does_not_answer_fails_the_write() {
    let lab = lab("discard-hangs");
    let mut stand = booted(&lab);
    stand.faults.blkdiscard_hangs = true;
    stand.uptimes = vec![100, 4400];
    let e = run(&lab, "userdata", &mut stand).expect_err("it hangs");
    contains_all(&e, &["may still be discarding", "userdata is not proven"]);
    let discard = stand
        .ops
        .iter()
        .position(|o| o.ends_with("blkdiscard /dev/sda16"))
        .expect("told");
    assert!(
        !stand.ops[discard + 1..]
            .iter()
            .any(|o| o.contains("/dev/sda16")),
        "{}",
        stand.said()
    );
    assert!(!stand.was_taken_back(), "{}", stand.said());
}

/// The lines that look a partition up, run by this host's `sh` over a tree laid out as the kernel's: what each use
/// of a partition puts in the answer. proc(5) names mountinfo's fields and /proc/swaps'; sysfs's `holders` and a loop
/// device's `loop/backing_file` are the kernel's ABI (Documentation/ABI).
#[test]
fn the_lookup_counts_each_way_a_partition_can_be_in_use() {
    let lab = lab("lookup");
    let listed = install::commands_for(&plan(&lab), Some("boot")).expect("commands");
    let line = listed
        .iter()
        .find_map(|l| l.strip_prefix("on the device: c=0; "))
        .expect("the lookup");
    let tree = lab.dir.join("tree");
    let asked = |case: &str, put: &dyn Fn(&std::path::Path)| {
        let root = tree.join(case);
        let part = root.join("class/sde46");
        std::fs::create_dir_all(part.join("holders")).unwrap();
        std::fs::create_dir_all(root.join("class/loop0/loop")).unwrap();
        std::fs::write(part.join("uevent"), "DEVNAME=sde46\nPARTNAME=boot\n").unwrap();
        std::fs::write(part.join("size"), "262144\n").unwrap();
        std::fs::write(part.join("dev"), "259:30\n").unwrap();
        std::fs::write(root.join("class/loop0/loop/backing_file"), "/other\n").unwrap();
        std::fs::write(
            root.join("mountinfo"),
            "22 1 0:21 / /proc rw - proc proc rw\n",
        )
        .unwrap();
        std::fs::write(root.join("swaps"), "Filename Type Size Used Priority\n").unwrap();
        put(&root);
        let at = |name: &str| root.join(name).display().to_string();
        let run = format!("c=0; {line}")
            .replace("/sys/class/block", &at("class"))
            .replace("/proc/self/mountinfo", &at("mountinfo"))
            .replace("/proc/swaps", &at("swaps"));
        let out = Command::new("sh")
            .args(["-c", &run])
            .output()
            .expect("sh runs");
        String::from_utf8_lossy(&out.stdout).into_owned()
    };
    let write = |root: &std::path::Path, file: &str, text: &str| {
        std::fs::write(root.join(file), text).unwrap();
    };
    type Use<'a> = Box<dyn Fn(&std::path::Path) + 'a>;
    let cases: [(&str, &str, Use); 6] = [
        ("free", "0 0 0 0", Box::new(|_| {})),
        (
            "mounted-by-numbers",
            "1 0 0 0",
            Box::new(|r| {
                write(
                    r,
                    "mountinfo",
                    "36 1 259:30 / /mnt rw - ext4 /dev/root rw\n",
                )
            }),
        ),
        // btrfs mounts under a number of its own: the source column names the node
        (
            "mounted-by-name",
            "1 0 0 0",
            Box::new(|r| {
                write(
                    r,
                    "mountinfo",
                    "36 1 0:50 / /mnt rw - btrfs /dev/sde46 rw\n",
                )
            }),
        ),
        (
            "held",
            "0 1 0 0",
            Box::new(|r| std::fs::create_dir(r.join("class/sde46/holders/dm-0")).unwrap()),
        ),
        (
            "swap",
            "0 0 1 0",
            Box::new(|r| {
                write(
                    r,
                    "swaps",
                    "Filename Type Size Used Priority\n/dev/sde46 partition 1 0 -2\n",
                )
            }),
        ),
        (
            "loop",
            "0 0 0 1",
            Box::new(|r| write(r, "class/loop0/loop/backing_file", "/dev/sde46\n")),
        ),
    ];
    for (case, uses, put) in &cases {
        let answer = asked(case, put);
        // the node is no block device on this host
        assert_eq!(
            answer,
            format!("PARTITION /dev/sde46 none 262144 {uses}\nCOUNTED 1\n"),
            "{case}"
        );
    }
}

#[test]
fn without_the_way_back_s_files_as_declared_nothing_is_booted_or_sent() {
    let lab = lab("way-back");
    let made = plan(&lab);
    let old = lab.dir.join(WAY_BACK[1]);
    for (bytes, words) in [(Some("another file"), "has sha256"), (None, WAY_BACK[1])] {
        match bytes {
            Some(bytes) => std::fs::write(&old, bytes).unwrap(),
            None => std::fs::remove_file(&old).unwrap(),
        }
        let mut stand = phone();
        let e =
            install::run_partition(&made, "boot", &mut stand, &mut |_| {}).expect_err("refused");
        contains_all(&e, &["way back", words, &lab.file(WAY_BACK[1])]);
        assert!(stand.ops.is_empty(), "{}", stand.said());
    }
}

#[test]
fn an_image_larger_than_its_partition_is_refused_before_anything() {
    let lab = lab_with("too-large", |d| {
        d.replace(&format!("\nsize = {BOOT}"), "\nsize = 1048576")
    });
    let mut stand = phone();
    let e = run(&lab, "boot", &mut stand).expect_err("refused");
    contains_all(
        &e,
        &[
            "boot.img",
            "larger than the partition named boot (1048576 bytes)",
        ],
    );
    assert!(stand.ops.is_empty(), "{}", stand.said());
}

/// A run takes minutes: an image made again after the run's first checks does not reach the partition.
#[test]
fn an_image_made_again_during_the_run_is_not_written() {
    let lab = lab("made-again");
    let made = plan(&lab);
    let boot = lab.dir.join("boot.img");
    let mut stand = phone();
    let e = install::run_partition(&made, "boot", &mut stand, &mut |line| {
        if line.starts_with("write boot ") {
            std::fs::write(&boot, boot_image(0xbad, MIB + 5)).unwrap();
        }
    })
    .expect_err("refused");
    contains_all(&e, &["nothing was written"]);
    assert!(!stand.touched(), "{}", stand.said());

    // and one whose start is the same: only what follows the first MiB was changed
    let lab = lab_with("made-again-behind", |d| d);
    let made = plan(&lab);
    let root = lab.dir.join("rootfs.img");
    let mut stand = booted(&lab);
    let e = install::run_partition(&made, "userdata", &mut stand, &mut |line| {
        if line.starts_with("write rootfs ") {
            let mut bytes = rootfs();
            bytes[MIB + 100] ^= 1;
            std::fs::write(&root, bytes).unwrap();
        }
    })
    .expect_err("refused");
    contains_all(&e, &["made again during the run", "nothing was written"]);
    assert!(!stand.touched(), "{}", stand.said());
}

/// A read-back has no total: it is held to standing still (`read_stall_wait`, 60 s where the plan does not say), says
/// each piece it has read, and what it takes is not taken from the `wait` the other lines share.
#[test]
fn a_read_back_is_held_to_standing_still_and_takes_nothing_from_the_shared_wait() {
    let lab_default = lab("read-back-moving");
    let lab_said = lab_with("read-back-moving-said", |d| {
        d.replace(
            "stall_wait = 60\n",
            "stall_wait = 60\nread_stall_wait = 90\n",
        )
    });
    // at its default the key is not written: the plan is byte for byte the one a tool without the key reads
    let written = lab_default.write_plan();
    assert!(!written.contains("read_stall_wait"), "{written}");
    let written = lab_said.write_plan();
    assert!(written.contains("read_stall_wait = 90\n"), "{written}");
    for (lab, still) in [(&lab_default, 60), (&lab_said, 90)] {
        let mut stand = booted(lab);
        stand.faults.reads_take = Some(Duration::from_secs(2));
        run(lab, "userdata", &mut stand).expect("userdata");
        // boot held to its image, then userdata's rest and its whole
        let reads: Vec<&(String, u32)> = stand
            .waits
            .iter()
            .filter(|(line, _)| line.contains("| sha256sum") && !line.contains(" count=255 "))
            .filter(|(line, _)| line.starts_with("[ -b "))
            .collect();
        assert_eq!(reads.len(), 2 + 3, "boot's own write reads two: {reads:#?}");
        for (line, wait) in &reads[reads.len() - 3..] {
            assert_eq!(*wait, still, "{line}");
            assert!(line.contains("echo \"PIE\"\"CE\" >&3"), "{line}");
        }
        // the label's look comes after all of them: only the first MiB's read, which has no pieces, took from `wait`
        let (line, left) = stand
            .waits
            .iter()
            .rev()
            .find(|(line, _)| line.starts_with("blkid "))
            .expect("the label is looked at");
        // the three read-backs, 2 s each here, taken from `wait` would leave 292 s: the slack is a busy host's
        assert!(*left >= 295, "{left} s left for {line}");
    }
    lab_default.declare(&format!("{}{}", surya(), lab_default.table(9001)).replace(
        "stall_wait = 60\n",
        "stall_wait = 60\nread_stall_wait = 0\n",
    ));
    let out = lab_default.plan();
    assert!(!out.status.success(), "read_stall_wait = 0");
    assert!(stderr(&out).contains("read_stall_wait"), "{}", stderr(&out));
}

/// A line that passes its limit says which limit it had, that limit's whole value and what used it: what is left of a
/// shared one is not read as a limit of its own.
#[test]
fn a_line_that_is_given_up_names_its_limit_whole_and_what_used_it() {
    let lab = lab("limit-named");
    let mut stand = faulty(Faults {
        reads_take: Some(Duration::from_millis(2100)),
        first_block_unheard: true,
        ..Faults::default()
    });
    // past the clearing a failure holds the device until the lease's hard limit: the second look is near it
    stand.uptimes = vec![100, 4400];
    let e = run(&lab, "boot", &mut stand).expect_err("not heard");
    contains_all(
        &e,
        &[
            "what was left of `[install.partition_write] wait` = 300 s",
            "count=255",
            "2 s",
        ],
    );
    assert!(!e.contains("read_stall_wait"), "{e}");

    let mut stand = booted(&lab);
    stand.faults.read_back_unheard = Some("/dev/sda16");
    stand.uptimes = vec![100, 4400];
    let e = run(&lab, "userdata", &mut stand).expect_err("not read back");
    contains_all(
        &e,
        &[
            "`[install.partition_write] read_stall_wait` = 60 s",
            "a read-back has no total",
        ],
    );
}

/// A line cut short says what cut it: a limit is named only where the limit is what ran out, never for a shell that
/// closed.
#[test]
fn a_line_names_a_limit_only_where_the_limit_is_what_cut_it() {
    let lab = lab_with("cut-named", short_reach);
    // (words of the line that is cut, its limit as a failure names it)
    for (line, limit) in [
        ("dmesg ", "a look's own limit: 10 s"),
        ("grep -c -e", "a short look's own limit: 15 s"),
        ("netstat ", "a short look's own limit: 15 s"),
        ("command -v", "a short look's own limit: 15 s"),
        ("cut -d. -f1 /proc/uptime", "a short look's own limit: 15 s"),
        (
            "dd if=/dev/zero",
            "`[install.partition_write] wait` = 300 s",
        ),
        (
            "skip=$((i*16+1))",
            "`[install.partition_write] read_stall_wait` = 60 s",
        ),
    ] {
        for by_limit in [true, false] {
            let mut stand = faulty(Faults {
                cut: Some((line, by_limit)),
                ..Faults::default()
            });
            // past the clearing a failure holds the device until the lease's hard limit: it is near
            stand.uptimes = vec![100, 4499];
            let e = run(&lab, "boot", &mut stand).expect_err("cut");
            assert_eq!(e.contains(limit), by_limit, "{line}, {by_limit}: {e}");
            if !by_limit {
                contains_all(&e, &["the shell closed the connection"]);
            }
        }
    }
}

/// What image-install tells the writer's shell where a plan names the word: `restart2`, and after `bring-up`'s 25 s
/// for a restart that hangs, the plain one.
const WORD_LINE: &str =
    "sync; restart2 --command bootloader & sleep 25; echo b > /proc/sysrq-trigger";

/// A lab whose plan restarts the phone into its bootloader.
fn lab_word(name: &str) -> Lab {
    lab_with(name, |declaration| {
        declaration.replace(
            "stall_wait = 60\n",
            "stall_wait = 60\nrestart_word = \"bootloader\"\n",
        )
    })
}

#[test]
fn a_plan_that_names_the_bootloader_restarts_there_and_is_confirmed_by_fastboot() {
    let word = lab_word("word");
    let made = plan(&word);
    assert_eq!(made.install.way_back.command.as_deref(), Some(WORD_LINE));
    assert_eq!(
        made.install.way_back.back_on.as_deref(),
        Some(&["fastboot", "-s", "{serial}", "getvar", "product"].map(String::from)[..])
    );
    // a failure before anything changed takes it
    let mut stand = faulty(Faults {
        fsync_fails: true,
        ..Faults::default()
    });
    run(&word, "boot", &mut stand).expect_err("fsync");
    assert!(!stand.touched(), "{}", stand.said());
    assert!(
        stand
            .ops
            .iter()
            .any(|o| *o == format!("way back {WORD_LINE}")),
        "{}",
        stand.said()
    );
    // and restart2 is looked for before anything else is asked of the writer
    let at = |word: &str| stand.ops.iter().position(|o| o.contains(word));
    let looked = at("command -v restart2").expect("looked for");
    assert!(
        looked < at("PARTNAME=").expect("a lookup"),
        "{}",
        stand.said()
    );

    // a plan that names nothing restarts as before and asks nothing of restart2
    let plain = lab("no-word");
    let mut stand = phone();
    run(&plain, "boot", &mut stand).expect("boot");
    assert!(!stand.said().contains("restart2"), "{}", stand.said());
}

/// `restart2` is said to be missing only where the writer answered that it is.
#[test]
fn a_writer_not_heard_about_restart2_is_not_said_to_lack_it() {
    let lab = lab_word("restart2-unheard");
    let mut stand = faulty(Faults {
        cut: Some(("command -v restart2", false)),
        ..Faults::default()
    });
    let e = run(&lab, "boot", &mut stand).expect_err("unheard");
    contains_all(
        &e,
        &[
            "could not be asked",
            "the shell closed the connection",
            "nothing was written",
        ],
    );
    assert!(!e.contains("has no `restart2`"), "{e}");
    assert!(!stand.touched(), "{}", stand.said());
    assert_eq!(stand.sent(), 0, "{}", stand.said());
}

/// An earlier partition whose read was cut was not read: it is not said to hold another image.
#[test]
fn an_earlier_partition_whose_read_was_cut_is_said_not_read() {
    let lab = lab("earlier-unread");
    let mut stand = booted(&lab);
    stand.faults.cut = Some(("dd if=/dev/sde46 ", false));
    let e = run(&lab, "userdata", &mut stand).expect_err("cut");
    contains_all(
        &e,
        &[
            "boot, declared before userdata, was not read, so whether it holds the plan's image is not known",
            "the shell closed the connection",
        ],
    );
    assert!(!e.contains("does not hold"), "{e}");
    assert!(!stand.touched(), "{}", stand.said());
}

/// surya's lease holding 1610 s, a root of 96 MiB, and `keys` in `[install.partition_write]`. The waits alone (1605 s
/// with surya's values) fit under 1610, as does boot's write with its read-backs (1507 s at 11 s a piece);
/// userdata's are six pieces each time they are read back: 1485 s of lines and 132 s, 1617 s.
fn tight_lab(name: &str, keys: &str) -> Lab {
    tight_lab_at(name, 1610, keys)
}

/// `tight_lab` with a lease holding `limit` s.
fn tight_lab_at(name: &str, limit: u32, keys: &str) -> Lab {
    let lab = lab_with(name, |declaration| {
        // the lease's own, not the image's `root_hard_limit` above it
        let tight = declaration.replacen(
            "period = 1\nhard_limit = 4500",
            &format!("period = 1\nhard_limit = {limit}"),
            1,
        );
        assert_ne!(
            tight, declaration,
            "surya's [install.lease.surya-root] moved"
        );
        tight.replace(
            "stall_wait = 60\nwait = 300\n",
            &format!("stall_wait = 60\nwait = 300\n{keys}"),
        )
    });
    lab.images(&root_image(0x5eed_0001, 96 * MIB, "debian"), &boot_bytes());
    lab
}

/// A write no start of the image from memory can hold is refused before the writer is booted, whichever partition
/// is asked for: not found out after an earlier one was written.
#[test]
fn a_write_the_lease_can_never_hold_is_refused_before_the_writer_is_booted() {
    let lab = tight_lab("never-held", "");
    let words = [
        "the write of userdata is given 1617 s",
        "12 pieces of 16 MiB at 11 s each",
        "hard_limit` = 1610 s",
        "the default for a phone nobody has measured",
        "`[install.partition_write] read_back_piece_ms` is not declared",
    ];
    for partition in ["boot", "userdata"] {
        let mut stand = phone();
        stand.uptimes = vec![0];
        let e = run(&lab, partition, &mut stand).expect_err("never held");
        contains_all(&e, &words);
        assert!(stand.ops.is_empty(), "{}", stand.said());
    }
    // a dry run is what a lab reads before it says yes: it refuses what the run refuses
    for args in [
        &["check"][..],
        &["run", "now", "--dry-run", "--partition", "boot"],
        &["run", "now", "--dry-run"],
    ] {
        let out = image_install(args, &lab.file("install-write.toml"));
        assert_eq!(out.status.code(), Some(2), "{args:?}: {}", stdout(&out));
        contains_all(&stderr(&out), &words);
    }
}

/// What a run does before it asks for a partition's room counts too: userdata is written only after boot is read
/// back (one piece, 11 s), so a lease that holds its write alone holds no run of it, and boot is not written under
/// such a plan. An uptime of nothing is not to be had: a limit the two reach to the second is refused too.
#[test]
fn a_write_whose_earlier_reads_the_lease_cannot_hold_is_refused() {
    for limit in [1617, 1628] {
        let lab = tight_lab_at(&format!("earlier-reads-{limit}"), limit, "");
        let mut stand = phone();
        stand.uptimes = vec![0];
        let e = run(&lab, "boot", &mut stand).expect_err("userdata never fits");
        contains_all(
            &e,
            &[
                "the write of userdata is given 1617 s",
                "after 11 s of reading back what is declared before it, 1628 s",
                &format!("hard_limit` = {limit} s"),
            ],
        );
        assert!(stand.ops.is_empty(), "{}", stand.said());
    }
    // a second over is held, and the run's own room check has the uptime to ask for
    let lab = tight_lab_at("earlier-reads-1629", 1629, "");
    let mut stand = phone();
    stand.uptimes = vec![12];
    run(&lab, "boot", &mut stand).expect("boot");
    stand.uptimes = vec![12];
    run(&lab, "userdata", &mut stand).expect("userdata, 12 s up");
    // and a later start is refused there, before that partition is written
    let mut stand = booted(&lab);
    stand.uptimes = vec![13];
    let e = run(&lab, "userdata", &mut stand).expect_err("13 s up");
    contains_all(&e, &["a write is given 1617 s", "nothing was written"]);
    assert!(!stand.touched(), "{}", stand.said());
}

/// Where the device's facts declare what a piece of a read-back takes, the room is reckoned from that and not from
/// the default for a phone nobody has measured: a write the default refuses fits, and the dry run says the time.
#[test]
fn a_declared_read_back_time_is_what_the_room_is_reckoned_from() {
    // 12 pieces at 2 s each are 24 s: userdata is given 1509 s of the 1610
    let lab = tight_lab("measured", "read_back_piece_ms = 2000\n");
    let written = lab.write_plan();
    assert!(written.contains("read_back_piece_ms = 2000\n"), "{written}");
    let file = lab.file("install-write.toml");
    let out = image_install(&["check"], &file);
    assert!(out.status.success(), "{}", stderr(&out));
    let listed = stdout(&image_install(
        &["run", "now", "--dry-run", "--partition", "userdata"],
        &file,
    ));
    contains_all(
        &listed,
        &["an uptime 1509 s short of the lease's hard limit (24 s for its two read-backs, 12 pieces of 16 MiB at 2 s each - `[install.partition_write] read_back_piece_ms` = 2000, declared in the device's facts)"],
    );
    let mut stand = booted(&lab);
    run(&lab, "userdata", &mut stand).expect("userdata fits");

    // the room left is asked with the declared time too, and its refusal says where the time is from
    let mut stand = booted(&lab);
    stand.uptimes = vec![200];
    let e = run(&lab, "userdata", &mut stand).expect_err("200 s up");
    contains_all(
        &e,
        &[
            "a write is given 1509 s",
            "24 s for its two read-backs, 12 pieces of 16 MiB at 2 s each",
            "`[install.partition_write] read_back_piece_ms` = 2000, declared in the device's facts",
        ],
    );

    // a fraction of a second, and a time past the default
    let lab = tight_lab("measured-fraction", "read_back_piece_ms = 130\n");
    lab.write_plan();
    let listed = stdout(&image_install(
        &["run", "now", "--dry-run", "--partition", "userdata"],
        &lab.file("install-write.toml"),
    ));
    contains_all(
        &listed,
        &["2 s for its two read-backs, 12 pieces of 16 MiB at 0.13 s each"],
    );
    // and where nothing is declared, the line a lab reviews says that the time is the default
    let lab = tight_lab_at("unmeasured", 4000, "");
    lab.write_plan();
    let listed = stdout(&image_install(
        &["run", "now", "--dry-run", "--partition", "userdata"],
        &lab.file("install-write.toml"),
    ));
    contains_all(
        &listed,
        &["12 pieces of 16 MiB at 11 s each - the default for a phone nobody has measured: `[install.partition_write] read_back_piece_ms` is not declared)"],
    );
    let lab = tight_lab("measured-slow", "read_back_piece_ms = 20000\n");
    let e = run(&lab, "boot", &mut phone()).expect_err("never held");
    contains_all(
        &e,
        &[
            "the write of userdata is given 1725 s",
            "12 pieces of 16 MiB at 20 s each",
            "`[install.partition_write] read_back_piece_ms` = 20000, declared in the device's facts",
        ],
    );
}

/// The default for a phone nobody has measured is never more than a piece may stand still: a plan that gives one up
/// after 5 s reckons none at 11, and says that is where the 5 are from.
#[test]
fn a_stall_wait_under_the_default_is_the_time_a_piece_is_reckoned_at() {
    let lab = lab_with("short-stall", |declaration| {
        declaration.replace(
            "stall_wait = 60\nwait = 300\n",
            "stall_wait = 60\nwait = 300\nread_stall_wait = 5\n",
        )
    });
    lab.write_plan();
    let listed = stdout(&image_install(
        &["run", "now", "--dry-run", "--partition", "boot"],
        &lab.file("install-write.toml"),
    ));
    contains_all(
        &listed,
        &["10 s for its two read-backs, 2 pieces of 16 MiB at 5 s each - `read_stall_wait`: `[install.partition_write] read_back_piece_ms` is not declared)"],
    );
}

/// A time for a piece that says nothing, or that a piece may not stand still for, is refused by name. Not said, the
/// plan does not hold the key.
#[test]
fn a_read_back_time_that_cannot_be_is_refused() {
    let lab = lab("read-back-time");
    let written = lab.write_plan();
    assert!(!written.contains("read_back_piece_ms"), "{written}");
    // `read_stall_wait` is 60 s where not said
    for (value, why) in [
        ("0", "is at least 1 millisecond"),
        ("60001", "above `read_stall_wait` = 60 s"),
        ("-1", "invalid value"),
        ("0.13", "invalid type"),
        ("\"2\"", "invalid type"),
    ] {
        lab.declare(&format!("{}{}", surya(), lab.table(9001)).replace(
            "stall_wait = 60\nwait = 300\n",
            &format!("stall_wait = 60\nwait = 300\nread_back_piece_ms = {value}\n"),
        ));
        let out = lab.plan();
        assert!(!out.status.success(), "read_back_piece_ms = {value}");
        contains_all(&stderr(&out), &["read_back_piece_ms", why]);
    }
}

/// The writer's `dd` is asked for its flags before any partition is read in pieces with them.
#[test]
fn a_writer_whose_dd_takes_no_fullblock_is_refused_before_a_partition_is_read() {
    let lab = lab("no-fullblock");
    let mut stand = booted(&lab);
    stand.faults.missing_tool = Some("dd with iflag=fullblock");
    let e = run(&lab, "userdata", &mut stand).expect_err("no fullblock");
    contains_all(&e, &["NO dd with iflag=fullblock", "nothing was written"]);
    assert!(
        !stand.ops.iter().any(|o| o.contains("dd if=/dev/sde46 ")),
        "{}",
        stand.said()
    );
}

/// A read returns short where the bytes are not all there yet. A piece is counted in blocks, so each must be read
/// whole: a short one taken for a block ends the piece early, and a partition that is right would read as one that
/// is not. The dry run's own line for the whole of boot, run here on a pipe that gives 4 KiB at a time.
#[test]
fn a_piece_is_read_in_whole_blocks_where_a_read_returns_short() {
    let lab = lab("short-reads");
    let image = boot_bytes();
    let node = lab.file("node");
    let made = Command::new("mkfifo")
        .arg(&node)
        .status()
        .expect("needs mkfifo");
    assert!(made.success());
    let (to, bytes) = (node.clone(), image.clone());
    // not joined: a line that never opens the pipe leaves it waiting, and the test ends all the same
    std::thread::spawn(move || {
        let Ok(mut pipe) = std::fs::OpenOptions::new().write(true).open(to) else {
            return;
        };
        for block in bytes.chunks(4096) {
            if pipe.write_all(block).is_err() {
                return;
            }
            std::thread::sleep(Duration::from_millis(1));
        }
    });
    contains_all(
        &stdout(&read_whole_of_boot(&lab, &node)),
        &[&hex_sha256(&image)],
    );
}

/// The dry run's own line for the whole of boot, run here on `node`. In bash: the writer's shell has `pipefail`, and
/// the `sh` of a machine may not.
fn read_whole_of_boot(lab: &Lab, node: &str) -> Output {
    let said = install::commands_for(&plan(lab), Some("boot")).expect("the dry run");
    let whole = format!("head -c {}", boot_bytes().len());
    let line = said
        .iter()
        .filter_map(|l| l.strip_prefix("on the device: "))
        .find(|l| l.contains("skip=$((i*16))") && l.contains(&whole))
        .expect("the line that reads the whole of boot")
        .replace("[ -b {boot} ] && ", "")
        .replace("{boot}", node)
        .replace("/tmp/image-install.write.err", &lab.file("errors"));
    Command::new("bash")
        .args(["-c", &line])
        .output()
        .expect("needs bash")
}

/// A `dd` that fails is said by the line and ends it with a status of its own: the sum beside it is of part of the
/// partition and says nothing of what it holds. A read that is whole says neither, the partition being longer than
/// the image: what `dd` reads past it is taken and dropped, not a `dd` that fails for a closed pipe.
#[test]
fn a_read_that_fails_is_said_by_the_line_itself() {
    let lab = lab("read-fault");
    let image = boot_bytes();
    let node = lab.file("node");
    let mut partition = image.clone();
    partition.resize(image.len() + 20 * MIB, 0xaa);
    std::fs::write(&node, partition).expect("the node");
    let out = read_whole_of_boot(&lab, &node);
    contains_all(&stdout(&out), &[&hex_sha256(&image)]);
    assert!(out.status.success(), "{}", stderr(&out));
    assert!(!stdout(&out).contains("UNREAD"), "{}", stdout(&out));

    // `dd` opens a folder and cannot read it
    let folder = lab.file("folder");
    std::fs::create_dir(&folder).expect("the folder");
    let out = read_whole_of_boot(&lab, &folder);
    contains_all(&stdout(&out), &["UNREAD"]);
    assert!(!out.status.success());
}

/// A line cut from inside (the loop's shell or `sha256sum` killed) says no `UNREAD`, and the sum it printed is of
/// part of the partition: its status says so.
#[test]
fn a_read_that_ends_badly_is_said_not_read_whatever_sum_it_printed() {
    let lab = lab("read-killed");
    let mut stand = booted(&lab);
    stand.faults.read_killed = Some("/dev/sde46");
    let e = run(&lab, "userdata", &mut stand).expect_err("boot not read");
    contains_all(
        &e,
        &[
            "boot, declared before userdata, was not read, so whether it holds the plan's image is not known",
            "was not read whole: it ended with status 137",
            "nothing was written",
        ],
    );
    assert!(!e.contains("does not hold"), "{e}");
    assert!(!stand.touched(), "{}", stand.said());
}

/// Such a read is not an image that differs: an earlier partition is not said to hold another, which a lab would
/// answer by writing it again, and the read-back after a write says what was not done.
#[test]
fn a_read_that_fails_is_said_not_read_and_never_another_image() {
    let lab = lab("read-fault-said");
    let mut stand = booted(&lab);
    stand.faults.read_fails = Some("/dev/sde46");
    let e = run(&lab, "userdata", &mut stand).expect_err("boot not read");
    contains_all(
        &e,
        &[
            "boot, declared before userdata, was not read, so whether it holds the plan's image is not known",
            "was not read whole: a `dd` failed",
            "nothing was written",
        ],
    );
    assert!(!e.contains("does not hold"), "{e}");
    assert!(!stand.touched(), "{}", stand.said());

    // the storage changed: the run holds the phone until the lease's hard limit
    let mut stand = booted(&lab);
    stand.faults.read_fails = Some("/dev/sda16");
    stand.uptimes = vec![100, 4400];
    let e = run(&lab, "userdata", &mut stand).expect_err("userdata not read back");
    contains_all(
        &e,
        &[
            "was not read whole: a `dd` failed",
            "userdata is not proven: it holds no image or part of one",
        ],
    );
    assert!(!e.contains("says sha256"), "{e}");
}

#[test]
fn a_writer_without_restart2_is_refused_before_anything_is_sent() {
    let lab = lab_word("no-restart2");
    let mut stand = faulty(Faults {
        missing_tool: Some("restart2"),
        ..Faults::default()
    });
    let e = run(&lab, "boot", &mut stand).expect_err("no restart2");
    contains_all(
        &e,
        &[
            "has no `restart2`",
            "restart_word = \"bootloader\"",
            "nothing was written",
            "it restarts plain 25 s later",
        ],
    );
    assert!(!stand.touched(), "{}", stand.said());
    assert_eq!(stand.sent(), 0, "{}", stand.said());
}

/// A way back by the word that nothing confirms - `restart2` missing, or there and restarting nothing - says that
/// the line restarts plain after 25 s, so the phone may not be in its bootloader; a plan without the word says
/// nothing of it.
#[test]
fn an_unconfirmed_restart_by_the_word_says_that_the_line_restarts_plain() {
    const MAY_BE: &str = "may be in what its storage holds";
    let word = lab_word("word-unconfirmed");
    // the written partition is not there, a check that fails before anything is written; the bootloader is silent
    let unconfirmed = |lab: &Lab, missing_tool| {
        let mut stand = Stand::surya();
        stand.faults = Faults {
            missing_tool,
            bootloader_silent: true,
            ..Faults::default()
        };
        stand.disks.retain(|d| d.name != "boot");
        run(lab, "boot", &mut stand).expect_err("unconfirmed")
    };
    for missing_tool in [Some("restart2"), None] {
        let e = unconfirmed(&word, missing_tool);
        contains_all(
            &e,
            &[
                "nothing was written",
                "did not answer within",
                "25 s",
                MAY_BE,
            ],
        );
    }
    let e = unconfirmed(&lab("plain-unconfirmed"), None);
    assert!(!e.contains(MAY_BE), "{e}");
}

/// `fastboot boot` failed: a plan that restarts into the bootloader sends nothing, and says the phone is there
/// only where the bootloader answers - a failure of the command does not prove the image never started.
#[test]
fn a_failed_boot_claims_the_bootloader_only_where_it_answers() {
    let word = lab_word("refused-word");
    let mut stand = faulty(Faults {
        boot_refused: true,
        ..Faults::default()
    });
    let e = run(&word, "boot", &mut stand).expect_err("no writer");
    assert!(!stand.was_taken_back(), "{}", stand.said());
    assert!(
        stand.ops.contains(&"back on".to_string()),
        "{}",
        stand.said()
    );
    contains_all(
        &e,
        &[
            "nothing was written",
            "`fastboot boot` failed: no restart is sent",
            "the phone is in its bootloader",
        ],
    );
    assert!(!e.contains("never started"), "{e}");
    let mut stand = faulty(Faults {
        boot_refused: true,
        bootloader_silent: true,
        ..Faults::default()
    });
    let e = run(&word, "boot", &mut stand).expect_err("no writer, no answer");
    assert!(!stand.was_taken_back(), "{}", stand.said());
    contains_all(
        &e,
        &[
            "`fastboot boot` failed: no restart is sent",
            "where the phone is is not known",
        ],
    );
    assert!(!e.contains("in its bootloader"), "{e}");
    // a plan that names nothing restarts it, as before
    let plain = lab("refused-plain");
    let mut stand = faulty(Faults {
        boot_refused: true,
        ..Faults::default()
    });
    let e = run(&plain, "boot", &mut stand).expect_err("no writer");
    assert!(stand.was_taken_back(), "{}", stand.said());
    assert!(!e.contains("in its bootloader"), "{e}");
}

#[test]
fn the_only_word_a_plan_can_name_is_bootloader() {
    let lab = lab("other-word");
    lab.declare(&format!("{}{}", surya(), lab.table(9001)).replace(
        "stall_wait = 60\n",
        "stall_wait = 60\nrestart_word = \"recovery\"\n",
    ));
    let out = lab.plan();
    assert!(!out.status.success(), "recovery was planned");
    // refused for the word itself: the key is known and `bootloader` is its one value
    contains_all(&stderr(&out), &["recovery", "expected `bootloader`"]);
}

#[test]
fn the_dry_run_says_the_word_s_line_and_what_a_refused_boot_leaves() {
    let lab = lab_word("word-dry");
    let listed = install::commands_for(&plan(&lab), Some("boot"))
        .expect("commands")
        .join("\n");
    contains_all(
        &listed,
        &[
            "on the device: command -v restart2 > /dev/null",
            WORD_LINE,
            "after a failed `fastboot boot` no restart is sent",
        ],
    );
}
