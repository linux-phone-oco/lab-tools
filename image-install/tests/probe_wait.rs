//! How long the plan's probe (`[install.from_android] probe`) may take is the lab's fact: `probe_wait` of the
//! declaration, 5 s where it is not said, as before the key. The lab's probe may reach a system of its own, not
//! Android: walleye's goes through the door to its own Debian root, where the first answer after 20 s of quiet took
//! 7.3 s (measured on walleye, 4 of 4, reported by its builders against image-install 0.6.0).
//!
//! The host commands are real ones (`sh`), run by the real device (`device::Live`); only the boot is stood in.

use image_install::device::Live;
use image_install::install::{self, Device, Shell, WayBack};
use image_install::plan::{plan_text, Images};
use image_install::probe::Probe;

const FIXTURE: &str = include_str!("fixtures/google-walleye/device.toml");
const WALLEYE: &str = include_str!("fixtures/walleye-present/device.toml");

fn packed() -> Images {
    Images {
        rootfs: ("rootfs.img".into(), "2".repeat(64)),
        boot: ("boot.img".into(), "0".repeat(64)),
        root: ("root.tar.gz".into(), "1".repeat(64)),
    }
}

/// The declaration whose probe takes `probe_takes` seconds, with `more` in its `[install.from_android]`. The phone
/// is in fastboot once `reboot` has made the file `mark`.
fn declaration(probe_takes: u32, more: &str, mark: &str) -> String {
    format!(
        "{FIXTURE}\n[install.from_android]\n\
         probe = [\"sh\", \"-c\", \"sleep {probe_takes}\", \"{{serial}}\"]\n\
         reboot = [\"sh\", \"-c\", \"touch {mark}\", \"{{serial}}\"]\n\
         fastboot = [\"sh\", \"-c\", \"test -e {mark}\", \"{{serial}}\"]\n\
         wait = 10\n{more}"
    )
}

fn plan(declaration: &str) -> install::Plan {
    let text = plan_text(declaration, &packed()).expect("a plan of the declaration");
    install::read(&text).expect("the plan reads")
}

/// The real device's host commands; the boot is where the test stops.
struct UpToTheBoot(Live);

impl Device for UpToTheBoot {
    fn once(&mut self, argv: &[String], limit_s: u32) -> Result<(), String> {
        self.0.once(argv, limit_s)
    }
    fn host(&mut self, argv: &[String], wait_s: u32) -> Result<(), String> {
        self.0.host(argv, wait_s)
    }
    fn boot(&mut self, _: &str) -> Result<(), String> {
        Err("the test stops at the boot".into())
    }
    fn connect(&mut self, _: u32) -> Result<(), String> {
        panic!("nothing is booted")
    }
    fn shell(&mut self, _: &str, _: u32) -> Result<Shell, String> {
        panic!("nothing is booted")
    }
    fn send(&mut self, _: u16, _: &str, _: u32) -> Result<u64, String> {
        panic!("nothing is booted")
    }
    fn way_back(&mut self, _: &WayBack) -> Result<(), String> {
        Ok(())
    }
    fn back_on(&mut self, _: &[String], _: u32) -> Result<(), String> {
        Ok(())
    }
}

