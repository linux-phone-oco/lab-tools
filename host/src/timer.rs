//! The user timers the lab host writes for its own jobs (`follow`, `clones`, `releases`): the one shape of their unit
//! pair, and the words of a declaration they share - an `every`, a clock window, a path under the lab user's home.
//! Each job names only what differs (its description, first start, timeout); the text is made here.

/// Where the host's own binary is, as a user unit reads it.
const BIN: &str = "%h/.local/bin/lpoco-host";

/// One job's unit pair: `lpoco-host-NAME.timer` starts `lpoco-host-NAME.service`, which runs `lpoco-host NAME now`.
pub struct Unit<'a> {
    /// The job's subcommand, and the middle of both unit names.
    pub name: &'static str,
    pub timer_description: &'static str,
    pub service_description: &'static str,
    /// `OnBootSec`: the first start after boot, so the jobs do not all start at once.
    pub boot: &'static str,
    /// `TimeoutStartSec` of the service, when the job may run longer than systemd's default.
    pub timeout: Option<&'a str>,
    /// One `Environment=` value of the service, when the job needs one.
    pub environment: Option<&'static str>,
}

impl Unit<'_> {
    pub fn timer_name(&self) -> String {
        format!("lpoco-host-{}.timer", self.name)
    }

    pub fn service_name(&self) -> String {
        format!("lpoco-host-{}.service", self.name)
    }

    /// The timer: first `boot` after boot, then `every` after each run began.
    pub fn timer_text(&self, every: &str) -> String {
        let (description, boot) = (self.timer_description, self.boot);
        format!("[Unit]\nDescription={description}\n\n[Timer]\nOnBootSec={boot}\nOnUnitActiveSec={every}\n\n[Install]\nWantedBy=timers.target\n")
    }

    /// The service. `lab` is the lab.toml the host was prepared from when that is not the default one: the service
    /// reads that file, not the default place.
    pub fn service_text(&self, lab: Option<&str>) -> String {
        let (description, name) = (self.service_description, self.name);
        let args = lab
            .map(|l| format!(" --lab {}", unit_quoted(l)))
            .unwrap_or_default();
        let environment = self
            .environment
            .map(|e| format!("Environment={e}\n"))
            .unwrap_or_default();
        let timeout = self
            .timeout
            .map(|t| format!("TimeoutStartSec={t}\n"))
            .unwrap_or_default();
        format!("[Unit]\nDescription={description}\n\n[Service]\nType=oneshot\n{environment}{timeout}ExecStart={BIN} {name} now{args}\n")
    }
}

