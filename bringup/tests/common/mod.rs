//! The generated init booted in QEMU on the host's kernel, shared by tests/start_qemu.rs and
//! tests/handover_qemu.rs: the parts the host must have, the module lines of a ramdisk's spec and the run.
//!
//! Needs qemu-system-x86_64, modprobe, what unpacks the kernel's modules (xz, zstd), a kernel with its modules
//! (VM_KERNEL and VM_MODULES, else the newest under /usr/lib/modules) and a static busybox built for the host
//! (~/Projects/walleye-build/busybox-x86_64, or BUSYBOX_X86_64); without one the test fails, naming it.

// each test file that shares this module uses its own part of it
#![allow(dead_code)]

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

pub struct Parts {
    pub kernel: PathBuf,
    pub busybox: PathBuf,
    /// The kernel's module files the list names, in the order they are loaded.
    pub modules: Vec<PathBuf>,
    /// The module files loaded ahead of the init: none where the kernel has [`BUILT_IN_ON_A_PHONE`] built in.
    early: Vec<PathBuf>,
}

/// What a phone's kernel has built in and a distribution's may keep as modules. The init mounts configfs, and the
/// stand-in watchdog is laid over /sys/class/watchdog, before any module list is read: a kernel that keeps them as
/// modules has them loaded ahead of the init ([`with_early_modules`]).
const BUILT_IN_ON_A_PHONE: [&str; 2] = ["configfs", "watchdog"];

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

/// `tool` is on PATH: a test that needs it fails without it, saying so.
pub fn need(tool: &str) {
    assert!(
        std::env::var_os("PATH")
            .is_some_and(|path| std::env::split_paths(&path).any(|d| d.join(tool).is_file())),
        "needs {tool} on PATH"
    );
}

/// What a run needs from the host, the modules `wanted` and what they need among it: a part that is not there fails
/// the test, named.
pub fn parts(wanted: &[&str]) -> Parts {
    for tool in ["qemu-system-x86_64", "modprobe", "timeout"] {
        need(tool);
    }
    let busybox = std::env::var_os("BUSYBOX_X86_64")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(std::env::var_os("HOME").unwrap_or_default())
                .join("Projects/walleye-build/busybox-x86_64")
        });
    assert!(
        busybox.is_file(),
        "needs a static busybox for the host at {} (BUSYBOX_X86_64)",
        busybox.display()
    );
    let (kernel, of_the_kernel) = kernel();
    let early = module_files(&BUILT_IN_ON_A_PHONE, &of_the_kernel);
    let mut modules = module_files(wanted, &of_the_kernel);
    modules.retain(|module| !early.contains(module));
    Parts {
        kernel,
        busybox,
        modules,
        early,
    }
}

/// The files of the modules `wanted` and of what they need, in the order of loading; none for one built in.
fn module_files(wanted: &[&str], of_the_kernel: &[String]) -> Vec<PathBuf> {
    let mut modules: Vec<PathBuf> = Vec::new();
    for name in wanted {
        let o = Command::new("modprobe")
            .args(of_the_kernel)
            .args(["--show-depends", name])
            .output()
            .unwrap();
        assert!(
            o.status.success(),
            "needs the module {name} ({of_the_kernel:?}): {}",
            String::from_utf8_lossy(&o.stderr)
        );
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
    modules
}

/// The kernel to boot, and what modprobe takes to read that kernel's modules: VM_KERNEL (the image) with VM_MODULES
/// (ROOT/lib/modules/VERSION), for a host that keeps them elsewhere, else the newest under /usr/lib/modules.
fn kernel() -> (PathBuf, Vec<String>) {
    let named = |name| std::env::var_os(name).map(PathBuf::from);
    let text = |path: &Path| path.to_str().expect("a path in UTF-8").to_string();
    match (named("VM_KERNEL"), named("VM_MODULES")) {
        (Some(kernel), Some(modules)) => {
            assert!(
                kernel.is_file(),
                "needs a kernel at {} (VM_KERNEL)",
                kernel.display()
            );
            let version = text(Path::new(modules.file_name().expect("VM_MODULES")));
            let root = modules
                .ancestors()
                .nth(3)
                .filter(|root| root.join("lib/modules").join(&version) == modules)
                .unwrap_or_else(|| {
                    panic!(
                        "VM_MODULES is ROOT/lib/modules/VERSION, not {}",
                        modules.display()
                    )
                });
            let args = ["-d", &text(root), "--set-version", &version];
            (kernel, args.map(String::from).to_vec())
        }
        (None, None) => {
            let mut kernels: Vec<PathBuf> = fs::read_dir("/usr/lib/modules")
                .into_iter()
                .flatten()
                .flatten()
                .map(|d| d.path())
                .filter(|d| d.join("vmlinuz").is_file())
                .collect();
            kernels.sort();
            let folder = kernels
                .pop()
                .expect("needs a kernel under /usr/lib/modules (or VM_KERNEL and VM_MODULES)");
            let version = text(Path::new(folder.file_name().unwrap()));
            let args = ["--set-version", &version];
            (folder.join("vmlinuz"), args.map(String::from).to_vec())
        }
        _ => panic!("VM_KERNEL and VM_MODULES name one kernel: set both or neither"),
    }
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
        let plain = plain_name(module);
        unpack(module, &folder.join(&plain));
        spec.push_str(&format!("file /lib/modules/{plain} {plain} 644 0 0\n"));
        list.push(format!("/lib/modules/{plain}"));
    }
    (spec, list)
}

