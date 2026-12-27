//! init-starts-a-program, run for real: the init `lpoco-bringup initramfs init` makes from a device.toml with
//! `[[boot.start]]` entries, packed by `initramfs build` and booted in QEMU on the host's kernel, its modules in
//! /modules.list as a phone's image lists them. The device is tests/fixtures/start/device.toml (walleye's, the file
//! says which part is from where) with these tests' own entries, whose program is a probe that reports from inside
//! the machine. The host kernel's dummy_hcd gives the gadget a controller, so the init runs to its end; with
//! `bringup.selftest=1` it then runs /selftest.sh (here a stand-in that says the init went on) and powers off.
//!
//! The harness, and what it needs from the host, is tests/common.

mod common;

use common::{lpoco, Parts, Seen};
use std::fs;
use std::path::{Path, PathBuf};

const DEVICE: &str = include_str!("fixtures/start/device.toml");

/// The modules that give the gadget of the fixture a controller and its functions.
const GADGET_MODULES: [&str; 3] = ["dummy_hcd", "usb_f_acm", "usb_f_ecm"];
/// A module of its own, nothing else needs it: its file is `virtio-rng.ko`, its name `virtio_rng`.
const LATE_FOR: &str = "virtio_rng";
/// Named in /modules.list and not in the ramdisk: its insmod fails and the init says so, a mark of where the
/// module loop stood.
const NOT_THERE: &str = "/lib/modules/not-there.ko";

/// The program the entries start: it says what was mounted when it started, its arguments, whether the module was
/// loaded, and ends with status 7.
const PROBE: &str = "#!/bin/busybox sh
tag=$1; shift
tell() { echo \"PROBE $tag $*\" > /dev/kmsg; }
for m in /proc /sys /dev; do grep -q \" $m \" /proc/mounts && tell \"mounted $m\"; done
for a; do tell \"arg [$a]\"; done
grep -q '^virtio_rng ' /proc/modules && tell 'module loaded'
[ $tag = no-sysrq ] && mount -o bind /dev/null /proc/sysrq-trigger
tell ends
exit 7
";

/// It waits longer than a whole fall back takes (1 s, then 5 s, then reboot), so a restart comes before it.
const WENT_ON: &str = "#!/bin/busybox sh
sleep 12
echo INIT-WENT-ON > /dev/console
";

impl Seen {
    /// What the init's own `say` wrote, in order, as the kernel log has it: a record there is printed whole, while
    /// the line `say` writes to the console beside it can be cut in by one. So is what the probe tells.
    fn said(&self) -> Vec<&str> {
        self.console
            .split("] walleye-init: ")
            .skip(1)
            .filter_map(|after| after.lines().next())
            .collect()
    }

    fn has(&self, part: &str) -> bool {
        self.console.contains(part)
    }
}

fn parts() -> Parts {
    let wanted: Vec<&str> = [LATE_FOR].into_iter().chain(GADGET_MODULES).collect();
    common::parts(&wanted)
}

/// The image of the fixture's device with these `[[boot.start]]` entries, booted until it ends.
fn boot(parts: &Parts, name: &str, entries: &str) -> Seen {
    boot_with(parts, name, "", entries, &[], "bringup.selftest=1")
}

/// The same with these lines in its `[boot]` and these programs of the host in its ramdisk, each at its path there;
/// `append` is the kernel's command line. Without the self-test the machine ends only by a restart.
fn boot_with(
    parts: &Parts,
    name: &str,
    boot_lines: &str,
    entries: &str,
    programs: &[(&str, &Path)],
    append: &str,
) -> Seen {
    let folder = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("start-qemu-{name}"));
    let _ = fs::remove_dir_all(&folder);
    fs::create_dir_all(&folder).unwrap();
    let base = DEVICE
        .split_once("\n[[boot.start]]")
        .expect("the table")
        .0
        .replace("\n[boot]\n", &format!("\n[boot]\n{boot_lines}"));
    fs::write(folder.join("device.toml"), format!("{base}\n{entries}")).unwrap();
    lpoco(&["initramfs", "init", "--out", "init"], &folder);
    lpoco(&["initramfs", "files", "--out", "files"], &folder);
    fs::copy(&parts.busybox, folder.join("busybox")).unwrap();
    fs::write(folder.join("probe"), PROBE).unwrap();
    fs::write(folder.join("selftest.sh"), WENT_ON).unwrap();

    let mut spec = String::new();
    for dir in ["bin", "dev", "etc", "lib", "lib/modules", "proc", "sys"] {
        spec.push_str(&format!("dir /{dir} 755 0 0\n"));
    }
    spec.push_str(
        "file /init init 755 0 0\n\
         file /bin/busybox busybox 755 0 0\n\
         file /bin/probe probe 755 0 0\n\
         file /selftest.sh selftest.sh 755 0 0\n\
         file /etc/udhcpd.conf files/udhcpd.conf 644 0 0\n\
         file /modules.list modules.list 644 0 0\n",
    );
    let (lines, mut list) = common::modules(parts, &folder);
    spec.push_str(&lines);
    // the module the late program waits for is loaded (after what it needs), the one that is not there follows it
    let late = list
        .iter()
        .position(|line| line.ends_with("/virtio-rng.ko"))
        .map_or(1, |at| at + 1);
    list.insert(late, NOT_THERE.to_string());
    fs::write(folder.join("modules.list"), list.join("\n") + "\n").unwrap();
    for (n, (to, from)) in programs.iter().enumerate() {
        fs::copy(from, folder.join(format!("program-{n}"))).unwrap();
        spec.push_str(&format!("file {to} program-{n} 755 0 0\n"));
    }
    let sources: Vec<&Path> = programs.iter().map(|(_, from)| *from).collect();
    let mut made = ["/bin", "/lib", "/lib/modules"].map(String::from).to_vec();
    spec.push_str(&common::libraries(&sources, &folder, &mut made));
    fs::write(folder.join("spec"), spec).unwrap();
    lpoco(
        &["initramfs", "build", "--spec", "spec", "--out", "ramdisk"],
        &folder,
    );
    common::run(parts, &folder, append, &[])
}

