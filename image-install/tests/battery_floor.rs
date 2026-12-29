//! A device's battery floor, held at its bootloader (`[install.battery]` and `[health] battery_floor_mv`): the battery
//! is asked as soon as the device answers in fastboot, before anything is read from it or sent to it, on every way a
//! plan reaches fastboot but the way back's own; under the floor, or with no answer that reads as a voltage, nothing
//! more is sent and the way back is taken. The devices are the stand-ins of tests/common (they are not phones); what
//! they say of the battery is what walleye's bootloader said (tests/fixtures/slot/SOURCES.md): 4367 mV.

mod common;

use common::disk::{self, hex_sha256};
use common::phone::{At, Faults, Stand, Work};
use common::walleye::declaration;
use common::write::{boot_image, root_image, Lab, IMAGE, MIB, SURYA};
use image_install::install;
use image_install::plan::{
    check_plan, plan_text, steps_plan_text, write_put_back_plans, write_steps_plans, Images,
    StepsPlan,
};
use std::process::Command;

/// The battery's question, as a stand-in records it.
const ASK: &str = "fastboot -s {serial} getvar battery-voltage";
const QUESTION: &str = "\n[install.battery]\nvariable = \"battery-voltage\"\n";

/// Walleye's declaration with its floor (google-walleye-lab device.toml says 3700) and the bootloader's variable.
fn walleye(floor_mv: u32) -> String {
    format!(
        "{}\n[health]\nbattery_floor_mv = {floor_mv}\n{QUESTION}",
        declaration()
    )
}

fn steps_text(declaration: &str, work: &Work) -> String {
    match steps_plan_text(declaration, &work.packed()) {
        Ok(StepsPlan::Plan(text)) => text,
        other => panic!("no plan of the declared steps: {other:?}"),
    }
}

/// The plan of slot steps of `declaration`, run on a phone found in Android.
fn run_steps(work: &Work, declaration: &str, faults: Faults) -> (Result<(), String>, Stand) {
    let plan = install::read(&steps_text(declaration, work)).expect("the plan reads");
    let mut phone = Stand::new(At::Android, faults);
    let done = install::run(&plan, &mut phone, &mut |_| {});
    (done, phone)
}

fn holds(said: &str, words: &[&str]) {
    for word in words {
        assert!(said.contains(word), "no `{word}` in: {said}");
    }
}

/// Nothing was written, activated or staged, and the phone is back on its system.
fn assert_untouched(phone: &Stand) {
    for sent in ["flash", "erase", "set_active", "push "] {
        assert_eq!(phone.count(sent), 0, "`{sent}` was sent:\n{}", phone.said());
    }
    assert_eq!(phone.partitions["system_a"], b"stock system_a");
    assert_eq!(phone.partitions["boot_a"], b"stock boot_a");
    assert_eq!((phone.active, phone.at), ('b', At::Android));
}

#[test]
fn a_battery_above_the_floor_is_asked_at_each_arrival_before_anything_else_and_the_run_goes_on() {
    let work = Work::new("battery-held");
    let (done, phone) = run_steps(&work, &walleye(3700), Faults::default());
    done.unwrap_or_else(|e| panic!("{e}\n{}", phone.said()));
    assert_eq!(phone.partitions["boot_a"], work.boot);
    // the slot read, the flash after android-dd, the activation after the flash's read-back
    assert_eq!(phone.count(ASK), 3, "{}", phone.said());
    for (at, _) in phone.ops.iter().enumerate().filter(|(_, o)| *o == ASK) {
        assert!(
            phone.ops[at - 1].ends_with("getvar product"),
            "something came between the answer in fastboot and the battery:\n{}",
            phone.said()
        );
    }
    assert!(phone.pos(ASK) < phone.pos("getvar current-slot"));
    // the way back asks nothing: the slot is set back whatever the battery says
    assert!(
        !phone.ops[phone.pos("set_active a")..]
            .iter()
            .any(|o| o == ASK),
        "{}",
        phone.said()
    );

    // and the only thing a declared floor adds to what a run sends is that question
    let (done, today) = run_steps(&work, &declaration(), Faults::default());
    done.expect("the run without a floor");
    let without: Vec<&String> = phone.ops.iter().filter(|o| *o != ASK).collect();
    assert_eq!(without, today.ops.iter().collect::<Vec<_>>());
    assert_eq!(today.count("battery-voltage"), 0, "{}", today.said());
    assert!(!steps_text(&declaration(), &work).contains("[install.battery]"));
}

