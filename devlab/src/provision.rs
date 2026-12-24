//! Provisioning a freshly flashed phone, for any device: the manifest's packages over the lab
//! machine's internet connection (a new phone has no network of its own), files the manifest names
//! (installed when their condition holds on the phone), then the user's Wi-Fi from private files.
//!
//! The lab machine shares its connection only while installing - forwarding, a masquerade rule in
//! an nftables table of its own, and with ufw active a route rule - and a guard undoes all of it,
//! and the phone's route and DNS, when it goes out of scope: also on any error.

use crate::device::Device;
use crate::phone::Phone;
use anyhow::{bail, Context, Result};
use std::path::Path;
use std::process::Command;

/// `ip route show default` -> (gateway, interface).
pub fn default_route(text: &str) -> Option<(String, String)> {
    let w: Vec<&str> = text.lines().next()?.split_whitespace().collect();
    let at = |k: &str| {
        w.iter()
            .position(|x| *x == k)
            .and_then(|i| w.get(i + 1))
            .map(|s| s.to_string())
    };
    Some((at("via")?, at("dev")?))
}

/// `ip -o -4 addr` -> (interface, address) of this machine on the phone's subnet (the same first
/// three octets as `phone`).
pub fn local_on_subnet(text: &str, phone: &str) -> Option<(String, String)> {
    let net = phone.rsplit_once('.')?.0;
    text.lines().find_map(|l| {
        let w: Vec<&str> = l.split_whitespace().collect();
        let i = w.iter().position(|x| *x == "inet")?;
        let ip = w.get(i + 1)?.split('/').next()?;
        let iface = w.get(1)?.to_string();
        (ip.rsplit_once('.')?.0 == net && ip != phone).then(|| (iface, ip.to_string()))
    })
}

/// A package list: one per line, blank lines and # comments skipped.
pub fn packages(text: &str) -> Vec<String> {
    text.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .map(String::from)
        .collect()
}

/// A manifest path with the phone's compatible name filled in.
pub fn fill(template: &str, compatible: &str) -> String {
    template.replace("{compatible}", compatible)
}

/// What the command printed: its words go into the sharing unit's name and the phone's route.
fn output(cmd: &str, args: &[&str]) -> Result<String> {
    let out = Command::new(cmd)
        .args(args)
        .output()
        .with_context(|| format!("running {cmd}"))?;
    String::from_utf8(out.stdout)
        .map_err(|_| anyhow::anyhow!("{cmd} {}: its output is not text (UTF-8)", args.join(" ")))
}

/// The lab machine's connection, shared with the phone while it lives. The sharing is root's work (forwarding,
/// a masquerade rule, a ufw route) and is done by the system unit `lpoco-share@USB--UPLINK.service`, which `lpoco
/// host prepare now` installs together with the polkit rule that lets the lab user start and stop exactly that
/// unit: no sudo here, and nothing of it left once this value goes out of scope, on any error too.
struct Share<'a> {
    phone: &'a Phone,
    unit: String,
    pc: String,
}

impl<'a> Share<'a> {
    fn start(phone: &'a Phone, phone_addr: &str) -> Result<Share<'a>> {
        let (gw, uplink) = default_route(&output("ip", &["route", "show", "default"])?)
            .context("no default route on this machine")?;
        let (usb, pc) = local_on_subnet(&output("ip", &["-o", "-4", "addr"])?, phone_addr)
            .context("no address on the phone's USB subnet")?;
        let unit = format!("lpoco-share@{usb}--{uplink}.service");
        let o = Command::new("systemctl").args(["start", &unit]).output()?;
        if !o.status.success() {
            bail!(
                "could not start {unit}: {} (it is installed by `sudo lpoco-host prepare now`, typed by the author)",
                String::from_utf8_lossy(&o.stderr).trim()
            );
        }
        let s = Share {
            phone,
            unit,
            pc: pc.clone(),
        };
        let (ok, _) = phone.root_shown(&format!(
            "ip route add default via {pc}\ncp /etc/resolv.conf /tmp/resolv.conf.devlab\necho nameserver {gw} > /etc/resolv.conf\nping -c1 -W3 1.1.1.1 >/dev/null\n",
        ))?;
        if !ok {
            bail!("the phone cannot reach the internet through this machine");
        }
        Ok(s)
    }
}

impl Drop for Share<'_> {
    fn drop(&mut self) {
        let _ = self.phone.root_shown(&format!(
            "ip route del default via {} 2>/dev/null\n[ -f /tmp/resolv.conf.devlab ] && cat /tmp/resolv.conf.devlab > /etc/resolv.conf && rm /tmp/resolv.conf.devlab\ntrue\n",
            self.pc
        ));
        let _ = Command::new("systemctl")
            .args(["stop", &self.unit])
            .status();
    }
}

/// What a phone needs before anything can be installed on it, as a script for its root: the right
/// time - a fresh image starts at its build date, so every certificate looks invalid - and a system
/// that fills its partition - the first boot can grow the partition and leave the filesystem at
/// the image's size. Each is done only when needed, and says so.
pub fn first_boot_script(now: u64) -> String {
    format!(
        r#"old=$(date -u +%s)
if [ $((old - {now})) -gt 120 ] || [ $(({now} - old)) -gt 120 ]; then
	date -u -s "@{now}" >/dev/null 2>&1 && echo "clock: set from the lab machine (it was $((({now} - old) / 86400)) days behind)"
fi
src=$(findmnt -no SOURCE /); fs=$(df -B1 --output=size / | tail -n1 | tr -d ' '); dev=$(blockdev --getsize64 "$src" 2>/dev/null || echo 0)
if [ "$dev" -gt 0 ] && [ $((fs * 100 / dev)) -lt 90 ]; then
	resize2fs "$src" >/dev/null 2>&1 && echo "storage: the system grown to fill its partition (it was $((fs >> 30)) GB of $((dev >> 30)) GB)"
fi
"#
    )
}

