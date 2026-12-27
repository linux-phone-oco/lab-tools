//! init-starts-a-program: `[[boot.start]]` in a device.toml becomes lines of the bring-up init that start each
//! program in the background, after /proc, /sys and /dev are mounted and before the init waits for anything.
//! What the programs are is the device's own: the fixture's is walleye's petter, with the arguments its hand-written
//! build/initramfs-osfact-lease/init (google-walleye-lab) gives it. What follows a program's end is not walleye's but
//! lpoco-lease-petter's fall back. `initramfs build` refuses an image whose ramdisk lacks a declared program. The init
//! run for real, in QEMU, is tests/start_qemu.rs.

use sha2::{Digest, Sha256};
use std::fs;
use std::path::PathBuf;
use std::process::{Command, Output};

/// walleye's manifest with a [[boot.start]] table (the file says where each part is from).
const DEVICE: &str = include_str!("fixtures/start/device.toml");

/// The fixture without its [[boot.start]]: what walleye's manifest declares today.
fn without_start() -> &'static str {
    DEVICE.split_once("\n[[boot.start]]").expect("the table").0
}

/// The fixture with these [[boot.start]] entries instead of its own.
fn with(entries: &str) -> String {
    format!("{}{entries}", without_start())
}

fn entry(after: Option<&str>, run: &[&str], on_exit: &str) -> String {
    let after = after.map_or(String::new(), |m| format!("after = \"{m}\"\n"));
    let run = toml::Value::from(run.to_vec());
    format!("[[boot.start]]\n{after}run = {run}\non_exit = \"{on_exit}\"\n")
}

fn folder(name: &str) -> PathBuf {
    let d = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("start-{name}"));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    d
}

fn run_init(name: &str, device: &str, more: &[&str]) -> Output {
    let p = folder(name).join("device.toml");
    fs::write(&p, device).unwrap();
    Command::new(env!("CARGO_BIN_EXE_lpoco-bringup"))
        .args(["initramfs", "init", "--device"])
        .arg(&p)
        .args(more)
        .output()
        .unwrap()
}

fn init(name: &str, device: &str) -> String {
    let o = run_init(name, device, &[]);
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    String::from_utf8(o.stdout).unwrap()
}

fn at(text: &str, part: &str) -> usize {
    text.find(part)
        .unwrap_or_else(|| panic!("missing {part}:\n{text}"))
}

/// The `[[boot.start]]` part of an init, the module loop with it: from its comment to the gadget.
fn start_part(text: &str) -> &str {
    &text[at(text, "# [[boot.start]]")..at(text, "\nG=/sys/kernel/config/usb_gadget/g1")]
}

/// The program `name`'s absolute path on this machine, as PATH finds it: a device declares its programs by their
/// absolute paths, and the lines the init makes of them are run here.
fn here(name: &str) -> String {
    std::env::split_paths(&std::env::var_os("PATH").unwrap())
        .map(|d| d.join(name))
        .find(|p| p.is_file())
        .unwrap_or_else(|| panic!("needs {name} on PATH"))
        .into_os_string()
        .into_string()
        .unwrap()
}

/// What a POSIX shell prints for `script`, its children waited for.
fn sh(script: &str) -> String {
    let o = Command::new("sh")
        .args(["-c", &format!("{script}\nwait\n")])
        .output()
        .unwrap();
    assert!(o.status.success(), "{script}\n{o:?}");
    String::from_utf8(o.stdout).unwrap()
}

/// The fixture's line: walleye's petter and its arguments as its hand-written init starts it, and on its end a
/// kernel-log line, then lpoco-lease-petter's own fall back (lease-petter/README.md, "The fall back"): sysrq s, a
/// second, sysrq b, 5 s, and reboot(2) last.
const LINE: &str =
    "( /bin/walleye-petter --window 180 --hard-limit 900 --lease-ahead 120 --root /mm; \
     echo \"walleye-init:\" /bin/walleye-petter \"ended ($?): self-reboot now\" > /dev/kmsg 2>/dev/null; \
     echo s > /proc/sysrq-trigger; sleep 1; echo b > /proc/sysrq-trigger; sleep 5; reboot -f ) &";

#[test]
fn walleyes_petter_line_comes_out_of_its_declaration() {
    let s = init("walleye", DEVICE);
    let line = LINE;
    assert!(s.lines().any(|l| l == line), "{s}");
    for mount in ["mount -t proc ", "mount -t sysfs ", "mount -t devtmpfs "] {
        assert!(at(&s, mount) < at(&s, line), "{mount} comes first:\n{s}");
    }
    assert!(at(&s, "done < /modules.list") < at(&s, line), "{s}");
    for wait in ["while [ -z", "while ! ifconfig", "while :; do sleep 3600"] {
        assert!(at(&s, line) < at(&s, wait), "before {wait}:\n{s}");
    }
}