/// What the kernel says of a reboot(2) RESTART2 with the word.
const BY_THE_WORD: &str = "reboot: Restarting system with command 'bootloader'";
const DECLARED: &str = "fall_back = \"bootloader\"\n";

#[test]
#[cfg_attr(lpoco_no_vm, ignore = "needs a kernel, a static busybox and QEMU")]
fn by_the_word_a_program_that_ends_with_restart_has_the_machine_restarted_with_it() {
    let parts = parts();
    let restart2 = common::built("lpoco-ffs-acm", "restart2");
    let seen = boot_with(
        &parts,
        "by-the-word",
        DECLARED,
        "[[boot.start]]\nrun = [\"/bin/probe\", \"word\"]\non_exit = \"restart\"\n",
        &[("/bin/restart2", &restart2)],
        "bringup.selftest=1",
    );
    let console = &seen.console;
    assert!(seen.ended_by_itself, "the machine hung:\n{console}");
    assert!(
        seen.said()
            .contains(&"/bin/probe ended (7): self-reboot now"),
        "{console}"
    );
    assert!(seen.has(BY_THE_WORD), "{console}");
    assert!(
        !seen.has("sysrq: Resetting") && !seen.has("INIT-WENT-ON") && !seen.has("Kernel panic"),
        "{console}"
    );
}

#[test]
#[cfg_attr(lpoco_no_vm, ignore = "needs a kernel, a static busybox and QEMU")]
fn by_the_word_a_restart2_that_does_not_restart_is_followed_by_the_sysrq() {
    let parts = parts();
    let hangs = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("restart2-hangs");
    fs::write(
        &hangs,
        "#!/bin/busybox sh\necho \"PROBE restart2 $*\" > /dev/kmsg\nexec sleep 600\n",
    )
    .unwrap();
    // no self-test: the init stays, so only the sysrq can end the machine
    let seen = boot_with(
        &parts,
        "word-hangs",
        DECLARED,
        "[[boot.start]]\nrun = [\"/bin/probe\", \"word\"]\non_exit = \"restart\"\n",
        &[("/bin/restart2", &hangs)],
        "",
    );
    let console = &seen.console;
    assert!(seen.ended_by_itself, "the machine hung:\n{console}");
    assert!(
        seen.has("PROBE restart2 --command bootloader") && seen.has("sysrq: Resetting"),
        "{console}"
    );
    assert!(!seen.has("reboot: Restarting system"), "{console}");
}

#[test]
#[cfg_attr(lpoco_no_vm, ignore = "needs a kernel, a static busybox and QEMU")]
fn by_the_word_the_petter_falls_back_with_it_from_the_fall_back_boot_declares() {
    let parts = parts();
    let restart2 = common::built("lpoco-ffs-acm", "restart2");
    let petter = common::built("lpoco-lease-petter", "lpoco-lease-petter");
    // the line names no --fall-back; with no watchdog of that name the window ends the boot
    let line = [
        "/bin/lpoco-lease-petter",
        "--window",
        "5",
        "--hard-limit",
        "none",
        "--lease-ahead",
        "10",
        "--lease",
        "/run/lease",
        "--watchdog",
        "/dev/watchdog9",
        "--watchdog-driver",
        "none",
    ];
    let seen = boot_with(
        &parts,
        "word-petter",
        DECLARED,
        &format!(
            "[[boot.start]]\nrun = {}\non_exit = \"restart\"\n",
            toml::Value::from(line.to_vec())
        ),
        &[
            ("/bin/restart2", &restart2),
            ("/bin/lpoco-lease-petter", &petter),
        ],
        "",
    );
    let console = &seen.console;
    assert!(seen.ended_by_itself, "the machine hung:\n{console}");
    assert!(
        seen.has("lpoco-lease-petter: restarting by the word bootloader") && seen.has(BY_THE_WORD),
        "{console}"
    );
}

