//! The petter across a real hand-over, in QEMU on the host's kernel: a ramdisk starts it, a root is mounted,
//! and busybox's switch_root as PID 1 hands over (tests/stand-in). Carried from google-walleye-lab's
//! tools/walleye-petter/tests/handover.rs at b9c3b999 (item walleye-ram-boot-held-by-a-host-lease), where the shim
//! and the hand-over were that lab's own files and the petter line its image's init's: here the stand-in init holds
//! both, the line in the same shape.
//! Sources of what is expected: the rule's values are this test's own (window 8, lease reach 4, beat 1); that a
//! process the ramdisk started is left in the emptied ramdisk is research walleye-petter-is-stranded-after-switch-root.
//! Needs qemu-system-x86_64, cpio, ldd, the host's kernel image and the recorded busybox built for the host
//! (~/Projects/walleye-build/busybox-x86_64, or BUSYBOX_X86_64); without one it says so and is not known yet -
//! LEASE_PETTER_HANDOVER=required makes that a failure.

use lpoco_lease_petter::klog::UNGUARDED;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

const WINDOW: u64 = 8;
const AHEAD: u64 = 4;
/// The lease's file on every scenario's line.
const LEASE: &str = "/run/lease-petter/lease";
/// The watchdog's stand-in in the machine (tests/stand-in/init): a node with the second serial port's number, so
/// every pet is a byte counted on the host, and a sysfs entry for it bound to the stand-in's driver.
const WATCHDOG: &str = "/dev/watchdog0";
const DRIVER: &str = "stand_in_wdt";
/// The stand-in's entry becomes the PMIC watchdog's driver as watchdog0, and qcom_wdt is watchdog1.
const SWAPPED: &str = "d=$w/.drivers; rm $w/.devices/stand-in.watchdog/driver; mkdir -p $d/pm8916-wdt $d/qcom_wdt $w/.devices/apss.watchdog $w/watchdog1; ln -s ../../.drivers/pm8916-wdt $w/.devices/stand-in.watchdog/driver; ln -s ../../.drivers/qcom_wdt $w/.devices/apss.watchdog/driver; ln -s ../.devices/apss.watchdog $w/watchdog1/device; echo 4:66 > $w/watchdog1/dev";

/// The stand-in's entry becomes surya's: the device 17c10000.watchdog bound to qcom_wdt, and no identity file.
const AS_SURYA: &str = "rm $w/watchdog0/identity $w/watchdog0/device; mkdir -p $w/.drivers/qcom_wdt $w/.devices/17c10000.watchdog; ln -s ../../.drivers/qcom_wdt $w/.devices/17c10000.watchdog/driver; ln -s ../.devices/17c10000.watchdog $w/watchdog0/device";
/// The stand-in's watchdog has no driver when the petter starts, and gets it 2 s later.
const BOUND_LATE: &str = "rm $w/.devices/stand-in.watchdog/driver; (sleep 2; ln -s ../../.drivers/stand_in_wdt $w/.devices/stand-in.watchdog/driver) &";

struct Scenario {
    name: &'static str,
    root: &'static str,
    hard: u64,
    renew: String,
    install: String,
    watchdog: &'static str,
    driver: &'static str,
    /// What the init does to the stand-in's sysfs entry (`$w`) before it starts the petter.
    sysfs: &'static str,
    /// The petter's arguments when they are not the scenario's bounds: a line the program refuses.
    args: Option<&'static str>,
}

/// A boot whose install is done well inside the window, with no lease: what every scenario starts from.
fn scenario(name: &'static str) -> Scenario {
    Scenario {
        name,
        root: "/mm",
        hard: 40,
        renew: String::new(),
        install: "sleep 3".into(),
        watchdog: WATCHDOG,
        driver: DRIVER,
        sysfs: "",
        args: None,
    }
}

/// A line the program refuses; the install waits, so the refusal's restart comes before any root is up.
fn refused_line(name: &'static str, args: &'static str) -> Scenario {
    Scenario {
        install: "sleep 30".into(),
        args: Some(args),
        ..scenario(name)
    }
}

struct Seen {
    console: String,
    pets: usize,
    ended_by_itself: bool,
}

