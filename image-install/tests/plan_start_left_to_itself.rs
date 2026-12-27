//! One declaration, two installs of one device (item osfact-packs-a-start-left-to-itself; raised by
//! google-walleye-lab #1973, its research fallback-on-the-pin): a device.toml whose start step hands the device
//! over (a lease kept, the root on the partition entered, a way to the bootloader) and says
//! `also_left_to_itself = true` packs into two plans - install-steps.toml, the hand-over, and
//! install-steps-left-to-itself.toml, the same writes, activation and start with `hand_over = false` and none of
//! a hand-over's tables. On osfact 0.42.0 the second needed a second declaration: `hand_over = false` beside
//! `[install.partition_root]` is refused, as it still is where the start says nothing else.
//! The device is the stand-in of tests/common/phone.rs (it is not a phone; a phone's run is its keeper's).

mod common;

use common::phone::{hex, At, Faults, Stand, Work};
use image_install::install;
use image_install::plan::{
    left_to_itself_plan_text, steps_plan_text_for_image, write_steps_plans, StepsPlan,
    LEFT_TO_ITSELF_PLAN, STEPS_PLAN,
};
use std::process::Command;

const FIXTURE: &str = include_str!("fixtures/google-walleye/device.toml");

/// The image whose init reads the lease, as walleye's device.toml names it.
const IMAGE: &str = "proven-4-lease";

/// The tool that takes walleye's images to the bootloader; here a file of known bytes (the stand-in runs nothing).
const TOOL: &[u8] = b"a tool that restarts into the bootloader";

/// A hand-over's own tables: each is in the hand-over's plan and in no plan of a start left to itself.
const OF_A_HAND_OVER: [&str; 4] = [
    "[install.partition_root]",
    "[install.way_back.to_bootloader]",
    "[install.lease]",
    "[install.root_connection]",
];

/// What walleye's declaration says for its steps to start the phone from the slot written and hand it over (as
/// tests/install_slot_start.rs, from google-walleye-lab's device.toml), with the start step's lines as `start`.
fn declaration(work: &Work, start: &str) -> String {
    let (head, steps) = FIXTURE
        .split_once("[[install.step]]")
        .expect("the fixture declares steps");
    format!(
        r#"{head}[install]
after = "way-back"

[[install.step]]{steps}
[[install.step]]
start = "{{other}}"
via = "fastboot"
{start}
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
"#,
        tool = work.file("walleye-reboot"),
        sha256 = hex(TOOL),
    )
}

const BOTH: &str = "also_left_to_itself = true\n";

fn work(tag: &str) -> Work {
    let work = Work::new(&format!("left-{tag}"));
    std::fs::write(work.dir.join("walleye-reboot"), TOOL).unwrap();
    work
}

fn made(plan: Result<StepsPlan, String>) -> String {
    match plan {
        Ok(StepsPlan::Plan(text)) => text,
        other => panic!("pack made no plan: {other:?}"),
    }
}

fn hand_over_plan(work: &Work, start: &str) -> String {
    made(steps_plan_text_for_image(
        &declaration(work, start),
        &work.packed(),
        Some(IMAGE),
    ))
}

fn left_to_itself_plan(work: &Work) -> String {
    made(left_to_itself_plan_text(
        &declaration(work, BOTH),
        &work.packed(),
    ))
}

/// The plan's `[[install.slot_step]]` tables, each as its lines.
fn slot_steps(plan: &str) -> Vec<&str> {
    plan.split("\n\n")
        .filter(|table| table.trim_start().starts_with("[[install.slot_step]]"))
        .collect()
}

#[test]
fn one_declaration_packs_the_hand_over_and_the_start_left_to_itself() {
    let work = work("both");
    let hand_over = hand_over_plan(&work, BOTH);
    let left = left_to_itself_plan(&work);

    // the hand-over is the plan the declaration made before it said the second: the key reaches no plan
    assert_eq!(hand_over, hand_over_plan(&work, ""));
    for table in OF_A_HAND_OVER {
        assert!(hand_over.contains(table), "{table} is not in:\n{hand_over}");
        assert!(!left.contains(table), "{table} is in:\n{left}");
    }

    // the same writes and activation, and the start says it hands nothing over
    let (handed, stays) = (slot_steps(&hand_over), slot_steps(&left));
    assert_eq!(handed.len(), 4, "{hand_over}");
    assert_eq!(handed[..3], stays[..3]);
    assert!(!handed[3].contains("hand_over"), "{}", handed[3]);
    assert!(stays[3].contains("start = \"{other}\""), "{}", stays[3]);
    assert!(stays[3].contains("hand_over = false"), "{}", stays[3]);

    // what is sent to no one is not taken back: the declared after = "way-back" is the hand-over's
    let after = |plan: &str| install::read(plan).expect("the plan reads").install.after;
    assert_eq!(after(&hand_over), install::After::WayBack);
    assert_eq!(after(&left), install::After::Stay);
    // the started image is heard on the declared connection
    assert!(left.contains("[install.connection]"), "{left}");
}

#[test]
fn the_start_left_to_itself_holds_the_same_slot_rules() {
    let work = work("slot-rules");
    let after = "after = \"way-back\"\n";
    let declared = declaration(&work, BOTH)
        .replace(after, &format!("{after}target_slot = \"a\"\n"))
        + "\n[procedures.promote]\nkept_slot = \"b\"\n";
    let left = made(left_to_itself_plan_text(&declared, &work.packed()));
    assert!(
        left.contains("target_slot = \"a\"") && left.contains("kept_slot = \"b\""),
        "{left}"
    );
}

