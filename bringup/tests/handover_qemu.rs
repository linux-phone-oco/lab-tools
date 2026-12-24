//! init-hands-over-to-a-root, run for real: the init `lpoco-bringup initramfs init` makes from a device.toml with
//! `[boot] hand_over = true`, booted in QEMU on the host's kernel with lpoco-lease-petter (built by this workspace) as
//! its `[[boot.start]]` program. A "host" speaks to the image as image-install does: in a telnet shell it mounts a
//! root, writes a lease and says `switch_root ROOT COMMAND`, first for roots that cannot be started. The root's init
//! is a shell script that does with /run what systemd does, looks at what was left, renews the lease and lets go.
//!
//! The device is tests/fixtures/start/device.toml with these tests' own entries. The watchdog is lease-petter's
//! stand-in (lease-petter/tests/stand-in/init): a node with the second serial port's number, so every pet is a byte
//! the host counts, and a sysfs entry for it bound to the stand-in's driver. The harness, and what it needs from the
//! host, is tests/common.

mod common;

use common::{lpoco, Parts, Seen};
use std::fs;
use std::path::{Path, PathBuf};

const DEVICE: &str = include_str!("fixtures/start/device.toml");

const MODULES: [&str; 4] = ["dummy_hcd", "usb_f_acm", "usb_f_ecm", "usb_f_mass_storage"];

/// This test's own bounds, in seconds: the window, and how far ahead a renewal sets the lease.
const WINDOW: u64 = 25;
const REACH: u64 = 20;

/// The petter's watchdog, made as lease-petter/tests/stand-in/init makes it, then the petter itself.
const GUARD: &str = "#!/bin/busybox sh
w=/sys/class/watchdog
rm -f /dev/watchdog0
mknod /dev/watchdog0 c 4 65
mount -t tmpfs tmpfs $w
mkdir -p $w/watchdog0 $w/.devices/stand-in.watchdog $w/.drivers/stand_in_wdt
echo 4:65 > $w/watchdog0/dev
ln -s ../.devices/stand-in.watchdog $w/watchdog0/device
ln -s ../../.drivers/stand_in_wdt $w/.devices/stand-in.watchdog/driver
exec /bin/lpoco-lease-petter \"$@\"
";

/// The host's end of the cable: once telnetd answers, one telnet session that runs /host.sh.
const HOST_END: &str = "#!/bin/busybox sh
n=0
while ! pidof telnetd > /dev/null && [ $n -lt 90 ]; do sleep 1; n=$((n+1)); done
sleep 1
{ echo 'sh /host.sh'; sleep 100; } | nc 172.16.42.1 23 > /dev/null 2>&1
";

