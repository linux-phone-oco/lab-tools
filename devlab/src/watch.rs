//! Watching the phone from the lab machine. After every new boot the phone measures its own health
//! (lpoco-health.timer); the watch waits for that report, brings it to the lab at once (a root in memory keeps it
//! only while it runs), judges which system wrote it (which_system.rs) and says the phone's own verdict in its
//! journal - silent while all is well, one line naming what is unhealthy when not, one when well again, each also
//! one message to the author's ntfy topic when a notify file says where - and gathers, once the phone has gone QUIET
//! without a new boot: the reports filed into the picture's database through tad, and landed, so the face is drawn
//! again. A filing that fails is tried again, ever later. Nobody asks for any of it.
//!
//! What it has seen and done is kept in the device's state (lpoco_host::watch_status), across its own restarts:
//! `watch status` answers from it, and `lpoco host check` reads it.

use crate::device::Device;
use crate::notify::Notify;
use crate::phone::Phone;
use crate::{gather, keeper, reports, suite, which_system};
use anyhow::Result;
use lpoco_host::watch_status::{
    self, At, Failure, Filing, Held, SeenBoot, System, Waiting, WatchStatus, Watching,
};
use lpoco_manifest::OwnSystem;
use std::path::{Path, PathBuf};
use std::time::Duration;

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

/// Why a phone with no login is not watched.
const NO_LOGIN: &str = "the lab declares no login";

pub fn watch(device: &Device, manifest_dir: &Path) -> Result<()> {
    let codename = &device.device.codename;
    let path = kept_at(device);
    let mut status = remembered(&path, codename);
    status.own_system_declared = device.own_system.is_some();
    if let Some(said) = suite::not_applicable(device) {
        // nothing to wait for: a phone with no login carries no suite, so asking after one each minute is noise
        status.watching = Watching::NotWatching {
            why: NO_LOGIN.into(),
        };
        keep(&status, &path);
        println!("lpoco-lab watch: {said}");
        return Ok(());
    }
    let notify = notify_at_start(&crate::cli::env().notify_path());
    start(&mut status, At::now());
    println!(
        "lpoco-lab watch: {codename} - after every boot, its own health report, gathered and landed"
    );
    // the phone's reports are still to be brought: a root in memory keeps its report only while it runs
    let mut owed = false;
    loop {
        if owed {
            owed = !bring_owed(device, manifest_dir);
        }
        look(
            device,
            manifest_dir,
            &mut status,
            notify.as_ref(),
            &mut owed,
        );
        say_held(device, manifest_dir, &mut status, notify.as_ref());
        status.seen_at = Some(At::now());
        // kept before a gathering, which can take long: what was said is not said again after a restart in it
        keep(&status, &path);
        file_when_due(device, manifest_dir, &mut status);
        keep(&status, &path);
        std::thread::sleep(Duration::from_secs(60));
    }
}

/// What `watch status` answers, as lines or as data: the watcher's own record, and why there is none.
pub fn status(device: &Device, json: bool) -> Result<String> {
    let kept = WatchStatus::read(&kept_at(device)).map_err(anyhow::Error::msg)?;
    let mut status = kept.unwrap_or_else(|| {
        let mut none = WatchStatus::new(&device.device.codename);
        none.watching = Watching::NotWatching {
            why: "no watcher has written its status on this machine".into(),
        };
        none
    });
    status.own_system_declared = device.own_system.is_some();
    if suite::not_applicable(device).is_some() {
        status.watching = Watching::NotWatching {
            why: NO_LOGIN.into(),
        };
    }
    if json {
        status.json().map_err(anyhow::Error::msg)
    } else {
        Ok(words(&status))
    }
}

