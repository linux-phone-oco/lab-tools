//! A device started from the slot a plan wrote (item osfact-starts-from-the-slot-it-wrote): from walleye's
//! declaration with a `start` step after its activation, pack makes a plan whose dry run lists the start, the
//! lease, the entry of the root on the partition written and the way to the bootloader, and whose run starts the
//! stand-in from the slot written, keeps the lease from its image's answer, mounts the partition (it unpacks
//! nothing) and hands over to it - and on its way back brings the device to its bootloader first, sets the slot
//! again and only then restarts it. Where the bootloader is not reached nothing is restarted.
//! The device is the stand-in of tests/common/phone.rs (it is not a phone; a phone's run is its keeper's).

mod common;

use common::phone::{
    hex, switch_root_answer, At, Faults, Stand, Work, NO_INIT_IN_THE_FOREGROUND, OVERLAY_REFUSED,
};
use common::walleye::{KEPT, TARGET};
use image_install::install;
use image_install::plan::{steps_plan_text, steps_plan_text_for_image, StepsPlan};
use std::process::Command;

const FIXTURE: &str = include_str!("fixtures/google-walleye/device.toml");

/// The image whose init reads the lease, as walleye's device.toml names it.
const IMAGE: &str = "proven-4-lease";

/// The tool that takes walleye's images to the bootloader; here a file of known bytes (the stand-in runs nothing).
const TOOL: &[u8] = b"a tool that restarts into the bootloader";

/// The end of the line that mounts the written root on `partition`, in its order.
fn mounted_unwritten(partition: &str) -> String {
    format!(
        "blockdev --setro \"$node\" || {{ echo \"PARTNAME={partition}: $node could not be set read-only: nothing is mounted\"; exit 1; }}; mount -t ext4 -o ro,noload \"$node\" /mm.lower )"
    )
}

/// What walleye's declaration gains for its steps to start the phone from the slot written. As google-walleye-lab's
/// device.toml says them (at 598e0eec): [install.from_android], [install.root_connection] (its key here a path
/// nothing reads) and [install.lease.proven-4-lease]; [install.android] from its
/// [procedures.install-rootfs-on-the-pixel-2]. The start step, [install.partition_root] and
/// [install.way_back.to_bootloader] are that lab's answers (its research step-2-slot-start-answers: the root
/// read-only under a tmpfs overlay at /mm, entered by switch-root; /tmp/walleye-reboot --command bootloader).
/// `receiver` is the tool's own keys for the started image's shell (`RECEIVER`), or none.
fn tables(work: &Work, receiver: &str) -> String {
    format!(
        r#"
[[install.step]]
start = "{{other}}"
via = "fastboot"

[install.from_android]
probe = ["adb", "-s", "{{serial}}", "get-state"]
reboot = ["adb", "-s", "{{serial}}", "reboot", "bootloader"]
fastboot = ["fastboot", "-s", "{{serial}}", "getvar", "product"]
wait = 60

[install.android]
stage = "/data/local/tmp"
by_name = "/dev/block/by-name"
wait = 120
write_wait = 1800

[install.partition_root]
partition = "system_{{other}}"
path = "/mm"
overlay_size_mib = 256
command = "/sbin/init"
check = "test -e /sbin/init"
check_wait = 2

[install.root_connection]
address = "172.16.43.1"
port = 22
user = "root"
key = "/lab/walleye-test-image-ed25519"
wait = 60

[install.lease.{IMAGE}]
path = "/run/walleye/lease"
reach = 90
period = 30
hard_limit = 900

[install.way_back.to_bootloader]
file = "{tool}"
sha256 = "{sha256}"
to = "/tmp/walleye-reboot"
command = "/tmp/walleye-reboot --command bootloader"
{receiver}"#,
        tool = work.file("walleye-reboot"),
        sha256 = hex(TOOL),
    )
}

/// What the tool's table gains to be sent through the started image's own shell: the port its receiver listens on
/// and the receiver, as an `[install.root]` push declares them.
const RECEIVER: &str = "port = 9002\nreceive = \"nc -l -p 9002\"\n";

/// The fixture, a run that returns (`after = "way-back"`, as walleye's own device.toml says), and the tables above.
fn declaration(work: &Work) -> String {
    declaration_with(work, "")
}

fn declaration_with(work: &Work, receiver: &str) -> String {
    let (head, steps) = FIXTURE
        .split_once("[[install.step]]")
        .expect("the fixture declares steps");
    format!(
        "{head}[install]\n{TARGET}after = \"way-back\"\n\n[[install.step]]{steps}{}{KEPT}",
        tables(work, receiver)
    )
}

fn work(tag: &str) -> Work {
    let work = Work::new(&format!("start-{tag}"));
    std::fs::write(work.dir.join("walleye-reboot"), TOOL).unwrap();
    work
}

fn plan_text(work: &Work) -> String {
    plan_text_with(work, "")
}

/// The plan pack makes from the declaration whose tool's table says `receiver` too.
fn plan_text_with(work: &Work, receiver: &str) -> String {
    plan_of(work, &declaration_with(work, receiver))
}

/// The plan pack makes from `declared`, a device.toml's text.
fn plan_of(work: &Work, declared: &str) -> String {
    match steps_plan_text_for_image(declared, &work.packed(), Some(IMAGE)) {
        Ok(StepsPlan::Plan(text)) => text,
        other => panic!("pack made no plan of the declared steps: {other:?}"),
    }
}

/// The plan's run on the stand-in: how it ended, and what it said as it went.
fn run(work: &Work, phone: &mut Stand) -> (Result<(), String>, Vec<String>) {
    run_text(&plan_text(work), phone)
}

