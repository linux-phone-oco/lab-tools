//! The one root step the author runs: the packages installed, what earlier versions left in /etc taken out, and the
//! readers of those folders told to look again. `lpoco host` runs none of it: it is said, never done.

use crate::links::{LinkManager, OLD_NETWORKD_DIR, OLD_NM_DIR};
use crate::udev::UDEV_DIR;
use std::path::Path;

/// The admin's unit folder, where the versions before the package put the share unit.
const OLD_UNIT_DIR: &str = "/etc/systemd/system";

/// Something a version before the package left in /etc (or /usr/local).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Loose {
    pub path: String,
    pub presence: Presence,
}

/// What the lab user can tell of a loose file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Presence {
    There,
    /// root's folder hides it, and our record says we wrote it
    Unseen,
}

/// The commands of the step, in the order they run, each without the root prefix: the packages first (`install`, in
/// their order), so that an install that fails or is declined takes nothing away. A file nobody can see is taken out
/// only along with something else there is to do: alone it would be asked for again at every run.
pub fn root_commands(
    install: Vec<Vec<String>>,
    loose: &[Loose],
    modprobe: &[String],
) -> Vec<Vec<String>> {
    let something = !install.is_empty() || loose.iter().any(|l| l.presence == Presence::There);
    let gone = loose
        .iter()
        .filter(|l| something || l.presence == Presence::There)
        .map(|l| l.path.as_str())
        .collect();
    let mut cmds = cleared(install, gone);
    cmds.extend(modprobe.iter().map(|m| words(&["modprobe", m])));
    cmds
}

/// What takes back all the lab put on the host: the values package removed (`remove`, where one is installed), then
/// every loose file from before the packages, the ones nobody can see among them.
pub fn take_back(remove: Option<Vec<String>>, loose: &[Loose]) -> Vec<Vec<String>> {
    cleared(
        remove.into_iter().collect(),
        loose.iter().map(|l| l.path.as_str()).collect(),
    )
}

fn words(v: &[&str]) -> Vec<String> {
    v.iter().map(|x| x.to_string()).collect()
}

/// The packages' own commands, the loose files out in one `rm`, and each reader of their folders told to look again.
fn cleared(packages: Vec<Vec<String>>, gone: Vec<&str>) -> Vec<Vec<String>> {
    let mut cmds = packages;
    if !gone.is_empty() {
        let mut rm = words(&["rm", "-f", "--"]);
        rm.extend(gone.iter().map(|p| p.to_string()));
        cmds.push(rm);
    }

    // each reader is told once, and only when a file of its own went
    let went = |dir: &str| gone.iter().any(|p| Path::new(p).starts_with(dir));
    if went(UDEV_DIR) {
        cmds.push(words(&["udevadm", "control", "--reload"]));
    }
    if went(OLD_UNIT_DIR) {
        cmds.push(words(&["systemctl", "daemon-reload"]));
    }
    if went(OLD_NM_DIR) {
        cmds.push(LinkManager::NetworkManager.reload());
    }
    if went(OLD_NETWORKD_DIR) {
        cmds.push(LinkManager::Networkd.reload());
    }
    cmds
}

/// The commands as one line to paste: each behind the root prefix, a failing one ending the line.
pub fn one_line(prefix: &[String], commands: &[Vec<String>]) -> Option<String> {
    let line: Vec<String> = commands
        .iter()
        .map(|c| {
            prefix
                .iter()
                .chain(c)
                .map(|w| shell_word(w))
                .collect::<Vec<_>>()
                .join(" ")
        })
        .collect();
    (!line.is_empty()).then(|| line.join(" && "))
}