#[test]
fn a_pack_writes_the_two_plans_side_by_side() {
    let work = work("files");
    let out = work.dir.join("out");
    std::fs::create_dir_all(&out).unwrap();
    let device = work.dir.join("device.toml");
    write_steps_plans(
        &out,
        &device,
        &declaration(&work, BOTH),
        &work.packed(),
        Some(IMAGE),
    )
    .expect("the plans are written");
    // a written plan is the plan's text, and names the declaration it was made from
    let written = |name: &str| -> toml::Value {
        let text =
            std::fs::read_to_string(out.join(name)).unwrap_or_else(|e| panic!("OUT/{name}: {e}"));
        let mut plan: toml::Value = toml::from_str(&text).unwrap();
        let named = plan["install"]
            .as_table_mut()
            .unwrap()
            .remove("declaration")
            .unwrap_or_else(|| panic!("OUT/{name} names no declaration"));
        assert_eq!(named["path"].as_str(), device.to_str(), "OUT/{name}");
        plan
    };
    let made_of = |text: String| -> toml::Value { toml::from_str(&text).unwrap() };
    assert_eq!(STEPS_PLAN, "install-steps.toml");
    assert_eq!(LEFT_TO_ITSELF_PLAN, "install-steps-left-to-itself.toml");
    assert_eq!(written(STEPS_PLAN), made_of(hand_over_plan(&work, BOTH)));
    assert_eq!(
        written(LEFT_TO_ITSELF_PLAN),
        made_of(left_to_itself_plan(&work))
    );

    // a declaration that says no second install leaves no second file
    let one = work.dir.join("one");
    std::fs::create_dir_all(&one).unwrap();
    write_steps_plans(
        &one,
        &device,
        &declaration(&work, ""),
        &work.packed(),
        Some(IMAGE),
    )
    .expect("the plan is written");
    assert!(one.join(STEPS_PLAN).exists());
    assert!(!one.join(LEFT_TO_ITSELF_PLAN).exists());
}

#[test]
fn the_plan_of_the_start_left_to_itself_lists_and_runs_with_nothing_sent() {
    let work = work("run");
    let text = left_to_itself_plan(&work);
    let file = work.dir.join(LEFT_TO_ITSELF_PLAN);
    std::fs::write(&file, &text).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_image-install"))
        .args(["run", "now", "--dry-run", "--plan"])
        .arg(&file)
        .output()
        .expect("image-install runs");
    let listed = String::from_utf8_lossy(&out.stdout);
    assert!(
        out.status.success(),
        "the dry run failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        listed.contains("start from {other} with no hand-over"),
        "{listed}"
    );

    let plan = install::read(&text).expect("the plan reads");
    let mut phone = Stand::new(At::Android, Faults::default());
    let mut said = Vec::new();
    install::run(&plan, &mut phone, &mut |line| said.push(line.to_string()))
        .unwrap_or_else(|why| panic!("the run stopped: {why}\n{}", phone.said()));
    assert_eq!(
        phone.count("walleye-reboot"),
        0,
        "the tool was sent to an image left to itself:\n{}",
        phone.said()
    );
    assert_eq!(
        phone.count("way back"),
        0,
        "a way back was taken from an image left to itself:\n{}",
        phone.said()
    );
}

#[test]
fn a_declaration_that_says_no_second_install_packs_one_plan() {
    let work = work("one");
    match left_to_itself_plan_text(&declaration(&work, ""), &work.packed()) {
        Ok(StepsPlan::NotMade(why)) => {
            assert!(why.contains("also_left_to_itself"), "{why}")
        }
        other => panic!("a second plan was made, or refused: {other:?}"),
    }
}

#[test]
fn the_second_install_is_a_handing_over_starts_to_say() {
    let work = work("refused");
    // a start that already hands nothing over has no second install beside it
    let stays_already = declaration(&work, "hand_over = false\nalso_left_to_itself = true\n");
    let why =
        left_to_itself_plan_text(&stays_already, &work.packed()).expect_err("a plan was made");
    assert!(
        why.contains("also_left_to_itself") && why.contains("hand_over = false"),
        "{why}"
    );
    // and only a start says it
    let on_an_activation = declaration(&work, BOTH).replacen(
        "activate = \"{other}\"",
        "activate = \"{other}\"\nalso_left_to_itself = true",
        1,
    );
    let why =
        left_to_itself_plan_text(&on_an_activation, &work.packed()).expect_err("a plan was made");
    assert!(
        why.contains("`also_left_to_itself`") && why.contains("start"),
        "{why}"
    );
    // hand_over = false beside a hand-over's tables stays refused: one start, one plan
    let why = steps_plan_text_for_image(
        &declaration(&work, "hand_over = false\n"),
        &work.packed(),
        Some(IMAGE),
    )
    .expect_err("a plan was made");
    assert!(
        why.contains("[install.partition_root]") && why.contains("hand_over = false"),
        "{why}"
    );
}

/// Item osfact-image-proves-its-started-slot: the line that asks the started image its slot is a hand-over's own, in
/// the connection the start left to itself shares with it: the hand-over's plan carries it, the plan of the start
/// left to itself hears the image on the same connection and asks nothing of it.
#[test]
fn the_line_that_asks_the_started_image_its_slot_is_in_the_hand_over_and_not_in_the_start_left_to_itself(
) {
    let work = work("asks");
    let asked = declaration(&work, BOTH).replacen(
        "[install.connection]\n",
        "[install.connection]\nstarted_slot = \"cat /proc/cmdline\"\n",
        1,
    );
    let (hand_over, left) = (
        made(steps_plan_text_for_image(
            &asked,
            &work.packed(),
            Some(IMAGE),
        )),
        made(left_to_itself_plan_text(&asked, &work.packed())),
    );
    assert!(hand_over.contains("started_slot"), "{hand_over}");
    assert!(
        left.contains("[install.connection]") && !left.contains("started_slot"),
        "{left}"
    );
}
