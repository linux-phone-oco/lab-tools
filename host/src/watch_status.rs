//! What a device's watcher (`devlab watch`) has seen and done: the answer of `devlab watch status --json`, and what
//! the watcher keeps across its own restarts. The watcher writes it (devlab/src/watch.rs), `check` reads it, and
//! anyone can ask it when it last filed and whether that failed. Its schema: host/schema/watch-status.schema.json.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// The status's schema, at the release that writes it.
pub const SCHEMA: &str = concat!(
    "https://raw.githubusercontent.com/linux-phone-oco/lab-tools/lpoco-host-v",
    env!("CARGO_PKG_VERSION"),
    "/host/schema/watch-status.schema.json"
);

/// The status's file in the device's state folder.
pub const FILE: &str = "watch.json";

/// Filings failed in a row from which `check` fails: one or two can be the network's.
const FAILING_FROM: u32 = 3;

/// A moment, in seconds since 1970; written as `YYYY-MM-DDTHH:MM:SSZ` (UTC).
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default, Serialize, Deserialize, JsonSchema,
)]
#[serde(try_from = "String", into = "String")]
#[schemars(with = "String")]
pub struct At(pub u64);

impl At {
    pub fn now() -> At {
        At(std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs()))
    }
}

impl From<At> for String {
    fn from(at: At) -> String {
        // days since 1970 to year, month, day: Howard Hinnant's civil_from_days
        let z = (at.0 / 86_400) as i64 + 719_468;
        let era = z.div_euclid(146_097);
        let doe = z.rem_euclid(146_097);
        let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let day = doy - (153 * mp + 2) / 5 + 1;
        let month = if mp < 10 { mp + 3 } else { mp - 9 };
        let year = yoe + era * 400 + i64::from(month <= 2);
        let s = at.0 % 86_400;
        format!(
            "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
            s / 3600,
            s % 3600 / 60,
            s % 60
        )
    }
}

impl TryFrom<String> for At {
    type Error = String;

    fn try_from(text: String) -> Result<At, String> {
        let no = || format!("{text:?} is not a moment as YYYY-MM-DDTHH:MM:SSZ");
        let number = |from: usize, to: usize| {
            text.get(from..to)
                .and_then(|t| t.parse::<i64>().ok())
                .ok_or_else(no)
        };
        if text.len() != 20 || !text.ends_with('Z') {
            return Err(no());
        }
        let (month, day) = (number(5, 7)?, number(8, 10)?);
        // Howard Hinnant's days_from_civil, the other way of the above
        let year = number(0, 4)? - i64::from(month <= 2);
        let era = year.div_euclid(400);
        let yoe = year - era * 400;
        let doy = (153 * ((month + 9) % 12) + 2) / 5 + day - 1;
        let days = era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719_468;
        let seconds =
            days * 86_400 + number(11, 13)? * 3600 + number(14, 16)? * 60 + number(17, 19)?;
        u64::try_from(seconds).map(At).map_err(|_| no())
    }
}

/// Which system a start of the phone was of, as its health report says it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum System {
    /// The phone's own, as `[own_system]` declares it.
    Own,
    /// Another: started from memory, or of another set or kernel.
    Candidate,
    /// The report does not say enough to tell.
    NotKnown,
}

impl System {
    /// As it is written, in the status and in the lab's records.
    pub fn word(self) -> &'static str {
        match self {
            System::Own => "own",
            System::Candidate => "candidate",
            System::NotKnown => "not_known",
        }
    }
}

/// Whether this device is watched at all.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum Watching {
    Watching,
    NotWatching { why: String },
}

/// One start of the phone, as the watcher saw it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SeenBoot {
    pub boot_id: String,
    pub seen_at: At,
    pub system: System,
    /// Why it was judged so.
    pub why: String,
    /// The verdict line of its health report; null until the report is read.
    pub verdict: Option<String>,
    /// Its failing checks, `component/test`, the known gaps left out.
    pub failing: Vec<String>,
}