#[test]
fn a_battery_under_the_floor_writes_nothing_and_takes_the_way_back() {
    let work = Work::new("battery-under");
    let (done, phone) = run_steps(&work, &walleye(4400), Faults::default());
    let why = done.expect_err("a run under the floor went on");
    holds(
        &why,
        &["4367 mV", "4400 mV", "written by this run: nothing"],
    );
    assert_untouched(&phone);
    let asked = phone.pos(ASK);
    assert_eq!(
        &phone.ops[asked + 1..],
        [
            "way back: fastboot reboot",
            "back on: adb -s {serial} get-state"
        ],
        "{}",
        phone.said()
    );
}

#[test]
fn a_battery_the_bootloader_does_not_say_refuses() {
    let work = Work::new("battery-silent");
    let faults = Faults {
        battery_silent_from: Some(1),
        ..Faults::default()
    };
    let (done, phone) = run_steps(&work, &walleye(3700), faults);
    let why = done.expect_err("a run with no reading went on");
    holds(&why, &["not known", "3700 mV", "did not end in time"]);
    assert_untouched(&phone);
    assert_eq!(phone.count("way back"), 1, "{}", phone.said());
}

/// No phone's answer: a form nobody captured is not guessed at.
#[test]
fn an_answer_that_does_not_read_as_a_voltage_refuses() {
    let work = Work::new("battery-form");
    let faults = Faults {
        battery_says: Some("battery-voltage: 3812mV\nFinished. Total time: 0.000s\n"),
        ..Faults::default()
    };
    let (done, phone) = run_steps(&work, &walleye(3700), faults);
    let why = done.expect_err("an unread answer went on");
    holds(&why, &["not known", "3812mV", "3700 mV"]);
    assert_untouched(&phone);
}

/// The battery sags while the run writes from Android: the next arrival in the bootloader refuses, before the flash
/// or before the activation, and says what the run had written.
#[test]
fn a_later_arrival_refuses_and_says_what_is_written() {
    for (from, boot, flashes) in [(2, "boot_a as before", 0), (3, "boot_a new", 1)] {
        let work = Work::new(&format!("battery-sag-{from}"));
        let faults = Faults {
            battery_silent_from: Some(from),
            ..Faults::default()
        };
        let (done, phone) = run_steps(&work, &walleye(3700), faults);
        let why = done.expect_err("a later arrival with no reading went on");
        holds(
            &why,
            &["not known", "system_a new", boot, "nothing activated"],
        );
        assert_eq!(phone.count("set_active"), 0, "{}", phone.said());
        assert_eq!(phone.count("flash"), flashes, "{}", phone.said());
        assert_eq!((phone.active, phone.at), ('b', At::Android));
    }
}

/// A boot from memory on a phone that runs a system: asked once it is brought to fastboot, before the boot.
#[test]
fn a_boot_from_memory_asks_once_the_phone_is_in_fastboot() {
    let work = Work::new("battery-boot");
    let text = plan_text(&walleye(4400), &work.packed()).expect("a plan of the boot");
    let plan = install::read(&text).expect("the plan reads");
    let mut phone = Stand::new(At::Android, Faults::default());
    let why = install::run(&plan, &mut phone, &mut |_| {}).expect_err("under the floor");
    holds(&why, &["4367 mV", "4400 mV", "nothing was written"]);
    assert_eq!(phone.count(" boot "), 0, "{}", phone.said());
    let asked = phone.pos(ASK);
    assert!(phone.ops[asked - 1].ends_with("getvar product"));
    assert_eq!(phone.count("way back"), 1, "{}", phone.said());
    assert_eq!(phone.at, At::Android);
}

