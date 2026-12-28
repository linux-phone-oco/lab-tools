//! The hook itself, asked as Claude Code asks it: `devlab guard tool` with an event on standard input, in a home
//! that holds what devlab has met. It judges text and reads files; nothing here reaches a phone. The addresses and
//! the adb serial are walleye's, as device.toml declares them.

use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};

const SERIAL: &str = "FA81N1A00790";

struct Lab(PathBuf);

/// The hook's answer: its exit code, what it gave the agent on a pass, and what it said on a refusal.
struct Answer {
    code: Option<i32>,
    context: String,
    said: String,
}

impl Lab {
    fn new(name: &str) -> Lab {
        let home = std::env::temp_dir().join(format!("guard-tool-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        let lab = Lab(home);
        lab.write(
            ".local/state/devlab/google-walleye/addresses",
            "172.16.43.1\n",
        );
        lab.write(
            ".local/state/devlab/google-walleye/adb",
            &format!("{SERIAL} android\n"),
        );
        lab
    }

    fn write(&self, path: &str, text: &str) {
        let path = self.0.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    /// The tool's call of `tool`, made in the folder `work` of this home.
    fn asked(&self, tool: &str, command: &str) -> Answer {
        std::fs::create_dir_all(self.0.join("work")).unwrap();
        let event = serde_json::json!({
            "tool_name": tool,
            "cwd": self.0.join("work"),
            "tool_input": { "command": command },
        });
        let mut hook = Command::new(env!("CARGO_BIN_EXE_devlab"))
            .args(["guard", "tool"])
            .env_clear()
            .env("HOME", &self.0)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        hook.stdin
            .take()
            .unwrap()
            .write_all(event.to_string().as_bytes())
            .unwrap();
        let out = hook.wait_with_output().unwrap();
        let context = serde_json::from_slice::<serde_json::Value>(&out.stdout)
            .ok()
            .and_then(|said| {
                let note = &said["hookSpecificOutput"]["additionalContext"];
                note.as_str().map(str::to_string)
            })
            .unwrap_or_default();
        Answer {
            code: out.status.code(),
            context,
            said: String::from_utf8_lossy(&out.stderr).into_owned(),
        }
    }

    fn bash(&self, command: &str) -> Answer {
        self.asked("Bash", command)
    }

    fn refuses(&self, command: &str) -> String {
        let answer = self.bash(command);
        assert_eq!(answer.code, Some(2), "refused: {command}\n{}", answer.said);
        answer.said
    }

    fn passes(&self, command: &str) -> String {
        let answer = self.bash(command);
        assert_eq!(answer.code, Some(0), "allowed: {command}\n{}", answer.said);
        answer.context
    }
}

impl Drop for Lab {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn telnet_netcat_and_adb_are_refused_where_the_door_does_the_same() {
    let lab = Lab::new("other-ways");
    for command in [
        "telnet 172.16.43.1",
        "telnet -l root 172.16.43.1 23",
        "echo reboot | nc 172.16.43.1 23",
        "ncat -w 3 172.16.43.1 22",
        "socat - TCP:172.16.43.1:23",
        &format!("adb -s {SERIAL} shell reboot"),
        "adb shell getprop ro.product.device",
        "adb -d wait-for-device shell",
        &format!("adb -s {SERIAL} push f /data/local/tmp/"),
        "adb exec-out cat /proc/version",
        &format!("adb -s {SERIAL} reboot"),
        "timeout 5 adb shell ls",
    ] {
        let said = lab.refuses(command);
        assert!(said.contains("devlab phone "), "{command}: {said}");
    }
}

#[test]
fn what_the_door_has_no_verb_for_passes() {
    let lab = Lab::new("passes");
    for command in [
        "adb devices -l",
        &format!("adb -s {SERIAL} pull /sdcard/x y"),
        &format!("adb -s {SERIAL} logcat -d"),
        "adb -s emulator-5554 shell ls",
        "ANDROID_SERIAL=emulator-5554 adb shell ls",
        "adb -e shell ls",
        "nc -z 172.16.43.1 23",
        "nc -zv -w 2 172.16.43.1 22",
        "nc -l 5000",
        "nc 172.16.43.1 5555 < f",
        "telnet example.org",
        "socat - TCP:example.org:23",
        "fastboot devices",
    ] {
        lab.passes(command);
    }
}

#[test]
fn a_monitors_command_is_judged_too() {
    let lab = Lab::new("monitor");
    let answer = lab.asked("Monitor", "ssh root@172.16.43.1 dmesg -w");
    assert_eq!(answer.code, Some(2), "{}", answer.said);
}

#[test]
fn what_only_starts_another_program_is_seen_through() {
    let lab = Lab::new("starters");
    for command in [
        "systemd-run --user --collect --unit u -p RuntimeMaxSec=9 -- ssh root@172.16.43.1 reboot",
        "systemd-run --user --scope --slice=app.slice --unit n -- taskset -c 0-11 ssh root@172.16.43.1 reboot",
        "systemd-run --user --setenv PATH=\"$PATH\" -E A=b ssh root@172.16.43.1 reboot",
        "setsid -f ssh root@172.16.43.1 reboot",
        "taskset 0x3 fastboot reboot",
        "bash -xc 'ssh root@172.16.43.1 reboot'",
        "sh -e -c 'fastboot reboot'",
        // ssh's own `-p` is not taskset's
        "taskset 0x1 ssh -p 22 root@172.16.43.1",
        // options whose value stands before `-c`
        "bash --rcfile f -c 'fastboot reboot'",
        "fish -C x -c 'fastboot reboot'",
    ] {
        lab.refuses(command);
    }
    for command in [
        "systemd-run --user --unit u -- sleep 1",
        "taskset -p 1234",
        "setsid sleep 1",
    ] {
        lab.passes(command);
    }
}

#[test]
fn a_script_the_line_runs_is_read() {
    let lab = Lab::new("scripts");
    lab.write("work/lab/x.sh", "#!/bin/sh\nssh root@172.16.43.1 reboot\n");
    lab.write("work/lab/flash.sh", "set -e\nfastboot flash boot \"$1\"\n");
    lab.write("work/lab/outer.sh", "D=$1\nsh \"$D/x.sh\"\n");
    lab.write("work/lab/beside.sh", ". \"$(dirname \"$0\")/x.sh\"\n");
    // the folder in a variable nothing here says
    lab.write("work/lab/via.sh", "\"$SD/x.sh\" 1\n");
    // x.sh first met too deep to be read, then run by the line itself
    lab.write("work/a.sh", "sh b.sh\n");
    lab.write("work/b.sh", "sh c.sh\n");
    lab.write("work/c.sh", "sh lab/x.sh\n");
    for command in [
        "sh lab/via.sh",
        "\"$HOME/work/lab/x.sh\"",
        "sh a.sh; sh lab/x.sh",
        "sh lab/x.sh",
        "bash -e lab/x.sh a b",
        "./lab/x.sh",
        "cd lab && ./x.sh",
        ". lab/x.sh",
        "source lab/x.sh",
        "sh < lab/x.sh",
        "sh -s -- a < lab/x.sh",
        "timeout 60 sh lab/x.sh > out 2>&1 &",
        "D=$PWD/lab; sh \"$D/x.sh\"",
        "sh ~/work/lab/x.sh",
        "sh ${HOME}/work/lab/x.sh",
        "bash -c 'sh lab/x.sh'",
        "sh lab/outer.sh \"$PWD/lab\"",
        "sh lab/beside.sh",
        "sh lab/flash.sh boot.img",
    ] {
        let said = lab.refuses(command);
        assert!(
            said.contains(".sh, which this line runs"),
            "{command}: {said}"
        );
    }
}

#[test]
fn a_script_that_goes_no_way_round_passes() {
    let lab = Lab::new("harmless");
    lab.write(
        "work/door.sh",
        "#!/bin/sh\necho 'ssh root@172.16.43.1 is not typed'\nssh git@github.com true\n\
         devlab phone sh <<'EOF'\nuname\nEOF\n",
    );
    lab.write("work/loop.sh", ". ./loop.sh\nsh loop.sh\n");
    // `-n` only reads a script, it runs nothing of it
    lab.write("work/ssh.sh", "ssh root@172.16.43.1 reboot\n");
    lab.write("work/bytes.sh", "\u{1}\u{2}\u{0}ssh\n");
    for command in [
        "sh door.sh",
        "sh loop.sh",
        "sh bytes.sh",
        "sh not-there.sh",
        "sh /dev/null",
        "bash -n ssh.sh",
        "cat door.sh",
        "shellcheck door.sh",
    ] {
        lab.passes(command);
    }
}

/// surya's rehearsals boot a virtual machine at the phone's address in a network of their own. The line that
/// enters it is research/surya-bare-root-packed/2026-12-23/run.sh:9 of surya-lab.
#[test]
fn a_rehearsal_in_a_network_of_its_own_reaches_no_phone() {
    let lab = Lab::new("rehearsal");
    let enter = "if [ \"${IN_NS:-}\" != 1 ]; then IN_NS=1 exec timeout -k 10s 25m unshare -Urnm --kill-child \
                 -- \"$0\" \"$@\"; fi\n";
    let ssh = "ssh root@172.16.43.1 true\n";
    lab.write("work/run.sh", &format!("#!/usr/bin/env bash\n{enter}{ssh}"));
    lab.passes("./run.sh");
    // what stands before it runs on this machine, and so does what only takes a mount namespace
    lab.write("work/before.sh", &format!("fastboot reboot\n{enter}"));
    lab.refuses("sh before.sh");
    let mounts_alone = enter.replace("-Urnm", "-Urm");
    lab.write("work/mounts.sh", &format!("{mounts_alone}{ssh}"));
    lab.refuses("sh mounts.sh");
}

#[test]
fn what_cannot_be_read_is_said_and_not_refused() {
    let lab = Lab::new("unread");
    lab.write(
        "work/var.sh",
        "H=172.16.43.1\nSSH=\"ssh -o BatchMode=yes root@$H\"\ntimeout 20 $SSH uname\n",
    );
    lab.write("work/broken.sh", "echo 'a\n# 172.16.43.1\n");
    let note = lab.passes("sh var.sh");
    assert!(note.contains("the program is a variable"), "{note}");
    assert!(note.contains("var.sh: $SSH"), "{note}");
    let note = lab.passes("sh broken.sh");
    assert!(note.contains("broken.sh"), "{note}");
    // a line in a script that the grammar does not take is said too, and what stands after it is still judged
    lab.write("work/inner.sh", "bash -c \"echo 'a\"\n");
    let note = lab.passes("sh inner.sh");
    assert!(note.contains("inner.sh"), "{note}");
    lab.write("work/then.sh", "bash -c \"echo 'a\"\nfastboot reboot\n");
    lab.refuses("sh then.sh");
    // a value that doubles with every line is let go of, not grown until the hook dies without a verdict
    lab.write(
        "work/double.sh",
        &format!("A=xxxxxxxx\n{}$A\n", "A=$A$A\n".repeat(45)),
    );
    lab.passes("sh double.sh");
}

/// Run 82 (2026-12-28 08:05): the keeper's captured launch line, and the lines of its row.sh and run.sh that lead
/// to the phone. ssh is `$SSH` there: it is said, not refused - ssh's own refusal is what holds it.
#[test]
fn run_82s_launch_passes_with_the_variable_named() {
    let lab = Lab::new("run-82");
    let dir = "lab-material/walleye/proven-10-go-15-row-run-82-2026-12-28";
    lab.write(
        &format!("{dir}/row.sh"),
        include_str!("fixtures/guard/run-82-row.sh"),
    );
    lab.write(
        &format!("{dir}/run.sh"),
        include_str!("fixtures/guard/run-82-run.sh"),
    );
    let note = lab.passes(include_str!("fixtures/guard/run-82-launch.sh"));
    assert!(note.contains("run.sh: $SSH"), "{note}");
    // the same lines with the program written out are refused, three scripts deep
    let literal = include_str!("fixtures/guard/run-82-run.sh")
        .replace("$SSH 'sync", "ssh -i \"$KEY\" root@172.16.43.1 'sync");
    lab.write(&format!("{dir}/run.sh"), &literal);
    let said = lab.refuses(include_str!("fixtures/guard/run-82-launch.sh"));
    assert!(said.contains("run.sh, which this line runs"), "{said}");
}