fn run_text(text: &str, phone: &mut Stand) -> (Result<(), String>, Vec<String>) {
    let plan = install::read(text).expect("the plan reads");
    let mut said = Vec::new();
    let r = install::run(&plan, phone, &mut |line| said.push(line.to_string()));
    (r, said)
}

fn refused(text: &str) -> String {
    install::read(text).err().expect("the plan was read")
}

/// The plan's text with `table` (a header and its keys, to the next blank line) taken out.
fn without(text: &str, header: &str) -> String {
    let (head, rest) = text
        .split_once(&format!("\n{header}\n"))
        .unwrap_or_else(|| panic!("the plan has no {header}:\n{text}"));
    let tail = rest.split_once("\n\n").map_or("", |(_, tail)| tail);
    format!("{head}\n\n{tail}")
}

#[test]
fn the_dry_run_lists_the_start_the_lease_the_entry_and_the_way_to_the_bootloader() {
    let work = work("dry");
    let plan = work.dir.join("install-steps.toml");
    std::fs::write(&plan, plan_text(&work)).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_image-install"))
        .args(["run", "now", "--dry-run", "--plan"])
        .arg(&plan)
        .output()
        .expect("image-install runs");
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
    let order = [
        at("activate {other} (fastboot)"),
        at("start from {other} (fastboot)"),
        at("wait for the connection 172.16.43.1:23 (60 s)"),
        at("the lease /run/walleye/lease"),
        at("enter the root on system_{other}"),
        at("PARTNAME=system_{other}"),
        at("mount -t tmpfs -o size=256m tmpfs /mm.overlay"),
        at("mount -t overlay -o lowerdir=/mm.lower,upperdir=/mm.overlay/upper,workdir=/mm.overlay/work overlay /mm"),
        at("on the device: switch_root /mm /sbin/init"),
        at("wait for the root's sshd at root@172.16.43.1:22 (60 s)"),
        at("over ssh to root@172.16.43.1:22: sh -c 'test -e /sbin/init'"),
        at("way back once the device was started from {other}"),
        at("way back once an activation was sent"),
        at("way back: fastboot"),
    ];
    assert!(
        order.is_sorted(),
        "the lines are not in their order:\n{said}"
    );
    // the node is set read-only and only then mounted, as ext4 and without a replay of its journal, so that nothing is
    // written to it (slot_start::mount_partition_line says why each); and nothing is unpacked into the root
    assert!(
        lines[at("PARTNAME=system_{other}")].contains(&mounted_unwritten("system_{other}")),
        "{said}"
    );
    assert!(!said.contains("tar -x"), "{said}");
    let back = lines[at("way back once the device was started")];
    assert!(
        back.contains("/tmp/walleye-reboot --command bootloader")
            && back.contains(&hex(TOOL))
            && back.contains("fastboot -s $WALLEYE_SERIAL getvar product"),
        "{back}"
    );
}

#[test]
fn the_run_starts_the_slot_written_keeps_the_lease_enters_the_partition_and_comes_back() {
    let work = work("run");
    let mut phone = Stand::new(At::Android, Faults::default());
    let (r, said) = run(&work, &mut phone);
    r.unwrap_or_else(|e| panic!("{e}\n{}", phone.said()));
    // the slot written holds the images, and the phone was started from it only once it was the active one
    assert_eq!(phone.partitions["system_a"], work.rootfs);
    assert_eq!(phone.partitions["boot_a"], work.boot);
    let connect = phone.pos("connect");
    assert_eq!(phone.ops[connect - 1], "fastboot -s {serial} reboot");
    let order = [
        phone.pos("set_active a"),
        connect,
        phone.pos("shell: mkdir -p /mm.lower /mm.overlay /mm"),
        phone.pos("PARTNAME=system_a"),
        phone.pos("shell: mount -t overlay"),
        phone.pos("shell: switch_root /mm /sbin/init"),
        phone.pos("connect to the root"),
        phone.pos("ssh: sh -c 'test -e /sbin/init'"),
        // the way back: the tool sent, checked and run, the slot set again, and only then the restart
        phone.pos("ssh send:"),
        phone.pos("ssh: sha256sum /tmp/walleye-reboot"),
        phone.pos("ssh: /tmp/walleye-reboot --command bootloader"),
        phone.pos("set_active b"),
        phone.pos("way back: fastboot reboot"),
        phone.pos("back on:"),
    ];
    assert!(order.is_sorted(), "{order:?}\n{}", phone.said());
    assert!(
        phone.ops[phone.pos("PARTNAME=system_a")].contains(&mounted_unwritten("system_a")),
        "{}",
        phone.said()
    );
    assert_eq!(phone.sent["/tmp/walleye-reboot"], TOOL);
    // the lease is written from the image's answer on, in its shell
    assert_eq!(phone.lease.lock().unwrap().first(), Some(&"shell"));
    assert!(
        said.iter()
            .any(|l| l.contains("the lease /run/walleye/lease was written")),
        "{said:?}"
    );
    assert_eq!((phone.active, phone.at), ('b', At::Android));
}

#[test]
fn a_run_that_stays_leaves_the_phone_in_the_root_on_the_slot_written() {
    let work = work("stay");
    let text = plan_text(&work).replace("after = \"way-back\"\n", "");
    let mut phone = Stand::new(At::Android, Faults::default());
    let (r, said) = run_text(&text, &mut phone);
    r.unwrap_or_else(|e| panic!("{e}\n{}", phone.said()));
    assert_eq!((phone.active, phone.at), ('a', At::Root));
    assert_eq!(phone.count("ssh send:"), 0, "{}", phone.said());
    assert!(
        said.last()
            .unwrap()
            .contains("stays in the image of the slot written"),
        "{said:?}"
    );
}

