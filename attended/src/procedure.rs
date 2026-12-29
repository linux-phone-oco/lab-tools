//! The beginning and the end of a run: the arguments read, the device's manifest found, the log opened, the summary.

use crate::config::{config, Config, CONFIG};
use crate::log::note;
use crate::state::STATE;
use crate::{call, cli, device, notify, outside, own_output, prompt, stop};
use argenv_resolve::{InputResolveExt, OnProblems};
use std::fs::OpenOptions;

/// The caller no longer takes what the run says: filed in the log under the step being run, once.
fn caller_gone(why: &str) -> bool {
    crate::log::try_note_in_step(
        "terminal",
        &format!("what the run says is not read any more (its caller: {why}): the run goes on, and this log is its record"),
    )
}

/// Begin the procedure: read the arguments (`--dry-run`, `--log FILE`, `--device FILE`, `--until FIRST_PROMPT`, `--stage NAME`, `--from STEP`, `--hands`, `--help`), load the device's manifest, open the log. Call it once,
/// first, and keep what it returns until the end of main. Exits 0 for `--help`; 1 for a wrong argument (as
/// argenv does in every lpoco program); 2 when the device's device.toml is missing, invalid or another phone's (even in a dry run; only its schema and codename are checked, devlab judges the rest), when the log cannot be written, or when `--stage` names a part the procedure has not got (a run stopped by `--until` exits 0 and leaves the log without an `end` line); 3 when a third signal (a hang-up is not counted) ended a way back that hung (the run ends at once, naming the way back left unfinished).
pub fn procedure(name: &str, device: &str) -> Run {
    crate::out::say_panics();
    refuse_renamed_flags();
    let r = cli::Contract::parse_and_lint(OnProblems::FailOnError);
    if cli::Contract::HELP.get_from(&r).unwrap_or(false) {
        let _ =
            std::io::Write::write_all(&mut crate::out::terminal_out(), cli::usage(name).as_bytes());
        std::process::exit(0);
    }
    let export = cli::Contract::EXPORT.get_from(&r).unwrap_or(false);
    // an export reaches nothing either: every guard of a dry run holds for it
    let dry = export || cli::Contract::DRY_RUN.get_from(&r).unwrap_or(false);
    if !dry {
        outside::step_outside(name);
        // after the step outside, which takes this process's place: the thread that copies would not be there
        own_output::take(caller_gone).unwrap_or_else(|e| {
            crate::say_err!("{name}: {e}");
            std::process::exit(2)
        });
    }
    let (device_file, manifest, raw) =
        device::load(cli::Contract::DEVICE.get_from(&r).as_deref(), device).unwrap_or_else(|e| {
            crate::say_err!("{name}: {e}");
            std::process::exit(2)
        });
    let path = cli::Contract::LOG
        .get_from(&r)
        .unwrap_or_else(|| format!("attended-{}.log", slug(name)));
    let log = OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
        .unwrap_or_else(|e| {
            crate::say_err!("{name}: cannot write the log {path}: {e}");
            std::process::exit(2)
        });
    let until_first_prompt = cli::Contract::UNTIL.get_from(&r).as_deref() == Some("FIRST_PROMPT");
    let stage = cli::Contract::STAGE.get_from(&r);
    let from = cli::Contract::FROM.get_from(&r);
    let hands = cli::Contract::HANDS.get_from(&r).unwrap_or(false);
    let state_home = cli::Contract::STATE_HOME
        .get_from(&r)
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| {
            std::path::PathBuf::from(std::env::var("HOME").unwrap_or_default()).join(".local/state")
        });
    let devlab = cli::Contract::DEVLAB
        .get_from(&r)
        .unwrap_or_else(|| "devlab".into());
    let bringup = cli::Contract::BRINGUP
        .get_from(&r)
        .unwrap_or_else(|| "lpoco-bringup".into());
    let sysfs_usb = cli::Contract::SYSFS_USB
        .get_from(&r)
        .unwrap_or_else(|| "/sys/bus/usb/devices".into());
    let call_limit = seconds("--call-limit", cli::Contract::CALL_LIMIT.get_from(&r))
        .unwrap_or_else(|e| {
            crate::say_err!("{name}: {e}");
            std::process::exit(2)
        });
    let tail_limit = seconds("--tail-limit", cli::Contract::TAIL_LIMIT.get_from(&r))
        .unwrap_or_else(|e| {
            crate::say_err!("{name}: {e}");
            std::process::exit(2)
        })
        .unwrap_or(call::DEFAULT_TAIL);
    let answer_limit = seconds("--answer-limit", cli::Contract::ANSWER_LIMIT.get_from(&r))
        .unwrap_or_else(|e| {
            crate::say_err!("{name}: {e}");
            std::process::exit(2)
        });
    let prompt_base = cli::Contract::PROMPT_DIR
        .get_from(&r)
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| {
            std::path::PathBuf::from(std::env::var("HOME").unwrap_or_default())
                .join(".cache/lpoco-attended")
        });
    let notify_file = cli::Contract::NOTIFY
        .get_from(&r)
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| {
            std::path::PathBuf::from(std::env::var("HOME").unwrap_or_default())
                .join(".config/lpoco-attended/notify")
        });
    if !dry {
        if let Err(e) = notify::Notify::read(&notify_file) {
            crate::say_err!(
                "{name}: the author is reached by the terminal and the answer file only: {e}"
            );
        }
    }
    let prompt_files = prompt::Files::new(prompt::dir_for(&prompt_base, device), Some(notify_file));
    // a signal ends the run through its way backs (a dry run owes none and is cut as it was)
    if !dry {
        stop::catch().unwrap_or_else(|e| {
            crate::say_err!("{name}: {e}");
            std::process::exit(2)
        });
    }
    let c = Config {
        dry,
        export,
        until_first_prompt,
        stage,
        hands,
        state_home,
        from,
        device: device_file,
        log: std::path::PathBuf::from(&path),
        manifest,
        raw,
        devlab,
        bringup,
        sysfs_usb,
        call_limit,
        tail_limit,
        prompt_files,
        answer_limit,
        name: name.to_string(),
    };
    CONFIG.set(c).ok().expect("procedure() is called once");
    STATE.lock().unwrap_or_else(|e| e.into_inner()).log = Some(log);
    note(
        "start",
        "",
        &format!("{name} on {device}{}", if dry { " (dry run)" } else { "" }),
    );
    Run(())
}

