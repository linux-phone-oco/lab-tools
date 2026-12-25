//! `[boot] fall_back`: where a start that gives up sends the phone - `restart`, as when not declared, or the
//! `bootloader` by that word, so a default boot that failed is not started again in a circle.

use sha2::{Digest, Sha256};
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::process::{Command, Output};

/// walleye's manifest with a [[boot.start]] table whose program restarts the phone when it ends.
const DEVICE: &str = include_str!("fixtures/start/device.toml");

fn folder(name: &str) -> PathBuf {
    let d = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("fall-back-{name}"));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    d
}

/// The fixture with these lines added to its `[boot]`.
fn with(boot_lines: &str) -> String {
    let with = DEVICE.replace("\n[boot]\n", &format!("\n[boot]\n{boot_lines}"));
    assert!(boot_lines.is_empty() || with != DEVICE);
    with
}

fn run_init(name: &str, device: &str) -> Output {
    let p = folder(name).join("device.toml");
    fs::write(&p, device).unwrap();
    Command::new(env!("CARGO_BIN_EXE_lpoco-bringup"))
        .args(["initramfs", "init", "--device"])
        .arg(&p)
        .output()
        .unwrap()
}

fn init(name: &str, device: &str) -> String {
    let o = run_init(name, device);
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    String::from_utf8(o.stdout).unwrap()
}

fn sha256(text: &str) -> String {
    Sha256::digest(text)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// The sha256 of the fixture's init, without and with a hand-over, as the generator made it before the key existed
/// (lab-tools fe56d194); a deliberate change of the init's template moves them.
const BEFORE: [(&str, &str); 2] = [
    (
        "",
        "8fe14ffc9b9d8c1fd9422a1f7da56f047da2b547b4d36c7a914b7955b4ae8c23",
    ),
    (
        "hand_over = true\n",
        "42eac6b170b00a7168d1b2b4887e9b805cd665056d3de41b02c822befac705f3",
    ),
];

#[test]
fn with_no_fall_back_or_a_plain_one_the_init_is_byte_for_byte_the_one_it_was() {
    for (lines, before) in BEFORE {
        assert_eq!(sha256(&init("absent", &with(lines))), before, "{lines:?}");
        let restart = format!("{lines}fall_back = \"restart\"\n");
        assert_eq!(sha256(&init("restart", &with(&restart))), before);
    }
}

const BY_THE_WORD: &str = "fall_back = \"bootloader\"\n";

/// The fixture's device with these `[[boot.start]]` entries instead of its own.
fn starting(boot_lines: &str, entries: &str) -> String {
    let device = with(boot_lines);
    let base = device.split_once("\n[[boot.start]]").expect("the table").0;
    format!("{base}\n{entries}")
}

fn entry(run: &[&str]) -> String {
    let run = toml::Value::from(run.to_vec());
    format!("[[boot.start]]\nrun = {run}\non_exit = \"restart\"\n")
}

/// The line of the init that starts `program` in its wrapper.
fn line<'a>(init: &'a str, program: &str) -> &'a str {
    init.lines()
        .map(str::trim_start)
        .find(|l| l.starts_with("( ") && l.contains(program))
        .unwrap_or_else(|| panic!("no line starts {program}:\n{init}"))
}

#[test]
fn by_the_word_an_ended_program_has_restart2_give_it_and_the_sysrq_does_not_wait_for_restart2() {
    let s = init(
        "word",
        &starting(BY_THE_WORD, &entry(&["/bin/sh", "-c", "exit 7"])),
    );
    let dir = folder("word-run");
    let said = dir.join("said");
    // restart2 is a stand-in that hangs, as a restart by the word does where the device shutdown does not end: until
    // the wrapper has run its own reboot, so that no time is leant on; a wrapper that waited for it would see it end
    // after HANGS_AT_MOST_S, long past any a busy machine takes for those steps, and before them
    const HANGS_AT_MOST_S: u32 = 60;
    let rebooted = dir.join("rebooted");
    let restart2 = dir.join("restart2");
    fs::write(
        &restart2,
        format!(
            "#!/bin/sh\necho \"$*\" > '{}'\nn=0\nwhile [ ! -f '{}' ] && [ $n -lt {HANGS_AT_MOST_S} ]; do sleep 1; n=$((n+1)); done\necho restart2 returned\n",
            said.display(),
            rebooted.display()
        ),
    )
    .unwrap();
    fs::set_permissions(&restart2, fs::Permissions::from_mode(0o755)).unwrap();
    // the kernel log and the sysrq trigger are standard output here
    let run = line(&s, "/bin/sh ")
        .replace("/dev/kmsg", "/dev/stdout")
        .replace("/proc/sysrq-trigger", "/dev/stdout")
        .replace("/bin/restart2", restart2.to_str().unwrap());
    let o = Command::new("sh")
        .args([
            "-c",
            &format!(
                "sleep() {{ echo \"sleep $1\"; }}\nreboot() {{ echo \"reboot $*\"; : > '{}'; }}\n{run}\nwait\n",
                rebooted.display()
            ),
        ])
        .output()
        .unwrap();
    assert!(o.status.success(), "{run}\n{o:?}");
    assert_eq!(
        String::from_utf8_lossy(&o.stdout)
            .lines()
            .collect::<Vec<_>>(),
        [
            "walleye-init: /bin/sh ended (7): self-reboot now",
            "sleep 25",
            "s",
            "sleep 1",
            "b",
            "sleep 5",
            "reboot -f",
            "restart2 returned"
        ],
        "{run}"
    );
    assert_eq!(fs::read_to_string(said).unwrap(), "--command bootloader\n");
}