/// What the host says in the image's shell: the root unpacked into a tmpfs (here copied), the first lease, the asks.
const HOST: &str = "tell() { echo \"HOST $*\" > /dev/kmsg; }
mkdir -p /mm /run/surya /noexec
mount -t tmpfs tmpfs /mm
cp -a /root-pushed/. /mm/
mkdir -p /mm/sub /dev/under
ln -s /tmp /mm/back
mount -t tmpfs -o noexec tmpfs /noexec
mount -t tmpfs tmpfs /dev/under
echo $(( $(cut -d. -f1 /proc/uptime) + @REACH@ )) > /run/surya/lease
tell \"switch_root is $(command -v switch_root)\"
# a sender of the kernel log over the cable, started as surya's is (surya-lab research surya-kmsg-outlives-the-switch):
# its standard output is this session's terminal, its standard input is not one
setsid nc -l -p 9002 < /dev/kmsg &
ask() {
    said=$(switch_root \"$@\" 2>&1)
    status=$?
    tell \"asked $*: $status: $said\"
    tell \"pid 1 is $(cat /proc/1/comm) after $*\"
}
@ASKS@
";

/// The root's init.
const ROOT: &str = "#!/bin/sh
tell() { echo \"ROOT $*\" > /dev/kmsg; }
mount -t tmpfs tmpfs /run
tell \"up as pid $$ at $(cut -d. -f1 /proc/uptime) s\"
for m in /proc /sys /dev /dev/pts; do grep -q \" $m \" /proc/mounts && tell \"mounted $m\"; done
inits=0
for p in /proc/[0-9]*; do
    c=$(cat $p/comm 2>/dev/null)
    case $(readlink $p/fd/0 2>/dev/null) in /dev/pts/*|/dev/ttyGS0*) tell \"left shell $c\" ;; esac
    case $c in telnetd|udhcpd) tell \"left $c\" ;; init) [ ${p#/proc/} = 1 ] || inits=$((inits+1)) ;; esac
done
tell \"copies of the image's init left: $inits\"
pidof lpoco-lease-petter > /dev/null && tell 'petter lives'
dmesg | grep -o 'lpoco-lease-petter: [A-Z]*GUARDED: .*' | tail -n 1 | { read -r line; tell \"reads $line\"; }
for p in /proc/[0-9]*; do
    case $(tr '\\0' ' ' < $p/cmdline 2>/dev/null) in 'nc -l -p 9002 ') tell \"sender reads $(readlink $p/fd/0)\" ;; esac
done
tell 'said after the switch'
{ sleep 3 | nc 172.16.42.1 9002 > /run/got & sleep 2; grep -q 'ROOT said after the switch' /run/got && tell 'sender carries'; } &
@THEN@
while up=$(cut -d. -f1 /proc/uptime); [ $up -lt @UNTIL@ ]; do
    mkdir -p /run/surya && echo $((up + @REACH@)) > /run/surya/lease
    sleep 2
done
tell \"quiet from $up s\"
while :; do sleep 1; done
";

/// The applets the root's init uses.
const APPLETS: [&str; 16] = [
    "sh", "mount", "grep", "cat", "readlink", "pidof", "dmesg", "tail", "cut", "mkdir", "sleep",
    "kill", "echo", "tr", "nc", "reboot",
];

/// How systemd ends a system (its shutdown's killing of what is left): everything stopped, then asked to end, then
/// continued - by PID 1, which `kill -1` leaves out - and the reboot. The wait lets whatever lived give its word
/// first; it is counted on the uptime, since the shell's sleep is woken by each child it reaps.
const SHUTDOWN: &str = "tell 'shutting down'
kill -STOP -1
kill -TERM -1
kill -CONT -1
down=$(cut -d. -f1 /proc/uptime)
while [ $(cut -d. -f1 /proc/uptime) -lt $((down + 4)) ]; do sleep 1; done
pidof lpoco-lease-petter > /dev/null || tell 'petter ended'
reboot -f";

struct Scenario {
    name: &'static str,
    /// The petter's `--beat`; None gives none.
    beat: Option<u64>,
    hard: u64,
    /// The host's asks, a line each.
    asks: String,
    /// What the root's init does before it renews.
    then: &'static str,
    /// The uptime the root renews the lease to.
    until: u64,
    /// `[boot] fall_back = "bootloader"`, and the petter's line says it.
    by_the_word: bool,
}

/// Every root that cannot be started, as the host asks for it, and what the init says of it. busybox's switch_root
/// ends PID 1 on most of them, after it has emptied the ramdisk.
const REFUSED: [(&str, &str); 10] = [
    ("/nowhere /sbin/init", "/nowhere is not a mount point"),
    ("/tmp /sbin/init", "/tmp is not a mount point"),
    // on another filesystem than /, and still no mount point: a folder in one, and a link in one back to the ramdisk
    ("/mm/sub /sbin/init", "/mm/sub is not a mount point"),
    ("/mm/back /sbin/init", "/mm/back is not a mount point"),
    ("/dev/under /sbin/init", "/dev/under is inside"),
    ("/noexec /sbin/init", "/noexec is mounted noexec"),
    ("/mm /sbin/missing", "/sbin/missing is not there"),
    (
        "/mm /sbin/other-machine",
        "/sbin/other-machine is built for another machine",
    ),
    ("/mm /sbin/no-loader", "its loader"),
    // a script with CRLF line ends: the kernel takes the CR as part of the interpreter's name. The root has /bin/sh
    // (the console's CRs are stripped, tests/common): only the CR makes it not there
    ("/mm /sbin/crlf", "/bin/sh is not there"),
];

struct Run {
    seen: Seen,
    pets: u64,
}

impl Run {
    fn has(&self, part: &str) -> bool {
        self.seen.console.contains(part)
    }

    /// The uptime and the reason of the petter's fall-back line.
    fn fell_back(&self) -> (u64, String) {
        let line = self
            .seen
            .console
            .lines()
            .find(|l| l.contains("lpoco-lease-petter: falling back at "))
            .unwrap_or_else(|| panic!("no fall-back line:\n{}", self.seen.console));
        let rest = line.split("falling back at ").nth(1).unwrap();
        let (at, why) = rest.split_once(" s: ").unwrap();
        (at.parse().unwrap(), why.trim().to_string())
    }
}

#[test]
fn the_init_hands_over_to_a_root_and_the_petter_lives_through_it() {
    let Some(parts) = common::parts(&MODULES) else {
        return;
    };
    let petter = common::built("lpoco-lease-petter", "lpoco-lease-petter");
    let restart2 = common::built("lpoco-ffs-acm", "restart2");
    let refused_then_good = REFUSED
        .iter()
        .map(|(ask, _)| format!("ask {ask}\n"))
        .collect::<String>()
        + "ask /mm /sbin/init";
    let scenarios = [
        Scenario {
            name: "handed-over",
            beat: Some(1),
            hard: 120,
            asks: refused_then_good,
            then: "",
            until: 45,
            by_the_word: false,
        },
        // the petter's own beat (2 s), and the ask straight after the mount: it has entered the root all the same, or
        // the boot would end by the lease and not by the hard limit
        Scenario {
            name: "hard-limit",
            beat: None,
            hard: 45,
            asks: "ask /mm /sbin/init".into(),
            then: "",
            until: 1000,
            by_the_word: false,
        },
        Scenario {
            name: "petter-killed",
            beat: Some(1),
            hard: 120,
            asks: "ask /mm /sbin/init".into(),
            then: "kill -9 $(pidof lpoco-lease-petter)",
            until: 1000,
            by_the_word: false,
        },
        Scenario {
            name: "refused-and-let-go",
            beat: Some(1),
            hard: 120,
            asks: "ask /mm /sbin/other-machine".into(),
            then: "",
            until: 0,
            by_the_word: false,
        },
        // [boot] fall_back = "bootloader" after the hand-over: the petter's own restart still carries the word
        Scenario {
            name: "word-hard-limit",
            beat: Some(1),
            hard: 45,
            asks: "ask /mm /sbin/init".into(),
            then: "",
            until: 1000,
            by_the_word: true,
        },
        // and the init's wrapper, in the emptied ramdisk, has no restart2: its held sysrq restarts plainly
        Scenario {
            name: "word-petter-killed",
            beat: Some(1),
            hard: 120,
            asks: "ask /mm /sbin/init".into(),
            then: "kill -9 $(pidof lpoco-lease-petter)",
            until: 1000,
            by_the_word: true,
        },
        // a shutdown that was asked for ends every process before it reboots: no word may come of that
        Scenario {
            name: "word-shutdown",
            beat: Some(1),
            hard: 120,
            asks: "ask /mm /sbin/init".into(),
            then: SHUTDOWN,
            until: 1000,
            by_the_word: true,
        },
    ];
    let runs: Vec<Run> = std::thread::scope(|s| {
        let running: Vec<_> = scenarios
            .iter()
            .map(|sc| s.spawn(|| boot(&parts, &petter, &restart2, sc)))
            .collect();
        running.into_iter().map(|r| r.join().unwrap()).collect()
    });
    for (sc, run) in scenarios.iter().zip(&runs) {
        let console = &run.seen.console;
        assert!(run.seen.ended_by_itself, "{}: hung:\n{console}", sc.name);
        assert!(!run.has("Kernel panic"), "{}:\n{console}", sc.name);
        assert!(
            run.has("HOST switch_root is /bin/switch_root"),
            "{}: the shell's switch_root is not the ask:\n{console}",
            sc.name
        );
    }
    let [handed, hard, killed, refused, word, word_killed, shutdown] = &runs[..] else {
        unreachable!()
    };

    let console = &shutdown.seen.console;
    assert!(
        shutdown.has("ROOT shutting down")
            && shutdown.has("ROOT petter ended")
            && shutdown.has("reboot: Restarting system"),
        "{console}"
    );
    // neither the petter nor the init's wrapper restarted the phone in the shutdown's stead
    assert!(
        !shutdown.has("command 'bootloader'")
            && !shutdown.has("sysrq: Resetting")
            && !shutdown.has("lpoco-lease-petter: the petting process"),
        "{console}"
    );

    let by_the_word = "reboot: Restarting system with command 'bootloader'";
    let console = &word.seen.console;
    assert!(
        word.has("ROOT up as pid 1") && word.has(by_the_word) && !word.has("sysrq: Resetting"),
        "{console}"
    );
    let console = &word_killed.seen.console;
    assert!(
        word_killed.has("ROOT up as pid 1")
            && word_killed.has("/bin/guard ended (137): self-reboot now")
            && word_killed.has("sysrq: Resetting")
            && !word_killed.has(by_the_word),
        "{console}"
    );

    let console = &handed.seen.console;
    for (ask, why) in REFUSED {
        let said = format!("HOST asked {ask}: 2: switch_root: this init stays: ");
        let line = console
            .lines()
            .find(|l| l.contains(&said))
            .unwrap_or_else(|| panic!("no refusal of {ask}:\n{console}"));
        assert!(line.contains(why), "{line}");
        // the kernel log says it too, and PID 1 is the image's init still
        assert!(
            handed.has(&format!("switch_root {ask}: refused, this init stays: ")),
            "{console}"
        );
        assert!(
            handed.has(&format!("HOST pid 1 is init after {ask}")),
            "{console}"
        );
    }
    for said in [
        "HOST asked /mm /sbin/init: 0: switch_root: handing over to /mm /sbin/init",
        "ROOT up as pid 1 at ",
        "ROOT mounted /proc",
        "ROOT mounted /sys",
        "ROOT mounted /dev",
        "ROOT mounted /dev/pts",
        "ROOT petter lives",
        // readable from the new root
        "ROOT reads lpoco-lease-petter: GUARDED: /dev/watchdog0 stand_in_wdt stand-in.watchdog",
        // the petter's wrapper subshell, and no shell, no server and no writer of the ramdisk
        "ROOT copies of the image's init left: 1",
        // what reads something else than a terminal stays, and still sends the kernel log's new lines
        "ROOT sender reads /dev/kmsg",
        "ROOT sender carries",
        "sysrq: Resetting",
    ] {
        assert!(handed.has(said), "no {said:?}:\n{console}");
    }
    assert!(!handed.has("ROOT left "), "{console}");
    assert!(!handed.has("UNGUARDED"), "{console}");
    // opened once, before the hand-over, and never again: the same process holds it
    let opened = console
        .matches("lpoco-lease-petter: holding the watchdog")
        .count();
    assert_eq!(opened, 1, "{console}");
    // held past the window by the lease the root renewed on its own /run, and ended when it let go
    let (at, why) = handed.fell_back();
    assert!(
        why.contains("lapsed") && (45 + REACH - 4..=45 + REACH + 2).contains(&at),
        "{at} {why}\n{console}"
    );
    // a pet a beat (1 s) from the start to the end: none lost at the hand-over
    assert!(handed.pets >= at - 4, "{} pets by {at} s", handed.pets);

    // the hard limit counts from the start, not from the hand-over
    let (at, why) = hard.fell_back();
    assert!(
        why.contains("hard limit") && (45..=46).contains(&at) && hard.has("ROOT up as pid 1"),
        "{at} {why}\n{}",
        hard.seen.console
    );

    // a petter ended after the hand-over, both its processes (`pidof` names the two), is still followed by the
    // restart, by the handle held from before
    let console = &killed.seen.console;
    assert!(
        killed.has("ROOT up as pid 1")
            && killed.has("/bin/guard ended (137): self-reboot now")
            && killed.has("sysrq: Resetting"),
        "{console}"
    );

    // refused and let go: the image's init is alive to the end, and the end is the petter's, by the lease
    let (_, why) = refused.fell_back();
    assert!(
        (why.contains("lapsed") || why.contains("no lease was taken"))
            && !refused.has("ROOT up")
            && refused.has("sysrq: Resetting"),
        "{why}\n{}",
        refused.seen.console
    );
}

/// The waiting process is the wrapper's child, so its end wakes the init's wrapper in the emptied ramdisk and the
/// petting process at once: the wrapper has only its plain sysrq there and must not be first. Ten boots, since a
/// race that is lost is not lost every time.
const WAITER_KILLED: [&str; 10] = [
    "waiter-killed-0",
    "waiter-killed-1",
    "waiter-killed-2",
    "waiter-killed-3",
    "waiter-killed-4",
    "waiter-killed-5",
    "waiter-killed-6",
    "waiter-killed-7",
    "waiter-killed-8",
    "waiter-killed-9",
];

/// The root's init kills the one of the petter's two processes whose parent is not the other.
const KILL_THE_WAITER: &str = "pids=$(pidof lpoco-lease-petter)
waiting=
for p in $pids; do
    case \" $pids \" in *\" $(grep '^PPid:' /proc/$p/status | tr -dc 0-9) \"*) ;; *) waiting=$p ;; esac
done
tell \"killing the waiting process of $pids: $waiting\"
kill -9 $waiting";

#[test]
fn by_the_word_the_waiting_process_killed_after_the_hand_over_the_word_is_seen_each_time() {
    let Some(parts) = common::parts(&MODULES) else {
        return;
    };
    let petter = common::built("lpoco-lease-petter", "lpoco-lease-petter");
    let restart2 = common::built("lpoco-ffs-acm", "restart2");
    let scenarios = WAITER_KILLED.map(|name| Scenario {
        name,
        beat: Some(1),
        hard: 120,
        asks: "ask /mm /sbin/init".into(),
        then: KILL_THE_WAITER,
        until: 1000,
        by_the_word: true,
    });
    let mut lost = Vec::new();
    // five machines at a time
    for five in scenarios.chunks(5) {
        std::thread::scope(|s| {
            let running: Vec<_> = five
                .iter()
                .map(|sc| (sc.name, s.spawn(|| boot(&parts, &petter, &restart2, sc))))
                .collect();
            for (name, run) in running {
                let run = run.join().unwrap();
                let console = &run.seen.console;
                assert!(run.seen.ended_by_itself, "{name}: hung:\n{console}");
                assert!(
                    run.has("ROOT up as pid 1") && run.has("ROOT killing the waiting process"),
                    "{name}:\n{console}"
                );
                if !run.has("command 'bootloader'") || run.has("sysrq: Resetting") {
                    lost.push(name);
                }
            }
        });
    }
    assert!(lost.is_empty(), "the word was lost in {lost:?}");
}

fn boot(parts: &Parts, petter: &Path, restart2: &Path, sc: &Scenario) -> Run {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("handover-qemu-{}", sc.name));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();

    let fall_back = if sc.by_the_word {
        "fall_back = \"bootloader\"\n"
    } else {
        ""
    };
    let base = DEVICE
        .split_once("\n[[boot.start]]")
        .expect("the table")
        .0
        .replace(
            "[boot]\n",
            &format!("[boot]\nhand_over = true\n{fall_back}"),
        )
        .replace("rndis = false\n", "rndis = false\nwindow = true\n");
    let bounds = [
        ("--window", WINDOW.to_string()),
        ("--hard-limit", sc.hard.to_string()),
        ("--lease-ahead", (REACH + 10).to_string()),
        ("--lease", "/run/surya/lease".to_string()),
        ("--watchdog", "/dev/watchdog0".to_string()),
        ("--watchdog-driver", "stand_in_wdt".to_string()),
        ("--root", "/mm".to_string()),
    ];
    // the petter is started through /bin/guard, so the init does not know it: its line says the word itself
    let word = sc
        .by_the_word
        .then(|| ["--fall-back".to_string(), "bootloader".to_string()]);
    let run: Vec<String> = std::iter::once("/bin/guard".to_string())
        .chain(bounds.into_iter().flat_map(|(k, v)| [k.to_string(), v]))
        .chain(
            sc.beat
                .into_iter()
                .flat_map(|b| ["--beat".to_string(), b.to_string()]),
        )
        .chain(word.into_iter().flatten())
        .collect();
    fs::write(
        dir.join("device.toml"),
        format!(
            "{base}\n[[boot.start]]\nrun = {}\non_exit = \"restart\"\n\
             [[boot.start]]\nrun = [\"/bin/host-end\"]\non_exit = \"nothing\"\n",
            toml::Value::from(run)
        ),
    )
    .unwrap();
    lpoco(&["initramfs", "init", "--out", "init"], &dir);
    lpoco(&["initramfs", "files", "--out", "files"], &dir);

    let busybox = fs::read(&parts.busybox).unwrap();
    // e_machine, byte 18 of the ELF header (System V ABI): 0xb7 is AArch64
    let mut other = busybox.clone();
    other[18] = 0xb7;
    let renewed = |text: &str| {
        text.replace("@REACH@", &REACH.to_string())
            .replace("@ASKS@", &sc.asks)
            .replace("@THEN@", sc.then)
            .replace("@UNTIL@", &sc.until.to_string())
    };
    fs::write(dir.join("busybox"), busybox).unwrap();
    fs::write(dir.join("other-machine"), other).unwrap();
    fs::write(dir.join("guard"), GUARD).unwrap();
    fs::write(dir.join("host-end"), HOST_END).unwrap();
    fs::write(dir.join("host.sh"), renewed(HOST)).unwrap();
    fs::write(dir.join("root-init"), renewed(ROOT)).unwrap();
    fs::copy(petter, dir.join("petter")).unwrap();
    fs::copy(restart2, dir.join("restart2")).unwrap();
    fs::write(dir.join("crlf"), "#!/bin/sh\r\nexit 0\r\n").unwrap();

    let mut made: Vec<String> = Vec::new();
    let mut spec = String::new();
    let folder = |spec: &mut String, made: &mut Vec<String>, path: &str| {
        spec.push_str(&common::folders(&format!("{path}/."), made));
    };
    for d in [
        "/bin",
        "/dev",
        "/etc",
        "/lib/modules",
        "/proc",
        "/sys",
        "/run",
        "/tmp",
        "/root-pushed/bin",
        "/root-pushed/sbin",
        "/root-pushed/proc",
        "/root-pushed/sys",
        "/root-pushed/dev",
        "/root-pushed/run",
    ] {
        folder(&mut spec, &mut made, d);
    }
    for (to, from, mode) in [
        ("/init", "init", 755),
        ("/bin/busybox", "busybox", 755),
        ("/bin/lpoco-lease-petter", "petter", 755),
        ("/bin/restart2", "restart2", 755),
        ("/bin/guard", "guard", 755),
        ("/bin/host-end", "host-end", 755),
        ("/host.sh", "host.sh", 644),
        ("/etc/udhcpd.conf", "files/udhcpd.conf", 644),
        ("/modules.list", "modules.list", 644),
        ("/root-pushed/bin/busybox", "busybox", 755),
        ("/root-pushed/sbin/init", "root-init", 755),
        ("/root-pushed/sbin/other-machine", "other-machine", 755),
        // a dynamic program with no loader in the root
        ("/root-pushed/sbin/no-loader", "petter", 755),
        ("/root-pushed/sbin/crlf", "crlf", 755),
    ] {
        spec.push_str(&format!("file {to} {from} {mode} 0 0\n"));
    }
    for applet in APPLETS {
        spec.push_str(&format!(
            "slink /root-pushed/bin/{applet} busybox 777 0 0\n"
        ));
    }
    spec.push_str(&common::libraries(&[petter, restart2], &dir, &mut made));
    let (lines, list) = common::modules(parts, &dir);
    spec.push_str(&lines);
    fs::write(dir.join("modules.list"), list.join("\n") + "\n").unwrap();
    fs::write(dir.join("spec"), spec).unwrap();
    lpoco(
        &["initramfs", "build", "--spec", "spec", "--out", "ramdisk"],
        &dir,
    );

    let pets = dir.join("pets");
    let seen = common::run(
        parts,
        &dir,
        "",
        &["-serial".to_string(), format!("file:{}", pets.display())],
    );
    Run {
        seen,
        pets: fs::read(&pets).map_or(0, |p| p.len() as u64),
    }
}
