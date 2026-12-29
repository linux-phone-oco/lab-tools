//! Reports carry no addresses (item reports-carry-no-addresses). A made-up phone whose every source says an
//! identity, and two questions of it: does a check write one; is a check that nobody has looked at this way
//! noticed.
//!
//! **The suite is run, not read.** Every file under suite/checks and suite/conditions is taken from the disk and
//! run in a shell; a file without a row in [`CHECKS`] fails the test, and so does a row whose lines did not come
//! out with the outcome it names (a check that stopped early has shown nothing). The made-up phone's PATH holds
//! only its own stand-ins and the text tools, so a check that asks a command nobody stands in for fails too.
//! The checks' paths are moved under the made-up root by rewriting their text. What this does not see: a branch
//! no scenario here reaches, and a file a check comes to read that the made-up phone has not.
//!
//! **Every identity the made-up phone says is a stand-in** from a range kept for documentation or testing - MAC
//! 00:00:5E:00:53:xx, IPv4 192.0.2.0/24, IPv6 2001:db8::/32, telephone 555-0100, mobile country code 001,
//! numbers of zeros and names saying "stand-in" - so each can be looked for in what comes out ([`MARKS`]).

use std::collections::BTreeSet;
use std::fs;
use std::os::unix::fs::{symlink, PermissionsExt};
use std::path::PathBuf;
use std::process::Command;

const SUITE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/suite");

/// A piece of each planted identity: none may come out.
const MARKS: [&str; 11] = [
    "00:00:5e:00:53",
    "00_00_5e_00_53",
    "00005e0053",
    "192.0.2.",
    "2001:db8",
    "stand-in",
    "standin",
    "000000000000000",
    "001010000000000",
    "8900000000000000000",
    "2025550100",
];

fn marks_in(text: &str) -> Vec<&'static str> {
    let text = text.to_ascii_lowercase();
    MARKS.into_iter().filter(|m| text.contains(m)).collect()
}

/// Each check's lines on the made-up phone: the test and its outcome ("any": the lab machine decides it).
const CHECKS: &[(&str, &[(&str, &str)])] = &[
    ("conditions/05-declaration.sh", &[]),
    ("conditions/10-modem.sh", &[]),
    ("conditions/20-network.sh", &[]),
    (
        "checks/base/10-storage.sh",
        &[
            ("root-fills-its-partition", "skip"),
            ("root-has-room", "pass"),
            ("root-writable", "pass"),
        ],
    ),
    (
        "checks/base/20-kernel.sh",
        &[
            ("no-oops", "pass"),
            ("boot-warnings", "fail"),
            ("no-processor-crashes", "fail"),
            ("no-failed-units", "fail"),
        ],
    ),
    ("checks/base/30-processors.sh", &[("adsp-running", "pass")]),
    ("checks/base/40-sound.sh", &[("sound-card", "pass")]),
    (
        "checks/base/50-wifi.sh",
        &[
            ("wifi-interface", "pass"),
            ("wifi-connected", "pass"),
            ("wifi-reaches-gateway", "pass"),
        ],
    ),
    (
        "checks/base/60-modem.sh",
        &[("modem-seen", "pass"), ("modem-registered", "pass")],
    ),
    (
        "checks/base/70-bluetooth.sh",
        &[("bt-controller", "pass"), ("bt-powered", "pass")],
    ),
    (
        "checks/base/80-display-input.sh",
        &[
            ("panel-connected", "pass"),
            ("backlight", "pass"),
            ("touch-device", "pass"),
            ("vibrator", "pass"),
        ],
    ),
    (
        "checks/base/81-console-readable.sh",
        &[("console-readable", "pass")],
    ),
    (
        "checks/base/85-components.sh",
        &[
            ("nfc-device", "pass"),
            ("usb-role", "pass"),
            ("jack-detector", "fail"),
            ("reader-exposed", "any"),
            ("image-sensor", "pass"),
            ("usb-awake", "pass"),
        ],
    ),
    (
        "checks/base/87-sensors.sh",
        &[("motion-and-light", "pass"), ("proximity-reads", "pass")],
    ),
    ("checks/base/90-sleep.sh", &[("soc-sleeps", "pass")]),
    (
        "checks/base/92-suspend-irq.sh",
        &[("suspend-irq-quiet", "fail")],
    ),
    (
        "checks/base/93-awake.sh",
        &[
            ("awake-wakelock-held", "pass"),
            ("awake-service-active", "pass"),
        ],
    ),
    (
        "checks/base/89-day.sh",
        &[
            ("day-held", "skip"),
            ("day-memory", "skip"),
            ("day-temperature", "skip"),
            ("day-charger-online", "skip"),
            ("day-charge-level", "skip"),
            ("day-way-home", "skip"),
        ],
    ),
    (
        "checks/base/94-lab-pieces.sh",
        &[("piece-package-lpoco-health", "pass")],
    ),
    (
        "checks/base/95-test-layer.sh",
        &[("test-layer-quiet", "skip")],
    ),
    (
        "checks/base/96-composed-base.sh",
        &[("composed-base", "pass")],
    ),
    (
        "checks/base/97-root-says-up.sh",
        &[("root-says-up", "pass")],
    ),
    (
        "checks/base/98-boot-slot-mark.sh",
        &[("boot-slot-mark", "skip")],
    ),
    (
        "checks/base/99-restart-word.sh",
        &[("restart-word", "skip")],
    ),
    (
        "checks/shell/10-sound-output.sh",
        &[("default-output", "pass")],
    ),
    (
        "checks/telephony/10-mobile-data.sh",
        &[("mobile-data", "pass")],
    ),
];

