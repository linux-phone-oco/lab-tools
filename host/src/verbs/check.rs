//! `check`: the host read and judged against the declarations - the gadget group, the nodes opening as this user,
//! the kernel log, the tools at their pins, the share exercised as the lab user, follow's last success. Reads only,
//! but for the one record `share_checks` makes after a passing share.

use crate::follow_success::print_follow_age;
use crate::host_files::read_text;
use crate::measure::{stray_paths, tool_plans};
use crate::needs_report::{print_commands, print_foreign_rules, print_left_rules, print_targets};
use crate::root_steps;
use crate::share_check::share_checks;
use crate::state::State;
use lpoco_host::check_answer::not_failing;
use lpoco_host::watch_status::{self, WatchStatus};
use lpoco_host::{
    group_has_member, stale_lines, undeclared_gadgets, undeclared_line, Access, Device, KEPT_RULE,
};
use std::fs;
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;
use std::process::Command as Proc;

// Linux open flags: a tty without carrier must not block the check, nor become its controlling terminal
const O_NONBLOCK: i32 = 0o4000;
const O_NOCTTY: i32 = 0o400;

pub(crate) fn run(st: &State) -> Result<i32, String> {
    for r in &st.reads {
        println!("read: {r}");
    }
    let mut bad = 0;
    if let Some(g) = &st.lab.gadget_group {
        let user = st.user.as_deref().unwrap_or("");
        match group_has_member(
            &read_text(&st.fs_root, "/etc/group").unwrap_or_default(),
            &read_text(&st.fs_root, "/etc/passwd").unwrap_or_default(),
            g,
            user,
        ) {
            Some(true) => println!("gadget group {g}: ok, {user} is in it (per /etc/group)"),
            Some(false) => {
                bad += 1;
                if user.is_empty() {
                    println!(
                        "gadget group {g}: FAIL, USER is not set, so who is in it is not known"
                    );
                } else {
                    println!("gadget group {g}: FAIL, {user} is not in it");
                }
            }
            None => {
                bad += 1;
                println!("gadget group {g}: FAIL, no such group");
            }
        }
    }
    if Path::new(&format!("{}{KEPT_RULE}", st.fs_root)).exists() {
        println!("kept: {KEPT_RULE} is a wide rule, kept for now");
    }
    bad += print_commands(st, true) as i32;
    bad += print_targets(st, true) as i32;
    print_foreign_rules(st);
    for d in &st.devices {
        for g in &d.host.gadget {
            for a in &g.access {
                let nodes = nodes_with_serial(a.subsystem(), &g.serial);
                if nodes.is_empty() {
                    println!(
                        "{} {} {}: not measured, no such node present",
                        d.codename,
                        a.subsystem(),
                        g.serial
                    );
                }
                for n in nodes {
                    let mut o = fs::OpenOptions::new();
                    o.read(true)
                        .write(*a == Access::Tty)
                        .custom_flags(O_NONBLOCK | O_NOCTTY);
                    match o.open(&n) {
                        Ok(_) => println!(
                            "{} {}: ok, {n} opens as this user",
                            d.codename,
                            a.subsystem()
                        ),
                        Err(e) => {
                            bad += 1;
                            println!(
                                "{} {}: FAIL, {n} does not open as this user: {e}",
                                d.codename,
                                a.subsystem()
                            );
                        }
                    }
                }
            }
        }
        if let Some(s) = &d.fastboot_serial {
            match Proc::new("fastboot").arg("devices").output() {
                Ok(o) if String::from_utf8_lossy(&o.stdout).contains(s.as_str()) => {
                    println!("{} fastboot: ok, serial {s} listed", d.codename)
                }
                Ok(_) => println!(
                    "{} fastboot: not measured, serial {s} is not in fastboot now",
                    d.codename
                ),
                Err(_) => println!("{} fastboot: not measured, no fastboot on PATH", d.codename),
            }
        }
        print_stale_pieces(&st.home, d);
        if d.host.watch {
            let status = WatchStatus::read(&watch_status::path(&st.home, &d.codename));
            let (lines, fails) =
                watch_status::check_lines(&d.codename, status, watch_status::At::now(), &st.home);
            lines.iter().for_each(|l| println!("{l}"));
            bad += i32::from(fails);
        }
    }
    if let Some(line) = lpoco_host::ssh_tries::check_line(&st.home) {
        println!("{line}");
    }
    let declared: Vec<String> = st
        .devices
        .iter()
        .flat_map(|d| d.host.gadget.iter().map(|g| g.serial.clone()))
        .collect();
    if declared.is_empty() {
        println!("kernel log: not measured, no gadget is declared");
    } else {
        match kernel_log(&st.fs_root) {
            None => println!("kernel log: not measured, it cannot be read (journalctl -k)"),
            Some(log) => {
                let bad_ones = undeclared_gadgets(&log, &declared);
                if bad_ones.is_empty() {
                    println!("kernel log: ok, every gadget enumerated since boot and not unplugged has a declared serial");
                }
                for g in bad_ones {
                    bad += 1;
                    println!("{}", undeclared_line(&g, &declared));
                }
            }
        }
    }
    let tools = tool_plans(st);
    for p in stray_paths(st, &tools) {
        bad += 1;
        println!("stray {p}: FAIL, named like the family but no lab.toml pin holds it; `lpoco host prepare now` takes it off");
    }
    for t in tools {
        if t.unpinned() {
            println!("tool {}: not measured, its pin is not known yet", t.name);
        } else if t.ok() {
            println!("tool {}: ok, {}", t.name, t.found.unwrap_or_default());
        } else {
            bad += 1;
            println!(
                "tool {}: FAIL, pinned {} found {}",
                t.name,
                t.pinned,
                t.found_text()
            );
        }
    }
    bad += share_checks(st, true).0;
    print_open_root_steps(st);
    print_left_rules(st);
    bad += print_follow_age(st) as i32;
    for m in &st.missed {
        bad += 1;
        println!("FAIL {m}");
    }
    Ok(if bad == 0 { 0 } else { 1 })
}

