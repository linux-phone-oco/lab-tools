//! `[boot.root]`: a default boot enters the root of ours on a partition - found by lpoco-root-finder, set read-only,
//! mounted `ro,noload` under a tmpfs overlay - and where anything says no, goes to the bootloader by the word. Held
//! here, everywhere: what is refused, and the init's own steps run with stand-ins. The bytes of the partition, and
//! the entry itself, are tests/root_qemu.rs.

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const DEVICE: &str = include_str!("fixtures/start/device.toml");

const KEYS: [(&str, &str); 6] = [
    ("partlabel", "\"userdata\""),
    ("ext4_label", "\"lpoco-root\""),
    ("path", "\"/mm\""),
    ("command", "\"/sbin/init\""),
    ("listen_wait", "45"),
    ("port", "9003"),
];

/// `[boot.root]`, `key` given `value` instead of its own; no value leaves it out.
fn table(changed: &[(&str, Option<&str>)]) -> String {
    let mut table = String::from("\n[boot.root]\n");
    for (key, value) in KEYS {
        match changed.iter().find(|(k, _)| *k == key) {
            Some((_, Some(value))) => table.push_str(&format!("{key} = {value}\n")),
            Some((_, None)) => {}
            None => table.push_str(&format!("{key} = {value}\n")),
        }
    }
    table
}

/// A `[[boot.start]]` entry that runs `program` with these arguments.
fn start(program: &str, args: &str, on_exit: &str) -> String {
    format!("\n[[boot.start]]\nrun = [\"{program}\"{args}]\non_exit = \"{on_exit}\"\n")
}

const PETTER: &str = "/bin/lpoco-lease-petter";

/// What a petter's line says beside `[boot.root]`: its root, and a window past the finder's waits.
const ITS_LINE: &str = ", \"--window\", \"300\", \"--root\", \"/mm\"";

/// The petter a `[boot.root]` cannot be declared without, then the table.
fn root(changed: &[(&str, Option<&str>)]) -> String {
    start(PETTER, ITS_LINE, "restart") + &table(changed)
}

/// The fixture's device without its `[[boot.start]]`, with these lines in `[boot]`, no shell on its gadget, and
/// these tables after it.
fn device(boot_lines: &str, tables: &str) -> String {
    let base = DEVICE.split_once("\n[[boot.start]]").expect("the table").0;
    let with = base
        .replace("\n[boot]\n", &format!("\n[boot]\n{boot_lines}"))
        .replace("\n[boot.gadget]\n", "\n[boot.gadget]\nshell = false\n");
    assert!(with.contains("shell = false"), "{with}");
    format!("{with}{tables}")
}

const BY_THE_WORD: &str = "fall_back = \"bootloader\"\n";

fn folder(name: &str) -> PathBuf {
    let d = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("root-{name}"));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    d
}

fn run_init(d: &Path, device: &str) -> Output {
    fs::write(d.join("device.toml"), device).unwrap();
    Command::new(env!("CARGO_BIN_EXE_lpoco-bringup"))
        .args(["initramfs", "init", "--device"])
        .arg(d.join("device.toml"))
        .output()
        .unwrap()
}

fn init(name: &str, device: &str) -> String {
    let o = run_init(&folder(name), device);
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    String::from_utf8(o.stdout).unwrap()
}

fn refused(name: &str, device: &str, said: &str) {
    let o = run_init(&folder(name), device);
    let e = String::from_utf8_lossy(&o.stderr);
    assert!(!o.status.success(), "{name} was accepted");
    assert!(e.contains(said), "{name}: {e}");
}

#[test]
fn a_root_is_declared_only_with_the_fall_back_by_the_word() {
    let needs = "[boot.root] needs [boot] fall_back = \"bootloader\"";
    refused("no-fall-back", &device("", &root(&[])), needs);
    refused(
        "plain",
        &device("fall_back = \"restart\"\n", &root(&[])),
        needs,
    );
    init("accepted", &device(BY_THE_WORD, &root(&[])));
    // the init hands over by itself: the shell's ask, which [boot] hand_over serves, would never be answered
    refused(
        "with-hand-over",
        &device(&format!("hand_over = true\n{BY_THE_WORD}"), &root(&[])),
        "[boot] hand_over",
    );
}