/// What the phone's tools say. `%ROOT%` stands for the made-up root.
const TOOLS: &[(&str, &str)] = &[
    (
        "ip",
        r#"case "$*" in
*addr*) echo "    inet 192.0.2.10/24 brd 192.0.2.255 scope global wlx00005e005301" ;;
"-6 route") echo "default via 2001:db8::1 dev wwx00005e005303" ;;
route) echo "default via 192.0.2.1 dev wlx00005e005301 proto dhcp src 192.0.2.10" ;;
esac"#,
    ),
    (
        "ping",
        r#"echo "64 bytes from 192.0.2.1: icmp_seq=1"
echo "5 packets transmitted, 5 received, 0% packet loss"
echo "rtt min/avg/max/mdev = 1.1/2.2/3.3/0.4 ms""#,
    ),
    ("findmnt", "echo 192.0.2.5:/export/stand-in"),
    ("blockdev", "exit 1"),
    (
        "df",
        r#"echo "Filesystem 1024-blocks Used Available Capacity Mounted on"
echo "192.0.2.5:/export/stand-in 100000 50000 50000 50% /""#,
    ),
    (
        "mmcli",
        r#"case "$*" in
-L) echo "/org/freedesktop/ModemManager1/Modem/0 [stand-in] STANDIN0001" ;;
"-m any -K" | "-m 0 -K")
	echo "modem.generic.state : registered"
	echo "modem.generic.equipment-identifier : 000000000000000"
	echo "modem.3gpp.imei : 000000000000000"
	echo "modem.generic.own-numbers.value[1] : +12025550100"
	echo "modem.generic.access-technologies.value[1] : lte"
	echo "modem.generic.sim : /org/freedesktop/ModemManager1/SIM/0"
	echo "modem.generic.bearers.value[1] : /org/freedesktop/ModemManager1/Bearer/1" ;;
"-m 0")
	echo "  Status   |            state: registered"
	echo "  Numbers  |              own: +12025550100"
	echo "  Hardware |     equipment id: 000000000000000"
	echo "  SIM      | primary sim path: /org/freedesktop/ModemManager1/SIM/0" ;;
"-i 0 -K")
	echo "sim.properties.imsi : 001010000000000"
	echo "sim.properties.iccid : 8900000000000000000" ;;
