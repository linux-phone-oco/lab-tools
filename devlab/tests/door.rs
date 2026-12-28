//! `phone sh` and `phone root` as a command typed by hand: the phone's lines as they come, the command's own
//! status, and a number of its own for each ending that is the door's. The phone here is a stand-in: `ssh`,
//! `sshpass`, `sudo` and `adb` are small scripts that run what they are given in a real `sh`, and a telnet
//! phone is a real `sh` behind a TCP port.

mod common;
#[path = "../src/door_status.rs"]
#[allow(dead_code)]
mod door_status;

use common::{
    adb_device, key_device, password_device, run, serve_a_shell, telnet_device, Door, Ended,
    Scratch,
};
use door_status::Ending;
use std::process::{Child, Command};
use std::time::{Duration, Instant};

/// The script's first line, then a wait for the test's word, then the second: a door that keeps the output for
/// the end gives the test no first line, and the script no word.
fn says_one_then_waits(go: &std::path::Path) -> String {
    format!(
        "echo one\nwhile [ ! -e {} ]; do sleep 0.05; done\necho two\n",
        go.display()
    )
}

fn a_line_is_read_while_the_command_still_runs(name: &str, manifest: impl Fn(&Scratch) -> String) {
    for verb in ["sh", "root"] {
        let s = Scratch::new(&format!("flow-{name}-{verb}"));
        s.stand_ins();
        let go = s.0.join("go");
        let mut door = Door::start(
            &s,
            &manifest(&s),
            &["phone", verb],
            &says_one_then_waits(&go),
        );
        assert_eq!(door.line(), "one\n", "{name} {verb}: {}", door.said());
        std::fs::write(&go, "").unwrap();
        assert_eq!(door.line(), "two\n", "{name} {verb}");
        let ended = door.end();
        assert_eq!(ended.code, 0, "{name} {verb}: {}", ended.err);
    }
}

#[test]
fn a_line_of_an_ssh_phone_is_read_while_the_command_still_runs() {
    a_line_is_read_while_the_command_still_runs("ssh", key_device);
}

#[test]
fn a_line_of_an_adb_phone_is_read_while_the_command_still_runs() {
    a_line_is_read_while_the_command_still_runs("adb", |_| adb_device());
}

#[test]
fn a_line_of_a_telnet_phone_is_read_while_the_command_still_runs() {
    let port = serve_a_shell();
    a_line_is_read_while_the_command_still_runs("telnet", move |_| telnet_device(port));
}

/// The door ended with `ending`: its number, why, and the declared line last on standard error.
fn is(ended: &Ended, ending: Ending) {
    ends_with_line(ended, ending, &ending.line());
}

/// The same, for a command that itself ended with one of the door's numbers.
fn is_reserved(ended: &Ended, command: u32) {
    ends_with_line(
        ended,
        Ending::ReservedStatus,
        &door_status::reserved_line(command),
    );
}

fn ends_with_line(ended: &Ended, ending: Ending, line: &str) {
    assert_eq!(
        ended.code,
        i32::from(ending.number()),
        "{}: {}",
        ending.name(),
        ended.err
    );
    assert!(
        ended
            .err
            .contains(&format!("lpoco-lab: {}: ", ending.name())),
        "{}: {}",
        ending.name(),
        ended.err
    );
    assert!(
        ended.err.ends_with(&format!("\n{line}\n")),
        "not last on standard error: {line}: {:?}",
        ended.err
    );
    let lines_of_that_shape = ended
        .err
        .lines()
        .filter(|l| l.starts_with(door_status::LINE_HEAD));
    assert_eq!(lines_of_that_shape.count(), 1, "{:?}", ended.err);
}

#[test]
fn the_commands_own_status_is_the_doors_exit_with_nothing_of_its_own_said() {
    let port = serve_a_shell();
    let s = Scratch::new("status");
    s.stand_ins();
    let phones = [key_device(&s), adb_device(), telnet_device(port)];
    for manifest in &phones {
        for verb in ["sh", "root"] {
            for status in [0, 1, 7, 126, 127, 239, 250, 255] {
                let script = format!("printf 'said'\n(exit {status})\n");
                let ended = run(&s, manifest, &["phone", verb], &script);
                assert_eq!(
                    (ended.code, ended.out.as_slice()),
                    (status, &b"said"[..]),
                    "{manifest} {verb}: {}",
                    ended.err
                );
                assert_eq!(ended.err, "", "{manifest} {verb} {status}");
            }
        }
    }
    // a command killed by a signal: the shell's 128 and the signal's number
    let ended = run(&s, &key_device(&s), &["phone", "sh"], "kill -TERM $$\n");
    assert_eq!(ended.code, 143, "{}", ended.err);
    assert!(!ended.err.contains(door_status::LINE_HEAD), "{}", ended.err);
    // what the command says on standard error is all there is there
    let ended = run(&s, &key_device(&s), &["phone", "sh"], "echo e >&2\nfalse\n");
    assert_eq!((ended.code, ended.err.as_str()), (1, "e\n"));
}