#[test]
fn the_dry_run_says_it_will_ask_and_against_which_floor() {
    let work = Work::new("battery-dry");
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
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8_lossy(&out.stdout).into_owned()
    };
    let said = dry(steps_text(&walleye(3700), &work));
    let at = |needle: &str| {
        said.find(needle)
            .unwrap_or_else(|| panic!("no `{needle}` in:\n{said}"))
    };
    assert!(at("getvar battery-voltage") < at("read the slot"), "{said}");
    at("at least 3700 mV");
    let without = dry(steps_text(&declaration(), &work));
    assert!(!without.contains("getvar battery-voltage"), "{without}");
}

#[test]
fn a_question_without_a_floor_or_of_no_one_word_is_refused() {
    let work = Work::new("battery-declared");
    let floorless = format!("{}{QUESTION}", declaration());
    let why = image_install::install_tables::check(&floorless).expect_err("no floor");
    holds(&why, &["[install.battery]", "battery_floor_mv"]);
    assert!(steps_plan_text(&floorless, &work.packed()).is_err());
    let words = walleye(3700).replace("\"battery-voltage\"", "\"battery voltage\"");
    let why = image_install::install_tables::check(&words).expect_err("two words");
    holds(&why, &["[install.battery] variable"]);
    // a floor nothing asks for is not image-install's to read: whatever it says passes, as before
    let odd = format!("{}\n[health]\nbattery_floor_mv = \"3700\"\n", declaration());
    image_install::install_tables::check(&odd).expect("passed over");
    let why = image_install::install_tables::check(&format!("{odd}{QUESTION}"))
        .expect_err("no number of millivolts");
    holds(&why, &["[install.battery]", "battery_floor_mv"]);
    // a plan written by hand says it too
    let text = steps_text(&walleye(3700), &work).replace("\"battery-voltage\"", "\"-w\"");
    let why = install::read(&text).err().expect("no variable");
    holds(&why, &["[install.battery] variable"]);
}

#[test]
fn a_plan_is_held_to_the_floor_its_declaration_says() {
    let work = Work::new("battery-plan");
    let file = work.dir.join("device.toml");
    let written = |declaration: &str| {
        std::fs::write(&file, declaration).unwrap();
        write_steps_plans(&work.dir, &file, declaration, &work.packed(), None)
            .expect("the plan is written");
        std::fs::read_to_string(work.dir.join("install-steps.toml")).unwrap()
    };
    let text = written(&walleye(3700));
    check_plan("install-steps.toml", &text).expect("it reads as made");
    for (from, to) in [
        ("floor_mv = 3700", "floor_mv = 3000"),
        (
            "[install.battery]\nvariable = \"battery-voltage\"\nfloor_mv = 3700\n",
            "",
        ),
    ] {
        assert!(text.contains(from), "{text}");
        let why = check_plan("install-steps.toml", &text.replace(from, to))
            .expect_err("a plan of another floor passed");
        holds(&why, &["[install.battery]"]);
    }
    // the device's floor raised since: the plan is made again
    std::fs::write(&file, walleye(3800)).unwrap();
    let why = check_plan("install-steps.toml", &text).expect_err("an old floor passed");
    holds(&why, &["reads differently"]);

    // where no question is declared, the device's floor is not the plan's concern, as before
    let undeclared =
        |floor: u32| format!("{}\n[health]\nbattery_floor_mv = {floor}\n", declaration());
    let text = written(&undeclared(3700));
    std::fs::write(&file, undeclared(3800)).unwrap();
    check_plan("install-steps.toml", &text).expect("the plan still reads as made");
}

/// surya's declaration with a write table, its floor (3700, its own `[health]`) as said and the question.
fn surya_lab(name: &str, floor_mv: u32, restart_word: bool) -> Lab {
    let lab = Lab::new(name);
    let surya = SURYA.replace(
        "battery_floor_mv = 3700",
        &format!("battery_floor_mv = {floor_mv}"),
    );
    let mut declaration = format!("{surya}{}{QUESTION}", lab.table(9001));
    if restart_word {
        declaration = declaration.replace(
            "stall_wait = 60\n",
            "stall_wait = 60\nrestart_word = \"bootloader\"\n",
        );
    }
    lab.declare(&declaration);
    lab.images(
        &root_image(0x5eed_0001, 2 * MIB, "debian"),
        &boot_image(0x5eed_0002, MIB),
    );
    lab.write_plan();
    lab
}