/// A default boot's root shells would be open to whatever is on the cable: an image that enters a root has none.
#[test]
fn a_root_is_declared_only_with_no_shell_on_the_gadget() {
    let needs = "[boot.root] needs [boot.gadget] shell = false";
    let without = device(BY_THE_WORD, &root(&[]));
    refused(
        "shell-not-said",
        &without.replace("shell = false\n", ""),
        needs,
    );
    refused(
        "shell-true",
        &without.replace("shell = false\n", "shell = true\n"),
        needs,
    );
}

/// A finder's read, a mount or the root itself may hang: only the watchdog's petter ends such a boot.
#[test]
fn a_root_is_declared_only_beside_a_petter_that_restarts() {
    let needs = "[boot.root] needs a [[boot.start]] entry that runs lpoco-lease-petter with on_exit = \"restart\"";
    for (name, entry) in [
        ("no-program", String::new()),
        (
            "another-program",
            start("/bin/a", ", \"--root\", \"/mm\"", "restart"),
        ),
        // through another program the init does not know it, and cannot say its word or its root for it
        ("through-another", start("/bin/guard", "", "restart")),
        (
            "a-petter-not-restarted",
            start(PETTER, ", \"--root\", \"/mm\"", "nothing"),
        ),
    ] {
        refused(name, &device(BY_THE_WORD, &(entry + &table(&[]))), needs);
    }
}

#[test]
fn a_root_the_init_could_not_use_is_refused_naming_the_key() {
    for (n, (key, value, said)) in [
        ("partlabel", Some("\"\""), "partlabel"),
        ("partlabel", Some("\"a\\nb\""), "partlabel"),
        ("ext4_label", Some("\"\""), "ext4_label"),
        ("ext4_label", Some("\"seventeen-bytes-x\""), "ext4_label"),
        ("path", Some("\"mm\""), "path"),
        ("path", Some("\"/\""), "path"),
        ("path", Some("\"/mm/../proc\""), "path"),
        ("path", Some("\"/proc/x\""), "path"),
        ("path", Some("\"/run/root\""), "path"),
        ("command", Some("\"sbin/init\""), "command"),
        ("listen_wait", Some("3601"), "listen_wait"),
        // no time to say the word in before a whole root is entered
        ("listen_wait", Some("0"), "listen_wait"),
        ("listen_wait", Some("29"), "listen_wait"),
        ("partlabel", Some("\"by-partlabel/userdata\""), "partlabel"),
        ("port", Some("0"), "port"),
        ("port", Some("65536"), "port"),
        // telnetd's: the finder could not take it
        ("port", Some("23"), "port"),
        ("partlabel", None, "partlabel"),
        ("ext4_label", None, "ext4_label"),
        ("path", None, "path"),
        ("command", None, "command"),
        ("listen_wait", None, "listen_wait"),
        ("port", None, "port"),
    ]
    .into_iter()
    .enumerate()
    {
        let tables = root(&[(key, value)]);
        refused(&format!("bad-{n}"), &device(BY_THE_WORD, &tables), said);
    }
    // the shortest wait that is taken
    init(
        "shortest-wait",
        &device(BY_THE_WORD, &root(&[("listen_wait", Some("30"))])),
    );
    refused(
        "a-word-key",
        &device(BY_THE_WORD, &format!("{}word = \"stay\"\n", root(&[]))),
        "word",
    );
}