#[test]
fn a_command_that_exits_in_the_doors_band_is_named_as_that_with_its_number() {
    let s = Scratch::new("band");
    s.stand_ins();
    for command in door_status::BAND {
        // the command leaves its last line unfinished: the door's line still begins one of its own
        let script = format!("printf half >&2\n(exit {command})\n");
        let ended = run(&s, &key_device(&s), &["phone", "sh"], &script);
        is_reserved(&ended, command);
    }
}

#[test]
fn a_status_the_session_said_stands_though_the_connection_then_fails() {
    let s = Scratch::new("said-then-lost");
    s.stand_ins();
    s.stand_in(
        "ssh",
        "for last; do :; done\n[ \"$last\" = true ] && exit 0\nsh -c \"$last\"\nexit 255",
    );
    let ended = run(&s, &key_device(&s), &["phone", "sh"], "echo done\n");
    assert_eq!(
        (ended.code, ended.out.as_slice()),
        (0, &b"done\n"[..]),
        "{}",
        ended.err
    );
    assert!(!ended.err.contains(door_status::LINE_HEAD), "{}", ended.err);
}

/// The far end is killed after the script's lines were read: they are out, and the ending is cut.
fn is_cut_after_its_lines(name: &str, manifest: impl Fn(&Scratch) -> String, far_end: &str) {
    let s = Scratch::new(&format!("cut-{name}"));
    s.stand_ins();
    let go = s.0.join("go");
    let script = format!(
        "echo one\necho '---C stopped rc 0'\nwhile [ ! -e {} ]; do sleep 0.05; done\nkill -9 {far_end}\n",
        go.display()
    );
    let mut door = Door::start(&s, &manifest(&s), &["phone", "root"], &script);
    assert_eq!(door.line(), "one\n", "{name}: {}", door.said());
    assert_eq!(door.line(), "---C stopped rc 0\n", "{name}");
    std::fs::write(&go, "").unwrap();
    let ended = door.end();
    assert!(ended.out.is_empty(), "{name}: {:?}", ended.out);
    is(&ended, Ending::Cut);
}

#[test]
fn a_session_cut_after_the_script_began_is_cut_with_its_lines_already_out() {
    // the far end of ssh and adb is the outer shell that would say the status; over telnet it is the shell itself
    is_cut_after_its_lines("ssh", key_device, "$PPID");
    is_cut_after_its_lines("adb", |_| adb_device(), "$PPID");
    let port = serve_a_shell();
    is_cut_after_its_lines("telnet", move |_| telnet_device(port), "$$");
}

/// Every way to end before the script's begun mark is no-phone or refused, never cut.
#[test]
fn a_session_that_ends_before_the_script_began_is_no_phone_never_cut() {
    let s = Scratch::new("unbegun");
    s.stand_ins();
    // answers when asked whether it is there, then is gone
    s.stand_in("ssh", "case \"$*\" in *' true') exit 0;; esac\nexit 255");
    let ended = run(&s, &key_device(&s), &["phone", "sh"], "echo never\n");
    is(&ended, Ending::NoPhone);
    assert!(ended.out.is_empty());
}

#[test]
fn a_phone_that_does_not_answer_is_no_phone() {
    let s = Scratch::new("silent");
    s.stand_in("ssh", "exit 255");
    s.stand_in("adb", "exit 1");
    let closed = {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        l.local_addr().unwrap().port()
    };
    for manifest in [key_device(&s), adb_device(), telnet_device(closed)] {
        let ended = run(&s, &manifest, &["phone", "sh"], "echo never\n");
        is(&ended, Ending::NoPhone);
    }
}

