//! init-hands-over-to-a-root: `[boot] hand_over = true` in a device.toml gives the bring-up init a hand-over to a
//! full root. `switch_root ROOT COMMAND` in the image's shell (the line image-install sends, image-install's README)
//! asks the init, which as PID 1 is the only one busybox's switch_root works for. Held here, everywhere: what the
//! generator writes, the shell's ask and the check of a root before anything is let go. The hand-over run for real,
//! with lpoco-lease-petter living through it, is tests/handover_qemu.rs.

use sha2::{Digest, Sha256};
use std::fs;
use std::os::unix::fs::{symlink, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

/// surya-lab's boot tables (the file says where each part is from).
const SURYA: &str = include_str!("fixtures/handover/device.toml");

/// The /init in surya's packed small image (boot-surya-small.img, sha256 1bff0dfc..., made by lpoco 0.63.0 on
/// 2026-12-23 at --net 44), unpacked from its ramdisk and hashed: a device that declares no hand-over keeps it. A
/// change to init.sh itself moves this hash: take the new one from the undeclared init after reading its diff.
const SURYAS_PACKED_INIT: &str = "db4c01aa96739134b31182dee6dcfa49025401ad5f5d354ec8dd2cc82fea2588";

fn folder(name: &str) -> PathBuf {
    let d = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("handover-{name}"));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    d
}

/// surya's declaration with these lines added to its `[boot]`.
fn surya_with(boot_lines: &str) -> String {
    let with = SURYA.replace("[boot]\n", &format!("[boot]\n{boot_lines}"));
    assert_ne!(with, SURYA);
    with
}

fn init(name: &str, device: &str) -> String {
    let p = folder(name).join("device.toml");
    fs::write(&p, device).unwrap();
    let o = Command::new(env!("CARGO_BIN_EXE_lpoco-bringup"))
        .args(["initramfs", "init", "--net", "44", "--device"])
        .arg(&p)
        .output()
        .unwrap();
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    String::from_utf8(o.stdout).unwrap()
}

fn declared(name: &str) -> String {
    init(name, &surya_with("hand_over = true\n"))
}

/// The script the init writes out under this heredoc word.
fn written<'a>(init: &'a str, word: &str) -> &'a str {
    init.split_once(&format!("<<'{word}'\n"))
        .and_then(|(_, after)| after.split_once(&format!("\n{word}\n")))
        .unwrap_or_else(|| panic!("no script under {word}:\n{init}"))
        .0
}