/// The status as a person reads it.
fn words(status: &WatchStatus) -> String {
    let at = |at: Option<At>| at.map_or_else(|| "never".to_string(), String::from);
    let watching = match &status.watching {
        Watching::Watching => format!(
            "watching since {}, last looked {}",
            at(status.since),
            at(status.seen_at)
        ),
        Watching::NotWatching { why } => format!("not watching: {why}"),
    };
    let own = match &status.declaration_unread {
        Some(why) => {
            format!("own system: the declaration could not be read, so no start is the phone's own: {why}")
        }
        None if status.own_system_declared => "own system: declared".to_string(),
        None => "no own system declared: no start is the phone's own".to_string(),
    };
    let health = |boot: &SeenBoot| match (&boot.verdict, boot.failing.len()) {
        (None, _) => "not read".to_string(),
        (Some(_), 0) => "healthy".to_string(),
        (Some(_), n) => format!("{n} failed ({})", boot.failing.join(", ")),
    };
    let last = status.last_boot.as_ref().map_or_else(
        || "last boot: none seen".to_string(),
        |b| {
            format!(
                "last boot: {} ({}), seen {}; its health: {}",
                system_words(b.system),
                b.why,
                String::from(b.seen_at),
                health(b)
            )
        },
    );
    let tallies = [
        ("own", &status.own),
        ("candidate", &status.candidate),
        ("not known", &status.not_known),
    ]
    .map(|(name, tally)| {
        let last = tally
            .last
            .as_ref()
            .map_or_else(String::new, |b| format!(", the latest {}", health(b)));
        format!(
            "{name} {} ({} unhealthy{last})",
            tally.boots, tally.unhealthy
        )
    })
    .join(", ");
    let filed = match status.filing.filed_at {
        Some(t) => format!(
            "filed {}: {}",
            String::from(t),
            status.filing.filed.join(" ")
        ),
        None => "never filed".to_string(),
    };
    let failed = status.filing.failed.as_ref().map_or_else(
        || "no failure".to_string(),
        |f| {
            format!(
                "FAILED since {} ({} times), next try {}: {}",
                String::from(f.since),
                f.times,
                at(status.filing.next_try_at),
                f.said
            )
        },
    );
    let held = status.held_message.as_ref().map_or_else(String::new, |h| {
        let why = h.holder.as_ref().map_or_else(
            || "not taken by the server, tried again".to_string(),
            |holder| format!("while {holder} keeps the phone"),
        );
        format!(
            "held: a message about boot {} since {}, {why}\n",
            h.boot_id,
            String::from(h.since)
        )
    });
    format!(
        "{}: {watching}\n{own}\n{last}\nboots seen: {tallies}\nfiling: {filed}; {failed}\n\
         waiting: {} unfiled ({} the records cannot name)\n{held}",
        status.device, status.waiting.unfiled, status.waiting.base_cannot_name
    )
}

/// What a system is called where it is said.
fn system_words(system: System) -> &'static str {
    match system {
        System::Own => "the phone's own system",
        System::Candidate => "a candidate",
        System::NotKnown => "not known which system",
    }
}

/// The file the watcher of this device keeps its status in.
fn kept_at(device: &Device) -> PathBuf {
    device.state_dir().join(watch_status::FILE)
}

/// What the watcher kept before it started, else nothing yet; a file it cannot read is said, and started over.
fn remembered(path: &Path, codename: &str) -> WatchStatus {
    match WatchStatus::read(path) {
        Ok(Some(status)) => {
            // written again it is this release's shape
            let mut status = status;
            status.schema = watch_status::SCHEMA.to_string();
            status
        }
        Ok(None) => WatchStatus::new(codename),
        Err(e) => {
            eprintln!("lpoco-lab watch: its status is started over: {e}");
            WatchStatus::new(codename)
        }
    }
}

/// A watch starts, or starts again: what failed or waits is tried at once.
fn start(status: &mut WatchStatus, now: At) {
    status.watching = Watching::Watching;
    status.since.get_or_insert(now);
    status.filing.next_try_at = Some(now);
}

/// Kept for the next start and for whoever asks; a status that cannot be written never stops the watch.
fn keep(status: &WatchStatus, path: &Path) {
    if let Err(e) = status.write(path) {
        eprintln!("lpoco-lab watch: its status is not written: {e}");
    }
}