fn plan_of(lab: &Lab, file: &str) -> install::Plan {
    install::read(&std::fs::read_to_string(lab.dir.join(file)).unwrap()).expect("the plan reads")
}

/// A plan of writes, on a device found in its bootloader: asked before the writer is booted.
#[test]
fn a_write_by_name_asks_before_the_writer_is_booted() {
    let write = |lab: &Lab, faults: disk::Faults| {
        let mut stand = disk::Stand::surya();
        stand.faults = faults;
        let done = install::run_partition(
            &plan_of(lab, "install-write.toml"),
            "boot",
            &mut stand,
            &mut |_| {},
        );
        (done, stand)
    };

    let held = surya_lab("battery-write-held", 3700, false);
    let (done, stand) = write(&held, disk::Faults::default());
    done.unwrap_or_else(|e| panic!("{e}\n{}", stand.said()));
    assert_eq!(stand.ops[0], ASK, "{}", stand.said());
    assert!(stand.ops[1].starts_with("boot "), "{}", stand.said());
    assert_eq!(
        hex_sha256(&stand.disks[0].read(0, MIB as u64)),
        hex_sha256(&boot_image(0x5eed_0002, MIB))
    );

    let under = surya_lab("battery-write-under", 4400, false);
    let silent = disk::Faults {
        battery_silent: true,
        ..disk::Faults::default()
    };
    for (lab, faults, words) in [
        (&under, disk::Faults::default(), ["4367 mV", "4400 mV"]),
        (&held, silent, ["not known", "3700 mV"]),
    ] {
        let (done, stand) = write(lab, faults);
        let why = done.expect_err("a write under the floor");
        holds(&why, &words);
        holds(&why, &["nothing was written by this run"]);
        assert_eq!(stand.ops.len(), 3, "{}", stand.said());
        assert_eq!(stand.ops[0], ASK);
        assert!(stand.ops[1].starts_with("way back "), "{}", stand.said());
        assert_eq!(stand.ops[2], "back on");
    }

    // a plan whose way back ends in the bootloader is sent nothing: it is where such a plan means it to be
    let word = surya_lab("battery-write-word", 4400, true);
    let (done, stand) = write(&word, disk::Faults::default());
    let why = done.expect_err("a write under the floor");
    holds(&why, &["no restart is sent", "is in its bootloader"]);
    assert_eq!(stand.ops, [ASK, "back on"], "{}", stand.said());

    // and the dry run says of each what a refusal of it does
    let listed = |lab: &Lab| {
        install::commands_for(&plan_of(lab, "install-write.toml"), Some("boot"))
            .expect("the plan lists")
            .into_iter()
            .find(|line| line.contains("getvar battery-voltage"))
            .expect("a line of the question")
    };
    holds(&listed(&under), &["at least 4400 mV", "takes its way back"]);
    holds(
        &listed(&word),
        &[
            "at least 4400 mV",
            "sends no restart, the phone left in its bootloader",
        ],
    );
}

/// Every plan made of a declaration that asks carries the question and the floor: here the boot alone too.
#[test]
fn every_plan_made_carries_the_floor() {
    let lab = surya_lab("battery-plans", 3700, false);
    for file in ["install.toml", "install-write.toml"] {
        let text = std::fs::read_to_string(lab.dir.join(file)).unwrap();
        holds(
            &text,
            &["[install.battery]\nvariable = \"battery-voltage\"\nfloor_mv = 3700\n"],
        );
    }
    // the bootloader refuses the image, so that the boot alone is run: the stand-in takes no push of a root
    let mut stand = disk::Stand::surya();
    stand.faults.boot_refused = true;
    install::run(&plan_of(&lab, "install.toml"), &mut stand, &mut |_| {})
        .expect_err("a refused boot");
    assert_eq!(stand.ops[0], ASK, "{}", stand.said());
    assert!(stand.ops[1].starts_with("boot "), "{}", stand.said());
}

/// The second question's ask, as a stand-in records it.
const ASK_OK: &str = "fastboot -s {serial} getvar battery-soc-ok";
const OK_QUESTION: &str = "\n[install.battery.ok]\nvariable = \"battery-soc-ok\"\nword = \"yes\"\n";
const GOES_ON: &str = "not_passed = \"goes on\"";