fn sha256(text: &str) -> String {
    Sha256::digest(text)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

#[test]
fn without_a_hand_over_declared_suryas_init_is_the_one_its_packed_image_holds() {
    assert_eq!(sha256(&init("none", SURYA)), SURYAS_PACKED_INIT);
    assert_eq!(
        sha256(&init("false", &surya_with("hand_over = false\n"))),
        SURYAS_PACKED_INIT
    );
}

#[test]
fn with_a_hand_over_the_init_installs_the_ask_and_answers_it_as_pid_1() {
    let s = declared("shape");
    let at = |part: &str| {
        s.find(part)
            .unwrap_or_else(|| panic!("missing {part}:\n{s}"))
    };
    // busybox's own link goes first: the script is never written through it onto busybox
    assert!(at("busybox --install -s /bin") < at("rm -f /bin/switch_root"));
    assert!(at("rm -f /bin/switch_root") < at("cat > /bin/switch_root <<'HANDOVER_ASK'"));
    // the ask is in place before a shell is offered
    assert!(at("cat > /bin/switch_root") < at("telnetd -l /bin/sh"));
    // PID 1 ends in the loop that answers, not in the plain sleep
    assert!(!s.contains("while :; do sleep 3600; done"), "{s}");
    assert!(
        at("exec /bin/busybox switch_root \"$@\"") < at("say \"ready\"")
            && at("say \"ready\"") < at("        handover \"$@\"\n"),
        "{s}"
    );
}

#[test]
fn with_a_hand_over_a_program_that_ends_later_can_still_restart_the_phone() {
    let s = declared("restart");
    // after switch_root there is no /proc and no /dev where the restart wrapper stands: it holds the sysrq trigger
    // and the kernel log open from before, and the program does not inherit them
    let line = s
        .lines()
        .map(str::trim_start)
        .find(|l| l.starts_with("( ") && l.contains("/bin/lpoco-lease-petter "))
        .unwrap_or_else(|| panic!("no start line:\n{s}"));
    let dir = folder("restart-run");
    let run = line
        .replace("/proc/sysrq-trigger", dir.join("sysrq").to_str().unwrap())
        .replace("/dev/kmsg", dir.join("kmsg").to_str().unwrap())
        .replace("/bin/lpoco-lease-petter", "sh -c 'exit 7' petter");
    let o = Command::new("sh")
        .args([
            "-c",
            &format!("sleep() {{ :; }}\nreboot() {{ echo \"reboot $*\"; }}\n{run}\nwait\n"),
        ])
        .output()
        .unwrap();
    assert!(o.status.success(), "{run}\n{o:?}");
    let kmsg = fs::read_to_string(dir.join("kmsg")).unwrap();
    assert!(kmsg.contains("ended (7): self-reboot now"), "{kmsg}");
    assert_eq!(fs::read_to_string(dir.join("sysrq")).unwrap(), "s\nb\n");
    assert_eq!(String::from_utf8_lossy(&o.stdout), "reboot -f\n");
}

/// The shell's ask, run here: its folder is one of the test's own and `prelude` (given that folder) says what
/// `sleep` does, which is all a stand-in PID 1 is.
fn ask_of(
    name: &str,
    prelude: impl Fn(&str) -> String,
    words: &[&str],
) -> (Output, Option<String>) {
    let d = folder(name);
    let script = written(&declared(&format!("{name}-init")), "HANDOVER_ASK")
        .replace("/run/handover", d.to_str().unwrap());
    let prelude = prelude(d.to_str().unwrap());
    fs::write(d.join("switch_root"), format!("{prelude}{script}")).unwrap();
    let o = Command::new("sh")
        .arg(d.join("switch_root"))
        .args(words)
        .output()
        .unwrap();
    let asked = fs::read_to_string(d.join("asked")).ok();
    (o, asked)
}

/// The ask with a PID 1 that answers at the first sleep, if `answer` is what it writes back.
fn ask(name: &str, answer: Option<&str>, words: &[&str]) -> (Output, Option<String>) {
    ask_of(
        name,
        |d| match answer {
            Some(a) => format!(
                "sleep() {{ cp '{d}/ask' '{d}/asked'; printf '%s\\n' {a} > '{d}/answer'; }}\n"
            ),
            None => "sleep() { :; }\n".to_string(),
        },
        words,
    )
}

#[test]
fn the_shell_asks_and_ends_with_the_inits_own_answer() {
    let (o, asked) = ask(
        "taken",
        Some("0 'handing over to /mm /sbin/init'"),
        &["/mm", "/sbin/init", "--log target=console"],
    );
    assert_eq!(o.status.code(), Some(0), "{o:?}");
    assert_eq!(
        asked.as_deref(),
        Some("/mm\n/sbin/init\n--log target=console\n")
    );
    assert!(String::from_utf8_lossy(&o.stderr).contains("handing over to /mm /sbin/init"));

    let (o, _) = ask(
        "refused",
        Some("2 'this init stays: /mm is not a mount point'"),
        &["/mm", "/sbin/init"],
    );
    assert_eq!(o.status.code(), Some(2), "{o:?}");
    assert!(String::from_utf8_lossy(&o.stderr).contains("/mm is not a mount point"));
}

#[test]
fn an_ask_no_init_answers_and_one_that_is_no_ask_end_with_a_word_of_why() {
    let (o, _) = ask("unanswered", None, &["/mm", "/sbin/init"]);
    assert_eq!(o.status.code(), Some(1), "{o:?}");
    assert!(String::from_utf8_lossy(&o.stderr).contains("did not take the ask"));
    // an ask PID 1 has taken can no longer be withdrawn: the shell waits for its answer, however late, so status 1
    // always means that nothing was handed over
    let (o, _) = ask_of(
        "taken-late",
        |d| {
            format!(
                "slept=0\nsleep() {{ slept=$((slept+1)); [ $slept != 1 ] || mv '{d}/ask' '{d}/taken'; [ $slept != 60 ] || printf '0\\nlate\\n' > '{d}/answer'; }}\n"
            )
        },
        &["/mm", "/sbin/init"],
    );
    assert_eq!(o.status.code(), Some(0), "{o:?}");
    assert!(String::from_utf8_lossy(&o.stderr).contains("late"));
    for (name, words) in [
        ("one-word", &["/mm"] as &[&str]),
        ("line-break", &["/mm", "/sbin/init", "a\nb"]),
    ] {
        let (o, _) = ask(name, None, words);
        assert_eq!(o.status.code(), Some(2), "{name}: {o:?}");
        assert!(!o.stderr.is_empty(), "{name}");
    }
}

/// The check of a root, run here as `probe RUNNER REFERENCE COMMAND`: in the image the runner and the reference are
/// the ramdisk's busybox and the paths are the root's (a chroot); here the runner is `env`, so the host's own od,
/// head, tr and dd answer, and the reference is this host's own program.
fn probe(name: &str, reference: &Path, command: &Path) -> (bool, String) {
    let d = folder(&format!("probe-{name}"));
    let script = d.join("probe");
    // a folder of this probe's own: `folder` empties what it is given, and the tests that probe run side by side
    let init = declared(&format!("probe-init-{name}"));
    fs::write(&script, written(&init, "HANDOVER_PROBE")).unwrap();
    let o = Command::new("sh")
        .arg(&script)
        .arg("env")
        .arg(reference)
        .arg(command)
        .output()
        .unwrap();
    let said = format!(
        "{}{}",
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr)
    );
    (o.status.success(), said)
}