#[test]
fn the_petters_root_is_the_roots_path_or_the_device_is_refused() {
    let with = |said: &str| {
        device(
            BY_THE_WORD,
            &format!(
                "\n[[boot.start]]\nrun = [\"/bin/lpoco-lease-petter\", \"--window\", \"300\"{said}]\non_exit = \"restart\"\n{}",
                table(&[])
            ),
        )
    };
    for (name, said) in [
        ("two-words", ", \"--root\", \"/mm\""),
        ("one-word", ", \"--root=/mm\""),
    ] {
        init(name, &with(said));
    }
    for (name, said) in [
        ("no-root", ""),
        ("another", ", \"--root\", \"/other\""),
        ("the-last-counts", ", \"--root\", \"/mm\", \"--root=/x\""),
    ] {
        refused(name, &with(said), "--root /mm");
    }
}

/// The window is the petter's only end before the root renews a lease: it outlasts every wait the init has on the
/// way there and a margin for the rest.
#[test]
fn a_petter_whose_window_does_not_outlast_the_inits_waits_is_refused() {
    let with = |window: &str| {
        let line = format!("{window}, \"--root\", \"/mm\"");
        device(
            BY_THE_WORD,
            &(start(PETTER, &line, "restart") + &table(&[])),
        )
    };
    // listen_wait 45; 60 for the controller, 20 for usb0, 10 for the gadget, 20 for the partition, 3 before the
    // hand-over; 60 of margin
    for (name, window) in [
        ("none", ""),
        ("no-number", ", \"--window\", \"long\""),
        ("short", ", \"--window\", \"60\""),
        ("just", ", \"--window\", \"218\""),
        (
            "the-last-counts",
            ", \"--window=300\", \"--window\", \"60\"",
        ),
    ] {
        refused(
            &format!("window-{name}"),
            &with(window),
            "--window with more than 218 s",
        );
    }
    init("window-past", &with(", \"--window=219\""));
}

/// A module load may never return: the petter is running before the first one, so it cannot wait for any.
#[test]
fn the_petter_of_a_root_is_started_before_the_modules_and_waits_for_none() {
    let s = init("early", &device(BY_THE_WORD, &root(&[])));
    let at = |part: &str| {
        s.find(part)
            .unwrap_or_else(|| panic!("missing {part}:\n{s}"))
    };
    assert!(
        at("say starting /bin/lpoco-lease-petter") < at("done < /modules.list"),
        "{s}"
    );
    assert_eq!(s.matches("say starting /bin/lpoco-lease-petter").count(), 1);
    let waiting = start(PETTER, ITS_LINE, "restart")
        .replace("[[boot.start]]\n", "[[boot.start]]\nafter = \"qcom-wdt\"\n");
    refused(
        "early-after",
        &device(BY_THE_WORD, &(waiting + &table(&[]))),
        "the petter's entry says no `after`",
    );
}

/// Nobody may hold a watchdog when the kernel panics: the panic itself restarts, whatever the command line says.
#[test]
fn a_panic_of_an_init_with_a_root_restarts_from_the_first_moment_proc_is_there() {
    let s = init("panic", &device(BY_THE_WORD, &root(&[])));
    assert!(
        s.contains("mount -t proc proc /proc\necho 10 > /proc/sys/kernel/panic\n"),
        "{s}"
    );
    let without = init("panic-without", &device(BY_THE_WORD, ""));
    assert!(!without.contains("/proc/sys/kernel/panic"), "{without}");
}

/// The self-test ends in poweroff, which would leave a phone that starts by itself off.
#[test]
fn an_init_with_a_root_takes_no_self_test_from_the_command_line() {
    let s = init("selftest", &device(BY_THE_WORD, &root(&[])));
    assert!(!s.contains("grep -q 'bringup.selftest=1'"), "{s}");
    assert!(s.contains("SELFTEST=0\n"), "{s}");
}