/// Ends the run when it goes out of scope at the end of main: the summary, the log's last line.
#[must_use = "bind it: let _run = procedure(..); dropped at once it ends the run"]
pub struct Run(());

impl Drop for Run {
    fn drop(&mut self) {
        let n = STATE.lock().unwrap_or_else(|e| e.into_inner()).n;
        let c = config();
        if std::thread::panicking() {
            note(
                "PANIC",
                "",
                "the procedure panicked; the run did not finish",
            );
            // between its steps the entry file's own code runs, and a panic there leaves what the steps owe
            if crate::way_back::owes() {
                crate::leave_with(101);
            }
            crate::out::drain();
            return;
        }
        let (seen, reached) = {
            let st = STATE.lock().unwrap_or_else(|e| e.into_inner());
            (st.seen.clone(), st.from_reached)
        };
        if let (Some(from), false) = (c.from.as_deref(), reached) {
            crate::say_err!(
                "{}: no step is called {from:?} (--from); the steps are: {}",
                c.name,
                seen.iter()
                    .map(|s| format!("{s:?}"))
                    .collect::<Vec<_>>()
                    .join(", ")
            );
            crate::out::drain();
            std::process::exit(2);
        }
        note(
            "end",
            "",
            if c.dry {
                "all steps walked (dry run: nothing was done)"
            } else {
                "all steps passed"
            },
        );
        crate::say!(
            "{}: all {n} steps passed{}",
            c.name,
            if c.dry {
                " (dry run: nothing was done)"
            } else {
                ""
            }
        );
        crate::out::drain();
    }
}

/// Refuse the flags that were renamed so that "part" keeps one meaning (item part-word-renames): the old word is
/// named with the new one, exit 1 as a wrong argument does everywhere in lpoco; never read as an alias.
pub fn refuse_renamed_flags() {
    if std::env::args()
        .skip(1)
        .any(|a| a == "--part" || a.starts_with("--part="))
    {
        crate::say_err!("--part is now --stage: pass the stage's name to --stage");
        std::process::exit(1);
    }
}

/// A limit in seconds, parsed at the edge: whole seconds, at least one; none when none is given (a call waits as
/// long as devlab does: its own boot wait is ten minutes and more).
fn seconds(flag: &str, given: Option<String>) -> Result<Option<std::time::Duration>, String> {
    let Some(s) = given else {
        return Ok(None);
    };
    match s.trim().parse::<u64>() {
        Ok(n) if n >= 1 => Ok(Some(std::time::Duration::from_secs(n))),
        _ => Err(format!("{flag} wants whole seconds, at least 1; got '{s}'")),
    }
}

fn slug(name: &str) -> String {
    name.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect()
}