fn file(dir: &Path, name: &str, bytes: &[u8], mode: u32) -> PathBuf {
    let p = dir.join(name);
    fs::write(&p, bytes).unwrap();
    fs::set_permissions(&p, fs::Permissions::from_mode(mode)).unwrap();
    p
}

/// `bytes` with the first `old` replaced by `new` of the same length.
fn patched(bytes: &[u8], old: &[u8], new: &[u8]) -> Vec<u8> {
    assert_eq!(old.len(), new.len());
    let at = bytes
        .windows(old.len())
        .position(|w| w == old)
        .unwrap_or_else(|| panic!("no {:?}", String::from_utf8_lossy(old)));
    let mut out = bytes.to_vec();
    out[at..at + new.len()].copy_from_slice(new);
    out
}

#[test]
fn a_root_that_can_be_started_passes_and_one_that_cannot_is_said_why() {
    let d = folder("roots");
    // a dynamic program of this host's: this test itself
    let own = std::env::current_exe().unwrap();
    let elf = fs::read(&own).unwrap();
    let good = file(&d, "init", &elf, 0o755);
    let link = d.join("link");
    symlink("init", &link).unwrap();
    let script = file(&d, "script", b"#!/bin/sh\nexit 0\n", 0o755);
    let spaced = file(&d, "spaced", b"#! /bin/sh -e\nexit 0\n", 0o755);
    for passes in [&good, &link, &script, &spaced] {
        let (ok, said) = probe("good", &own, passes);
        assert!(ok, "{}: {said}", passes.display());
    }

    // byte 18 of an ELF header is e_machine (System V ABI): 0xb7 is AArch64, 0x3e x86-64
    let mut other = elf.clone();
    other[18] = if other[18] == 0xb7 { 0x3e } else { 0xb7 };
    let no_loader = patched(&elf, b"/ld-linux", b"/xd-linux");
    let no_library = patched(&elf, b"libc.so.6\0", b"libq.so.6\0");
    let no_version = patched(&elf, b"GLIBC_2.2", b"GLIBC_9.9");
    let cases: [(&str, PathBuf, &str); 10] = [
        ("absent", d.join("nothing"), "is not there"),
        ("folder", d.clone(), "is not there"),
        ("mode", file(&d, "mode", &elf, 0o644), "is not executable"),
        (
            "machine",
            file(&d, "machine", &other, 0o755),
            "built for another machine",
        ),
        ("loader", file(&d, "loader", &no_loader, 0o755), "xd-linux"),
        (
            "library",
            file(&d, "library", &no_library, 0o755),
            "libq.so.6",
        ),
        (
            "interpreter",
            file(&d, "interpreter", b"#!/nowhere/sh\n", 0o755),
            "/nowhere/sh is not there",
        ),
        (
            "text",
            file(&d, "text", b"exit 0\n", 0o755),
            "neither a program nor a script",
        ),
        // the kernel takes the CR as part of the interpreter's name
        (
            "crlf",
            file(&d, "crlf", b"#!/bin/sh\r\nexit 0\r\n", 0o755),
            "/bin/sh\r is not there",
        ),
        // a libc that lacks a symbol version the program asks for: the loader says so and ends 0
        (
            "version",
            file(&d, "version", &no_version, 0o755),
            "GLIBC_9.9",
        ),
    ];
    for (name, command, said) in cases {
        let (ok, got) = probe(name, &own, &command);
        assert!(!ok && got.contains(said), "{name}: {ok} {got}");
    }
}

/// A 32-bit little-endian ARM executable's headers and nothing else: e_phoff 52, one program header of 32 bytes,
/// PT_INTERP, naming `loader` (System V ABI, ELF32 file and program headers).
fn elf32(loader: &str) -> Vec<u8> {
    let mut b = vec![0u8; 52 + 32];
    b[..7].copy_from_slice(b"\x7fELF\x01\x01\x01");
    b[16] = 2; // e_type EXEC
    b[18] = 0x28; // e_machine ARM
    b[28..32].copy_from_slice(&52u32.to_le_bytes()); // e_phoff
    b[42] = 32; // e_phentsize
    b[44] = 1; // e_phnum
    b[52] = 3; // p_type INTERP
    b[56..60].copy_from_slice(&84u32.to_le_bytes()); // p_offset
    b[68..72].copy_from_slice(&(loader.len() as u32 + 1).to_le_bytes()); // p_filesz
    b.extend(loader.bytes());
    b.push(0);
    b
}

#[test]
fn a_32_bit_programs_loader_is_read_from_its_own_headers() {
    let d = folder("elf32");
    let program = file(&d, "program", &elf32("/no/such/loader"), 0o755);
    let (ok, said) = probe("elf32", &program, &program);
    assert!(
        !ok && said.contains("/no/such/loader is not there"),
        "{said}"
    );
}
