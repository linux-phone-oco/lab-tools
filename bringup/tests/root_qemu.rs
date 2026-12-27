//! `[boot.root]`, run for real: the init `lpoco-bringup initramfs init` makes, packed by `initramfs build` with this
//! workspace's lpoco-root-finder, restart2 and lpoco-lease-petter (behind a stand-in watchdog, tests/common), booted
//! in QEMU on the host's kernel with a disk whose one partition, `userdata`, holds an ext4 root. The disk's sha256 is
//! compared before and after each boot.
//!
//! The dirty disk holds two orphan inodes (files deleted and not yet freed) and a journal that needs recovery. The
//! real finder calls such a root `unclean` and nothing is mounted; to hold the init's own steps, a stand-in finder
//! names the partition's node and locks nothing - the real one sets its node read-only too, which would hide a
//! missing step. The same boot with the init's read-only step taken out, and moved behind the mount, changes the
//! disk's bytes: that is what shows the comparison catches a write.
//!
//! The device says `[boot.gadget] shell = false`, as it must: while the finder listens, telnet's port refuses and
//! nothing holds the serial port; the same boot with the shells put back shows both.
//!
//! The disks are made with no mount (mke2fs's `-d`, debugfs, sfdisk). Needs those on the host beside what
//! tests/common needs; without one it says so and is not known yet - BRINGUP_INIT_QEMU=required makes that a
//! failure.

mod common;

use common::{lpoco, Parts, Seen};
use sha2::{Digest, Sha256};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

const DEVICE: &str = include_str!("fixtures/start/device.toml");

const MODULES: [&str; 7] = [
    "dummy_hcd",
    "usb_f_acm",
    "usb_f_ecm",
    "virtio_pci",
    "virtio_blk",
    "ext4",
    "overlay",
];

const LABEL: &str = "lpoco-root";

