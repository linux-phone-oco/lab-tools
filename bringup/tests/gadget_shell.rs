//! `[boot.gadget] shell`: not declared, the bring-up init offers its two root shells (telnet and the serial gadget)
//! as before the key; `false`, it starts neither. That the port then refuses on a running init is
//! tests/root_qemu.rs.

use std::fs;
use std::path::PathBuf;
use std::process::{Command, Output};

/// A device and the init `lpoco-bringup` of the commit before the key made from it (origin/main 16d74afe).
struct Golden {
    name: &'static str,
    device: &'static str,
    net: &'static str,
    init: &'static str,
}

const PLAIN: Golden = Golden {
    name: "plain",
    device: include_str!("fixtures/gadget-shell/plain.toml"),
    net: "42",
    init: include_str!("fixtures/gadget-shell/plain.init"),
};

const GOLDEN: [Golden; 3] = [
    PLAIN,
    Golden {
        name: "hand-over",
        device: include_str!("fixtures/gadget-shell/hand-over.toml"),
        net: "43",
        init: include_str!("fixtures/gadget-shell/hand-over.init"),
    },
    Golden {
        name: "ffs",
        device: include_str!("fixtures/gadget-shell/ffs.toml"),
        net: "42",
        init: include_str!("fixtures/gadget-shell/ffs.init"),
    },
];

/// init.sh's telnet shell, and what stands in its place with `shell = false`.
const TELNET: &str = "telnetd -l /bin/sh -b 172.16.42.1\nsay \"telnetd on 172.16.42.1:23\"\n";
const NO_TELNET: &str = "# [boot.gadget] shell = false: no telnet and no shell on the serial port\nexport SELFTEST_TELNET=SELFTEST-telnet-refuses\n";

/// The shell on the kernel's ACM console.
const SERIAL: &str = "if [ -c /dev/ttyGS0 ]; then
    ( while :; do setsid sh -c 'exec sh </dev/ttyGS0 >/dev/ttyGS0 2>&1'; sleep 1; done ) &
";

fn folder(name: &str) -> PathBuf {
    let d = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("gadget-shell-{name}"));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    d
}

fn run_init(name: &str, device: &str, net: &str) -> Output {
    let d = folder(name);
    fs::write(d.join("device.toml"), device).unwrap();
    Command::new(env!("CARGO_BIN_EXE_lpoco-bringup"))
        .args(["initramfs", "init", "--net", net, "--device"])
        .arg(d.join("device.toml"))
        .output()
        .unwrap()
}

fn init(name: &str, device: &str, net: &str) -> String {
    let o = run_init(name, device, net);
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    String::from_utf8(o.stdout).unwrap()
}

/// `device` with `shell = VALUE` in its `[boot.gadget]`.
fn with_shell(device: &str, value: bool) -> String {
    let table = "[boot.gadget]\n";
    assert!(device.contains(table), "{device}");
    device.replacen(table, &format!("{table}shell = {value}\n"), 1)
}

#[test]
fn without_the_key_or_with_true_the_init_is_the_one_from_before_it_byte_for_byte() {
    for golden in &GOLDEN {
        let name = golden.name;
        let absent = init(&format!("{name}-absent"), golden.device, golden.net);
        assert_eq!(absent, golden.init, "{name}");
        let said = with_shell(golden.device, true);
        let yes = init(&format!("{name}-true"), &said, golden.net);
        assert_eq!(yes, golden.init, "{name}: shell = true");
    }
}

#[test]
fn with_false_the_init_is_the_same_less_its_two_shells() {
    let made = init("plain-false", &with_shell(PLAIN.device, false), PLAIN.net);
    let serial_at = PLAIN.init.find(SERIAL).expect("the golden's serial shell");
    let serial = &PLAIN.init[serial_at..serial_at + SERIAL.len() + "fi\n".len()];
    assert!(PLAIN.init.contains(TELNET));
    let expected = PLAIN.init.replace(TELNET, NO_TELNET).replace(serial, "");
    assert_eq!(made, expected);
}

/// Nothing starts a telnet daemon or a getty, and nothing is run on the gadget's tty.
fn starts_no_shell(init: &str) {
    for line in init.lines().map(str::trim_start) {
        assert!(
            !line.starts_with("telnetd") && !line.starts_with("getty") && !line.contains("getty "),
            "{line}"
        );
        assert!(
            !line.contains("</dev/ttyGS") && !line.contains(">/dev/ttyGS"),
            "{line}"
        );
    }
}