#[test]
fn a_login_sudo_or_adb_root_that_says_no_is_refused() {
    let s = Scratch::new("refused");
    let script = "echo never\n";
    let refused = |s: &Scratch, manifest: &str, verb: &str| {
        let ended = run(s, manifest, &["phone", verb], script);
        is(&ended, Ending::Refused);
        assert!(ended.out.is_empty(), "{:?}", ended.out);
        ended
    };

    // no password anywhere, then one the phone will not have
    let manifest = password_device();
    refused(&s, &manifest, "sh");
    let folder = s.0.join("home/.config/devlab/p");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("password"), "wrong\n").unwrap();
    s.stand_in("sshpass", "exit 5");
    refused(&s, &manifest, "sh");

    // a key the phone's sshd will not have, in ssh's own words
    s.stand_in(
        "ssh",
        "echo 'lab@10.9.9.8: Permission denied (publickey,password).' >&2\nexit 255",
    );
    refused(&s, &key_device(&s), "sh");

    // the login is good, sudo is not
    s.stand_ins();
    s.stand_in("sudo", "echo 'Sorry, try again.' >&2\nexit 1");
    refused(&s, &manifest, "root");

    // adbd will not run as root, and one that wants the computer allowed
    s.stand_in(
        "adb",
        "[ \"$3\" = root ] && echo 'adbd cannot run as root in production builds'\nexit 0",
    );
    let root = adb_device().replace("user = \"shell\"", "user = \"root\"");
    refused(&s, &root, "root");
    s.stand_in("adb", "echo 'error: device unauthorized.' >&2\nexit 1");
    refused(&s, &adb_device(), "sh");
}

#[test]
fn a_script_naming_a_forbidden_word_is_refused_and_never_sent() {
    let s = Scratch::new("hazard");
    s.stand_ins();
    s.stand_in(
        "ssh",
        &format!("echo \"$*\" >> {}", s.0.join("calls").display()),
    );
    let manifest = format!(
        "{}[[hazard]]\npath = \"/sys/kernel/debug/gpio\"\nwhy = \"the phone hangs\"\n",
        key_device(&s)
    );
    let ended = run(
        &s,
        &manifest,
        &["phone", "root"],
        "cat /sys/kernel/debug/gpio\n",
    );
    is(&ended, Ending::Refused);
    assert!(ended.err.contains("the phone hangs"), "{}", ended.err);
    assert!(!s.0.join("calls").exists(), "nothing reached the phone");
}

#[test]
fn a_mistake_of_the_words_or_the_manifest_is_the_doors_failure_not_the_commands() {
    let s = Scratch::new("door-failed");
    s.stand_ins();
    for args in [
        &["phone", "sh", "--bogus"][..],
        &["phone", "sh", "extra"],
        &["phone", "root", "--connection", "nope"],
    ] {
        let ended = run(&s, &key_device(&s), args, "true\n");
        assert_eq!(
            ended.code,
            i32::from(Ending::DoorFailed.number()),
            "{args:?}: {}",
            ended.err
        );
    }
    is(
        &run(&s, "not a manifest", &["phone", "sh"], "true\n"),
        Ending::DoorFailed,
    );
}

#[test]
fn output_that_telnet_cannot_carry_is_the_doors_failure() {
    let s = Scratch::new("not-text");
    let manifest = telnet_device(serve_a_shell());
    let ended = run(&s, &manifest, &["phone", "sh"], "printf '\\200\\n'\n");
    is(&ended, Ending::DoorFailed);
    assert!(ended.err.contains("not text"), "{}", ended.err);
    assert!(
        ended.err.contains("the command ended with 0"),
        "what a script that changes the phone came to is not lost: {}",
        ended.err
    );
}

#[test]
fn a_look_alike_mark_without_this_runs_nonce_is_passed_on_as_the_scripts_own() {
    let s = Scratch::new("alike");
    s.stand_ins();
    let script = "printf '\\036lpoco-door 1-1 status 0\\n\\036lpoco-door 1-1 begun\\n'\nfalse\n";
    let ended = run(&s, &key_device(&s), &["phone", "sh"], script);
    assert_eq!(
        (ended.code, ended.out.as_slice()),
        (
            1,
            &b"\x1elpoco-door 1-1 status 0\n\x1elpoco-door 1-1 begun\n"[..]
        ),
        "{}",
        ended.err
    );
}