pub fn provision(device: &Device, manifest_dir: &Path) -> Result<()> {
    // sharing the connection needs the USB link: the manifest's first address
    let usb_addr = device
        .connection
        .addresses
        .first()
        .context("no address in the manifest")?
        .clone();
    let phone = Phone::at(device, &usb_addr)?;
    // what a freshly flashed phone needs before anything can be installed on it
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let (_, said) = phone.root_shown(&first_boot_script(now))?;
    for line in said
        .lines()
        .filter(|l| l.starts_with("clock:") || l.starts_with("storage:"))
    {
        println!("{line}");
    }
    let list = manifest_dir.join(&device.provision.packages);
    let pkgs = packages(
        &std::fs::read_to_string(&list).with_context(|| format!("reading {}", list.display()))?,
    );
    let compatible = phone.sh("tr -c '\\0[:alnum:].,-' '_' < /proc/device-tree/compatible | tr '\\0' '\\n' | head -n1\n")?.1.trim().to_string();
    {
        let _share = Share::start(&phone, &usb_addr)?;
        if !pkgs.is_empty() {
            println!("installing: {}", pkgs.join(" "));
            let (ok, _) =
                phone.root_shown(&format!("apk update -q && apk add -q {}\n", pkgs.join(" ")))?;
            if !ok {
                bail!("installing the packages failed");
            }
        }
    } // the connection is no longer shared
    for f in &device.provision.install {
        let from = manifest_dir.join(fill(&f.from, &compatible));
        let to = fill(&f.to, &compatible);
        if !from.is_file() {
            continue;
        }
        if !f.when.is_empty() && !phone.sh_shown(&format!("{}\n", f.when))?.0 {
            continue;
        }
        phone.put(from.to_str().context("path")?, "/tmp/devlab-file")?;
        let (ok, _) =
            phone.root_shown(&format!("install -m {} /tmp/devlab-file '{to}'\n", f.mode))?;
        println!("{}: {to}", if ok { "installed" } else { "FAILED" });
    }
    // Wi-Fi, from private files: ~/.config/devlab/CODENAME/wifi-ssid and wifi-password
    let cfg = device.config_dir();
    if let (Ok(ssid), true) = (
        std::fs::read_to_string(cfg.join("wifi-ssid")),
        cfg.join("wifi-password").is_file(),
    ) {
        phone.put(
            cfg.join("wifi-password").to_str().context("path")?,
            "/tmp/.wifi-pw",
        )?;
        let _ = phone.root_shown(&format!(
            "chmod 600 /tmp/.wifi-pw\nnmcli dev wifi connect '{}' password \"$(cat /tmp/.wifi-pw)\" >/dev/null 2>&1\nrm -f /tmp/.wifi-pw\n",
            ssid.trim().replace('\'', "")
        ));
        let addr = phone
            .sh("ip -4 addr show wlan0 | grep -o 'inet [0-9.]*' | cut -d' ' -f2\n")?
            .1
            .trim()
            .to_string();
        if !addr.is_empty() {
            std::fs::create_dir_all(device.state_dir())?;
            std::fs::write(device.state_dir().join("wifi-address"), &addr)?;
            println!("wifi: {addr}");
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_of_this_machine_that_are_not_text_are_an_error_naming_the_command() {
        assert_eq!(output("printf", &["dev eth0"]).unwrap(), "dev eth0");
        let why = output("printf", &["dev \\200"])
            .expect_err("0x80 is no UTF-8")
            .to_string();
        assert!(why.contains("printf") && why.contains("not text"), "{why}");
    }

    #[test]
    fn the_uplink_and_gateway_come_from_the_default_route() {
        let t = "default via 192.168.178.1 dev enp6s0 proto dhcp src 192.168.178.74 metric 100\n";
        assert_eq!(
            default_route(t),
            Some(("192.168.178.1".into(), "enp6s0".into()))
        );
        assert_eq!(default_route(""), None);
    }

    #[test]
    fn this_machine_is_found_on_the_phones_subnet() {
        let t = "2: enp6s0    inet 192.168.178.74/24 brd 192.168.178.255 scope global\n9: enp10s0f3u1    inet 172.16.42.2/24 brd 172.16.42.255 scope global\n";
        assert_eq!(
            local_on_subnet(t, "172.16.42.1"),
            Some(("enp10s0f3u1".into(), "172.16.42.2".into()))
        );
        assert_eq!(local_on_subnet(t, "10.0.0.1"), None);
    }

    #[test]
    fn a_package_list_skips_comments_and_blanks() {
        assert_eq!(
            packages("# a list\nfirefox\n\n  i2c-tools  \n"),
            ["firefox", "i2c-tools"]
        );
    }

    #[test]
    fn manifest_paths_take_the_phones_name() {
        assert_eq!(
            fill(
                "p/sxmo_deviceprofile_{compatible}.sh",
                "xiaomi,surya-huaxing"
            ),
            "p/sxmo_deviceprofile_xiaomi,surya-huaxing.sh"
        );
    }

    #[test]
    fn a_fresh_phone_gets_its_clock_and_its_storage_first() {
        let script = first_boot_script(1_794_340_000);
        assert!(
            script.contains(r#"date -u -s "@1794340000""#),
            "the clock, from this machine"
        );
        assert!(
            script.contains("-gt 120"),
            "only when it is off by more than two minutes"
        );
        assert!(
            script.contains(r#"resize2fs "$src""#) && script.contains("-lt 90"),
            "the system grown only when it does not fill its partition"
        );
    }
}
