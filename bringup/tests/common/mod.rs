//! The generated init booted in QEMU on the host's kernel, shared by tests/start_qemu.rs and
//! tests/handover_qemu.rs: the parts the host must have, the module lines of a ramdisk's spec and the run.
//!
//! Needs qemu-system-x86_64, modprobe, zstd, the host's kernel with its modules and a static busybox built for the
//! host (~/Projects/walleye-build/busybox-x86_64, or BUSYBOX_X86_64); without one it says so and is not known yet -
//! BRINGUP_INIT_QEMU=required makes that a failure.

// each test file that shares this module uses its own part of it
#![allow(dead_code)]

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

pub struct Parts {
    pub kernel: PathBuf,
    pub busybox: PathBuf,
    /// The host's module files the list names, in the order they are loaded.
    pub modules: Vec<PathBuf>,
}

pub struct Seen {
    pub console: String,
    pub ended_by_itself: bool,
}

/// The petter behind a stand-in watchdog, made as lease-petter/tests/stand-in/init makes it: a node with the second
/// serial port's number, so every pet is a byte the host counts, and a sysfs entry for it bound to `stand_in_wdt`.
#[allow(dead_code)] // start_qemu.rs has no petter
pub const GUARD: &str = "#!/bin/busybox sh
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

/// What a run needs from the host, the modules `wanted` and what they need among it; or none (said) when a part is
/// not there.
pub fn parts(wanted: &[&str]) -> Option<Parts> {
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
    for name in wanted {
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

/// A program of this workspace, built beside this crate's programs.
pub fn built(package: &str, bin: &str) -> PathBuf {
    let cargo = std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
    let mut build = Command::new(cargo);
    build.args(["build", "-q", "-p", package, "--bin", bin]);
    if !cfg!(debug_assertions) {
        build.arg("--release");
    }
    assert!(build.status().unwrap().success(), "{bin} did not build");
    Path::new(env!("CARGO_BIN_EXE_lpoco-bringup")).with_file_name(bin)
}

/// The spec lines of the folders `path` lies in that are not among `made` yet.
pub fn folders(path: &str, made: &mut Vec<String>) -> String {
    let mut lines = String::new();
    let parts: Vec<&str> = path.split('/').filter(|p| !p.is_empty()).collect();
    for end in 1..parts.len() {
        let folder = format!("/{}", parts[..end].join("/"));
        if !made.contains(&folder) {
            lines.push_str(&format!("dir {folder} 755 0 0\n"));
            made.push(folder);
        }
    }
    lines
}

/// The host's libraries these programs load.
pub fn needed(programs: &[&Path]) -> Vec<PathBuf> {
    let mut needed: Vec<PathBuf> = Vec::new();
    for program in programs {
        let ldd = Command::new("ldd").arg(program).output().unwrap();
        for word in String::from_utf8_lossy(&ldd.stdout).split_whitespace() {
            let library = PathBuf::from(word);
            if word.starts_with('/') && !needed.contains(&library) {
                needed.push(library);
            }
        }
    }
    needed
}

/// The host's libraries these programs load, copied into `folder`: their spec lines, at the paths the host has them.
pub fn libraries(programs: &[&Path], folder: &Path, made: &mut Vec<String>) -> String {
    let mut spec = String::new();
    for (n, library) in needed(programs).iter().enumerate() {
        let to = library.to_str().unwrap();
        fs::copy(library, folder.join(format!("library-{n}"))).unwrap();
        spec.push_str(&folders(to, made));
        spec.push_str(&format!("file {to} library-{n} 755 0 0\n"));
    }
    spec
}

/// The modules unpacked into `folder` (busybox's insmod reads a plain module on every host): their spec lines and
/// their lines of /modules.list, in the order of loading.
pub fn modules(parts: &Parts, folder: &Path) -> (String, Vec<String>) {
    let mut spec = String::new();
    let mut list = Vec::new();
    for module in &parts.modules {
        let file = module.file_name().unwrap().to_string_lossy().into_owned();
        let plain = file.split_once(".ko").expect("a module file").0.to_string() + ".ko";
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
    (spec, list)
}

pub fn lpoco(args: &[&str], folder: &Path) {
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

/// `folder`/ramdisk booted until it ends, its console kept in `folder`/console.txt; `more` are QEMU's own
/// arguments, `append` the kernel's command line after the console's.
pub fn run(parts: &Parts, folder: &Path, append: &str, more: &[String]) -> Seen {
    let cmdline = format!("console=ttyS0 loglevel=5 panic=-1 {append}");
    run_with_cmdline(parts, folder, &cmdline, more)
}

/// The same with `cmdline` the kernel's whole command line: a run that says no `panic=` of its own.
pub fn run_with_cmdline(parts: &Parts, folder: &Path, cmdline: &str, more: &[String]) -> Seen {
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
        .args(["-k", "10", "240", "qemu-system-x86_64", "-machine"])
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
        .args(more)
        .arg("-append")
        .arg(cmdline)
        .stdin(Stdio::null())
        .status()
        .unwrap();
    Seen {
        console: String::from_utf8_lossy(&fs::read(&console).unwrap_or_default()).replace('\r', ""),
        ended_by_itself: status.success(),
    }
}
