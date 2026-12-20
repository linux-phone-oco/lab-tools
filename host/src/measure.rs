//! What the host holds now, measured: a program on PATH and its version, the kernel's modules, the tools at their
//! pins, the stray family programs, the watchers, the gadget group. Read-only; the verbs judge and change.

use crate::host_files::read_text;
use crate::state::State;
use lpoco_host::{
    primary_group, stamp_path, stray_programs, tools_for, watch_plan, FileChange, ToolPlan,
    WATCH_TOOL,
};
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command as Proc;

pub(crate) fn on_path(path: &str, name: &str) -> Option<PathBuf> {
    path.split(':')
        .filter(|d| !d.is_empty())
        .map(|d| Path::new(d).join(name))
        .find(|p| {
            p.metadata()
                .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
        })
}

/// The version `NAME --version` reports: the last word of its first line.
pub(crate) fn version_found(path: &str, home: &str, name: &str) -> Option<String> {
    // the host's own ~/.local/bin counts even when PATH does not name it yet
    let local = format!("{home}/.local/bin");
    let prog = on_path(&format!("{local}:{path}"), name)?;
    let o = Proc::new(prog).arg("--version").output().ok()?;
    let line = String::from_utf8_lossy(&o.stdout)
        .lines()
        .next()?
        .to_string();
    line.split_whitespace().last().map(str::to_string)
}

pub(crate) fn kernel_modules_present(fs_root: &str) -> bool {
    if !fs_root.is_empty() {
        return true;
    }
    fs::read_to_string("/proc/sys/kernel/osrelease")
        .map(|r| Path::new("/lib/modules").join(r.trim()).is_dir())
        .unwrap_or(true)
}

pub(crate) fn module_loaded(fs_root: &str, m: &str) -> bool {
    if !fs_root.is_empty() {
        return false;
    }
    Path::new("/sys/module").join(m.replace('-', "_")).exists()
}

pub(crate) fn tool_plans(st: &State) -> Vec<ToolPlan> {
    tools_for(
        &st.lab,
        &st.home,
        &|n| version_found(&st.path, &st.home, n),
        &|n| {
            fs::read_to_string(stamp_path(&st.home, n))
                .ok()
                .map(|s| s.trim().to_string())
        },
        &|n| on_path(&format!("{}/.local/bin:{}", st.home, st.path), n).is_some(),
        st.release_base.as_deref(),
        &st.github,
    )
}

/// The family-named programs in ~/.local/bin that no lab.toml pin and no family member holds, as paths.
pub(crate) fn stray_paths(st: &State, tools: &[ToolPlan]) -> Vec<String> {
    let dir = format!("{}/.local/bin", st.home);
    let entries = match fs::read_dir(&dir) {
        Ok(rd) => rd,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Vec::new(),
        Err(e) => {
            println!("stray programs: not measured, cannot read {dir}: {e}");
            return Vec::new();
        }
    };
    let names: Vec<String> = entries
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| !t.is_dir()))
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    let pinned: Vec<String> = tools.iter().map(|t| t.name.clone()).collect();
    stray_programs(&names, &pinned)
        .into_iter()
        .map(|n| format!("{dir}/{n}"))
        .collect()
}

pub(crate) fn watchers(
    st: &State,
    tools: &[ToolPlan],
) -> (FileChange, Vec<Vec<String>>, Vec<String>) {
    let replaced = tools.iter().any(|t| t.name == WATCH_TOOL && !t.ok());
    let wants = format!("{}/.config/systemd/user/default.target.wants", st.home);
    watch_plan(
        &st.home,
        &st.found,
        &|p| fs::read_to_string(p).ok(),
        &|i| Path::new(&format!("{wants}/devlab-watch@{i}.service")).exists(),
        &|i| {
            Proc::new("systemctl")
                .args(["--user", "is-active", "--quiet"])
                .arg(format!("devlab-watch@{i}.service"))
                .status()
                // is-active exits 0 for a running unit and 3 for one that is not; any other answer (or no systemctl) tells nothing
                .ok()
                .and_then(|s| match s.code() {
                    Some(0) => Some(true),
                    Some(3) => Some(false),
                    _ => None,
                })
        },
        replaced,
    )
}

/// The instances with a wants link: what is enabled, whoever enabled it.
pub(crate) fn enabled_watchers(st: &State) -> Vec<String> {
    let wants = format!("{}/.config/systemd/user/default.target.wants", st.home);
    let mut v: Vec<String> = fs::read_dir(wants)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let n = e.file_name().to_string_lossy().into_owned();
            n.strip_prefix("devlab-watch@")?
                .strip_suffix(".service")
                .map(str::to_string)
        })
        .collect();
    v.sort();
    v
}

/// The group the gadget nodes get: lab.toml's gadget_group, else the lab user's primary group (so a headless host,
/// with no seat session to give uaccess, still reaches the node); None when neither is known.
pub(crate) fn gadget_group(st: &State) -> Option<String> {
    st.lab.gadget_group.clone().or_else(|| {
        primary_group(
            &read_text(&st.fs_root, "/etc/group").unwrap_or_default(),
            &read_text(&st.fs_root, "/etc/passwd").unwrap_or_default(),
            st.user.as_deref().unwrap_or(""),
        )
    })
}
