//! The root steps the host still needs: worked out once for `plan`, `check` and `prepare`, and run by `prepare` so
//! that a refused one ends nothing and nobody is waited for where nobody is. What a later run could not work out
//! again (a reload or trigger whose files are already in place) is kept until it has run or the host has booted.

use crate::host_files::{read_file, read_text, record_installed, replace_file, stage_dir};
use crate::measure::gadget_group;
use crate::root_commands::{is_follow_up, root_commands};
use crate::state::State;
use lpoco_host::{files_for, modules_of, FileChange, LinkManager};
use std::fs;
use std::io::IsTerminal;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::{Command as Proc, Stdio};

/// What the declarations still ask of root: the files, and the commands that make them real.
pub(crate) struct Asked {
    pub(crate) files: Vec<FileChange>,
    pub(crate) cmds: Vec<Vec<String>>,
}

pub(crate) fn asked(st: &State) -> Asked {
    let files = files_for(
        &st.devices,
        gadget_group(st).as_deref(),
        LinkManager::detect(&st.fs_root),
        st.user.as_deref(),
        &|p| read_file(st, p),
    );
    let modules = modules_of(&st.devices);
    let mut cmds = root_commands(&files, &modules, &stage_dir(&st.home), &st.fs_root);
    // before the modprobes: a module that will not load starves no kept reload
    let mut at = cmds
        .iter()
        .position(|c| c.first().is_some_and(|p| p == "modprobe"))
        .unwrap_or(cmds.len());
    for c in kept(st) {
        if !cmds.contains(&c) {
            cmds.insert(at, c);
            at += 1;
        }
    }
    Asked { files, cmds }
}

/// A root command as a person runs it: behind the root prefix as it is declared.
pub(crate) fn as_typed(st: &State, cmd: &[String]) -> String {
    format!("{} {}", st.root.join(" "), cmd.join(" "))
}

/// What a `prepare` got done, and each step it left open with why.
pub(crate) struct Ran {
    pub(crate) done: usize,
    pub(crate) open: Vec<(Outcome, Vec<String>)>,
}

/// How one root step went.
#[derive(PartialEq)]
pub(crate) enum Outcome {
    Done,
    Failed(String),
    NotTried,
}

pub(crate) fn run(st: &State) -> Result<Ran, String> {
    let Asked { files, cmds } = asked(st);
    let kept_before = kept(st);
    let stage = stage(st, &files)?;
    let steps: Vec<(Outcome, Vec<String>)> = attempt(st, &cmds)?.into_iter().zip(cmds).collect();
    record_what_was_installed(st, files, &steps)?;
    keep(st, &left_to_keep(&steps, &kept_before))?;
    let total = steps.len();
    let open: Vec<_> = steps
        .into_iter()
        .filter(|(how, _)| *how != Outcome::Done)
        .collect();
    // the commands a person runs read the staged files
    if open.is_empty() {
        let _ = fs::remove_dir_all(&stage);
    }
    Ok(Ran {
        done: total - open.len(),
        open,
    })
}

/// Each open step on a line, as a person runs it; the last line is their count, for a program.
pub(crate) fn say_open(st: &State, ran: &Ran) {
    for (how, cmd) in &ran.open {
        match how {
            Outcome::Failed(why) => println!("failed ({why}): {}", as_typed(st, cmd)),
            Outcome::NotTried => println!("not tried: {}", as_typed(st, cmd)),
            Outcome::Done => {}
        }
    }
    if !ran.open.is_empty() {
        println!("the host is not yet as declared: run these yourself, or `lpoco host prepare now` at a terminal");
    }
    println!("open root steps: {}", ran.open.len());
}

/// The changed files written where root installs them from: a fresh folder only this user can write.
fn stage(st: &State, files: &[FileChange]) -> Result<String, String> {
    let stage = stage_dir(&st.home);
    let _ = fs::remove_dir_all(&stage);
    fs::create_dir_all(&stage).map_err(|e| format!("cannot make {stage}: {e}"))?;
    fs::set_permissions(&stage, fs::Permissions::from_mode(0o700))
        .map_err(|e| format!("{stage}: {e}"))?;
    for f in files.iter().filter(|f| f.changed()) {
        let base = f.dst.rsplit('/').next().unwrap_or(&f.dst);
        fs::write(format!("{stage}/{base}"), &f.content)
            .map_err(|e| format!("cannot stage {base}: {e}"))?;
    }
    Ok(stage)
}

