//! ssh itself refuses an agent's login to a lab phone (`devlab guard ssh-config`), however the word `ssh` came to
//! be run. Real ssh, and a documentation address (192.0.2.0/24) standing for the phone: nothing here can reach one.

use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

const PHONE: &str = "192.0.2.43";
/// The options of run 82's ssh to the phone (walleye's run.sh, 2026-12-28), its key aside.
const RUN_82: &str =
    "-o BatchMode=yes -o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null \
                      -o ConnectTimeout=8 -o LogLevel=ERROR";

/// A lab user's home with one phone devlab has met, the program where `follow` installs it, and the printed
/// stanza as ssh's config.
struct Lab(PathBuf);

impl Lab {
    fn new(name: &str, stanza_flags: &[&str]) -> Lab {
        let home = std::env::temp_dir().join(format!("guard-ssh-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        let state = home.join(".local/state/devlab/google-walleye");
        std::fs::create_dir_all(&state).unwrap();
        std::fs::write(state.join("addresses"), format!("{PHONE}\n")).unwrap();
        std::fs::create_dir_all(home.join(".local/bin")).unwrap();
        std::os::unix::fs::symlink(env!("CARGO_BIN_EXE_devlab"), home.join(".local/bin/devlab"))
            .unwrap();
        let lab = Lab(home);
        let mut print = lab.devlab(&["guard", "ssh-config"]);
        let out = print.args(stanza_flags).output().unwrap();
        assert!(out.status.success(), "{out:?}");
        std::fs::write(lab.config(), out.stdout).unwrap();
        lab
    }

    fn config(&self) -> PathBuf {
        self.0.join("ssh_config")
    }

    fn command(&self, program: &str) -> Command {
        let mut c = Command::new(program);
        c.env_clear()
            .env("PATH", std::env::var_os("PATH").unwrap_or_default())
            .env("HOME", &self.0)
            .env("SHELL", "/bin/sh")
            .stdin(Stdio::null());
        c
    }

    fn devlab(&self, args: &[&str]) -> Command {
        let mut c = self.command(env!("CARGO_BIN_EXE_devlab"));
        c.args(args);
        c
    }

    /// `sh -c LINE`, with `$CFG` the stanza's file, in a unit as runs 80 and 82 were started: no terminal, and
    /// nothing of the agent's environment but what the launch line sets.
    fn without_a_terminal(&self, line: &str) -> Command {
        let mut c = self.command("setsid");
        c.args(["-w", "sh", "-c", line]).env("CFG", self.config());
        c
    }

    /// `sh -c LINE` under a pseudo-terminal of its own, as a person's shell has one.
    fn at_a_terminal(&self, line: &str) -> Command {
        let mut c = self.command("script");
        c.args(["-qec", line, "/dev/null"])
            .env("CFG", self.config());
        c
    }

    fn tries(&self) -> String {
        std::fs::read_to_string(self.0.join(".local/state/devlab/ssh-tries")).unwrap_or_default()
    }
}

impl Drop for Lab {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn text(out: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    )
}

/// What ssh would do for the phone, asked of ssh (`-G` connects to nothing).
fn asks(options: &str) -> String {
    format!("ssh -F \"$CFG\" {options} -G root@{PHONE}")
}

fn held(out: &Output) -> bool {
    assert!(out.status.success(), "{}", text(out));
    text(out).contains("guard ssh-refuses")
}

/// Runs 80 and 82 came to their ssh as `$SSH`, in a script a script ran: ssh asks, whatever named it.
#[test]
fn an_agents_ssh_behind_a_variable_in_a_script_is_refused_and_written_down() {
    let lab = Lab::new("agent", &[]);
    let script = lab.0.join("run.sh");
    std::fs::write(
        &script,
        format!("H={PHONE}\nSSH=\"ssh -F $CFG {RUN_82} root@$H\"\n$SSH true\n"),
    )
    .unwrap();
    let out = lab
        .without_a_terminal(&format!("sh {}", script.display()))
        .env("CLAUDECODE", "1")
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(255), "{}", text(&out));
    assert!(text(&out).contains("is refused"), "{}", text(&out));
    assert!(text(&out).contains("devlab phone sh"), "{}", text(&out));
    let tries = lab.tries();
    assert!(tries.ends_with(" google-walleye sh\n"), "{tries:?}");
    assert!(!tries.contains(PHONE), "no address is written: {tries:?}");
}

/// The author reaches his phone from his own terminal: that is not held, in either variant.
#[test]
fn a_persons_terminal_is_untouched() {
    for flags in [&[][..], &["--also-without-a-terminal"][..]] {
        let lab = Lab::new("person", flags);
        let out = lab.at_a_terminal(&asks(RUN_82)).output().unwrap();
        assert!(!held(&out), "{flags:?}: {}", text(&out));
        let agent = lab
            .at_a_terminal(&asks(RUN_82))
            .env("CLAUDECODE", "1")
            .output()
            .unwrap();
        assert!(held(&agent), "{flags:?}: {}", text(&agent));
        assert_eq!(lab.tries(), "");
    }
}

/// The names a captured launch line gives its unit: `--setenv=NAME=...` and `--setenv NAME=...`.
fn set_in_the_unit(launch: &str) -> Vec<&str> {
    let words: Vec<&str> = launch.split_whitespace().collect();
    words
        .iter()
        .enumerate()
        .filter_map(|(i, w)| match w.strip_prefix("--setenv=") {
            Some(set) => Some(set),
            None => (*w == "--setenv").then(|| words[i + 1]),
        })
        .filter_map(|set| set.split_once('=').map(|(name, _)| name))
        .collect()
}

/// The walleye keeper's own tool calls that started runs 80 and 82 (2026-12-28, 06:10 and 08:05).
#[test]
fn a_unit_started_as_runs_80_and_82_were_is_held_by_the_wider_stanza_alone() {
    for launch in [
        include_str!("fixtures/guard/run-80-launch.sh"),
        include_str!("fixtures/guard/run-82-launch.sh"),
    ] {
        assert_eq!(set_in_the_unit(launch), ["PATH", "HOME"], "{launch}");
        let narrow = Lab::new("unit-narrow", &[]);
        let out = narrow.without_a_terminal(&asks(RUN_82)).output().unwrap();
        assert!(!held(&out), "the hole the README names: {}", text(&out));
        let wide = Lab::new("unit-wide", &["--also-without-a-terminal"]);
        let ssh = format!("ssh -F \"$CFG\" {RUN_82} root@{PHONE} true");
        let out = wide.without_a_terminal(&ssh).output().unwrap();
        assert_eq!(out.status.code(), Some(255), "{}", text(&out));
        assert!(text(&out).contains("or with no terminal"), "{}", text(&out));
        assert!(
            wide.tries().contains(" google-walleye "),
            "{}",
            wide.tries()
        );
    }
}

/// What the stanza leaves open, pinned: a login that reads another config, or none.
#[test]
fn a_login_that_says_it_reads_no_config_passes() {
    let lab = Lab::new("open", &[]);
    let out = lab
        .without_a_terminal(&asks("-o ProxyCommand=none"))
        .env("CLAUDECODE", "1")
        .output()
        .unwrap();
    assert!(!held(&out), "{}", text(&out));
}

#[test]
fn a_host_that_is_no_lab_phone_is_not_held() {
    let lab = Lab::new("other", &["--also-without-a-terminal"]);
    let out = lab
        .without_a_terminal("ssh -F \"$CFG\" -G git@github.com")
        .env("CLAUDECODE", "1")
        .output()
        .unwrap();
    assert!(!held(&out), "{}", text(&out));
}

#[test]
fn check_says_what_ssh_reads() {
    let check = |lab: &Lab, config: &Path| {
        let mut c = lab.devlab(&["guard", "ssh-config", "--check", "--ssh-config"]);
        let out = c.arg(config).output().unwrap();
        (out.status.code(), text(&out))
    };
    let narrow = Lab::new("check", &[]);
    let (code, said) = check(&narrow, &narrow.config());
    assert_eq!(code, Some(0), "{said}");
    assert!(
        said.contains("in effect, the stanza for agents' sessions\n"),
        "{said}"
    );
    let wide = Lab::new("check-wide", &["--also-without-a-terminal"]);
    let (code, said) = check(&wide, &wide.config());
    assert_eq!(code, Some(0), "{said}");
    assert!(said.contains("logins with no terminal"), "{said}");

    let none = narrow.0.join("empty");
    std::fs::write(&none, "").unwrap();
    let (code, said) = check(&narrow, &none);
    assert_eq!(code, Some(1), "{said}");
    assert!(said.contains("not in effect"), "{said}");
    // one that another block stands before is not the stanza ssh takes
    let shadowed = narrow.0.join("shadowed");
    let stanza = std::fs::read_to_string(narrow.config()).unwrap();
    std::fs::write(
        &shadowed,
        format!("Host *\n    ProxyCommand nc %h %p\n{stanza}"),
    )
    .unwrap();
    let (code, said) = check(&narrow, &shadowed);
    assert_eq!(code, Some(1), "{said}");
    assert!(
        said.contains("another ProxyCommand first: nc %h %p"),
        "{said}"
    );
}