"-b 1 -K")
	echo "bearer.status.connected : yes"
	echo "bearer.status.interface : wwx00005e005303"
	echo "bearer.properties.apn : stand-in.example"
	echo "bearer.ipv4-config.address : 192.0.2.20" ;;
esac"#,
    ),
    (
        "nmcli",
        r#"case "$*" in
*"DEVICE,TYPE device"*) echo "wwx00005e005303:gsm" ;;
*"SSID device wifi list"*) echo "stand-in-net" ;;
*"NAME,TYPE connection"*) echo "stand-in-net:802-11-wireless" ;;
esac"#,
    ),
    ("iw", "echo '\tssid stand-in-net'"),
    ("curl", "echo 100000 5000.000 0.100"),
    // `up check`, `mark-when-well check`, `shutdown-bound check`, `restart-word check` and `day check` are the
    // runner's own readings of the made-up phone; the rest is a data plan's answer
    (
        "lpoco-health",
        concat!(
            r#"case "$*" in "up check" | "mark-when-well check" | "shutdown-bound check" | "restart-word check" | "day check") LPOCO_HEALTH_ROOT=%ROOT% exec '"#,
            env!("CARGO_BIN_EXE_lpoco-health"),
            r#"' "$@" ;; esac
echo '{"month":"2026-12","used_bytes":1000,"over":false,"weekly":false,"download_bytes":100000}'"#
        ),
    ),
    (
        "bluetoothctl",
        r#"echo "Controller 00:00:5E:00:53:04 (public)"
echo "	Name: stand-in-phone"
echo "	Powered: yes""#,
    ),
    ("busctl", "echo b true"),
    ("monitor-sensor", "echo '    Proximity value changed: 0'"),
    ("pactl", "cat %ROOT%/sink"),
    ("su", "eval \"$3\""),
    ("stat", "echo somebody"),
    ("id", "echo 1000"),
    (
        "systemctl",
        r#"case "$*" in
--failed*)
	echo "wpa_supplicant@wlx00005e005301.service loaded failed failed"
	echo "netctl@stand-in-net.service loaded failed failed"
	echo "sys-subsystem-net-devices-wlx00005e005301.device loaded failed failed"
	echo "mnt-192.0.2.5.mount loaded failed failed"
	echo "made-up.service loaded failed failed" ;;
"is-active -q"*) exit 1 ;;
"is-active lpoco-mark.timer") echo inactive ;;
is-active*) echo active ;;
show*lpoco-up.service)
	echo "Result=success"
	echo "ExecMainStartTimestampMonotonic=31000000"
	echo "ExecMainExitTimestampMonotonic=31100000"
	echo "ExecMainStatus=0" ;;
esac"#,
    ),
    (
        "journalctl",
        r#"echo "[    1.000000] wlan0: associate with 00:00:5E:00:53:02 (SSID stand-in-net)"
echo "[    2.000000] remoteproc remoteproc0: crash detected in modem: fatal"
echo "[    3.000000] inet6 2001:db8::10 lease 192.0.2.10 androidboot.serialno=STANDIN0001"
echo "[    4.000000] WARNING: drivers/made-up.c:1 at made_up+0x0""#,
    ),
    ("dmesg", "journalctl"),
    ("modetest", "echo '31 30 connected DSI-1 62x110 1 30'"),
    ("stty", "echo 40 100"),
    ("dpkg-query", "echo lpoco-health 1.0 installed"),
    // the suspend check's one sleep: the phone wakes with its counters moved on
    (
        "sleep",
        r#"[ ! -f %ROOT%/proc/interrupts.next ] || { cp %ROOT%/proc/interrupts.next %ROOT%/proc/interrupts
echo 2 > %ROOT%/sys/power/suspend_stats/success
echo 2000 > %ROOT%/sys/class/rtc/rtc0/since_epoch; }"#,
    ),
];