/// The put-back plan of the declared steps, made as `plan --put-back` makes it.
fn put_back_text(declaration: &str, work: &Work) -> String {
    let file = work.dir.join("device.toml");
    std::fs::write(&file, declaration).unwrap();
    write_put_back_plans(&work.dir, &file, declaration, &work.packed(), None, false)
        .expect("the put-back plan is written");
    std::fs::read_to_string(work.dir.join("install-steps-put-back.toml")).unwrap()
}

/// `text` run on a phone found in Android, its operations logged as a real run's: what was said, and the log.
fn run_logged(
    work: &Work,
    text: &str,
    faults: Faults,
) -> (Result<(), String>, Stand, String, String) {
    let plan = install::read(text).expect("the plan reads");
    let mut phone = Stand::new(At::Android, faults);
    let log = work.dir.join("install.log");
    let _ = std::fs::remove_file(&log);
    let mut said = String::new();
    let done = install::run_logged(&plan, &mut phone, &log, &mut |line| {
        said.push_str(line);
        said.push('\n');
    });
    (done, phone, said, std::fs::read_to_string(&log).unwrap())
}

/// Every write of the plan was carried out: both partitions, the slot made active (and, the declaration's
/// `after = "way-back"` then, set back).
fn assert_written(work: &Work, phone: &Stand) {
    assert_eq!(phone.partitions["boot_a"], work.boot, "{}", phone.said());
    assert_eq!(
        &phone.partitions["system_a"][..work.rootfs.len()],
        work.rootfs
    );
    assert_eq!(phone.count("set_active a"), 1, "{}", phone.said());
}

#[test]
fn a_put_back_plan_under_the_floor_runs_every_step_and_says_and_logs_the_reading() {
    let work = Work::new("back-under");
    let text = put_back_text(&walleye(4400), &work);
    let (done, phone, said, log) = run_logged(&work, &text, Faults::default());
    done.unwrap_or_else(|e| panic!("{e}\n{}", phone.said()));
    assert_written(&work, &phone);
    for heard in [&said, &log] {
        holds(heard, &["under the floor", "4367 mV", "4400 mV", GOES_ON]);
        // every arrival asked and answered, each in words
        assert_eq!(heard.matches(GOES_ON).count(), 3, "{heard}");
    }
    assert_eq!(phone.count(ASK), 3, "{}", phone.said());

    // one above the floor says so, and nothing of it reads as under
    let work = Work::new("back-above");
    let text = put_back_text(&walleye(3700), &work);
    let (done, phone, said, log) = run_logged(&work, &text, Faults::default());
    done.unwrap_or_else(|e| panic!("{e}\n{}", phone.said()));
    for heard in [&said, &log] {
        holds(heard, &["at or above the floor", "4367 mV", "3700 mV"]);
        assert!(!heard.contains("under the floor"), "{heard}");
        assert!(!heard.contains(GOES_ON), "{heard}");
    }
}

#[test]
fn a_put_back_plan_with_no_answer_goes_on_and_says_it_is_not_known() {
    let work = Work::new("back-silent");
    let text = put_back_text(&walleye(3700), &work);
    let faults = Faults {
        battery_silent_from: Some(1),
        ..Faults::default()
    };
    let (done, phone, said, log) = run_logged(&work, &text, faults);
    done.unwrap_or_else(|e| panic!("{e}\n{}", phone.said()));
    assert_written(&work, &phone);
    for heard in [&said, &log] {
        holds(heard, &["not known", "did not end in time", GOES_ON]);
    }
}

#[test]
fn the_dry_run_says_which_of_the_two_the_plan_does() {
    let work = Work::new("back-dry");
    let lines = |text: String| {
        let plan = install::read(&text).expect("the plan reads");
        install::commands_for(&plan, None)
            .expect("the plan lists")
            .into_iter()
            .find(|line| line.contains("getvar battery-voltage"))
            .expect("a line of the question")
    };
    let plain = lines(steps_text(&walleye(3700), &work));
    holds(&plain, &["at least 3700 mV", "writes nothing more"]);
    assert!(!plain.contains("goes on"), "{plain}");
    let back = lines(put_back_text(&walleye(3700), &work));
    holds(&back, &["at least 3700 mV", GOES_ON, "whatever"]);
    assert!(!back.contains("writes nothing more"), "{back}");

    let ok = format!("{}{OK_QUESTION}", walleye(3700));
    holds(
        &lines(steps_text(&ok, &work)),
        &["getvar battery-soc-ok", "`yes`", "writes nothing more"],
    );
}