/// Whatever stopped the run, the phone was started once and never restarted after: it waits where it is, on the
/// slot written, and the error says the hand step.
fn nothing_was_restarted(why: &str, phone: &Stand) {
    assert!(
        why.contains("the slot was NOT set back")
            && why.contains("by hand, in the bootloader: fastboot set_active b"),
        "{why}"
    );
    assert!(!why.contains("the device is back"), "{why}");
    // the start is the last restart sent: its image's connection is tried right after it
    let started = phone.pos("connect");
    assert!(phone.ops[started - 1].ends_with("{serial} reboot"));
    assert!(
        !phone.ops[started..]
            .iter()
            .any(|o| o.ends_with(" reboot") || o.contains("reboot bootloader")),
        "{}",
        phone.said()
    );
    assert_eq!(phone.count("set_active b"), 0, "{}", phone.said());
    assert_eq!(phone.active, 'a');
}

#[test]
fn an_image_that_never_answers_is_not_restarted_and_the_hand_step_is_said() {
    let work = work("silent");
    let faults = Faults {
        image_does_not_answer: true,
        ..Faults::default()
    };
    let mut phone = Stand::new(At::Android, faults);
    let why = run(&work, &mut phone).0.expect_err("the run went on");
    assert!(
        why.contains("slot step 4 (start from {other}) failed")
            && why.contains("the image of slot a did not answer at 172.16.43.1:23")
            && why.contains("the device was not brought to its bootloader"),
        "{why}"
    );
    nothing_was_restarted(&why, &phone);
    assert!(
        phone.lease.lock().unwrap().is_empty(),
        "a lease was written"
    );
}

#[test]
fn a_partition_the_image_does_not_name_stops_the_entry_before_the_handover() {
    let work = work("unnamed");
    let faults = Faults {
        partition_is_not_named: true,
        ..Faults::default()
    };
    let mut phone = Stand::new(At::Android, faults);
    let why = run(&work, &mut phone).0.expect_err("the run went on");
    assert!(
        why.contains("the entry of the root on system_{other} failed")
            && why.contains("PARTNAME=system_a names no one block device")
            && why.contains("the root has not taken over")
            && why.contains("no receiver (port, receive)"),
        "{why}"
    );
    assert_eq!(phone.count("switch_root"), 0, "{}", phone.said());
    assert_eq!(phone.count("mount -t overlay"), 0, "{}", phone.said());
    nothing_was_restarted(&why, &phone);
    assert_eq!(phone.at, At::Image);
}

/// Item osfact-stops-at-a-failing-enter-line: a line of the entry that ends with another status than 0 - here the
/// overlay's mount, with the status and the words busybox gave walleye's image (`OVERLAY_REFUSED`) - stops the
/// run there: the error names the line, its status and what it said, nothing is handed over to, and the way back
/// from before the handover is taken (the hand step, said; nothing restarted).
#[test]
fn a_mount_the_image_refuses_stops_the_entry_at_that_line_with_its_status() {
    let work = work("refused");
    let faults = Faults {
        overlay_mount_is_refused: true,
        ..Faults::default()
    };
    let mut phone = Stand::new(At::Android, faults);
    let why = run(&work, &mut phone).0.expect_err("the run went on");
    let (status, text) = OVERLAY_REFUSED;
    // the refused mount, as it was sent, is named with its status and its words
    let refused = phone.pos("shell: mount -t overlay");
    let line = phone.ops[refused].strip_prefix("shell: ").unwrap();
    assert!(
        why.contains("the entry of the root on system_{other} failed")
            && why.contains(&format!("`{line}` ended with status {status}: {text}"))
            && why.contains("the root has not taken over"),
        "{why}"
    );
    // and it is the last line the image's shell was sent
    assert!(
        !phone.ops[refused + 1..]
            .iter()
            .any(|o| o.starts_with("shell:")),
        "{}",
        phone.said()
    );
    assert_eq!(phone.count("switch_root"), 0, "{}", phone.said());
    assert_eq!(phone.count("connect to the root"), 0, "{}", phone.said());
    nothing_was_restarted(&why, &phone);
    assert_eq!(phone.at, At::Image);
}