/// The starts of one kind of system seen since this record began.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Tally {
    pub boots: u32,
    /// Of them, those whose report named a failing check.
    pub unhealthy: u32,
    /// The latest of them.
    pub last: Option<SeenBoot>,
}

/// A filing that did not succeed, and has not since.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Failure {
    /// When the first of these failed tries was made.
    pub since: At,
    /// What the last try said.
    pub said: String,
    /// How many tries in a row failed.
    pub times: u32,
}

/// The filing of reports into the lab's records.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Filing {
    pub tried_at: Option<At>,
    /// When a filing last succeeded.
    pub filed_at: Option<At>,
    /// The runs that filing filed.
    pub filed: Vec<String>,
    pub failed: Option<Failure>,
    /// When the next try is due; null where none is.
    pub next_try_at: Option<At>,
}

/// Reports gathered here that the lab's records do not hold.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Waiting {
    pub unfiled: u32,
    /// Of them, those not filed because the records have no way to say which system they are of.
    pub base_cannot_name: u32,
}

/// A message that is still to be sent: held while somebody works on the phone, or not taken by the server.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Held {
    pub since: At,
    /// The start it is about.
    pub boot_id: String,
    /// Who holds the phone's lease; null where the server did not take the message.
    pub holder: Option<String>,
}

/// Everything the watcher of one device knows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct WatchStatus {
    #[serde(rename = "$schema")]
    pub schema: String,
    pub device: String,
    pub watching: Watching,
    /// Whether the lab declares `[own_system]`: without it no start is the phone's own.
    pub own_system_declared: bool,
    /// Why the lab's declaration could not be read when last looked for: no start is the phone's own then.
    pub declaration_unread: Option<String>,
    /// When this record of the watch began.
    pub since: Option<At>,
    /// When the watcher last looked at the phone.
    pub seen_at: Option<At>,
    pub last_boot: Option<SeenBoot>,
    pub own: Tally,
    pub candidate: Tally,
    pub not_known: Tally,
    pub filing: Filing,
    pub waiting: Waiting,
    pub held_message: Option<Held>,
    /// The unhealthy message sent, until the phone's own system is well again.
    pub told: Option<String>,
}

/// Where the status of `codename`'s watcher is kept on the lab machine.
pub fn path(home: &str, codename: &str) -> PathBuf {
    Path::new(home)
        .join(".local/state/devlab")
        .join(codename)
        .join(FILE)
}

impl WatchStatus {
    /// Of a device nothing is known of yet.
    pub fn new(device: &str) -> WatchStatus {
        WatchStatus {
            schema: SCHEMA.to_string(),
            device: device.to_string(),
            watching: Watching::Watching,
            own_system_declared: false,
            declaration_unread: None,
            since: None,
            seen_at: None,
            last_boot: None,
            own: Tally::default(),
            candidate: Tally::default(),
            not_known: Tally::default(),
            filing: Filing::default(),
            waiting: Waiting::default(),
            held_message: None,
            told: None,
        }
    }

    pub fn tally_mut(&mut self, system: System) -> &mut Tally {
        match system {
            System::Own => &mut self.own,
            System::Candidate => &mut self.candidate,
            System::NotKnown => &mut self.not_known,
        }
    }

    /// The status kept at `path`; none where nobody has written one.
    pub fn read(path: &Path) -> Result<Option<WatchStatus>, String> {
        let said = |e: &dyn std::fmt::Display| format!("{}: {e}", path.display());
        match std::fs::read_to_string(path) {
            Ok(text) => serde_json::from_str(&text).map(Some).map_err(|e| said(&e)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(said(&e)),
        }
    }

    pub fn json(&self) -> Result<String, String> {
        serde_json::to_string_pretty(self)
            .map(|text| text + "\n")
            .map_err(|e| format!("watch status: {e}"))
    }

    /// Kept at `path`, whole or not at all.
    pub fn write(&self, path: &Path) -> Result<(), String> {
        let said = |e: std::io::Error| format!("{}: {e}", path.display());
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(said)?;
        }
        let next = path.with_extension("json.new");
        std::fs::write(&next, self.json()?).map_err(said)?;
        std::fs::rename(&next, path).map_err(said)
    }
}

