//! The udev rules of the gadgets: the rule file of a device, and the foreign rule files that could cross it.

use crate::declaration::Device;

/// A wide rule the author keeps for now: named by plan and check, never removed or edited by prepare.
pub const KEPT_RULE: &str = "/etc/udev/rules.d/51-android.rules";
/// The admin's rules folder: foreign rules are looked for there, and the versions before the package wrote there.
pub const UDEV_DIR: &str = "/etc/udev/rules.d";
/// Where a package puts its rules.
pub const PACKAGED_UDEV_DIR: &str = "/usr/lib/udev/rules.d";

/// The udev rule file of one device: one line per access kind of each gadget. The name is set only on the gadget
/// with the manufacturer string the phone's `[boot.gadget]` of that serial declares, where it does.
pub fn rules_text(d: &Device, group: Option<&str>) -> String {
    let mut s = format!(
        "# lpoco host: {} - from its device.toml, part of the lpoco-lab-host package; edit the manifest, not this file\n",
        d.codename
    );
    for g in &d.host.gadget {
        for a in &g.access {
            s += &format!(
                "ACTION!=\"remove\", SUBSYSTEM==\"{}\", ATTRS{{serial}}==\"{}\", TAG+=\"uaccess\"{}\n",
                a.subsystem(),
                g.serial,
                group_part(group)
            );
        }
        if let Some(n) = &g.net_name {
            let maker = d
                .boot_gadget
                .as_ref()
                .filter(|(serial, _)| *serial == g.serial)
                .map(|(_, m)| format!(", ATTRS{{manufacturer}}==\"{m}\""))
                .unwrap_or_default();
            s += &format!(
                "ACTION==\"add\", SUBSYSTEM==\"net\", ATTRS{{serial}}==\"{}\"{maker}, NAME=\"{n}\"\n",
                g.serial
            );
        }
    }
    s
}

/// The rule files of a host that are not this tool's, named when they could cross its own: a file in the rules
/// directory that is not a `70-lpoco-` file and not the kept wide rule, and that either names a serial a device
/// declares or sets MODE 0666. Each is (file name, why). Only named; prepare never edits or removes one.
/// `files` are (file name, text) pairs.
pub fn foreign_rules(files: &[(String, String)], serials: &[String]) -> Vec<(String, String)> {
    let kept = KEPT_RULE.rsplit('/').next().unwrap_or(KEPT_RULE);
    let mut out: Vec<(String, String)> = Vec::new();
    for (name, text) in files {
        if name == kept || name.starts_with("70-lpoco-") || !name.ends_with(".rules") {
            continue;
        }
        let mut why: Vec<String> = Vec::new();
        let live: Vec<&str> = text
            .lines()
            .map(str::trim)
            .filter(|l| !l.starts_with('#'))
            .collect();
        // the serial is a phone's own: the line says that one is named, never which
        if serials.iter().any(|s| {
            let quoted = format!("\"{s}\"");
            live.iter().any(|l| l.contains(&quoted))
        }) {
            why.push("names a gadget serial a device declares".to_string());
        }
        if live.iter().any(|l| sets_mode_0666(l)) {
            why.push("sets MODE 0666".to_string());
        }
        if !why.is_empty() {
            out.push((name.clone(), why.join(", ")));
        }
    }
    out.sort();
    out
}

/// The rule files of this tool's that no device asks for any more (a gadget table taken out, a device gone): of
/// `names`, those no device with a gadget is named by, sorted. Only named; prepare never removes one.
pub fn left_rules(names: &[String], devices: &[Device]) -> Vec<String> {
    let asked: Vec<String> = devices
        .iter()
        .filter(|d| !d.host.gadget.is_empty())
        .map(|d| format!("70-lpoco-{}.rules", d.codename))
        .collect();
    let mut left: Vec<String> = names
        .iter()
        .filter(|n| n.starts_with("70-lpoco-") && n.ends_with(".rules") && !asked.contains(n))
        .cloned()
        .collect();
    left.sort();
    left
}

/// `, GROUP="g", MODE="0660"` when the lab declares a gadget group, else nothing.
fn group_part(group: Option<&str>) -> String {
    group
        .map(|g| format!(", GROUP=\"{g}\", MODE=\"0660\""))
        .unwrap_or_default()
}

/// Whether a rule line assigns MODE 0666 (or 666), as `MODE="0666"` or `MODE:="0666"`.
fn sets_mode_0666(line: &str) -> bool {
    let mut rest = line;
    while let Some(i) = rest.find("MODE") {
        let after = rest[i + 4..].trim_start();
        let after = after
            .strip_prefix(":=")
            .or_else(|| after.strip_prefix('='))
            .unwrap_or("");
        let v = after.trim_start().trim_start_matches('"');
        if v.starts_with("0666") || (v.starts_with("666") && !v.starts_with("6666")) {
            return true;
        }
        rest = &rest[i + 4..];
    }
    false
}
