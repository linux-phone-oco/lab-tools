//! `run now` starts outside the agents' CPU pin (backlog phone-runs-start-outside-the-agents-slice). The run here is
//! held by `taskset` to one CPU, as lab-machine #361 holds what the agents start (systemd/agents.slice, and
//! setup/agents-slice.sh's taskset on the app running), and says from inside where it is: the stand-in fastboot, the
//! first device tool the run calls, reads its own /proc. Where there is a user systemd the run has left for
//! app.slice with every CPU; where there is none (a CI container) it says so in a line and runs where it is.

use sha2::{Digest, Sha256};
use std::fs;
use std::os::unix::process::{CommandExt, ExitStatusExt};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

const LEAVING: &str = "stepping out to a scope of its own in app.slice";
const STAYING: &str = "cannot step outside";

/// A plan with one boot and its way back, a real image to sum, and a fastboot that says where it was called from.
fn lab(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "image-install-{}-outside-{name}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(dir.join("bin")).unwrap();
    fs::write(dir.join("boot.img"), "an image").unwrap();
    let sum: String = Sha256::digest("an image")
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    fs::write(
        dir.join("install.toml"),
        format!(
            "[install]\ndevice = \"google-walleye\"\nserial_env = \"WALLEYE_SERIAL\"\n\n\
             [[install.image]]\nname = \"boot\"\nfile = \"boot.img\"\nsha256 = \"{sum}\"\n\n\
             [[install.step]]\ndo = \"boot-from-ram\"\nwrite = \"boot\"\nvia = \"fastboot\"\n\n\
             [install.way_back]\nvia = \"fastboot\"\ndo = \"reboot\"\nwait = 240\n"
        ),
    )
    .unwrap();
    let fastboot = dir.join("bin/fastboot");
    fs::write(
        &fastboot,
        "#!/bin/sh\n{ cat /proc/self/cgroup; grep Cpus_allowed_list /proc/self/status; } > inside\n\
         if [ -e hold ]; then touch holding; sleep 30; fi\necho 'no phone here' >&2\nexit 1\n",
    )
    .unwrap();
    assert!(Command::new("chmod")
        .arg("+x")
        .arg(&fastboot)
        .status()
        .unwrap()
        .success());
    dir
}

const RUN: &[&str] = &["run", "now", "--plan", "install.toml"];

/// `PROGRAM ARGS` in the lab's folder, the stand-in first on PATH.
fn in_lab(dir: &Path, program: &str, args: &[&str]) -> Command {
    let mut c = Command::new(program);
    let path = format!(
        "{}:{}",
        dir.join("bin").display(),
        std::env::var("PATH").unwrap()
    );
    c.args(args)
        .env("PATH", path)
        .env("WALLEYE_SERIAL", "no-such-phone")
        .current_dir(dir)
        .stdin(Stdio::null());
    c
}

/// `image-install ARGS` held to one CPU.
fn held(dir: &Path, args: &[&str]) -> Command {
    let cpu = one_cpu();
    let mut c = in_lab(
        dir,
        "taskset",
        &["-c", &cpu, env!("CARGO_BIN_EXE_image-install")],
    );
    c.args(args);
    c
}

fn read(dir: &Path, file: &str) -> String {
    fs::read_to_string(dir.join(file)).unwrap_or_default()
}

/// The first CPU this test may use: every host has one, held or not.
fn one_cpu() -> String {
    let status = fs::read_to_string("/proc/self/status").unwrap();
    let list = status
        .lines()
        .find_map(|l| l.strip_prefix("Cpus_allowed_list:"))
        .unwrap();
    list.trim().split([',', '-']).next().unwrap().to_string()
}

/// Every CPU of the machine, as the kernel says them.
fn all_cpus() -> String {
    fs::read_to_string("/sys/devices/system/cpu/online")
        .unwrap()
        .trim()
        .to_string()
}