/// Item osfact-way-back-from-the-image-shell: where the tool's table declares a receiver (`port`, `receive`, read from
/// the device.toml and written into the plan by pack) the same refused mount - the root has not taken over - ends
/// with the tool sent through the image's own shell, the way an `[install.root]` push is: the receiver started on the
/// device, the file sent to its port, the end read, the digest read back, the tool run. The device is in its
/// bootloader, the slot is set back and read back and the device restarted: not the hand step.
#[test]
fn a_mount_the_image_refuses_ends_in_the_bootloader_by_the_tool_sent_through_the_images_shell() {
    let work = work("refused-receiver");
    let text = plan_text_with(&work, RECEIVER);
    assert!(
        text.contains("port = 9002") && text.contains("receive = \"nc -l -p 9002\""),
        "pack wrote no receiver into the plan:\n{text}"
    );
    let faults = Faults {
        overlay_mount_is_refused: true,
        ..Faults::default()
    };
    let mut phone = Stand::new(At::Android, faults);
    let why = run_text(&text, &mut phone).0.expect_err("the run went on");
    let (status, words) = OVERLAY_REFUSED;
    assert!(
        why.contains(&format!("ended with status {status}: {words}"))
            && why.contains(
                "the device reached its bootloader by `/tmp/walleye-reboot --command bootloader`"
            )
            && why.contains("slot b is the active one again")
            && why.contains("the device is back"),
        "{why}"
    );
    assert!(
        !why.contains("the slot was NOT set back") && !why.contains("by hand"),
        "{why}"
    );
    // the tool went through the image's shell: the receiver, the send to its port, the end read, the digest read
    // back, the mode, the command - and only then the slot set back and the restart
    let order = [
        phone.pos("shell: mount -t overlay"),
        phone.pos("shell: ( nc -l -p 9002 > /tmp/walleye-reboot;"),
        phone.pos("send 9002:"),
        phone.pos("shell: cat /tmp/walleye-reboot.status"),
        phone.pos("shell: sha256sum /tmp/walleye-reboot"),
        phone.pos("shell: chmod +x /tmp/walleye-reboot"),
        phone.pos("shell: /tmp/walleye-reboot --command bootloader"),
        phone.pos("set_active b"),
        phone.pos("way back: fastboot reboot"),
        phone.pos("back on:"),
    ];
    assert!(order.is_sorted(), "{order:?}\n{}", phone.said());
    assert_eq!(phone.sent["/tmp/walleye-reboot"], TOOL);
    assert_eq!(phone.count("ssh"), 0, "{}", phone.said());
    assert_eq!(phone.count("switch_root"), 0, "{}", phone.said());
    assert_eq!((phone.active, phone.at), ('b', At::Android));
}

#[test]
fn a_tool_that_arrives_as_other_bytes_through_the_images_shell_is_not_run() {
    let work = work("receiver-changed");
    let faults = Faults {
        overlay_mount_is_refused: true,
        tool_arrives_changed: true,
        ..Faults::default()
    };
    let mut phone = Stand::new(At::Android, faults);
    let why = run_text(&plan_text_with(&work, RECEIVER), &mut phone)
        .0
        .expect_err("the run said the phone was taken back");
    assert!(why.contains("it is not run"), "{why}");
    assert_eq!(phone.count("--command bootloader"), 0, "{}", phone.said());
    assert_eq!(phone.count("chmod"), 0, "{}", phone.said());
    nothing_was_restarted(&why, &phone);
    assert_eq!(phone.at, At::Image);
}

/// Where no receiver is declared the image's shell is not a way: the hand step is said, and its words name the
/// receiver as the other way.
#[test]
fn without_a_receiver_a_root_that_has_not_taken_over_is_the_hand_step_and_says_what_is_missing() {
    let work = work("no-receiver");
    let faults = Faults {
        overlay_mount_is_refused: true,
        ..Faults::default()
    };
    let mut phone = Stand::new(At::Android, faults);
    let why = run(&work, &mut phone).0.expect_err("the run went on");
    assert!(
        why.contains("no receiver (port, receive) is declared for the image's own shell"),
        "{why}"
    );
    assert_eq!(phone.count("send "), 0, "{}", phone.said());
    nothing_was_restarted(&why, &phone);
}

/// A start that enters no root has no ssh to send the tool over: with a receiver declared the tool goes through the
/// image's shell, and the plan needs no `[install.partition_root]` for it.
#[test]
fn a_start_that_enters_no_root_takes_the_tool_through_the_images_shell() {
    let work = work("no-root");
    let declared = declaration_with(&work, RECEIVER);
    let declared = without(
        &without(&declared, "[install.partition_root]"),
        "[install.root_connection]",
    );
    let text = plan_of(&work, &declared);
    assert!(!text.contains("[install.partition_root]"), "{text}");
    let mut phone = Stand::new(At::Android, Faults::default());
    let (r, _) = run_text(&text, &mut phone);
    r.unwrap_or_else(|e| panic!("{e}\n{}", phone.said()));
    assert_eq!(phone.sent["/tmp/walleye-reboot"], TOOL);
    assert_eq!(phone.count("switch_root"), 0, "{}", phone.said());
    assert_eq!(phone.count("ssh"), 0, "{}", phone.said());
    assert_eq!((phone.active, phone.at), ('b', At::Android));
    // without a receiver the same plan is refused, its words naming the receiver as the other way
    let declared = declaration_with(&work, "");
    let declared = without(
        &without(&declared, "[install.partition_root]"),
        "[install.root_connection]",
    );
    let why = steps_plan_text_for_image(&declared, &work.packed(), Some(IMAGE))
        .expect_err("a plan was made");
    assert!(
        why.contains("needs [install.partition_root]") && why.contains("receiver"),
        "{why}"
    );
}

/// A handover whose line lost its answer and did not happen leaves the image's shell alive: the root's ssh is tried
/// first, as the way back sent from the ramdisk does, and the image's shell where that does not take.
#[test]
fn a_handover_that_did_not_happen_sends_the_tool_through_the_image_shell_after_the_ssh_did_not_take(
) {
    let work = work("handover-lost");
    let faults = Faults {
        switch_root_answer_is_lost: true,
        ..Faults::default()
    };
    let mut phone = Stand::new(At::Android, faults);
    let why = run_text(&plan_text_with(&work, RECEIVER), &mut phone)
        .0
        .expect_err("the run went on");
    assert!(
        why.contains("the root's sshd at root@172.16.43.1:22 did not answer after the handover")
            && why.contains(
                "the device reached its bootloader by `/tmp/walleye-reboot --command bootloader`"
            )
            && why.contains("through the image's own shell")
            && why.contains("the device is back"),
        "{why}"
    );
    let order = [
        phone.pos("ssh send:"),
        phone.pos("shell: ( nc -l -p 9002 > /tmp/walleye-reboot;"),
        phone.pos("shell: /tmp/walleye-reboot --command bootloader"),
        phone.pos("back on:"),
    ];
    assert!(order.is_sorted(), "{order:?}\n{}", phone.said());
    assert_eq!((phone.active, phone.at), ('b', At::Android));
}