#[test]
fn a_program_that_ended_is_said_then_the_disks_are_synced_and_the_machine_reset_with_reboot_last() {
    let device = with(&entry(None, &["/bin/sh", "-c", "exit 7"], "restart"));
    let s = init("fall-back", &device);
    let line = s
        .lines()
        .find(|l| l.starts_with("( /bin/sh "))
        .unwrap_or_else(|| panic!("no start line:\n{s}"));
    // what the line does, in the order it does it: the kernel log and the sysrq trigger are standard output here
    let run = |trigger: &str| {
        let line = line
            .replace("/dev/kmsg", "/dev/stdout")
            .replace("/proc/sysrq-trigger", trigger);
        sh(&format!(
            "sleep() {{ echo \"sleep $1\"; }}\nreboot() {{ echo \"reboot $*\"; }}\n{line}"
        ))
    };
    let ended = "walleye-init: /bin/sh ended (7): self-reboot now";
    assert_eq!(
        run("/dev/stdout").lines().collect::<Vec<_>>(),
        [ended, "s", "sleep 1", "b", "sleep 5", "reboot -f"],
        "{line}"
    );
    // a kernel without sysrq has no trigger to write: reboot(2) is still reached
    assert_eq!(
        run("/nonexistent/sysrq-trigger")
            .lines()
            .collect::<Vec<_>>(),
        [ended, "sleep 1", "sleep 5", "reboot -f"],
        "{line}"
    );
}

/// The image of `folder` packed from a spec of `/init` and these lines; the run, and whether an archive was written.
fn pack(folder: &std::path::Path, lines: &str) -> (Output, bool) {
    let out = folder.join("ramdisk");
    let _ = fs::remove_file(&out);
    fs::write(
        folder.join("spec"),
        format!("file /init init 755 0 0\n{lines}"),
    )
    .unwrap();
    let o = Command::new(env!("CARGO_BIN_EXE_lpoco-bringup"))
        .args(["initramfs", "build", "--spec", "spec", "--out", "ramdisk"])
        .current_dir(folder)
        .output()
        .unwrap();
    (o, out.exists())
}

#[test]
fn a_ramdisk_without_a_declared_program_is_refused_and_nothing_is_written() {
    let d = folder("packed");
    // walleye's entry, and one that waits for a module, whose lines are inside a function
    let device = format!(
        "{DEVICE}{}",
        entry(Some("qcom-wdt"), &["/sbin/late"], "nothing")
    );
    fs::write(d.join("device.toml"), device).unwrap();
    fs::write(d.join("program"), "a program").unwrap();
    let o = Command::new(env!("CARGO_BIN_EXE_lpoco-bringup"))
        .args(["initramfs", "init", "--out", "init"])
        .current_dir(&d)
        .output()
        .unwrap();
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));

    let petter = "dir /bin 755 0 0\nfile /bin/walleye-petter program 755 0 0\n";
    let late = "dir /sbin 755 0 0\nfile /sbin/late program 755 0 0\n";
    for (name, lines) in [
        ("both", format!("{petter}{late}")),
        // links that lead to a file: a linked folder, a relative and an absolute target
        (
            "links",
            "dir /usr 755 0 0\ndir /usr/bin 755 0 0\ndir /sbin 755 0 0\n\
             file /usr/bin/walleye-petter program 755 0 0\n\
             slink /bin usr/bin 777 0 0\n\
             slink /sbin/late /bin/walleye-petter 777 0 0\n"
                .to_string(),
        ),
    ] {
        let (o, written) = pack(&d, &lines);
        assert!(
            o.status.success() && written,
            "{name}: {}",
            String::from_utf8_lossy(&o.stderr)
        );
    }
    let first = "entry 1 runs /bin/walleye-petter";
    for (name, lines, said) in [
        ("no-first", late.to_string(), first),
        ("no-second", petter.to_string(), "entry 2 runs /sbin/late"),
        (
            "dangling-link",
            format!("dir /bin 755 0 0\nslink /bin/walleye-petter nowhere 777 0 0\n{late}"),
            first,
        ),
        (
            "link-to-itself",
            format!("dir /bin 755 0 0\nslink /bin/walleye-petter walleye-petter 777 0 0\n{late}"),
            first,
        ),
        (
            "a-folder",
            format!("dir /bin 755 0 0\ndir /bin/walleye-petter 755 0 0\n{late}"),
            first,
        ),
        (
            "not-executable",
            format!("dir /bin 755 0 0\nfile /bin/walleye-petter program 644 0 0\n{late}"),
            first,
        ),
        // the kernel cannot make a file in a folder the ramdisk has not
        (
            "no-folder",
            format!("file /bin/walleye-petter program 755 0 0\n{late}"),
            first,
        ),
    ] {
        let (o, written) = pack(&d, &lines);
        let e = String::from_utf8_lossy(&o.stderr);
        assert!(!o.status.success() && !written, "{name} was packed");
        assert!(e.contains(said), "{name}: {e}");
    }
}