/// The text tools a check may use, as the lab machine has them.
const HOST: [&str; 17] = [
    "sh", "awk", "sed", "grep", "head", "tail", "cut", "tr", "sort", "uniq", "cat", "ls", "wc",
    "date", "rm", "cp", "timeout",
];
const HOST_TOO: [&str; 4] = ["mkdir", "mktemp", "sha1sum", "chmod"];

const HEALTH_ENV: &str = "DEVICE='made-up'
SOUND_CARDS='made'
REMOTEPROCS='adsp:audio-speaker'
PIECE_FILES='%ROOT%/usr/local/made'
PIECE_PACKAGES='lpoco-health'
SUSPEND_IRQ_MAX='5'
SUSPEND_GUARD='true'
COMPOSED_KERNEL_MARK='-proven-'
";

/// A block of /proc/bus/input/devices: the first is a keyboard paired over Bluetooth, the phone's own follow.
const INPUTS: &str = "I: Bus=0005 Vendor=0000 Product=0000 Version=0000
N: Name=\"stand-in touch keyboard\"
U: Uniq=00:00:5e:00:53:07
B: FF=1

I: Bus=0000 Vendor=0000 Product=0000 Version=0000
N: Name=\"fts\"
B: EV=1b

I: Bus=0019 Vendor=0000 Product=0000 Version=0000
N: Name=\"vibrator\"
B: FF=1
";

struct Phone {
    root: PathBuf,
}

/// A phone that passed leaves nothing; a failing test's is kept to look at.
impl Drop for Phone {
    fn drop(&mut self) {
        if !std::thread::panicking() {
            let _ = fs::remove_dir_all(&self.root);
        }
    }
}

