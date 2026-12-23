//! The install run (item osfact-root-to-ram): from an install.toml osfact boots the image from RAM, waits for the
//! declared connection, pushes the root image compressed into RAM, checks its sha256 on the device, and enters it -
//! in that order, nothing written to the device; a failed step runs the declared way back and names itself.
//! The device here is a stand-in that keeps what it was told and hashes what it was sent (it is not a phone; the
//! phone's run is walleye's keeper's, witnessed). Plans: tests/fixtures/plans, whose values name their sources.

use image_install::install::{self, Device, Shell};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::process::Command;

fn plan_text(name: &str) -> String {
    let p = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/plans")
        .join(name);
    std::fs::read_to_string(&p).unwrap_or_else(|e| panic!("{}: {e}", p.display()))
}

fn hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// A work folder with a boot image and a root image of known bytes; the plan's files and sha256 point at them.
struct Work {
    dir: PathBuf,
    root_bytes: Vec<u8>,
}

impl Work {
    fn new(tag: &str) -> Work {
        let dir = std::env::temp_dir().join(format!("osfact-run-{tag}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("boot.img"), b"a boot image").unwrap();
        let root_bytes: Vec<u8> = (0..300_000u32).map(|i| (i % 253) as u8).collect();
        std::fs::write(dir.join("root.tar.gz"), &root_bytes).unwrap();
        Work { dir, root_bytes }
    }

    /// The fixture plan with its images' files in this folder and their real sha256.
    fn plan(&self, fixture: &str) -> install::Plan {
        self.plan_from(&plan_text(fixture))
    }

    /// A plan text (a fixture with values changed) with its images' files in this folder and their real sha256.
    fn plan_from(&self, text: &str) -> install::Plan {
        let boot = hex(b"a boot image");
        let text = text
            .replace(
                "file = \"boot.img\"",
                &format!("file = \"{}/boot.img\"", self.dir.display()),
            )
            .replace(
                "file = \"root.tar.gz\"",
                &format!("file = \"{}/root.tar.gz\"", self.dir.display()),
            )
            .replace(&"0".repeat(64), &boot)
            .replace(&"1".repeat(64), &hex(&self.root_bytes));
        install::read(&text).expect("the fixture reads")
    }
}

/// What the stand-in does wrong, if anything.
#[derive(Default)]
struct Faults {
    no_connection: bool,
    lose_the_link_while_sending: bool,
    flip_a_byte_in_transit: bool,
    back_never_answers: bool,
    no_root: bool,
    root_check_fails: bool,
    root_way_back_fails: bool,
    /// the reboot sent over ssh cuts the link: ssh ends 255
    ssh_reboot_cuts_the_link: bool,
    /// the ramdisk's shell is gone when the way back is sent from it
    ramdisk_way_back_fails: bool,
}

/// A stand-in device: it records every operation in order, keeps the bytes it was sent, and answers the
/// shell commands osfact runs the way a busybox would for these (sha256sum of what it holds, the status file).
struct Stand {
    ops: Vec<String>,
    faults: Faults,
    held: Vec<u8>,
    /// the ramdisk's init took the shell with it (a switch_root line was sent)
    shell_gone: bool,
}

impl Stand {
    fn new(faults: Faults) -> Stand {
        Stand {
            ops: Vec::new(),
            faults,
            held: Vec::new(),
            shell_gone: false,
        }
    }
    fn said(&self) -> String {
        self.ops.join("\n")
    }
    fn at(&self, needle: &str) -> usize {
        self.ops
            .iter()
            .position(|o| o.contains(needle))
            .unwrap_or_else(|| panic!("no op `{needle}` in:\n{}", self.said()))
    }
}

impl Device for Stand {
    fn boot(&mut self, file: &str) -> Result<(), String> {
        self.ops
            .push(format!("boot {}", file.rsplit('/').next().unwrap()));
        Ok(())
    }
    fn connect(&mut self, wait_s: u32) -> Result<(), String> {
        self.ops.push(format!("connect within {wait_s}"));
        if self.faults.no_connection {
            return Err("nothing answered".into());
        }
        Ok(())
    }
    fn shell(&mut self, command: &str, _wait_s: u32) -> Result<Shell, String> {
        if self.shell_gone {
            self.ops.push(format!("shell (closed) {command}"));
            return Err("the shell closed the connection".into());
        }
        if command.contains("switch_root") {
            self.shell_gone = true;
        }
        self.ops.push(format!("shell {command}"));
        if let Some(done) = run_as_sh_c(command, !self.faults.root_check_fails) {
            return Ok(done);
        }
        let text = if command.starts_with("sha256sum ") {
            format!(
                "{}  {}\n",
                hex(&self.held),
                command.trim_start_matches("sha256sum ")
            )
        } else if command.starts_with("cat ") && command.contains(".status") {
            "0\n".into()
        } else {
            String::new()
        };
        let status = i32::from(command.starts_with("mountpoint "));
        Ok(Shell { status, text })
    }
    fn send(&mut self, port: u16, file: &str, _wait_s: u32) -> Result<u64, String> {
        self.ops
            .push(format!("send {port} {}", file.rsplit('/').next().unwrap()));
        if self.faults.lose_the_link_while_sending {
            return Err("pushing: connection reset by peer".into());
        }
        self.held = std::fs::read(file).unwrap();
        if self.faults.flip_a_byte_in_transit {
            self.held[1000] ^= 0xff;
        }
        Ok(self.held.len() as u64)
    }
    fn way_back(&mut self, back: &install::WayBack) -> Result<(), String> {
        self.ops.push(format!("way back after {} s", back.wait));
        if self.faults.ramdisk_way_back_fails {
            return Err("the shell closed the connection".into());
        }
        Ok(())
    }
    fn back_on(&mut self, argv: &[String], wait_s: u32) -> Result<(), String> {
        self.ops
            .push(format!("back on {} within {wait_s}", argv.join(" ")));
        if self.faults.back_never_answers {
            return Err("it never ended with status 0".into());
        }
        Ok(())
    }
    fn connect_root(&mut self, wait_s: u32) -> Result<(), String> {
        self.ops.push(format!("connect_root within {wait_s}"));
        if self.faults.no_root {
            return Err("nothing answered on 22".into());
        }
        Ok(())
    }
    fn root_shell(&mut self, command: &str, _wait_s: u32) -> Result<Shell, String> {
        self.ops.push(format!("ssh {command}"));
        if command.contains("reboot") && self.faults.root_way_back_fails {
            return Err("ssh: connection refused".into());
        }
        if command.contains("reboot") && self.faults.ssh_reboot_cuts_the_link {
            return Ok(Shell {
                status: 255,
                text: String::new(),
            });
        }
        if let Some(done) = run_as_sh_c(command, !self.faults.root_check_fails) {
            return Ok(done);
        }
        Ok(Shell {
            status: 0,
            text: String::new(),
        })
    }
}

/// A line the device is told as `sh -c LINE` is run as written by the host's sh, so a `&&` really joins two commands;
/// the files of the device are not the host's, so `test` is the stand-in's own (it answers `files`: whether they are there).
fn run_as_sh_c(command: &str, files: bool) -> Option<Shell> {
    let words = shlex::split(command)?;
    let [sh, c, line] = words.as_slice() else {
        return None;
    };
    if sh != "sh" || c != "-c" {
        return None;
    }
    let answer = if files { "true" } else { "false" };
    let out = Command::new("sh")
        .args(["-c", &format!("test() {{ {answer}; }}; {line}")])
        .output()
        .expect("the host has sh");
    Some(Shell {
        status: out.status.code().unwrap_or(255),
        text: String::from_utf8_lossy(&out.stdout).into_owned(),
    })
}

fn run(plan: &install::Plan, stand: &mut Stand) -> Result<(), String> {
    install::run(plan, stand, &mut |_| {})
}

#[test]
fn install_boots_then_connects_then_pushes_then_checks_the_sum_then_enters_in_that_order() {
    let w = Work::new("order");
    let mut s = Stand::new(Faults::default());
    run(&w.plan("walleye-root-in-ram.toml"), &mut s)
        .unwrap_or_else(|e| panic!("{e}\n{}", s.said()));
    let order = [
        s.at("boot boot.img"),
        s.at("connect within 60"),
        s.at("shell ( nc -l -p 9001 > /tmp/root.tar.gz;"),
        s.at("send 9001 root.tar.gz"),
        s.at("shell sha256sum /tmp/root.tar.gz"),
        s.at("shell mount -t tmpfs -o size=400m tmpfs /mm"),
        s.at("gzip -dc /tmp/root.tar.gz | tar -x -C /mm"),
        s.at("chroot /mm /sbin/init"),
        s.at("shell sh -c 'test -e /mm/sbin/init'"),
    ];
    assert!(
        order.windows(2).all(|p| p[0] < p[1]),
        "out of order: {order:?}\n{}",
        s.said()
    );
    assert!(
        !s.said().contains("way back"),
        "a good run goes the way back:\n{}",
        s.said()
    );
}

#[test]
fn a_sha256_mismatch_on_the_device_runs_the_way_back_and_fails_naming_the_push() {
    let w = Work::new("mismatch");
    let mut s = Stand::new(Faults {
        flip_a_byte_in_transit: true,
        ..Faults::default()
    });
    let e = run(&w.plan("walleye-root-in-ram.toml"), &mut s).unwrap_err();
    assert!(
        e.contains("step 2") && e.contains("push root") && e.contains("sha256"),
        "{e}"
    );
    assert!(
        s.ops[s.ops.len() - 2].starts_with("way back after 240"),
        "the way back is not last:\n{}",
        s.said()
    );
    assert!(
        !s.said().contains("tmpfs") && !s.said().contains("chroot"),
        "a bad image was entered:\n{}",
        s.said()
    );
}

#[test]
fn a_lost_connection_while_pushing_runs_the_way_back_and_fails_naming_the_push() {
    let w = Work::new("lost");
    let mut s = Stand::new(Faults {
        lose_the_link_while_sending: true,
        ..Faults::default()
    });
    let e = run(&w.plan("walleye-root-in-ram.toml"), &mut s).unwrap_err();
    assert!(e.contains("step 2") && e.contains("push root"), "{e}");
    assert!(e.contains("connection reset"), "the cause is not said: {e}");
    assert!(
        s.ops[s.ops.len() - 2].starts_with("way back"),
        "{}",
        s.said()
    );
}

#[test]
fn no_connection_after_the_boot_runs_the_way_back_and_names_the_boot() {
    let w = Work::new("noconn");
    let mut s = Stand::new(Faults {
        no_connection: true,
        ..Faults::default()
    });
    let e = run(&w.plan("walleye-root-in-ram.toml"), &mut s).unwrap_err();
    assert!(e.contains("step 1") && e.contains("connection"), "{e}");
    assert!(
        s.ops[s.ops.len() - 2].starts_with("way back"),
        "{}",
        s.said()
    );
    assert!(!s.said().contains("send "), "{}", s.said());
}

#[test]
fn an_image_that_is_not_the_packed_one_is_never_sent() {
    let w = Work::new("hostsum");
    std::fs::write(w.dir.join("root.tar.gz"), b"changed after the pack").unwrap();
    let mut s = Stand::new(Faults::default());
    let e = run(&w.plan("walleye-root-in-ram.toml"), &mut s).unwrap_err();
    assert!(e.contains("step 2") && e.contains("sha256"), "{e}");
    assert!(!s.said().contains("send "), "{}", s.said());
    assert!(
        s.ops[s.ops.len() - 2].starts_with("way back"),
        "{}",
        s.said()
    );
}

#[test]
fn a_plan_that_enters_by_switch_root_and_declares_its_root_connection_reads() {
    install::read(&plan_text("walleye-switch-root.toml")).expect("the switch-root plan reads");
}

/// The switch-root fixture with one value changed (its refusal is the test).
fn switch_refused(from: &str, to: &str) -> String {
    let text = plan_text("walleye-switch-root.toml");
    assert!(text.contains(from), "the fixture no longer holds `{from}`");
    install::read(&text.replace(from, to))
        .err()
        .unwrap_or_else(|| panic!("`{to}` was not refused"))
}

#[test]
fn a_switch_root_plan_without_a_root_connection_is_refused_naming_it() {
    let text = plan_text("walleye-switch-root.toml");
    let (head, rest) = text.split_once("[install.root_connection]").unwrap();
    let (_, tail) = rest.split_once("[[install.image]]").unwrap();
    let e = install::read(&format!("{head}[[install.image]]{tail}"))
        .err()
        .expect("refused");
    assert!(
        e.contains("refuses") && e.contains("root_connection"),
        "{e}"
    );
}

#[test]
fn a_switch_root_plan_without_its_way_back_from_the_root_a_check_or_with_binds_is_refused() {
    let e = switch_refused("root_command = \"reboot\"\n", "");
    assert!(e.contains("root_command"), "{e}");
    let e = switch_refused("check = \"test -e /etc/alpine-release\"\n", "");
    assert!(e.contains("check"), "{e}");
    let e = switch_refused(
        "how = \"switch-root\"\n",
        "how = \"switch-root\"\nbinds = [\"proc\"]\n",
    );
    assert!(e.contains("binds"), "{e}");
}

#[test]
fn a_root_connection_or_a_root_command_with_no_switch_root_is_refused() {
    let with = |extra: &str| {
        plan_text("walleye-root-in-ram.toml").replace(
            "[[install.image]]\nname = \"boot\"",
            &format!("{extra}\n[[install.image]]\nname = \"boot\""),
        )
    };
    let e = install::read(&with(
        "[install.root_connection]\naddress = \"172.16.43.1\"\nport = 22\nuser = \"root\"\nkey = \"/k\"\nwait = 60\n",
    ))
    .err()
    .expect("refused");
    assert!(
        e.contains("root_connection") && e.contains("switch-root"),
        "{e}"
    );
    let text = plan_text("walleye-root-in-ram.toml")
        .replace("back_on = ", "root_command = \"reboot\"\nback_on = ");
    let e = install::read(&text).err().expect("refused");
    assert!(
        e.contains("root_command") && e.contains("switch-root"),
        "{e}"
    );
}

#[test]
fn a_step_after_a_switch_root_enter_and_an_ssh_value_that_reads_as_an_option_are_refused() {
    let e = switch_refused(
        "[install.way_back]",
        "[[install.step]]\ndo = \"push\"\nwrite = \"root\"\nvia = \"network\"\nport = 9002\nreceive = \"nc -l -p 9002\"\nto = \"/tmp/b\"\nwait = 5\n\n[install.way_back]",
    );
    assert!(e.contains("after") && e.contains("switch-root"), "{e}");
    for (from, to, named) in [
        ("user = \"root\"", "user = \"-oProxyCommand=id\"", "user"),
        (
            "address = \"172.16.43.1\"\nport = 22",
            "address = \"-x\"\nport = 22",
            "address",
        ),
        (
            "key = \"/run/osfact/test-image-key\"",
            "key = \"relative\"",
            "key",
        ),
        (
            "root_command = \"reboot\"",
            "root_command = \"re\\u0000boot\"",
            "root_command",
        ),
    ] {
        let e = switch_refused(from, to);
        assert!(e.contains("refuses") && e.contains(named), "{named}: {e}");
    }
}

#[test]
fn the_dry_run_lists_boot_push_enter_and_the_way_back_and_runs_nothing() {
    let plan =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/plans/walleye-root-in-ram.toml");
    let out = Command::new(env!("CARGO_BIN_EXE_image-install"))
        .args(["run", "now", "--dry-run", "--plan"])
        .arg(&plan)
        .output()
        .expect("image-install runs");
    let said = String::from_utf8_lossy(&out.stdout).to_string();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let at = |n: &str| said.find(n).unwrap_or_else(|| panic!("no `{n}`:\n{said}"));
    let order = [
        at("fastboot -s $WALLEYE_SERIAL boot boot.img"),
        at("wait for the connection 172.16.43.1:23"),
        at("push root.tar.gz to 172.16.43.1:9001"),
        at("enter root: chroot /mm /sbin/init"),
        at("way back: in the shell `sync; echo b > /proc/sysrq-trigger`"),
    ];
    assert!(order.windows(2).all(|p| p[0] < p[1]), "{said}");
    assert!(!said.contains("flash"), "{said}");
}

#[test]
fn a_plan_with_a_connection_and_a_fastboot_way_back_is_refused_at_read() {
    // after the boot the device is not in fastboot: a fastboot reboot would wait for ever (review of this item)
    let text = plan_text("walleye-root-in-ram.toml").replace(
        "via = \"shell\"\ndo = \"reboot\"",
        "via = \"fastboot\"\ndo = \"reboot\"",
    );
    let e = install::read(&text).err().expect("refused");
    assert!(e.contains("refuses") && e.contains("via shell"), "{e}");
}

#[test]
fn a_way_back_whose_back_on_never_answers_fails_after_the_bound_naming_it() {
    let w = Work::new("backnever");
    let mut s = Stand::new(Faults {
        lose_the_link_while_sending: true,
        back_never_answers: true,
        ..Faults::default()
    });
    let e = run(&w.plan("walleye-root-in-ram.toml"), &mut s).unwrap_err();
    assert!(e.contains("step 2") && e.contains("push root"), "{e}");
    assert!(
        e.contains("did not answer")
            && e.contains("adb -s {serial} get-state")
            && e.contains("240"),
        "the way back's end is not named: {e}"
    );
    assert!(!e.contains("the way back was run"), "{e}");
}

#[test]
fn a_way_back_whose_back_on_answers_is_said_to_have_worked() {
    let w = Work::new("backanswers");
    let mut s = Stand::new(Faults {
        lose_the_link_while_sending: true,
        ..Faults::default()
    });
    let e = run(&w.plan("walleye-root-in-ram.toml"), &mut s).unwrap_err();
    assert!(
        e.contains("the way back was run") && e.contains("answered"),
        "{e}"
    );
    assert!(
        s.ops
            .last()
            .unwrap()
            .starts_with("back on adb -s {serial} get-state within 240"),
        "the way back is not waited for last:\n{}",
        s.said()
    );
}

#[test]
fn a_plan_whose_shell_way_back_declares_no_back_on_is_refused_at_read() {
    let text = plan_text("walleye-root-in-ram.toml").replace(
        "back_on = [\"adb\", \"-s\", \"{serial}\", \"get-state\"]\n",
        "",
    );
    let e = install::read(&text).err().expect("refused");
    assert!(e.contains("refuses") && e.contains("back_on"), "{e}");
}

#[test]
fn an_empty_back_on_is_refused_at_read() {
    let text = plan_text("walleye-root-in-ram.toml").replace(
        "back_on = [\"adb\", \"-s\", \"{serial}\", \"get-state\"]",
        "back_on = []",
    );
    let e = install::read(&text).err().expect("refused");
    assert!(e.contains("refuses") && e.contains("back_on"), "{e}");
}

/// A value an author could write by mistake or by malice: a space, quotes, a semicolon, a command substitution.
const HOSTILE: &str = "/tmp/a b'c\";touch $(id) `id`.gz";

fn words(line: &str) -> Vec<String> {
    shlex::split(line).unwrap_or_else(|| panic!("not one shell line: {line}"))
}

#[test]
fn a_path_with_a_space_a_quote_a_semicolon_or_a_substitution_reaches_the_device_as_one_literal_word(
) {
    let w = Work::new("hostile-path");
    let root = "/m m;$(reboot)";
    let text = plan_text("walleye-root-in-ram.toml")
        .replace(
            "to = \"/tmp/root.tar.gz\"",
            &format!("to = {}", toml_str(HOSTILE)),
        )
        .replace("root = \"/mm\"", &format!("root = {}", toml_str(root)))
        .replace(
            "test -e /mm/sbin/init",
            &format!("test -e '{root}/sbin/init'"),
        );
    let mut s = Stand::new(Faults::default());
    let plan = w.plan_from(&text);
    run(&plan, &mut s).unwrap_or_else(|e| panic!("{e}\n{}", s.said()));
    let line = |start: &str| -> Vec<String> {
        let op = s
            .ops
            .iter()
            .filter_map(|o| o.strip_prefix("shell "))
            .find(|o| o.starts_with(start))
            .unwrap_or_else(|| panic!("no line `{start}`:\n{}", s.said()));
        words(op)
    };
    let status = format!("{HOSTILE}.status");
    assert_eq!(line("rm -f "), ["rm", "-f", &status, HOSTILE]);
    assert_eq!(line("mkdir "), ["mkdir", "-p", root]);
    assert_eq!(line("mountpoint "), ["mountpoint", "-q", root]);
    assert_eq!(line("sha256sum "), ["sha256sum", HOSTILE]);
    assert_eq!(
        line("mount -t"),
        ["mount", "-t", "tmpfs", "-o", "size=400m", "tmpfs", root]
    );
    let unpack = line("gzip ");
    assert_eq!(&unpack[..3], ["gzip", "-dc", HOSTILE], "{unpack:?}");
    assert_eq!(unpack.last().unwrap(), root);
    // the check is one shell line, handed whole to `sh -c` as one word (its own quoting is the shell's)
    assert_eq!(
        line("sh -c "),
        ["sh", "-c", &format!("test -e '{root}/sbin/init'")]
    );
}

#[test]
fn a_command_is_split_into_words_each_quoted_so_a_semicolon_in_it_is_an_argument() {
    let w = Work::new("hostile-command");
    let text = plan_text("walleye-root-in-ram.toml")
        .replace(
            "command = \"/sbin/init\"",
            "command = \"/sbin/init 'a b' ;touch /x $(id)\"",
        )
        .replace(
            "receive = \"nc -l -p 9001\"",
            "receive = \"nc -l -p 9001 ;reboot\"",
        );
    let mut s = Stand::new(Faults::default());
    let plan = w.plan_from(&text);
    run(&plan, &mut s).unwrap_or_else(|e| panic!("{e}\n{}", s.said()));
    let start = s.ops.iter().find(|o| o.contains("chroot")).unwrap();
    assert_eq!(
        words(start.strip_prefix("shell ").unwrap()),
        [
            "setsid",
            "chroot",
            "/mm",
            "/sbin/init",
            "a b",
            ";touch",
            "/x",
            "$(id)",
            ">",
            "/dev/null",
            "2>&1",
            "&"
        ],
        "{start}"
    );
    let recv = s.ops.iter().find(|o| o.contains("nc -l")).unwrap();
    assert!(recv.contains("';reboot'"), "{recv}");
}

#[test]
fn a_value_that_cannot_be_quoted_is_refused_at_read_naming_it() {
    for (from, to, named) in [
        ("to = \"/tmp/root.tar.gz\"", "to = \"/tmp/a\\nb\"", "to"),
        ("root = \"/mm\"", "root = \"/m\\u0000m\"", "root"),
        (
            "command = \"/sbin/init\"",
            "command = \"/sbin/init 'unclosed\"",
            "command",
        ),
        ("receive = \"nc -l -p 9001\"", "receive = \"\"", "receive"),
    ] {
        let e = install::read(&plan_text("walleye-root-in-ram.toml").replace(from, to))
            .err()
            .unwrap_or_else(|| panic!("{to} was not refused"));
        assert!(e.contains("refuses") && e.contains(named), "{named}: {e}");
    }
}

fn toml_str(v: &str) -> String {
    toml::Value::String(v.into()).to_string()
}

#[test]
fn the_receiver_the_status_poll_and_the_removal_quote_the_path_too() {
    // each of these lines was unparsed by the first proof (review): the receiver's redirect, `cat STATUS`, the second `rm -f`
    let w = Work::new("hostile-rest");
    let text = plan_text("walleye-root-in-ram.toml").replace(
        "to = \"/tmp/root.tar.gz\"",
        &format!("to = {}", toml_str(HOSTILE)),
    );
    let mut s = Stand::new(Faults::default());
    run(&w.plan_from(&text), &mut s).unwrap_or_else(|e| panic!("{e}\n{}", s.said()));
    let shell: Vec<Vec<String>> = s
        .ops
        .iter()
        .filter_map(|o| o.strip_prefix("shell "))
        .map(words)
        .collect();
    let status = format!("{HOSTILE}.status");
    // shlex::split does not know `;` as an operator: the line is compared as text, the paths quoted by the same rule
    let (q, qs) = (
        shlex::try_quote(HOSTILE).unwrap(),
        shlex::try_quote(&status).unwrap(),
    );
    let line = s
        .ops
        .iter()
        .find(|o| o.contains("nc -l"))
        .expect("the receiver line");
    assert_eq!(
        line,
        &format!("shell ( nc -l -p 9001 > {q}; echo $? > {qs} ) </dev/null > /dev/null 2>&1 &")
    );
    assert!(shell.iter().any(|w| w == &["cat", &status]), "{shell:?}");
    let removals: Vec<_> = shell.iter().filter(|w| w[0] == "rm").collect();
    assert_eq!(removals.len(), 2, "{removals:?}");
    assert_eq!(removals[1], &["rm", "-f", HOSTILE]);
}

#[test]
fn a_value_that_would_read_as_an_option_or_holds_a_control_character_is_refused_at_read() {
    for (from, to, named) in [
        ("to = \"/tmp/root.tar.gz\"", "to = \"-rf\"", "to"),
        ("root = \"/mm\"", "root = \"-p\"", "root"),
        ("to = \"/tmp/root.tar.gz\"", "to = \"/tmp/a\\u0003b\"", "to"),
        (
            "command = \"sync; echo b > /proc/sysrq-trigger\"",
            "command = \"sync\\u0004\"",
            "way_back",
        ),
        (
            "check = \"test -e /mm/sbin/init\"",
            "check = \"test -e /x 'unclosed\"",
            "check",
        ),
        ("\"get-state\"]", "\"get\\u0000state\"]", "back_on"),
    ] {
        let e = install::read(&plan_text("walleye-root-in-ram.toml").replace(from, to))
            .err()
            .unwrap_or_else(|| panic!("{to} was not refused"));
        assert!(e.contains("refuses") && e.contains(named), "{named}: {e}");
    }
}

#[test]
fn a_way_back_that_could_not_be_sent_is_still_confirmed_by_back_on() {
    struct SendFails(Stand);
    impl Device for SendFails {
        fn boot(&mut self, f: &str) -> Result<(), String> {
            self.0.boot(f)
        }
        fn connect(&mut self, w: u32) -> Result<(), String> {
            self.0.connect(w)
        }
        fn shell(&mut self, c: &str, w: u32) -> Result<Shell, String> {
            self.0.shell(c, w)
        }
        fn send(&mut self, p: u16, f: &str, w: u32) -> Result<u64, String> {
            self.0.send(p, f, w)
        }
        fn way_back(&mut self, _: &install::WayBack) -> Result<(), String> {
            Err("the shell closed".into())
        }
        fn back_on(&mut self, a: &[String], w: u32) -> Result<(), String> {
            self.0.back_on(a, w)
        }
    }
    let w = Work::new("sendfails");
    let mut d = SendFails(Stand::new(Faults {
        no_connection: true,
        ..Faults::default()
    }));
    let e = install::run(&w.plan("walleye-root-in-ram.toml"), &mut d, &mut |_| {}).unwrap_err();
    assert!(
        e.contains("sending the way back failed (the shell closed)") && e.contains("answered"),
        "{e}"
    );
    assert!(
        d.0.ops.last().unwrap().starts_with("back on "),
        "{}",
        d.0.said()
    );
}

// ---- the enter by switch-root (item osfact-enter-by-switch-root) ----

#[test]
fn a_switch_root_run_pushes_checks_the_sum_hands_over_and_checks_over_ssh_never_in_the_gone_shell()
{
    let w = Work::new("switch-order");
    let mut s = Stand::new(Faults::default());
    run(&w.plan("walleye-switch-root.toml"), &mut s)
        .unwrap_or_else(|e| panic!("{e}\n{}", s.said()));
    let order = [
        s.at("send 9001 root.tar.gz"),
        s.at("shell sha256sum /tmp/root.tar.gz"),
        s.at("shell mount -t tmpfs -o size=400m tmpfs /mm"),
        s.at("gzip -dc /tmp/root.tar.gz | tar -x -C /mm"),
        s.at("shell switch_root /mm /sbin/init"),
        s.at("connect_root within 60"),
        s.at("ssh sh -c 'test -e /etc/alpine-release'"),
    ];
    assert!(
        order.windows(2).all(|p| p[0] < p[1]),
        "{order:?}\n{}",
        s.said()
    );
    assert!(
        !s.said().contains("(closed)"),
        "the gone shell was used:\n{}",
        s.said()
    );
    assert!(!s.said().contains("chroot"), "{}", s.said());
    assert!(!s.said().contains("way back"), "{}", s.said());
}

#[test]
fn a_sha256_mismatch_never_hands_a_switch_root_plan_over() {
    let w = Work::new("switch-mismatch");
    let mut s = Stand::new(Faults {
        flip_a_byte_in_transit: true,
        ..Faults::default()
    });
    let e = run(&w.plan("walleye-switch-root.toml"), &mut s).unwrap_err();
    assert!(e.contains("push root") && e.contains("sha256"), "{e}");
    assert!(!s.said().contains("switch_root"), "{}", s.said());
    // not handed over: the way back is the ramdisk shell's, not ssh
    assert!(!s.said().contains("ssh "), "{}", s.said());
    assert!(s.said().contains("way back after 240"), "{}", s.said());
}

#[test]
fn a_root_whose_sshd_never_answers_goes_back_through_the_root_then_is_confirmed_naming_the_step() {
    let w = Work::new("switch-no-ssh");
    let mut s = Stand::new(Faults {
        no_root: true,
        ..Faults::default()
    });
    let e = run(&w.plan("walleye-switch-root.toml"), &mut s).unwrap_err();
    assert!(
        e.contains("step 3") && e.contains("enter root") && e.contains("sshd"),
        "{e}"
    );
    assert!(e.contains("answered: the device is back"), "{e}");
    assert!(s.at("ssh reboot") < s.at("back on "), "{}", s.said());
    assert!(
        !s.said().contains("way back after"),
        "ssh did not take the way back:\n{}",
        s.said()
    );
}

#[test]
fn a_check_that_never_holds_over_ssh_runs_the_way_back_over_ssh() {
    let w = Work::new("switch-check");
    let text = plan_text("walleye-switch-root.toml").replace(
        "check = \"test -e /etc/alpine-release\"",
        "check = \"test -e /etc/alpine-release\"\ncheck_wait = 1",
    );
    let mut s = Stand::new(Faults {
        root_check_fails: true,
        ..Faults::default()
    });
    let e = run(&w.plan_from(&text), &mut s).unwrap_err();
    assert!(e.contains("the check") && e.contains("did not hold"), "{e}");
    assert!(s.at("ssh reboot") < s.at("back on "), "{}", s.said());
}

#[test]
fn a_way_back_over_ssh_that_is_refused_falls_back_to_the_ramdisk_shell_and_is_still_confirmed() {
    let w = Work::new("switch-fallback");
    let mut s = Stand::new(Faults {
        no_root: true,
        root_way_back_fails: true,
        ..Faults::default()
    });
    let e = run(&w.plan("walleye-switch-root.toml"), &mut s).unwrap_err();
    assert!(
        s.said().contains("ssh reboot") && s.said().contains("way back after 240"),
        "{}",
        s.said()
    );
    assert!(e.contains("answered"), "{e}");
}

#[test]
fn the_dry_run_of_a_switch_root_plan_says_the_handover_and_that_the_check_goes_over_ssh() {
    let plan =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/plans/walleye-switch-root.toml");
    let out = Command::new(env!("CARGO_BIN_EXE_image-install"))
        .args(["run", "now", "--dry-run", "--plan"])
        .arg(&plan)
        .output()
        .expect("image-install runs");
    let said = String::from_utf8_lossy(&out.stdout).to_string();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let at = |n: &str| said.find(n).unwrap_or_else(|| panic!("no `{n}`:\n{said}"));
    let order = [
        at("enter root: switch-root /mm /sbin/init"),
        at("on the device: switch_root /mm /sbin/init"),
        at("wait for the root's sshd at root@172.16.43.1:22"),
        at("over ssh to root@172.16.43.1:22: sh -c 'test -e /etc/alpine-release'"),
        at("way back once the root has taken over: over ssh to root@172.16.43.1:22 `reboot`"),
    ];
    assert!(order.windows(2).all(|p| p[0] < p[1]), "{said}");
}

#[test]
fn the_hosts_ssh_gets_the_declared_key_port_and_destination_as_argv_with_the_command_last() {
    let plan = install::read(&plan_text("walleye-switch-root.toml")).unwrap();
    let rc = plan.install.root_connection.unwrap();
    let args = image_install::device::ssh_args(&rc, "test -e /x");
    let at = args.iter().position(|a| a == "-i").unwrap();
    assert_eq!(
        &args[at..at + 4],
        ["-i", "/run/osfact/test-image-key", "-p", "22"]
    );
    assert_eq!(
        &args[..2],
        ["-F", "/dev/null"],
        "the user's ssh config is never read"
    );
    assert_eq!(
        &args[args.len() - 3..],
        ["--", "root@172.16.43.1", "test -e /x"]
    );
    assert!(args.contains(&"BatchMode=yes".to_string()));
}

#[test]
fn a_handover_whose_answer_is_lost_to_the_dying_shell_still_goes_on_to_the_root() {
    // the line that runs switch_root can lose its end marker to the handover itself (review: finding 1)
    struct Dies(Stand);
    impl Device for Dies {
        fn boot(&mut self, f: &str) -> Result<(), String> {
            self.0.boot(f)
        }
        fn connect(&mut self, w: u32) -> Result<(), String> {
            self.0.connect(w)
        }
        fn shell(&mut self, c: &str, w: u32) -> Result<Shell, String> {
            let r = self.0.shell(c, w);
            if c.contains("switch_root") {
                return Err("the shell closed the connection".into());
            }
            r
        }
        fn send(&mut self, p: u16, f: &str, w: u32) -> Result<u64, String> {
            self.0.send(p, f, w)
        }
        fn way_back(&mut self, b: &install::WayBack) -> Result<(), String> {
            self.0.way_back(b)
        }
        fn back_on(&mut self, a: &[String], w: u32) -> Result<(), String> {
            self.0.back_on(a, w)
        }
        fn connect_root(&mut self, w: u32) -> Result<(), String> {
            self.0.connect_root(w)
        }
        fn root_shell(&mut self, c: &str, w: u32) -> Result<Shell, String> {
            self.0.root_shell(c, w)
        }
    }
    let w = Work::new("switch-lost-answer");
    let mut d = Dies(Stand::new(Faults::default()));
    install::run(&w.plan("walleye-switch-root.toml"), &mut d, &mut |_| {})
        .unwrap_or_else(|e| panic!("{e}\n{}", d.0.said()));
    assert!(
        d.0.said()
            .contains("ssh sh -c 'test -e /etc/alpine-release'"),
        "{}",
        d.0.said()
    );
    // and where the root never answers either, the error says the line's own answer was lost, and how
    let faults = Faults {
        no_root: true,
        ..Faults::default()
    };
    let mut d = Dies(Stand::new(faults));
    let why = install::run(&w.plan("walleye-switch-root.toml"), &mut d, &mut |_| {})
        .expect_err("the run went on with no root");
    assert!(
        why.contains("did not answer after the handover")
            && why.contains(
                "`switch_root /mm /sbin/init` gave no answer of its own: the shell closed the connection"
            ),
        "{why}"
    );
}

#[test]
fn an_ssh_way_back_that_ends_with_a_status_is_sent_from_the_ramdisk_shell_too() {
    // ssh says 255 for a refused connection and for a reboot that cut the link alike: both are sent again
    struct Ssh255(Stand);
    impl Device for Ssh255 {
        fn boot(&mut self, f: &str) -> Result<(), String> {
            self.0.boot(f)
        }
        fn connect(&mut self, w: u32) -> Result<(), String> {
            self.0.connect(w)
        }
        fn shell(&mut self, c: &str, w: u32) -> Result<Shell, String> {
            self.0.shell(c, w)
        }
        fn send(&mut self, p: u16, f: &str, w: u32) -> Result<u64, String> {
            self.0.send(p, f, w)
        }
        fn way_back(&mut self, b: &install::WayBack) -> Result<(), String> {
            self.0.way_back(b)
        }
        fn back_on(&mut self, a: &[String], w: u32) -> Result<(), String> {
            self.0.back_on(a, w)
        }
        fn connect_root(&mut self, w: u32) -> Result<(), String> {
            self.0.connect_root(w)
        }
        fn root_shell(&mut self, c: &str, w: u32) -> Result<Shell, String> {
            self.0.root_shell(c, w)?;
            Ok(Shell {
                status: 255,
                text: String::new(),
            })
        }
    }
    let w = Work::new("switch-255");
    let mut d = Ssh255(Stand::new(Faults {
        no_root: true,
        ..Faults::default()
    }));
    install::run(&w.plan("walleye-switch-root.toml"), &mut d, &mut |_| {}).unwrap_err();
    assert!(
        d.0.said().contains("ssh reboot") && d.0.said().contains("way back after 240"),
        "{}",
        d.0.said()
    );
}

// ---- the way back after a good run (item osfact-way-back-after-success) ----
// Source of the two words: the item's note (a real install stays in the root; a test run returns), walleye's keeper's
// run 2026-11-30 (google-walleye-lab #1528), where the phone stayed in the switch-root after a good install.

/// The switch-root fixture with `after = ...` added under `[install]` (None: as the fixture is).
fn switch_plan_after(w: &Work, after: Option<&str>) -> install::Plan {
    let text = plan_text("walleye-switch-root.toml");
    let text = match after {
        Some(a) => text.replacen(
            "serial_env = \"WALLEYE_SERIAL\"\n",
            &format!("serial_env = \"WALLEYE_SERIAL\"\nafter = \"{a}\"\n"),
            1,
        ),
        None => text,
    };
    w.plan_from(&text)
}

#[test]
fn a_plan_that_asks_for_the_way_back_after_success_runs_it_over_the_root_connection_and_confirms_back_on(
) {
    let w = Work::new("after-back");
    let mut s = Stand::new(Faults::default());
    let mut said = Vec::new();
    install::run(&switch_plan_after(&w, Some("way-back")), &mut s, &mut |l| {
        said.push(l.to_string())
    })
    .unwrap_or_else(|e| panic!("{e}\n{}", s.said()));
    let check = s.at("ssh sh -c 'test -e");
    let back = s.at("ssh reboot");
    let confirmed = s.at("back on adb");
    assert!(check < back && back < confirmed, "{}", s.said());
    assert!(
        s.said()
            .contains("back on adb -s {serial} get-state within 240"),
        "{}",
        s.said()
    );
    assert!(
        said.last()
            .is_some_and(|l| l.contains("way back") && l.contains("back")),
        "the report does not say the phone went back: {said:?}"
    );
}

#[test]
fn a_plan_that_stays_leaves_the_root_running_and_says_so_in_its_report() {
    let w = Work::new("after-stay");
    for after in [None, Some("stay")] {
        let mut s = Stand::new(Faults::default());
        let mut said = Vec::new();
        install::run(&switch_plan_after(&w, after), &mut s, &mut |l| {
            said.push(l.to_string())
        })
        .unwrap_or_else(|e| panic!("{e}\n{}", s.said()));
        assert!(
            !s.said().contains("ssh reboot") && !s.said().contains("back on"),
            "{}",
            s.said()
        );
        assert!(
            said.last().is_some_and(|l| l.contains("stays in the root")),
            "{after:?}: the report does not say the root stays: {said:?}"
        );
    }
}

#[test]
fn a_way_back_after_success_that_is_not_confirmed_fails_the_run_naming_it() {
    let w = Work::new("after-unconfirmed");
    let mut s = Stand::new(Faults {
        back_never_answers: true,
        ..Faults::default()
    });
    let e = install::run(
        &switch_plan_after(&w, Some("way-back")),
        &mut s,
        &mut |_| {},
    )
    .unwrap_err();
    assert!(
        e.contains("way back") && e.contains("get-state") && e.contains("did not answer"),
        "{e}"
    );
}

#[test]
fn an_unknown_word_for_after_is_refused() {
    let text = plan_text("walleye-switch-root.toml").replacen(
        "serial_env = \"WALLEYE_SERIAL\"\n",
        "serial_env = \"WALLEYE_SERIAL\"\nafter = \"later\"\n",
        1,
    );
    assert!(install::read(&text).is_err());
}

#[test]
fn a_reboot_that_cuts_the_link_after_a_good_run_is_confirmed_by_back_on_whatever_the_send_said() {
    // ssh ends 255 when the reboot cuts the link and the ramdisk's shell is gone after a switch-root: the send
    // reports failure but the phone is restarting, so back_on decides (the same as after a failed step)
    let w = Work::new("after-255");
    let mut s = Stand::new(Faults {
        ssh_reboot_cuts_the_link: true,
        ramdisk_way_back_fails: true,
        ..Faults::default()
    });
    install::run(
        &switch_plan_after(&w, Some("way-back")),
        &mut s,
        &mut |_| {},
    )
    .unwrap_or_else(|e| panic!("{e}\n{}", s.said()));
    assert!(s.said().contains("back on adb"), "{}", s.said());
}

#[test]
fn a_plan_that_enters_in_the_ramdisk_and_asks_for_the_way_back_sends_it_from_the_ramdisk_shell() {
    let w = Work::new("after-ramdisk");
    let text = plan_text("walleye-root-in-ram.toml").replacen(
        "serial_env = \"WALLEYE_SERIAL\"\n",
        "serial_env = \"WALLEYE_SERIAL\"\nafter = \"way-back\"\n",
        1,
    );
    let mut s = Stand::new(Faults::default());
    install::run(&w.plan_from(&text), &mut s, &mut |_| {})
        .unwrap_or_else(|e| panic!("{e}\n{}", s.said()));
    assert!(s.at("way back after") < s.at("back on"), "{}", s.said());
    assert!(!s.said().contains("ssh reboot"), "{}", s.said());
}

#[test]
fn a_plan_that_goes_back_after_a_good_run_by_fastboot_is_refused_at_read() {
    // a good boot-only run has left fastboot: the reboot would fail (review of osfact-pack-declares-after)
    let text =
        plan_text("walleye-ram.toml").replace("[install]\n", "[install]\nafter = \"way-back\"\n");
    assert!(
        text.contains("after = \"way-back\""),
        "the fixture's [install] moved"
    );
    let e = install::read(&text).err().expect("refused");
    assert!(
        e.contains("after = way-back") && e.contains("via shell"),
        "{e}"
    );
}

/// Item osfact-check-form-is-said. The form is one shell line, run by `sh -c` on the device (as the way back's
/// `command` and `root_command` already are); the sources of the choice are research row
/// osfact-check-form-is-said-look-around (systemd's ExecStart is words without a shell, Docker's CMD has an exec
/// form and a shell form that is run by `/bin/sh -c`; ours says its one form in the schema).
const DEVICE: &str = include_str!("fixtures/google-walleye/device.toml");

/// device.toml's check changed to LINE (the text between the quotes of a TOML string), packed to the plan and read back, as a lab does it.
fn plan_with_check_from_device_toml(line: &str) -> Result<install::Plan, String> {
    let want = "check = \"test -e /mm/sbin/init\"";
    assert!(DEVICE.contains(want), "the fixture's [install.root] moved");
    let declaration = DEVICE.replace(want, &format!("check = \"{line}\"\ncheck_wait = 1"));
    let packed = image_install::plan::Images {
        rootfs: ("rootfs.img".into(), "2".repeat(64)),
        boot: ("boot.img".into(), "0".repeat(64)),
        root: ("root.tar.gz".into(), "1".repeat(64)),
    };
    let text = image_install::plan::plan_text(&declaration, &packed)?;
    let w = Work::new("form");
    let text = text
        .replace("boot.img", &format!("{}/boot.img", w.dir.display()))
        .replace("root.tar.gz", &format!("{}/root.tar.gz", w.dir.display()))
        .replace(&"0".repeat(64), &hex(b"a boot image"))
        .replace(&"1".repeat(64), &hex(&w.root_bytes));
    install::read(&text)
}

#[test]
fn a_check_with_and_declared_in_device_toml_runs_as_written_on_the_stand_in() {
    let plan = plan_with_check_from_device_toml("true && test -e /mm/sbin/init").unwrap();
    let mut s = Stand::new(Faults::default());
    run(&plan, &mut s).unwrap_or_else(|e| panic!("{e}\n{}", s.said()));

    // the second command of the line decides: the run fails naming the enter, and goes the way back
    let plan = plan_with_check_from_device_toml("true && test -e /mm/sbin/init").unwrap();
    let mut s = Stand::new(Faults {
        root_check_fails: true,
        ..Faults::default()
    });
    let e = run(&plan, &mut s).unwrap_err();
    assert!(e.contains("check"), "{e}\n{}", s.said());

    // the first command of the line decides too: `&&` is shell syntax, not a word handed to `true`
    let plan = plan_with_check_from_device_toml("false && true").unwrap();
    let mut s = Stand::new(Faults::default());
    let e = run(&plan, &mut s).unwrap_err();
    assert!(e.contains("check"), "{e}\n{}", s.said());
}

#[test]
fn a_check_that_is_not_one_shell_line_is_refused_at_read_naming_it() {
    for line in ["", "test -e /x 'unclosed", "true\\nfalse", "true\\u0003"] {
        let e = plan_with_check_from_device_toml(line)
            .err()
            .unwrap_or_else(|| panic!("{line:?} was not refused"));
        assert!(
            e.contains("check") && e.contains("one shell line"),
            "{line:?}: {e}"
        );
    }
}
