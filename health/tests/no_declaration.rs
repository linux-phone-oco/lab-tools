//! A machine with no declaration (no /etc/lpoco-health/health.env: nothing says what hardware it has) says its
//! parts are not measured instead of failing them one by one (backlog
//! lpoco-health-says-skip-for-hardware-a-machine-has-not); a phone with a declaration is answered as before.
//!
//! Where each expected value comes from (a check names its source):
//! - fixtures/vm-no-declaration.cap: the 19 failing rows of the report a virtual machine gave with only the package
//!   in it (lpoco-health 0.62.2, no health.env): linux-phone-oco/docs dd6e726d
//!   research/osfact-debian-root-starts-in-a-virtual-machine/2026-12-23/second-start.txt, run 20261223-060344, each
//!   row cut at 220 characters as the capture cut it (`cut -c1-220` in that folder's again.sh);
//! - fixtures/walleye-health.env: google-walleye-lab 200d3fc7 parts/lab/health.toml, the content of
//!   etc/lpoco-health/health.env (held to device.toml [health] by that lab's tests/host/osfact-health-in-root.sh);
//! - fixtures/surya-health.env: surya-lab a75c906b parts/lab/health.toml, the same (held by its
//!   procedures/pack-root.rs);
//! - the test and component names: the checks' own `check`, `say` and `skip_on` calls;
//! - the condition's line and how the runner takes it (`no-NAME detail`): src/main.rs `conditions`.

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;

const SUITE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/suite");
const VM_FAILS: &str = include_str!("fixtures/vm-no-declaration.cap");
const WALLEYE: &str = include_str!("fixtures/walleye-health.env");
const SURYA: &str = include_str!("fixtures/surya-health.env");

/// The checks that can fail for a part that is not there.
const PART_CHECKS: [&str; 8] = [
    "checks/base/50-wifi.sh",
    "checks/base/60-modem.sh",
    "checks/base/70-bluetooth.sh",
    "checks/base/80-display-input.sh",
    "checks/base/85-components.sh",
    "checks/base/87-sensors.sh",
    "checks/base/93-awake.sh",
    "checks/shell/10-sound-output.sh",
];