#[test]
fn a_program_that_ends_with_nothing_is_only_started() {
    let s = init(
        "nothing",
        &with(&entry(None, &["/bin/thing", "-v"], "nothing")),
    );
    assert!(s.lines().any(|l| l == "/bin/thing -v &"), "{s}");
    assert!(
        !s.contains("reboot -f") && !s.contains("sysrq-trigger"),
        "{s}"
    );
}

#[test]
fn the_programs_are_started_in_the_order_they_are_declared() {
    let two = entry(None, &["/bin/one"], "nothing") + &entry(None, &["/bin/two"], "nothing");
    let s = init("order", &with(&two));
    assert!(at(&s, "/bin/one &") < at(&s, "/bin/two &"), "{s}");
}

#[test]
fn a_word_reaches_the_program_as_it_is_written() {
    let words = [
        "a b",
        "it's",
        "\"quoted\"",
        "$HOME `id` $(id)",
        "; reboot",
        "*",
        "",
        "@SERIAL@",
        "@START@",
        "172.16.42.1",
        "-n",
    ];
    let printf = here("printf");
    let mut run = vec![printf.as_str(), "[%s]\\n"];
    run.extend(words);
    let device = with(&entry(None, &run, "nothing"));
    // at another net: the init's own address is rewritten, a word of the device is not
    let o = run_init("words", &device, &["--net", "43"]);
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    let s = String::from_utf8(o.stdout).unwrap();
    let line = s
        .lines()
        .find(|l| l.starts_with(&format!("{printf} ")))
        .unwrap_or_else(|| panic!("no start line:\n{s}"));
    let said = sh(line);
    let want: String = words.iter().map(|w| format!("[{w}]\n")).collect();
    assert_eq!(said, want, "{line}");
}

/// The module loop of a generated init run here, with a stand-in insmod that says what it loads and fails for a
/// module named `broken`.
fn run_module_loop(name: &str, init: &str, modules: &[&str]) -> String {
    let list = folder(name).join("modules.list");
    fs::write(
        &list,
        modules.iter().map(|m| format!("{m}\n")).collect::<String>(),
    )
    .unwrap();
    // the two places the loop reads the file, not the message that names it
    let part = start_part(init)
        .replace(
            "-f /modules.list",
            &format!("-f '{}'", list.to_str().unwrap()),
        )
        .replace(
            "< /modules.list",
            &format!("< '{}'", list.to_str().unwrap()),
        );
    sh(&format!(
        "say() {{ echo \"$*\"; }}\n\
         insmod() {{ echo \"insmod $1\"; case $1 in */broken.ko) return 1;; esac; }}\n{part}"
    ))
}

#[test]
fn a_program_after_a_module_is_started_once_that_module_is_loaded_and_not_before() {
    let (echo, truth) = (here("echo"), here("true"));
    let device = with(
        &(entry(Some("qcom-wdt"), &[&echo, "ran"], "nothing") + &entry(None, &[&truth], "nothing")),
    );
    let s = init("after", &device);
    // started from inside the module loop, the program still finds /proc, /sys and /dev mounted
    for mount in ["mount -t proc ", "mount -t sysfs ", "mount -t devtmpfs "] {
        assert!(
            at(&s, mount) < at(&s, "then start_after \"$m\""),
            "{mount} comes first:\n{s}"
        );
    }
    // the file's name has `-` or `_`, plain or compressed
    for (name, file) in [
        ("zst", "/lib/modules/qcom-wdt.ko.zst"),
        ("plain", "/lib/modules/6.1/qcom_wdt.ko"),
    ] {
        let said = run_module_loop(
            &format!("after-{name}"),
            &s,
            &["/lib/modules/first.ko", file, "/lib/modules/last.ko"],
        );
        let lines: Vec<&str> = said.lines().filter(|l| *l != "ran").collect();
        assert_eq!(
            lines,
            [
                "insmod /lib/modules/first.ko",
                &format!("insmod {file}"),
                &format!("starting {echo}"),
                "insmod /lib/modules/last.ko",
                &format!("starting {truth}"),
            ],
            "{said}"
        );
        assert_eq!(said.lines().filter(|l| *l == "ran").count(), 1, "{said}");
    }
}