/// The word is under the sum of what the plan was made from: a hand that writes it in, or takes it out, is told.
#[test]
fn a_going_on_word_edited_by_hand_is_refused_like_any_edited_plan() {
    let work = Work::new("back-edited");
    let declaration = walleye(3700);
    let file = work.dir.join("device.toml");
    std::fs::write(&file, &declaration).unwrap();
    write_steps_plans(&work.dir, &file, &declaration, &work.packed(), None).expect("the plans");
    let plain = std::fs::read_to_string(work.dir.join("install-steps.toml")).unwrap();
    let back = put_back_text(&declaration, &work);
    assert!(!plain.contains("not_passed"), "{plain}");
    assert!(back.contains(GOES_ON), "{back}");
    check_plan("install-steps.toml", &plain).expect("the plain plan reads as made");
    check_plan("install-steps-put-back.toml", &back).expect("the put-back plan reads as made");

    let written_in = plain.replace(
        "floor_mv = 3700\n",
        &format!("floor_mv = 3700\n{GOES_ON}\n"),
    );
    let taken_out = back.replace(&format!("{GOES_ON}\n"), "");
    for edited in [written_in, taken_out] {
        assert_ne!(edited, plain);
        assert_ne!(edited, back);
        let why = check_plan("edited.toml", &edited).expect_err("an edited word passed");
        holds(&why, &["not_passed", "after the plan was made"]);
    }
    // a word with no declaration to hold it to is not run
    let start = back.find("[install.declaration]").expect("named");
    let end = start + back[start + 1..].find("\n[").expect("a table after it") + 2;
    let unnamed = format!("{}{}", &back[..start], &back[end..]);
    let why = check_plan("unnamed.toml", &unnamed).expect_err("an unchecked word passed");
    holds(&why, &["goes on", "declaration"]);
}

