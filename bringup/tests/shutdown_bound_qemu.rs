//! The sysrq leg of a shutdown that ends in time (part shutdown-ends/sysrq), run for real in QEMU on the host's kernel: the host's own
//! systemd-shutdown as PID 1 (its kill of every process, its hooks, its reboot call), the package's hook and
//! lpoco-health, and a disk whose driver's shutdown does not return in time. Without the hook the machine is still
//! in its device shutdown when it is killed; with it, the machine is restarted by sysrq within the bound.
//!
//! The stand-in for a hanging .shutdown is the kernel's own scsi_debug: `sd`'s shutdown of its disk sends SYNCHRONIZE
//! CACHE, which scsi_debug is told to answer late (drivers/scsi/scsi_debug.c, `delay`, resp_sync_cache: only for a
//! disk written since its last sync). What it does not show: walleye's driver (ipa), its kernel and architecture, a
//! modem, or that walleye's sysrq b restarts it from that state.
//!
//! Needs what tests/common needs, the modules sd_mod and scsi_debug, and the systemd of the systemctl on PATH (its
//! lib/systemd/systemd-shutdown); without one the test fails, naming it. CI's runner has no virtual machine, so there
//! it is ignored.

mod common;

use common::{lpoco, Parts, Seen};
use std::fs;
use std::path::{Path, PathBuf};

const HOOK: &str = "lpoco-shutdown-bound";
const HOOK_SOURCE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../health/suite/lpoco-shutdown-bound"
);
/// The least bound the hook takes (health/src/shutdown_bound.rs), so the runs are short.
const BOUND_S: u64 = 10;
/// Past the bound: the second of the sync, and a loaded machine.
const MARGIN_S: u64 = 5;
/// A machine still running after this long was not ended by the bound: the flush's first timeout alone is 60 s
/// (drivers/scsi/sd.c, sd_sync_cache: twice the 30 s of a request, tried thrice).
const KILLED_S: u32 = 60;
/// Another hook of the reboot run takes longer than the bound: the bound counts from the end of all of them.
const SLOW_S: u64 = 14;
const SLOW_HOOK: &str = "00-slow";

const INIT: &str = "#!/bin/busybox sh
/bin/busybox mount -t proc proc /proc
/bin/busybox mount -t sysfs sys /sys
/bin/busybox mount -t devtmpfs dev /dev
for module in $(/bin/busybox cat /modules.list); do /bin/busybox insmod $module; done
n=0
while [ ! -b /dev/sda ] && [ $n -lt 30 ]; do /bin/busybox sleep 1; n=$((n+1)); done
/bin/busybox dd if=/dev/zero of=/dev/sda bs=4096 count=1 2>/dev/null
/bin/busybox sync
/bin/busybox sleep 1
# 100000 jiffies for a command, a twentieth of as many seconds for a flush
echo 100000 > /sys/bus/pseudo/drivers/scsi_debug/delay || echo INIT-NO-DELAY
echo INIT-GOES-DOWN
verb=$(/bin/busybox cat /verb)
# the watchdog's time as the manager hands it to systemd-shutdown, whose hooks inherit it
[ $verb = reboot ] && export WATCHDOG_USEC=30000000
exec /usr/lib/systemd/systemd-shutdown $verb
";

/// Where the program `tool` of PATH really is.
fn on_path(tool: &str) -> PathBuf {
    common::need(tool);
    let path = std::env::var_os("PATH").unwrap_or_default();
    std::env::split_paths(&path)
        .map(|d| d.join(tool))
        .find(|p| p.is_file())
        .and_then(|p| fs::canonicalize(p).ok())
        .unwrap_or_else(|| panic!("needs {tool} on PATH"))
}

/// The systemd-shutdown of the systemd whose systemctl is on PATH.
fn systemd_shutdown() -> PathBuf {
    let found = on_path("systemctl")
        .parent()
        .and_then(Path::parent)
        .map(|prefix| prefix.join("lib/systemd/systemd-shutdown"))
        .expect("systemctl lies in PREFIX/bin");
    assert!(found.is_file(), "needs {}", found.display());
    found
}

/// The folders this systemd-shutdown runs its hooks from, as it names them itself: a distribution may move them.
fn hook_folders(shutdown: &Path) -> Vec<String> {
    let folders: Vec<String> = fs::read(shutdown)
        .unwrap()
        .split(|&b| b == 0)
        .filter_map(|s| std::str::from_utf8(s).ok())
        .filter(|s| s.starts_with('/') && s.ends_with("/system-shutdown"))
        .map(String::from)
        .collect();
    assert!(
        !folders.is_empty(),
        "{} names no folder of hooks",
        shutdown.display()
    );
    folders
}