/// The root commands the plan lists, said after the share check has recorded what it proved. None of them is a
/// failure here: what a missing one breaks fails by its own line, and `follow` judges root by the plan.
fn print_open_root_steps(st: &State) {
    for c in root_steps::asked(st).cmds {
        let said = format!("root: open, not done yet: {}", root_steps::as_typed(st, &c));
        println!("{}", not_failing(&said));
    }
}

/// Device nodes of `class` (block or tty) whose USB ancestor reports `serial`.
fn nodes_with_serial(class: &str, serial: &str) -> Vec<String> {
    let mut found = Vec::new();
    let Ok(rd) = fs::read_dir(Path::new("/sys/class").join(class)) else {
        return found;
    };
    for e in rd.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        if class == "tty" && !(name.starts_with("ttyACM") || name.starts_with("ttyUSB")) {
            continue;
        }
        let Ok(real) = fs::canonicalize(e.path()) else {
            continue;
        };
        if real.join("partition").exists() {
            continue;
        }
        let mut dir = real.parent();
        while let Some(d) = dir {
            if let Ok(s) = fs::read_to_string(d.join("serial")) {
                if s.trim() == serial {
                    found.push(format!("/dev/{name}"));
                }
                break;
            }
            dir = d.parent();
        }
    }
    found.sort();
    found
}

/// The kernel log since boot: `kernel.log` under the test root when there is one, else `journalctl -k -b`.
fn kernel_log(fs_root: &str) -> Option<String> {
    if !fs_root.is_empty() {
        return read_text(fs_root, "/kernel.log");
    }
    let o = Proc::new("journalctl")
        .args(["-k", "-b", "--no-pager"])
        .output()
        .ok()?;
    o.status
        .success()
        .then(|| String::from_utf8_lossy(&o.stdout).into_owned())
}

/// Names what the phone's last gathered report holds off main: a piece whose blob differs, a package off the pin,
/// with the commit the installed copy came from. The report is the phone's latest as `lpoco lab gather` kept it on
/// this machine; where it holds none, the newest of a lab that still keeps its reports in its repository. Never fails
/// the check and never touches the phone: no report is "not measured".
fn print_stale_pieces(home: &str, d: &Device) {
    let Some((per, report)) = gathered_here(home, &d.codename).or_else(|| in_the_repository(d))
    else {
        println!(
            "{} phone pieces: not measured, no report gathered here or at origin/main",
            d.codename
        );
        return;
    };
    match stale_lines(d, &report, &per) {
        Ok(lines) => lines.iter().for_each(|l| println!("{l}")),
        Err(e) => println!("{} phone pieces: not measured, {e}", d.codename),
    }
}

/// The phone's latest report as devlab keeps it (devlab/src/reports.rs), with its path: the one its latest.jsonl
/// points at - neither a name's order nor a file's time says which is latest of a phone with no clock.
fn gathered_here(home: &str, codename: &str) -> Option<(String, String)> {
    let dir = Path::new(home)
        .join(".local/state/devlab")
        .join(codename)
        .join("reports");
    let latest = dir.join(fs::read_link(dir.join("latest.jsonl")).ok()?);
    let report = String::from_utf8_lossy(&fs::read(&latest).ok()?).into_owned();
    Some((latest.display().to_string(), report))
}

/// The newest tests/results/*.jsonl at origin/main of the device's repository, with its name there.
fn in_the_repository(d: &Device) -> Option<(String, String)> {
    let dir = d.path.parent()?;
    let git = |args: &[&str]| {
        let o = Proc::new("git")
            .arg("-C")
            .arg(dir)
            .args(args)
            .output()
            .ok()?;
        o.status
            .success()
            .then(|| String::from_utf8_lossy(&o.stdout).into_owned())
    };
    let listing = git(&[
        "ls-tree",
        "-r",
        "--name-only",
        "origin/main",
        "tests/results/",
    ])?;
    // report names are YYYYMMDD-HHMMSS (devlab gather refuses any other), so the greatest name is the newest
    let newest = listing.lines().filter(|l| l.ends_with(".jsonl")).max()?;
    let report = git(&["show", &format!("origin/main:{newest}")])?;
    Some((newest.to_string(), report))
}