#[test]
fn only_put_back_makes_a_going_on_plan_and_it_writes_no_other() {
    let lab = surya_lab("battery-put-back-cli", 3700, false);
    let plain: Vec<(&str, String)> = ["install.toml", "install-write.toml"]
        .into_iter()
        .map(|f| (f, std::fs::read_to_string(lab.dir.join(f)).unwrap()))
        .collect();
    let back = lab.dir.join("install-write-put-back.toml");
    assert!(!back.exists(), "plan made one unasked");
    let run = |more: &[&str]| {
        let out = Command::new(env!("CARGO_BIN_EXE_image-install"))
            .args(["plan", "now", "--device", "device.toml"])
            .args(["--set", "image-set.json"])
            .args(more)
            .current_dir(&lab.dir)
            .output()
            .expect("image-install runs");
        let said = format!(
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        (out.status.success(), said)
    };
    let (ok, said) = run(&["--put-back", "--dry-run"]);
    assert!(ok, "{said}");
    holds(&said, &["install-write-put-back.toml"]);
    assert!(!back.exists(), "a dry run wrote");

    let (ok, said) = run(&["--put-back"]);
    assert!(ok, "{said}");
    holds(&std::fs::read_to_string(&back).unwrap(), &[GOES_ON]);
    for (file, text) in &plain {
        let now = std::fs::read_to_string(lab.dir.join(file)).unwrap();
        assert_eq!(&now, text, "{file} was made again");
        assert!(!now.contains("not_passed"), "{now}");
    }

    // nothing is held back where nothing is asked: no put-back plan is made of such a declaration
    let text = std::fs::read_to_string(lab.dir.join("device.toml")).unwrap();
    lab.declare(&text.replace(QUESTION, ""));
    let (ok, said) = run(&["--put-back"]);
    assert!(!ok, "{said}");
    holds(&said, &["--put-back", "[install.battery]"]);
}

/// A partition half written is repaired by its plan of writes on a battery under the floor, or not known.
#[test]
fn a_put_back_write_by_name_is_not_held_back() {
    let lab = surya_lab("battery-repair", 4400, false);
    let file = lab.dir.join("device.toml");
    let declaration = std::fs::read_to_string(&file).unwrap();
    let images = plan_of(&lab, "install-write.toml");
    let sums = |name: &str| {
        let image = images.install.image.iter().find(|m| m.name == name);
        image.map_or_else(
            || (lab.file("root.tar.gz"), "1".repeat(64)),
            |m| (m.file.clone(), m.sha256.clone()),
        )
    };
    let images = Images {
        rootfs: sums("rootfs"),
        boot: sums("boot"),
        root: sums("root"),
    };
    write_put_back_plans(&lab.dir, &file, &declaration, &images, Some(IMAGE), false)
        .expect("the put-back plan");
    let plan = plan_of(&lab, "install-write-put-back.toml");
    check_plan(
        "install-write-put-back.toml",
        &std::fs::read_to_string(lab.dir.join("install-write-put-back.toml")).unwrap(),
    )
    .expect("a put-back plan of writes reads as made");
    let mut stand = disk::Stand::surya();
    let mut said = String::new();
    install::run_partition(&plan, "boot", &mut stand, &mut |line| {
        said.push_str(line);
        said.push('\n');
    })
    .unwrap_or_else(|e| panic!("{e}\n{}", stand.said()));
    holds(&said, &["4367 mV", "4400 mV", GOES_ON]);
    assert_eq!(
        hex_sha256(&stand.disks[0].read(0, MIB as u64)),
        hex_sha256(&boot_image(0x5eed_0002, MIB))
    );
}

#[test]
fn a_declared_ok_word_is_asked_after_the_voltage_and_any_other_answer_refuses() {
    let declaration = format!("{}{OK_QUESTION}", walleye(3700));
    let work = Work::new("ok-yes");
    let (done, phone) = run_steps(&work, &declaration, Faults::default());
    done.unwrap_or_else(|e| panic!("{e}\n{}", phone.said()));
    assert_eq!(phone.count(ASK_OK), 3, "{}", phone.said());
    assert_eq!(phone.pos(ASK_OK), phone.pos(ASK) + 1, "{}", phone.said());

    for (name, answer, words) in [
        ("ok-no", "battery-soc-ok: no\n", "battery-soc-ok: no"),
        ("ok-unread", "battery-soc-ok:yes\n", "not known"),
        ("ok-empty", "", "not known"),
    ] {
        let work = Work::new(name);
        let faults = Faults {
            battery_ok_says: Some(answer),
            ..Faults::default()
        };
        let (done, phone) = run_steps(&work, &declaration, faults);
        let why = done.expect_err("an answer that is not the word went on");
        holds(&why, &[words, "battery-soc-ok", "yes"]);
        assert_untouched(&phone);
    }

    // a plan that puts back goes on past it too, and says the answer
    let work = Work::new("ok-back");
    let text = put_back_text(&declaration, &work);
    let faults = Faults {
        battery_ok_says: Some("battery-soc-ok: no\n"),
        ..Faults::default()
    };
    let (done, phone, said, log) = run_logged(&work, &text, faults);
    done.unwrap_or_else(|e| panic!("{e}\n{}", phone.said()));
    assert_written(&work, &phone);
    for heard in [&said, &log] {
        holds(
            heard,
            &["battery-soc-ok: no", GOES_ON, "at or above the floor"],
        );
    }
}

#[test]
fn an_ok_question_of_no_one_word_is_refused_and_no_declaration_says_goes_on() {
    for (from, to) in [
        ("\"battery-soc-ok\"", "\"battery soc\""),
        ("\"yes\"", "\"\""),
    ] {
        let declaration = format!("{}{OK_QUESTION}", walleye(3700)).replace(from, to);
        let why = image_install::install_tables::check(&declaration).expect_err("no one word");
        holds(&why, &["[install.battery.ok]"]);
    }
    let declaration = format!("{}{GOES_ON}\n", walleye(3700));
    let why = image_install::install_tables::check(&declaration).expect_err("declared");
    holds(&why, &["not_passed"]);
}