/// A machine that runs `verb` with the hook or without it, until it ends by itself or is killed.
fn boot(parts: &Parts, shutdown: &Path, name: &str, verb: &str, hooked: bool) -> Seen {
    let health = common::built("lpoco-health", "lpoco-health");
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("shutdown-bound-{name}"));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("init"), INIT).unwrap();
    fs::write(dir.join("verb"), format!("{verb}\n")).unwrap();
    fs::write(dir.join("bound"), format!("{BOUND_S}\n")).unwrap();
    fs::copy(&parts.busybox, dir.join("busybox")).unwrap();
    fs::copy(shutdown, dir.join("systemd-shutdown")).unwrap();
    fs::copy(&health, dir.join("lpoco-health")).unwrap();
    fs::copy(HOOK_SOURCE, dir.join("hook")).unwrap();

    let mut spec = String::new();
    let mut folders: Vec<String> = [
        "/bin",
        "/dev",
        "/etc",
        "/etc/lpoco-health",
        "/lib",
        "/lib/modules",
        "/proc",
        "/run",
        "/sys",
        "/tmp",
        "/usr",
        "/usr/bin",
        "/usr/lib",
        "/usr/lib/systemd",
    ]
    .map(String::from)
    .to_vec();
    for folder in &folders {
        spec.push_str(&format!("dir {folder} 755 0 0\n"));
    }
    let hooks = hook_folders(shutdown);
    for folder in &hooks {
        spec.push_str(&common::folders(&format!("{folder}/{HOOK}"), &mut folders));
    }
    spec.push_str(
        "file /init init 755 0 0\n\
         file /verb verb 644 0 0\n\
         file /bin/busybox busybox 755 0 0\n\
         slink /bin/sh busybox 777 0 0\n\
         file /usr/bin/lpoco-health lpoco-health 755 0 0\n\
         file /usr/lib/systemd/systemd-shutdown systemd-shutdown 755 0 0\n\
         file /etc/lpoco-health/shutdown-bound bound 644 0 0\n\
         file /modules.list modules.list 644 0 0\n",
    );
    let slow = format!("#!/bin/sh\n/bin/busybox sleep {SLOW_S}\n");
    fs::write(dir.join("slow"), slow).unwrap();
    for folder in &hooks {
        if hooked {
            spec.push_str(&format!("file {folder}/{HOOK} hook 755 0 0\n"));
        }
        if name == "reboot" {
            spec.push_str(&format!("file {folder}/{SLOW_HOOK} slow 755 0 0\n"));
        }
    }
    // umount's libraries too: systemd-shutdown opens libmount itself
    let umount = on_path("umount");
    spec.push_str(&common::libraries(
        &[shutdown, &health, &umount],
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
    common::run_within(
        KILLED_S,
        parts,
        &dir,
        // sd says its flush, where the hang is, at the notice level
        "console=ttyS0 loglevel=7 panic=-1",
        &[],
    )
}

/// The kernel's stamp of the first line that holds `said`, in seconds.
fn stamp(console: &str, said: &str) -> f64 {
    console
        .lines()
        .find(|l| l.contains(said))
        .and_then(|l| l.split_once('[')?.1.split_once(']')?.0.trim().parse().ok())
        .unwrap_or_else(|| panic!("no stamped line says {said:?}:\n{console}"))
}

const HANGS_IN: &str = "Synchronizing SCSI cache";
const RESTARTED_BY_SYSRQ: &str = "sysrq: Resetting";
const RESTARTED_BY_THE_KERNEL: &str = "reboot: Restarting system";

#[test]
#[cfg_attr(
    lpoco_no_vm,
    ignore = "needs a kernel, a static busybox, QEMU and systemd"
)]
fn a_shutdown_that_hangs_in_a_drivers_shutdown_is_ended_within_the_bound_only_with_the_hook() {
    let shutdown = systemd_shutdown();
    let parts = common::parts(&["sd_mod", "scsi_debug"]);
    // one machine at a time: each run's times are its own
    let unbounded = boot(&parts, &shutdown, "unbounded", "reboot", false);
    let reboot = boot(&parts, &shutdown, "reboot", "reboot", true);
    let poweroff = boot(&parts, &shutdown, "poweroff", "poweroff", true);

    // the hang is real: without the hook the machine stays in its device shutdown
    let console = &unbounded.console;
    assert!(console.contains(HANGS_IN), "{console}");
    assert!(!unbounded.ended_by_itself, "no hang to end:\n{console}");
    assert!(
        !console.contains(RESTARTED_BY_THE_KERNEL) && !console.contains(RESTARTED_BY_SYSRQ),
        "{console}"
    );

    let console = &reboot.console;
    assert!(
        reboot.ended_by_itself,
        "the bound did not end it:\n{console}"
    );
    assert!(console.contains(HANGS_IN), "{console}");
    assert!(
        console.contains("verb=reboot key=b"),
        "the hook did not fire:\n{console}"
    );
    assert!(!console.contains(RESTARTED_BY_THE_KERNEL), "{console}");
    assert!(
        console.contains("watchdog=30s"),
        "the hook was not handed the watchdog's time:\n{console}"
    );
    // the slow hook beside it is not cut: the bound counts from the end of systemd-shutdown's hooks
    let took = stamp(console, RESTARTED_BY_SYSRQ) - stamp(console, "ARMED boot=");
    let due = SLOW_S + BOUND_S;
    assert!(
        took >= (due - 1) as f64 && took <= (due + MARGIN_S) as f64,
        "restarted {took} s after it was armed:\n{console}"
    );

    let console = &poweroff.console;
    assert!(
        poweroff.ended_by_itself,
        "the bound did not end it:\n{console}"
    );
    assert!(console.contains("verb=poweroff key=o"), "{console}");
    // why a poweroff takes two keys: o powers off by another device shutdown, which waits behind the hung one, so b
    // has to follow it, the bound and 10 s on at the latest
    assert!(
        console.contains("verb=poweroff key=b"),
        "sysrq o alone ended a hung poweroff, against what the two steps rest on:\n{console}"
    );
    let took = stamp(console, RESTARTED_BY_SYSRQ) - stamp(console, "ARMED boot=");
    assert!(
        took <= (BOUND_S + 10 + MARGIN_S) as f64,
        "restarted {took} s after it was armed:\n{console}"
    );
}