/// A boot not seen yet: its report read, brought to the lab, judged, recorded and said. `owed` is left saying
/// whether its reports are still to be brought.
fn look(
    device: &Device,
    manifest_dir: &Path,
    status: &mut WatchStatus,
    notify: Option<&Notify>,
    owed: &mut bool,
) {
    let Ok(phone) = Phone::find(device) else {
        return;
    };
    let Some(boot_id) = phone.boot_id() else {
        return;
    };
    if status
        .last_boot
        .as_ref()
        .is_some_and(|b| b.boot_id == boot_id)
    {
        return;
    }
    let ran = match suite::of_this_boot(&phone) {
        Ok(ran) => ran,
        // no report yet: asked again at the next turn
        Err(e) => return eprintln!("lpoco-lab watch: {e:#}"),
    };
    // booted again while it was waited for: the next turn reads the new boot
    if ran
        .as_ref()
        .is_some_and(|r| !suite::of_boot(&r.report, &boot_id))
    {
        return;
    }
    let lab = as_now(device, manifest_dir);
    status.own_system_declared = lab.own.is_some();
    status.declaration_unread = lab.unread.clone();
    let now = At::now();
    let report = ran
        .as_ref()
        .map(|r| (r.report.as_str(), r.verdict.as_str()));
    let mut boot = seen(boot_id, now, report, &lab);
    let Some(ran) = ran else {
        println!("lpoco-lab watch: the suite is not on the phone - lpoco-lab suite put now");
        return saw(status, boot);
    };
    *owed = !bring_reports(device, &phone, manifest_dir, lab.own.as_ref());
    as_kept(device, &mut boot);
    println!(
        "lpoco-lab watch: a new boot of {} ({}): {}",
        system_words(boot.system),
        boot.why,
        ran.verdict
    );
    saw(status, boot.clone());
    // gathered once the phone is quiet: a burst of boots is one landing
    status.filing.next_try_at = Some(At(now.0 + QUIET.as_secs()));
    announce(status, &boot, ran.well, keeper::held_by(device), notify);
}

/// A message held while somebody kept the phone, or not taken by the server: said when no lease stands, only if the
/// phone is still in that boot and its newest report still says so.
fn say_held(
    device: &Device,
    manifest_dir: &Path,
    status: &mut WatchStatus,
    notify: Option<&Notify>,
) {
    let Some(held) = status.held_message.clone() else {
        return;
    };
    if keeper::held_by(device).is_some() {
        return;
    }
    // a phone that does not answer now is asked at the next turn
    let Ok(phone) = Phone::find(device) else {
        return;
    };
    match phone.boot_id() {
        Some(boot_id) if boot_id == held.boot_id => {}
        Some(_) => return status.held_message = None,
        None => return,
    }
    let ran = match suite::of_this_boot(&phone) {
        Ok(ran) => ran,
        Err(e) => return eprintln!("lpoco-lab watch: {e:#}"),
    };
    let Some(ran) = ran else {
        return status.held_message = None;
    };
    if !suite::of_boot(&ran.report, &held.boot_id) {
        return;
    }
    let report = Some((ran.report.as_str(), ran.verdict.as_str()));
    let lab = as_now(device, manifest_dir);
    status.declaration_unread = lab.unread.clone();
    let mut boot = seen(held.boot_id, At::now(), report, &lab);
    as_kept(device, &mut boot);
    announce(status, &boot, ran.well, None, notify);
}

/// A start whose report was judged when it was first brought keeps that word, whatever is declared by now.
fn as_kept(device: &Device, boot: &mut SeenBoot) {
    let Some(system) = reports::kept_system(&reports::dir(device), &boot.boot_id) else {
        return;
    };
    if system != boot.system {
        boot.system = system;
        boot.why = "as judged when its report was first brought".into();
    }
}

/// What the lab says of the phone as its manifest reads now: what its own system is, and its known gaps.
struct AsNow {
    own: Option<OwnSystem>,
    gaps: Vec<String>,
    /// Why no declaration could be read, where none could.
    unread: Option<String>,
}