#[test]
fn a_program_whose_module_was_not_loaded_is_started_all_the_same_and_it_is_said() {
    let device = with(
        &(entry(Some("broken"), &["/bin/true"], "nothing")
            + &entry(Some("absent"), &["/bin/false"], "nothing")),
    );
    let s = init("unloaded", &device);
    // another module whose name only ends in the word is not the module
    let said = run_module_loop(
        "unloaded",
        &s,
        &["/lib/modules/broken.ko", "/lib/modules/not-absent.ko"],
    );
    assert_eq!(
        said.lines().collect::<Vec<_>>(),
        [
            "insmod /lib/modules/broken.ko",
            "insmod /lib/modules/broken.ko failed",
            "insmod /lib/modules/not-absent.ko",
            "module broken was not loaded from /modules.list: starting all the same",
            "starting /bin/true",
            "module absent was not loaded from /modules.list: starting all the same",
            "starting /bin/false",
        ],
        "{said}"
    );
}

#[test]
fn a_bad_entry_is_refused_when_the_manifest_is_read_and_named() {
    let ok = "run = [\"/bin/x\"]\non_exit = \"nothing\"\n";
    for (name, table, said) in [
        (
            "empty-run",
            "run = []\non_exit = \"nothing\"\n",
            "run names no program",
        ),
        (
            "relative",
            "run = [\"bin/x\"]\non_exit = \"nothing\"\n",
            "\"bin/x\" is not an absolute path",
        ),
        (
            "line-break",
            "run = [\"/bin/x\", \"a\\nb\"]\non_exit = \"nothing\"\n",
            "control character",
        ),
        (
            "nul",
            "run = [\"/bin/x\", \"a\\u0000b\"]\non_exit = \"nothing\"\n",
            "control character",
        ),
        (
            "string",
            "run = \"/bin/x -v\"\non_exit = \"nothing\"\n",
            "run",
        ),
        (
            "on-exit",
            "run = [\"/bin/x\"]\non_exit = \"respawn\"\n",
            "respawn",
        ),
        ("no-on-exit", "run = [\"/bin/x\"]\n", "on_exit"),
        ("no-run", "on_exit = \"nothing\"\n", "run"),
        ("unknown-key", &format!("{ok}when = \"late\"\n"), "when"),
        (
            "after-a-file",
            &format!("after = \"qcom-wdt.ko\"\n{ok}"),
            "\"qcom-wdt.ko\" is not a module's name",
        ),
        (
            "after-empty",
            &format!("after = \"\"\n{ok}"),
            "is not a module's name",
        ),
    ] {
        let o = run_init(name, &with(&format!("[[boot.start]]\n{table}")), &[]);
        let e = String::from_utf8_lossy(&o.stderr);
        assert!(!o.status.success(), "{name} was accepted");
        assert!(e.contains(said), "{name}: {e}");
    }
}

/// The init of the fixture without [[boot.start]], in every shape the gadget has, at two nets: the sha256 of the
/// eight and two texts in a row. Captured from the generator at lab-tools f7442912, before the table existed; a
/// deliberate change of the init's template moves it.
const BEFORE: &str = "7a0b8f6fd4efc296893260c0e2a419ea1e892c7b2f4848c31e47e1116e155300";

#[test]
fn without_boot_start_the_init_is_byte_for_byte_the_one_it_was() {
    let mut hash = Sha256::new();
    for console in ["acm", "ffs"] {
        for rndis in [false, true] {
            for window in [false, true] {
                let device = without_start().replace(
                    "rndis = false\n",
                    &format!("rndis = {rndis}\nconsole = \"{console}\"\nwindow = {window}\n"),
                );
                hash.update(init("before", &device));
            }
        }
    }
    for net in ["43", "7"] {
        let o = run_init("before-net", without_start(), &["--net", net]);
        assert!(o.status.success(), "{o:?}");
        hash.update(o.stdout);
    }
    let got: String = hash.finalize().iter().map(|b| format!("{b:02x}")).collect();
    assert_eq!(got, BEFORE);
}
