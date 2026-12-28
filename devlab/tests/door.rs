//! `phone sh` and `phone root` as a command typed by hand: the phone's lines as they come, the command's own
//! status, and a number of its own for each ending that is the door's. The phone here is a stand-in: `ssh`,
//! `sshpass`, `sudo` and `adb` are small scripts that run what they are given in a real `sh`, and a telnet
//! phone is a real `sh` behind a TCP port.

mod common;

use common::{adb_device, key_device, serve_a_shell, telnet_device, Door, Scratch};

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