#[test]
fn by_the_word_with_a_hand_over_the_wrapper_waits_with_restart2_or_without() {
    let s = init(
        "word-hand-over",
        &starting(
            &format!("hand_over = true\n{BY_THE_WORD}"),
            &entry(&["/bin/sh", "-c", "exit 7"]),
        ),
    );
    // after switch_root the ramdisk is emptied: there is no restart2 to run, and still the petting process may be
    // on its way to the word
    for there in [false, true] {
        let dir = folder(if there {
            "word-hand-over-before"
        } else {
            "word-hand-over-after"
        });
        let said = dir.join("said");
        let restart2 = dir.join("restart2");
        if there {
            fs::write(
                &restart2,
                format!("#!/bin/sh\necho \"$*\" > '{}'\n", said.display()),
            )
            .unwrap();
            fs::set_permissions(&restart2, fs::Permissions::from_mode(0o755)).unwrap();
        }
        let run = line(&s, "/bin/sh ")
            .replace("/proc/sysrq-trigger", dir.join("sysrq").to_str().unwrap())
            .replace("/dev/kmsg", dir.join("kmsg").to_str().unwrap())
            .replace("/bin/restart2", restart2.to_str().unwrap());
        let slept = dir.join("slept");
        let o = Command::new("sh")
            .args([
                "-c",
                &format!(
                    "sleep() {{ echo \"$1\" >> '{}'; }}\nreboot() {{ :; }}\n{run}\nwait\n",
                    slept.display()
                ),
            ])
            .output()
            .unwrap();
        assert!(o.status.success(), "{run}\n{o:?}");
        assert_eq!(String::from_utf8_lossy(&o.stderr), "", "{run}");
        assert_eq!(fs::read_to_string(dir.join("sysrq")).unwrap(), "s\nb\n");
        assert_eq!(fs::read_to_string(slept).unwrap(), "25\n1\n5\n", "{run}");
        assert_eq!(
            fs::read_to_string(said).ok().as_deref(),
            there.then_some("--command bootloader\n"),
            "{run}"
        );
    }
}

/// The image of `d` packed from a spec of its `/init` and these lines.
fn pack(d: &std::path::Path, lines: &str) -> Output {
    fs::write(d.join("spec"), format!("file /init init 755 0 0\n{lines}")).unwrap();
    Command::new(env!("CARGO_BIN_EXE_lpoco-bringup"))
        .args(["initramfs", "build", "--spec", "spec", "--out", "ramdisk"])
        .current_dir(d)
        .output()
        .unwrap()
}

#[test]
fn by_the_word_a_ramdisk_without_restart2_is_refused_whatever_it_starts() {
    let program = "dir /bin 755 0 0\nfile /bin/thing program 755 0 0\n";
    let restart2 = "file /bin/restart2 program 755 0 0\n";
    for (name, entries) in [
        ("word-starts", entry(&["/bin/thing"])),
        ("word-starts-nothing", String::new()),
    ] {
        let d = folder(name);
        fs::write(d.join("program"), "a program").unwrap();
        fs::write(d.join("init"), init(name, &starting(BY_THE_WORD, &entries))).unwrap();
        // `init` cleared the folder
        fs::write(d.join("program"), "a program").unwrap();
        let o = pack(&d, program);
        let e = String::from_utf8_lossy(&o.stderr);
        assert!(!o.status.success() && !d.join("ramdisk").exists(), "{name}");
        assert!(
            e.contains("/bin/restart2") && e.contains("fall_back"),
            "{e}"
        );
        let o = pack(
            &d,
            &format!("{program}file /bin/restart2 program 644 0 0\n"),
        );
        assert!(!o.status.success(), "{name}: one that cannot be run");
        let o = pack(&d, &format!("{program}{restart2}"));
        assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    }
    // not declared, no restart2 is asked for
    let d = folder("plain-pack");
    let text = init("plain-pack", &starting("", &entry(&["/bin/thing"])));
    fs::write(d.join("init"), text).unwrap();
    fs::write(d.join("program"), "a program").unwrap();
    let o = pack(&d, program);
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
}

const PETTER: &str = "/bin/lpoco-lease-petter";

