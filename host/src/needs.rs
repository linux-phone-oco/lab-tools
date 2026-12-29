//! What the devices ask of the host besides access: kernel modules to load, commands to find, cross targets to have.

use crate::declaration::Device;

pub const MODULES_FILE: &str = "/usr/lib/modules-load.d/lpoco.conf";
/// Where the versions before the package wrote it.
pub const OLD_MODULES_FILE: &str = "/etc/modules-load.d/lpoco.conf";

pub fn modules_text(modules: &[String]) -> String {
    let mut s = String::from(
        "# lpoco host: modules the devices' gadget functions need - part of the lpoco-lab-host package\n",
    );
    for m in modules {
        s += m;
        s.push('\n');
    }
    s
}

pub fn modules_of(devices: &[Device]) -> Vec<String> {
    let mut m: Vec<String> = devices
        .iter()
        .flat_map(|d| d.host.modules.clone())
        .collect();
    m.sort();
    m.dedup();
    m
}

/// Each declared command once, with every device that wants it, sorted by command.
pub fn commands_of(devices: &[Device]) -> Vec<(String, Vec<String>)> {
    let mut m: std::collections::BTreeMap<String, Vec<String>> = Default::default();
    for d in devices {
        for c in &d.host.commands {
            let w = m.entry(c.clone()).or_default();
            if !w.contains(&d.codename) {
                w.push(d.codename.clone());
            }
        }
    }
    m.into_iter().collect()
}

/// Each declared cross target once, with every device that wants it, sorted by target.
pub fn targets_of(devices: &[Device]) -> Vec<(String, Vec<String>)> {
    let mut m: std::collections::BTreeMap<String, Vec<String>> = Default::default();
    for d in devices {
        for t in &d.host.targets {
            let w = m.entry(t.clone()).or_default();
            if !w.contains(&d.codename) {
                w.push(d.codename.clone());
            }
        }
    }
    m.into_iter().collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::dev;

    #[test]
    fn commands_are_listed_once_with_every_device_that_wants_them() {
        let mut a = dev("a/device.toml", None);
        a.codename = "a".into();
        a.host.commands = vec!["git".into(), "zip".into()];
        let mut b = dev("b/device.toml", None);
        b.codename = "b".into();
        b.host.commands = vec!["git".into(), "git".into()];
        assert_eq!(
            commands_of(&[a, b]),
            vec![
                ("git".to_string(), vec!["a".to_string(), "b".to_string()]),
                ("zip".to_string(), vec!["a".to_string()]),
            ]
        );
    }
}
