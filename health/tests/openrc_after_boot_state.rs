// SPDX-License-Identifier: MIT OR Apache-2.0
//! The proof of item lpoco-health-service-reads-crashed-in-rc-status: on a real OpenRC (an Alpine container), the
//! packaged script health/suite/lpoco-health.initd starts `lpoco-health after-boot`, the report is written, and the
//! service then reads `started` - never `crashed` - in `rc-service status` and `rc-status`; `stop` ends a wait still
//! running and is quiet once the run is over.
//!
//! Needs docker, the network (apk fetches openrc) and a static lpoco-health for the container's machine, named by
//! LPOCO_HEALTH_STATIC, so it is ignored until asked (CI's job `health-openrc` asks):
//!
//!   cargo build -p lpoco-health --target x86_64-unknown-linux-musl
//!   LPOCO_HEALTH_STATIC=$PWD/target/x86_64-unknown-linux-musl/debug/lpoco-health \
//!     cargo test -p lpoco-health --test openrc_after_boot_state -- --ignored
//!
//! Where each expected value comes from (a check names its source):
//! `crashed`, and why: start-stop-daemon(8) of OpenRC 0.63.2 (Alpine 3.24's openrc-doc) - "If start-stop-daemon is
//!   used in an OpenRC service, then OpenRC can in turn check to see if the daemon is still running. If not, then the
//!   service is marked as crashed." It keeps what it started under /run/openrc/daemons/SERVICE; the script as it was
//!   (lab-tools #676) left `001` there and read crashed after its one run - walleye's keeper runs 32 and 34
//!   (google-walleye-lab #1821, #1857), and the same in this container on 2026-12-03;
//! ` * status: started` / ` * status: stopped`: printed by this OpenRC's own rc-service, asked here, not typed;
//! the settle time and the runner: LPOCO_HEALTH_SETTLE and LPOCO_HEALTH_RUNNER (`lpoco-health --help`), set for the
//!   service in /etc/conf.d/lpoco-health, which openrc-run(8) loads before the script;
//! /run/openrc/softlevel: OpenRC refuses to start a service on a system it did not boot; a container made it so;
//! `docker run --init`: the container's first process must reap the ended run as an init does - under a bare `sleep` it
//!   stays a zombie, which OpenRC counts as running (seen here 2026-12-03: the old script read started);
//! the test's own times, chosen here and not measured values: a settle of 6 s (long enough for the three questions asked
//!   of the container before it passes), 20 s of slack for a slow runner, a question every 300 ms, and a container that
//!   ends by itself after 600 s if the test is killed.

use std::process::Command;
use std::time::{Duration, Instant};

const IMAGE: &str = "alpine:3.24";
const SUITE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/suite");
const SETTLE_SECONDS: u64 = 6;
/// How long past the settle time a report or an ended process is waited for before the test gives up.
const SLACK_SECONDS: u64 = 20;

/// An Alpine container with OpenRC, the script as the package installs it and a runner that notes each run.
struct OpenrcRoot {
    id: String,
}

impl OpenrcRoot {
    fn new() -> OpenrcRoot {
        let binary = std::env::var("LPOCO_HEALTH_STATIC")
            .expect("LPOCO_HEALTH_STATIC names a static lpoco-health for the container (this file's head says how)");
        let out = Command::new("docker")
            .args(["run", "-d", "--rm", "--init", "--network", "host"])
            .args(["-v", &format!("{SUITE}:/suite:ro")])
            .args(["-v", &format!("{binary}:/usr/bin/lpoco-health:ro")])
            .args([IMAGE, "sleep", "600"])
            .output()
            .expect("docker runs");
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        let root = OpenrcRoot {
            id: String::from_utf8_lossy(&out.stdout).trim().to_string(),
        };
        root.must("apk add --no-cache -q openrc");
        root.must("mkdir -p /run/openrc && touch /run/openrc/softlevel");
        root.must("install -m755 /suite/lpoco-health.initd /etc/init.d/lpoco-health");
        root.must("printf '#!/bin/sh\\necho report >> /run/report\\n' > /usr/bin/runner && chmod 755 /usr/bin/runner");
        root.must(&format!(
            "printf 'export LPOCO_HEALTH_SETTLE={SETTLE_SECONDS}\\nexport LPOCO_HEALTH_RUNNER=/usr/bin/runner\\n' > /etc/conf.d/lpoco-health"
        ));
        root
    }

