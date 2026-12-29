//! What root is for, from lpoco's roof (decision of the author, 2026-11-18: no standing root). Every root need of
//! the lpoco tools is declared here once, as a `RootNeed`; plan, prepare and check read the same list, so what
//! `lpoco host plan` prints and what the lab holds cannot drift apart.
//!
//! There is no passwordless root, and `lpoco host` runs nothing as root: what root holds is one local package
//! (package.rs) that `prepare now` builds and the author installs.
//! At run time root is two narrow, fixed things, both in that package:
//!   - `lpoco-share@USB--UPLINK.service`, a system unit that shares the lab's connection with a phone on USB
//!     while it runs, and undoes it when it stops (forwarding, one nftables table, a ufw route);
//!   - a polkit rule that lets the lab user start and stop units of exactly that name and nothing else.

use std::time::Duration;

pub const SHARE_UNIT_DST: &str = "/usr/lib/systemd/system/lpoco-share@.service";
pub const SHARE_HELPER_DST: &str = "/usr/lib/lpoco-lab-host/lpoco-share";
pub const POLKIT_DST: &str = "/usr/share/polkit-1/rules.d/50-lpoco.rules";

/// A thing the lpoco tools need root for.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum RootNeed {
    /// Udev rules: a device's nodes open to the lab user, its USB network gets its name.
    UdevRules,
    /// A modules-load.d file: the gadget functions' modules.
    ModulesLoad,
    /// A NetworkManager or systemd-networkd file for a device's USB network.
    LinkConfig,
    /// The share unit, its helper and the polkit rule: the phone's connection to the internet while it is provisioned.
    PhoneShare,
}

impl RootNeed {
    pub const ALL: &'static [RootNeed] = &[
        RootNeed::UdevRules,
        RootNeed::ModulesLoad,
        RootNeed::LinkConfig,
        RootNeed::PhoneShare,
    ];

    pub fn name(self) -> &'static str {
        match self {
            RootNeed::UdevRules => "udev rules",
            RootNeed::ModulesLoad => "modules to load",
            RootNeed::LinkConfig => "a USB network link",
            RootNeed::PhoneShare => "the phone's shared connection",
        }
    }

    /// When root is asked, and who is at the keyboard.
    pub fn when(self) -> &'static str {
        match self {
            RootNeed::PhoneShare => {
                "in the package you install; at run time the lab user starts and stops the unit through polkit, no password, no sudo"
            }
            _ => "in the package you install, with your password at your own terminal",
        }
    }
}

/// The helper the unit runs, as root. Fixed text: the instance name is its only input, and it is checked here.
pub fn helper_text() -> String {
    r#"#!/bin/sh
# lpoco-share - written by `lpoco host prepare now`; edit lpoco-host, not this file.
# Shares this machine's connection with a phone on USB while lpoco-share@USB--UPLINK.service runs.
# USB and UPLINK are interface names; the phone's network is the USB interface's own /24.
set -eu
action=${1:?start or stop}; inst=${2:?USB--UPLINK}
usb=${inst%%--*}; up=${inst#*--}
for n in "$usb" "$up"; do
	case "$n" in ''|*[!A-Za-z0-9._-]*) echo "lpoco-share: not an interface name: $n" >&2; exit 2 ;; esac
	# a stop must work after the phone is unplugged: only a start needs the interface to be there
	if [ "$action" = start ] && [ ! -d "/sys/class/net/$n" ]; then echo "lpoco-share: no interface $n" >&2; exit 2; fi
done
state=${LPOCO_SHARE_STATE:-/run/lpoco-share}
# one nft table per share: stopping one phone's share leaves every other's alone
table="lpoco-$(printf %s "$inst" | tr . _)"
case "$action" in
start)
	cidr=$(ip -4 -o addr show dev "$usb" | awk '{print $4; exit}')
	case "$cidr" in */24) ;; *) echo "lpoco-share: $usb has no /24 address ($cidr)" >&2; exit 2 ;; esac
	net=${cidr%.*}.0/24
	mkdir -p "$state/active"
	# forwarding as it was is kept by the first share to start and given back by the last to stop
	if [ -z "$(ls -A "$state/active")" ]; then cat /proc/sys/net/ipv4/ip_forward > "$state/fwd.orig"; fi
	: > "$state/active/$inst"
	sysctl -qw net.ipv4.ip_forward=1
	if command -v ufw >/dev/null 2>&1 && ufw status 2>/dev/null | grep -q 'Status: active'; then
		: > "$state/ufw.$inst"
		ufw route allow in on "$usb" out on "$up" >/dev/null
	fi
	nft add table ip "$table"
	nft add chain ip "$table" out '{ type nat hook postrouting priority 100; }'
	nft add rule ip "$table" out ip saddr "$net" oifname "$up" masquerade
	# the unit fails unless the table is really there: a start that returns is a share that works
	nft list table ip "$table" >/dev/null
	;;