impl Phone {
    fn put(&self, rel: &str, text: &str) {
        let p = self.root.join(rel);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, text.replace("%ROOT%", &self.root.display().to_string())).unwrap();
    }

    /// A suite file's text, its paths moved under the made-up root.
    fn moved(&self, text: &str) -> String {
        let text = text.replace("${LPOCO_HEALTH_ROOT:-}", "");
        let paths = [
            "/usr/lib/lpoco-health/",
            "/usr/share/",
            "/sys/",
            "/proc/",
            "/etc/",
            "/var/",
            "/run/",
            "/dev/tty1",
        ];
        let root = self.root.display().to_string();
        let mut moved = String::new();
        let mut rest = text.as_str();
        while let Some(c) = rest.chars().next() {
            // one pass, so that /proc/sys/ is moved once
            let taken = match paths.iter().find(|p| rest.starts_with(**p)) {
                Some(path) => {
                    moved.push_str(&root);
                    path.len()
                }
                None => c.len_utf8(),
            };
            moved.push_str(&rest[..taken]);
            rest = &rest[taken..];
        }
        moved
    }

    fn new(name: &str) -> Phone {
        let root = std::env::temp_dir().join(format!("health-addr-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let phone = Phone { root };
        fs::create_dir_all(phone.root.join("bin")).unwrap();
        for tool in HOST.iter().chain(&HOST_TOO) {
            let path = std::env::split_paths(&std::env::var_os("PATH").unwrap())
                .map(|d| d.join(tool))
                .find(|p| p.is_file())
                .unwrap_or_else(|| panic!("{tool} is not on the host's PATH"));
            symlink(path, phone.root.join("bin").join(tool)).unwrap();
        }
        for (tool, does) in TOOLS {
            phone.put(&format!("bin/{tool}"), &format!("#!/bin/sh\n{does}\n"));
            let p = phone.root.join("bin").join(tool);
            fs::set_permissions(p, fs::Permissions::from_mode(0o755)).unwrap();
        }
        // the runner asks the phone's own systemctl by its full path
        fs::create_dir_all(phone.root.join("usr/bin")).unwrap();
        symlink(
            phone.root.join("bin/systemctl"),
            phone.root.join("usr/bin/systemctl"),
        )
        .unwrap();
        for (rel, text) in [
            ("etc/lpoco-health/health.env", HEALTH_ENV),
            (
                "etc/NetworkManager/system-connections/made.nmconnection",
                "[wifi]\nssid=stand-in-net\n",
            ),
            ("sink", "alsa_output.platform-sound.stereo\n"),
            ("usr/local/made", "a piece\n"),
            (
                "usr/share/osfact/composition",
                "kernel int/made/1\npart made run-1\n",
            ),
            ("var/lib/dpkg/status", "Package: lpoco-health\n"),
            ("var/tmp/.keep", ""),
            ("sys/class/net/wlx00005e005301/operstate", "up\n"),
            ("sys/class/net/wwx00005e005303/statistics/rx_bytes", "100\n"),
            ("sys/class/net/wwx00005e005303/statistics/tx_bytes", "100\n"),
            ("sys/class/bluetooth/hci0/type", "made\n"),
            ("sys/class/udc/made/state", "configured\n"),
            ("sys/power/wake_lock", "lpoco-awake\n"),
            ("sys/power/state", ""),
            ("sys/power/suspend_stats/success", "1\n"),
            ("sys/class/rtc/rtc0/wakealarm", ""),
            ("sys/class/rtc/rtc0/since_epoch", "1000\n"),
            ("sys/kernel/debug/qcom_stats/cxsd", "Count: 1\n"),
            ("sys/kernel/debug/qcom_stats/aosd", "Count: 0\n"),
            ("sys/class/remoteproc/remoteproc0/name", "adsp\n"),
            ("sys/class/remoteproc/remoteproc0/state", "running\n"),
            ("sys/class/drm/card0-DSI-1/status", "connected\n"),
            ("sys/class/backlight/made/brightness", "10\n"),
            ("sys/class/graphics/fbcon/rotate", "0\n"),
            ("sys/class/nfc/nfc0/name", "nfc0\n"),
            ("sys/class/usb_role/made-role-switch/role", "device\n"),
            ("sys/class/video4linux/v4l-subdev0/name", "imx\n"),
            ("sys/bus/iio/devices/iio:device0/name", "accel\n"),
            ("sys/bus/platform/devices/made/name", "made\n"),
            (
                "sys/firmware/devicetree/base/serial-number",
                "STANDIN0001\0",
            ),
            ("proc/bus/input/devices", INPUTS),
            ("proc/asound/cards", " 0 [made ]: made - made\n"),
            ("proc/interrupts", " 5: 10 GIC made-irq\n"),
            ("proc/interrupts.next", " 5: 30 GIC made-irq\n"),
            ("proc/1/comm", "init\n"),
            ("proc/uptime", "500.10 900.00\n"),
            (
                "etc/lpoco-health/up.env",
                "LEASE=/run/made/lease\nWELL=/usr/bin/true\n",
            ),
            ("run/made/lease", "1090\n"),
            ("proc/cmdline", "androidboot.serialno=STANDIN0001 quiet\n"),
            ("proc/sys/kernel/osrelease", "7.1.0-proven-1\n"),
            ("proc/sys/kernel/random/boot_id", "made-boot\n"),
        ] {
            phone.put(rel, text);
        }
        let lib = fs::read_to_string(format!("{SUITE}/lib.sh")).unwrap();
        phone.put("usr/lib/lpoco-health/lib.sh", &phone.moved(&lib));
        phone
    }

    /// Puts one suite file (or a made-up one) where the runner looks for it, its paths moved.
    fn install(&self, file: &str, text: &str) {
        let p = self.root.join("usr/lib/lpoco-health").join(file);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, self.moved(text)).unwrap();
    }

    /// One installed check run alone - nothing masks what it says but itself. A command with no stand-in fails.
    fn check(&self, file: &str) -> Vec<String> {
        let text = fs::read_to_string(self.root.join("usr/lib/lpoco-health").join(file)).unwrap();
        let missing = self.root.join("missing");
        let script = format!(
            "command_not_found_handle() {{ echo \"$1\" >> '{}'; return 127; }}\n{text}",
            missing.display()
        );
        let bash = std::env::split_paths(&std::env::var_os("PATH").unwrap())
            .map(|d| d.join("bash"))
            .find(|p| p.is_file())
            .expect("bash");
        let o = Command::new("timeout")
            .arg("60")
            .arg(bash)
            .args(["-c", &script])
            .env_clear()
            .env("PATH", self.root.join("bin"))
            .output()
            .unwrap();
        assert_eq!(
            fs::read_to_string(&missing).unwrap_or_default(),
            "",
            "{file} asks a command the made-up phone has no stand-in for"
        );
        String::from_utf8_lossy(&o.stdout)
            .lines()
            .map(str::to_string)
            .collect()
    }
}

