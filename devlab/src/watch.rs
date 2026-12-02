// SPDX-License-Identifier: MIT OR Apache-2.0
//! Watching the phone from the lab machine. After every new boot the phone measures its own health
//! (lpoco-health.timer); the watch waits for that report and says the phone's own verdict in its journal -
//! silent while all is well, one line naming what is unhealthy when not, one when well again, each also one message to the author's ntfy topic when a notify file says where - and
//! gathers, once the phone has gone QUIET without a new boot: the reports brought to the lab and filed
//! into the picture's database through tad, both
//! landed, so the face is drawn again. Nobody asks for any of it.

use crate::device::Device;
use crate::phone::Phone;
use crate::{gather, suite};
use anyhow::Result;
use lpoco_attended::notify::Tell;
use std::path::Path;
use std::time::{Duration, Instant};

/// What names a failure in the phone's verdict: its failing checks, not the run stamp, the evidence path
/// or the conditions around them (health prints `STAMP: UNHEALTHY: N failing of M - CHECKS; evidence in PATH [conditions: ..]`).
fn failing(verdict: &str) -> &str {
    let after = verdict.split_once(" - ").map_or(verdict, |(_, r)| r);
    after.split_once("; evidence in").map_or(after, |(c, _)| c)
}

/// What the journal says about a boot: the phone's verdict when it is unhealthy, or nothing when all is well.
pub fn alert_text(codename: &str, well: bool, verdict: &str) -> Option<String> {
    (!well).then(|| format!("{codename}: {verdict}"))
}

/// What the watch says when the phone's health changes.
#[derive(Debug, PartialEq)]
pub enum Said {
    /// Unhealthy, or unhealthy in another way: the phone's own words.
    Unhealthy(String),
    WellAgain,
}

/// The failing checks last said unhealthy: a change is said once, the same ones at the next boot are not.
#[derive(Default)]
pub struct Alerting(Option<String>);

impl Alerting {
    pub fn observe(&mut self, text: Option<String>) -> Option<Said> {
        let key = text.as_deref().map(failing);
        let said = match (&text, &key, &self.0) {
            (Some(t), Some(k), a) if a.as_deref() != Some(*k) => Some(Said::Unhealthy(t.clone())),
            (None, _, Some(_)) => Some(Said::WellAgain),
            _ => None,
        };
        self.0 = key.map(str::to_string);
        said
    }
}

pub fn watch(device: &Device, manifest_dir: &Path) -> Result<()> {
    if let Some(said) = suite::not_applicable(device) {
        // nothing to wait for: a phone with no login carries no suite, so asking after one each minute is noise
        println!("lpoco-lab watch: {said}");
        return Ok(());
    }
    let codename = &device.device.codename;
    let mut last_boot: Option<String> = None;
    let mut alerting = Alerting::default();
    let notify = notify_at_start(&crate::cli::env().notify_path());
    let mut due: Option<Instant> = None;
    println!(
        "lpoco-lab watch: {codename} - after every boot, its own health report, gathered and landed"
    );
    loop {
        if let Ok(phone) = Phone::find(device) {
            let boot = phone.boot_id();
            if boot.is_some() && boot != last_boot {
                match suite::of_this_boot(&phone) {
                    Ok(Some(ran)) => {
                        let text = alert_text(codename, ran.well, &ran.verdict);
                        if let Some(said) = alerting.observe(text) {
                            say(&said, codename, notify.as_ref());
                        }
                        // gathered once the phone is quiet: a burst of boots is one landing
                        due = Some(Instant::now() + QUIET);
                        last_boot = boot;
                    }
                    Ok(None) => {
                        println!(
                            "lpoco-lab watch: the suite is not on the phone - lpoco-lab suite put now"
                        );
                        last_boot = boot;
                    }
                    // no report yet: asked again at the next turn
                    Err(e) => eprintln!("lpoco-lab watch: {e:#}"),
                }
            }
        }
        if due.is_some_and(|d| Instant::now() >= d) {
            due = None;
            gather_landed(device, manifest_dir);
        }
        std::thread::sleep(Duration::from_secs(60));
    }
}

/// The journal line for a change, and the same words to the author when a notify file says where: a publish
/// that fails is said in the journal, never stops the watch.
pub fn say(said: &Said, codename: &str, notify: Option<&Tell>) {
    let (title, body) = match said {
        Said::Unhealthy(t) => (format!("{codename}: unhealthy"), t.clone()),
        Said::WellAgain => (
            format!("{codename}: well again"),
            "all is well again".to_string(),
        ),
    };
    println!("lpoco-lab watch: {body}");
    if let Some(Err(e)) = notify.map(|n| n.publish(&title, &body)) {
        eprintln!("lpoco-lab watch: the author was not reached: {e}");
    }
}

/// The notify file lpoco-attended uses, read once at the start: without one the journal is all, and that is said once.
fn notify_at_start(path: &Path) -> Option<Tell> {
    match Tell::read(path) {
        Ok(n) => Some(n),
        Err(e) => {
            println!("lpoco-lab watch: {e} - changes of health are in the journal only");
            None
        }
    }
}

/// How long the phone must go without a new boot before its reports are gathered and landed: a run of
/// kernel tries is many boots, and each landing is a pull request, a CI round and a drawing of the face.
pub const QUIET: Duration = Duration::from_secs(15 * 60);
/// A landing can find main moved under it (another session landed meanwhile): gathering is done again
/// from main as it then is, this many times in all.
pub const TRIES: u32 = 3;

