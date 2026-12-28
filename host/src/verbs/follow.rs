//! `follow [now]`: a family release newer than lab.toml's pin is installed when no phone's keeper holds the lab,
//! judged by its own `check` and `plan`, and its pin landed. The release is refused, the previous programs put back
//! and nothing landed, when its check fails where the installed host's did not before, or it needs root; a fault the
//! host already had is carried past and said. A declared `[follow] window` holds the install until its
//! hours (a run that began inside it finishes after it closes). Without `now` it only says what it would do.
//! What is installed is judged too: an installed `lpoco` older than the pin (a prepare that did not run after the
//! pin moved) is reinstalled at the pin, checked the same way, and no pin is landed. Only `lpoco` is read of the
//! family; an older other family program under a current `lpoco` is not noticed.
//! When the family is current, a declared tool of another project (`[tools.rhizoid]`) whose installed copy is not at
//! its pin is installed the same way (`tools`).
//!
//! The decisions it makes are the library's (lpoco_host::follow); the steps are the modules below: what it asks
//! (`newest_release`, `gates`), what it keeps (`journal`, `kept`), what it installs (`install_family`, `tools`), how
//! it judges (`judged`) and how it lands (`landing`).

mod gates;
mod install_family;
mod journal;
mod judged;
mod kept;
mod landing;
mod newest_release;
mod tools;

use crate::follow_success::{epoch_now, keep_success};
use crate::measure::version_found;
use crate::state::State;
use gates::{lease_age, outside_window, tried_too_lately, waits_for_keeper};
use install_family::{install_family, restart_watchers};
use journal::{
    clear_journal, program_names, restore_programs, save_programs, step_back_a_killed_follow,
    write_journal,
};
use judged::{host_program, say_carried, Baseline, Judged};
use kept::{remember_failed_try, tried_file};
use landing::{land_pin, preflight_landing, stage_lab};
use lpoco_host::{check_answer::no_worse, follow, ToolPin};
use newest_release::newest_release;
use std::fs;
use tools::{follow_tools, moved_tools};