fn suite_files() -> BTreeSet<String> {
    let mut files = BTreeSet::new();
    for dir in [
        "conditions",
        "checks/base",
        "checks/shell",
        "checks/telephony",
    ] {
        for entry in fs::read_dir(format!("{SUITE}/{dir}")).unwrap() {
            let name = entry.unwrap().file_name().to_string_lossy().into_owned();
            files.insert(format!("{dir}/{name}"));
        }
    }
    let dirs: BTreeSet<String> = fs::read_dir(format!("{SUITE}/checks"))
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(
        dirs,
        ["base", "shell", "telephony"].map(String::from).into(),
        "a layer of checks this test does not run"
    );
    files
}

/// One suite check on a fresh phone, after `change`.
fn check(name: &str, file: &str, change: impl Fn(&Phone)) -> Vec<String> {
    let phone = Phone::new(name);
    phone.install(
        file,
        &fs::read_to_string(format!("{SUITE}/{file}")).unwrap(),
    );
    change(&phone);
    phone.check(file)
}

fn line<'a>(said: &'a [String], test: &str) -> &'a str {
    said.iter()
        .find(|l| l.split(' ').nth(1) == Some(test))
        .unwrap_or_else(|| panic!("no line for {test} in {said:#?}"))
}

#[test]
fn every_check_of_the_suite_is_looked_at_here() {
    let looked: BTreeSet<String> = CHECKS.iter().map(|(f, _)| f.to_string()).collect();
    assert_eq!(
        suite_files(),
        looked,
        "a check of the suite has a row in CHECKS, its sources a stand-in in the made-up phone"
    );
}

#[test]
fn no_check_run_alone_writes_an_identity_it_read() {
    let mut leaks = Vec::new();
    for (i, (file, lines)) in CHECKS.iter().enumerate() {
        let said = check(&format!("alone{i}"), file, |_| {});
        for (test, outcome) in *lines {
            let found = line(&said, test);
            assert!(
                *outcome == "any" || found.starts_with(&format!("{outcome} ")),
                "{file}: {test} should be {outcome}: {found}"
            );
        }
        leaks.extend(
            said.iter()
                .filter(|l| !marks_in(l).is_empty())
                .map(|l| format!("{file}: {l}")),
        );
    }
    assert!(leaks.is_empty(), "identities written: {leaks:#?}");
}

/// The lines a phone with nothing to reach writes: no route, no SIM card, no declaration.
#[test]
fn where_there_is_nothing_to_reach_no_line_holds_an_identity() {
    let no_route = |p: &Phone| p.put("bin/ip", "#!/bin/sh\n");
    let wifi = check("no-route", "checks/base/50-wifi.sh", no_route);
    assert_eq!(
        line(&wifi, "wifi-reaches-gateway"),
        "skip wifi-reaches-gateway wifi no route through wlx (named after its address)"
    );
    let network = check("no-network", "conditions/20-network.sh", no_route);
    assert_eq!(
        network,
        ["no-network no default route: nothing to reach the internet with"]
    );
    let sim = check("no-sim", "conditions/10-modem.sh", |p| {
        p.put(
            "bin/mmcli",
            "#!/bin/sh\necho '/org/freedesktop/ModemManager1/Modem/0'\n\
             echo 'modem.generic.equipment-identifier : 000000000000000'\n\
             echo 'modem.generic.sim : --'\n",
        )
    });
    assert_eq!(sim, ["no-sim no SIM card"]);
    let declared = check("undeclared", "conditions/05-declaration.sh", |p| {
        fs::remove_file(p.root.join("etc/lpoco-health/health.env")).unwrap()
    });
    assert!(
        declared[0].starts_with("no-declaration not measured: no "),
        "{declared:?}"
    );
    let said = [wifi, network, sim, declared].concat();
    assert!(said.iter().all(|l| marks_in(l).is_empty()), "{said:#?}");
}