/// A made-up machine on USB to a host, with the keep-awake service enabled: its health.env (none: no file), and
/// on PATH tools that answer nothing, so no check asks the services of the machine the test runs on.
fn machine(name: &str, env: Option<&str>) -> PathBuf {
    let root = std::env::temp_dir().join(format!("declared-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(root.join("etc/lpoco-health")).unwrap();
    fs::create_dir_all(root.join("bin")).unwrap();
    if let Some(env) = env {
        fs::write(root.join("etc/lpoco-health/health.env"), env).unwrap();
    }
    for (tool, does) in [
        ("mmcli", "exit 1"),
        ("bluetoothctl", "exit 1"),
        ("busctl", "exit 1"),
        ("monitor-sensor", "exit 1"),
        ("systemctl", "[ \"$1\" = is-enabled ]"),
        ("ip", "exit 1"),
        ("su", "exit 1"),
        ("sleep", "exit 0"),
    ] {
        let p = root.join("bin").join(tool);
        fs::write(&p, format!("#!/bin/sh\n{does}\n")).unwrap();
        fs::set_permissions(&p, fs::Permissions::from_mode(0o755)).unwrap();
    }
    // the USB device controller as the kernel says it on a phone whose host has it configured
    fs::create_dir_all(root.join("sys/class/udc/a600000.usb")).unwrap();
    fs::write(root.join("sys/class/udc/a600000.usb/state"), "configured\n").unwrap();
    root
}

/// One suite script run on the made-up machine, its library the tree's own.
fn run(root: &Path, script: &Path, conditions: &str) -> String {
    let lib = format!("{SUITE}/lib.sh");
    let text = fs::read_to_string(script)
        .unwrap()
        .replace("/usr/lib/lpoco-health/lib.sh", &lib);
    let o = Command::new("timeout")
        .args(["20", "sh", "-c", &text])
        .env("LPOCO_HEALTH_ROOT", root)
        .env("LPOCO_HEALTH_LIB", &lib)
        .env("LPOCO_CONDITIONS", conditions)
        .env("RTC_DIR", root.join("no-rtc"))
        .env(
            "PATH",
            format!(
                "{}:{}",
                root.join("bin").display(),
                std::env::var("PATH").unwrap()
            ),
        )
        .output()
        .unwrap();
    String::from_utf8_lossy(&o.stdout).into_owned()
}

/// What the runner finds at the start of a run: every conditions/*.sh, its `no-NAME detail` lines.
fn conditions(root: &Path) -> String {
    let mut scripts: Vec<PathBuf> = fs::read_dir(format!("{SUITE}/conditions"))
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect();
    scripts.sort();
    scripts
        .iter()
        .flat_map(|s| {
            run(root, s, "")
                .lines()
                .map(str::to_string)
                .collect::<Vec<_>>()
        })
        .filter(|l| l.starts_with("no-"))
        .map(|l| l + "\n")
        .collect()
}

struct Row {
    outcome: String,
    test: String,
    component: String,
    detail: String,
}

fn part_rows(root: &Path, conditions: &str) -> Vec<Row> {
    PART_CHECKS
        .iter()
        .flat_map(|c| {
            run(root, &Path::new(SUITE).join(c), conditions)
                .lines()
                .map(|line| {
                    let mut w = line.splitn(4, ' ').map(str::to_string);
                    let mut next = || w.next().unwrap_or_default();
                    Row {
                        outcome: next(),
                        test: next(),
                        component: next(),
                        detail: next(),
                    }
                })
                .collect::<Vec<_>>()
        })
        .collect()
}

#[test]
fn with_no_declaration_no_part_fails_and_the_one_reason_is_named() {
    let root = machine("none", None);
    let found = conditions(&root);
    assert_eq!(
        found
            .lines()
            .filter(|l| l.starts_with("no-declaration "))
            .count(),
        1,
        "the verdict names it once: {found}"
    );
    let rows = part_rows(&root, &found);
    for r in &rows {
        assert_eq!(
            r.outcome, "skip",
            "{} {}: {} {}",
            r.test, r.component, r.outcome, r.detail
        );
        assert!(
            r.detail.contains("no /etc/lpoco-health/health.env"),
            "{}: {}",
            r.test,
            r.detail
        );
    }
    let said: Vec<(&str, &str)> = rows
        .iter()
        .map(|r| (r.test.as_str(), r.component.as_str()))
        .collect();
    assert_eq!(
        said,
        [
            ("wifi-interface", "wifi"),
            ("modem-seen", "modem-data"),
            ("bt-controller", "bluetooth"),
            ("panel-connected", "display-panel"),
            ("touch-device", "touchscreen"),
            ("vibrator", "haptics"),
            ("nfc-device", "nfc"),
            ("usb-role", "usb-otg"),
            ("jack-detector", "audio-headphone"),
            ("reader-exposed", "fingerprint"),
            ("image-sensor", "camera-rear"),
            ("image-sensor", "camera-front"),
            ("usb-awake", "usb-otg"),
            ("motion-and-light", "sensors"),
            ("proximity-reads", "sensors"),
            ("awake-wakelock-held", "deep-sleep"),
            ("awake-service-active", "deep-sleep"),
            ("default-output", "audio-speaker"),
        ],
        "not measured stays in the report, a row each"
    );
    // every part the virtual machine failed is one of these; its failed units are its own, and still fail
    for row in VM_FAILS.lines() {
        let component = row
            .split("\"component\":\"")
            .nth(1)
            .and_then(|r| r.split('"').next())
            .unwrap();
        assert!(
            component == "kernel" || said.iter().any(|(_, c)| *c == component),
            "the virtual machine failed {component}, which is still measured"
        );
    }
}

#[test]
fn each_labs_declaration_is_answered_as_before() {
    for (lab, env, not_there) in [
        ("walleye", WALLEYE, &["jack-detector"][..]),
        ("surya", SURYA, &[][..]),
    ] {
        let root = machine(lab, Some(env));
        let found = conditions(&root);
        assert!(!found.contains("no-declaration"), "{lab}: {found}");
        let rows = part_rows(&root, &found);
        let skipped_by_the_manifest: Vec<&str> = rows
            .iter()
            .filter(|r| r.detail.starts_with("the manifest says this phone has no"))
            .map(|r| r.test.as_str())
            .collect();
        assert_eq!(skipped_by_the_manifest, not_there, "{lab}");
        for r in &rows {
            assert!(!r.detail.contains("health.env"), "{lab}: {}", r.detail);
        }
        // the parts the declaration does not name are asked of the machine, which here has none of them
        for test in ["bt-controller", "touch-device", "nfc-device", "usb-awake"] {
            assert!(
                rows.iter().any(|r| r.test == test && r.outcome != "skip"),
                "{lab}: {test} is still measured"
            );
        }
    }
}