/// Read anew at each boot: a lab that declares another system is heard without the watch starting again. Read from
/// the lab's main, as the gathering reads it, in a clone of the watcher's own; where none is to be had, from the lab
/// as it is here.
fn as_now(device: &Device, manifest_dir: &Path) -> AsNow {
    let dir = gather::Place::at_main(manifest_dir, &device.state_dir().join("declared"))
        .map(|place| place.dir)
        .unwrap_or_else(|e| {
            eprintln!("lpoco-lab watch: judged by the lab as it is here, not by its main: {e:#}");
            manifest_dir.to_path_buf()
        });
    let file = dir.join(crate::device::MANIFEST);
    match Device::load(Some(&file), &dir) {
        Ok((now, _)) => AsNow {
            gaps: now.health.gaps.components(),
            own: now.own_system,
            unread: None,
        },
        // never the declaration read at the start: the lab may since have declared another system
        Err(e) => {
            let why = shortened(&format!("{e:#}"));
            eprintln!("lpoco-lab watch: no start is the phone's own, its declaration cannot be read: {why}");
            AsNow {
                gaps: device.health.gaps.components(),
                own: None,
                unread: Some(why),
            }
        }
    }
}

/// One boot as it is recorded: `report` is its health report and the phone's verdict line, none where the phone
/// has no suite.
fn seen(boot_id: String, now: At, report: Option<(&str, &str)>, lab: &AsNow) -> SeenBoot {
    let Some((report, verdict)) = report else {
        return SeenBoot {
            boot_id,
            seen_at: now,
            system: System::NotKnown,
            why: "the suite is not on the phone".into(),
            verdict: None,
            failing: Vec::new(),
        };
    };
    let rows = suite::rows(report);
    let judged = which_system::judge(report, lab.own.as_ref());
    let why = match (&lab.unread, judged.system) {
        (Some(unread), System::NotKnown) => {
            format!("the lab's declaration could not be read: {unread}")
        }
        _ => judged.why,
    };
    SeenBoot {
        boot_id,
        seen_at: now,
        system: judged.system,
        why,
        verdict: Some(verdict.to_string()),
        failing: rows
            .into_iter()
            .filter(|r| r.outcome == "fail" && !lab.gaps.contains(&r.component))
            .map(|r| format!("{}/{}", r.component, r.test))
            .collect(),
    }
}

/// The boot counted among those of its system, and held as the last. A message still held was about a boot that is
/// no longer the phone's, so it is dropped.
fn saw(status: &mut WatchStatus, boot: SeenBoot) {
    status.held_message = None;
    let tally = status.tally_mut(boot.system);
    tally.boots += 1;
    tally.unhealthy += u32::from(!boot.failing.is_empty());
    tally.last = Some(boot.clone());
    status.last_boot = Some(boot);
}

/// The phone's reports brought to the lab, and whether they were; a failure is said.
fn bring_reports(
    device: &Device,
    phone: &Phone,
    manifest_dir: &Path,
    own: Option<&OwnSystem>,
) -> bool {
    let in_git = manifest_dir.join("tests/results");
    reports::fetch(phone, &reports::dir(device), &in_git, own)
        .inspect_err(|e| eprintln!("lpoco-lab watch: its reports are not brought yet: {e:#}"))
        .is_ok()
}

/// The reports a boot left owing, tried again; a phone that does not answer still owes them.
fn bring_owed(device: &Device, manifest_dir: &Path) -> bool {
    let Ok(phone) = Phone::find(device) else {
        return false;
    };
    let lab = as_now(device, manifest_dir);
    bring_reports(device, &phone, manifest_dir, lab.own.as_ref())
}

/// What a boot's health asks to be said. Only the phone's own system is the author's business - once per change,
/// also after a restart - and not while somebody keeps the phone: then the message is held.
fn announce(
    status: &mut WatchStatus,
    boot: &SeenBoot,
    well: bool,
    holder: Option<String>,
    notify: Option<&Notify>,
) {
    if boot.system != System::Own {
        status.held_message = None;
        return println!("lpoco-lab watch: not the phone's own system: nobody is told");
    }
    let codename = status.device.clone();
    let verdict = boot.verdict.as_deref().unwrap_or_default();
    let mut alerting = Alerting(status.told.clone());
    let said = alerting.observe(alert_text(&codename, well, verdict));
    let since = status
        .held_message
        .as_ref()
        .map_or_else(At::now, |held| held.since);
    let held = |holder| {
        Some(Held {
            since,
            boot_id: boot.boot_id.clone(),
            holder,
        })
    };
    status.held_message = match (said, holder) {
        (None, _) => None,
        (Some(_), Some(holder)) => {
            println!("lpoco-lab watch: {holder} keeps the phone: the message is held");
            held(Some(holder))
        }
        // told only when the server took it, else tried again
        (Some(said), None) if say(&said, &codename, notify) => {
            status.told = alerting.0;
            None
        }
        (Some(_), None) => held(None),
    };
}