/// A kernel without sysrq, whose reboot came back: PID 1 ends and the panic restarts. With no panic to come it does
/// not end, and the petter's window is what is left.
#[test]
fn without_sysrq_a_given_up_init_ends_in_the_panic() {
    let (done, ended) = run_steps("no-sysrq", 1, FOUND, "nothing", "10", "none/sysrq");
    assert_eq!(
        done.last().map(String::as_str),
        Some("reboot -f"),
        "{done:?}"
    );
    assert_eq!(ended, Some(1), "{done:?}");
    let (done, ended) = run_steps("no-panic", 1, FOUND, "nothing", "0", "none/sysrq");
    assert_eq!(
        done.last().map(String::as_str),
        Some("sleep 3600"),
        "{done:?}"
    );
    assert_eq!(ended, Some(0), "{done:?}");
}

/// No lease holds a boot past a hard limit, so a phone that enters its root has none: the init says it, and a line
/// that says another is refused.
#[test]
fn the_petter_of_a_root_has_no_hard_limit() {
    let with = |said: &str| {
        let line = format!("{ITS_LINE}{said}");
        device(
            BY_THE_WORD,
            &(start(PETTER, &line, "restart") + &table(&[])),
        )
    };
    let added = init("hard-limit-added", &with(""));
    assert!(
        added.contains("--hard-limit none --fall-back bootloader"),
        "{added}"
    );
    let said = init("hard-limit-said", &with(", \"--hard-limit\", \"none\""));
    assert_eq!(said.matches("--hard-limit none").count(), 1, "{said}");
    refused(
        "hard-limit-an-hour",
        &with(", \"--hard-limit\", \"3600\""),
        "--hard-limit",
    );
}

#[test]
fn the_root_is_entered_once_the_gadget_and_the_network_are_up_and_that_is_the_inits_end() {
    let s = init("order", &device(BY_THE_WORD, &root(&[])));
    let at = |part: &str| {
        s.find(part)
            .unwrap_or_else(|| panic!("missing {part}:\n{s}"))
    };
    assert!(at("say starting /bin/lpoco-lease-petter") < at("\nroot_enter\n"));
    assert!(at("echo \"$UDC\" > $G/UDC") < at("udhcpd -S"));
    assert!(at("udhcpd -S") < at("\nroot_enter\n"));
    // the steps are functions defined after the network too: nothing of the root is run before it
    assert!(at("udhcpd -S") < at("/bin/lpoco-root-finder --partition"));
    assert!(s.ends_with("\nroot_enter\n"), "{s}");
    // no shell answers on a start by itself: nothing starts a telnet daemon or a getty
    assert!(
        !s.lines()
            .map(str::trim_start)
            .any(|l| l.starts_with("telnetd") || l.contains("getty ")),
        "{s}"
    );
    // the hand-over's check of the root is there, the shell's ask is not
    assert!(
        s.contains("<<'HANDOVER_PROBE'") && !s.contains("<<'HANDOVER_ASK'"),
        "{s}"
    );
}