impl Seen {
    /// The uptime and the reason of the petter's one fall-back line.
    fn fell_back(&self) -> (u64, String) {
        let line = self
            .console
            .lines()
            .find(|l| l.contains("lpoco-lease-petter: falling back at "))
            .unwrap_or_else(|| panic!("no fall-back line on the console:\n{}", self.console));
        let rest = line.split("falling back at ").nth(1).unwrap();
        let (at, why) = rest.split_once(" s: ").unwrap();
        (at.parse().unwrap(), why.trim().to_string())
    }

    /// The petter's GUARDED and UNGUARDED lines, in order.
    fn contract_lines(&self) -> Vec<&str> {
        self.console
            .lines()
            .filter(|l| {
                l.contains("lpoco-lease-petter: GUARDED: ")
                    || l.contains("lpoco-lease-petter: UNGUARDED: ")
            })
            .collect()
    }
}

/// The lease's folder, which the host's write makes.
fn lease_folder() -> &'static str {
    LEASE.rsplit_once('/').unwrap().0
}

fn renew_until(uptime: u64) -> String {
    let folder = lease_folder();
    format!(
        "while up=$(cut -d. -f1 /proc/uptime); [ $up -lt {uptime} ]; do mkdir -p {folder} && echo $((up + {AHEAD})) > {LEASE}; sleep 1; done"
    )
}

