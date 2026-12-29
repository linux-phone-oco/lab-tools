//! What the declarations need of the host and the host does not install, named read-only for `plan` and `check`: each
//! declared command on PATH, each cross target's standard library, the rule files that are not ours.

use crate::measure::on_path;
use crate::state::State;
use crate::system_package::as_typed;
use lpoco_host::check_answer::not_failing;
use lpoco_host::{commands_of, foreign_rules, left_rules, targets_of, UDEV_DIR};
use std::ffi::OsString;
use std::fs;
use std::os::unix::ffi::OsStringExt;
use std::path::{Path, PathBuf};
use std::process::Command as Proc;

/// Name the rule files that are not ours and could cross ours; read-only, whatever the verb. Only /etc/udev/rules.d is scanned (the admin's place; the vendors' own are not ours to judge).
pub(crate) fn print_foreign_rules(st: &State) {
    let dir = format!("{}{UDEV_DIR}", st.fs_root);
    let mut files: Vec<(String, String)> = Vec::new();
    if let Ok(rd) = std::fs::read_dir(&dir) {
        for e in rd.flatten() {
            if let (Some(n), Ok(t)) = (e.file_name().to_str(), std::fs::read_to_string(e.path())) {
                files.push((n.to_string(), t));
            }
        }
    }
    let serials: Vec<String> = st
        .devices
        .iter()
        .flat_map(|d| d.host.gadget.iter().map(|g| g.serial.clone()))
        .collect();
    if let Ok(rd) = std::fs::read_dir(&dir) {
        for e in rd.flatten() {
            if e.path().is_file() && std::fs::read_to_string(e.path()).is_err() {
                println!("foreign: {UDEV_DIR}/{} could not be read, so it is not known whether it crosses ours", e.file_name().to_string_lossy());
            }
        }
    }
    for (name, why) in foreign_rules(&files, &serials) {
        println!("foreign: {UDEV_DIR}/{name} is not ours and {why}; named only, prepare never edits or removes it");
    }
}

/// Name this tool's rule files no device asks for any more, with the command that removes one; read-only.
pub(crate) fn print_left_rules(st: &State) {
    let names: Vec<String> = fs::read_dir(format!("{}{UDEV_DIR}", st.fs_root))
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| e.file_name().into_string().ok())
        .collect();
    for name in left_rules(&names, &st.found) {
        let path = format!("{UDEV_DIR}/{name}");
        let rm = ["rm".to_string(), path.clone()];
        let said = format!(
            "left over: {path}: no device asks for it; named only: {}",
            as_typed(st, &rm)
        );
        println!("{}", not_failing(&said));
    }
}

/// Each declared host command, once: found on PATH (where) or missing, with every device that wants it. Read-only; returns how many are missing (only `check` counts them as failures). A command in ~/.local/bin counts only when PATH names it.
pub(crate) fn print_commands(st: &State, judge: bool) -> usize {
    let mut missing = 0;
    for (c, wanted) in commands_of(&st.devices) {
        let by = wanted.join(", ");
        match on_path(&st.path, &c) {
            Some(p) => println!("command {c}: ok, {} (wanted by {by})", p.display()),
            None => {
                missing += 1;
                let word = if judge { "FAIL, missing" } else { "missing" };
                println!("command {c}: {word} from PATH (wanted by {by}); named only, the tool installs nothing for it");
            }
        }
    }
    missing
}

/// Each declared cross target, once, with every device that wants it. Read-only; returns how many are missing.
pub(crate) fn print_targets(st: &State, judge: bool) -> usize {
    let mut missing = 0;
    for (t, wanted) in targets_of(&st.devices) {
        let by = wanted.join(", ");
        match target_found(st, &t) {
            Some(p) => println!("target {t}: ok, {} (wanted by {by})", p.display()),
            None => {
                missing += 1;
                let word = if judge { "FAIL, missing" } else { "missing" };
                println!("target {t}: {word} a standard library (wanted by {by}); named only, the tool installs nothing for it");
            }
        }
    }
    missing
}

/// Does the host have a standard library for `target`: the PATH rustc's own, or the lab's separate toolchain in
/// ~/.local/share/devlab-cross (what health/build.sh falls back to)? Returns where it is.
fn target_found(st: &State, target: &str) -> Option<PathBuf> {
    if target == "." {
        return None;
    }
    if let Some(rustc) = on_path(&st.path, "rustc") {
        // from a neutral directory and with no auto-install: asking must never fetch a toolchain
        if let Ok(o) = Proc::new(rustc)
            .args(["--print", "target-libdir", "--target", target])
            .current_dir("/")
            .env("RUSTUP_AUTO_INSTALL", "0")
            .output()
        {
            // a path, carried as the bytes it is
            let dir = PathBuf::from(OsString::from_vec(o.stdout.trim_ascii().to_vec()));
            if o.status.success() && has_std(&dir) {
                return Some(dir);
            }
        }
    }
    let tc = format!("{}/.local/share/devlab-cross/rustup/toolchains", st.home);
    fs::read_dir(tc).ok()?.flatten().find_map(|e| {
        let d = e.path().join("lib/rustlib").join(target).join("lib");
        has_std(&d).then_some(d)
    })
}

/// A libdir that holds a standard library: a `libstd-*` file (a bare or leftover directory is not one).
fn has_std(dir: &Path) -> bool {
    fs::read_dir(dir).is_ok_and(|rd| {
        rd.flatten()
            .any(|e| e.file_name().to_string_lossy().starts_with("libstd-"))
    })
}
