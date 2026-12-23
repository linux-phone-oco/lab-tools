//! init-starts-a-program, run for real: the init `lpoco-bringup initramfs init` makes from a device.toml with
//! `[[boot.start]]` entries, packed by `initramfs build` and booted in QEMU on the host's kernel, its modules in
//! /modules.list as a phone's image lists them. The device is tests/fixtures/start/device.toml (walleye's, the file
//! says which part is from where) with these tests' own entries, whose program is a probe that reports from inside
//! the machine. The host kernel's dummy_hcd gives the gadget a controller, so the init runs to its end; with
//! `bringup.selftest=1` it then runs /selftest.sh (here a stand-in that says the init went on) and powers off.
//!
//! Needs qemu-system-x86_64, modprobe, zstd, the host's kernel with its modules and a static busybox built for the
//! host (~/Projects/walleye-build/busybox-x86_64, or BUSYBOX_X86_64); without one it says so and is not known yet -
//! BRINGUP_INIT_QEMU=required makes that a failure.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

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

struct Parts {
    kernel: PathBuf,
    busybox: PathBuf,
    /// The host's module files the list names, in the order they are loaded.
    modules: Vec<PathBuf>,
}

struct Seen {
    console: String,
    ended_by_itself: bool,
}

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

/// What the run needs from the host, or none (said) when a part is not there.
fn parts() -> Option<Parts> {
    let missing = |what: &str| -> Option<Parts> {
        let line = format!("skip bringup-init-qemu host {what}: not known yet");
        assert!(
            std::env::var("BRINGUP_INIT_QEMU").as_deref() != Ok("required"),
            "{line}"
        );
        eprintln!("{line}");
        None
    };
    for tool in ["qemu-system-x86_64", "modprobe", "zstd", "timeout"] {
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
    let mut kernels: Vec<PathBuf> = fs::read_dir("/usr/lib/modules")
        .into_iter()
        .flatten()
        .flatten()
        .map(|d| d.path())
        .filter(|d| d.join("vmlinuz").is_file())
        .collect();
    kernels.sort();
    let Some(folder) = kernels.pop() else {
        return missing("no host kernel under /usr/lib/modules");
    };
    let version = folder.file_name().unwrap().to_string_lossy().into_owned();
    let mut modules: Vec<PathBuf> = Vec::new();
    for name in [LATE_FOR].into_iter().chain(GADGET_MODULES) {
        let o = Command::new("modprobe")
            .args(["--set-version", &version, "--show-depends", name])
            .output()
            .unwrap();
        if !o.status.success() {
            return missing(&format!("no module {name} for {version}"));
        }
        for line in String::from_utf8_lossy(&o.stdout).lines() {
            let mut words = line.split_whitespace();
            if words.next() == Some("insmod") {
                let file = PathBuf::from(words.next().unwrap());
                if !modules.contains(&file) {
                    modules.push(file);
                }
            }
        }
    }
    Some(Parts {
        kernel: folder.join("vmlinuz"),
        busybox,
        modules,
    })
}

fn lpoco(args: &[&str], folder: &Path) {
    let o = Command::new(env!("CARGO_BIN_EXE_lpoco-bringup"))
        .args(args)
        .current_dir(folder)
        .output()
        .unwrap();
    assert!(
        o.status.success(),
        "lpoco-bringup {args:?}: {}",
        String::from_utf8_lossy(&o.stderr)
    );
}

/// The image of the fixture's device with these `[[boot.start]]` entries, booted until it ends.
fn boot(parts: &Parts, name: &str, entries: &str) -> Seen {
    let folder = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("start-qemu-{name}"));
    let _ = fs::remove_dir_all(&folder);
    fs::create_dir_all(&folder).unwrap();
    let base = DEVICE.split_once("\n[[boot.start]]").expect("the table").0;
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
    let mut list = Vec::new();
    for module in &parts.modules {
        let file = module.file_name().unwrap().to_string_lossy().into_owned();
        let plain = file.split_once(".ko").expect("a module file").0.to_string() + ".ko";
        // busybox's insmod reads a plain module on every host: unpacked here
        let done = Command::new("zstd")
            .args(["-d", "-q", "-f", "-o"])
            .arg(folder.join(&plain))
            .arg(module)
            .status()
            .unwrap();
        assert!(done.success(), "zstd -d {}", module.display());
        spec.push_str(&format!("file /lib/modules/{plain} {plain} 644 0 0\n"));
        list.push(format!("/lib/modules/{plain}"));
    }
    // the module the late program waits for is first, the one that is not there follows it
    list.insert(1, NOT_THERE.to_string());
    fs::write(folder.join("modules.list"), list.join("\n") + "\n").unwrap();
    fs::write(folder.join("spec"), spec).unwrap();
    lpoco(
        &["initramfs", "build", "--spec", "spec", "--out", "ramdisk"],
        &folder,
    );

    let console = folder.join("console.txt");
    let accel = if Path::new("/dev/kvm")
        .metadata()
        .is_ok_and(|m| !m.permissions().readonly())
    {
        "kvm"
    } else {
        "tcg"
    };
    let status = Command::new("timeout")
        .args(["180", "qemu-system-x86_64", "-machine"])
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
        .arg(folder.join("ramdisk"))
        .arg("-serial")
        .arg(format!("file:{}", console.display()))
        .args([
            "-append",
            "console=ttyS0 loglevel=5 panic=-1 bringup.selftest=1",
        ])
        .stdin(Stdio::null())
        .status()
        .unwrap();
    Seen {
        console: String::from_utf8_lossy(&fs::read(&console).unwrap_or_default()).replace('\r', ""),
        ended_by_itself: status.success(),
    }
}

#[test]
fn a_program_runs_with_its_arguments_over_the_mounts_and_after_its_module_and_the_init_goes_on() {
    let Some(parts) = parts() else { return };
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
fn a_program_that_ends_with_restart_has_the_disks_synced_and_the_machine_reset_by_sysrq() {
    let Some(parts) = parts() else { return };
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
fn where_sysrq_does_not_reset_the_machine_reboot_does() {
    let Some(parts) = parts() else { return };
    // the probe puts /dev/null over the sysrq trigger before it ends: both writes are lost
    let seen = restarted(&parts, "no-sysrq");
    let console = &seen.console;
    assert!(
        seen.has("reboot: Restarting system") && !seen.has("sysrq: Resetting"),
        "{console}"
    );
}