#[test]
fn the_petter_holds_the_root_by_the_lease_and_falls_back_without_it() {
    let Some(parts) = parts() else { return };
    let scenarios = [
        scenario("no-lease"),
        Scenario {
            renew: renew_until(14),
            ..scenario("renewed-then-quiet")
        },
        Scenario {
            hard: 16,
            renew: renew_until(1000),
            ..scenario("renewed-forever")
        },
        Scenario {
            renew: format!("mkdir -p {} && echo 99999 > {LEASE}", lease_folder()),
            ..scenario("too-far")
        },
        Scenario {
            root: "/nowhere",
            renew: renew_until(14),
            ..scenario("never-entered")
        },
        Scenario {
            install: renew_until(11),
            ..scenario("long-install")
        },
        refused_line("petter-refuses-its-line", "--window 8 --hard-limit 40"),
        Scenario {
            watchdog: "/dev/nowhere",
            ..scenario("watchdog-not-there")
        },
        refused_line(
            "line-without-lease",
            "--window 8 --hard-limit 40 --lease-ahead 4 --watchdog /dev/watchdog0 --watchdog-driver stand_in_wdt",
        ),
        refused_line(
            "line-without-watchdog",
            "--window 8 --hard-limit 40 --lease-ahead 4 --lease /run/lease-petter/lease --watchdog-driver stand_in_wdt",
        ),
        refused_line(
            "line-without-driver",
            "--window 8 --hard-limit 40 --lease-ahead 4 --lease /run/lease-petter/lease --watchdog /dev/watchdog0",
        ),
        Scenario {
            driver: "qcom_wdt",
            ..scenario("another-driver")
        },
        // the same watchdog, its number gone from sysfs: nothing says what the node is
        Scenario {
            sysfs: "rm $w/watchdog0/dev",
            ..scenario("sysfs-cannot-say")
        },
        // surya's case on a kernel that numbers the PMIC's first: the line names the APSS watchdog's driver
        Scenario {
            driver: "qcom_wdt",
            sysfs: SWAPPED,
            ..scenario("watchdogs-swapped")
        },
        // a device link ending in ".watchdog", no identity and no driver link: a driver is not guessed from a name
        Scenario {
            driver: "qcom_wdt",
            sysfs: "rm $w/.devices/stand-in.watchdog/driver $w/watchdog0/identity",
            ..scenario("no-driver-named")
        },
        Scenario {
            driver: "qcom_wdt",
            sysfs: AS_SURYA,
            ..scenario("surya-shape")
        },
        // the line names a driver the stand-in has not, and the host renews the lease for as long as the root lives
        Scenario {
            driver: "qcom_wdt",
            renew: renew_until(1000),
            ..scenario("unguarded-renewed")
        },
        // the driver is bound 2 s after the petter started; the host renews until uptime 14
        Scenario {
            sysfs: BOUND_LATE,
            renew: renew_until(14),
            ..scenario("taken-late")
        },
        // a default boot's line: no hard limit, and the fall back carries the word, from the emptied ramdisk after
        // the hand-over
        Scenario {
            args: Some("--window 8 --hard-limit none --lease-ahead 4 --beat 1 --lease /run/lease-petter/lease --watchdog /dev/watchdog0 --watchdog-driver stand_in_wdt --root /mm --fall-back bootloader"),
            ..scenario("by-the-word")
        },
    ];
    let seen: Vec<Seen> = std::thread::scope(|s| {
        let runs: Vec<_> = scenarios
            .iter()
            .map(|sc| s.spawn(|| run(&parts, sc)))
            .collect();
        runs.into_iter().map(|r| r.join().unwrap()).collect()
    });
    for (sc, seen) in scenarios.iter().zip(&seen) {
        assert!(
            sc.args.is_some() || seen.console.contains("ROOT-UP"),
            "{}: the root never came up:\n{}",
            sc.name,
            seen.console
        );
        assert!(
            seen.ended_by_itself,
            "{}: the machine was not restarted by the petter:\n{}",
            sc.name, seen.console
        );
    }
    let [no_lease, quiet, forever, too_far, never_entered, long_install, refused, no_watchdog, unnamed_lease, unnamed_watchdog, unnamed_driver, another_driver, cannot_say, swapped, no_driver, as_surya, renewed_unguarded, taken_late, by_the_word] =
        &seen[..]
    else {
        unreachable!()
    };

    // a line that names no lease, watchdog or driver is refused before anything is opened: not one pet, no watchdog
    // said to be found or held, and the line's own restart follows
    for (seen, flag) in [
        (unnamed_lease, "--lease"),
        (unnamed_watchdog, "--watchdog"),
        (unnamed_driver, "--watchdog-driver"),
    ] {
        assert!(
            seen.console
                .contains(&format!("required and not given: {flag}"))
                && seen
                    .console
                    .contains("the petter ended (2): self-reboot now")
                && !seen.console.contains("found the watchdog")
                && !seen.console.contains("holding the watchdog")
                && seen.pets == 0,
            "no {flag}: {} pets\n{}",
            seen.pets,
            seen.console
        );
    }

    // nothing is opened for a watchdog that is not there, is of another driver or sysfs cannot speak for: not one
    // byte reaches it, one line of the kernel log says so by its word and that the lease is not read, and the window
    // ends the boot by the same fall back, whatever the host renews
    for (name, seen, said) in [
        (
            "watchdog-not-there",
            no_watchdog,
            "no watchdog at /dev/nowhere: there is no such device",
        ),
        (
            "another-driver",
            another_driver,
            "not opening the watchdog /dev/watchdog0: sysfs says watchdog0, driver stand_in_wdt, device stand-in.watchdog, identity stand-in; the driver asked for is qcom_wdt",
        ),
        (
            "sysfs-cannot-say",
            cannot_say,
            "not opening the watchdog /dev/watchdog0: sysfs knows no watchdog of its device number 4:65; the driver asked for is stand_in_wdt",
        ),
        (
            "watchdogs-swapped",
            swapped,
            "not opening the watchdog /dev/watchdog0: sysfs says watchdog0, driver pm8916-wdt, device stand-in.watchdog, identity stand-in; the driver asked for is qcom_wdt",
        ),
        (
            "no-driver-named",
            no_driver,
            "not opening the watchdog /dev/watchdog0: sysfs says watchdog0, driver not known, device stand-in.watchdog, identity not known; the driver asked for is qcom_wdt",
        ),
        (
            "unguarded-renewed",
            renewed_unguarded,
            "not opening the watchdog /dev/watchdog0: sysfs says watchdog0, driver stand_in_wdt, device stand-in.watchdog, identity stand-in; the driver asked for is qcom_wdt",
        ),
    ] {
        let (at, why) = seen.fell_back();
        assert!(
            seen.pets == 0 && !seen.console.contains("holding the watchdog"),
            "{name}: {} pets\n{}",
            seen.pets,
            seen.console
        );
        // looked at again every beat, written at each change of the reason alone (the root's empty /dev is one, the
        // hand-over bringing sysfs back another): the first and the last say this one
        let lines = seen.contract_lines();
        let is_this = |line: &&str| line.contains(&format!("lpoco-lease-petter: {UNGUARDED}: {said}"));
        let text = |line: &str| line.split_once("] ").map(|(_, text)| text.to_string());
        assert!(
            lines.first().is_some_and(is_this)
                && lines.last().is_some_and(is_this)
                && lines.windows(2).all(|two| text(two[0]) != text(two[1]))
                && lines.iter().all(|line| {
                    line.contains("lpoco-lease-petter: UNGUARDED: ")
                        && line.contains("the lease is not read")
                }),
            "{name}: {lines:?}\n{}",
            seen.console
        );
        assert!(
            (WINDOW..=WINDOW + 1).contains(&at) && why.contains("no watchdog held"),
            "{name}: {at} {why}"
        );
        assert!(
            !seen.console.contains("lease taken") && !seen.console.contains("lease not taken"),
            "{name}: the lease was read:\n{}",
            seen.console
        );
        assert!(
            seen.console.contains("sysrq: Resetting"),
            "{name}: not the petter's own fall back:\n{}",
            seen.console
        );
    }
    // surya's sysfs has no identity file: the driver link decides, and the watchdog is opened and petted as usual
    let (at, why) = as_surya.fell_back();
    assert!(
        (WINDOW..=WINDOW + 1).contains(&at)
            && why.contains("no lease was taken")
            && as_surya.pets as u64 >= at - 3
            && as_surya.console.contains(
                "found the watchdog /dev/watchdog0: watchdog0, driver qcom_wdt, device 17c10000.watchdog, identity not known - opening it"
            )
            && as_surya.console.contains("holding the watchdog /dev/watchdog0"),
        "surya-shape: {at} {why}, {} pets\n{}",
        as_surya.pets,
        as_surya.console
    );

    // the kernel says which word it was restarted with (kernel/reboot.c, `reboot: Restarting system with command`)
    let (at, why) = by_the_word.fell_back();
    assert!(
        (WINDOW..=WINDOW + 1).contains(&at)
            && why.contains("no lease was taken")
            && by_the_word.console.contains("ROOT-UP")
            && by_the_word
                .console
                .contains("lpoco-lease-petter: entered the root")
            && by_the_word
                .console
                .contains("Restarting system with command 'bootloader'")
            && !by_the_word.console.contains("sysrq: Resetting"),
        "by-the-word: {at} {why}\n{}",
        by_the_word.console
    );

    // a petter that holds its watchdog never writes the word
    for seen in [
        no_lease,
        quiet,
        forever,
        too_far,
        never_entered,
        long_install,
        as_surya,
    ] {
        assert!(!seen.console.contains(UNGUARDED), "{}", seen.console);
    }

    // the two lines a run reads, word for word: one GUARDED in a boot that holds its watchdog from the start, none
    // in one that never does
    let guarded = "lpoco-lease-petter: GUARDED: /dev/watchdog0 stand_in_wdt stand-in.watchdog";
    for seen in [
        no_lease,
        quiet,
        forever,
        too_far,
        never_entered,
        long_install,
    ] {
        let said = seen.contract_lines();
        assert!(
            matches!(said[..], [line] if line.ends_with(guarded)),
            "{said:?}\n{}",
            seen.console
        );
    }
    let said = as_surya.contract_lines();
    assert!(
        matches!(said[..], [line] if line.ends_with("lpoco-lease-petter: GUARDED: /dev/watchdog0 qcom_wdt 17c10000.watchdog")),
        "{said:?}\n{}",
        as_surya.console
    );

    // a watchdog whose driver is bound only after the petter started, before the window: the last of the two lines
    // says GUARDED, and from then on the lease holds the boot past the window until it lapses
    let said = taken_late.contract_lines();
    assert!(
        matches!(said[..], [first, .., last]
            if first.contains("lpoco-lease-petter: UNGUARDED: not opening the watchdog /dev/watchdog0: sysfs says watchdog0, driver not known,")
                && last.ends_with(guarded)),
        "{said:?}\n{}",
        taken_late.console
    );
    let (at, why) = taken_late.fell_back();
    assert!(
        (17..=19).contains(&at) && why.contains("lapsed") && taken_late.pets > 0,
        "taken-late: {at} {why}, {} pets\n{}",
        taken_late.pets,
        taken_late.console
    );

    // a petter that could not start (its line lacks a bound: it ends 2 at once) is followed by the line's own
    // restart, before any root is up: the image never stays up with no deadman
    assert!(
        refused
            .console
            .contains("the petter ended (2): self-reboot now")
            && !refused.console.contains("ROOT-UP"),
        "petter-refuses-its-line:\n{}",
        refused.console
    );

    let (at, why) = no_lease.fell_back();
    assert!(
        (WINDOW..=WINDOW + 1).contains(&at) && why.contains("no lease was taken"),
        "no-lease: {at} {why}"
    );
    assert!(
        no_lease
            .console
            .contains("lpoco-lease-petter: entered the root"),
        "{}",
        no_lease.console
    );
    // which watchdog it is, is said before it is opened; that it holds it, after
    let found = no_lease.console.find(
        "lpoco-lease-petter: found the watchdog /dev/watchdog0: watchdog0, driver stand_in_wdt, device stand-in.watchdog, identity stand-in - opening it",
    );
    let holding = no_lease
        .console
        .find("lpoco-lease-petter: holding the watchdog /dev/watchdog0");
    assert!(
        matches!((found, holding), (Some(found), Some(holding)) if found < holding),
        "{}",
        no_lease.console
    );

    let (at, why) = quiet.fell_back();
    assert!(
        (17..=19).contains(&at) && why.contains("lapsed"),
        "renewed-then-quiet: {at} {why}\n{}",
        quiet.console
    );
    assert!(
        quiet.pets as u64 >= at - 3,
        "renewed-then-quiet: {} pets by {at} s",
        quiet.pets
    );

    let (at, why) = forever.fell_back();
    assert!(
        (16..=17).contains(&at) && why.contains("hard limit"),
        "renewed-forever: {at} {why}"
    );

    let (at, why) = too_far.fell_back();
    assert!(
        (WINDOW..=WINDOW + 1).contains(&at) && why.contains("no lease was taken"),
        "too-far: {at} {why}"
    );
    assert!(
        too_far
            .console
            .contains("lease not taken: deadline 99999 s is further ahead"),
        "{}",
        too_far.console
    );

    // left in the emptied ramdisk it reads no lease of the root, and still restarts the machine by its held handles
    let (at, why) = never_entered.fell_back();
    assert!(
        (WINDOW..=WINDOW + 1).contains(&at) && why.contains("no lease was taken"),
        "never-entered: {at} {why}"
    );
    assert!(
        !never_entered.console.contains("entered the root"),
        "{}",
        never_entered.console
    );

    // an install longer than the window, renewed over the ramdisk's shell after the petter entered the root: held, then the root is quiet
    let (at, why) = long_install.fell_back();
    assert!(
        (14..=16).contains(&at) && why.contains("lapsed"),
        "long-install: {at} {why}\n{}",
        long_install.console
    );
    assert!(
        long_install.console.find("ROOT-UP") < long_install.console.find("falling back"),
        "{}",
        long_install.console
    );
}

