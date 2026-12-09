// SPDX-License-Identifier: MIT OR Apache-2.0
//! Declared host timers and the pause (backlog host-timers-replace-cron): what a GitHub cron job ran is a user
//! timer here, declared in lab.toml `[[timers]]` as a name, the repository it runs in, a command and when
//! (`every` or `calendar`); `[pause]` names the timers stopped on purpose, which `prepare` installs and never
//! enables. The unit texts and every rule about a declaration are here, pure; main.rs writes the files.

use crate::{DeclaredTimer, Lab, Pause, ToolPin};

/// The unit names `lpoco host` makes for its own verbs (without `.timer`): a declared timer takes none of them.
/// The verbs hold their timers' names; these are the same without the suffix.
fn own() -> [&'static str; 3] {
    [
        crate::follow::FOLLOW_TIMER,
        crate::clones::TIMER,
        crate::releases::TIMER,
    ]
    .map(|t| t.strip_suffix(".timer").unwrap_or(t))
}

/// The PATH a declared timer's command runs with: a user service has no login shell's, and the lab's tools
/// (tad, rust-script, land) live in these two folders.
const PATH: &str = "%h/.local/bin:%h/.cargo/bin:/usr/local/bin:/usr/bin:/bin";

/// What the pause says of one timer.
#[derive(Debug, PartialEq)]
pub enum Paused<'a> {
    /// not named by a pause
    No,
    /// named, and not enabled: prepare installs its units and leaves it so
    LeftDisabled { why: Option<&'a str> },
    /// named, and enabled: prepare disables it
    StillEnabled { why: Option<&'a str> },
}

impl Paused<'_> {
    /// The line plan and prepare say of the timer; None when it is not paused.
    pub fn line(&self, timer: &str) -> Option<String> {
        let (state, why) = match self {
            Paused::No => return None,
            Paused::LeftDisabled { why } => ("paused, left disabled", why),
            Paused::StillEnabled { why } => ("paused, but enabled: prepare disables it", why),
        };
        let why = why.map(|w| format!(" ({w})")).unwrap_or_default();
        Some(format!("{timer}: {state}{why}"))
    }
}

/// Is `timer` (a unit name without `.timer`) named by the pause, and is it enabled now.
pub fn paused<'a>(pause: Option<&'a Pause>, timer: &str, enabled: bool) -> Paused<'a> {
    let Some(p) = pause.filter(|p| p.timers.iter().any(|t| t == timer)) else {
        return Paused::No;
    };
    let why = p.why.as_deref();
    if enabled {
        Paused::StillEnabled { why }
    } else {
        Paused::LeftDisabled { why }
    }
}

/// Every timer a lab.toml makes, by unit name without `.timer`: the verbs' own, the tools' and the declared ones.
pub fn declared_names(lab: &Lab) -> Vec<String> {
    let own = own();
    let own = [
        (lab.follow.is_some(), own[0]),
        (lab.clones.is_some(), own[1]),
        (lab.releases.is_some(), own[2]),
    ]
    .into_iter()
    .filter(|(declared, _)| *declared)
    .map(|(_, n)| n.to_string());
    let tools = lab.tools.values().flat_map(|p| match p {
        ToolPin::Release { timers, .. } => timers.clone(),
        _ => vec![],
    });
    let declared = lab.timers.iter().map(|t| t.name.clone());
    own.chain(tools).chain(declared).collect()
}

/// A `[pause]` that names only timers the lab declares, each once: a typo would otherwise pause nothing.
pub fn valid_pause(lab: &Lab, pause: &Pause) -> Result<(), String> {
    let known = declared_names(lab);
    for (i, t) in pause.timers.iter().enumerate() {
        crate::safe_word("timer", t).map_err(|e| format!("[pause] timers: {e}"))?;
        if !known.contains(t) {
            return Err(format!(
                "[pause] timers: {t} is no timer this lab.toml declares (one of: {})",
                known.join(", ")
            ));
        }
        if pause.timers[..i].contains(t) {
            return Err(format!("[pause] timers: {t} is named twice"));
        }
    }
    if pause
        .why
        .as_deref()
        .is_some_and(|w| w.chars().any(char::is_control))
    {
        return Err("[pause] why must be one line".into());
    }
    Ok(())
}

