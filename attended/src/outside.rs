//! A real run starts outside the agents' CPU pin (backlog phone-runs-start-outside-the-agents-slice): it renews a
//! phone's lease, and must not wait behind the builds lab-machine keeps the agents' processes to (lab-machine #361:
//! the cpuset of systemd/agents.slice, and `taskset` on the app running). A held run takes itself into a scope of
//! its own in app.slice, on every CPU. It takes its own place (exec), so its process id and group, input, output,
//! environment and exit status stay, a signal reaches it as before, and whoever started it still has the run.
//! Twin of image-install/src/outside.rs (the two share no code): change both.

use std::collections::BTreeSet;
use std::os::unix::process::CommandExt;
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

/// Holds this process's id for the program that takes its place, so that one does not step out again; a child that
/// inherits it has another id.
const STEPPED: &str = "LPOCO_ATTENDED_STEPPED_OUT";

/// Called where the real run of the procedure `name` begins, before it has done anything. A run that is not held
/// goes on unsaid; a held one leaves, or says in one line why it cannot and goes on where it is.
pub(crate) fn step_outside(name: &str) {
    let read = |file| std::fs::read_to_string(file).unwrap_or_default();
    let status = read("/proc/self/status");
    let allowed = allowed_cpus(&status);
    let online = read("/sys/devices/system/cpu/online");
    let online = online.trim();
    if !held(&read("/proc/self/cgroup"), allowed, online) {
        return;
    }
    let why = if std::env::var(STEPPED) == Ok(std::process::id().to_string()) {
        "still held after stepping out".to_string()
    } else {
        leave(name, online)
    };
    crate::say_err!(
        "{name}: held to CPUs {allowed} and cannot step outside ({why}): running where it is"
    );
}

/// The CPUs a `/proc/PID/status` says the process may use, as the kernel lists them.
fn allowed_cpus(status: &str) -> &str {
    status
        .lines()
        .find_map(|l| l.strip_prefix("Cpus_allowed_list:"))
        .unwrap_or_default()
        .trim()
}

/// Whether the agents' pin holds this process: it is in agents.slice, or some CPU of the machine is not its to use.
fn held(cgroup: &str, allowed: &str, online: &str) -> bool {
    cgroup.contains("/agents.slice/") || !cpus(online).is_subset(&cpus(allowed))
}

/// The CPUs of a kernel list such as `3-5,9-11`.
fn cpus(list: &str) -> BTreeSet<u32> {
    list.split(',')
        .filter_map(|part| {
            let (first, last) = part.split_once('-').unwrap_or((part, part));
            Some(first.parse().ok()?..=last.parse().ok()?)
        })
        .flatten()
        .collect()
}

/// Take this process's place with itself, in a scope of its own in app.slice on the CPUs `online`. Returns only
/// when it could not, saying why.
fn leave(name: &str, online: &str) -> String {
    let scope = |unit: Option<String>| {
        let mut c = Command::new("systemd-run");
        // the arguments reach the program as they were written: systemd-run would expand ${VAR} in them
        c.args(["--user", "--scope", "--slice=app.slice", "--quiet"])
            .arg("--expand-environment=no")
            .args(unit)
            .args(["--", "taskset", "-c", online]);
        c
    };
    // tried first: once systemd-run has taken this process's place there is no way back to it
    match scope(None).arg("true").output() {
        Err(e) => return format!("systemd-run: {e}"),
        Ok(o) if !o.status.success() => {
            return String::from_utf8_lossy(&o.stderr).trim().replace('\n', " ")
        }
        Ok(_) => {}
    }
    let me = match std::env::current_exe() {
        Ok(me) => me,
        Err(e) => return format!("its own path: {e}"),
    };
    let pid = std::process::id();
    // a name of this moment's: the one systemd-run makes up is the process's, and a process already in a scope of
    // that name (started by `systemd-run --scope`) would be refused
    let moment = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    crate::say_err!("{name}: held to the agents' CPUs: stepping out to a scope of its own in app.slice, CPUs {online}");
    let failed = scope(Some(format!("--unit=lpoco-attended-run-{pid}-{moment}")))
        .arg(me)
        .args(std::env::args_os().skip(1))
        .env(STEPPED, pid.to_string())
        .exec();
    format!("systemd-run: {failed}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_holds_a_process_is_the_agents_slice_or_a_cpu_it_may_not_use() {
        // read on the lab host, 2026-12-24: a process of the app running (pinned by taskset), one in agents.slice
        // (its cpuset), one the same pin no longer holds; /sys/devices/system/cpu/online: 0-11
        let app = "0::/user.slice/user-1000.slice/user@1000.service/app.slice/app-com.anthropic.Claude-3704.scope\n";
        let agents = "0::/user.slice/user-1000.slice/user@1000.service/agents.slice/run-p3994946-i16593735.scope\n";
        let status = "Cpus_allowed_list:\t3-5,9-11\n";
        assert_eq!(allowed_cpus(status), "3-5,9-11");
        assert!(held(app, "3-5,9-11", "0-11"));
        assert!(held(agents, "3-5,9-11", "0-11"));
        // the slice still limits its memory when it no longer limits its CPUs
        assert!(held(agents, "0-11", "0-11"));
        assert!(!held(app, "0-11", "0-11"));
        // a kernel that lists more possible CPUs than are online holds nothing by it
        assert!(!held(app, "0-31", "0-11"));
        // no /proc to read: not held
        assert!(!held("", "", ""));
    }
}