struct Parts {
    kernel: PathBuf,
    busybox: PathBuf,
    libraries: Vec<PathBuf>,
    work: PathBuf,
}

/// What the run needs from the host, or none (said) when a part is not there.
fn parts() -> Option<Parts> {
    let missing = |what: &str| -> Option<Parts> {
        let line = format!("skip lease-petter-handover host {what}: not known yet");
        assert!(
            std::env::var("LEASE_PETTER_HANDOVER").as_deref() != Ok("required"),
            "{line}"
        );
        eprintln!("{line}");
        None
    };
    for tool in ["qemu-system-x86_64", "cpio", "ldd"] {
        if Command::new("sh")
            .args(["-c", "command -v \"$1\" > /dev/null", "sh", tool])
            .status()
            .map_or(true, |s| !s.success())
        {
            return missing(&format!("no {tool}"));
        }
    }
    let busybox = std::env::var_os("BUSYBOX_X86_64")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(std::env::var_os("HOME").unwrap_or_default())
                .join("Projects/walleye-build/busybox-x86_64")
        });
    if !busybox.is_file() {
        return missing(&format!("no {}", busybox.display()));
    }
    let mut kernels: Vec<PathBuf> = std::fs::read_dir("/usr/lib/modules")
        .into_iter()
        .flatten()
        .flatten()
        .map(|d| d.path().join("vmlinuz"))
        .filter(|k| k.is_file())
        .collect();
    kernels.sort();
    let Some(kernel) = kernels.pop() else {
        return missing("no host kernel under /usr/lib/modules");
    };
    let ldd = Command::new("ldd")
        .arg(env!("CARGO_BIN_EXE_lpoco-lease-petter"))
        .output()
        .unwrap();
    let libraries = String::from_utf8_lossy(&ldd.stdout)
        .split_whitespace()
        .filter(|w| w.starts_with('/'))
        .map(PathBuf::from)
        .collect();
    let work = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("lease-petter-handover");
    let _ = std::fs::remove_dir_all(&work);
    Some(Parts {
        kernel,
        busybox,
        libraries,
        work,
    })
}