#[test]
fn with_false_neither_a_hand_over_nor_a_window_brings_a_shell_back() {
    for golden in [&GOLDEN[0], &GOLDEN[1]] {
        let name = golden.name;
        // the golden does start them: the check below would see it
        let before = std::panic::catch_unwind(|| starts_no_shell(golden.init));
        assert!(before.is_err(), "{name}: the check sees no shell");
        let device = with_shell(golden.device, false);
        let made = init(&format!("{name}-none"), &device, golden.net);
        starts_no_shell(&made);
        // the gadget, its network and its DHCP server stay
        for kept in ["functions/acm.usb0", "functions/ecm.usb0", "udhcpd -S"] {
            assert!(made.contains(kept), "{name}: no {kept}:\n{made}");
        }
    }
}

/// The FunctionFS helper is itself the shell on the serial gadget, and it is what binds the gadget: without it
/// there is no cable at all, with it there is a shell.
#[test]
fn false_with_an_ffs_console_is_refused_in_words() {
    let device = with_shell(GOLDEN[2].device, false);
    let o = run_init("ffs-false", &device, "42");
    let e = String::from_utf8_lossy(&o.stderr);
    assert!(!o.status.success(), "accepted");
    assert!(
        e.contains("shell = false") && e.contains("console = \"ffs\"") && e.contains("ffs-acm"),
        "{e}"
    );
}

/// selftest.sh's lines that ask telnet's port, as `initramfs files` writes them: run with a stand-in `nc` that says
/// `said` and ends `status`, and with what the init says in SELFTEST_TELNET. Whether they pass.
fn port_check(name: &str, told: Option<&str>, status: u8, said: &str) -> bool {
    let d = folder(name);
    let o = Command::new(env!("CARGO_BIN_EXE_lpoco-bringup"))
        .args(["initramfs", "files", "--out"])
        .arg(&d)
        .current_dir(&d)
        .output()
        .unwrap();
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    let selftest = fs::read_to_string(d.join("selftest.sh")).unwrap();
    let from = selftest.find("\nR=$(").expect("the port is asked") + 1;
    let to = from + selftest[from..].find("\nconsole_check").expect("then");
    let stand_ins = format!(
        "fail() {{ exit 1; }}\nsleep() {{ :; }}\n\
         INNS() {{ cat >/dev/null; echo '{said}'; return {status}; }}\n"
    );
    let mut c = Command::new("sh");
    c.args(["-c", &format!("{stand_ins}{}", &selftest[from..to])])
        .env_remove("SELFTEST_TELNET");
    if let Some(told) = told {
        c.env("SELFTEST_TELNET", told);
    }
    c.output().unwrap().status.success()
}

#[test]
fn the_selftest_asks_the_port_to_answer_or_to_refuse_as_the_init_says() {
    let answer = "SELFTEST-telnet-says-42";
    let refuses = Some("SELFTEST-telnet-refuses");
    // with its shells: the sum answered, and neither silence nor a refusal
    assert!(port_check("answers", None, 0, answer));
    // an answer counts however nc ends after it
    assert!(port_check("answers-then-fails", None, 1, answer));
    assert!(!port_check("silent", None, 0, ""));
    assert!(!port_check("refused", None, 1, ""));
    // without them: a refusal, and neither an open port nor a shell
    assert!(port_check("none-refused", refuses, 1, ""));
    assert!(!port_check("none-open", refuses, 0, ""));
    assert!(!port_check("none-answers", refuses, 0, answer));
    assert!(!port_check("none-answers-then-fails", refuses, 1, answer));
}

/// The words of the manifest's reader, not the init's: a value that is not a boolean is no `shell`.
#[test]
fn a_shell_that_is_not_true_or_false_is_refused() {
    let device = PLAIN
        .device
        .replacen("[boot.gadget]\n", "[boot.gadget]\nshell = \"no\"\n", 1);
    let o = run_init("word", &device, "42");
    assert!(!o.status.success(), "accepted");
    let e = String::from_utf8_lossy(&o.stderr);
    assert!(e.contains("shell"), "{e}");
}