pub(crate) fn run(st: &State, now: bool) -> Result<i32, String> {
    let began = epoch_now()?;
    let Some(ToolPin::Version(pinned)) = st.lab.tools.get("lpoco") else {
        return Err("lab.toml pins no lpoco release: nothing to follow from".into());
    };
    if now {
        step_back_a_killed_follow(&st.home, pinned)?;
    }
    let released = newest_release(st)?.filter(|n| follow::is_newer(n, pinned));
    // what is installed is judged against the release the pin allows, not against the pin alone
    let installed = version_found(&st.path, &st.home, "lpoco");
    let newest = released.clone().unwrap_or_else(|| pinned.clone());
    let drifted = installed
        .as_deref()
        .is_some_and(|v| follow::is_newer(&newest, v));
    if released.is_none() && !drifted {
        let moved = moved_tools(st);
        if !moved.is_empty() {
            return follow_tools(st, now, began, moved);
        }
        let unread = installed
            .as_deref()
            .is_none_or(|v| follow::version_key(v).is_none());
        println!(
            "up to date: lpoco {pinned} is the newest family release{}",
            if unread {
                " (the installed lpoco's version is not readable: not judged)"
            } else {
                ""
            }
        );
        if now {
            keep_success(&st.home);
        }
        return Ok(0);
    }
    if !now {
        match (&released, &installed) {
            (Some(_), _) => println!("lpoco {pinned} is pinned, {newest} is released: `lpoco host follow now` installs it when no keeper holds a phone, checks it and lands the pin"),
            (None, v) => println!("lpoco {} is installed, {pinned} is pinned: `lpoco host follow now` installs {pinned} when no keeper holds a phone and checks it; the pin stays", v.as_deref().unwrap_or("?")),
        }
        return Ok(0);
    }
    if outside_window(st)? {
        return Ok(0);
    }
    if waits_for_keeper(st, &format!("release {newest}")) {
        return Ok(0);
    }
    if tried_too_lately(st, &newest, &format!("lpoco {newest}"))? {
        return Ok(0);
    }
    // everything that can be known before a program is touched
    let staged = if released.is_some() {
        let staged = stage_lab(st, pinned, &newest)?;
        preflight_landing(st)?;
        staged
    } else {
        st.lab_path.clone()
    };
    // a tool whose pin moved fails the check until follow installs it: that is not the host being broken
    let moved: Vec<String> = moved_tools(st).into_iter().map(|t| t.name).collect();
    let Some(before) = Baseline::take(&host_program(st), &st.lab_path, "a release")? else {
        return Ok(1);
    };
    // the baseline took time: a keeper may have come. From here every phone is kept by the follow until it ends
    // (a keeper that asks meanwhile is told the phone is kept), so no keeper meets programs of two versions.
    let _leases = match follow::take_leases(&st.home, &st.found, &lease_age) {
        Ok(l) => l,
        Err(follow::NotTaken::Kept { phone, who }) => {
            println!("waits: {who} keeps {phone}; release {newest} is installed in a window with no keeper");
            return Ok(0);
        }
        Err(follow::NotTaken::Unusable { phone, why }) => {
            return Err(format!(
                "the lease of {phone} could not be taken ({why}): nothing is changed"
            ));
        }
    };
    let previous = std::cell::RefCell::new(save_programs(&st.home)?);
    // a drift install lands no pin, so its journal never names the pinned release (that means "the pin landed")
    let journal_target = if released.is_some() {
        newest.clone()
    } else {
        format!("{newest}-reinstall")
    };
    write_journal(&st.home, &previous.borrow(), &journal_target)?;
    // what is replaced: the programs of the pinned release, or, on a reinstall, the older ones installed
    let was = if released.is_some() {
        pinned.clone()
    } else {
        installed.clone().unwrap_or_else(|| "unreadable".into())
    };
    println!("following: lpoco {was} -> {newest}");
    let stepped_back = |why: String| {
        restore_programs(&previous.borrow()).map_err(|e| format!("{why}; and the programs could not be put back ({e}): the journal is kept for the next run"))?;
        clear_journal(&st.home);
        remember_failed_try(&st.home, &newest, began);
        Err(format!(
            "{why}; the programs of {was} are back and the pin stays"
        ))
    };
    let skipped = match install_family(st, &newest, &previous) {
        Ok(skipped) => skipped,
        Err(why) => return stepped_back(why),
    };
    // a member follow skipped is off its pin by its own account and was not installed by this run
    let mut installed = program_names();
    installed.retain(|n| !skipped.iter().any(|s| s == n));
    let off_pin: Vec<String> = moved.iter().cloned().chain(skipped).collect();
    let after = match Judged::of(&format!("{}/.local/bin/lpoco-host", st.home), &staged) {
        Ok(a) => a,
        Err(why) => return stepped_back(why),
    };
    let carried = match no_worse(&before.failed, after.check, &installed, &off_pin) {
        Ok(carried) => carried,
        Err(why) => {
            return stepped_back(format!(
                "lpoco-host {newest} check failed, worse than before: {why}"
            ))
        }
    };
    let Some(root) = after.root else {
        return stepped_back(format!(
            "lpoco-host {newest} plan did not answer (no root-commands section, or it failed): not applied"
        ));
    };
    let new_root: Vec<&String> = root
        .iter()
        .filter(|c| !before.root.as_ref().is_some_and(|b| b.contains(c)))
        .collect();
    if !new_root.is_empty() {
        return stepped_back(format!(
            "release {newest} needs root ({}): not applied by the timer, say so to orchestration",
            new_root
                .iter()
                .map(|c| c.as_str())
                .collect::<Vec<_>>()
                .join("; ")
        ));
    }
    if released.is_some() {
        if let Err(why) = land_pin(st, pinned, &newest) {
            return stepped_back(format!("the pin was not landed ({why})"));
        }
    }
    clear_journal(&st.home);
    let _ = fs::remove_file(tried_file(&st.home));
    keep_success(&st.home);
    restart_watchers(st);
    say_carried(&format!("{was} -> {newest}"), &carried);
    if released.is_some() {
        println!("followed: lpoco {newest} is installed, checked, and its pin landed");
    } else {
        println!("followed: lpoco {newest} (the pin) is installed and checked; the pin stays");
    }
    Ok(0)
}