#[test]
fn by_the_word_the_petters_line_is_given_the_fall_back_boot_declares() {
    let run = [PETTER, "--window", "300"];
    let s = init("petter", &starting(BY_THE_WORD, &entry(&run)));
    assert!(
        line(&s, PETTER).starts_with(&format!("( {PETTER} --window 300 --fall-back bootloader; ")),
        "{s}"
    );
    // not declared or a plain one: the line is as written
    for lines in ["", "fall_back = \"restart\"\n"] {
        let s = init("petter-plain", &starting(lines, &entry(&run)));
        assert!(
            line(&s, PETTER).starts_with(&format!("( {PETTER} --window 300; ")),
            "{s}"
        );
    }
    // a line that says what [boot] says is as written, in either form the petter reads
    for (lines, said, written) in [
        (
            BY_THE_WORD,
            &["--fall-back", "bootloader"][..],
            "--fall-back bootloader",
        ),
        // one word, quoted as the init quotes any word that holds `=`
        (
            BY_THE_WORD,
            &["--fall-back=bootloader"][..],
            "'--fall-back=bootloader'",
        ),
        ("", &["--fall-back", "restart"][..], "--fall-back restart"),
        // [boot] declares nothing: what the petter is told is the device's own, as before the key
        (
            "",
            &["--fall-back", "bootloader"][..],
            "--fall-back bootloader",
        ),
    ] {
        let run: Vec<&str> = run.iter().chain(said).copied().collect();
        let s = init("petter-said", &starting(lines, &entry(&run)));
        let want = format!("( {PETTER} --window 300 {written}; ");
        assert!(line(&s, PETTER).starts_with(&want), "{want}\n{s}");
    }
    // another program's words are its own
    let s = init(
        "not-the-petter",
        &starting(
            BY_THE_WORD,
            &entry(&["/bin/walleye-petter", "--fall-back", "x"]),
        ),
    );
    assert!(
        line(&s, "/bin/walleye-petter").starts_with("( /bin/walleye-petter --fall-back x; "),
        "{s}"
    );
}

#[test]
fn a_petter_line_that_says_another_fall_back_than_boot_is_refused_naming_both() {
    for (lines, said, declared) in [
        (BY_THE_WORD, &["--fall-back", "restart"][..], "bootloader"),
        (BY_THE_WORD, &["--fall-back=restart"][..], "bootloader"),
        (
            "fall_back = \"restart\"\n",
            &["--fall-back", "bootloader"][..],
            "restart",
        ),
        // the last one is the one the petter would take
        (
            BY_THE_WORD,
            &["--fall-back", "bootloader", "--fall-back", "restart"][..],
            "bootloader",
        ),
        (BY_THE_WORD, &["--fall-back"][..], "bootloader"),
    ] {
        let run: Vec<&str> = [PETTER].iter().chain(said).copied().collect();
        let o = run_init("petter-other", &starting(lines, &entry(&run)));
        let e = String::from_utf8_lossy(&o.stderr);
        assert!(!o.status.success(), "{said:?} under {lines:?} was accepted");
        assert!(
            e.contains("[[boot.start]] entry 1")
                && e.contains("--fall-back")
                && e.contains(&format!("[boot] fall_back is {declared}")),
            "{e}"
        );
    }
}

/// An older petter refuses `--fall-back` and ends at once: with nothing done on its end, the phone would stay up
/// with no one to end it.
#[test]
fn by_the_word_a_petter_that_is_not_restarted_on_its_end_is_refused() {
    let not_restarted = |said: &[&str]| {
        let run: Vec<&str> = [PETTER].iter().chain(said).copied().collect();
        entry(&run).replace("on_exit = \"restart\"", "on_exit = \"nothing\"")
    };
    for said in [&[][..], &["--fall-back", "bootloader"][..]] {
        let o = run_init(
            "petter-nothing",
            &starting(BY_THE_WORD, &not_restarted(said)),
        );
        let e = String::from_utf8_lossy(&o.stderr);
        assert!(!o.status.success(), "{said:?} was accepted");
        assert!(
            e.contains("[[boot.start]] entry 1") && e.contains("on_exit = \"restart\""),
            "{e}"
        );
    }
    // without the word declared it is as before
    for lines in ["", "fall_back = \"restart\"\n"] {
        init(
            "petter-nothing-plain",
            &starting(lines, &not_restarted(&[])),
        );
    }
}

#[test]
fn a_fall_back_is_restart_or_bootloader_and_another_word_is_refused_naming_it() {
    for word in ["restart", "bootloader"] {
        // a folder of its own: another test, run at the same time, has one named "restart"
        let o = run_init(
            &format!("word-{word}"),
            &with(&format!("fall_back = \"{word}\"\n")),
        );
        assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    }
    for word in ["recovery", "Bootloader", ""] {
        let o = run_init("wrong", &with(&format!("fall_back = \"{word}\"\n")));
        let e = String::from_utf8_lossy(&o.stderr);
        assert!(!o.status.success(), "{word:?} was accepted");
        assert!(e.contains(&format!("unknown variant `{word}`")), "{e}");
        assert!(e.contains("fall_back"), "{e}");
    }
}