/// A command that says nothing for a while is waited for. The stand-in shows only that the door itself sets no
/// bound on silence; what keeps ssh's own keepalive from cutting it is sshd's to answer (README).
#[test]
fn a_command_silent_for_a_while_is_not_cut() {
    let s = Scratch::new("quiet");
    s.stand_ins();
    let ended = run(
        &s,
        &key_device(&s),
        &["phone", "sh"],
        "sleep 3\necho after\n",
    );
    assert_eq!(
        (ended.code, ended.out.as_slice()),
        (0, &b"after\n"[..]),
        "{}",
        ended.err
    );
}

/// The bound passes while the script sleeps with its output closed; what was said before is already read.
#[test]
fn within_ends_a_command_that_takes_longer_with_its_lines_already_out() {
    let port = serve_a_shell();
    let s = Scratch::new("within");
    s.stand_ins();
    for manifest in [key_device(&s), adb_device(), telnet_device(port)] {
        let script = "echo started\nprintf unfinished\nexec >/dev/null 2>&1\nsleep 10\n";
        let began = Instant::now();
        let mut door = Door::start(&s, &manifest, &["phone", "sh", "--within", "2"], script);
        assert_eq!(door.line(), "started\n", "{manifest}: {}", door.said());
        let ended = door.end();
        is(&ended, Ending::Timeout);
        assert_eq!(ended.out, b"unfinished", "{manifest}");
        assert!(began.elapsed() < Duration::from_secs(8), "{manifest}");
    }
}

#[test]
fn within_bounds_the_reaching_of_the_phone_too() {
    let s = Scratch::new("within-reach");
    s.stand_in(
        "adb",
        "[ \"$3\" = wait-for-device ] && exec sleep 10 >/dev/null 2>&1\nexit 0",
    );
    let root = adb_device().replace("user = \"shell\"", "user = \"root\"");
    let began = Instant::now();
    let ended = run(&s, &root, &["phone", "root", "--within", "1"], "true\n");
    is(&ended, Ending::Timeout);
    assert!(began.elapsed() < Duration::from_secs(8));
}

#[test]
fn a_command_that_ended_keeps_its_status_though_the_session_stays_open_past_the_bound() {
    let s = Scratch::new("within-said");
    s.stand_ins();
    s.stand_in(
        "ssh",
        "for last; do :; done\n[ \"$last\" = true ] && exit 0\nsh -c \"$last\"\nexec sleep 10 2>/dev/null",
    );
    let ended = run(
        &s,
        &key_device(&s),
        &["phone", "sh", "--within", "2"],
        "echo done\n(exit 3)\n",
    );
    assert_eq!(
        (ended.code, ended.out.as_slice()),
        (3, &b"done\n"[..]),
        "{}",
        ended.err
    );
    assert!(!ended.err.contains(door_status::LINE_HEAD), "{}", ended.err);
}

/// The bound ends the session's program, and ssh says a word as it goes: that is said before the door's line.
#[test]
fn the_doors_line_is_last_though_the_session_it_ends_still_speaks() {
    let s = Scratch::new("last-line");
    s.stand_ins();
    s.stand_in(
        "ssh",
        "for last; do :; done\n[ \"$last\" = true ] && exit 0\ntrap 'kill $!; sleep 0.5; echo \"Killed by signal 15.\" >&2; exit 255' TERM\nsleep 20 >/dev/null 2>&1 &\nwait",
    );
    let ended = run(
        &s,
        &key_device(&s),
        &["phone", "sh", "--within", "1"],
        "true\n",
    );
    is(&ended, Ending::Timeout);
    assert!(
        ended.err.contains("Killed by signal 15.\n"),
        "{}",
        ended.err
    );
}

#[test]
fn within_takes_whole_seconds_of_one_or_more() {
    let s = Scratch::new("within-words");
    s.stand_ins();
    for said in ["0", "x", "-1", "1.5"] {
        let ended = run(
            &s,
            &key_device(&s),
            &["phone", "sh", "--within", said],
            "echo never\n",
        );
        assert_eq!(
            ended.code,
            i32::from(Ending::DoorFailed.number()),
            "{said}: {}",
            ended.err
        );
        assert!(ended.out.is_empty(), "{said}");
    }
    let ended = run(
        &s,
        &key_device(&s),
        &["phone", "sh", "--within", "30"],
        "echo quick\n",
    );
    assert_eq!(
        (ended.code, ended.out.as_slice()),
        (0, &b"quick\n"[..]),
        "{}",
        ended.err
    );
}