fn gather_landed(device: &Device, manifest_dir: &Path) {
    for attempt in 1..=TRIES {
        match gather::gather(device, manifest_dir, None, true) {
            Ok(said) => {
                println!("lpoco-lab watch: {said}");
                return;
            }
            Err(e) => eprintln!(
                "lpoco-lab watch: gathering did not go through (try {attempt} of {TRIES}): {e:#}"
            ),
        }
    }
    eprintln!("lpoco-lab watch: left for the next quiet period - what is unfiled is filed then");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn silence_when_well_and_the_phones_own_words_when_not() {
        assert_eq!(
            alert_text("xiaomi-surya", true, "r: healthy: 29 pass"),
            None
        );
        assert_eq!(
            alert_text(
                "xiaomi-surya",
                false,
                "r: UNHEALTHY: 1 failing of 34 - wifi/x (d)"
            )
            .as_deref(),
            Some("xiaomi-surya: r: UNHEALTHY: 1 failing of 34 - wifi/x (d)")
        );
    }
}

#[cfg(test)]
mod change_tests {
    use super::*;

    fn bad(t: &str) -> Option<String> {
        alert_text("walleye", false, t)
    }

    #[test]
    fn well_then_well_says_nothing() {
        let mut a = Alerting::default();
        assert_eq!(
            a.observe(alert_text("walleye", true, "r: healthy: 29 pass")),
            None
        );
        assert_eq!(a.observe(None), None);
    }

    #[test]
    fn a_failing_check_is_said_once_naming_it_and_well_again_once() {
        let mut a = Alerting::default();
        assert_eq!(a.observe(None), None);
        assert_eq!(
            a.observe(bad("r: UNHEALTHY: 1 failing of 34 - wifi/x (d)")),
            Some(Said::Unhealthy(
                "walleye: r: UNHEALTHY: 1 failing of 34 - wifi/x (d)".into()
            ))
        );
        // the same failure at the next boot: nothing
        assert_eq!(
            a.observe(bad("r: UNHEALTHY: 1 failing of 34 - wifi/x (d)")),
            None
        );
        assert_eq!(a.observe(None), Some(Said::WellAgain));
        assert_eq!(a.observe(None), None);
    }

    #[test]
    fn the_same_failure_in_a_later_run_is_not_said_again() {
        // health's own shape: a run stamp, the checks, an evidence path that holds the stamp, conditions
        let v = |stamp: &str, cond: &str| {
            format!("{stamp}: UNHEALTHY: 1 failing of 34 - wifi/x (d); evidence in /var/lib/lpoco-health/{stamp}.evidence{cond}")
        };
        let mut a = Alerting::default();
        assert!(a.observe(bad(&v("20261201-101500", ""))).is_some());
        assert_eq!(
            a.observe(bad(&v("20261201-153000", " [conditions: hot]"))),
            None
        );
    }

    #[test]
    fn another_failure_is_a_change_and_said() {
        let mut a = Alerting::default();
        a.observe(bad("r: UNHEALTHY: 1 failing - wifi/x"));
        assert!(matches!(
            a.observe(bad("r: UNHEALTHY: 1 failing - touch/y")),
            Some(Said::Unhealthy(t)) if t.contains("touch/y")
        ));
    }
}

#[cfg(test)]
mod publish_tests {
    use super::*;
    use lpoco_attended::notify::stand_in::{file, serve};

    /// The proof's whole run on fake reports: well, well, a failing check twice, well again, well.
    #[test]
    fn one_message_per_change_of_health_and_none_while_well() {
        let (port, seen) = serve();
        // the notify file is the test's own, pinned to a stand-in server: never the author's
        let n = Tell::read(&file("watch", port, "")).unwrap();
        let mut a = Alerting::default();
        let boots = [
            alert_text("walleye", true, "r: healthy: 29 pass"),
            alert_text("walleye", true, "r: healthy: 29 pass"),
            alert_text(
                "walleye",
                false,
                "r: UNHEALTHY: 1 failing of 34 - wifi/x (d)",
            ),
            alert_text(
                "walleye",
                false,
                "r: UNHEALTHY: 1 failing of 34 - wifi/x (d)",
            ),
            alert_text("walleye", true, "r: healthy: 30 pass"),
            alert_text("walleye", true, "r: healthy: 30 pass"),
        ];
        for t in boots {
            if let Some(said) = a.observe(t) {
                say(&said, "walleye", Some(&n));
            }
        }
        let s = seen.lock().unwrap();
        assert_eq!(s.len(), 2, "one for the failure, one for well again: {s:?}");
        assert!(s[0].1.contains("Title: walleye: unhealthy"));
        assert!(
            s[0].2.contains("wifi/x"),
            "names the failing check: {}",
            s[0].2
        );
        assert!(s[1].1.contains("Title: walleye: well again"));
    }

    #[test]
    fn with_no_notify_file_the_journal_is_all_and_nothing_stops() {
        assert!(notify_at_start(std::path::Path::new("/nonexistent/notify")).is_none());
        let open = file("open", 1, "");
        std::fs::set_permissions(&open, std::os::unix::fs::PermissionsExt::from_mode(0o644))
            .unwrap();
        assert!(notify_at_start(&open).is_none());
        say(
            &Said::Unhealthy("walleye: r: UNHEALTHY".into()),
            "walleye",
            None,
        );
    }
}