stop)
	nft delete table ip "$table" 2>/dev/null || true
	if [ -f "$state/ufw.$inst" ]; then
		ufw route delete allow in on "$usb" out on "$up" >/dev/null 2>&1 || true
		rm -f "$state/ufw.$inst"
	fi
	rm -f "$state/active/$inst"
	if [ -f "$state/fwd.orig" ] && [ -z "$(ls -A "$state/active" 2>/dev/null)" ]; then
		[ "$(cat "$state/fwd.orig")" = 1 ] || sysctl -qw net.ipv4.ip_forward=0
		rm -f "$state/fwd.orig"
	fi
	;;
*) echo "lpoco-share: start or stop" >&2; exit 2 ;;
esac
"#
    .to_string()
}

pub fn unit_text() -> String {
    format!(
        "[Unit]\nDescription=lpoco share: the lab's connection for a phone on USB (%i)\n\n[Service]\nType=oneshot\nRemainAfterExit=yes\nExecStart={SHARE_HELPER_DST} start %i\nExecStop={SHARE_HELPER_DST} stop %i\n"
    )
}

/// The polkit rule: `user` may start and stop `lpoco-share@*.service` and no other unit, verb or user.
pub fn polkit_text(user: &str) -> String {
    format!(
        "// lpoco host: written by `lpoco host prepare now`; edit lpoco-host, not this file.\npolkit.addRule(function(action, subject) {{\n    if (action.id == \"org.freedesktop.systemd1.manage-units\" &&\n        subject.user == \"{user}\" &&\n        (action.lookup(\"verb\") == \"start\" || action.lookup(\"verb\") == \"stop\") &&\n        /^lpoco-share@[A-Za-z0-9._-]+--[A-Za-z0-9._-]+\\.service$/.test(action.lookup(\"unit\"))) {{\n        return polkit.Result.YES;\n    }}\n}});\n"
    )
}

