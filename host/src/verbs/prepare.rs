//! `prepare now`: the host changed to what `plan` says, only where it differs - the root commands through the root
//! prefix, the tools at their pins, the stray family programs taken off, the user units written and enabled. As
//! kubeadm runs its checks, the verb that installed the share also exercises it.

use crate::host_files::{read_file, record_installed, replace_file, stage_dir, wrong_mode};
use crate::measure::{gadget_group, stray_paths, tool_plans, watchers};
use crate::release_install::install_tools;
use crate::root_commands::root_commands;
use crate::share_check::share_checks;
use crate::state::State;
use crate::timer_units::{clones_units, follow_units, releases_units, tool_timer_units};
use lpoco_host::{files_for, modules_of, LinkManager};
use std::fs;
use std::os::unix::fs::PermissionsExt;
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
    let files = files_for(
        &st.devices,
        gadget_group(st).as_deref(),
        LinkManager::detect(&st.fs_root),
        st.user.as_deref(),
        &|p| read_file(st, p),
    );
    let modules = modules_of(&st.devices);
    let stage = stage_dir(&st.home);
    // root installs from here: a fresh folder only this user can write
    let _ = fs::remove_dir_all(&stage);
    fs::create_dir_all(&stage).map_err(|e| format!("cannot make {stage}: {e}"))?;
    fs::set_permissions(&stage, fs::Permissions::from_mode(0o700))
        .map_err(|e| format!("{stage}: {e}"))?;
    for f in files.iter().filter(|f| f.changed()) {
        let base = f.dst.rsplit('/').next().unwrap_or(&f.dst);
        fs::write(format!("{stage}/{base}"), &f.content)
            .map_err(|e| format!("cannot stage {base}: {e}"))?;
    }
    let cmds = root_commands(&files, &modules, &stage, &st.fs_root);
    for c in &cmds {
        println!("root: {}", c.join(" "));
        run_root(st, c)?;
    }
    record_installed(&st.home, &files)?;
    let _ = fs::remove_dir_all(&stage);
    // worked out before the tools change: a replaced binary restarts the watchers that run it
    let tools = tool_plans(st);
    let (unit, mut ucmds, unknown) = watchers(st, &tools);
    for i in &unknown {
        println!("devlab-watch@{i}.service: not measured, `systemctl --user is-active` could not tell: left as it is");
    }
    let strays = stray_paths(st, &tools);
    install_tools(st, tools)?;
    for p in &strays {
        println!("remove: {p}");
        fs::remove_file(p).map_err(|e| format!("cannot remove {p}: {e}"))?;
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
    for t in &tool_timers {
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
    println!("prepared: {} root command(s)", cmds.len());
    // as kubeadm runs its checks, the verb that installed the share also exercises it
    let (share_bad, _) = share_checks(st);
    Ok(if st.missed.is_empty() && share_bad == 0 {
        0
    } else {
        1
    })
}

fn run_root(st: &State, cmd: &[String]) -> Result<(), String> {
    let (prog, pre) = st.root.split_first().ok_or("the root prefix is empty")?;
    let status = Proc::new(prog)
        .args(pre)
        .args(cmd)
        .status()
        .map_err(|e| format!("cannot run {prog}: {e}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("root command failed ({status}): {}", cmd.join(" ")))
    }
}
