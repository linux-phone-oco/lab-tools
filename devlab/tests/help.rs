//! lpoco-lab's command line is declared once with argenv (backlog lpoco-lab-argenv): every command and
//! subcommand answers `--help` with the arguments clap gave it, and a misspelt flag is refused.
//!
//! The table below is what clap's `--help` listed for each path before the move: the words (summary
//! fragment, value names and flags) a reader needs to find in the new usage.

use std::process::Command;

fn run(args: &[&str]) -> (i32, String, String) {
    let o = Command::new(env!("CARGO_BIN_EXE_lpoco-lab"))
        .args(args)
        .output()
        .unwrap();
    (
        o.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&o.stdout).into_owned(),
        String::from_utf8_lossy(&o.stderr).into_owned(),
    )
}

/// (the path, words its usage must hold)
const PATHS: &[(&[&str], &[&str])] = &[
    (
        &[],
        &[
            "--device",
            "--version",
            "phone",
            "flash",
            "provision",
            "test",
            "hear",
            "health",
            "gather",
            "suite",
            "mcp",
            "watch",
            "fastboot",
            "keeper",
            "guard",
            "kernel",
        ],
    ),
    (&["phone"], &["find", "sh", "root", "put", "reboot"]),
    (&["phone", "find"], &["address that answers"]),
    (&["phone", "sh"], &["standard input as the user"]),
    (
        &["phone", "root"],
        &["standard input as root", "--connection"],
    ),
    (&["phone", "put"], &["LOCAL", "REMOTE", "--connection"]),
    (&["phone", "reboot"], &["answers again"]),
    (
        &["phone", "outside-login"],
        &["no password", "--connection"],
    ),
    (
        &["flash"],
        &["NOW", "IMAGE", "BOOTLOADER", "--dtb", "--as-is"],
    ),
    (&["provision"], &["NOW", "Wi-Fi"]),
    (&["test"], &["device's checks"]),
    (&["hear"], &["--placed", "microphone"]),
    (&["health"], &["--hear", "--placed", "regression"]),
    (
        &["judge"],
        &[
            "read",
            "first",
            "candidate",
            "discard",
            "accepted",
            "compare",
            "word",
        ],
    ),
    (&["judge", "accepted"], &["COMPOSITION", "JSON"]),
    (&["judge", "compare"], &["BEFORE", "AFTER", "--expected"]),
    (
        &["judge", "word"],
        &["COMPOSITION", "--within", "successful"],
    ),
    (&["judge", "discard"], &["COMPOSITION", "none is deleted"]),
    (
        &["judge", "read"],
        &["COMPOSITION", "--from-image", "--connection"],
    ),
    (&["judge", "first"], &["COMPOSITION", "after an hour"]),
    (&["judge", "candidate"], &["COMPOSITION", "--against"]),
    (&["gather"], &["NOW", "--docs", "--land", "devicebase.toml"]),
    (&["suite"], &["put", "run", "latest", "off", "on", "list"]),
    (
        &["suite", "put"],
        &["NOW", "--runner", "--built-runner", "--here"],
    ),
    (&["suite", "run"], &["exit 1 when unhealthy"]),
    (&["suite", "latest"], &["JSON lines"]),
    (&["suite", "off"], &["TEST", "--reason", "--by"]),
    (&["suite", "on"], &["TEST"]),
    (&["suite", "list"], &["conditions"]),
    (&["mcp"], &["MCP server"]),
    (&["watch"], &["after every boot"]),
    (
        &["fastboot"],
        &["state", "getvar", "boot", "reboot", "set-active"],
    ),
    (&["fastboot", "state"], &["read only"]),
    (&["fastboot", "getvar"], &["NAME"]),
    (&["fastboot", "boot"], &["NOW", "IMAGE"]),
    (&["fastboot", "reboot"], &["NOW", "--bootloader"]),
    (&["fastboot", "set-active"], &["NOW", "SLOT"]),
    (&["keeper"], &["take", "renew", "release", "status"]),
    (&["keeper", "take"], &["NAME", "lease"]),
    (&["keeper", "renew"], &["NAME", "90 minutes"]),
    (&["keeper", "release"], &["NAME"]),
    (&["keeper", "status"], &["free"]),
    (
        &["guard"],
        &["tool", "ssh-config", "ssh-meets", "ssh-refuses"],
    ),
    (&["guard", "tool"], &["PreToolUse"]),
    (
        &["guard", "ssh-config"],
        &["--also-without-a-terminal", "--check", "--ssh-config"],
    ),
    (&["guard", "ssh-meets"], &["HOST"]),
    (&["guard", "ssh-refuses"], &["HOST"]),
    (
        &["kernel"],
        &["install", "try", "log", "remove", "keep", "unkeep"],
    ),
    (
        &["kernel", "install"],
        &["NAME", "VMLINUZ", "DTB", "MODULES", "--cmdline"],
    ),
    (&["kernel", "try"], &["NAME", "--dtb"]),
    (&["kernel", "log"], &["timed-out try"]),
    (&["kernel", "remove"], &["NAME"]),
    (&["kernel", "keep"], &["NAME", "NOW"]),
    (&["kernel", "unkeep"], &["NAME", "NOW"]),
];

