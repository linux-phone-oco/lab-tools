// SPDX-License-Identifier: MIT OR Apache-2.0
//! The awake check on a phone without systemd (backlog lpoco-awake-openrc): 93-awake.sh asks `rc-service` when
//! `systemctl` is absent, and says the init system it asked.
//!
//! Where each expected value comes from (a check names its source):
//! `rc-service NAME status` prints " * status: started" and exits 0 when the service runs; stopped or crashed
//!   exit non-zero (rc-service.c in OpenRC, https://github.com/openrc/openrc/blob/master/src/rc-service/rc-service.c;
//!   openrc-run(8)); `rc-service -e NAME` exits non-zero when no script exists;
//! the fake host holds only the tools the check itself uses (grep, cat, tr, sed, head), so no systemctl is found;
//! the lock lines: the wake lock file lists held names space separated (kernel Documentation/ABI/testing/sysfs-power, wake_lock);
//! systemctl is-active prints the state and exits 3 when not active (systemctl(1));

use std::fs;
use std::path::PathBuf;
use std::process::Command;

const CHECK: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/suite/checks/base/93-awake.sh");
const LIB: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/suite/lib.sh");

struct Host {
    dir: PathBuf,
}

impl Host {
    /// A phone with the wake lock file as `lock` and an `rc-service` that answers as `rc` (a shell body).
    fn new(name: &str, lock: &str, rc: &str) -> Host {
        let dir = std::env::temp_dir().join(format!("awake-openrc-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("bin")).unwrap();
        fs::create_dir_all(dir.join("sys/power")).unwrap();
        fs::write(dir.join("sys/power/wake_lock"), lock).unwrap();
        for tool in ["grep", "cat", "tr", "sed", "head"] {
            let path = String::from_utf8(
                Command::new("sh")
                    .args(["-c", &format!("command -v {tool}")])
                    .output()
                    .unwrap()
                    .stdout,
            )
            .unwrap();
            std::os::unix::fs::symlink(path.trim(), dir.join("bin").join(tool)).unwrap();
        }
        let rcpath = dir.join("bin/rc-service");
        fs::write(&rcpath, format!("#!/bin/sh\n{rc}\n")).unwrap();
        Command::new("chmod")
            .arg("755")
            .arg(&rcpath)
            .status()
            .unwrap();
        Host { dir }
    }

    fn run(&self, allow_autosleep: bool) -> String {
        if allow_autosleep {
            fs::create_dir_all(self.dir.join("etc/lpoco")).unwrap();
            fs::write(self.dir.join("etc/lpoco/allow-autosleep"), "").unwrap();
        }
        let out = Command::new("/bin/sh")
            .arg(CHECK)
            .env("PATH", self.dir.join("bin"))
            .env("LPOCO_HEALTH_LIB", LIB)
            .env("LPOCO_HEALTH_ROOT", &self.dir)
            .output()
            .unwrap();
        String::from_utf8_lossy(&out.stdout).into_owned()
    }
}

impl Drop for Host {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dir);
    }
}

const STARTED: &str = "[ \"$1\" = -e ] && exit 0; echo ' * status: started'; exit 0";
const STOPPED: &str = "[ \"$1\" = -e ] && exit 0; echo ' * status: stopped'; exit 3";
const NO_SCRIPT: &str = "echo \"rc-service: service 'lpoco-awake' does not exist\" >&2; exit 1";

#[test]
fn a_started_service_passes_on_a_phone_without_systemd() {
    let h = Host::new("started", "lpoco-awake\n", STARTED);
    let o = h.run(false);
    assert!(o.contains("pass awake-service-active deep-sleep"), "{o}");
    assert!(o.contains("pass awake-wakelock-held deep-sleep"), "{o}");
}

#[test]
fn a_stopped_service_fails_and_says_what_rc_service_said() {
    let h = Host::new("stopped", "lpoco-awake\n", STOPPED);
    let o = h.run(false);
    assert!(o.contains("fail awake-service-active deep-sleep"), "{o}");
    assert!(o.contains("stopped"), "{o}");
}

#[test]
fn a_phone_with_no_script_says_so_and_fails() {
    let h = Host::new("noscript", "", NO_SCRIPT);
    let o = h.run(false);
    assert!(o.contains("fail awake-service-active deep-sleep"), "{o}");
    assert!(o.contains("not installed"), "{o}");
}

#[test]
fn allowed_autosleep_asks_only_that_the_service_is_active() {
    let h = Host::new("allow", "", STARTED);
    let o = h.run(true);
    assert!(o.contains("pass awake-service-active deep-sleep"), "{o}");
    assert!(o.contains("skip awake-wakelock-held deep-sleep"), "{o}");
}

fn fake(h: &Host, name: &str, body: &str) {
    let p = h.dir.join("bin").join(name);
    fs::write(&p, format!("#!/bin/sh\n{body}\n")).unwrap();
    Command::new("chmod").arg("755").arg(&p).status().unwrap();
}

#[test]
fn systemd_is_asked_when_there_is() {
    let h = Host::new("systemd", "lpoco-awake\n", "exit 9");
    fake(
        &h,
        "systemctl",
        "[ \"$2\" = lpoco-awake.service ] && echo active",
    );
    let o = h.run(false);
    assert!(
        o.contains("pass awake-service-active deep-sleep lpoco-awake: active"),
        "{o}"
    );
    fake(&h, "systemctl", "echo inactive; exit 3");
    let o = h.run(false);
    assert!(
        o.contains("fail awake-service-active deep-sleep lpoco-awake: inactive"),
        "{o}"
    );
}

#[test]
fn a_phone_with_no_init_tool_says_unknown() {
    let h = Host::new("neither", "lpoco-awake\n", "exit 9");
    fs::remove_file(h.dir.join("bin/rc-service")).unwrap();
    let o = h.run(false);
    assert!(o.contains("lpoco-awake: unknown"), "{o}");
}
