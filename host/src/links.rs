//! The host's side of a gadget's USB network: the network manager that runs, its link config file and the address it carries.

use crate::declaration::Device;
use std::path::Path;

pub const NM_DIR: &str = "/etc/NetworkManager/system-connections";
pub const NETWORKD_DIR: &str = "/etc/systemd/network";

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

    pub fn reload(self) -> Vec<String> {
        let v: &[&str] = match self {
            LinkManager::NetworkManager => &["nmcli", "connection", "reload"],
            LinkManager::Networkd => &["networkctl", "reload"],
        };
        v.iter().map(|x| x.to_string()).collect()
    }

    pub fn text(self, name: &str, address: &str) -> String {
        match self {
            LinkManager::NetworkManager => format!(
                "# lpoco host: the host's address on {name} - written by `lpoco host prepare now` from its device.toml; edit the manifest, not this file\n[connection]\nid={name}\ntype=ethernet\ninterface-name={name}\nautoconnect=true\n\n[ipv4]\nmethod=manual\naddress1={address}\n\n[ipv6]\nmethod=disabled\n"
            ),
            LinkManager::Networkd => format!(
                "# lpoco host: the host's address on {name} - written by `lpoco host prepare now` from its device.toml; edit the manifest, not this file\n[Match]\nName={name}\n\n[Network]\nAddress={address}\n"
            ),
        }
    }
}

/// The gadgets that declare an address, as (interface name, address).
pub fn net_links(devices: &[Device]) -> Vec<(String, String)> {
    let mut v: Vec<(String, String)> = devices
        .iter()
        .flat_map(|d| &d.host.gadget)
        .filter_map(|g| Some((g.net_name.clone()?, g.net_address.clone()?)))
        .collect();
    v.sort();
    v.dedup();
    v
}