/// How long a watcher may not have looked before what it last said is no longer taken: it looks each minute, and a
/// gathering with its landings can keep it for more than an hour.
const STALE_AFTER: u64 = 2 * 60 * 60;

/// The longest piece of another's words a `check` line carries: its start says what failed, its end why.
const SAID_AT_MOST: usize = 300;

/// What a tool, the phone or a file said, as a `check` line carries it: one line of bounded length, the home folder
/// written `~`, and without the `: FAIL` a failing line is told by (check_answer.rs).
pub(crate) fn embedded(said: &str, home: &str) -> String {
    let mut said = said.split_whitespace().collect::<Vec<_>>().join(" ");
    if home.len() > 1 {
        said = said.replace(home, "~");
    }
    said = crate::check_answer::not_failing(&said);
    let chars: Vec<char> = said.chars().collect();
    if chars.len() <= SAID_AT_MOST {
        return said;
    }
    let (start, end) = (&chars[..100], &chars[chars.len() - (SAID_AT_MOST - 100)..]);
    format!(
        "{} ... {}",
        start.iter().collect::<String>(),
        end.iter().collect::<String>()
    )
}

/// `check`'s lines on the watcher of `codename` as it is `now`, and whether one of them fails. `home` is the folder
/// the lines do not name.
pub fn check_lines(
    codename: &str,
    read: Result<Option<WatchStatus>, String>,
    now: At,
    home: &str,
) -> (Vec<String>, bool) {
    let line = |words: String| format!("watch {codename}: {words}");
    let said = |words: &str| embedded(words, home);
    let one = |words: String| (vec![line(words)], false);
    let status = match read {
        Ok(Some(status)) => status,
        Ok(None) => return one("not measured, no watcher has written its status here".into()),
        Err(e) => {
            return one(format!(
                "not measured, its status cannot be read: {}",
                said(&e)
            ))
        }
    };
    if let Watching::NotWatching { why } = &status.watching {
        return one(format!("not measured, not watching: {}", said(why)));
    }
    let mut fails = false;
    let filed = status.filing.filed_at.map_or_else(
        || "nothing filed yet".to_string(),
        |at| format!("filed {}", String::from(at)),
    );
    let stopped = status
        .seen_at
        .filter(|seen| now.0.saturating_sub(seen.0) > STALE_AFTER);
    let mut lines = vec![line(
        match (&status.filing.failed, stopped) {
            (Some(failed), _) if failed.times >= FAILING_FROM => {
                fails = true;
                format!(
                    "FAIL, cannot file since {} ({} tries): {}",
                    String::from(failed.since),
                    failed.times,
                    said(&failed.said)
                )
            }
            (_, Some(seen)) => format!(
                "not measured, its watcher has not looked since {}, is it running? ({filed})",
                String::from(seen)
            ),
            (Some(failed), None) => format!(
                "not measured, filing failed since {} ({} {}), not filed: {}",
                String::from(failed.since),
                failed.times,
                if failed.times == 1 { "try" } else { "tries" },
                said(&failed.said)
            ),
            // what cannot be named is never filed, however often it is tried
            (None, None) if status.waiting.base_cannot_name > 0 => format!("not measured, {filed}"),
            (None, None) => format!("ok, {filed}"),
        } + &waiting_words(&status.waiting),
    )];
    // nobody is pinged about such a start, so it is said here; a lab that declares no own system knows every one is
    let declares = status.own_system_declared || status.declaration_unread.is_some();
    let unknown = status
        .last_boot
        .as_ref()
        .filter(|boot| declares && boot.system == System::NotKnown);
    if let Some(boot) = unknown {
        let health = match (&boot.verdict, boot.failing.len()) {
            (None, _) => "not read yet".to_string(),
            (Some(_), 0) => "healthy".to_string(),
            (Some(_), n) => format!("{n} failed ({})", said(&boot.failing.join(", "))),
        };
        lines.push(line(format!(
            "not measured, last boot: not known which system ({}); its health: {health}",
            said(&boot.why)
        )));
    }
    (lines, fails)
}