/// The init's root steps run here: the finder is a stand-in that says `line` and ends `status`, of the steps the
/// one named `fails` fails, the kernel's panic setting reads `panic` and its sysrq trigger is the file `sysrq` (a
/// folder that is not there: none). What was done, in order, and how PID 1 ended.
fn run_steps(
    name: &str,
    status: i32,
    line: &str,
    fails: &str,
    panic: &str,
    sysrq: &str,
) -> (Vec<String>, Option<i32>) {
    let s = init(&format!("{name}-init"), &device(BY_THE_WORD, &root(&[])));
    let script = &s[s.find("root_give_up() {").expect("the root's steps")..];
    let d = folder(name);
    let calls = d.join("calls");
    let program = |at: &str, body: &str| {
        let p = d.join(at);
        fs::write(&p, format!("#!/bin/sh\n{body}\n")).unwrap();
        fs::set_permissions(&p, fs::Permissions::from_mode(0o755)).unwrap();
        p.to_str().unwrap().to_string()
    };
    let log = calls.to_str().unwrap();
    let finder = program(
        "finder",
        &format!("echo \"finder $*\" >> '{log}'\nprintf '%s\\n' '{line}'\nexit {status}"),
    );
    let restart2 = program("restart2", &format!("echo \"restart2 $*\" >> '{log}'"));
    let script = script
        .replace("/bin/lpoco-root-finder", &finder)
        .replace("/bin/restart2", &restart2)
        .replace("/proc/sysrq-trigger", d.join(sysrq).to_str().unwrap());
    // the gadget's folder as init.sh made it: its UDC names the controller once bound
    fs::write(
        d.join("UDC"),
        if fails == "gadget" { "" } else { "udc.0\n" },
    )
    .unwrap();
    let script = script.replace("/proc/sys/kernel/panic", d.join("panic").to_str().unwrap());
    fs::write(d.join("panic"), format!("{panic}\n")).unwrap();
    let stand_ins = format!(
        "say() {{ :; }}\n\
         G='{gadget}'\n\
         ifconfig() {{ echo \"ifconfig $*\" >> '{log}'; [ '{fails}' = usb0 ] || echo '  inet addr:172.16.42.1'; }}\n\
         blockdev() {{ echo \"blockdev $*\" >> '{log}'; case $1 in --setro) [ '{fails}' != setro ] ;; --getro) if [ '{fails}' = getro ]; then echo 0; else echo 1; fi ;; esac; }}\n\
         mount() {{ echo \"mount $*\" >> '{log}'; [ \"$2\" != '{fails}' ]; }}\n\
         mkdir() {{ :; }}\n\
         handover() {{ echo \"handover $*\" >> '{log}'; [ '{fails}' = handover ] || exit 0; }}\n\
         sleep() {{ wait; echo \"sleep $1\" >> '{log}'; [ \"$1\" != 3600 ] || exit 0; }}\n\
         reboot() {{ echo \"reboot $*\" >> '{log}'; }}\n",
        gadget = d.display()
    );
    let o = Command::new("sh")
        .args(["-c", &format!("{stand_ins}{script}")])
        .output()
        .unwrap();
    let done = fs::read_to_string(calls)
        .unwrap()
        .lines()
        .map(str::to_string)
        .collect();
    (done, o.status.code())
}

/// The steps with a kernel as they expect it. PID 1 sleeps on where the root is entered (the stand-in hand-over
/// ends), and ends 1 where it gave up and nothing restarted it: a panic, which restarts.
fn steps(name: &str, status: i32, line: &str, fails: &str) -> Vec<String> {
    let (done, ended) = run_steps(name, status, line, fails, "10", "sysrq");
    let given_up = done.iter().any(|c| c.starts_with("restart2 "));
    assert_eq!(ended, Some(i32::from(given_up)), "{name}: {done:?}");
    done
}

const FOUND: &str = r#"{"partition":"userdata","verdict":"root","device":"vda1","sectors":null}"#;

/// The finder is told the caller enters on its 0: a finder that would let the word pass as 0 refuses the line, ends 64,
/// and 64 gives up below.
const ASKED: &str =
    "finder --partition userdata --label lpoco-root --for-entry --wait 20 --port 9003 --listen-for 45 --word bootloader";

const ENTERED: [&str; 8] = [
    "ifconfig usb0",
    ASKED,
    "blockdev --setro /dev/vda1",
    "blockdev --getro /dev/vda1",
    "mount -t ext4 -o ro,noload /dev/vda1 /run/root/lower",
    "mount -t tmpfs tmpfs /run/root/over",
    "mount -t overlay -o lowerdir=/run/root/lower,upperdir=/run/root/over/upper,workdir=/run/root/over/work overlay /mm",
    "handover /mm /sbin/init",
];

const GIVEN_UP: [&str; 3] = ["restart2 --command bootloader", "sleep 25", "sleep 1"];

#[test]
fn the_node_is_read_only_and_asked_back_before_it_is_mounted_and_then_the_overlay_is_handed_over() {
    assert_eq!(steps("entered", 0, FOUND, "nothing"), ENTERED);
}