/// The declared timers, each fit to be a unit: one word for a name that no other timer has, a repository under the
/// home, a command, and when it runs.
pub fn valid(lab: &Lab) -> Result<(), String> {
    let names = declared_names(lab);
    for t in &lab.timers {
        let at = |why: String| format!("[[timers]] {}: {why}", t.name);
        crate::safe_word("name", &t.name).map_err(|e| format!("[[timers]] {e}"))?;
        if t.name.contains('.') {
            return Err(at(
                "a name is one word of letters, digits, '_' and '-'".into()
            ));
        }
        if own().contains(&t.name.as_str()) {
            return Err(at("is the name of a timer lpoco host makes".into()));
        }
        // the timer name is the unit name: a tool's timer or another declaration holding it is a clash
        if names.iter().filter(|n| **n == t.name).count() > 1 {
            return Err(at("is declared twice (a timer's name is its unit's)".into()));
        }
        let repo_ok = t.repo.starts_with("~/")
            && t.repo.len() > 2
            && !t.repo.split('/').any(|s| s == "..")
            && !t
                .repo
                .chars()
                .any(|c| c.is_control() || c.is_whitespace() || c == '%');
        if !repo_ok {
            return Err(at(format!(
                "repo {:?} must be a clone under the lab user's home, as ~/Projects/linux-phone-oco/docs",
                t.repo
            )));
        }
        let Some(program) = t.command.first() else {
            return Err(at("command names no program".into()));
        };
        // /usr/bin/env runs it: a NAME=value first word would be read as an assignment, a '-' one as its option
        if program.is_empty() || program.contains('=') || program.starts_with('-') {
            return Err(at(format!(
                "command's program {program:?} must be a name on the PATH or a path in the repository, and not NAME=value or an option"
            )));
        }
        if t.command
            .iter()
            .any(|a| a.chars().any(|c| c == '\n' || c == '\r' || c == '\0'))
        {
            return Err(at("a command word must be on one line".into()));
        }
        // systemd reads a lone `;` word as the separator of two commands, quoted or not
        if t.command.iter().any(|a| a == ";") {
            return Err(at(
                "command may not hold a `;` word: one command, a longer job is the repository's own script".into(),
            ));
        }
        match (&t.every, &t.calendar) {
            (Some(_), Some(_)) => return Err(at("`every` and `calendar` both: give one".into())),
            (None, None) => return Err(at("needs `every` or `calendar`".into())),
            (Some(e), None) => crate::follow::valid_every(&format!("[[timers]] {}", t.name), e)?,
            (None, Some(c)) => valid_calendar(&t.name, c)?,
        }
    }
    Ok(())
}

/// A calendar expression as systemd reads it (`*-*-* 04:17:00`, `hourly`, `Mon *-*-* 03:00`): only the characters one
/// can hold, and not an option; systemd itself judges the rest when the timer is loaded.
fn valid_calendar(name: &str, c: &str) -> Result<(), String> {
    let ok = !c.trim().is_empty()
        && !c.starts_with('-')
        && c.chars()
            .all(|ch| ch.is_ascii_alphanumeric() || " *:,./~+-_".contains(ch));
    if ok {
        Ok(())
    } else {
        Err(format!(
            "[[timers]] {name}: calendar {c:?} must be a systemd calendar expression, as *-*-* 04:17:00"
        ))
    }
}

/// The timer unit of a declared timer.
pub fn timer_text(t: &DeclaredTimer) -> String {
    let when = match (&t.every, &t.calendar) {
        (Some(every), _) => format!("OnBootSec=4min\nOnUnitActiveSec={every}\n"),
        (None, Some(calendar)) => format!("OnCalendar={calendar}\nPersistent=true\n"),
        (None, None) => String::new(),
    };
    format!(
        "[Unit]\nDescription=lpoco host timer {} (declared in lab.toml [[timers]])\n\n[Timer]\n{when}\n[Install]\nWantedBy=timers.target\n",
        t.name
    )
}

/// The service unit of a declared timer: the command, run from the repository, as the lab user.
pub fn service_text(t: &DeclaredTimer) -> String {
    let words: Vec<String> = t
        .command
        .iter()
        .map(|w| crate::follow::unit_quoted(w))
        .collect();
    let dir = t.repo.strip_prefix("~/").unwrap_or(&t.repo);
    format!(
        "[Unit]\nDescription=lpoco host timer {name} (declared in lab.toml [[timers]]): its command in {repo}\n\n[Service]\nType=oneshot\nEnvironment=AGENT_NAME=lpoco-host-{name}\nEnvironment=PATH={PATH}\nWorkingDirectory=%h/{dir}\nTimeoutStartSec=1h\nExecStart=/usr/bin/env {}\n",
        words.join(" "),
        name = t.name,
        repo = t.repo
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pause(timers: &[&str], why: Option<&str>) -> Pause {
        Pause {
            timers: timers.iter().map(|t| t.to_string()).collect(),
            why: why.map(String::from),
        }
    }

    #[test]
    fn a_timer_is_paused_only_when_the_pause_names_it() {
        let p = pause(&["rhizoid-bump"], Some("the pause"));
        assert_eq!(paused(None, "rhizoid-bump", false), Paused::No);
        assert_eq!(paused(Some(&p), "docs-feeds", false), Paused::No);
        assert_eq!(
            paused(Some(&p), "rhizoid-bump", false),
            Paused::LeftDisabled {
                why: Some("the pause")
            }
        );
        assert_eq!(
            paused(Some(&p), "rhizoid-bump", true).line("rhizoid-bump.timer"),
            Some("rhizoid-bump.timer: paused, but enabled: prepare disables it (the pause)".into())
        );
        assert_eq!(
            paused(Some(&pause(&["a"], None)), "a", false).line("a.timer"),
            Some("a.timer: paused, left disabled".into())
        );
        assert_eq!(Paused::No.line("a.timer"), None);
    }
}