/// Gathers where a try is due, and records how it went.
fn file_when_due(device: &Device, manifest_dir: &Path, status: &mut WatchStatus) {
    let now = At::now();
    if status.filing.next_try_at.is_none_or(|due| due > now) {
        return;
    }
    let gathered = gather_landed(device, manifest_dir, &mut status.waiting);
    filed(&mut status.filing, At::now(), gathered);
}

/// How long the longest wait between two tries of a filing that fails is.
const LONGEST_WAIT: Duration = Duration::from_secs(6 * 60 * 60);

/// A filing tried: the runs it filed, or why it did not go through - and then when it is tried again, twice as
/// late each time.
fn filed(filing: &mut Filing, now: At, gathered: std::result::Result<Vec<String>, String>) {
    filing.tried_at = Some(now);
    match gathered {
        Ok(runs) => {
            if !runs.is_empty() {
                filing.filed_at = Some(now);
                filing.filed = runs;
            }
            filing.failed = None;
            filing.next_try_at = None;
        }
        Err(said) => {
            let (since, times) = filing
                .failed
                .take()
                .map_or((now, 1), |f| (f.since, f.times + 1));
            let wait = (QUIET.as_secs() << (times - 1).min(8)).min(LONGEST_WAIT.as_secs());
            filing.next_try_at = Some(At(now.0 + wait));
            filing.failed = Some(Failure {
                since,
                said: shortened(&said),
                times,
            });
        }
    }
}

/// A tool's refusal as it is kept: it can run to pages, and its start says what failed and its end why. A login
/// written into a URL is left out.
fn shortened(said: &str) -> String {
    let mut parts = said.split("://");
    let mut clean = parts.next().unwrap_or_default().to_string();
    for part in parts {
        let host = part
            .find(|c: char| c == '/' || c.is_whitespace())
            .unwrap_or(part.len());
        clean.push_str("://");
        clean.push_str(part[..host].rfind('@').map_or(part, |at| &part[at + 1..]));
    }
    let chars: Vec<char> = clean.chars().collect();
    if chars.len() <= 600 {
        return clean;
    }
    let (start, end) = (&chars[..200], &chars[chars.len() - 400..]);
    format!(
        "{} ... {}",
        start.iter().collect::<String>(),
        end.iter().collect::<String>()
    )
}

/// The journal line for a change, and the same words to the author when a notify file says where: a publish
/// that fails is said in the journal, never stops the watch. Whether it was said everywhere it goes.
pub fn say(said: &Said, codename: &str, notify: Option<&Notify>) -> bool {
    let (title, body) = match said {
        Said::Unhealthy(t) => (format!("{codename}: unhealthy"), t.clone()),
        Said::WellAgain => (
            format!("{codename}: well again"),
            "all is well again".to_string(),
        ),
    };
    println!("lpoco-lab watch: {body}");
    notify
        .map_or(Ok(()), |n| n.publish(&title, &body))
        .inspect_err(|e| eprintln!("lpoco-lab watch: the author was not reached: {e}"))
        .is_ok()
}

