//! Running one step: the dry run, `--from` and `--until`, the deadline, the way backs armed, and the stop on a failure.

use crate::bench;
use crate::bounds::set_deadline;
use crate::config::{config, STAGE_ASKED};
use crate::log::{label, note};
use crate::source;
use crate::state::STATE;
use crate::step::{Kind, Step};
use crate::way_back::{arm_way_backs, end_if_signalled, leave_failed};
use crate::window::{hold_before_ask, judge_window};
use std::sync::atomic::Ordering;

/// Run one step as the attended runner does: say it, run it (a dry run only says what it would do), and on a
/// failure name it, log it and end the process with exit 1.
pub fn run_step(s: Step) {
    let c = config();
    if c.stage.is_some() && !STAGE_ASKED.load(Ordering::Relaxed) {
        crate::say_err!(
            "{}: this procedure has no stages (--stage {:?} was given); nothing was run",
            c.name,
            c.stage.as_deref().unwrap_or_default()
        );
        std::process::exit(2);
    }
    let n = {
        let mut st = STATE.lock().unwrap_or_else(|e| e.into_inner());
        st.n += 1;
        st.step = label(&st.groups, &s.name);
        st.n
    };
    let (kind, name) = (s.kind.word(), s.name.clone());
    let (indent, path) = {
        let st = STATE.lock().unwrap_or_else(|e| e.into_inner());
        ("  ".repeat(st.groups.len()), label(&st.groups, &s.name))
    };
    // whether an earlier step has this very name: a --from would then start at the earlier one
    let repeated = {
        let mut st = STATE.lock().unwrap_or_else(|e| e.into_inner());
        let repeated = st.seen.contains(&s.name);
        st.seen.push(s.name.clone());
        repeated
    };
    if let Some(from) = c.from.as_deref() {
        let mut st = STATE.lock().unwrap_or_else(|e| e.into_inner());
        if !st.from_reached && s.name != from {
            st.step.clear();
            st.skipped += 1;
            drop(st);
            crate::say!("{indent}{kind} {n}: {name} - skipped (before --from)");
            note("skip", &path, "before --from");
            return;
        }
        st.from_reached = true;
    }
    // before the bounds are judged: a held window is over, and the ask's own bound counts against none
    let hold = hold_before_ask(&s, &path, n);
    if s.prompts() && c.until_first_prompt {
        let skipped = STATE.lock().unwrap_or_else(|e| e.into_inner()).skipped;
        let resume = if repeated {
            format!("no --from resumes here: an earlier step is also called {name:?}")
        } else {
            let stage = c
                .stage
                .as_deref()
                .map_or(String::new(), |p| format!(" --stage {p}"));
            format!("resume with{stage} --from {name:?}")
        };
        // the phone is left booted until the author comes: its reboot is held now, not when the run is resumed
        if let Some(hold) = hold.as_ref().filter(|_| !c.dry) {
            crate::say!("{indent}{}", hold.said());
            if let Err(why) = hold.send() {
                note("FAIL", &path, &why);
                crate::say_err!("{}: stopped at {kind} {n} {name:?}: {why}", c.name);
                leave_failed();
            }
        }
        note(
            "stop",
            &name,
            &format!("--until FIRST_PROMPT: the author is left alone; {resume}"),
        );
        crate::say!(
            "{}: stopped before the first prompt ({:?}) after {} step(s){}; {resume}",
            c.name,
            name,
            n - 1 - skipped,
            if c.dry {
                " (dry run: nothing was done)"
            } else {
                ""
            }
        );
        crate::out::drain();
        std::process::exit(0);
    }
    judge_window(&s, &path, n);
    if c.dry {
        if s.needs_source {
            let from = c.device.parent().unwrap_or(std::path::Path::new("."));
            if let Err(why) = source::judge(from, s.source.as_deref()) {
                note("FAIL", &path, &why);
                crate::say_err!("{}: stopped at {kind} {n} {name:?}: {why}", c.name);
                leave_failed();
            }
        }
        let by = s
            .doer
            .as_deref()
            .map_or(String::new(), |d| format!(" (by {d})"));
        let held = hold
            .as_ref()
            .map_or(String::new(), |h| format!("; {}", h.said()));
        crate::say!("{indent}{kind} {n}: {name} - dry run, not run{by}{held}");
        note(
            "dry",
            &path,
            &format!(
                "{kind}{}{}",
                s.id.as_deref()
                    .map(|i| format!(" (bring-up step {i})"))
                    .unwrap_or_default(),
                s.source
                    .as_deref()
                    .map(|src| format!(" [source {src}]"))
                    .unwrap_or_default()
            ),
        );
        if let Some(hold) = hold.as_ref().filter(|_| c.export) {
            // the hold is a script the phone would get: filed under the step with the checks' own, not sent
            let _ = hold.send();
        }
        if c.export && s.kind == Kind::Check {
            // the check's closure runs so the scripts it sends the phone are logged; what it answers is not read
            let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| s.execute()));
            STATE.lock().unwrap_or_else(|e| e.into_inner()).step.clear();
        }
        return;
    }
    // a person is the usual doer and not said; a bench is
    let by = s
        .doer
        .as_deref()
        .filter(|d| *d != bench::PERSON)
        .map_or(String::new(), |d| format!(" by {d}"));
    end_if_signalled(&path);
    arm_way_backs();
    crate::say!("{indent}{kind} {n}: {name}{by}");
    note("begin", &path, &format!("{kind}{by}"));
    set_deadline(s.bound);
    // a step that panics fails like one that returns an error: the way backs owed must still run
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        if let Some(hold) = &hold {
            crate::say!("{indent}  {}", hold.said());
            hold.send()?;
        }
        s.execute()
    }))
    .unwrap_or_else(|_| {
        note("PANIC", &path, "the step panicked; the way backs owed run");
        Err("the step panicked".to_string())
    });
    set_deadline(None);
    STATE.lock().unwrap_or_else(|e| e.into_inner()).step.clear();
    if let Err(why) = &result {
        note("FAIL", &path, why);
        let within = if path == name {
            String::new()
        } else {
            format!(
                " in {}",
                path.strip_suffix(&format!(" > {name}")).unwrap_or(&path)
            )
        };
        // said before a signal can end the run: the reason may be what says not to restart the phone
        crate::say_err!("{}: stopped at {kind} {n} {name:?}{within}: {why}", c.name);
    }
    end_if_signalled(&path);
    match result {
        Ok(()) => note("ok", &path, ""),
        Err(_) => leave_failed(),
    }
}