#[test]
fn where_the_ssh_and_the_image_shell_both_fail_the_error_names_both() {
    let work = work("both-fail");
    let faults = Faults {
        switch_root_answer_is_lost: true,
        tool_arrives_changed: true,
        ..Faults::default()
    };
    let mut phone = Stand::new(At::Android, faults);
    let why = run_text(&plan_text_with(&work, RECEIVER), &mut phone)
        .0
        .expect_err("the run went on");
    assert!(
        why.contains("ssh did not answer")
            && why.contains("from the image's shell too")
            && why.contains("it is not run"),
        "{why}"
    );
    assert_eq!(phone.count("--command bootloader"), 0, "{}", phone.said());
    nothing_was_restarted(&why, &phone);
}

#[test]
fn a_port_without_a_receiver_or_a_receiver_without_a_port_is_refused() {
    let work = work("half-receiver");
    let text = plan_text_with(&work, RECEIVER);
    for (half, missing) in [
        (text.replace("receive = \"nc -l -p 9002\"\n", ""), "receive"),
        (text.replace("port = 9002\n", ""), "port"),
    ] {
        assert_ne!(half, text);
        let why = refused(&half);
        assert!(
            why.contains("[install.way_back.to_bootloader]")
                && why.contains(&format!("needs {missing}")),
            "{why}"
        );
    }
    // and pack refuses the same from the device.toml
    let declared = declaration_with(&work, "port = 9002\n");
    let why = steps_plan_text_for_image(&declared, &work.packed(), Some(IMAGE))
        .expect_err("a plan was made");
    assert!(why.contains("needs receive"), "{why}");
    // the receiver is one command line of words, as a push's
    let open = declaration_with(&work, "port = 9002\nreceive = \"nc -l 'x\"\n");
    let why =
        steps_plan_text_for_image(&open, &work.packed(), Some(IMAGE)).expect_err("a plan was made");
    assert!(why.contains("receive") && why.contains("quotes"), "{why}");
}