/// The notify file lpoco-attended uses, read once at the start: without one the journal is all, and that is said once.
fn notify_at_start(path: &Path) -> Option<Notify> {
    match Notify::read(path) {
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

fn gather_landed(
    device: &Device,
    manifest_dir: &Path,
    waiting: &mut Waiting,
) -> std::result::Result<Vec<String>, String> {
    let mut last = String::new();
    for attempt in 1..=TRIES {
        match gather::gather(device, manifest_dir, None, true, waiting) {
            Ok(gathered) => {
                println!("lpoco-lab watch: {}", gathered.said);
                return Ok(gathered.filed);
            }
            Err(e) => {
                last = format!("{e:#}");
                eprintln!(
                    "lpoco-lab watch: gathering did not go through (try {attempt} of {TRIES}): {last}"
                );
            }
        }
    }
    eprintln!("lpoco-lab watch: tried again later - what is unfiled is filed then");
    Err(last)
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
mod state_tests {
    use super::*;

    const MORNING: At = At(1_798_448_880);

    fn boot(id: &str, system: System, failing: &[&str]) -> SeenBoot {
        SeenBoot {
            boot_id: id.into(),
            seen_at: MORNING,
            system,
            why: "a test's".into(),
            verdict: Some("r: healthy: 1 pass".into()),
            failing: failing.iter().map(|s| s.to_string()).collect(),
        }
    }

    /// A boot whose report's verdict names a failing check.
    fn sick(id: &str, system: System) -> SeenBoot {
        let mut sick = boot(id, system, &["wifi/x"]);
        sick.verdict = Some("r: UNHEALTHY: 1 failing of 34 - wifi/x (d)".into());
        sick
    }

    #[test]
    fn only_the_phones_own_system_is_told_of() {
        let (port, seen) = crate::notify::tests::serve();
        let notify = Notify::read(&crate::notify::tests::file("watch-own", port, "")).unwrap();
        let mut status = WatchStatus::new("xiaomi-surya");
        for system in [System::Candidate, System::NotKnown] {
            announce(&mut status, &sick("a", system), false, None, Some(&notify));
        }
        assert_eq!((seen.lock().unwrap().len(), status.told.clone()), (0, None));
        announce(
            &mut status,
            &sick("b", System::Own),
            false,
            None,
            Some(&notify),
        );
        assert_eq!(seen.lock().unwrap().len(), 1);
        // a candidate that is well says nothing of the phone's own being well again
        let well = boot("c", System::Candidate, &[]);
        announce(&mut status, &well, true, None, Some(&notify));
        assert_eq!(seen.lock().unwrap().len(), 1);
        assert!(status.told.is_some());
    }

    #[test]
    fn while_the_phone_is_kept_a_message_is_held_and_a_new_boot_drops_it() {
        let (port, seen) = crate::notify::tests::serve();
        let notify = Notify::read(&crate::notify::tests::file("watch-held", port, "")).unwrap();
        let mut status = WatchStatus::new("xiaomi-surya");
        let keeper = Some("a-keeper".to_string());
        announce(
            &mut status,
            &sick("a", System::Own),
            false,
            keeper,
            Some(&notify),
        );
        assert_eq!(seen.lock().unwrap().len(), 0);
        let held = status.held_message.clone().unwrap();
        assert_eq!(
            (held.boot_id.as_str(), held.holder.as_deref()),
            ("a", Some("a-keeper"))
        );
        assert_eq!(status.told, None, "nothing is said yet");
        saw(&mut status, sick("b", System::Candidate));
        assert_eq!(status.held_message, None);
    }

    #[test]
    fn a_kept_refusal_holds_its_start_and_its_end_and_no_login() {
        let long = format!("filing 1: {} no space left", "tad says ".repeat(200));
        let kept = shortened(&long);
        assert!(kept.starts_with("filing 1: tad says"), "{kept}");
        assert!(kept.ends_with("no space left"), "{kept}");
        assert!(kept.len() < 620, "{}", kept.len());
        assert_eq!(
            shortened("git clone https://someone:tk_secret@example.org/lab.git: refused"),
            "git clone https://example.org/lab.git: refused"
        );
        assert_eq!(
            shortened("see http://a.example/x@y"),
            "see http://a.example/x@y"
        );
    }

    #[test]
    fn a_boot_is_counted_among_those_of_its_system() {
        let mut status = WatchStatus::new("xiaomi-surya");
        saw(&mut status, boot("a", System::Candidate, &[]));
        saw(
            &mut status,
            boot("b", System::NotKnown, &["wifi/interface"]),
        );
        saw(
            &mut status,
            boot("c", System::Candidate, &["audio/sound-card"]),
        );
        assert_eq!(
            (status.candidate.boots, status.candidate.unhealthy),
            (2, 1),
            "{status:?}"
        );
        assert_eq!((status.not_known.boots, status.own.boots), (1, 0));
        assert_eq!(status.last_boot.map(|b| b.boot_id).as_deref(), Some("c"));
    }

    #[test]
    fn a_filing_that_fails_waits_twice_as_long_each_time_up_to_six_hours() {
        let mut filing = Filing::default();
        let waits: Vec<u64> = (0..7)
            .map(|_| {
                filed(&mut filing, MORNING, Err("refused".into()));
                (filing.next_try_at.unwrap().0 - MORNING.0) / 60
            })
            .collect();
        assert_eq!(waits, [15, 30, 60, 120, 240, 360, 360]);
        let failed = filing.failed.clone().unwrap();
        assert_eq!((failed.since, failed.times), (MORNING, 7));
        filed(&mut filing, MORNING, Ok(vec!["20261228-090000".into()]));
        assert_eq!((filing.failed, filing.next_try_at), (None, None));
        assert_eq!(filing.filed_at, Some(MORNING));
    }

    #[test]
    fn a_try_that_had_nothing_to_file_does_not_say_it_filed() {
        let mut filing = Filing::default();
        filed(&mut filing, MORNING, Ok(Vec::new()));
        assert_eq!((filing.tried_at, filing.filed_at), (Some(MORNING), None));
    }

    #[test]
    fn a_restart_tries_at_once_and_does_not_say_again_what_was_said() {
        let dir = std::env::temp_dir().join(format!("devlab-watch-state-{}", std::process::id()));
        let path = dir.join(watch_status::FILE);
        let mut status = remembered(&path, "xiaomi-surya");
        start(&mut status, MORNING);
        announce(&mut status, &sick("a", System::Own), false, None, None);
        let told = status.told.clone();
        saw(&mut status, boot("a", System::Own, &["wifi/x"]));
        keep(&status, &path);

        let mut again = remembered(&path, "xiaomi-surya");
        start(&mut again, At(MORNING.0 + 60));
        assert_eq!(again.since, Some(MORNING), "one record, not a new one");
        assert_eq!(again.filing.next_try_at, Some(At(MORNING.0 + 60)));
        assert_eq!(again.told, told);
        assert!(told.is_some());
        assert_eq!(again.last_boot.map(|b| b.boot_id).as_deref(), Some("a"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_boot_holds_its_failing_checks_without_the_known_gaps() {
        // the captured line of which_system.rs's tests, its one check as a failure and as a gap's
        let report = include_str!("../tests/fixtures/which-system/written.jsonl")
            .replace("\"outcome\":\"pass\"", "\"outcome\":\"fail\"");
        let lab = |gaps: &[&str]| AsNow {
            own: None,
            unread: None,
            gaps: gaps.iter().map(|g| g.to_string()).collect(),
        };
        let failing =
            |gaps: &[&str]| seen("a".into(), MORNING, Some((&report, "r: x")), &lab(gaps)).failing;
        assert_eq!(failing(&[]), ["kernel/made-up"]);
        assert_eq!(failing(&["kernel"]), Vec::<String>::new());
    }

    #[test]
    fn the_status_is_said_in_words() {
        let mut status = WatchStatus::new("xiaomi-surya");
        saw(
            &mut status,
            boot("a", System::NotKnown, &["wifi/interface"]),
        );
        filed(
            &mut status.filing,
            MORNING,
            Err("tad render refused".into()),
        );
        let said = words(&status);
        for part in [
            "no own system declared",
            "last boot: not known which system (a test's), seen 2026-12-28T09:08:00Z; its health: 1 failed (wifi/interface)",
            "FAILED since 2026-12-28T09:08:00Z (1 times), next try 2026-12-28T09:23:00Z: tad render refused",
        ] {
            assert!(said.contains(part), "{part} not in:\n{said}");
        }
    }
}

#[cfg(test)]
mod publish_tests {
    use super::*;
    use crate::notify::tests::{file, serve};

    /// The proof's whole run on fake reports: well, well, a failing check twice, well again, well.
    #[test]
    fn one_message_per_change_of_health_and_none_while_well() {
        let (port, seen) = serve();
        // the notify file is the test's own, pinned to a stand-in server: never the author's
        let n = Notify::read(&file("watch", port, "")).unwrap();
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