/// What a run of the plan of `declaration(7, more, ..)` ended with.
fn run_with_a_probe_of_7_s(tag: &str, more: &str) -> String {
    let mark = std::env::temp_dir().join(format!("probe-wait-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_file(&mark);
    let plan = plan(&declaration(7, more, mark.to_str().unwrap()));
    let mut device = UpToTheBoot(Live::new("SERIAL".into(), None));
    let why = install::run(&plan, &mut device, &mut |_| {}).expect_err("it stops at the boot");
    let _ = std::fs::remove_file(&mark);
    why
}

#[test]
fn a_probe_that_answers_at_7_s_is_waited_for_where_the_declaration_gives_it_20() {
    let why = run_with_a_probe_of_7_s("given-20", "probe_wait = 20\n");
    assert!(
        why.starts_with("step 1 ") && why.contains("the test stops at the boot"),
        "the probe did not pass: {why}"
    );
}

#[test]
fn without_the_key_the_probe_is_cut_at_5_s_and_the_words_name_it_and_its_bound() {
    let why = run_with_a_probe_of_7_s("not-given", "");
    assert!(
        why.starts_with("before step 1 (bring the phone to fastboot) failed: "),
        "{why}"
    );
    assert!(
        why.contains(
            "the plan's probe (`sh -c sleep 7 {serial}`) did not answer with status 0 within 5 s \
             (sh did not end within 5 s)"
        ),
        "{why}"
    );
    assert!(!why.contains("adb"), "no adb is used: {why}");
}

#[test]
fn the_dry_run_says_the_probes_bound_and_names_no_system_the_plan_does_not() {
    for (more, bound) in [("", 5), ("probe_wait = 20\n", 20)] {
        let said = install::commands(&plan(&declaration(0, more, "/nonexistent"))).unwrap();
        assert!(
            said[0].contains(&format!(
                "ends with status 0 within {bound} s (the running system answers)"
            )),
            "{said:?}"
        );
        assert!(!said[0].contains("Android"), "{said:?}");
    }
}

#[test]
fn a_probe_wait_out_of_1_to_120_is_refused_by_every_reader() {
    for out in [0, 121] {
        let declared = declaration(0, &format!("probe_wait = {out}\n"), "/nonexistent");
        let plan_of = plan_text(&declared, &packed()).expect_err("out of range");
        // what `lpoco-lab manifest check` and `image-install probe` read a declaration by
        let check = image_install::install_tables::check(&declared).expect_err("out of range");
        for why in [plan_of, check] {
            assert!(why.contains("probe_wait is 1 to 120"), "{out}: {why}");
        }
    }
    for held in [1, 120] {
        plan(&declaration(
            0,
            &format!("probe_wait = {held}\n"),
            "/nonexistent",
        ));
    }
}

#[test]
fn a_plan_of_a_declaration_without_the_key_does_not_say_it() {
    let text = plan_text(&declaration(0, "", "/nonexistent"), &packed()).unwrap();
    assert!(!text.contains("probe_wait"), "{text}");
}

#[test]
fn the_schema_holds_probe_wait_to_its_range() {
    let schema: serde_json::Value = serde_json::from_str(&image_install::schema::of(
        image_install::schema::Kind::Install,
    ))
    .unwrap();
    let key = &schema["definitions"]["InstallFromAndroid"]["properties"]["probe_wait"];
    assert_eq!(
        (&key["minimum"], &key["maximum"]),
        (&1.into(), &120.into()),
        "{key}"
    );
}

/// The waits for the system to answer a restart try the probe again and again: each try has the declared time too.
#[test]
fn a_try_of_the_probe_in_a_wait_has_the_declared_time() {
    let mut device = Live::new("SERIAL".into(), None);
    let probe = ["sh", "-c", "sleep 2"].map(String::from);
    // a try of the 10 s a try has by itself would see it end within the 4 s of the wait
    let why = device
        .host_tries(&probe, 4, 1)
        .expect_err("no try of 1 s sees a probe of 2 s end");
    assert!(why.contains("sh did not end within 1 s"), "{why}");
}

/// A run writes its log through a device of its own over the real one.
#[test]
fn the_log_of_a_run_hands_the_declared_time_on() {
    let mut device = Waits::default();
    let probe = ["sh", "-c", "true"].map(String::from);
    let _ = image_install::log::Logged::new(&mut device, Box::new(std::io::sink()))
        .host_tries(&probe, 4, 1);
    assert_eq!(device.0, [(4, Some(1))]);
}

#[test]
fn the_probes_dry_run_says_the_time_of_a_try_where_one_is_declared() {
    let fixed =
        "fastboot = [\"fastboot\", \"-s\", \"{serial}\", \"getvar\", \"product\"]\nwait = 60";
    let given = WALLEYE.replace(fixed, &format!("{fixed}\nprobe_wait = 20"));
    let said = |declaration: &str| Probe::of(declaration).expect("a probe").said().join("\n");
    assert!(
        said(&given).contains(" s, a try up to 20 s), "),
        "{}",
        said(&given)
    );
    assert!(!said(WALLEYE).contains("a try up to"), "{}", said(WALLEYE));
}

/// What a wait for the system was asked: its whole time, and the time of a try where one was said.
#[derive(Default)]
struct Waits(Vec<(u32, Option<u32>)>);

impl Device for Waits {
    fn host(&mut self, _: &[String], wait_s: u32) -> Result<(), String> {
        self.0.push((wait_s, None));
        Err("asked".into())
    }
    fn host_tries(&mut self, _: &[String], wait_s: u32, try_s: u32) -> Result<(), String> {
        self.0.push((wait_s, Some(try_s)));
        Err("asked".into())
    }
    fn boot(&mut self, _: &str) -> Result<(), String> {
        panic!("nothing is booted")
    }
    fn connect(&mut self, _: u32) -> Result<(), String> {
        panic!("nothing is booted")
    }
    fn shell(&mut self, _: &str, _: u32) -> Result<Shell, String> {
        panic!("nothing is booted")
    }
    fn send(&mut self, _: u16, _: &str, _: u32) -> Result<u64, String> {
        panic!("nothing is booted")
    }
    fn way_back(&mut self, _: &WayBack) -> Result<(), String> {
        panic!("nothing is taken back")
    }
    fn back_on(&mut self, _: &[String], _: u32) -> Result<(), String> {
        panic!("nothing is taken back")
    }
}

#[test]
fn the_wait_for_android_gives_each_try_the_declared_time_and_names_the_probe() {
    let fixed =
        "fastboot = [\"fastboot\", \"-s\", \"{serial}\", \"getvar\", \"product\"]\nwait = 60";
    assert!(WALLEYE.contains(fixed));
    let given = WALLEYE.replace(fixed, &format!("{fixed}\nprobe_wait = 20"));
    let mut tried = Vec::new();
    for declaration in [WALLEYE, given.as_str()] {
        let mut device = Waits::default();
        let why = Probe::of(declaration)
            .expect("a probe of the declaration")
            .run(&mut device)
            .expect_err("the stand-in answers nothing");
        assert!(
            why.starts_with("the plan's probe (`adb -s {serial} get-state`) did not answer"),
            "{why}"
        );
        tried.extend(device.0.iter().map(|(_, try_s)| *try_s));
    }
    assert_eq!(tried, [None, Some(20)]);
}
