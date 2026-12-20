//! The user timers the host writes from lab.toml: one for each of its own jobs (`follow`, `clones`, `releases`;
//! their text is timer.rs) and the units a pinned tool ships (`[tools.NAME] timers`, fetched from its tag). Each is
//! files to write and the user commands (no root) that make them known; `plan` shows them, `prepare` writes them.

use crate::github::fetch;
use crate::state::{default_lab, State};
use lpoco_host::{clones, expand_home, follow, releases, timer, FileChange, Seen, ToolPin};
use std::fs;
use std::path::{Path, PathBuf};

/// The user units that run `follow`, when lab.toml declares `[follow]`: the timer, the service it starts, and the
/// user commands (no root) that make them known and start the timer.
pub(crate) fn follow_units(st: &State) -> Option<(Vec<FileChange>, Vec<Vec<String>>)> {
    let every = &st.lab.follow.as_ref()?.every;
    Some(timer_units(st, &follow::UNIT, every))
}

/// The user units that run `clones`, when lab.toml declares `[clones]`.
pub(crate) fn clones_units(st: &State) -> Option<(Vec<FileChange>, Vec<Vec<String>>)> {
    let every = &st.lab.clones.as_ref()?.every;
    Some(timer_units(st, &clones::UNIT, every))
}

/// The user units that run `releases`, when lab.toml declares `[releases]`.
pub(crate) fn releases_units(st: &State) -> Option<(Vec<FileChange>, Vec<Vec<String>>)> {
    let every = &st.lab.releases.as_ref()?.every;
    Some(timer_units(st, &releases::UNIT, every))
}

/// A user timer and the service it starts, as files to write and the user commands (no root) that make them known.
fn timer_units(st: &State, spec: &timer::Unit, every: &str) -> (Vec<FileChange>, Vec<Vec<String>>) {
    let (timer, service) = (spec.timer_name(), spec.service_name());
    let dir = format!("{}/.config/systemd/user", st.home);
    let unit = |name: &str, content: String| {
        let dst = format!("{dir}/{name}");
        FileChange {
            seen: fs::read_to_string(&dst).ok().into(),
            content,
            serials: vec![],
            dst,
        }
    };
    let files = vec![
        unit(&timer, spec.timer_text(every)),
        unit(&service, spec.service_text(service_lab(st))),
    ];
    let s = |v: &[&str]| v.iter().map(|x| x.to_string()).collect::<Vec<_>>();
    let mut cmds = Vec::new();
    if files.iter().any(FileChange::changed) {
        cmds.push(s(&["systemctl", "--user", "daemon-reload"]));
    }
    let wanted = format!("{dir}/timers.target.wants/{timer}");
    if files.iter().any(FileChange::changed) || !Path::new(&wanted).exists() {
        cmds.push(s(&["systemctl", "--user", "enable", "--now", &timer]));
    }
    (files, cmds)
}

/// The lab a user service is told to read: none when it is the default one.
fn service_lab(st: &State) -> Option<&str> {
    (st.lab_path != default_lab(&st.home)).then_some(st.lab_path.as_str())
}

/// One declared tool timer's files: each with the mode it is written in, and the user commands (no root) that make them known.
pub(crate) struct ToolTimers {
    pub(crate) files: Vec<(FileChange, u32)>,
    pub(crate) cmds: Vec<Vec<String>>,
}

/// The user units and env files the `[tools.NAME] timers` declare: each unit is the pinned tag's own text
/// (`packaging/systemd/NAME.service|.timer`, fetched), the env file is written from `env` and private (mode 600).
/// Err names the unit the tag does not hold or a fetch that failed: nothing is written then.
pub(crate) fn tool_timer_units(st: &State) -> Result<Vec<ToolTimers>, String> {
    let mut out = Vec::new();
    for pin in st.lab.tools.values() {
        let ToolPin::Release {
            repository,
            tag,
            timers,
            env_file,
            env,
            ..
        } = pin
        else {
            continue;
        };
        if timers.is_empty() {
            continue;
        }
        let dir = format!("{}/.config/systemd/user", st.home);
        let base = format!(
            "{}/{repository}/raw/{tag}/packaging/systemd",
            st.github.trim_end_matches('/')
        );
        let mut files = Vec::new();
        let mut cmds = Vec::new();
        let scratch = PathBuf::from(format!("{}/.cache/lpoco-host", st.home));
        fs::create_dir_all(&scratch)
            .map_err(|e| format!("cannot make {}: {e}", scratch.display()))?;
        for timer in timers {
            for kind in ["service", "timer"] {
                let url = format!("{base}/{timer}.{kind}");
                let to = scratch.join(format!("unit-{timer}.{kind}-{}", std::process::id()));
                if !fetch(&url, &to)? {
                    return Err(format!(
                        "{repository} {tag} holds no packaging/systemd/{timer}.{kind} ({url}): nothing written"
                    ));
                }
                let content = fs::read_to_string(&to)
                    .map_err(|e| format!("cannot read the fetched {url}: {e}"))?;
                let _ = fs::remove_file(&to);
                let dst = format!("{dir}/{timer}.{kind}");
                files.push((
                    FileChange {
                        seen: fs::read_to_string(&dst).ok().into(),
                        content,
                        serials: vec![],
                        dst,
                    },
                    0o644,
                ));
            }
        }
        if let Some(f) = env_file {
            let dst = format!("{}/{f}", st.home);
            let content: String = env
                .iter()
                .map(|(k, v)| format!("{k}={}\n", expand_home(v, &st.home)))
                .collect();
            files.push((
                FileChange {
                    seen: fs::read_to_string(&dst).ok().into(),
                    content,
                    serials: vec![],
                    dst,
                },
                0o600,
            ));
        }
        let s = |v: &[&str]| v.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        if files.iter().any(|(f, _)| f.changed()) {
            cmds.push(s(&["systemctl", "--user", "daemon-reload"]));
        }
        for timer in timers {
            let wanted = format!("{dir}/timers.target.wants/{timer}.timer");
            if files.iter().any(|(f, _)| f.changed()) || !Path::new(&wanted).exists() {
                cmds.push(s(&[
                    "systemctl",
                    "--user",
                    "enable",
                    "--now",
                    &format!("{timer}.timer"),
                ]));
                // a timer already running keeps its old schedule until it is restarted
                let timer_file = format!("{dir}/{timer}.timer");
                if files.iter().any(|(f, _)| {
                    f.dst == timer_file && f.changed() && !matches!(f.seen, Seen::Absent)
                }) {
                    cmds.push(s(&[
                        "systemctl",
                        "--user",
                        "restart",
                        &format!("{timer}.timer"),
                    ]));
                }
            }
        }
        out.push(ToolTimers { files, cmds });
    }
    Ok(out)
}