#[test]
fn the_dry_run_says_the_way_through_the_images_shell_beside_the_ssh_one() {
    let work = work("dry-receiver");
    let plan = work.dir.join("install-steps.toml");
    std::fs::write(&plan, plan_text_with(&work, RECEIVER)).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_image-install"))
        .args(["run", "now", "--dry-run", "--plan"])
        .arg(&plan)
        .output()
        .expect("image-install runs");
    let said = String::from_utf8_lossy(&out.stdout);
    assert!(
        out.status.success(),
        "the dry run failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let back = said
        .lines()
        .find(|l| l.contains("way back once the device was started"))
        .unwrap_or_else(|| panic!("no way back line in:\n{said}"));
    for needle in [
        "over ssh to root@172.16.43.1:22",
        "through the started image's own shell",
        "port 9002",
        "nc -l -p 9002",
        "/tmp/walleye-reboot",
        hex(TOOL).as_str(),
        "/tmp/walleye-reboot --command bootloader",
    ] {
        assert!(back.contains(needle), "no `{needle}` in: {back}");
    }
}

/// Item osfact-a-failing-switch-root-says-nothing: a switch_root that ends with another status than 0 at once -
/// here a root with no init at the plan's command, with the status and the words walleye's image gave in QEMU
/// (`NO_INIT_IN_THE_FOREGROUND`) - ends the run at that line, named with its status and its words: the root's
/// sshd is not waited for, nothing is handed over to, and the way back is the one from before the handover.
#[test]
fn a_switch_root_that_fails_at_once_ends_the_run_with_its_status_and_words() {
    let (status, text) = switch_root_answer(NO_INIT_IN_THE_FOREGROUND);
    // the capture itself: the image refused, and said which file is no executable of the root
    assert_eq!(status, 2, "{text}");
    assert!(
        text.contains("/mm/sbin/no-init is not an executable of the root"),
        "{text}"
    );
    let work = work("no-init");
    let faults = Faults {
        root_holds_no_init: true,
        ..Faults::default()
    };
    let mut phone = Stand::new(At::Android, faults);
    let why = run(&work, &mut phone).0.expect_err("the run went on");
    let sent = phone.pos("switch_root");
    let line = phone.ops[sent].strip_prefix("shell: ").unwrap();
    assert!(
        why.contains("the entry of the root on system_{other} failed")
            && why.contains(&format!("`{line}` ended with status {status}: {text}"))
            && why.contains("the root has not taken over"),
        "{why}"
    );
    // the root's sshd was not waited for, and nothing was sent over its ssh
    assert_eq!(phone.count("connect to the root"), 0, "{}", phone.said());
    assert_eq!(phone.count("ssh"), 0, "{}", phone.said());
    nothing_was_restarted(&why, &phone);
    assert_eq!(phone.at, At::Image);
    // the lease was never written over the root's ssh
    assert!(
        !phone.lease.lock().unwrap().contains(&"ssh"),
        "a lease was written over ssh"
    );
}

#[test]
fn a_root_whose_check_fails_is_left_by_the_tool_and_the_slot_is_set_back() {
    let work = work("check");
    let faults = Faults {
        check_fails: true,
        ..Faults::default()
    };
    let mut phone = Stand::new(At::Android, faults);
    let why = run(&work, &mut phone).0.expect_err("the run went on");
    assert!(
        why.contains("the check `sh -c 'test -e /sbin/init'` did not hold within 2 s")
            && why.contains(
                "the device reached its bootloader by `/tmp/walleye-reboot --command bootloader`"
            )
            && why.contains("slot b is the active one again")
            && why.contains("the device is back"),
        "{why}"
    );
    assert_eq!((phone.active, phone.at), ('b', At::Android));
}

#[test]
fn a_root_that_never_comes_up_or_a_tool_that_does_not_take_restarts_nothing() {
    let work = work("stuck");
    for faults in [
        Faults {
            root_does_not_come_up: true,
            ..Faults::default()
        },
        Faults {
            tool_does_not_reach_the_bootloader: true,
            ..Faults::default()
        },
    ] {
        let mut phone = Stand::new(At::Android, faults);
        let why = run(&work, &mut phone)
            .0
            .expect_err("the run said the phone was taken back");
        assert!(
            why.contains("the device was not brought to its bootloader"),
            "{why}"
        );
        nothing_was_restarted(&why, &phone);
    }
}

#[test]
fn a_tool_that_arrives_as_other_bytes_is_not_run() {
    let work = work("tool");
    let faults = Faults {
        tool_arrives_changed: true,
        ..Faults::default()
    };
    let mut phone = Stand::new(At::Android, faults);
    let why = run(&work, &mut phone)
        .0
        .expect_err("the run said the phone was taken back");
    assert!(why.contains("it is not run"), "{why}");
    assert_eq!(phone.count("--command bootloader"), 0, "{}", phone.said());
    nothing_was_restarted(&why, &phone);
    assert_eq!(phone.at, At::Root);
}

#[test]
fn a_start_is_read_only_after_its_activation_with_what_its_image_needs() {
    // a folder of its own: tests of one binary run together
    let work = work("read-refused");
    let text = plan_text(&work);
    // no connection: nothing would say the slot started
    let why = refused(&without(&text, "[install.connection]"));
    assert!(why.contains("needs [install.connection]"), "{why}");
    // a start with no activation before it
    let unactivated = text.replace(
        "[[install.slot_step]]\nactivate = \"{other}\"\nvia = \"fastboot\"\n",
        "",
    );
    assert_ne!(unactivated, text);
    let why = refused(&unactivated);
    assert!(why.contains("a start follows the activation"), "{why}");
    // a start of a named slot
    let named = text.replace("start = \"{other}\"", "start = \"a\"");
    let why = refused(&named);
    assert!(why.contains("only {other}"), "{why}");
    // a root on a partition the plan does not write
    let unwritten = text.replace(
        "partition = \"system_{other}\"",
        "partition = \"vendor_{other}\"",
    );
    let why = refused(&unwritten);
    assert!(
        why.contains("vendor_{other}") && why.contains("no step of the plan writes it"),
        "{why}"
    );
    // a root with no ssh of its own
    let why = refused(&without(&text, "[install.root_connection]"));
    assert!(why.contains("needs [install.root_connection]"), "{why}");
    // a run that returns with no way to the bootloader: a restart alone would start the slot written again
    let why = refused(&without(&text, "[install.way_back.to_bootloader]"));
    assert!(
        why.contains("needs [install.way_back.to_bootloader]"),
        "{why}"
    );
    // waits past the image's hard limit
    let slow = text.replace("check_wait = 2", "check_wait = 900");
    let why = refused(&slow);
    assert!(why.contains("past hard_limit 900 s"), "{why}");
}

#[test]
fn what_belongs_to_a_start_is_not_read_in_a_plan_without_one() {
    let work = work("no-start");
    let text = plan_text(&work);
    let no_start = text.replace(
        "[[install.slot_step]]\nstart = \"{other}\"\nvia = \"fastboot\"\n",
        "",
    );
    assert_ne!(no_start, text);
    let why = refused(&no_start);
    assert!(
        why.contains("belongs to a plan that starts the device from the slot it wrote"),
        "{why}"
    );
    // pack refuses a declaration that says a start's own tables and starts nothing, naming the table
    let declared = declaration(&work).replace(
        "[[install.step]]\nstart = \"{other}\"\nvia = \"fastboot\"\n",
        "",
    );
    let why = steps_plan_text(&declared, &work.packed()).expect_err("a plan was made");
    assert!(
        why.contains("[install.partition_root] is declared and no [[install.step]] starts"),
        "{why}"
    );
    let declared = without(&declared, "[install.partition_root]");
    let why = steps_plan_text(&declared, &work.packed()).expect_err("a plan was made");
    assert!(
        why.contains("[install.way_back.to_bootloader] is declared"),
        "{why}"
    );
    // and carries none of what the declaration says for its boots from RAM into a plan of steps that start nothing
    let declared = without(&declared, "[install.way_back.to_bootloader]");
    let Ok(StepsPlan::Plan(plain)) = steps_plan_text(&declared, &work.packed()) else {
        panic!("pack made no plan of the declared steps")
    };
    for table in [
        "[install.connection]",
        "[install.root_connection]",
        "[install.lease]",
    ] {
        assert!(!plain.contains(table), "{table} is in:\n{plain}");
    }
}

#[test]
fn a_tool_that_is_not_the_declared_one_stops_the_run_before_anything_is_written() {
    let work = work("other-tool");
    let text = plan_text(&work);
    std::fs::write(work.dir.join("walleye-reboot"), b"another tool").unwrap();
    let mut phone = Stand::new(At::Android, Faults::default());
    let why = run_text(&text, &mut phone).0.expect_err("the run went on");
    assert!(
        why.contains("before slot step 1") && why.contains("is not the declared tool"),
        "{why}"
    );
    assert!(
        phone.ops.is_empty(),
        "the phone was asked: {}",
        phone.said()
    );
}

#[test]
fn a_command_that_runs_another_file_than_the_tool_sent_is_refused() {
    let work = work("other-command");
    let text = plan_text(&work);
    let other = text.replace(
        "command = \"/tmp/walleye-reboot --command bootloader\"",
        "command = \"/sbin/reboot bootloader\"",
    );
    assert_ne!(other, text);
    let why = refused(&other);
    assert!(why.contains("its first word is not to"), "{why}");
    let slash = text.replace("path = \"/mm\"", "path = \"/mm/\"");
    let why = refused(&slash);
    assert!(why.contains("with no `/` at its end"), "{why}");
}

#[test]
fn a_pack_that_names_no_image_is_refused_where_the_started_image_reads_a_lease() {
    let work = work("no-image");
    let why = steps_plan_text(&declaration(&work), &work.packed()).expect_err("a plan was made");
    assert!(why.contains("--image"), "{why}");
}

/// Item osfact-image-proves-its-started-slot: the line walleye's started image's own shell runs to say the slot it
/// started from - its kernel's command line holds the word the bootloader gives it (tests/fixtures/slot/SOURCES.md).
const STARTED_SLOT: &str = r"sed -n 's/.*androidboot\.slot_suffix=\([^ ]*\).*/\1/p' /proc/cmdline";

/// The declaration with `[install.connection] started_slot` and the tool's receiver (the image's shell is a way
/// back where the root is not entered).
fn declaration_asking(work: &Work) -> String {
    let declared = declaration_with(work, RECEIVER);
    let asked = declared.replacen(
        "[install.connection]\n",
        &format!("[install.connection]\nstarted_slot = '''{STARTED_SLOT}'''\n"),
        1,
    );
    assert_ne!(asked, declared, "the fixture has no [install.connection]");
    asked
}

fn plan_asking(work: &Work) -> String {
    plan_of(work, &declaration_asking(work))
}

#[test]
fn an_image_that_started_the_slot_it_was_on_before_is_not_entered_and_the_way_back_is_taken() {
    let work = work("old-slot");
    let text = plan_asking(&work);
    assert!(
        text.contains("started_slot") && text.contains("androidboot"),
        "pack wrote no started_slot into the plan:\n{text}"
    );
    let faults = Faults {
        image_is_on_the_old_slot: true,
        ..Faults::default()
    };
    let mut phone = Stand::new(At::Android, faults);
    let why = run_text(&text, &mut phone).0.expect_err("the run went on");
    // both slots are named: the one the image says, and the one the plan wrote and activated
    assert!(
        why.contains("the image says it started from slot b")
            && why.contains("the slot written and activated is slot a"),
        "{why}"
    );
    // nothing of the root's entry was sent: no folder, no partition looked for, no mount, no handover
    for entry in ["mkdir", "PARTNAME", "mount", "switch_root"] {
        assert_eq!(phone.count(entry), 0, "{entry} in:\n{}", phone.said());
    }
    assert_eq!(phone.count("connect to the root"), 0, "{}", phone.said());
    // the way back from before the handover: the tool through the image's shell, the slot set back, the restart
    let order = [
        phone.pos("/proc/cmdline"),
        phone.pos("shell: ( nc -l -p 9002 > /tmp/walleye-reboot;"),
        phone.pos("shell: /tmp/walleye-reboot --command bootloader"),
        phone.pos("set_active b"),
        phone.pos("way back: fastboot reboot"),
        phone.pos("back on:"),
    ];
    assert!(order.is_sorted(), "{order:?}\n{}", phone.said());
    assert!(
        why.contains("the device reached its bootloader") && why.contains("the device is back"),
        "{why}"
    );
    assert_eq!((phone.active, phone.at), ('b', At::Android));
}

#[test]
fn an_image_that_started_the_slot_written_is_entered_after_it_said_so() {
    let work = work("slot-written");
    let mut phone = Stand::new(At::Android, Faults::default());
    let (r, said) = run_text(&plan_asking(&work), &mut phone);
    r.unwrap_or_else(|e| panic!("{e}\n{}", phone.said()));
    // asked once the image answers, before anything of the root's entry
    let order = [
        phone.pos("connect"),
        phone.pos("shell: sh -c "),
        phone.pos("shell: mkdir -p /mm.lower /mm.overlay /mm"),
        phone.pos("shell: switch_root /mm /sbin/init"),
        phone.pos("connect to the root"),
    ];
    assert!(order.is_sorted(), "{order:?}\n{}", phone.said());
    assert!(
        phone.ops[order[1]].contains("/proc/cmdline"),
        "{}",
        phone.said()
    );
    assert_eq!(phone.count("/proc/cmdline"), 1, "{}", phone.said());
    assert!(
        said.iter().any(|l| l.contains("slot the started image")),
        "{said:?}"
    );
    assert_eq!((phone.active, phone.at), ('b', At::Android));
}

#[test]
fn an_answer_that_names_no_slot_is_refused_as_another_slot_is() {
    let work = work("no-slot");
    let faults = Faults {
        image_names_no_slot: true,
        ..Faults::default()
    };
    let mut phone = Stand::new(At::Android, faults);
    let why = run_text(&plan_asking(&work), &mut phone)
        .0
        .expect_err("the run went on");
    assert!(
        why.contains("the started image said \"\", which names neither _a nor _b")
            && why.contains("the slot written and activated is slot a"),
        "{why}"
    );
    assert_eq!(phone.count("mkdir"), 0, "{}", phone.said());
    assert_eq!((phone.active, phone.at), ('b', At::Android));
}

#[test]
fn a_line_that_fails_in_the_image_stops_the_run_before_the_root_with_its_status() {
    let work = work("line-fails");
    let text = plan_asking(&work).replace("sed -n", "no-such-command -n");
    let mut phone = Stand::new(At::Android, Faults::default());
    let why = run_text(&text, &mut phone).0.expect_err("the run went on");
    assert!(why.contains("ended with status 127"), "{why}");
    assert_eq!(phone.count("mkdir"), 0, "{}", phone.said());
}

#[test]
fn the_slot_the_image_says_is_asked_of_a_start_that_hands_over_and_of_no_other_plan() {
    let work = work("asked-where");
    let text = plan_asking(&work);
    // no start: the key is named
    let no_start = text.replace(
        "[[install.slot_step]]\nstart = \"{other}\"\nvia = \"fastboot\"\n",
        "",
    );
    assert_ne!(no_start, text);
    let why = refused(&no_start);
    assert!(
        why.contains("[install.connection] started_slot belongs to a plan that starts the device"),
        "{why}"
    );
    // a start that hands nothing over asks nothing of its image
    let left = without(&text, "[install.partition_root]");
    let left = without(&left, "[install.root_connection]");
    let left = without(&left, "[install.lease]");
    let left = without(&left, "[install.way_back.to_bootloader]").replace(
        "start = \"{other}\"\n",
        "start = \"{other}\"\nhand_over = false\n",
    );
    let why = refused(&left.replace("after = \"way-back\"\n", ""));
    assert!(
        why.contains(
            "[install.connection] started_slot belongs to a start that hands the device over"
        ),
        "{why}"
    );
    // a plan of boots from RAM has no slot to ask of
    let ram = include_str!("fixtures/plans/walleye-root-in-ram.toml");
    let asked = ram.replacen(
        "[install.connection]\n",
        "[install.connection]\nstarted_slot = \"cat /proc/cmdline\"\n",
        1,
    );
    assert_ne!(asked, ram);
    let why = refused(&asked);
    assert!(
        why.contains("[install.connection] started_slot belongs to a plan with slot steps"),
        "{why}"
    );
    // the declaration of such a start is not packed, naming the key
    let declared = declaration_asking(&work).replace(
        "[[install.step]]\nstart = \"{other}\"\nvia = \"fastboot\"\n",
        "",
    );
    let declared = without(
        &without(&declared, "[install.partition_root]"),
        "[install.way_back.to_bootloader]",
    );
    let why = steps_plan_text(&declared, &work.packed()).expect_err("a plan was made");
    assert!(
        why.contains(
            "[install.connection] started_slot is declared and no [[install.step]] starts"
        ),
        "{why}"
    );
}

#[test]
fn the_line_is_one_shell_line_and_nothing_else() {
    let work = work("line-form");
    let text = plan_asking(&work);
    for (bad, said) in [
        ("started_slot = \"\"", "empty"),
        ("started_slot = \"echo 'x\"", "quotes"),
    ] {
        let declared = text.lines().map(|l| match l.starts_with("started_slot") {
            true => bad,
            false => l,
        });
        let why = refused(&declared.collect::<Vec<_>>().join("\n"));
        assert!(why.contains("started_slot") && why.contains(said), "{why}");
    }
}

#[test]
fn the_dry_run_lists_the_line_and_what_it_must_say_or_says_that_the_slot_is_not_asked() {
    let work = work("dry-asking");
    let dry = |text: String| {
        let plan = work.dir.join("install-steps.toml");
        std::fs::write(&plan, text).unwrap();
        let out = Command::new(env!("CARGO_BIN_EXE_image-install"))
            .args(["run", "now", "--dry-run", "--plan"])
            .arg(&plan)
            .output()
            .expect("image-install runs");
        assert!(
            out.status.success(),
            "the dry run failed: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8_lossy(&out.stdout).into_owned()
    };
    let said = dry(plan_asking(&work));
    let lines: Vec<&str> = said.lines().collect();
    let at = |needle: &str| {
        lines
            .iter()
            .position(|l| l.contains(needle))
            .unwrap_or_else(|| panic!("no line with `{needle}` in:\n{said}"))
    };
    let asked = at("androidboot");
    assert!(
        [
            at("the lease /run/walleye/lease"),
            asked,
            at("enter the root on system_{other}")
        ]
        .is_sorted(),
        "{said}"
    );
    assert!(
        lines[asked].contains("{other}") && lines[asked].contains("/proc/cmdline"),
        "{}",
        lines[asked]
    );
    // without the key the image's slot is not asked, and the dry run says so
    let said = dry(plan_text(&work));
    let line = said
        .lines()
        .find(|l| l.contains("not asked"))
        .unwrap_or_else(|| panic!("the dry run says nothing of the image's slot:\n{said}"));
    assert!(
        line.contains("not known") && line.contains("started_slot"),
        "{line}"
    );
}

#[test]
fn without_the_key_a_plan_asks_nothing_of_the_image_and_enters_as_before() {
    let work = work("not-asked");
    let faults = Faults {
        image_is_on_the_old_slot: true,
        ..Faults::default()
    };
    let mut phone = Stand::new(At::Android, faults);
    let (r, _) = run(&work, &mut phone);
    r.unwrap_or_else(|e| panic!("{e}\n{}", phone.said()));
    assert_eq!(phone.count("/proc/cmdline"), 0, "{}", phone.said());
}