/// A telnet shell is hung up with its connection: a line that cannot be carried must not end the script.
#[test]
fn output_that_telnet_cannot_carry_does_not_stop_the_script() {
    let s = Scratch::new("not-text-runs-on");
    let manifest = telnet_device(serve_a_shell());
    let went_on = s.0.join("went-on");
    let script = format!(
        "echo a\nprintf '\\200\\n'\nsleep 1\necho b\ntouch {}\n",
        went_on.display()
    );
    let ended = run(&s, &manifest, &["phone", "sh"], &script);
    is(&ended, Ending::DoorFailed);
    assert_eq!(ended.out, b"a\n");
    assert!(went_on.exists(), "the script ran to its end");
}

/// A phone that restarts sends no close: the connection itself has to ask.
#[test]
fn a_telnet_session_asks_after_a_silent_phone() {
    let s = Scratch::new("telnet-keepalive");
    let port = serve_a_shell();
    let mut door = Door::start(
        &s,
        &telnet_device(port),
        &["phone", "sh"],
        "echo up\nsleep 2\n",
    );
    assert_eq!(door.line(), "up\n", "{}", door.said());
    // /proc/net/tcp: the far address, the state (01 established) and the timer running on it (02 keepalive)
    let table = std::fs::read_to_string("/proc/net/tcp").unwrap();
    let far = format!(":{port:04X}");
    let timers: Vec<&str> = table
        .lines()
        .filter_map(|line| {
            let fields: Vec<&str> = line.split_whitespace().collect();
            let ours = fields.get(2)?.ends_with(&far) && fields.get(3) == Some(&"01");
            ours.then(|| fields.get(5).copied()).flatten()
        })
        .collect();
    assert!(
        timers.len() == 1 && timers[0].starts_with("02:"),
        "{timers:?}"
    );
    assert_eq!(door.end().code, 0);
}

#[test]
fn an_ssh_session_asks_after_a_silent_phone_and_runs_in_a_posix_shell_whatever_the_login_shell() {
    let s = Scratch::new("ssh-words");
    s.stand_ins();
    let calls = s.0.join("calls");
    s.stand_in(
        "ssh",
        &format!(
            "for last; do :; done\nprintf '%s\\n' \"$*\" >> {}\nexec sh -c \"$last\"",
            calls.display()
        ),
    );
    let ended = run(&s, &key_device(&s), &["phone", "sh"], "echo x\n");
    assert_eq!(ended.code, 0, "{}", ended.err);
    let said = std::fs::read_to_string(&calls).unwrap();
    let session = said.lines().find(|l| !l.ends_with(" true")).unwrap();
    assert!(
        session.contains("-o ServerAliveInterval=5 -o ServerAliveCountMax=6"),
        "{session}"
    );
    assert!(session.contains("lab@10.9.9.8 exec sh -c '"), "{session}");
}