/// The module's file name without what says its compression.
fn plain_name(module: &Path) -> String {
    let file = module.file_name().unwrap().to_string_lossy().into_owned();
    file.split_once(".ko").expect("a module file").0.to_string() + ".ko"
}

/// The ramdisk and command line to boot `folder`/ramdisk with: where modules are to be loaded ahead of the init, a
/// second archive is laid after the ramdisk (the kernel unpacks both) and its /early-init is started first; it loads
/// them and becomes the ramdisk's /init, still PID 1.
fn with_early_modules(parts: &Parts, folder: &Path, cmdline: &str) -> (PathBuf, String) {
    let ramdisk = folder.join("ramdisk");
    if parts.early.is_empty() {
        return (ramdisk, cmdline.to_string());
    }
    let tree = folder.join("early");
    fs::create_dir_all(tree.join("early-modules")).unwrap();
    let mut script = String::from("#!/bin/busybox sh\n");
    let mut names = String::from("early-init\nearly-modules\n");
    for module in &parts.early {
        let plain = plain_name(module);
        unpack(module, &tree.join("early-modules").join(&plain));
        script.push_str(&format!("/bin/busybox insmod /early-modules/{plain}\n"));
        names.push_str(&format!("early-modules/{plain}\n"));
    }
    script.push_str("exec /init \"$@\"\n");
    let init = tree.join("early-init");
    fs::write(&init, script).unwrap();
    fs::set_permissions(&init, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
    fs::write(tree.join("names"), names).unwrap();
    need("cpio");
    let archive = Command::new("cpio")
        .args(["-o", "-H", "newc", "--quiet"])
        .current_dir(&tree)
        .stdin(fs::File::open(tree.join("names")).unwrap())
        .output()
        .unwrap();
    assert!(archive.status.success(), "cpio did not pack {tree:?}");
    let mut both = fs::read(&ramdisk).unwrap();
    both.resize(both.len().next_multiple_of(4), 0);
    both.extend(archive.stdout);
    let packed = folder.join("ramdisk-early");
    fs::write(&packed, both).unwrap();
    (packed, format!("{cmdline} rdinit=/early-init"))
}

/// The module file unpacked to `to`, by the compression its name says.
fn unpack(module: &Path, to: &Path) {
    let tool = match module.extension().and_then(|e| e.to_str()) {
        Some("xz") => "xz",
        Some("zst") => "zstd",
        Some("gz") => "gzip",
        _ => return fs::write(to, fs::read(module).unwrap()).unwrap(),
    };
    need(tool);
    let done = Command::new(tool)
        .args(["-d", "-c"])
        .arg(module)
        .stdout(fs::File::create(to).unwrap())
        .status()
        .unwrap();
    assert!(done.success(), "{tool} -d {}", module.display());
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
    run_within(240, parts, folder, cmdline, more)
}

/// The same, killed where it still runs after `seconds`: a run that is to be seen hanging.
pub fn run_within(
    seconds: u32,
    parts: &Parts,
    folder: &Path,
    cmdline: &str,
    more: &[String],
) -> Seen {
    let console = folder.join("console.txt");
    let (ramdisk, cmdline) = with_early_modules(parts, folder, cmdline);
    let accel = if Path::new("/dev/kvm")
        .metadata()
        .is_ok_and(|m| !m.permissions().readonly())
    {
        "kvm"
    } else {
        "tcg"
    };
    let status = Command::new("timeout")
        .args(["-k", "10"])
        .arg(seconds.to_string())
        .args(["qemu-system-x86_64", "-machine"])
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
        .arg(ramdisk)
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