/// Runs the commands in order until one fails: those after it may stand on it, and are not tried.
fn attempt(st: &State, cmds: &[Vec<String>]) -> Result<Vec<Outcome>, String> {
    let terminal = std::io::stdin().is_terminal();
    let prefix = called(&st.root, terminal);
    let (prog, pre) = prefix.split_first().ok_or("the root prefix is empty")?;
    let mut outcomes = Vec::new();
    for c in cmds {
        if outcomes.iter().any(|o| *o != Outcome::Done) {
            outcomes.push(Outcome::NotTried);
            continue;
        }
        println!("root: {}", c.join(" "));
        let mut run = Proc::new(prog);
        run.args(pre).args(c);
        if !terminal {
            run.stdin(Stdio::null());
        }
        outcomes.push(match run.status() {
            Ok(status) if status.success() => Outcome::Done,
            Ok(status) => Outcome::Failed(status.to_string()),
            Err(e) => Outcome::Failed(format!("cannot run {prog}: {e}")),
        });
    }
    Ok(outcomes)
}

/// The root prefix as this run calls it: with no terminal, sudo is told never to ask; another prefix is run as it is.
fn called(root: &[String], terminal: bool) -> Vec<String> {
    let mut prefix = root.to_vec();
    let sudo = root
        .first()
        .is_some_and(|p| Path::new(p).file_name().is_some_and(|n| n == "sudo"));
    if sudo && !terminal {
        prefix.insert(1, "-n".into());
    }
    prefix
}

fn installs(cmd: &[String]) -> bool {
    cmd.first().is_some_and(|c| c == "install")
}

/// Only what was installed is recorded as installed.
fn record_what_was_installed(
    st: &State,
    files: Vec<FileChange>,
    steps: &[(Outcome, Vec<String>)],
) -> Result<(), String> {
    let installed: Vec<&String> = steps
        .iter()
        .filter(|(how, c)| *how == Outcome::Done && installs(c))
        .filter_map(|(_, c)| c.last())
        .collect();
    let files: Vec<FileChange> = files
        .into_iter()
        .filter(|f| installed.contains(&&f.dst))
        .collect();
    record_installed(&st.home, &files)
}

/// The open steps no later plan would work out again: a reload or trigger of files that are now in place (a
/// `modprobe` is worked out from what the kernel has loaded, an install from the file).
fn left_to_keep(steps: &[(Outcome, Vec<String>)], kept: &[Vec<String>]) -> Vec<Vec<String>> {
    let installed = steps
        .iter()
        .any(|(how, c)| *how == Outcome::Done && installs(c));
    steps
        .iter()
        .filter(|(how, c)| {
            *how != Outcome::Done && is_follow_up(c) && (installed || kept.contains(c))
        })
        .map(|(_, c)| c.clone())
        .collect()
}

/// The kept steps: the boot they were left in on the first line, then a command a line.
fn kept_path(home: &str) -> String {
    format!("{home}/.local/state/lpoco-host/owed")
}

fn boot_id(fs_root: &str) -> String {
    read_text(fs_root, "/proc/sys/kernel/random/boot_id")
        .unwrap_or_default()
        .trim()
        .to_string()
}

/// What an earlier run left to do in this boot: a boot since has reloaded and triggered everything. The file is the
/// lab user's to write and the line is run as root, so only a reload or trigger of the host's own is taken.
fn kept(st: &State) -> Vec<Vec<String>> {
    let text = fs::read_to_string(kept_path(&st.home)).unwrap_or_default();
    let mut lines = text.lines();
    if lines.next() != Some(boot_id(&st.fs_root).as_str()) {
        return Vec::new();
    }
    lines
        .map(|l| l.split(' ').map(String::from).collect::<Vec<_>>())
        .filter(|c| is_follow_up(c))
        .collect()
}

fn keep(st: &State, cmds: &[Vec<String>]) -> Result<(), String> {
    let path = kept_path(&st.home);
    let written = if cmds.is_empty() {
        match fs::remove_file(&path) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        }
    } else {
        let lines: String = cmds.iter().map(|c| c.join(" ") + "\n").collect();
        let text = format!("{}\n{lines}", boot_id(&st.fs_root));
        replace_file(&path, text.as_bytes(), 0o644)
    };
    written.map_err(|e| format!("cannot keep the root steps left in {path}: {e}"))
}

#[cfg(test)]
mod tests {
    use super::called;

    fn words(v: &str) -> Vec<String> {
        v.split(' ').map(String::from).collect()
    }

    #[test]
    fn only_a_sudo_nobody_watches_is_told_never_to_ask() {
        assert_eq!(called(&words("sudo"), false), words("sudo -n"));
        assert_eq!(
            called(&words("/usr/bin/sudo -E"), false),
            words("/usr/bin/sudo -n -E")
        );
        assert_eq!(called(&words("sudo"), true), words("sudo"));
        assert_eq!(called(&words("doas"), false), words("doas"));
    }
}