fn there_is_a_user_systemd() -> bool {
    Command::new("systemd-run")
        .args(["--user", "--scope", "--slice=app.slice", "--quiet", "true"])
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

/// What the stand-in wrote from inside the run: it left, or (no user systemd) it stayed on its one CPU.
fn assert_where(text: &str, left: bool) {
    if left {
        assert!(
            text.contains("/app.slice/") && !text.contains("agents.slice"),
            "not in app.slice:\n{text}"
        );
        assert!(
            text.contains(&format!("Cpus_allowed_list:\t{}\n", all_cpus())),
            "not on all CPUs ({}):\n{text}",
            all_cpus()
        );
    } else {
        let own = fs::read_to_string("/proc/self/cgroup").unwrap();
        assert!(text.starts_with(&own), "moved:\n{text}\nfrom:\n{own}");
        assert!(
            text.contains(&format!("Cpus_allowed_list:\t{}\n", one_cpu())),
            "no longer held:\n{text}"
        );
    }
}

#[test]
fn a_held_run_goes_on_in_app_slice_with_all_cpus_and_ends_as_it_would() {
    let dir = lab("left");
    let left = there_is_a_user_systemd();
    let out = held(&dir, RUN).output().unwrap();
    let said = String::from_utf8_lossy(&out.stderr);
    // the stand-in refuses the boot: the run's own refusal and status come through
    assert_eq!(out.status.code(), Some(2), "{said}");
    assert!(said.contains("no phone here"), "{said}");
    assert_eq!(
        said.matches(if left { LEAVING } else { STAYING }).count(),
        1,
        "which happened is not said once: {said}"
    );
    assert_where(&read(&dir, "inside"), left);
}

#[test]
fn a_run_started_in_a_scope_of_agents_slice_leaves_it() {
    if !there_is_a_user_systemd() {
        println!("no user systemd here: no agents.slice to start in");
        return;
    }
    let dir = lab("agents-slice");
    // the slice's cpuset holds it, and it is already in a scope that has its process's name
    let scope = ["--user", "--scope", "--slice=agents.slice", "--quiet"];
    let out = in_lab(&dir, "systemd-run", &scope)
        .arg(env!("CARGO_BIN_EXE_image-install"))
        .args(RUN)
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(2), "{said}");
    assert_eq!(said.matches(LEAVING).count(), 1, "{said}");
    assert_where(&read(&dir, "inside"), true);
}

#[test]
fn a_signal_sent_to_the_process_started_ends_the_run_that_left() {
    let dir = lab("signal");
    fs::write(dir.join("hold"), "").unwrap();
    let said = fs::File::create(dir.join("said")).unwrap();
    let mut run = held(&dir, RUN)
        .stdout(said.try_clone().unwrap())
        .stderr(said)
        .process_group(0)
        .spawn()
        .unwrap();
    for _ in 0..600 {
        if dir.join("holding").exists() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    assert!(dir.join("holding").exists(), "{}", read(&dir, "said"));
    let kill = |to: String| {
        Command::new("kill")
            .args(["-TERM", "--", &to])
            .status()
            .unwrap()
    };
    // the one process started, not its group: the run is that very process
    assert!(kill(run.id().to_string()).success());
    let status = run.wait().unwrap();
    // the stand-in still sleeping in the run's group
    kill(format!("-{}", run.id()));
    assert_eq!(status.signal(), Some(15), "{}", read(&dir, "said"));
}

#[test]
fn without_a_user_systemd_a_held_run_says_so_and_goes_on_where_it_is() {
    let dir = lab("no-systemd");
    let out = held(&dir, RUN)
        // what systemd-run finds the user's manager by
        .env_remove("XDG_RUNTIME_DIR")
        .env_remove("DBUS_SESSION_BUS_ADDRESS")
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(2), "{said}");
    assert_eq!(said.matches(STAYING).count(), 1, "{said}");
    assert!(!said.contains(LEAVING), "{said}");
    assert_where(&read(&dir, "inside"), false);
}

#[test]
fn a_dry_run_and_the_commands_that_reach_no_phone_say_nothing_of_it() {
    let dir = lab("dry");
    let dry_run = [RUN, &["--dry-run"]].concat();
    let check = ["check", "--plan", "install.toml"];
    for args in [&dry_run[..], &check, &["--help"]] {
        let out = held(&dir, args).output().unwrap();
        let said = format!(
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        assert!(out.status.success(), "{args:?}: {said}");
        assert!(
            !said.contains(LEAVING) && !said.contains(STAYING),
            "{args:?}: {said}"
        );
        assert!(!dir.join("inside").exists(), "{args:?} reached fastboot");
    }
}
