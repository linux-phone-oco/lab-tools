//! What `lpoco lab watch` does with a boot, run whole against a stand-in phone: `ssh` runs the tool's own scripts
//! here, with the phone's report folder and boot id from a folder; `lpoco-health` and `journalctl` are stand-ins that
//! print the captured report (tests/fixtures/which-system/written.jsonl, its boot id and facts) and a verdict line;
//! `curl` keeps what it was to publish. Each test lets the watcher take one turn and reads what it kept.

use lpoco_host::watch_status::{self, At, Held, SeenBoot, System, WatchStatus};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

const REPORT: &str = include_str!("fixtures/which-system/written.jsonl");
/// The boot the captured report was made in.
const BOOT: &str = "f5f9f3a1-4db2-4696-a1bb-0d8216ada113";
const RUN: &str = "20261228-111009";
const SICK: &str = "r: UNHEALTHY: 1 failing of 34 - wifi/x (d)";

struct Lab(PathBuf);

impl Drop for Lab {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn file(path: &Path, mode: u32, body: &str) {
    std::fs::write(path, body).unwrap();
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).unwrap();
}

impl Lab {
    /// A lab that declares the captured report's system as the phone's own, a phone that has that report, and a
    /// notify server that takes what it is given.
    fn new(name: &str) -> Lab {
        let d = std::env::temp_dir().join(format!("lpoco-boot-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        for sub in ["home", "bin", "phone", "lab"] {
            std::fs::create_dir_all(d.join(sub)).unwrap();
        }
        let lab = Lab(d);
        let d = lab.0.display().to_string();
        std::fs::write(lab.0.join(format!("phone/{RUN}.jsonl")), REPORT).unwrap();
        std::fs::write(lab.0.join("boot_id"), format!("{BOOT}\n")).unwrap();
        lab.bin(
            "ssh",
            &format!(
                "[ -e {d}/partly ] && sed -i '/kernel_build_id/d' {d}/lab/device.toml\n\
                 case \"$*\" in *' true') exit 0;; esac\n\
                 script=$(cat)\n\
                 case \"$script\" in *'command -v lpoco-health'*) [ -e {d}/drop ] && exit 255;; esac\n\
                 printf '%s\\n' \"$script\" | sed -e 's|/var/lib/lpoco-health|{d}/phone|g' \
                 -e 's|/proc/sys/kernel/random/boot_id|{d}/boot_id|g' | sh -s"
            ),
        );
        lab.bin("lpoco-health", &format!("cat {d}/phone/{RUN}.jsonl"));
        lab.bin("journalctl", &format!("echo '{SICK}'"));
        lab.bin(
            "curl",
            &format!("cat >> {d}/sent\n[ ! -e {d}/unreachable ]"),
        );
        file(&lab.0.join("id_test"), 0o600, "not a real key\n");
        file(
            &lab.0.join("notify"),
            0o600,
            "server: http://127.0.0.1:1\ntopic: health\n",
        );
        std::fs::write(
            lab.0.join("lab/device.toml"),
            format!(
                "[device]\ncodename = \"xiaomi-surya\"\n\
                 [connection]\nlogin = \"key\"\nidentity = \"{d}/id_test\"\nuser = \"root\"\naddresses = [\"10.9.9.8\"]\n\
                 [own_system]\n\
                 composition_sha256 = \"fbb6430f6b310ed646f49041d035f08667dd537675b4def399ad924f79e4bfd5\"\n\
                 packages_sha256 = \"1ab25d85251a7fc312b1fa9e0bd2ddf5d997963beb3556205b886bc986bb55d6\"\n\
                 kernel_release = \"7.1.0-sm7150-proven-3\"\n\
                 kernel_version = \"#1 SMP PREEMPT 2026-12-25 00:00:00 UTC\"\n\
                 kernel_build_id = \"674cfcaff8d2d390c7c2a691c3c1101f54ab8fd8\"\n"
            ),
        )
        .unwrap();
        lab
    }

    fn bin(&self, name: &str, body: &str) {
        file(
            &self.0.join("bin").join(name),
            0o755,
            &format!("#!/bin/sh\n{body}\n"),
        );
    }

    fn state(&self) -> PathBuf {
        self.0.join("home/.local/state/devlab/xiaomi-surya")
    }

    fn status_file(&self) -> PathBuf {
        watch_status::path(&self.0.join("home").display().to_string(), "xiaomi-surya")
    }

    /// The captured report is here already, judged to be of the system `word` names.
    fn keeps_word(&self, word: &str) {
        for sub in ["reports", "judged"] {
            std::fs::create_dir_all(self.state().join(sub)).unwrap();
        }
        std::fs::write(self.state().join(format!("reports/{RUN}.jsonl")), REPORT).unwrap();
        std::fs::write(
            self.state().join(format!("judged/{RUN}")),
            format!("\"{word}\""),
        )
        .unwrap();
    }

    /// The watcher run until it has looked at the phone once, and what it kept then.
    fn one_turn(&self) -> WatchStatus {
        let path = format!(
            "{}:{}",
            self.0.join("bin").display(),
            std::env::var("PATH").unwrap()
        );
        let mut watcher = Command::new(env!("CARGO_BIN_EXE_lpoco-lab"))
            .arg("watch")
            .current_dir(self.0.join("lab"))
            .env("HOME", self.0.join("home"))
            .env("PATH", path)
            .env("LPOCO_ATTENDED_NOTIFY", self.0.join("notify"))
            .env_remove("PHONE_PASS")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let start = Instant::now();
        let looked = loop {
            let kept = WatchStatus::read(&self.status_file()).unwrap();
            if let Some(status) = kept.filter(|s| s.seen_at.is_some()) {
                break status;
            }
            if start.elapsed() > Duration::from_secs(60) {
                let _ = watcher.kill();
                panic!("the watcher took no turn in a minute");
            }
            std::thread::sleep(Duration::from_millis(50));
        };
        watcher.kill().unwrap();
        watcher.wait().unwrap();
        looked
    }

    /// What was given to the notify server.
    fn sent(&self) -> String {
        std::fs::read_to_string(self.0.join("sent")).unwrap_or_default()
    }

    /// The watcher has seen the phone's boot already, and holds a message about the start `about`.
    fn holds_a_message_about(&self, about: &str) {
        let mut status = WatchStatus::new("xiaomi-surya");
        status.last_boot = Some(SeenBoot {
            boot_id: BOOT.into(),
            seen_at: At(1_798_448_880),
            system: System::Own,
            why: "a test's".into(),
            verdict: Some(SICK.into()),
            failing: vec!["wifi/x".into()],
        });
        status.held_message = Some(Held {
            since: At(1_798_448_880),
            boot_id: about.into(),
            holder: Some("a-keeper".into()),
        });
        status.write(&self.status_file()).unwrap();
    }
}

#[test]
fn a_new_boot_is_brought_judged_and_told_of_in_the_same_turn() {
    let lab = Lab::new("new");
    let status = lab.one_turn();
    let boot = status.last_boot.expect("the boot is recorded");
    assert_eq!((boot.boot_id.as_str(), boot.system), (BOOT, System::Own));
    assert_eq!(
        std::fs::read_to_string(lab.state().join(format!("reports/{RUN}.jsonl"))).unwrap(),
        REPORT
    );
    assert_eq!(
        std::fs::read_to_string(lab.state().join(format!("judged/{RUN}"))).unwrap(),
        "\"own\""
    );
    assert!(lab.sent().contains("unhealthy"), "{}", lab.sent());
    assert!(status.told.is_some());
    assert_eq!(status.held_message, None);
}

#[test]
fn a_message_the_server_does_not_take_is_still_to_be_sent() {
    let lab = Lab::new("unreachable");
    std::fs::write(lab.0.join("unreachable"), "").unwrap();
    let status = lab.one_turn();
    assert_eq!(status.told, None, "not told");
    let held = status.held_message.expect("still to be sent");
    assert_eq!((held.boot_id.as_str(), held.holder), (BOOT, None));
}

#[test]
fn a_held_message_is_sent_once_nobody_keeps_the_phone() {
    let lab = Lab::new("held");
    lab.holds_a_message_about(BOOT);
    let status = lab.one_turn();
    assert!(lab.sent().contains("unhealthy"), "{}", lab.sent());
    assert_eq!(status.held_message, None);
    assert!(status.told.is_some());
}

#[test]
fn a_held_message_about_an_earlier_boot_is_dropped_unsent() {
    let lab = Lab::new("earlier");
    lab.holds_a_message_about("0a0a0a0a-0000");
    let status = lab.one_turn();
    assert_eq!(lab.sent(), "");
    assert_eq!(status.held_message, None);
}

/// The declaration read at the start is not fallen back to: the lab may since have declared another system.
#[test]
fn a_declaration_that_cannot_be_read_leaves_no_start_the_phones_own() {
    let lab = Lab::new("partly");
    let manifest = lab.0.join("lab/device.toml");
    let whole = std::fs::read_to_string(&manifest).unwrap();
    std::fs::write(lab.0.join("partly"), "").unwrap();
    let status = lab.one_turn();
    let boot = status.last_boot.expect("the boot is recorded");
    assert_eq!(boot.system, System::NotKnown, "{}", boot.why);
    assert_eq!(lab.sent(), "");
    // asked from a clone whose manifest is whole
    std::fs::write(&manifest, whole).unwrap();
    let o = Command::new(env!("CARGO_BIN_EXE_lpoco-lab"))
        .args(["watch", "status"])
        .current_dir(lab.0.join("lab"))
        .env("HOME", lab.0.join("home"))
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&o.stdout);
    assert!(
        said.contains("the declaration could not be read") && said.contains("kernel_build_id"),
        "{said}"
    );
}

#[test]
fn a_new_boot_whose_report_was_judged_already_keeps_that_word() {
    let lab = Lab::new("kept-word");
    lab.keeps_word("candidate");
    let status = lab.one_turn();
    assert_eq!(status.last_boot.map(|b| b.system), Some(System::Candidate));
    assert_eq!(lab.sent(), "");
}

#[test]
fn a_held_message_goes_by_the_word_kept_of_its_boot() {
    let lab = Lab::new("held-word");
    lab.holds_a_message_about(BOOT);
    lab.keeps_word("candidate");
    let status = lab.one_turn();
    assert_eq!(lab.sent(), "");
    assert_eq!(status.held_message, None);
}

#[test]
fn a_connection_that_drops_says_nothing_of_the_suite() {
    let lab = Lab::new("dropped");
    std::fs::write(lab.0.join("drop"), "").unwrap();
    let status = lab.one_turn();
    assert_eq!(
        status.last_boot, None,
        "asked again, not recorded as a phone with no suite"
    );
}
