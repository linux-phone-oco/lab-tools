//! The user namespace a root is built in (decision 2026-11-30-osfact-runs-package-scripts-under-qemu-user-in-a-user-
//! namespace): the user's subordinate ids mapped, a mount namespace of its own, the package tool run as that
//! namespace's root so the packages' install scripts run and the owners they set are real; and, when the root's
//! programs are of another machine kind, a binfmt_misc of the namespace's own (Linux 6.7 and later) with the
//! profile's pinned user-mode emulator registered in it - nothing is registered on the host.
//! Source of the unshare flags: the lab-host try of research osfact-install-scripts-under-qemu (2026-11-30,
//! util-linux 2.42.4: `unshare --map-auto --map-root-user --mount`); of the register line's shape and of each machine
//! kind's magic and mask: the kernel's binfmt_misc documentation and qemu's scripts/qemu-binfmt-conf.sh.

use crate::pkgformat::FILE_EPOCH;
use std::path::Path;

/// The command that runs ARGV as the root of a new user namespace of the build, in a mount namespace of its own.
pub fn enter(argv: &[String]) -> Vec<String> {
    let mut cmd: Vec<String> = [
        "unshare",
        "--map-auto",
        "--map-root-user",
        "--mount",
        "--kill-child",
        "--",
    ]
    .map(String::from)
    .to_vec();
    cmd.extend(argv.iter().cloned());
    cmd
}

/// The command that runs ARGS inside the system at ROOT, by the programs it holds and in an environment that is the
/// build's: nothing of the host's is asked or handed in. Programs of another machine kind run where the emulator is
/// registered.
pub fn inside(root: &str, args: &[&str]) -> Vec<String> {
    let epoch = format!("SOURCE_DATE_EPOCH={FILE_EPOCH}");
    [
        "chroot",
        root,
        "/usr/bin/env",
        "-i",
        "PATH=/usr/sbin:/usr/bin",
        "HOME=/root",
        "LC_ALL=C",
        "TZ=UTC",
        &epoch,
    ]
    .iter()
    .chain(args)
    .map(|word| word.to_string())
    .collect()
}

/// What the kernel needs to tell programs of one machine kind from the others: the ELF header's start, as the
/// fixed bytes (`magic`) and the bits of them that count (`mask`).
struct ElfKind {
    arch: &'static str,
    magic: &'static [u8],
    mask: &'static [u8],
}

const ELF_MASK: &[u8] =
    b"\xff\xff\xff\xff\xff\xff\xff\x00\xff\xff\xff\xff\xff\xff\xff\xff\xfe\xff\xff\xff";

const KINDS: &[ElfKind] = &[ElfKind {
    arch: "aarch64",
    magic: b"\x7fELF\x02\x01\x01\x00\x00\x00\x00\x00\x00\x00\x00\x00\x02\x00\xb7\x00",
    mask: ELF_MASK,
}];

/// The line written to binfmt_misc's `register` file: `:NAME:M::MAGIC:MASK:INTERPRETER:F` - flag F opens the
/// interpreter now, so it works from inside the root the packages' scripts chroot into.
pub fn register_line(arch: &str, interpreter: &Path) -> Result<String, String> {
    let kind = KINDS.iter().find(|k| k.arch == arch).ok_or_else(|| {
        format!(
            "osfact knows no binary header for machine kind '{arch}' (known: {})",
            KINDS.iter().map(|k| k.arch).collect::<Vec<_>>().join(", ")
        )
    })?;
    let hex = |bytes: &[u8]| {
        bytes
            .iter()
            .map(|b| format!("\\x{b:02x}"))
            .collect::<String>()
    };
    Ok(format!(
        ":osfact-{arch}:M::{}:{}:{}:F",
        hex(kind.magic),
        hex(kind.mask),
        interpreter.display()
    ))
}

/// Refuses to run outside a user namespace of the build: `osfact tree now` empties and fills a tree, and must never
/// do it as the caller (or as the real root).
pub fn require_own() -> Result<(), String> {
    let map = std::fs::read_to_string("/proc/self/uid_map")
        .map_err(|e| format!("/proc/self/uid_map: {e}"))?;
    let whole = map.split_whitespace().collect::<Vec<_>>() == ["0", "0", "4294967295"];
    if whole {
        return Err("osfact tree now runs only inside the build's user namespace (osfact rootfs now enters it); this is the host's own".into());
    }
    Ok(())
}

const BINFMT: &str = "/proc/sys/fs/binfmt_misc";

/// Inside the namespace: mount its own binfmt_misc and register the emulator for ARCH (flag F).
pub fn register_emulator(arch: &str, interpreter: &Path) -> Result<(), String> {
    let line = register_line(arch, interpreter)?;
    let mounted = std::process::Command::new("mount")
        .args(["-t", "binfmt_misc", "binfmt_misc", BINFMT])
        .output()
        .map_err(|e| format!("mount: {e}"))?;
    if !mounted.status.success() {
        return Err(format!(
            "the namespace could not mount its own binfmt_misc (needs Linux 6.7 or later): {}",
            String::from_utf8_lossy(&mounted.stderr).trim()
        ));
    }
    std::fs::write(format!("{BINFMT}/register"), line)
        .map_err(|e| format!("registering the emulator for {arch}: {e}"))
}
