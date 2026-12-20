//! `plan` (the default verb): what the host would change and how, from the declarations - the files, the exact root
//! commands, the user units, the tools at their pins. It changes nothing on the host; `prepare` does what it says.

use crate::host_files::{read_file, stage_dir, wrong_mode};
use crate::measure::{
    enabled_watchers, gadget_group, kernel_modules_present, module_loaded, stray_paths, tool_plans,
    watchers,
};
use crate::needs_report::{print_commands, print_foreign_rules, print_targets};
use crate::root_commands::root_commands;
use crate::state::State;
use crate::timer_units::{clones_units, follow_units, releases_units, tool_timer_units};
use lpoco_host::{
    files_for, modules_of, net_links, share, unasked_watchers, LinkManager, KEPT_RULE,
};
use std::path::Path;

pub(crate) fn run(st: &State) {
    let files = files_for(
        &st.devices,
        gadget_group(st).as_deref(),
        LinkManager::detect(&st.fs_root),
        st.user.as_deref(),
        &|p| read_file(st, p),
    );
    let modules = modules_of(&st.devices);
    let stage = stage_dir(&st.home);
    println!(
        "lpoco host plan (nothing on the host is changed; each declaration's clone is fetched)"
    );
    for r in &st.reads {
        println!("read: {r}");
    }
    for m in &st.missed {
        println!("not prepared: {m}");
    }
    println!(
        "\ndevices: {}",
        if st.devices.is_empty() {
            "none declare a [host] table".into()
        } else {
            st.devices
                .iter()
                .map(|d| d.codename.clone())
                .collect::<Vec<_>>()
                .join(", ")
        }
    );
    for f in &files {
        println!("\n{} ({})", f.dst, f.state());
        for l in f.diff() {
            println!("    {l}");
        }
    }
    if modules.iter().any(|m| !module_loaded(&st.fs_root, m))
        && !kernel_modules_present(&st.fs_root)
    {
        println!("\nreboot: the running kernel has no modules (/lib/modules for it is gone), so {} cannot be loaded until the host boots its installed kernel", modules.join(", "));
    }
    let cmds = root_commands(&files, &modules, &stage, &st.fs_root);
    println!(
        "\nwhat root is for (RootNeed; no standing grant, prepare asks sudo for your password):"
    );
    for n in share::RootNeed::ALL {
        println!("    {:<32} {}", n.name(), n.when());
    }
    println!("\nroot commands, through `{}`:", st.root.join(" "));
    if cmds.is_empty() {
        println!("    none");
    }
    for c in &cmds {
        println!("    {}", c.join(" "));
    }
    if !net_links(&st.devices).is_empty() && LinkManager::detect(&st.fs_root).is_none() {
        println!("\nlink config: no NetworkManager or systemd-networkd runs on this host, so the address of {} is not written; start one and plan again", net_links(&st.devices).iter().map(|(n, _)| n.as_str()).collect::<Vec<_>>().join(", "));
    }
    if Path::new(&format!("{}{KEPT_RULE}", st.fs_root)).exists() {
        println!("\nkept: {KEPT_RULE} is a wide rule; it is kept for now and prepare never removes or edits it");
    }
    let _ = print_commands(st, false);
    let _ = print_targets(st, false);
    print_foreign_rules(st);
    if gadget_group(st).is_none() {
        println!("\ngadget group: none declared and the lab user's primary group is not known (USER unset, or not in /etc/passwd): the nodes get uaccess only");
    }
    let tools = tool_plans(st);
    let (unit, ucmds, unknown) = watchers(st, &tools);
    println!("\nwatchers (user units, no root; replaces lab-machine setup/devlab-watch.sh):");
    println!("    {} ({})", unit.dst, unit.state());
    let unasked = unasked_watchers(&st.home, &st.found, &enabled_watchers(st));
    if ucmds.is_empty() && unasked.is_empty() && unknown.is_empty() {
        println!("    nothing to do");
    }
    for i in &unasked {
        println!("    devlab-watch@{i}.service is enabled but no device that asks to be watched ([host] watch = true) maps to it; it is left as it is - prepare never stops it");
    }
    for i in &unknown {
        println!("    devlab-watch@{i}.service: not measured, `systemctl --user is-active` could not tell (no systemctl or no user bus): not started, not taken for running");
    }
    for c in &ucmds {
        println!("    {}", c.join(" "));
    }
    if let Some((files, cmds)) = follow_units(st) {
        println!("\nfollow (user timer, no root; `lpoco host follow now` installs a newer release when no keeper holds a phone):");
        for f in &files {
            println!("    {} ({})", f.dst, f.state());
            for l in f.diff() {
                println!("        {l}");
            }
        }
        for c in &cmds {
            println!("    {}", c.join(" "));
        }
    }
    if let Some((files, cmds)) = clones_units(st) {
        println!("\nclones (user timer, no root; `lpoco host clones now` fast-forwards each clean main checkout under the declared folders and names the others):");
        for f in &files {
            println!("    {} ({})", f.dst, f.state());
            for l in f.diff() {
                println!("        {l}");
            }
        }
        for c in &cmds {
            println!("    {}", c.join(" "));
        }
    }
    if let Some((files, cmds)) = releases_units(st) {
        println!("\nreleases (user timer, no root; `lpoco host releases now` lands the release PR waiting in each declared repository with land --release):");
        for f in &files {
            println!("    {} ({})", f.dst, f.state());
            for l in f.diff() {
                println!("        {l}");
            }
        }
        for c in &cmds {
            println!("    {}", c.join(" "));
        }
    }
    match tool_timer_units(st) {
        Ok(all) => {
            for t in &all {
                println!("\ntool timers (user units from the pinned tag, no root; prepare writes them; one that differs is hand-changed or from an older tag):");
                for (f, mode) in &t.files {
                    let state = match f.state() {
                        "changes" => "differs: hand-changed or from an older tag",
                        _ if wrong_mode(&f.dst, *mode) => "mode differs",
                        s => s,
                    };
                    println!("    {} ({state})", f.dst);
                    // the private file holds values: its lines are never printed
                    if *mode != 0o600 {
                        for l in f.diff() {
                            println!("        {l}");
                        }
                    }
                }
                for c in &t.cmds {
                    println!("    {}", c.join(" "));
                }
            }
        }
        Err(e) => println!("\ntool timers: not measured, {e}"),
    }
    let strays = stray_paths(st, &tools);
    println!("\ntools:");
    for t in tools {
        let found = t.found_text();
        if t.unpinned() {
            println!(
                "    {:<14} pin not known yet, found {found}: nothing installed",
                t.name
            );
            continue;
        }
        if t.ok() {
            println!(
                "    {:<14} pinned {:<8} found {found}: nothing to do",
                t.name, t.pinned
            );
        } else {
            println!("    {:<14} pinned {:<8} found {found}", t.name, t.pinned);
            for s in &t.steps {
                println!("        {}", s.show());
            }
            if let Some(by) = &t.installed_by {
                println!("        off the pin: an older {} is first on PATH; {by} installs this name too, so reinstall {by} into ~/.local and remove any copy that shadows it", t.name);
            }
        }
    }
    if !strays.is_empty() {
        println!("\nstray programs (named like the family, held by no lab.toml pin; prepare now takes them off):");
        for p in &strays {
            println!("    rm {p}");
        }
    }
}