fn run(parts: &Parts, sc: &Scenario) -> Seen {
    let dir = parts.work.join(sc.name);
    let ramdisk = ramdisk(parts, sc, &dir);
    let console = dir.join("console.txt");
    let pets = dir.join("pets");
    let accel = if Path::new("/dev/kvm")
        .metadata()
        .is_ok_and(|m| !m.permissions().readonly())
    {
        "kvm"
    } else {
        "tcg"
    };
    let status = Command::new("timeout")
        .args(["120", "qemu-system-x86_64", "-machine"])
        .arg(format!("accel={accel}"))
        .args([
            "-cpu",
            "max",
            "-m",
            "512",
            "-display",
            "none",
            "-no-reboot",
            "-kernel",
        ])
        .arg(&parts.kernel)
        .arg("-initrd")
        .arg(&ramdisk)
        .arg("-serial")
        .arg(format!("file:{}", console.display()))
        .arg("-serial")
        .arg(format!("file:{}", pets.display()))
        .args(["-append", "console=ttyS0 loglevel=5 panic=-1"])
        .stdin(Stdio::null())
        .status()
        .unwrap();
    Seen {
        console: String::from_utf8_lossy(&std::fs::read(&console).unwrap_or_default())
            .replace('\r', ""),
        pets: std::fs::read(&pets).map_or(0, |p| p.len()),
        ended_by_itself: status.success(),
    }
}