/// The process whose number `file` holds is gone, or goes within a moment.
fn is_gone(file: &std::path::Path) {
    let pid = std::fs::read_to_string(file).unwrap().trim().to_string();
    let began = Instant::now();
    while std::path::Path::new(&format!("/proc/{pid}")).exists() {
        assert!(
            began.elapsed() < Duration::from_secs(5),
            "process {pid} is left running"
        );
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn what_the_door_started_is_ended_with_it() {
    let s = Scratch::new("left");
    s.stand_ins();
    let pid = s.0.join("pid");
    // ssh that writes its number and then says nothing more, or goes on printing
    let ssh = |then: &str| {
        format!(
            "for last; do :; done\n[ \"$last\" = true ] && exit 0\necho $$ > {}\n{then}",
            pid.display()
        )
    };
    s.stand_in("ssh", &ssh("exec sleep 20 >/dev/null 2>&1"));
    let ended = run(
        &s,
        &key_device(&s),
        &["phone", "sh", "--within", "1"],
        "true\n",
    );
    is(&ended, Ending::Timeout);
    is_gone(&pid);

    // the reader of the door's output goes away, and ssh stays though its own output can no longer be written
    std::fs::remove_file(&pid).unwrap();
    s.stand_in(
        "ssh",
        &ssh("trap '' PIPE\nwhile echo x; do sleep 0.05; done 2>/dev/null\nexec sleep 60 >/dev/null 2>&1"),
    );
    let mut door = Door::start(&s, &key_device(&s), &["phone", "sh"], "true\n");
    door.line();
    is(&door.hang_up(), Ending::DoorFailed);
    is_gone(&pid);
}

#[test]
fn an_adb_that_is_not_allowed_is_refused_for_the_user_root_too() {
    let s = Scratch::new("adb-unauthorized-root");
    s.stand_in("adb", "echo 'error: device unauthorized.' >&2\nexit 1");
    let root = adb_device().replace("user = \"shell\"", "user = \"root\"");
    is(
        &run(&s, &root, &["phone", "root"], "true\n"),
        Ending::Refused,
    );
}

#[test]
fn a_program_this_machine_does_not_have_is_the_doors_failure_not_a_missing_phone() {
    let s = Scratch::new("no-program");
    let bare = s.0.join("bin").display().to_string();
    let root = adb_device().replace("user = \"shell\"", "user = \"root\"");
    for manifest in [key_device(&s), adb_device(), root] {
        let ended = Door::start_on_path(&s, &manifest, &["phone", "sh"], "true\n", &bare).end();
        is(&ended, Ending::DoorFailed);
    }
}

#[test]
fn a_usage_mistake_says_which_ending_it_is() {
    let s = Scratch::new("usage");
    let ended = run(&s, &key_device(&s), &["phone", "sh", "--bogus"], "true\n");
    is(&ended, Ending::DoorFailed);
}

/// The door with a standard error that takes nothing, and the script's file on its standard input.
fn with_a_full_standard_error(s: &Scratch, words: &str, script: &str) -> Child {
    let manifest = s.0.join("device.toml");
    std::fs::write(&manifest, key_device(s)).unwrap();
    let input = s.0.join("script");
    std::fs::write(&input, script).unwrap();
    let path = format!(
        "{}:{}",
        s.0.join("bin").display(),
        std::env::var("PATH").unwrap()
    );
    Command::new("sh")
        .args([
            "-c",
            &format!("exec \"$0\" --device \"$1\" {words} 2>/dev/full"),
        ])
        .arg(env!("CARGO_BIN_EXE_lpoco-lab"))
        .arg(&manifest)
        .env("HOME", s.0.join("home"))
        .env("PATH", path)
        .stdin(std::fs::File::open(&input).unwrap())
        .spawn()
        .unwrap()
}

/// Standard error that takes nothing (a full disk, a reader gone) changes no status.
#[test]
fn a_standard_error_that_cannot_be_written_leaves_the_status_as_it_is() {
    let s = Scratch::new("full");
    s.stand_in("ssh", "exit 255");
    for (words, ending) in [
        ("phone sh", Ending::NoPhone),
        ("phone sh --bogus", Ending::DoorFailed),
    ] {
        let status = with_a_full_standard_error(&s, words, "").wait().unwrap();
        assert_eq!(status.code(), Some(i32::from(ending.number())), "{words}");
    }
}

/// The word that a change waits for another is lost with such a standard error; the script still runs.
#[test]
fn a_change_that_waits_runs_though_its_standard_error_takes_nothing() {
    let s = Scratch::new("full-wait");
    s.stand_ins();
    let go = s.0.join("go");
    let holds = format!(
        "echo held\nwhile [ ! -e {} ]; do sleep 0.05; done\n",
        go.display()
    );
    let mut first = Door::start(&s, &key_device(&s), &["phone", "root"], &holds);
    assert_eq!(first.line(), "held\n", "{}", first.said());
    let mut second = with_a_full_standard_error(&s, "phone root", "(exit 7)\n");
    // long enough for it to find the phone and wait at the lock
    std::thread::sleep(Duration::from_millis(500));
    assert!(second.try_wait().unwrap().is_none(), "it waits its turn");
    std::fs::write(&go, "").unwrap();
    assert_eq!(second.wait().unwrap().code(), Some(7));
    assert_eq!(first.end().code, 0);
}

#[test]
fn help_and_the_readme_say_the_statuses_as_the_door_has_them() {
    let s = Scratch::new("help");
    for verb in ["sh", "root"] {
        let ended = run(&s, "", &["phone", verb, "--help"], "");
        let help = String::from_utf8_lossy(&ended.out).into_owned();
        assert!(help.contains(&door_status::table()), "{help}");
    }
    let readme = include_str!("../../README.md");
    assert!(
        readme.contains(&door_status::table()),
        "README.md holds this table:\n{}",
        door_status::table()
    );
    let shape = format!("`{}NAME (NUMBER)`", door_status::LINE_HEAD);
    let reserved = format!("`{}`", door_status::reserved_line("N"));
    for line in [shape, reserved] {
        assert!(readme.contains(&line), "README.md says the line {line}");
    }
}
