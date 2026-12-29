//! The checks of a gadget's USB network link as `[[host.gadget]]` declares it: `net_name`, `net_address`, `net_label`.

use crate::{Gadget, Manifest};
use std::net::Ipv4Addr;

/// Every gadget's link fields, refused naming the gadget; one interface name on two gadgets is refused too.
pub(crate) fn validate(m: &Manifest) -> Result<(), String> {
    let phone = phone_addresses(m);
    let mut names: Vec<&String> = Vec::new();
    for (i, g) in m.host.gadget.iter().enumerate() {
        check(g, &phone)
            .map_err(|e| format!("host.gadget #{} (serial {:?}) {e}", i + 1, g.serial))?;
        if let Some(n) = &g.net_name {
            if names.contains(&n) {
                return Err(format!("host.gadget net_name {n:?} is declared twice"));
            }
            names.push(n);
        }
    }
    Ok(())
}

fn check(g: &Gadget, phone: &[Ipv4Addr]) -> Result<(), String> {
    if let Some(n) = &g.net_name {
        interface_name(n).map_err(|e| format!("net_name {n:?}: {e}"))?;
    }
    if let Some(a) = &g.net_address {
        if g.net_name.is_none() {
            return Err(
                "net_address needs a net_name: the link config matches the interface by that name"
                    .into(),
            );
        }
        hosts_end(a, phone).map_err(|e| format!("net_address {a:?}: {e}"))?;
    }
    if let Some(l) = &g.net_label {
        if g.net_name.is_none() {
            return Err("net_label needs a net_name: it is what that link is shown as".into());
        }
        label(l).map_err(|e| format!("net_label {l:?}: {e}"))?;
    }
    Ok(())
}

/// A name the kernel takes for an interface (net/core/dev.c `dev_valid_name`: 1 to 15 bytes, not `.` or `..`, no
/// `/`, `:` or white space) and that a udev rule, a file name and a keyfile hold as it is.
fn interface_name(n: &str) -> Result<(), String> {
    let plain = |b: u8| b.is_ascii_alphanumeric() || b"._-".contains(&b);
    if (1..=15).contains(&n.len())
        && !matches!(n, "." | "..")
        && !n.starts_with('-')
        && n.bytes().all(plain)
    {
        Ok(())
    } else {
        Err("an interface name is 1 to 15 letters, digits, '.', '_' or '-', not '.' or '..' and not starting with '-'".into())
    }
}

/// The host's end as `a.b.c.d/n`: a host's address, not the phone's, in the subnet of one the phone declares. A
/// phone that declares no IPv4 address has no subnet to judge by.
fn hosts_end(text: &str, phone: &[Ipv4Addr]) -> Result<(), String> {
    let (address, digits) = text.split_once('/').ok_or("not a.b.c.d/n")?;
    let address: Ipv4Addr = address.parse().map_err(|_| "not an IPv4 address")?;
    let prefix = digits
        .parse::<u32>()
        .ok()
        .filter(|p| (1..=32).contains(p) && digits.bytes().all(|b| b.is_ascii_digit()))
        .ok_or("the prefix is not 1 to 32")?;
    let mask = u32::MAX << (32 - prefix);
    let bits = u32::from(address);
    // 0/8 is "this network", 224/4 multicast and 240/4 reserved, the broadcast among it (RFC 6890)
    if matches!(address.octets()[0], 0 | 127 | 224..) {
        return Err("not a host address".into());
    }
    // a /31 has two hosts and no other address (RFC 3021), a /32 one
    if prefix <= 30 && bits & !mask == 0 {
        return Err("the address of the network itself, not of a host".into());
    }
    if prefix <= 30 && bits | mask == u32::MAX {
        return Err("the broadcast address of its network, not a host's".into());
    }
    if phone.contains(&address) {
        return Err("the phone's own address: the host's end of the link has another".into());
    }
    if !phone.is_empty() && !phone.iter().any(|p| u32::from(*p) & mask == bits & mask) {
        return Err("outside the subnet of every IPv4 address the phone declares".into());
    }
    Ok(())
}

/// The phone's own IPv4 addresses, of every way in: `addresses` and `shell_address`. A host name is none.
fn phone_addresses(m: &Manifest) -> Vec<Ipv4Addr> {
    m.connection
        .iter()
        .chain(m.connections.values())
        .flat_map(|c| c.addresses.iter().chain(&c.shell_address))
        .filter_map(|a| a.parse().ok())
        .collect()
}

/// One line a keyfile keeps as written: GLib reads a backslash there as an escape and drops space around a value.
fn label(l: &str) -> Result<(), String> {
    let refused = if l.trim().is_empty() {
        "empty"
    } else if l.chars().any(char::is_control) {
        "it holds a control character"
    } else if l != l.trim() {
        "space at its start or end"
    } else if l.contains('\\') {
        "it holds a backslash"
    } else {
        return Ok(());
    };
    Err(refused.into())
}