/// A word of an ExecStart line in double quotes, with what systemd reads inside them escaped: backslash, quote,
/// newline, `%` specifiers and `$` variables.
pub fn unit_quoted(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '%' => out.push_str("%%"),
            '$' => out.push_str("$$"),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// `every` reaches a unit file: a number and a unit (`15min`, `1h`).
pub fn valid_every(table: &str, s: &str) -> Result<(), String> {
    valid_span(table, "every", s)
}

/// A time span a declaration's `key` puts in a unit file.
pub fn valid_span(table: &str, key: &str, s: &str) -> Result<(), String> {
    let digits = s.chars().take_while(|c| c.is_ascii_digit()).count();
    let unit = &s[digits..];
    if digits > 0
        && !unit.is_empty()
        && unit.chars().all(|c| c.is_ascii_lowercase())
        && every_seconds(s).is_some()
    {
        Ok(())
    } else {
        Err(format!(
            "{table} {key} = {s:?} must be a number and a unit (s, min, h, d, w), as 15min or 1h"
        ))
    }
}

/// `every` in seconds (`15min`, `1h`, `90s`, `1d`); None for a unit systemd reads that this does not.
pub fn every_seconds(s: &str) -> Option<u64> {
    let digits = s.chars().take_while(char::is_ascii_digit).count();
    let n: u64 = s[..digits].parse().ok()?;
    let unit = match &s[digits..] {
        "s" | "sec" | "second" | "seconds" => 1,
        "m" | "min" | "minute" | "minutes" => 60,
        "h" | "hr" | "hour" | "hours" => 3600,
        "d" | "day" | "days" => 86_400,
        "w" | "week" | "weeks" => 604_800,
        _ => return None,
    };
    n.checked_mul(unit)
}

/// A place a declaration names that cannot leave the lab user's home: `~/` and something under it, no `..`, no
/// control character.
pub fn under_home(p: &str) -> bool {
    p.starts_with("~/")
        && p.len() > 2
        && !p.split('/').any(|s| s == "..")
        && !p.chars().any(|c| c.is_control())
}

/// A time of day as minutes after midnight: `HH:MM`, two digits each.
pub fn parse_clock(s: &str) -> Option<u32> {
    let (h, m) = s.split_once(':')?;
    let two = |x: &str| x.len() == 2 && x.chars().all(|c| c.is_ascii_digit());
    if !two(h) || !two(m) {
        return None;
    }
    let (h, m): (u32, u32) = (h.parse().ok()?, m.parse().ok()?);
    (h < 24 && m < 60).then_some(h * 60 + m)
}

/// `[follow] window`: `HH:MM-HH:MM`, local time, from (included) to (excluded); it may cross midnight. Minutes after
/// midnight, start and end.
pub fn parse_window(table: &str, s: &str) -> Result<(u32, u32), String> {
    let bad = || format!("{table} window = {s:?} must be two clock times, as 02:00-05:00");
    let (a, b) = s.split_once('-').ok_or_else(bad)?;
    match (parse_clock(a), parse_clock(b)) {
        (Some(from), Some(to)) if from != to => Ok((from, to)),
        _ => Err(bad()),
    }
}

/// Whether the minute of the day lies in the window.
pub fn in_window((from, to): (u32, u32), minute: u32) -> bool {
    if from < to {
        (from..to).contains(&minute)
    } else {
        minute >= from || minute < to
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_word_in_an_exec_line_is_quoted_so_systemd_reads_it_back_whole() {
        assert_eq!(unit_quoted("/a b/lab.toml"), "\"/a b/lab.toml\"");
        assert_eq!(unit_quoted("a%h$X\"\\\n"), "\"a%%h$$X\\\"\\\\\\n\"");
    }

    #[test]
    fn a_service_runs_its_job_now_and_reads_the_lab_it_was_prepared_from() {
        let u = Unit {
            name: "job",
            timer_description: "t",
            service_description: "s",
            boot: "2min",
            timeout: None,
            environment: None,
        };
        assert!(u.service_text(None).ends_with("lpoco-host job now\n"));
        assert!(u
            .service_text(Some("/x y"))
            .ends_with("lpoco-host job now --lab \"/x y\"\n"));
        assert_eq!(u.timer_name(), "lpoco-host-job.timer");
        assert_eq!(u.service_name(), "lpoco-host-job.service");
    }

    #[test]
    fn an_interval_is_a_number_and_a_unit() {
        assert!(valid_every("[follow]", "15min").is_ok() && valid_every("[follow]", "1h").is_ok());
        for bad in ["", "min", "15", "15 min", "15min\nExecStart=x", "-1h"] {
            assert!(valid_every("[follow]", bad).is_err(), "{bad:?}");
        }
        assert!(
            valid_every("[follow]", "5ms").is_err(),
            "a unit every_seconds cannot read must not pass quietly"
        );
    }

    #[test]
    fn an_interval_in_seconds() {
        assert_eq!(every_seconds("15min"), Some(900));
        assert_eq!(every_seconds("1h"), Some(3600));
        assert_eq!(every_seconds("2days"), Some(172_800));
        assert_eq!(every_seconds("5fortnights"), None);
    }

    #[test]
    fn a_place_stays_under_the_lab_users_home() {
        assert!(under_home("~/Projects") && under_home("~/a/b"));
        for bad in ["~/", "~", "/etc", "~/../x", "~/a/../b", "~/a\nb", "~x/a"] {
            assert!(!under_home(bad), "{bad:?}");
        }
    }

    #[test]
    fn a_window_is_two_clock_times_and_may_cross_midnight() {
        let w = parse_window("[follow]", "02:00-05:30").unwrap();
        assert_eq!(w, (120, 330));
        assert!(in_window(w, 120) && in_window(w, 329) && !in_window(w, 330) && !in_window(w, 119));
        let night = parse_window("[follow]", "22:00-04:00").unwrap();
        assert!(in_window(night, 23 * 60) && in_window(night, 0) && in_window(night, 239));
        assert!(!in_window(night, 240) && !in_window(night, 12 * 60));
        for bad in [
            "",
            "2:00-5:00",
            "02:00",
            "02:00-02:00",
            "24:00-05:00",
            "02:60-05:00",
            "02:00-05:00\nx",
            "02:00 - 05:00",
        ] {
            assert!(parse_window("[follow]", bad).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn a_clock_is_hours_and_minutes() {
        assert_eq!(parse_clock("07:05"), Some(425));
        assert_eq!(parse_clock("7:05"), None);
        assert_eq!(parse_clock("24:00"), None);
    }
}