#[test]
#[cfg_attr(lpoco_no_vm, ignore = "needs a kernel, a static busybox and QEMU")]
fn a_program_runs_with_its_arguments_over_the_mounts_and_after_its_module_and_the_init_goes_on() {
    let parts = parts();
    let seen = boot(
        &parts,
        "goes-on",
        &format!(
            "[[boot.start]]\nrun = [\"/bin/probe\", \"all\", \"a b\", \"it's \\\"q\\\"\", \"$HOME; reboot -f\"]\non_exit = \"nothing\"\n\
             [[boot.start]]\nafter = \"{LATE_FOR}\"\nrun = [\"/bin/probe\", \"late\"]\non_exit = \"nothing\"\n\
             [[boot.start]]\nafter = \"never_listed\"\nrun = [\"/bin/probe\", \"unlisted\"]\non_exit = \"nothing\"\n"
        ),
    );
    let console = &seen.console;
    assert!(seen.ended_by_itself, "the machine hung:\n{console}");
    for tag in ["all", "late", "unlisted"] {
        for mount in ["/proc", "/sys", "/dev"] {
            assert!(
                seen.has(&format!("PROBE {tag} mounted {mount}")),
                "{tag} {mount}:\n{console}"
            );
        }
        assert!(seen.has(&format!("PROBE {tag} ends")), "{tag}:\n{console}");
    }
    for arg in ["a b", "it's \"q\"", "$HOME; reboot -f"] {
        assert!(
            seen.has(&format!("PROBE all arg [{arg}]")),
            "{arg}:\n{console}"
        );
    }
    assert!(seen.has("PROBE late module loaded"), "{console}");
    // the late program is started where its module was loaded: the one start before the loop's next module failed
    let said = seen.said();
    let failed = said
        .iter()
        .position(|l| l.contains(&format!("insmod {NOT_THERE} failed")))
        .unwrap_or_else(|| panic!("the loop did not reach the next module:\n{console}"));
    let starts: Vec<usize> = (0..said.len())
        .filter(|&i| said[i] == "starting /bin/probe")
        .collect();
    assert_eq!(starts.len(), 3, "{console}");
    assert!(starts[0] < failed && failed < starts[1], "{said:?}");
    assert!(
        seen.has("module never_listed was not loaded from /modules.list"),
        "{console}"
    );
    // each ended with 7 and that did nothing: the init went to its end and powered off
    assert!(
        seen.has("INIT-WENT-ON") && seen.has("reboot: Power down"),
        "{console}"
    );
    assert!(
        !seen.has("reboot: Restarting system") && !seen.has("self-reboot"),
        "{console}"
    );
}

/// A boot with one `on_exit = "restart"` probe of this tag: it ran, its end was said, and the machine ended by
/// itself before the init got further.
fn restarted(parts: &Parts, tag: &str) -> Seen {
    let seen = boot(
        parts,
        tag,
        &format!("[[boot.start]]\nrun = [\"/bin/probe\", \"{tag}\"]\non_exit = \"restart\"\n"),
    );
    let console = &seen.console;
    assert!(seen.ended_by_itself, "the machine hung:\n{console}");
    assert!(seen.has(&format!("PROBE {tag} ends")), "{console}");
    // only the kernel log gets this line: the program's status, then what follows
    assert!(
        seen.said()
            .contains(&"/bin/probe ended (7): self-reboot now"),
        "no kernel-log line:\n{console}"
    );
    assert!(
        !seen.has("INIT-WENT-ON") && !seen.has("Kernel panic"),
        "{console}"
    );
    seen
}

#[test]
#[cfg_attr(lpoco_no_vm, ignore = "needs a kernel, a static busybox and QEMU")]
fn a_program_that_ends_with_restart_has_the_disks_synced_and_the_machine_reset_by_sysrq() {
    let parts = parts();
    let seen = restarted(&parts, "ended");
    let console = &seen.console;
    let at = |part: &str| {
        console
            .find(part)
            .unwrap_or_else(|| panic!("no {part}:\n{console}"))
    };
    assert!(
        at("ended (7)") < at("sysrq: Emergency Sync")
            && at("sysrq: Emergency Sync") < at("sysrq: Resetting"),
        "{console}"
    );
    // reboot(2) was never reached: it would have said so
    assert!(!seen.has("reboot: Restarting system"), "{console}");
}

#[test]
#[cfg_attr(lpoco_no_vm, ignore = "needs a kernel, a static busybox and QEMU")]
fn where_sysrq_does_not_reset_the_machine_reboot_does() {
    let parts = parts();
    // the probe puts /dev/null over the sysrq trigger before it ends: both writes are lost
    let seen = restarted(&parts, "no-sysrq");
    let console = &seen.console;
    assert!(
        seen.has("reboot: Restarting system") && !seen.has("sysrq: Resetting"),
        "{console}"
    );
}
