//! What a petter line says, asked of the program's own declaration (cli::line): a lab's check of an image's init
//! asks this instead of reading the flags as text. Sources: cli.rs's declaration; the rule's refusals are lib.rs's;
//! that the lease, the watchdog and its driver have no default is the contract of item lease-petter-shared.

use lpoco_lease_petter::cli::line;

const BOUNDS: &str = "--window 180 --hard-limit 900 --lease-ahead 120";
const PATHS: &str = "--lease /run/a/lease --watchdog /dev/watchdog0 --watchdog-driver qcom_wdt";

fn args(text: &str) -> Vec<String> {
    text.split_whitespace().map(String::from).collect()
}

#[test]
fn a_line_is_read_with_its_one_default() {
    let l = line(&args(&format!("{BOUNDS} {PATHS} --root /mm"))).unwrap();
    assert_eq!(
        (
            l.limits.window_s(),
            l.limits.hard_s(),
            l.limits.lease_ahead_s()
        ),
        (180, Some(900), 120)
    );
    assert_eq!(l.root.as_deref(), Some("/mm"));
    assert_eq!(
        (l.lease.as_str(), l.watchdog.as_str(), l.beat_s),
        ("/run/a/lease", "/dev/watchdog0", 2)
    );
    assert_eq!(l.watchdog_driver, "qcom_wdt");
    assert_eq!(
        line(&args(&format!("{BOUNDS} {PATHS}"))).unwrap().root,
        None
    );
}

#[test]
fn the_fall_back_and_the_end_of_a_boot_are_the_lines_to_choose() {
    use lpoco_lease_petter::FallBack;
    let plain = line(&args(&format!("{BOUNDS} {PATHS}"))).unwrap();
    assert_eq!(plain.fall_back, FallBack::Restart);
    let endless = "--window 300 --hard-limit none --lease-ahead 660 --fall-back bootloader";
    let l = line(&args(&format!("{endless} {PATHS}"))).unwrap();
    assert_eq!(l.fall_back, FallBack::Bootloader);
    assert_eq!(l.limits.hard_s(), None);
    assert_eq!(lpoco_lease_petter::hard_limit(" 900\n"), Ok(Some(900)));
    assert_eq!(FallBack::of("bootloader\n"), Ok(FallBack::Bootloader));
    for wrong in [
        format!("{BOUNDS} {PATHS} --fall-back recovery"),
        format!("--window 180 --hard-limit never --lease-ahead 120 {PATHS}"),
    ] {
        assert!(line(&args(&wrong)).is_err(), "{wrong}");
    }
}

/// `lpoco list` asks every lpoco-* program it finds for its version, and refuses one that gives none.
#[test]
fn the_program_says_its_version() {
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_lpoco-lease-petter"))
        .arg("--version")
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    assert_eq!(
        String::from_utf8_lossy(&out.stdout),
        format!("lpoco-lease-petter {}\n", env!("CARGO_PKG_VERSION"))
    );
}

/// No default names the lease, the watchdog or its driver: they are the image's to say.
#[test]
fn a_line_without_a_required_value_is_refused_by_its_name() {
    let whole = [
        "--window 180",
        "--hard-limit 900",
        "--lease-ahead 120",
        "--lease /run/a/lease",
        "--watchdog /dev/watchdog0",
        "--watchdog-driver qcom_wdt",
    ];
    for gone in whole {
        let rest: Vec<&str> = whole.into_iter().filter(|w| *w != gone).collect();
        let flag = gone.split(' ').next().unwrap();
        let e = line(&args(&rest.join(" "))).expect_err(gone);
        assert_eq!(e, format!("required and not given: {flag}"), "{gone}");
    }
    assert_eq!(
        line(&args(BOUNDS)).expect_err("no paths"),
        "required and not given: --lease, --watchdog, --watchdog-driver"
    );
}

/// The GUARDED line is three fields with single spaces between: the device and the driver may hold none.
#[test]
fn a_watchdog_or_driver_with_white_space_is_refused() {
    let base = format!("{BOUNDS} --lease /run/a/lease");
    for (watchdog, driver) in [("/dev/a b", "qcom_wdt"), ("/dev/watchdog0", "qcom wdt")] {
        let mut line_args = args(&base);
        line_args.extend(["--watchdog", watchdog, "--watchdog-driver", driver].map(String::from));
        assert_eq!(
            line(&line_args).expect_err(watchdog),
            "--watchdog and --watchdog-driver take no white space"
        );
    }
}

#[test]
fn a_line_the_program_would_refuse_is_refused() {
    for (bounds, why) in [
        (
            "--window 180 --hard-limit 900 --lease-ahead 120 --rot /mm",
            "--rot",
        ),
        (
            "--window 180 --hard-limit 100 --lease-ahead 60",
            "past the window",
        ),
        (
            "--window 180 --hard-limit 900 --lease-ahead 900",
            "short of the hard limit",
        ),
        ("--window many --hard-limit 900 --lease-ahead 120", "window"),
    ] {
        let text = format!("{bounds} {PATHS}");
        let e = line(&args(&text)).expect_err(&text);
        assert!(e.contains(why), "{text}: {e}");
    }
}