    /// What `script` printed (both streams) and whether it succeeded.
    fn sh(&self, script: &str) -> (String, bool) {
        let o = Command::new("docker")
            .args(["exec", &self.id, "sh", "-c", script])
            .output()
            .expect("docker exec runs");
        let all = format!(
            "{}{}",
            String::from_utf8_lossy(&o.stdout),
            String::from_utf8_lossy(&o.stderr)
        );
        (all, o.status.success())
    }

    fn must(&self, script: &str) -> String {
        let (all, ok) = self.sh(script);
        assert!(ok, "`{script}` failed:\n{all}");
        all
    }

    fn status(&self) -> String {
        self.sh("rc-service lpoco-health status").0
    }

    fn reports(&self) -> usize {
        self.sh("cat /run/report 2>/dev/null").0.lines().count()
    }

    fn waits(&self) -> bool {
        self.sh("ps -o args | grep -q '[l]poco-health after-boot'")
            .1
    }

    /// Asks until `reached` holds, and fails saying `what` when the settle time and the slack have passed.
    fn wait_until(&self, what: &str, reached: impl Fn(&OpenrcRoot) -> bool) {
        let limit = Instant::now() + Duration::from_secs(SETTLE_SECONDS + SLACK_SECONDS);
        while !reached(self) {
            assert!(
                Instant::now() < limit,
                "{what}: not within {}s; the log: {}",
                SETTLE_SECONDS + SLACK_SECONDS,
                self.sh("cat /var/log/lpoco-health-boot.log").0
            );
            std::thread::sleep(Duration::from_millis(300));
        }
    }
}

impl Drop for OpenrcRoot {
    fn drop(&mut self) {
        let _ = Command::new("docker").args(["rm", "-f", &self.id]).output();
    }
}

#[test]
#[ignore = "needs docker, the network and LPOCO_HEALTH_STATIC"]
fn after_its_one_report_the_service_reads_started_never_crashed() {
    let root = OpenrcRoot::new();
    root.must("rc-service lpoco-health start");
    assert!(
        root.status().contains("status: started"),
        "{}",
        root.status()
    );
    assert!(root.waits(), "the wait runs after start");
    assert_eq!(root.reports(), 0, "ran before it had settled");

    root.wait_until("the one report", |r| r.reports() == 1);
    root.wait_until("the process gone once the run is over", |r| !r.waits());

    let status = root.status();
    assert!(status.contains("status: started"), "{status}");
    assert!(!status.contains("crashed"), "{status}");
    let listed = root.must("rc-status -a | grep lpoco-health");
    assert!(listed.contains("started"), "{listed}");
    assert!(!listed.contains("crashed"), "{listed}");
    let kept = root.sh("ls /run/openrc/daemons/lpoco-health 2>/dev/null").0;
    assert_eq!(
        kept.trim(),
        "",
        "OpenRC was given a daemon to watch, which a oneshot has not"
    );

    root.must("rc-service lpoco-health stop");
    assert!(
        root.status().contains("status: stopped"),
        "{}",
        root.status()
    );
    assert_eq!(root.reports(), 1, "it runs once");
}

#[test]
#[ignore = "needs docker, the network and LPOCO_HEALTH_STATIC"]
fn stop_ends_a_wait_still_running_and_no_report_follows() {
    let root = OpenrcRoot::new();
    root.must("rc-service lpoco-health start");
    assert!(root.waits(), "the wait runs after start");
    root.must("rc-service lpoco-health stop");
    assert!(!root.waits(), "stop ended the wait");
    assert!(
        root.status().contains("status: stopped"),
        "{}",
        root.status()
    );
    std::thread::sleep(Duration::from_secs(SETTLE_SECONDS + 2)); // past the time the run would have been made
    assert_eq!(root.reports(), 0, "a stopped wait still ran the runner");
}
