//! `prepare now`: the host changed to what `plan` says, only where it differs - first the user's own work (the tools
//! at their pins, the stray family programs taken off, the user units written and enabled), then the root commands
//! through the root prefix, so that nothing of the user's waits on root. As kubeadm runs its checks, the verb that
//! installed the share also exercises it.

use crate::host_files::{replace_file, wrong_mode};
use crate::measure::{stray_paths, tool_plans, watchers};
use crate::needs_report::print_left_rules;
use crate::release_install::install_tools;
use crate::root_steps;
use crate::share_check::share_checks;
use crate::state::State;
use crate::timer_units::{
    clones_units, follow_units, releases_units, tool_timer_units, ToolTimers,
};
use std::fs;
use std::path::Path;
use std::process::Command as Proc;

pub(crate) fn run(st: &State, now: bool) -> Result<i32, String> {
    if !now {
        return Err("prepare changes the host: say `lpoco host prepare now` (plain `lpoco host` shows the plan)".into());
    }
    prepare(st)
}

fn prepare(st: &State) -> Result<i32, String> {
    for r in &st.reads {
        println!("read: {r}");
    }
    // fetched before anything changes: a tag without its unit stops the run with nothing written
    let tool_timers = tool_timer_units(st)?;
    // none of it needs root, so no password and no refused root step stands in its way
    let user = user_work(st, &tool_timers);
    let root = root_steps::run(st).map_err(|e| match &user {
        Ok(()) => e,
        Err(u) => format!("{u}; and then {e}"),
    })?;
    println!("root: {} command(s) done", root.done);
    // as kubeadm runs its checks, the verb that installed the share also exercises it; with a step still open a
    // passing share does not show that the declared files are in place
    let (share_bad, _) = share_checks(st, root.open.is_empty());
    print_left_rules(st);
    root_steps::say_open(st, &root);
    user?;
    Ok(
        if st.missed.is_empty() && share_bad == 0 && root.open.is_empty() {
            0
        } else {
            1
        },
    )
}

/// The tools at their pins, the strays off, the user units written and the user commands that bring them up.
fn user_work(st: &State, tool_timers: &[ToolTimers]) -> Result<(), String> {
    // worked out before the tools change: a replaced binary restarts the watchers that run it
    let tools = tool_plans(st);
    let (unit, mut ucmds, unknown) = watchers(st, &tools);
    for i in &unknown {
        println!("devlab-watch@{i}.service: not measured, `systemctl --user is-active` could not tell: left as it is");
    }
    let strays = stray_paths(st, &tools);
    // a tool that fails holds back no unit; it is said at the end, and nothing is taken off for one not replaced
    let installed = install_tools(st, tools);
    if installed.is_ok() {
        for p in &strays {
            println!("remove: {p}");
            fs::remove_file(p).map_err(|e| format!("cannot remove {p}: {e}"))?;
        }
    }
    if unit.changed() {
        if let Some(d) = Path::new(&unit.dst).parent() {
            fs::create_dir_all(d).map_err(|e| format!("cannot make {}: {e}", d.display()))?;
        }
        replace_file(&unit.dst, unit.content.as_bytes(), 0o644)
            .map_err(|e| format!("cannot write {}: {e}", unit.dst))?;
    }
    for (files, cmds) in [follow_units(st), clones_units(st), releases_units(st)]
        .into_iter()
        .flatten()
    {
        for f in files.iter().filter(|f| f.changed()) {
            if let Some(d) = Path::new(&f.dst).parent() {
                fs::create_dir_all(d).map_err(|e| format!("cannot make {}: {e}", d.display()))?;
            }
            replace_file(&f.dst, f.content.as_bytes(), 0o644)
                .map_err(|e| format!("cannot write {}: {e}", f.dst))?;
        }
        ucmds.extend(cmds);
    }
    for t in tool_timers {
        for (f, mode) in t
            .files
            .iter()
            .filter(|(f, m)| f.changed() || wrong_mode(&f.dst, *m))
        {
            if let Some(d) = Path::new(&f.dst).parent() {
                fs::create_dir_all(d).map_err(|e| format!("cannot make {}: {e}", d.display()))?;
            }
            replace_file(&f.dst, f.content.as_bytes(), *mode)
                .map_err(|e| format!("cannot write {}: {e}", f.dst))?;
        }
        ucmds.extend(t.cmds.clone());
    }
    for c in &ucmds {
        println!("user: {}", c.join(" "));
        let status = Proc::new(&c[0])
            .args(&c[1..])
            .status()
            .map_err(|e| format!("cannot run {}: {e}", c[0]))?;
        if !status.success() {
            return Err(format!("{} failed ({status})", c.join(" ")));
        }
    }
    installed
}