/// The root's PID 1: it says what it found itself in, writes to `/` and powers off.
const ROOT_INIT: &str = "#!/bin/sh
tell() { echo \"ROOT $*\" > /dev/kmsg; }
tell \"up as pid $$\"
while read -r _ at type _; do [ \"$at\" != / ] || tell \"/ is $type\"; done < /proc/mounts
tell \"the partition is read-only: $(cat /sys/class/block/vda1/ro)\"
pidof lpoco-lease-petter > /dev/null && tell 'petter lives'
echo written > /written && tell \"wrote $(cat /written) to /\"
sync
poweroff -f
";

/// A finder that names the node and does nothing to it.
const STAND_IN: &str = "#!/bin/busybox sh
n=0
while [ ! -b /dev/vda1 ] && [ $n -lt 60 ]; do sleep 1; n=$((n+1)); done
echo '{\"partition\":\"userdata\",\"verdict\":\"root\",\"device\":\"vda1\",\"sectors\":null}'
";

/// The lab machine's end of the cable: once the finder listens it says what else is open - the listening sockets,
/// whether telnet's port answers, who holds the gadget's serial port - then takes the finder's line on its port and
/// answers with the word, trying until the port answers.
const SAY_WORD: &str = "#!/bin/busybox sh
n=0
while [ $n -lt 120 ] && ! netstat -ltn | grep -q ':9003 '; do sleep 1; n=$((n+1)); done
netstat -lntu | while read -r proto _ _ at _; do
    case $proto in tcp* | udp*) echo \"OPEN $proto $at\" > /dev/kmsg ;; esac
done
said=refuses
nc -w 2 172.16.42.1 23 </dev/null >/dev/null 2>&1 && said=answers
echo \"PROBE port 23 $said\" > /dev/kmsg
echo \"PROBE ttyGS0 held $(ls -l /proc/[0-9]*/fd 2>/dev/null | grep -c ttyGS0)\" > /dev/kmsg
n=0
while [ $n -lt 120 ]; do
    { echo bootloader; sleep 3; } | nc 172.16.42.1 9003 > /tmp/finder.line 2>/dev/null
    [ -s /tmp/finder.line ] && break
    sleep 1
    n=$((n+1))
done
";

const BY_THE_WORD: &str = "reboot: Restarting system with command 'bootloader'";

/// The petter's window and reach of the judged root: past the start of the root's PID 1 (the finder listens 30 s
/// first) by enough to write the first lease, and short enough to be outlived.
const JUDGED_WINDOW: u64 = 75;
const JUDGED_AHEAD: &str = "660";

/// The boot id of the captured report (health/tests/fixtures/report-surya-healthy.jsonl), rewritten to this boot's.
const REPORTED_BOOT: &str = "f5f9f3a1-4db2-4696-a1bb-0d8216ada113";

/// PID 1 of the judged root: the root writes its own lease, asks the judge at once, then again once the petter's
/// window is behind - a petter that took no lease would have restarted the machine by then.
fn judged_init() -> String {
    // a few of the petter's beats past its window
    let outlived = JUDGED_WINDOW + 5;
    format!(
        "#!/bin/sh
exec > /dev/console 2>&1
mkdir -p /var/lib/lpoco-health
sed \"s/{REPORTED_BOOT}/$(cat /proc/sys/kernel/random/boot_id)/g\" /etc/lpoco-health/report > /var/lib/lpoco-health/latest.jsonl
up=/usr/bin/lpoco-health
$up up
echo WROTE $?
echo EARLY $($up came-up; echo \" exit $?\")
while [ $(sed 's/\\..*//' /proc/uptime) -le {outlived} ]; do sleep 1; done
$up up
echo LATE $($up came-up; echo \" exit $?\")
poweroff -f
"
    )
}

/// The root the judge is run in: lpoco-health and what it loads, this start's report, the writer's declaration and
/// stand-ins for systemctl and qbootctl (health/tests/fixtures: what tests/came_up.rs runs on).
fn judged_root(tree: &Path) {
    let health = common::built("lpoco-health", "lpoco-health");
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("../health/tests/fixtures");
    let put = |from: &Path, to: &str| {
        let to = tree.join(to.trim_start_matches('/'));
        fs::create_dir_all(to.parent().unwrap()).unwrap();
        fs::copy(from, to).unwrap();
    };
    put(&health, "/usr/bin/lpoco-health");
    for library in common::needed(&[&health]) {
        put(&library, library.to_str().unwrap());
    }
    for (from, to) in [
        ("stand-in-systemctl", "/usr/bin/systemctl"),
        ("up/show-wrote", "/usr/bin/show-lpoco-up.service"),
        ("stand-in-qbootctl", "/usr/bin/qbootctl"),
        ("came-up/qbootctl-print", "/usr/bin/qbootctl-print"),
        ("surya-health.env", "/etc/lpoco-health/health.env"),
        ("report-surya-healthy.jsonl", "/etc/lpoco-health/report"),
    ] {
        put(&fixtures.join(from), to);
    }
    fs::write(tree.join("usr/bin/state-lpoco-up.timer"), "active\n").unwrap();
    fs::write(
        tree.join("etc/lpoco-health/up.env"),
        "LEASE=/run/lease\nWELL=/bin/busybox true\n",
    )
    .unwrap();
}

#[derive(Clone, Copy, PartialEq)]
enum Disk {
    Clean,
    OtherLabel,
    /// orphan inodes and a journal that needs recovery
    Dirty,
    /// a root whose PID 1 ends at once
    Exits,
    /// the root on `system_a`, beside the boot and system partitions of two slots
    Slots,
}

#[derive(Clone, Copy, PartialEq)]
enum Init {
    AsMade,
    /// the node is neither set read-only nor asked
    NoReadOnly,
    /// set and asked, after the mount
    ReadOnlyAfterTheMount,
    /// the two shells `[boot.gadget] shell = false` leaves out, put back
    WithShells,
    /// the load of the last module never returns, and the petter's window is 30 s
    LoadNeverReturns,
    /// the program PID 1 hands over with is not there
    ExecFails,
}

#[derive(Clone, Copy)]
struct Scenario {
    name: &'static str,
    disk: Disk,
    init: Init,
    stand_in: bool,
    /// the lab machine answers with the word
    word: bool,
    /// the watchdog turns up after the last module, not at the petter's start
    late_watchdog: bool,
    /// what the command line says after the console's; `None`: it says no `panic=` and nothing else
    append: Option<&'static str>,
}

impl Scenario {
    fn plain(name: &'static str, disk: Disk) -> Scenario {
        Scenario {
            name,
            disk,
            init: Init::AsMade,
            stand_in: false,
            word: false,
            late_watchdog: false,
            append: Some(""),
        }
    }
}

struct Run {
    name: &'static str,
    seen: Seen,
    /// the disk's bytes are what they were
    unchanged: bool,
}

impl Run {
    fn has(&self, part: &str) -> bool {
        self.seen.console.contains(part)
    }

    /// The sockets open while the finder listened.
    fn open(&self) -> Vec<String> {
        self.seen
            .console
            .lines()
            .filter_map(|l| l.split_once("OPEN ").map(|(_, socket)| socket.to_string()))
            .collect()
    }

    fn entered(&self) {
        let console = &self.seen.console;
        for said in [
            "ROOT up as pid 1",
            "ROOT / is overlay",
            "ROOT the partition is read-only: 1",
            "ROOT petter lives",
            "ROOT wrote written to /",
        ] {
            assert!(self.has(said), "{}: no {said:?}:\n{console}", self.name);
        }
        assert!(!self.has(BY_THE_WORD), "{}:\n{console}", self.name);
    }

    /// No root was entered, `why`, and the word was given.
    fn gave_up(&self, why: &str) {
        let console = &self.seen.console;
        assert!(
            self.has(&format!("no root entered: {why}: to the bootloader"))
                && self.has(BY_THE_WORD)
                && !self.has("ROOT "),
            "{}: {why}:\n{console}",
            self.name
        );
    }
}

fn parts() -> Option<Parts> {
    for tool in ["sfdisk", "mke2fs", "debugfs", "dumpe2fs"] {
        if Command::new("sh")
            .args(["-c", "command -v \"$1\" > /dev/null", "sh", tool])
            .status()
            .map_or(true, |s| !s.success())
        {
            let line = format!("skip root-qemu host no {tool}: not known yet");
            assert!(
                std::env::var("BRINGUP_INIT_QEMU").as_deref() != Ok("required"),
                "{line}"
            );
            eprintln!("{line}");
            return None;
        }
    }
    common::parts(&MODULES)
}

fn sh(folder: &Path, script: &str) {
    let o = Command::new("sh")
        .args(["-ec", script])
        .current_dir(folder)
        .output()
        .unwrap();
    assert!(
        o.status.success(),
        "{script}: {}",
        String::from_utf8_lossy(&o.stderr)
    );
}

/// disk.img in `folder`: a GPT with one partition, `userdata`, holding the root.
fn disk(folder: &Path, busybox: &Path, kind: Disk) -> PathBuf {
    let tree = folder.join("tree");
    for d in ["bin", "sbin", "proc", "sys", "dev", "run", "tmp", "orphan"] {
        fs::create_dir_all(tree.join(d)).unwrap();
    }
    fs::copy(busybox, tree.join("bin/busybox")).unwrap();
    for applet in [
        "sh", "cat", "pidof", "sync", "poweroff", "sed", "mkdir", "sleep", "rm",
    ] {
        std::os::unix::fs::symlink("busybox", tree.join("bin").join(applet)).unwrap();
    }
    let pid1 = match kind {
        Disk::Exits => "#!/bin/sh\nexit 0\n".to_string(),
        Disk::Slots => {
            judged_root(&tree);
            judged_init()
        }
        _ => ROOT_INIT.to_string(),
    };
    fs::write(tree.join("sbin/init"), pid1).unwrap();

    fs::write(tree.join("orphan/a"), [0x11; 8192]).unwrap();
    fs::write(tree.join("orphan/b"), [0x22; 8192]).unwrap();
    let label = if kind == Disk::OtherLabel {
        "other"
    } else {
        LABEL
    };
    // the judged root holds a debug build of the judge and its libraries
    let size = if kind == Disk::Slots { "200M" } else { "16M" };
    sh(
        folder,
        &format!(
            "chmod 755 tree/sbin/init tree/bin/busybox\n\
             truncate -s {size} fs.img\n\
             mke2fs -q -t ext4 -b 1024 -L {label} -d tree fs.img"
        ),
    );
    if kind == Disk::Dirty {
        fs::write(folder.join("block"), [0x5a; 1024]).unwrap();
        // two files deleted and not freed, chained on the superblock's orphan list (the next is in i_dtime), then a
        // transaction left in the journal
        sh(
            folder,
            "inode() { debugfs -R \"stat $1\" fs.img 2>/dev/null | sed -n 's/^Inode: *\\([0-9]*\\).*/\\1/p'; }\n\
             a=$(inode /orphan/a); b=$(inode /orphan/b)\n\
             printf '%s\\n' 'unlink /orphan/a' 'unlink /orphan/b' \
               \"set_inode_field <$a> links_count 0\" \"set_inode_field <$b> links_count 0\" \
               \"set_inode_field <$a> dtime @$b\" \"set_inode_field <$b> dtime @0\" \
               \"set_super_value last_orphan $a\" > orphan.cmds\n\
             debugfs -w -f orphan.cmds fs.img > /dev/null\n\
             debugfs -R 'testb 15000' fs.img 2>/dev/null | grep -q 'not in use'\n\
             printf '%s\\n' journal_open 'journal_write -b 15000 block' journal_close > journal.cmds\n\
             debugfs -w -f journal.cmds fs.img > /dev/null\n\
             dumpe2fs -h fs.img 2>/dev/null | grep -q needs_recovery\n\
             dumpe2fs -h fs.img 2>/dev/null | grep -q \"^First orphan inode: *$a$\"\n\
             debugfs -R \"stat <$a>\" fs.img 2>/dev/null | grep -q 'Links: 0'",
        );
    }
    let (length, table, at) = if kind == Disk::Slots {
        (
            "210M",
            "start=2048, size=2048, name=boot_a\\nstart=4096, size=409600, name=system_a\\n\
             start=413696, size=2048, name=boot_b\\nstart=415744, size=2048, name=system_b\\n",
            4096,
        )
    } else {
        ("20M", "start=2048, size=32768, name=userdata\\n", 2048)
    };
    sh(
        folder,
        &format!(
            "truncate -s {length} disk.img\n\
             printf 'label: gpt\\n{table}' | sfdisk -q disk.img\n\
             dd if=fs.img of=disk.img bs=512 seek={at} conv=notrunc status=none"
        ),
    );
    folder.join("disk.img")
}

/// The init with its read-only step taken out or moved behind the mount, or with shells on its gadget.
fn changed(init: &str, how: Init) -> String {
    if how == Init::AsMade {
        return init.to_string();
    }
    if how == Init::WithShells {
        let after = "udhcpd -S /etc/udhcpd.conf\n";
        assert!(init.contains(after), "{init}");
        let shells = "telnetd -l /bin/sh -b 172.16.42.1\n\
            ( while :; do setsid sh -c 'exec sh </dev/ttyGS0 >/dev/ttyGS0 2>&1'; sleep 1; done ) &\n";
        return init.replace(after, &format!("{after}{shells}"));
    }
    if how == Init::LoadNeverReturns {
        // PID 1 stands at the load of the overlay module, as at a driver whose probe never comes back
        let loop_start = "if [ -f /modules.list ]; then";
        let window = "--window 600";
        assert!(init.contains(loop_start) && init.contains(window), "{init}");
        let hangs = "insmod() { case $1 in *overlay*) while :; do sleep 3600; done ;; esac; /bin/busybox insmod \"$@\"; }\n";
        return init
            .replace(loop_start, &format!("{hangs}{loop_start}"))
            .replace(window, "--window 30");
    }
    if how == Init::ExecFails {
        let exec = "exec /bin/busybox switch_root \"$@\"";
        assert!(init.contains(exec), "{init}");
        return init.replace(exec, "exec /no-such-program \"$@\"");
    }
    let read_only = |l: &str| {
        let l = l.trim_start();
        l.starts_with("blockdev --setro ") || l.starts_with("[ \"$(blockdev --getro ")
    };
    let step: Vec<&str> = init.lines().filter(|l| read_only(l)).collect();
    assert_eq!(step.len(), 2, "the read-only step:\n{init}");
    let mut lines: Vec<&str> = init.lines().filter(|l| !read_only(l)).collect();
    if how == Init::ReadOnlyAfterTheMount {
        let mount = lines
            .iter()
            .position(|l| l.trim_start().starts_with("mount -t ext4 "))
            .expect("the root's mount");
        lines.splice(mount + 1..mount + 1, step);
    }
    lines.join("\n") + "\n"
}

fn sum(path: &Path) -> Vec<u8> {
    Sha256::digest(fs::read(path).unwrap()).to_vec()
}

/// The programs of this workspace the ramdisk holds.
struct Programs {
    finder: PathBuf,
    restart2: PathBuf,
    petter: PathBuf,
}

/// The petter's line as a default boot has it; the window is past the 240 s the machine may take at all
/// (tests/common), so no run here ends by it, however busy the host: its root powers off and renews no lease. It is
/// named as the petter, so the init knows it and adds its `--hard-limit none` and `--fall-back`.
const PETTER: &str = "[[boot.start]]
run = [\"/stand-in/lpoco-lease-petter\", \"--window\", \"600\", \"--lease-ahead\", \"120\",
    \"--lease\", \"/run/lease\", \"--watchdog\", \"/dev/watchdog0\", \"--watchdog-driver\", \"stand_in_wdt\",
    \"--root\", \"/mm\", \"--beat\", \"1\"]
on_exit = \"restart\"
";

fn programs() -> Programs {
    Programs {
        finder: common::built("lpoco-root-finder", "lpoco-root-finder"),
        restart2: common::built("lpoco-ffs-acm", "restart2"),
        petter: common::built("lpoco-lease-petter", "lpoco-lease-petter"),
    }
}

/// common::GUARD, its watchdog made only once the last module is loaded: a driver that loads after the petter started.
fn late_guard() -> String {
    let made = "w=/sys/class/watchdog\n";
    let run = "exec /bin/lpoco-lease-petter";
    assert!(common::GUARD.contains(made) && common::GUARD.contains(run));
    common::GUARD
        .replace(
            made,
            &format!("(\nwhile [ ! -d /sys/module/overlay ]; do sleep 1; done; sleep 3\n{made}"),
        )
        .replace(run, &format!(") &\n{run}"))
}

fn boot(parts: &Parts, programs: &Programs, sc: Scenario) -> Run {
    let Programs {
        finder,
        restart2,
        petter,
    } = programs;
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("root-qemu-{}", sc.name));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let base = DEVICE
        .split_once("\n[[boot.start]]")
        .expect("the table")
        .0
        .replace("\n[boot]\n", "\n[boot]\nfall_back = \"bootloader\"\n")
        .replace("\n[boot.gadget]\n", "\n[boot.gadget]\nshell = false\n");
    let listen = if sc.word { 90 } else { 30 };
    let partlabel = if sc.disk == Disk::Slots {
        "system_a"
    } else {
        "userdata"
    };
    let line = if sc.disk == Disk::Slots {
        PETTER.replace(
            "\"--lease-ahead\", \"120\"",
            &format!("\"--lease-ahead\", \"{JUDGED_AHEAD}\""),
        )
    } else {
        PETTER.to_string()
    };
    let mut device = format!(
        "{base}\n{line}[boot.root]\npartlabel = \"{partlabel}\"\next4_label = \"{LABEL}\"\npath = \"/mm\"\n\
         command = \"/sbin/init\"\nlisten_wait = {listen}\nport = 9003\n"
    );
    if sc.word {
        device.push_str("[[boot.start]]\nrun = [\"/bin/say-word\"]\non_exit = \"nothing\"\n");
    }
    fs::write(dir.join("device.toml"), device).unwrap();
    lpoco(&["initramfs", "init", "--out", "init"], &dir);
    let made = fs::read_to_string(dir.join("init")).unwrap();
    let mut init = changed(&made, sc.init);
    if sc.disk == Disk::Slots {
        // the init asks a window past its own waits (more than 203 s here), more than a test machine lives to
        // outlive: the judged root's petter gets a shorter one in the init as made
        let window = "--window 600";
        assert!(init.contains(window), "{init}");
        init = init.replace(window, &format!("--window {JUDGED_WINDOW}"));
    }
    fs::write(dir.join("init"), init).unwrap();
    lpoco(&["initramfs", "files", "--out", "files"], &dir);

    fs::copy(&parts.busybox, dir.join("busybox")).unwrap();
    fs::write(dir.join("say-word"), SAY_WORD).unwrap();
    fs::copy(restart2, dir.join("restart2")).unwrap();
    fs::copy(petter, dir.join("petter")).unwrap();
    let guard = if sc.late_watchdog {
        late_guard()
    } else {
        common::GUARD.to_string()
    };
    fs::write(dir.join("guard"), guard).unwrap();

    if sc.stand_in {
        fs::write(dir.join("finder"), STAND_IN).unwrap();
    } else {
        fs::copy(finder, dir.join("finder")).unwrap();
    }
    let mut spec = String::new();
    let mut folders: Vec<String> = [
        "/bin",
        "/dev",
        "/etc",
        "/lib",
        "/lib/modules",
        "/proc",
        "/stand-in",
        "/sys",
        "/tmp",
    ]
    .map(String::from)
    .to_vec();
    for folder in &folders {
        spec.push_str(&format!("dir {folder} 755 0 0\n"));
    }
    spec.push_str(
        "file /init init 755 0 0\n\
         file /bin/busybox busybox 755 0 0\n\
         file /bin/restart2 restart2 755 0 0\n\
         file /bin/lpoco-root-finder finder 755 0 0\n\
         file /bin/lpoco-lease-petter petter 755 0 0\n\
         file /stand-in/lpoco-lease-petter guard 755 0 0\n\
         file /bin/say-word say-word 755 0 0\n\
         file /etc/udhcpd.conf files/udhcpd.conf 644 0 0\n\
         file /modules.list modules.list 644 0 0\n",
    );
    spec.push_str(&common::libraries(
        &[finder, restart2, petter],
        &dir,
        &mut folders,
    ));
    let (lines, list) = common::modules(parts, &dir);
    spec.push_str(&lines);
    fs::write(dir.join("modules.list"), list.join("\n") + "\n").unwrap();
    fs::write(dir.join("spec"), spec).unwrap();
    lpoco(
        &["initramfs", "build", "--spec", "spec", "--out", "ramdisk"],
        &dir,
    );

    let image = disk(&dir, &parts.busybox, sc.disk);
    let before = sum(&image);
    let more = [
        "-drive".to_string(),
        format!("if=none,id=d0,format=raw,file={}", image.display()),
        "-device".to_string(),
        "virtio-blk-pci,drive=d0".to_string(),
    ];
    let seen = match sc.append {
        Some(append) => common::run(parts, &dir, append, &more),
        None => common::run_with_cmdline(parts, &dir, "console=ttyS0 loglevel=5", &more),
    };

    Run {
        name: sc.name,
        seen,
        unchanged: sum(&image) == before,
    }
}

#[test]
fn a_root_is_entered_without_a_byte_of_its_partition_changed_or_the_word_is_given() {
    let Some(parts) = parts() else { return };
    let programs = programs();

    let plain = Scenario::plain;
    let held = |name, init| Scenario {
        init,
        stand_in: true,
        ..plain(name, Disk::Dirty)
    };

    let scenarios = [
        plain("entered", Disk::Clean),
        plain("no-root", Disk::OtherLabel),
        Scenario {
            word: true,
            ..plain("word-came", Disk::Clean)
        },
        plain("unclean", Disk::Dirty),
        held("dirty", Init::AsMade),
        held("dirty-no-read-only", Init::NoReadOnly),
        held("dirty-read-only-late", Init::ReadOnlyAfterTheMount),
        Scenario {
            word: true,
            init: Init::WithShells,
            ..plain("word-came-with-shells", Disk::Clean)
        },
    ];
    let mut runs = Vec::new();
    // four machines at a time
    for some in scenarios.chunks(4) {
        std::thread::scope(|s| {
            let running: Vec<_> = some
                .iter()
                .map(|sc| s.spawn(|| boot(&parts, &programs, *sc)))
                .collect();
            runs.extend(running.into_iter().map(|r| r.join().unwrap()));
        });
    }
    for run in &runs {
        let console = &run.seen.console;
        assert!(run.seen.ended_by_itself, "{}: hung:\n{console}", run.name);
        assert!(!run.has("Kernel panic"), "{}:\n{console}", run.name);
        // the phone's pairing: the petter holds its watchdog on every boot, entered or not
        assert!(
            run.has("lpoco-lease-petter: holding the watchdog"),
            "{}:\n{console}",
            run.name
        );
    }
    let [entered, no_root, word, unclean, dirty, no_read_only, late, with_shells] = &runs[..]
    else {
        unreachable!()
    };

    // while the finder listens, its port and the DHCP server's alone are open, and nothing reads the serial port
    assert_eq!(
        word.open(),
        ["tcp 0.0.0.0:9003", "udp 0.0.0.0:67"],
        "{}",
        word.seen.console
    );
    assert!(
        word.has("PROBE port 23 refuses") && word.has("PROBE ttyGS0 held 0\n"),
        "{}",
        word.seen.console
    );
    // and the same look sees the two shells where an init starts them
    with_shells.gave_up("the finder ended 5");
    assert!(
        with_shells
            .open()
            .contains(&"tcp 172.16.42.1:23".to_string())
            && with_shells.has("PROBE port 23 answers")
            && !with_shells.has("PROBE ttyGS0 held 0\n"),
        "{}",
        with_shells.seen.console
    );

    entered.entered();
    no_root.gave_up("the finder ended 1");
    word.gave_up("the finder ended 5");
    // a whole root was there all the same: the word alone kept it from being entered
    assert!(
        word.has("\"verdict\":\"root\"") && word.has("the word came over the cable"),
        "{}",
        word.seen.console
    );
    unclean.gave_up("the finder ended 3");
    dirty.entered();
    assert!(
        dirty.has("write access unavailable, skipping orphan cleanup"),
        "{}",
        dirty.seen.console
    );
    for run in [entered, no_root, word, unclean, dirty] {
        assert!(
            run.unchanged,
            "{}: the disk's bytes changed:\n{}",
            run.name, run.seen.console
        );
    }
    // without the step, and with it behind the mount, ext4 writes what it was let to: the comparison above would fail
    for run in [no_read_only, late] {
        assert!(
            !run.unchanged,
            "{}: the disk did not change, so the comparison shows nothing:\n{}",
            run.name, run.seen.console
        );
    }
}

/// Every boot of these ends by itself: the machine stops, and nobody had to touch it.
fn ends(parts: &Parts, programs: &Programs, sc: Scenario) -> Run {
    let run = boot(parts, programs, sc);
    assert!(
        run.seen.ended_by_itself,
        "{}: hung:\n{}",
        run.name, run.seen.console
    );
    run
}

/// The petter is running before the first module: a load that never returns ends at its window, by the word.
#[test]
fn a_module_load_that_never_returns_ends_at_the_petters_window() {
    let Some(parts) = parts() else { return };
    let run = ends(
        &parts,
        &programs(),
        Scenario {
            init: Init::LoadNeverReturns,
            ..Scenario::plain("load-never-returns", Disk::Clean)
        },
    );
    let console = &run.seen.console;
    assert!(
        run.has("lpoco-lease-petter: holding the watchdog")
            && run.has(BY_THE_WORD)
            && !run.has("ROOT ")
            && !run.has("gadget bound"),
        "{console}"
    );
}

/// Started before the modules, the petter takes a watchdog that turns up with one of them.
#[test]
fn a_watchdog_that_turns_up_after_the_petter_started_is_taken() {
    let Some(parts) = parts() else { return };
    let run = ends(
        &parts,
        &programs(),
        Scenario {
            late_watchdog: true,
            ..Scenario::plain("watchdog-late", Disk::Clean)
        },
    );
    let console = &run.seen.console;
    let at = |part: &str| {
        console
            .find(part)
            .unwrap_or_else(|| panic!("no {part:?}:\n{console}"))
    };
    assert!(
        at("lpoco-lease-petter: UNGUARDED: ") < at("lpoco-lease-petter: GUARDED: "),
        "{console}"
    );
    run.entered();
}

/// With no `panic=` on the command line and a watchdog nobody pets to a bite, the end of PID 1 still restarts: a root
/// whose init ends at once, and an exec that does not happen.
#[test]
fn a_panic_after_the_root_is_entered_restarts_with_no_panic_on_the_command_line() {
    let Some(parts) = parts() else { return };
    let programs = programs();
    for (name, disk, init) in [
        ("root-ends-at-once", Disk::Exits, Init::AsMade),
        ("exec-fails", Disk::Clean, Init::ExecFails),
    ] {
        let run = ends(
            &parts,
            &programs,
            Scenario {
                init,
                append: None,
                ..Scenario::plain(name, disk)
            },
        );
        assert!(
            run.has("Attempted to kill init") && run.has("Rebooting in 10 seconds"),
            "{name}:\n{}",
            run.seen.console
        );
    }
}

/// The self-test ends in poweroff: asked on the command line of an init with a root, it is not taken.
#[test]
fn the_self_test_asked_on_the_command_line_does_not_keep_the_root_from_being_entered() {
    let Some(parts) = parts() else { return };
    let run = ends(
        &parts,
        &programs(),
        Scenario {
            append: Some("bringup.selftest=1"),
            ..Scenario::plain("selftest-asked", Disk::Clean)
        },
    );
    run.entered();
}

/// `lpoco-health came-up` inside a root entered from storage, on the kernel's own /proc and /sys: the read-only
/// lower under the overlay is told from them, the lease the root writes holds the boot past the petter's window, and
/// the answer is not yet before that window and well after it. The bootloader and qbootctl are stand-ins.
#[test]
fn the_judge_of_a_storage_start_reads_this_kernel_s_own_proc_and_sys() {
    let Some(parts) = parts() else { return };
    let run = ends(
        &parts,
        &programs(),
        Scenario {
            append: Some(
                "androidboot.slot_suffix=_a root=PARTUUID=00000002-0000-0000-0000-000000000000",
            ),
            ..Scenario::plain("judged", Disk::Slots)
        },
    );
    let console = &run.seen.console;
    let answered = |said: &str| -> (serde_json::Value, String) {
        let line = console
            .lines()
            .find_map(|l| l.strip_prefix(said))
            .unwrap_or_else(|| panic!("no {said:?}:\n{console}"));
        let (answer, exit) = line.rsplit_once(" exit ").unwrap();
        (
            serde_json::from_str(answer).unwrap_or_else(|e| panic!("{e}: {answer}\n{console}")),
            exit.to_string(),
        )
    };
    assert!(run.has("WROTE 0"), "{console}");
    let (early, exit) = answered("EARLY ");
    assert_eq!(
        (early["verdict"].as_str(), exit.as_str()),
        (Some("not_yet"), "4"),
        "{early:#}"
    );
    let (late, exit) = answered("LATE ");
    assert_eq!(
        (late["verdict"].as_str(), exit.as_str()),
        (Some("well"), "0"),
        "{late:#}"
    );
    assert_eq!(late["root"]["node"], "vda2", "{late:#}");
    assert_eq!(late["root"]["partlabel"], "system_a", "{late:#}");
    assert_eq!(late["slot"]["letter"], "a", "{late:#}");
    assert_eq!(
        late["slot"]["sources"],
        serde_json::json!(["cmdline_slot_suffix", "root_partuuid"]),
        "{late:#}"
    );
    assert_eq!(late["petter"]["window_s"], JUDGED_WINDOW, "{late:#}");
    assert!(!run.has(BY_THE_WORD), "{console}");
    assert!(run.unchanged, "the judge wrote to the disk:\n{console}");
}