#[test]
fn any_step_that_fails_leaves_the_rest_undone_and_gives_the_word() {
    // the step that fails is the last done of ENTERED, then the word
    for (fails, done) in [
        ("usb0", 1),
        ("setro", 3),
        ("getro", 4),
        ("ext4", 5),
        ("tmpfs", 6),
        ("overlay", 7),
        ("handover", 8),
    ] {
        let did = steps(&format!("fails-{fails}"), 0, FOUND, fails);
        let mut want: Vec<&str> = ENTERED[..done].to_vec();
        want.extend(GIVEN_UP);
        assert_eq!(did[..want.len()], want, "{fails}: {did:?}");
        assert!(did.contains(&"reboot -f".to_string()), "{fails}: {did:?}");
    }
}

/// The word cannot be said to a phone whose gadget is not bound: no finder is asked, and none of the root is touched.
/// The controller is given 10 s past what init.sh waited, not for ever.
#[test]
fn a_gadget_that_did_not_come_gives_the_word_without_a_look_at_the_root() {
    let did = steps("no-gadget", 0, FOUND, "gadget");
    let mut want = vec!["sleep 1"; 10];
    want.extend(GIVEN_UP);
    assert_eq!(did[..want.len()], want, "{did:?}");
}

#[test]
fn a_finder_that_does_not_say_root_has_nothing_mounted_and_the_word_given() {
    // no root, unread, unclean, the restart that did not happen, the word over the port, the port not to be had, a
    // wrong line (an old finder, which does not know --for-entry)
    for status in [1, 2, 3, 4, 5, 6, 64] {
        let did = steps(&format!("status-{status}"), status, FOUND, "nothing");
        let mut want = vec!["ifconfig usb0", ASKED];
        want.extend(GIVEN_UP);
        assert_eq!(did[..want.len()], want, "{status}: {did:?}");
    }
    // a status of 0 with no node in its line, or one that is no name of a node
    for (name, line) in [
        (
            "no-node",
            r#"{"partition":"userdata","verdict":"no-root","reason":"no-partition"}"#,
        ),
        (
            "a-path",
            r#"{"partition":"userdata","verdict":"root","device":"../zero","sectors":null}"#,
        ),
    ] {
        let did = steps(name, 0, line, "nothing");
        let mut want = vec!["ifconfig usb0", ASKED];
        want.extend(GIVEN_UP);
        assert_eq!(did[..want.len()], want, "{name}: {did:?}");
    }
}

#[test]
fn a_ramdisk_without_the_finder_or_restart2_is_refused() {
    let d = folder("packed");
    let o = run_init(&d, &device(BY_THE_WORD, &root(&[])));
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    fs::write(d.join("init"), o.stdout).unwrap();
    fs::write(d.join("program"), "a program").unwrap();
    let file = |to: &str| format!("file {to} program 755 0 0\n");
    let all = [
        file("/bin/busybox"),
        file("/bin/restart2"),
        file("/bin/lpoco-root-finder"),
        file(PETTER),
    ];
    let pack = |lines: &[String]| {
        fs::write(
            d.join("spec"),
            format!(
                "dir /bin 755 0 0\nfile /init init 755 0 0\n{}",
                lines.concat()
            ),
        )
        .unwrap();
        Command::new(env!("CARGO_BIN_EXE_lpoco-bringup"))
            .args(["initramfs", "build", "--spec", "spec", "--out", "ramdisk"])
            .current_dir(&d)
            .output()
            .unwrap()
    };
    let o = pack(&all);
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    for (without, name) in [
        (0, "/bin/busybox"),
        (1, "/bin/restart2"),
        (2, "/bin/lpoco-root-finder"),
        (3, PETTER),
    ] {
        let mut lines = all.to_vec();
        lines.remove(without);
        let o = pack(&lines);
        let e = String::from_utf8_lossy(&o.stderr);
        assert!(!o.status.success(), "packed without {name}");
        assert!(e.contains(name), "{e}");
    }
}