#[test]
fn every_path_answers_help_with_its_arguments() {
    for (path, words) in PATHS {
        for flag in ["--help", "-h"] {
            let mut args: Vec<&str> = path.to_vec();
            args.push(flag);
            let (code, out, err) = run(&args);
            assert_eq!(code, 0, "{args:?}: stderr {err}");
            assert!(out.starts_with("Usage: lpoco-lab"), "{args:?}: {out}");
            for w in *words {
                assert!(out.contains(w), "{args:?} lacks {w:?}:\n{out}");
            }
        }
    }
}

/// The usage errors, one per way parse() can refuse: each is exit 2 with the mistake and the usage of what was meant.
/// Every positional a command requires is left out once, so each "the argument X is needed" is pinned.
const MISTAKES: &[&[&str]] = &[
    // no command, a group without its action, a word that is none, a flag with no value or none declared
    &[],
    &["phone"],
    &["bogus"],
    &["phone", "bogus"],
    &["phone", "--bogus"],
    &["--device"],
    &["--device", "x"],
    &["test", "--no-such-flag"],
    &["suite", "put", "now", "--runner"],
    // a flag of another command
    &["phone", "find", "--dtb", "x"],
    &["fastboot", "state", "--bootloader"],
    &["suite", "on", "t", "--reason", "x"],
    &["kernel", "install", "n", "v", "d", "m", "--dtb", "x"],
    // more words than the command takes
    &["phone", "put", "a", "b", "c"],
    &["test", "x"],
    &["phone", "find", "x"],
    &["kernel", "keep", "k", "now", "x"],
    // two ways to say one thing
    &["suite", "put", "now", "--runner", "a", "--built-runner"],
    // a flag the command requires
    &["suite", "off", "t"],
    // each required argument, missing
    &["phone", "put"],
    &["phone", "put", "a"],
    &["judge", "read"],
    &["judge", "first"],
    &["judge", "candidate"],
    &["judge", "candidate", "n"],
    &["judge", "discard"],
    &["judge", "first", "n", "--against", "m"],
    &["judge", "accepted"],
    &["judge", "compare"],
    &["judge", "compare", "a"],
    &["judge", "word"],
    &["judge", "word", "n"],
    &["flash"],
    &["flash", "now"],
    &["flash", "now", "i"],
    &["provision"],
    &["gather"],
    &["suite", "put"],
    &["suite", "off"],
    &["suite", "on"],
    &["fastboot", "getvar"],
    &["fastboot", "boot"],
    &["fastboot", "boot", "now"],
    &["fastboot", "reboot"],
    &["fastboot", "set-active"],
    &["fastboot", "set-active", "now"],
    &["job", "start"],
    &["job", "start", "n"],
    &["job", "status"],
    &["job", "log"],
    &["job", "stop"],
    &["keeper", "take"],
    &["keeper", "renew"],
    &["keeper", "release"],
    &["kernel", "install"],
    &["kernel", "install", "n"],
    &["kernel", "install", "n", "v"],
    &["kernel", "install", "n", "v", "d"],
    &["kernel", "try"],
    &["kernel", "remove"],
    &["kernel", "keep"],
    &["kernel", "keep", "k"],
    &["kernel", "unkeep"],
    &["kernel", "unkeep", "k"],
    // help wins over a mistake in the words
    &["bogus", "--help"],
    &["phone", "bogus", "-h"],
];

