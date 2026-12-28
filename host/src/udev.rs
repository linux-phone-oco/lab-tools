//! The udev rules of the gadgets: the rule file of a device, and the foreign rule files that could cross it.

use crate::declaration::Device;

/// A wide rule the author keeps for now: named by plan and check, never removed or edited by prepare.
pub const KEPT_RULE: &str = "/etc/udev/rules.d/51-android.rules";
pub const UDEV_DIR: &str = "/etc/udev/rules.d";

/// The udev rule file of one device: one line per access kind of each gadget.
pub fn rules_text(d: &Device, group: Option<&str>) -> String {
    let mut s = format!(
        "# lpoco host: {} - written by `lpoco host prepare now` from its device.toml; edit the manifest, not this file\n",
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
            s += &format!(
                "ACTION==\"add\", SUBSYSTEM==\"net\", ATTRS{{serial}}==\"{}\", NAME=\"{n}\"\n",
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
        for s in serials {
            let quoted = format!("\"{s}\"");
            if live.iter().any(|l| l.contains(&quoted)) {
                why.push(format!("names our gadget serial {s}"));
            }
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