#[test]
fn a_check_that_writes_one_is_caught_here() {
    let phone = Phone::new("control");
    phone.install(
        "checks/base/99-leaks.sh",
        ". /usr/lib/lpoco-health/lib.sh\nsay leaks wifi pass \"$(ip -4 addr show x)\"\n",
    );
    let said = phone.check("checks/base/99-leaks.sh");
    assert_eq!(marks_in(&said[0]), ["00005e0053", "192.0.2."], "{said:?}");
}

#[test]
fn an_address_is_said_to_be_there_and_no_more() {
    let wifi = check("wifi", "checks/base/50-wifi.sh", |_| {});
    assert_eq!(
        wifi,
        [
            "pass wifi-interface wifi interface wlx (named after its address)",
            "pass wifi-connected wifi wlx (named after its address) up, with an IPv4 address",
            "pass wifi-reaches-gateway wifi one ping to the gateway of the default route through wlx (named after its address)",
        ]
    );
    let down = check("wifi-down", "checks/base/50-wifi.sh", |p| {
        p.put("sys/class/net/wlx00005e005301/operstate", "down\n");
    });
    assert_eq!(
        line(&down, "wifi-connected"),
        "fail wifi-connected wifi wlx (named after its address) down, with an IPv4 address"
    );
    let storage = check("storage", "checks/base/10-storage.sh", |_| {});
    assert_eq!(
        line(&storage, "root-fills-its-partition"),
        "skip root-fills-its-partition kernel the partition under / could not be measured"
    );
    let kernel = check("kernel", "checks/base/20-kernel.sh", |_| {});
    assert_eq!(
        line(&kernel, "no-failed-units"),
        "fail no-failed-units kernel failed: wpa_supplicant@.service netctl@.service *.device *.mount made-up.service"
    );
    let data = check("data", "checks/telephony/10-mobile-data.sh", |_| {});
    assert!(
        data[0].starts_with("pass mobile-data modem-data over wwx (named after its address) ("),
        "{data:?}"
    );
    let input = check("input", "checks/base/80-display-input.sh", |_| {});
    assert_eq!(
        line(&input, "touch-device"),
        "pass touch-device touchscreen \"fts\""
    );
    assert_eq!(
        line(&input, "vibrator"),
        "pass vibrator haptics \"vibrator\""
    );
}

#[test]
fn an_output_not_of_the_board_is_said_by_its_kind() {
    for (i, (sink, said)) in [
        (
            "bluez_output.00_00_5E_00_53_05.1",
            "pass default-output audio-speaker a Bluetooth output",
        ),
        (
            "alsa_output.usb-stand-in_STANDIN0001-00.analog-stereo",
            "pass default-output audio-speaker a USB output",
        ),
        (
            "raop_output.stand-in.local.192.0.2.30.7000",
            "pass default-output audio-speaker an output not of the board (name not said)",
        ),
        (
            "auto_null",
            "fail default-output audio-speaker the default output is a loopback or a dummy: auto_null",
        ),
        (
            "raop_output.stand-in.local.null",
            "fail default-output audio-speaker the default output is a loopback or a dummy: an output not of the board (name not said)",
        ),
        (
            "alsa_output.platform-sound.stereo",
            "pass default-output audio-speaker alsa_output.platform-sound.stereo",
        ),
    ]
    .iter()
    .enumerate()
    {
        let out = check(
            &format!("sink{i}"),
            "checks/shell/10-sound-output.sh",
            |p| p.put("sink", &format!("{sink}\n")),
        );
        assert_eq!(out, [*said], "{sink}");
    }
}