/// What the program said to each way of asking, whole - `--help` of every path and every usage error - read
/// from the binary before its command tree was declared once (capture-refactor-compare). A change that
/// moves a word, a flag, a line of usage or an exit code shows here. `PIN_USAGE=write` writes what it says
/// now to tests/usage_transcript.new.txt and the test still fails: a person reads the diff, then moves it.
fn transcript() -> String {
    let mut out = String::new();
    let mut ask = |args: &[&str]| {
        let (code, stdout, stderr) = run(args);
        out.push_str(&format!(
            "$ lpoco-lab {}\nexit {code}\n--- stdout\n{stdout}--- stderr\n{stderr}\n",
            args.join(" ")
        ));
    };
    for (path, _) in PATHS {
        for flag in ["--help", "-h"] {
            let mut args: Vec<&str> = path.to_vec();
            args.push(flag);
            ask(&args);
        }
    }
    for args in MISTAKES {
        ask(args);
    }
    out
}

#[test]
fn what_it_says_to_every_help_and_every_mistake_is_pinned_whole() {
    let pins = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/usage_transcript.txt");
    let said = transcript();
    let pinned = std::fs::read_to_string(&pins).unwrap();
    if said != pinned && std::env::var("PIN_USAGE").as_deref() == Ok("write") {
        // never a pass: what it says now is written beside the pin, for a person to read and move over it
        let new = pins.with_file_name("usage_transcript.new.txt");
        std::fs::write(&new, &said).unwrap();
        panic!(
            "usage differs from {}: {} written - review it (diff), then mv it over the pin",
            pins.display(),
            new.display()
        );
    }
    if said != pinned {
        let first = said.lines().zip(pinned.lines()).find(|(a, b)| a != b);
        panic!(
            "usage differs from {} (first differing line, now / pinned: {first:?}; {} lines now, {} pinned)",
            pins.display(),
            said.lines().count(),
            pinned.lines().count()
        );
    }
}

#[test]
fn the_environment_it_reads_is_declared() {
    let (_, out, _) = run(&["--help"]);
    for v in ["PHONE_PASS", "DEVLAB_MICROPHONE"] {
        assert!(out.contains(v), "{v} missing:\n{out}");
    }
}

#[test]
fn a_flag_for_another_command_is_refused() {
    let (code, _, err) = run(&["phone", "find", "--dtb", "x"]);
    assert_ne!(code, 0, "{err}");
    let (code, _, _) = run(&["test", "--no-such-flag"]);
    assert_ne!(code, 0);
}

#[test]
fn a_missing_or_extra_argument_is_refused_with_the_usage_before_any_manifest_is_read() {
    for args in [
        &["phone", "put", "a"][..],
        &["phone", "put", "a", "b", "c"],
        &["suite", "off", "t"],
        &["suite", "put", "now", "--runner", "a", "--built-runner"],
        &["kernel", "keep", "k"],
        &["kernel", "install", "n", "v", "d", "m", "--dtb", "x"],
        &["suite", "on", "t", "--reason", "x"],
        &["fastboot", "state", "--bootloader"],
        &["phone", "find", "--dtb", "x"],
        &["test", "--no-such-flag"],
        &["bogus"],
        &["suite", "put", "now", "--runner"],
    ] {
        let (code, _, err) = run(args);
        assert_eq!(code, 2, "{args:?}: {err}");
        assert!(err.contains("Usage: lpoco-lab"), "{args:?}: {err}");
    }
    // help wins over a mistake in the words
    let (code, out, _) = run(&["bogus", "--help"]);
    assert_eq!(code, 0);
    assert!(out.starts_with("Usage: lpoco-lab"));
}
