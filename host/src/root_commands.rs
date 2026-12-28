//! The root commands that make the declared files real: the fixed list `plan` prints and `prepare` runs.

use crate::measure::{kernel_modules_present, module_loaded};
use lpoco_host::{
    file_mode, safe_word, share, FileChange, LinkManager, MODULES_FILE, NETWORKD_DIR, NM_DIR,
    UDEV_DIR,
};

/// Whether `cmd` is, word for word, a reload or trigger `root_commands` makes: the only steps a later run may be told
/// to run from a file.
pub(crate) fn is_follow_up(cmd: &[String]) -> bool {
    let words: Vec<&str> = cmd.iter().map(String::as_str).collect();
    let link_reload = [LinkManager::NetworkManager, LinkManager::Networkd]
        .iter()
        .any(|m| m.reload() == cmd);
    link_reload
        || match words.as_slice() {
            ["udevadm", "control", "--reload"] | ["systemctl", "daemon-reload"] => true,
            ["udevadm", "trigger", "--action=change", "--subsystem-match=block", "--subsystem-match=tty"] => {
                true
            }
            ["udevadm", "trigger", "--action=change", serial] => serial
                .strip_prefix("--attr-match=serial=")
                .is_some_and(|s| safe_word("gadget serial", s).is_ok()),
            _ => false,
        }
}

/// The root commands that make `files` real, only where they differ: the fixed list the plan prints.
pub(crate) fn root_commands(
    files: &[FileChange],
    modules: &[String],
    stage: &str,
    fs_root: &str,
) -> Vec<Vec<String>> {
    let s = |v: &[&str]| v.iter().map(|x| x.to_string()).collect::<Vec<_>>();
    let mut cmds = Vec::new();
    let mut rules_changed = false;
    let mut unit_changed = false;
    let mut link_reload: Option<Vec<String>> = None;
    let mut serials = Vec::new();
    for f in files.iter().filter(|f| f.changed()) {
        let base = f.dst.rsplit('/').next().unwrap_or(&f.dst);
        cmds.push(s(&[
            "install",
            "-D",
            "-m",
            file_mode(&f.dst),
            &format!("{stage}/{base}"),
            &f.dst,
        ]));
        if f.dst == share::SHARE_UNIT_DST {
            unit_changed = true;
        }
        if f.dst.starts_with(NM_DIR) {
            link_reload = Some(LinkManager::NetworkManager.reload());
        } else if f.dst.starts_with(NETWORKD_DIR) {
            link_reload = Some(LinkManager::Networkd.reload());
        }
        if f.dst.starts_with(UDEV_DIR) {
            rules_changed = true;
            serials.extend(f.serials.clone());
        }
    }
    if rules_changed {
        cmds.push(s(&["udevadm", "control", "--reload"]));
        for sn in serials {
            cmds.push(s(&[
                "udevadm",
                "trigger",
                "--action=change",
                &format!("--attr-match=serial={sn}"),
            ]));
        }
        // the rules match the block and tty children of the USB device, which --attr-match on the device itself does not reach
        cmds.push(s(&[
            "udevadm",
            "trigger",
            "--action=change",
            "--subsystem-match=block",
            "--subsystem-match=tty",
        ]));
    }
    if unit_changed {
        cmds.push(s(&["systemctl", "daemon-reload"]));
    }
    // the name is set by udev at the next plug-in; the manager reads its new file now
    cmds.extend(link_reload);
    let modules_file_changed = files.iter().any(|f| f.dst == MODULES_FILE && f.changed());
    if kernel_modules_present(fs_root) {
        for m in modules
            .iter()
            .filter(|m| modules_file_changed || !module_loaded(fs_root, m))
        {
            cmds.push(s(&["modprobe", m]));
        }
    }
    cmds
}
