//! The host's side of a gadget's USB network: the network manager that runs, its link config file and the address it carries.

use crate::declaration::Device;
use std::path::Path;

/// Where a package puts each manager's profiles; the admin's folders, where the versions before the package wrote,
/// follow.
pub const NM_DIR: &str = "/usr/lib/NetworkManager/system-connections";
pub const NETWORKD_DIR: &str = "/usr/lib/systemd/network";
pub const OLD_NM_DIR: &str = "/etc/NetworkManager/system-connections";
pub const OLD_NETWORKD_DIR: &str = "/etc/systemd/network";

/// The network manager that runs on the host: it decides the format of a link config.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LinkManager {
    NetworkManager,
    Networkd,
}

impl LinkManager {
    /// NetworkManager when it runs (`/run/NetworkManager`), else systemd-networkd when it runs (`/run/systemd/netif`), else none.
    pub fn detect(fs_root: &str) -> Option<LinkManager> {
        let has = |p: &str| Path::new(&format!("{fs_root}{p}")).is_dir();
        if has("/run/NetworkManager") {
            Some(LinkManager::NetworkManager)
        } else if has("/run/systemd/netif") {
            Some(LinkManager::Networkd)
        } else {
            None
        }
    }

    pub fn file_for(self, name: &str) -> String {
        match self {
            LinkManager::NetworkManager => format!("{NM_DIR}/{name}.nmconnection"),
            LinkManager::Networkd => format!("{NETWORKD_DIR}/70-{name}.network"),
        }
    }

    /// Whether the packaged file at `path` is one of this manager's link configs.
    pub fn reads(self, path: &str) -> bool {
        let dir = match self {
            LinkManager::NetworkManager => NM_DIR,
            LinkManager::Networkd => NETWORKD_DIR,
        };
        Path::new(path).starts_with(dir)
    }

    pub fn reload(self) -> Vec<String> {
        let v: &[&str] = match self {
            LinkManager::NetworkManager => &["nmcli", "connection", "reload"],
            LinkManager::Networkd => &["networkctl", "reload"],
        };
        v.iter().map(|x| x.to_string()).collect()
    }

    /// NetworkManager ignores a keyfile that anyone but root can read, wherever it lies: its
    /// `nms_keyfile_utils_check_file_permissions_stat` refuses `st_mode & 0077` for every keyfile it loads,
    /// /usr/lib's included (NetworkManager 1.58.1, src/core/settings/plugins/keyfile/nms-keyfile-utils.c).
    pub fn file_mode(self) -> u32 {
        match self {
            LinkManager::NetworkManager => 0o600,
            LinkManager::Networkd => 0o644,
        }
    }

    pub fn text(self, link: &Link) -> String {
        let Link {
            name,
            address,
            label,
        } = link;
        let said = format!(
            "# lpoco host: the host's address on {name} - from its device.toml, part of the lpoco-lab-host package; edit the manifest, not this file\n"
        );
        match self {
            // never-default: the phone's network is never this host's way out
            LinkManager::NetworkManager => format!(
                "{said}[connection]\nid={}\ntype=ethernet\ninterface-name={name}\nautoconnect=true\n\n[ipv4]\nmethod=manual\naddress1={address}\nnever-default=true\n\n[ipv6]\nmethod=disabled\n",
                label.as_deref().unwrap_or(name)
            ),
            LinkManager::Networkd => {
                format!("{said}[Match]\nName={name}\n\n[Network]\nAddress={address}\n")
            }
        }
    }
}

/// A gadget's USB network as the host is to hold it.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Link {
    pub name: String,
    /// the host's address on it, as CIDR
    pub address: String,
    pub label: Option<String>,
}

/// The gadgets that declare both a name and an address.
pub fn net_links(devices: &[Device]) -> Vec<Link> {
    let mut v: Vec<Link> = devices
        .iter()
        .flat_map(|d| &d.host.gadget)
        .filter_map(|g| {
            Some(Link {
                name: g.net_name.clone()?,
                address: g.net_address.clone()?,
                label: g.net_label.clone(),
            })
        })
        .collect();
    v.sort();
    v.dedup();
    v
}