/// A user name safe to put in the rule: letters, digits, `_`, `-`, `.`.
pub fn valid_user(user: &str) -> bool {
    !user.is_empty()
        && user
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_rule_names_one_user_and_one_unit_pattern() {
        let r = polkit_text("mll");
        assert!(r.contains("subject.user == \"mll\""));
        assert!(r.contains("lpoco-share@"));
        assert!(r.contains("\"start\"") && r.contains("\"stop\""));
        assert!(!r.contains("restart") && !r.contains("enable"));
    }

    #[test]
    fn a_user_name_cannot_close_the_rule() {
        assert!(valid_user("mll") && valid_user("a.b-c_d"));
        for bad in ["", "a\"b", "a b", "a);b", "x/y"] {
            assert!(!valid_user(bad), "{bad:?}");
        }
    }

    #[test]
    fn the_unit_runs_the_helper_for_its_instance_only() {
        let u = unit_text();
        assert!(u.contains(&format!("ExecStart={SHARE_HELPER_DST} start %i")));
        assert!(u.contains(&format!("ExecStop={SHARE_HELPER_DST} stop %i")));
    }

    #[test]
    fn the_helper_refuses_names_that_are_not_interfaces() {
        let h = helper_text();
        assert!(h.contains("*[!A-Za-z0-9._-]*"));
        assert!(h.contains("/sys/class/net/$n"));
    }

    /// The helper's refusals run for real, as the lab user: they exit before any change.
    #[test]
    fn the_helper_runs_its_refusals() {
        let dir = std::env::temp_dir().join(format!("lpoco-share-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("h.sh");
        std::fs::write(&p, helper_text()).unwrap();
        let run = |a: &[&str]| {
            std::process::Command::new("sh")
                .arg(&p)
                .args(a)
                .output()
                .unwrap()
        };
        assert_eq!(run(&["start", "no such;x--lo"]).status.code(), Some(2));
        assert_eq!(run(&["start", "nonexistent0--lo"]).status.code(), Some(2));
        assert_eq!(run(&["bogus", "lo--lo"]).status.code(), Some(2));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Two phones share at once, as a host with several devices does: stopping one's share leaves the other's
    /// table and forwarding alone, and forwarding goes back to what it was only when the last share stops.
    /// The helper runs for real with stubs for ip, sysctl, nft and ufw; every call is logged.
    #[test]
    fn two_devices_share_without_touching_each_other() {
        let nets: Vec<String> = std::fs::read_dir("/sys/class/net")
            .map(|d| {
                d.flatten()
                    .map(|e| e.file_name().to_string_lossy().into_owned())
                    .collect()
            })
            .unwrap_or_default();
        let other = nets
            .iter()
            .find(|n| n.as_str() != "lo")
            .expect("needs a network interface beside lo to name a second share by");
        let dir = std::env::temp_dir().join(format!("lpoco-share-two-{}", std::process::id()));
        let bin = dir.join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        let log = dir.join("calls.log");
        let stub = |name: &str, body: &str| {
            let p = bin.join(name);
            std::fs::write(
                &p,
                format!(
                    "#!/bin/sh\necho \"{name} $*\" >> {}\n{body}\n",
                    log.display()
                ),
            )
            .unwrap();
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
        };
        stub(
            "ip",
            "echo '5: x    inet 10.9.8.7/24 brd 10.9.8.255 scope global'",
        );
        stub("sysctl", "");
        stub("nft", "");
        stub("ufw", "echo 'Status: inactive'");
        let h = dir.join("h.sh");
        std::fs::write(&h, helper_text()).unwrap();
        let run = |action: &str, inst: &str| {
            let o = std::process::Command::new("sh")
                .arg(&h)
                .args([action, inst])
                .env(
                    "PATH",
                    format!("{}:{}", bin.display(), std::env::var("PATH").unwrap()),
                )
                .env("LPOCO_SHARE_STATE", dir.join("state"))
                .output()
                .unwrap();
            assert!(
                o.status.success(),
                "{action} {inst}: {}",
                String::from_utf8_lossy(&o.stderr)
            );
        };
        let calls = || std::fs::read_to_string(&log).unwrap_or_default();
        let (a, b) = (format!("lo--{other}"), format!("{other}--lo"));
        run("start", &a);
        run("start", &b);
        assert!(
            calls().contains("nft add table ip lpoco-lo--"),
            "{}",
            calls()
        );
        assert!(
            calls().contains(&format!("nft add table ip lpoco-{other}--lo")),
            "{}",
            calls()
        );
        run("stop", &a);
        let after_a = calls();
        assert!(
            after_a.contains(&format!("nft delete table ip lpoco-lo--{other}")),
            "{after_a}"
        );
        assert!(
            !after_a.contains(&format!("nft delete table ip lpoco-{other}--lo")),
            "the other share's table stays: {after_a}"
        );
        assert!(
            !after_a.contains("net.ipv4.ip_forward=0"),
            "forwarding stays on while another share runs: {after_a}"
        );
        run("stop", &b);
        let all = calls();
        assert!(
            all.contains(&format!("nft delete table ip lpoco-{other}--lo")),
            "{all}"
        );
        let was = std::fs::read_to_string("/proc/sys/net/ipv4/ip_forward").unwrap();
        assert_eq!(
            all.contains("net.ipv4.ip_forward=0"),
            was.trim() != "1",
            "forwarding goes back to what it was, when the last share stops: {all}"
        );
        assert!(std::fs::read_dir(dir.join("state/active"))
            .unwrap()
            .next()
            .is_none());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}

/// How the share was measured: the host's own check of what `prepare now` installed.
#[derive(Debug, PartialEq)]
pub enum Measured {
    /// Started and stopped by the lab user with no password, and left nothing behind.
    Ok(String),
    /// Not known yet: nothing to share with right now (the phone is not attached).
    NotMeasured(String),
    Failed(String),
}

/// The lab's interface on the phone's subnet, from `ip -o -4 addr` text: (interface, own address).
pub fn on_subnet(ip_addr: &str, phone: &str) -> Option<(String, String)> {
    let net = phone.rsplit_once('.')?.0;
    ip_addr.lines().find_map(|l| {
        let w: Vec<&str> = l.split_whitespace().collect();
        let i = w.iter().position(|x| *x == "inet")?;
        let ip = w.get(i + 1)?.split('/').next()?;
        let iface = w.get(1)?.trim_end_matches(':').to_string();
        (ip.rsplit_once('.')?.0 == net && ip != phone).then(|| (iface, ip.to_string()))
    })
}

/// The interface of the default route, from `ip route show default` text.
pub fn uplink(route: &str) -> Option<String> {
    let w: Vec<&str> = route.lines().next()?.split_whitespace().collect();
    let i = w.iter().position(|x| *x == "dev")?;
    w.get(i + 1).map(|s| s.to_string())
}

/// What the command printed: its words name the interfaces of the unit that is started.
fn output(cmd: &str, args: &[&str]) -> Result<String, String> {
    let o = std::process::Command::new(cmd)
        .args(args)
        .output()
        .map_err(|e| format!("cannot run {cmd}: {e}"))?;
    String::from_utf8(o.stdout)
        .map_err(|_| format!("{cmd} {}: its output is not text (UTF-8)", args.join(" ")))
}

/// Never asks: where polkit refuses, systemctl would else raise the session's password dialog and wait.
fn sysctl_run(args: &[&str]) -> Result<(), String> {
    let o = std::process::Command::new("systemctl")
        .args(args)
        .arg("--no-ask-password")
        .output()
        .map_err(|e| format!("systemctl: {e}"))?;
    if o.status.success() {
        Ok(())
    } else {
        Err(String::from_utf8_lossy(&o.stderr).trim().to_string())
    }
}

/// How long a phone on its own USB cable is waited for.
const ANSWER_WAIT: Duration = Duration::from_secs(2);

/// Whether the phone itself answers at `addr`: a connection taken or refused there is an answer, silence or no
/// way there is none. The host's interface says nothing of it: with its address fixed it is up beside a silent
/// phone.
pub fn answers(addr: &str, port: u16, wait: Duration) -> bool {
    let Ok(ip) = addr.parse::<std::net::IpAddr>() else {
        return false;
    };
    match std::net::TcpStream::connect_timeout(&(ip, port).into(), wait) {
        Ok(_) => true,
        Err(e) => e.kind() == std::io::ErrorKind::ConnectionRefused,
    }
}

/// Exercises the installed share as the lab user: starts the unit for the phone's USB interface, sees it
/// active and its state written, stops it, and sees nothing left. No password: this is the polkit rule's own test.
/// The names of the interfaces come from the device's declaration (its address) and the default route, never typed.
/// Nothing is started for a phone that does not answer at its `port`.
/// `fs_root` is the test root the state under /run is read from (empty on a real host).
pub fn probe(codename: &str, phone_addr: Option<&str>, port: u16, fs_root: &str) -> Measured {
    let Some(addr) = phone_addr else {
        return Measured::NotMeasured(format!("{codename} declares no [connection] address"));
    };
    let asked = output("ip", &["-o", "-4", "addr"])
        .and_then(|a| Ok((a, output("ip", &["route", "show", "default"])?)));
    let (addresses, routes) = match asked {
        Ok(said) => said,
        Err(why) => return Measured::NotMeasured(format!("{codename}: {why}")),
    };
    let Some((usb, _)) = on_subnet(&addresses, addr) else {
        return Measured::NotMeasured(format!(
            "{codename}: this host has no interface on {addr}'s subnet (the phone is not attached)"
        ));
    };
    if !answers(addr, port, ANSWER_WAIT) {
        return Measured::NotMeasured(format!(
            "{codename}: the phone at {addr} does not answer on port {port} (this host's interface being up says nothing of the phone)"
        ));
    }
    let Some(up) = uplink(&routes) else {
        return Measured::NotMeasured("this host has no default route to share".into());
    };
    let inst = format!("{usb}--{up}");
    let unit = format!("lpoco-share@{inst}.service");
    if sysctl_run(&["cat", &unit]).is_err() {
        return Measured::Failed(format!(
            "{unit} is not installed: it is in the package `lpoco host prepare now` builds and you install"
        ));
    }
    // a share a keeper is using is never stopped by a check: it is read, not exercised
    if sysctl_run(&["is-active", "--quiet", &unit]).is_ok() {
        let marked =
            std::path::Path::new(&format!("{fs_root}/run/lpoco-share/active/{inst}")).exists();
        return if marked {
            Measured::NotMeasured(format!(
                "{codename}: {unit} is in use and left as it is; the lab user's start rule is not exercised"
            ))
        } else {
            Measured::Failed(format!(
                "{unit} is active but left no state: the helper did not run to its end"
            ))
        };
    }
    if let Err(e) = sysctl_run(&["start", &unit]) {
        return Measured::Failed(format!("the lab user could not start {unit}: {e}"));
    }
    let active = sysctl_run(&["is-active", "--quiet", &unit]).is_ok();
    let wrote = std::path::Path::new(&format!("{fs_root}/run/lpoco-share/active/{inst}")).exists();
    let stopped = sysctl_run(&["stop", &unit]);
    let left = std::path::Path::new(&format!("{fs_root}/run/lpoco-share/active/{inst}")).exists();
    match (active, wrote, stopped, left) {
        (true, true, Ok(()), false) => Measured::Ok(format!(
            "{codename}: {unit} started and stopped by the lab user, no password; nothing left behind"
        )),
        (false, ..) => Measured::Failed(format!("{unit} started but is not active")),
        (_, false, ..) => Measured::Failed(format!("{unit} left no state: the helper did not run to its end")),
        (_, _, Err(e), _) => Measured::Failed(format!("the lab user could not stop {unit}: {e}")),
        (_, _, _, true) => Measured::Failed(format!("{unit} stopped but left its state in /run/lpoco-share")),
    }
}

#[cfg(test)]
mod probe_tests {
    use super::*;

    #[test]
    fn a_phone_answers_by_taking_or_refusing_a_connection_and_silence_is_no_answer() {
        let listening = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listening.local_addr().unwrap().port();
        let wait = Duration::from_millis(300);
        assert!(answers("127.0.0.1", port, wait), "taken");
        drop(listening);
        assert!(answers("127.0.0.1", port, wait), "refused");
        // a documentation address (RFC 5737): nothing is there
        assert!(!answers("192.0.2.1", port, wait), "silent");
        assert!(!answers("not an address", port, wait));
    }

    #[test]
    fn words_of_this_host_that_are_not_text_are_an_error_naming_the_command() {
        assert_eq!(output("printf", &["dev eth0"]), Ok("dev eth0".into()));
        let why = output("printf", &["dev \\200"]).expect_err("0x80 is no UTF-8");
        assert!(why.contains("printf") && why.contains("not text"), "{why}");
    }

    #[test]
    fn the_lab_side_of_the_phones_subnet_is_found_by_the_declared_address() {
        let ip = "2: enp6s0    inet 192.168.1.5/24 brd x scope global\n82: enp10s0f3u1    inet 172.16.42.2/24 brd x scope global dynamic\n";
        assert_eq!(
            on_subnet(ip, "172.16.42.1"),
            Some(("enp10s0f3u1".into(), "172.16.42.2".into()))
        );
        assert_eq!(
            on_subnet(ip, "172.16.43.1"),
            None,
            "walleye's subnet is not attached"
        );
        assert_eq!(on_subnet(ip, "garbage"), None);
    }

    #[test]
    fn the_uplink_is_the_default_routes_device() {
        assert_eq!(
            uplink("default via 192.168.1.1 dev enp6s0 proto dhcp metric 100\n"),
            Some("enp6s0".into())
        );
        assert_eq!(uplink(""), None);
    }

    #[test]
    fn a_device_with_no_address_is_not_measured_not_failed() {
        assert!(matches!(probe("x", None, 22, ""), Measured::NotMeasured(_)));
    }
}
