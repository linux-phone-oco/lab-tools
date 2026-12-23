//! The network adapter: how a distribution's own program gives an interface its address. A part says the fact
//! (`[[network]] interface = "usb0", address = "172.16.43.1/24"`); the program the distribution names (`network =
//! "ifupdown"`) says which file holds it and which service reads that. A second program is one more type here and one
//! more line in `SYSTEMS`.

use crate::root_links::File;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::net::Ipv4Addr;
use std::path::Path;

/// One interface and the fixed address it has.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Address {
    /// The interface's name, as the kernel gives it (`usb0`).
    #[schemars(with = "String")]
    pub interface: Interface,
    /// Its IPv4 address and the length of its network's prefix (`172.16.43.1/24`).
    #[schemars(with = "String")]
    pub address: Cidr,
}

/// An interface's name: letters, digits and `._-`, at most 15 (the kernel's IFNAMSIZ less its end).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Interface(String);

impl Interface {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for Interface {
    type Error = String;
    fn try_from(name: String) -> Result<Interface, String> {
        let plain = |c: char| c.is_ascii_alphanumeric() || "._-".contains(c);
        let fits = (1..=15).contains(&name.len()) && !name.starts_with(['.', '-']);
        if fits && name.chars().all(plain) {
            Ok(Interface(name))
        } else {
            Err(format!(
                "{name:?} is no interface name (1 to 15 letters, digits and ._-, not starting with . or -)"
            ))
        }
    }
}

impl From<Interface> for String {
    fn from(name: Interface) -> String {
        name.0
    }
}

/// An IPv4 address with its network's prefix length.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Cidr {
    ip: Ipv4Addr,
    prefix: u8,
}

impl Cidr {
    fn netmask(self) -> Ipv4Addr {
        Ipv4Addr::from(u32::MAX << (32 - u32::from(self.prefix)))
    }
}

impl TryFrom<String> for Cidr {
    type Error = String;
    fn try_from(word: String) -> Result<Cidr, String> {
        let parsed = word.split_once('/').and_then(|(ip, prefix)| {
            let cidr = Cidr {
                ip: ip.parse().ok()?,
                prefix: prefix.parse().ok()?,
            };
            (1..=32).contains(&cidr.prefix).then_some(cidr)
        });
        parsed.ok_or_else(|| {
            format!("{word:?} is no IPv4 address with its prefix length (172.16.43.1/24)")
        })
    }
}

impl From<Cidr> for String {
    fn from(cidr: Cidr) -> String {
        format!("{}/{}", cidr.ip, cidr.prefix)
    }
}

/// What gives a root's interfaces their addresses.
pub struct Setting {
    pub files: Vec<SettingFile>,
    pub reader: Reader,
}

/// One file, and the interfaces it gives an address.
pub struct SettingFile {
    pub file: File,
    pub of: Vec<Interface>,
}

/// The service that reads the files, by the init's name.
pub enum Reader {
    /// One the distribution must run among its own (`[services]`).
    TheDistributions(&'static str),
    /// One to switch on, of PACKAGE, and the one it would switch on with it that must stay off.
    SwitchedOn {
        service: &'static str,
        package: &'static str,
        off: &'static str,
    },
}

pub trait NetworkSystem {
    /// The files and the service that give each interface its address.
    fn set(&self, addresses: &[Address]) -> Setting;

    /// Whether this program, and no other part of a system, reads the file at PATH (relative to the root).
    fn reads(&self, path: &Path) -> bool;
}

/// interfaces(5): one file, read by `ifup`, which the distribution's own networking service runs.
struct Ifupdown;

const INTERFACES: &str = "etc/network/interfaces";

impl NetworkSystem for Ifupdown {
    fn set(&self, addresses: &[Address]) -> Setting {
        let mut content = "auto lo\niface lo inet loopback\n".to_string();
        for a in addresses {
            let (name, ip, netmask) = (a.interface.as_str(), a.address.ip, a.address.netmask());
            content.push_str(&format!(
                "\nauto {name}\niface {name} inet static\n    address {ip}\n    netmask {netmask}\n"
            ));
        }
        Setting {
            files: vec![SettingFile {
                file: file(INTERFACES.to_string(), content),
                of: addresses.iter().map(|a| a.interface.clone()).collect(),
            }],
            reader: Reader::TheDistributions("networking"),
        }
    }

    /// Not the scripts beside it (`if-up.d`), which say no address.
    fn reads(&self, path: &Path) -> bool {
        path == Path::new(INTERFACES) || path.starts_with("etc/network/interfaces.d")
    }
}

/// systemd.network(5): one file an interface, read by systemd-networkd.
struct Networkd;

impl NetworkSystem for Networkd {
    /// The address is there before a cable is, as ifupdown sets it. networkd's unit switches its wait-online unit on too
    /// (`Also=`), which waits two minutes for a link that must be online and then fails: none of these must be.
    fn set(&self, addresses: &[Address]) -> Setting {
        let of = |a: &Address| {
            let name = a.interface.as_str();
            let content = format!(
                "[Match]\nName={name}\n\n[Link]\nRequiredForOnline=no\n\n[Network]\nAddress={}\nConfigureWithoutCarrier=yes\n",
                String::from(a.address)
            );
            SettingFile {
                file: file(format!("etc/systemd/network/50-{name}.network"), content),
                of: vec![a.interface.clone()],
            }
        };
        Setting {
            files: addresses.iter().map(of).collect(),
            reader: Reader::SwitchedOn {
                service: "systemd-networkd",
                package: "systemd",
                off: "systemd-networkd-wait-online",
            },
        }
    }

    /// Not the `.link` files beside them, which udev reads.
    fn reads(&self, path: &Path) -> bool {
        let folders = [
            "etc/systemd/network",
            "usr/local/lib/systemd/network",
            "usr/lib/systemd/network",
            "lib/systemd/network",
        ];
        folders.iter().any(|folder| path.starts_with(folder))
            && path
                .extension()
                .is_some_and(|e| e == "network" || e == "netdev")
    }
}

fn file(path: String, content: String) -> File {
    File {
        path,
        content,
        mode: 0o644,
    }
}

/// The programs osfact has an adapter for, by the name a distribution's `network` says.
const SYSTEMS: &[(&str, &dyn NetworkSystem)] = &[("ifupdown", &Ifupdown), ("networkd", &Networkd)];

pub fn for_network(name: &str) -> Result<&'static dyn NetworkSystem, String> {
    SYSTEMS
        .iter()
        .find(|(known, _)| *known == name)
        .map(|(_, system)| *system)
        .ok_or_else(|| {
            let known: Vec<&str> = SYSTEMS.iter().map(|(known, _)| *known).collect();
            format!(
                "osfact knows no network program '{name}' (known: {})",
                known.join(", ")
            )
        })
}

/// The program that reads PATH when the distribution's, NAME, does not: a file there sets nothing. None for a path that
/// NAME reads or that no known program does.
pub fn only_another(name: &str, path: &str) -> Option<&'static str> {
    let path = Path::new(path);
    if for_network(name).is_ok_and(|own| own.reads(path)) {
        return None;
    }
    SYSTEMS
        .iter()
        .find(|(_, system)| system.reads(path))
        .map(|(other, _)| *other)
}