/// The scenario's ramdisk: busybox, the petter with its libraries, the two stand-ins.
fn ramdisk(parts: &Parts, sc: &Scenario, dir: &Path) -> PathBuf {
    let here = Path::new(env!("CARGO_MANIFEST_DIR"));
    let tree = dir.join("tree");
    let pushed = tree.join("root-pushed");
    for folder in ["bin", "proc", "sys", "dev"] {
        std::fs::create_dir_all(tree.join(folder)).unwrap();
    }
    for folder in ["bin", "sbin", "proc", "sys", "dev", "run", "tmp"] {
        std::fs::create_dir_all(pushed.join(folder)).unwrap();
    }
    let args = sc.args.map(String::from).unwrap_or_else(|| {
        format!(
            "--window {WINDOW} --hard-limit {} --lease-ahead {AHEAD} --beat 1 --lease {LEASE} --root {} --watchdog {} --watchdog-driver {}",
            sc.hard, sc.root, sc.watchdog, sc.driver
        )
    });
    let stand_in =
        |name: &str| std::fs::read_to_string(here.join("tests/stand-in").join(name)).unwrap();
    std::fs::write(
        tree.join("init"),
        stand_in("init")
            .replace("@SYSFS@", sc.sysfs)
            .replace("@PETTER_ARGS@", &args)
            .replace("@INSTALL@", &sc.install),
    )
    .unwrap();
    std::fs::write(
        pushed.join("sbin/init"),
        stand_in("root-init").replace("@RENEW@", &sc.renew),
    )
    .unwrap();
    std::fs::copy(&parts.busybox, tree.join("bin/busybox")).unwrap();
    std::fs::copy(&parts.busybox, pushed.join("bin/busybox")).unwrap();
    std::fs::copy(
        env!("CARGO_BIN_EXE_lpoco-lease-petter"),
        tree.join("bin/lpoco-lease-petter"),
    )
    .unwrap();
    for library in &parts.libraries {
        let to = tree.join(library.strip_prefix("/").unwrap());
        std::fs::create_dir_all(to.parent().unwrap()).unwrap();
        std::fs::copy(library, to).unwrap();
    }
    for applet in ["sh", "mount", "mkdir", "cut", "echo", "sleep"] {
        std::os::unix::fs::symlink("busybox", pushed.join("bin").join(applet)).unwrap();
    }
    let out = dir.join("ramdisk.cpio");
    // every file of the tree was written by this test as mode 644: the programs become executable
    let packed = Command::new("sh")
        .args(["-c", "cd \"$1\" && chmod 755 init bin/* root-pushed/sbin/init root-pushed/bin/busybox && find . | cpio -o -H newc --quiet > \"$2\"", "sh"])
        .arg(&tree)
        .arg(&out)
        .status()
        .unwrap();
    assert!(packed.success(), "cpio did not pack {}", tree.display());
    out
}