/// `; N reports wait to be filed`, where some do, and how many of them the records have no way to name.
fn waiting_words(waiting: &Waiting) -> String {
    let cannot = match waiting.base_cannot_name {
        0 => String::new(),
        n => format!(" ({n} the lab's test-run record cannot name)"),
    };
    match waiting.unfiled {
        0 => String::new(),
        1 => format!("; 1 report waits to be filed{cannot}"),
        n => format!("; {n} reports wait to be filed{cannot}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_status_has_the_committed_schema() {
        schema_from_types::hold::<WatchStatus>("schema/watch-status.schema.json");
    }

    #[test]
    fn the_status_names_its_schema_at_this_release() {
        assert_eq!(
            SCHEMA,
            schema_from_types::raw_url(
                "linux-phone-oco/lab-tools",
                &format!("lpoco-host-v{}", env!("CARGO_PKG_VERSION")),
                "host/schema/watch-status.schema.json",
            )
        );
    }

    /// The seconds and their words are `date -u`'s.
    #[test]
    fn a_moment_is_written_in_utc_and_read_back() {
        for (seconds, words) in [
            (0, "1970-01-01T00:00:00Z"),
            (951_782_400, "2000-02-29T00:00:00Z"),
            (1_798_448_880, "2026-12-28T09:08:00Z"),
        ] {
            assert_eq!(String::from(At(seconds)), words);
            assert_eq!(At::try_from(words.to_string()), Ok(At(seconds)));
        }
        assert!(At::try_from("yesterday".to_string()).is_err());
    }

    #[test]
    fn reports_that_wait_are_said() {
        let mut status = WatchStatus::new("xiaomi-surya");
        status.waiting = Waiting {
            unfiled: 3,
            base_cannot_name: 2,
        };
        assert_eq!(
            check_lines("xiaomi-surya", Ok(Some(status.clone())), At(1_798_448_880), ""),
            (
                vec![
                    "watch xiaomi-surya: not measured, nothing filed yet; 3 reports wait to be filed (2 the lab's test-run record cannot name)"
                        .to_string()
                ],
                false
            )
        );
        // those that can be named are only not filed yet
        status.waiting.base_cannot_name = 0;
        assert_eq!(
            check_lines("xiaomi-surya", Ok(Some(status)), At(1_798_448_880), "").0,
            ["watch xiaomi-surya: ok, nothing filed yet; 3 reports wait to be filed"]
        );
    }

    #[test]
    fn a_watcher_that_has_not_looked_for_two_hours_is_not_taken_at_its_word() {
        let mut status = WatchStatus::new("xiaomi-surya");
        status.filing.filed_at = Some(At(1_798_448_880));
        status.seen_at = Some(At(1_798_448_880));
        let at = |later| check_lines("xiaomi-surya", Ok(Some(status.clone())), At(later), "").0;
        assert_eq!(
            at(1_798_448_880 + STALE_AFTER),
            ["watch xiaomi-surya: ok, filed 2026-12-28T09:08:00Z"]
        );
        assert_eq!(
            at(1_798_448_880 + STALE_AFTER + 1),
            ["watch xiaomi-surya: not measured, its watcher has not looked since 2026-12-28T09:08:00Z, is it running? (filed 2026-12-28T09:08:00Z)"]
        );
    }

    #[test]
    fn a_status_is_read_back_as_written() {
        let dir = std::env::temp_dir().join(format!("watch-status-{}", std::process::id()));
        let path = dir.join("watch.json");
        assert_eq!(WatchStatus::read(&path), Ok(None));
        let mut status = WatchStatus::new("xiaomi-surya");
        status.since = Some(At(1_798_448_880));
        status.tally_mut(System::Candidate).boots = 2;
        status.write(&path).unwrap();
        assert_eq!(WatchStatus::read(&path), Ok(Some(status)));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
