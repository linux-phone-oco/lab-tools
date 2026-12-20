//! What follow installs of the family at a release: each program from its asset after the hash matches, the members
//! only the new host names, and the watchers restarted after (they run the old `devlab` until they are).

use super::journal::Saved;
use crate::measure::{enabled_watchers, version_found};
use crate::release_install::install_tool;
use crate::state::State;
use lpoco_host::{family_plan, is_member_name, tools_for, ToolPin, ToolPlan, FAMILY};
use std::fs;
use std::process::Command as Proc;

/// Installs the family's programs at release `newest`, each from its asset after the hash matches.
pub(super) fn install_family(
    st: &State,
    newest: &str,
    previous: &std::cell::RefCell<Saved>,
) -> Result<Vec<String>, String> {
    let mut lab = st.lab.clone();
    lab.tools
        .insert("lpoco".into(), ToolPin::Version(newest.to_string()));
    let tools: Vec<ToolPlan> = tools_for(
        &lab,
        &st.home,
        &|n| version_found(&st.path, &st.home, n),
        &|_| None,
        &|_| false,
        st.release_base.as_deref(),
        &st.github,
    )
    .into_iter()
    .filter(|t| FAMILY.contains(&t.name.as_str()))
    .collect();
    let mut skipped = Vec::new();
    install_listed(st, &tools, &mut skipped)?;
    // the host just installed knows its own family: a program only it names is installed before it is judged
    let added = new_members(st, newest, previous)?;
    install_listed(st, &added, &mut skipped)?;
    if !skipped.is_empty() {
        println!(
            "lpoco {newest} runs next to {} of another version: `lpoco NAME` refuses a program that is not its own version",
            skipped.join(", ")
        );
    }
    Ok(skipped)
}

/// Installs each listed program that is off its pin; one whose release is gone is named and skipped, any other
/// failure stops.
pub(super) fn install_listed(
    st: &State,
    tools: &[ToolPlan],
    skipped: &mut Vec<String>,
) -> Result<(), String> {
    for t in tools.iter().filter(|t| !t.ok()) {
        match install_tool(st, t) {
            Ok(()) => {}
            // a member whose release is gone does not hold back the others: it is named, and stays as it is
            Err(e) if e.gone => {
                println!("{}: skipped, {}", t.name, e.why);
                skipped.push(t.name.clone());
            }
            Err(e) => return Err(e.why),
        }
    }
    Ok(())
}

/// The programs the installed `lpoco-host family` names that this running follow does not know: their plans at
/// `newest`, and what each held (or lacked) added to `previous`, so a step back puts it back. A name that is not a
/// member name is said and left out; a host that does not answer `family` (an older release) names none.
fn new_members(
    st: &State,
    newest: &str,
    previous: &std::cell::RefCell<Saved>,
) -> Result<Vec<ToolPlan>, String> {
    let host = format!("{}/.local/bin/lpoco-host", st.home);
    let out = Proc::new(&host).arg("family").output();
    let Some(out) = out.ok().filter(|o| o.status.success()) else {
        println!("lpoco-host family: not answered (a release before it, or a host that failed): no member added");
        return Ok(vec![]);
    };
    let mut plans = Vec::new();
    for name in String::from_utf8_lossy(&out.stdout).lines() {
        let name = name.trim();
        if name.is_empty()
            || FAMILY.contains(&name)
            || plans.iter().any(|p: &ToolPlan| p.name == name)
        {
            continue;
        }
        if !is_member_name(name) {
            println!("lpoco-host family: {name:?} is not a member name: not installed");
            continue;
        }
        let to = format!("{}/.local/bin/{name}", st.home);
        let held = match fs::read(&to) {
            Ok(b) => Some(b),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            Err(e) => return Err(format!("cannot keep {to} to step back to: {e}")),
        };
        // not in the on-disk journal: a follow killed right here leaves this one program behind, which the next follow reinstalls
        previous.borrow_mut().push((to, held));
        plans.push(family_plan(
            name,
            newest,
            &st.home,
            &|n| version_found(&st.path, &st.home, n),
            st.release_base.as_deref(),
        ));
    }
    Ok(plans)
}

/// Restarts each enabled watcher: it runs the old `devlab` until it is.
pub(super) fn restart_watchers(st: &State) {
    for i in enabled_watchers(st) {
        let unit = format!("devlab-watch@{i}.service");
        println!("user: systemctl --user restart {unit}");
        let _ = Proc::new("systemctl")
            .args(["--user", "restart", &unit])
            .status();
    }
}