/// A word as a POSIX shell takes it whole.
fn shell_word(word: &str) -> String {
    let plain = !word.is_empty()
        && word
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "_./=@:,+-".contains(c));
    if plain {
        word.to_string()
    } else {
        format!("'{}'", word.replace('\'', "'\\''"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(v: &str) -> Vec<String> {
        v.split(' ').map(String::from).collect()
    }

    fn install(file: &str) -> Vec<Vec<String>> {
        vec![words(&format!("pacman -U {file}"))]
    }

    fn loose(path: &str, presence: Presence) -> Loose {
        Loose {
            path: path.into(),
            presence,
        }
    }

    #[test]
    fn nothing_to_do_is_no_step() {
        assert!(root_commands(Vec::new(), &[], &[]).is_empty());
        assert_eq!(one_line(&words("sudo"), &[]), None);
    }

    #[test]
    fn a_new_package_alone_is_one_pacman_line() {
        let cmds = root_commands(install("/home/lab/p.pkg.tar.gz"), &[], &[]);
        assert_eq!(cmds, vec![words("pacman -U /home/lab/p.pkg.tar.gz")]);
        assert_eq!(
            one_line(&words("sudo"), &cmds).as_deref(),
            Some("sudo pacman -U /home/lab/p.pkg.tar.gz")
        );
    }

    #[test]
    fn what_was_left_loose_goes_after_the_install_and_its_readers_are_told() {
        let cmds = root_commands(
            install("/p"),
            &[
                loose("/etc/udev/rules.d/70-lpoco-one.rules", Presence::There),
                loose("/etc/systemd/system/lpoco-share@.service", Presence::There),
                loose(
                    "/etc/NetworkManager/system-connections/phone0.nmconnection",
                    Presence::There,
                ),
                loose("/etc/modules-load.d/lpoco.conf", Presence::There),
                loose("/etc/polkit-1/rules.d/50-lpoco.rules", Presence::Unseen),
            ],
            &[],
        );
        assert_eq!(
            cmds,
            vec![
                words("pacman -U /p"),
                words("rm -f -- /etc/udev/rules.d/70-lpoco-one.rules /etc/systemd/system/lpoco-share@.service /etc/NetworkManager/system-connections/phone0.nmconnection /etc/modules-load.d/lpoco.conf /etc/polkit-1/rules.d/50-lpoco.rules"),
                words("udevadm control --reload"),
                words("systemctl daemon-reload"),
                words("nmcli connection reload"),
            ]
        );
        let cmds = root_commands(
            Vec::new(),
            &[loose(
                "/etc/systemd/network/70-phone0.network",
                Presence::There,
            )],
            &[],
        );
        assert_eq!(
            cmds,
            vec![
                words("rm -f -- /etc/systemd/network/70-phone0.network"),
                words("networkctl reload"),
            ]
        );
    }

    #[test]
    fn a_file_nobody_can_see_is_asked_for_only_beside_something_else() {
        let unseen = [loose(
            "/etc/polkit-1/rules.d/50-lpoco.rules",
            Presence::Unseen,
        )];
        assert!(root_commands(Vec::new(), &unseen, &[]).is_empty());
        assert_eq!(
            root_commands(install("/p"), &unseen, &[])[1],
            words("rm -f -- /etc/polkit-1/rules.d/50-lpoco.rules")
        );
    }

    #[test]
    fn a_module_not_loaded_is_loaded_by_the_same_line() {
        let cmds = root_commands(Vec::new(), &[], &["cdc_acm".into()]);
        assert_eq!(cmds, vec![words("modprobe cdc_acm")]);
    }

    #[test]
    fn a_word_a_shell_would_split_is_quoted_in_the_line() {
        let cmds = vec![vec![
            "pacman".to_string(),
            "-U".into(),
            "/home/a lab's/p".into(),
        ]];
        assert_eq!(
            one_line(&words("sudo -E"), &cmds).as_deref(),
            Some("sudo -E pacman -U '/home/a lab'\\''s/p'")
        );
        let two = vec![words("a b"), words("c")];
        assert_eq!(
            one_line(&words("sudo"), &two).as_deref(),
            Some("sudo a b && sudo c")
        );
    }
}
