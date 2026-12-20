//! The watcher units that replace lab-machine's `setup/devlab-watch.sh`: one `devlab watch` per device that asks, and the user commands that bring each up.

use crate::declaration::Device;
use crate::files::FileChange;
use std::path::Path;

/// The user unit that replaces lab-machine's `setup/devlab-watch.sh`: one `devlab watch` per device found, the instance
/// named by the folder of the device's lab repository (as `%i`).
pub const WATCH_UNIT: &str = "devlab-watch@.service";
/// The tool whose binary the watcher units run (its second name is devlab): replaced, the units are restarted.
pub const WATCH_TOOL: &str = "lpoco-lab";

/// The watchers, worked out without touching anything: the template file, and the user-level commands (no root) that
/// bring each instance up. `enabled` says whether an instance already has its wants link, `active` whether it runs
/// (an enabled one that does not is started); `binary_replaced` that this
/// run replaces the binary the units run, so each enabled one is restarted after the tools.
pub fn watch_plan(
    home: &str,
    devices: &[Device],
    read: &dyn Fn(&str) -> Option<String>,
    enabled: &dyn Fn(&str) -> bool,
    active: &dyn Fn(&str) -> Option<bool>,
    binary_replaced: bool,
) -> (FileChange, Vec<Vec<String>>, Vec<String>) {
    let dst = format!("{home}/.config/systemd/user/{WATCH_UNIT}");
    let template = FileChange {
        seen: read(&dst).into(),
        content: watch_unit_text(),
        serials: vec![],
        dst,
    };
    let s = |v: &[&str]| v.iter().map(|x| x.to_string()).collect::<Vec<_>>();
    let mut unknown = Vec::new();
    let mut cmds = Vec::new();
    let instances = watch_instances(home, devices);
    if template.changed() && !instances.is_empty() {
        cmds.push(s(&["systemctl", "--user", "daemon-reload"]));
    }
    for i in &instances {
        let unit = format!("devlab-watch@{i}.service");
        if !enabled(i) {
            cmds.push(s(&["systemctl", "--user", "enable", "--now", &unit]));
        } else if binary_replaced || template.changed() {
            cmds.push(s(&["systemctl", "--user", "restart", &unit]));
        } else {
            match active(i) {
                Some(true) => {}
                // linked but stopped (failed, or stopped by hand): enabled alone would leave it down until the next login
                Some(false) => cmds.push(s(&["systemctl", "--user", "start", &unit])),
                // the probe could not tell (no systemctl, no user bus): said, never taken for running
                None => unknown.push(i.clone()),
            }
        }
    }
    (template, cmds, unknown)
}

/// The watcher instances already enabled that no device asks for: named in the plan, never stopped by prepare - a
/// watcher someone started may be wanted, and stopping it silently would hide the change.
pub fn unasked_watchers(home: &str, devices: &[Device], enabled: &[String]) -> Vec<String> {
    let asked = watch_instances(home, devices);
    let mut v: Vec<String> = enabled
        .iter()
        .filter(|i| !asked.contains(i))
        .cloned()
        .collect();
    v.sort();
    v.dedup();
    v
}

/// The instance each device is watched by: its lab repository's folder name, for a device whose manifest lies at
/// `HOME/Projects/linux-phone-oco/NAME-lab/device.toml` (the path the unit template names). A worktree (`NAME-lab-wt`,
/// `wt-...`) or a template repository is not watched: it goes away or is no device. A device whose
/// `[host]` does not say `watch = true` is not watched either.
pub fn watch_instances(home: &str, devices: &[Device]) -> Vec<String> {
    let base = format!("{home}/Projects/linux-phone-oco");
    let mut v: Vec<String> = devices
        .iter()
        .filter(|d| d.host.watch)
        .filter_map(|d| {
            let dir = d.path.parent()?;
            if dir.parent()? != Path::new(&base) {
                return None;
            }
            let n = dir.file_name()?.to_string_lossy().into_owned();
            n.ends_with("-lab").then_some(n)
        })
        .collect();
    v.sort();
    v.dedup();
    v
}

pub fn watch_unit_text() -> String {
    "[Unit]\nDescription=devlab watch: the health of the device whose lab repository is %i\nAfter=network-online.target\n\n[Service]\nExecStart=%h/.local/bin/devlab --device %h/Projects/linux-phone-oco/%i/device.toml watch\nRestart=on-failure\nRestartSec=30\n\n[Install]\nWantedBy=default.target\n".to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::dev;

    #[test]
    fn unasked_watchers_are_the_enabled_ones_no_asking_device_maps_to() {
        let mut asks = dev("/h/Projects/linux-phone-oco/a-lab/device.toml", None);
        asks.host.watch = true;
        let silent = dev("/h/Projects/linux-phone-oco/b-lab/device.toml", None);
        let enabled: Vec<String> = ["b-lab", "a-lab", "gone-lab", "b-lab"]
            .map(String::from)
            .to_vec();
        assert_eq!(
            unasked_watchers("/h", &[asks, silent], &enabled),
            vec!["b-lab".to_string(), "gone-lab".to_string()]
        );
    }
}
