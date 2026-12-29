//! The host's system files are one local package (decision 2026-12-12): `prepare now` builds it and says the one
//! root step a person runs, `plan` and `check` say how the host stands to it, `revoke` says how it goes. Nothing
//! here runs as root: the root prefix and pacman are stubs, and every phone, serial and address is made up
//! (192.0.2.0/24 is for documentation, RFC 5737).

mod common;
mod package_file;
use common::which;
use package_file::packaged;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const RULES: &str = "/usr/lib/udev/rules.d/70-lpoco-example-phone.rules";
const PROFILE: &str = "/usr/lib/NetworkManager/system-connections/phone0.nmconnection";
const OLD_RULES: &str = "/etc/udev/rules.d/70-lpoco-example-phone.rules";
const OLD_UNIT: &str = "/etc/systemd/system/lpoco-share@.service";
const OLD_HELPER: &str = "/usr/local/libexec/lpoco-share";
const OLD_POLKIT: &str = "/etc/polkit-1/rules.d/50-lpoco.rules";
const OLD_PROFILE: &str = "/etc/NetworkManager/system-connections/phone0.nmconnection";

struct Lab {
    dir: PathBuf,
}

fn exe(path: &Path, body: &str) {
    fs::write(path, format!("#!/bin/sh\n{body}\n")).unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
}

/// One made-up phone with a USB network at `address`, on a host that runs NetworkManager; the stubs are a root
/// prefix, a systemctl that starts and stops the share as the unit does, `ip` with the host's side of the phone's
/// network, and a pacman that answers from the files `installed` and `altered`.
fn lab_at(name: &str, address: &str, port: u16, modules: &str) -> Lab {
    let dir = std::env::temp_dir().join(format!("lpoco-pkg-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    let dev = dir.join("devs/example-phone");
    fs::create_dir_all(&dev).unwrap();
    // the host's side of the link lies in the phone's own /24; a loopback phone (one that can answer in a test)
    // declares no link, since the manifest refuses a loopback one
    let (network, _) = address.rsplit_once('.').unwrap();
    let link = if address.starts_with("127.") {
        String::new()
    } else {
        format!("net_name = \"phone0\"\nnet_address = \"{network}.2/24\"\nnet_label = \"Phone: Example (example)\"\n")
    };
    fs::write(
        dev.join("device.toml"),
        format!(
            "[device]\ncodename = \"example-phone\"\n[connection]\nuser = \"u\"\naddresses = [\"{address}\"]\nshell_port = {port}\n[host]\nmodules = [{modules}]\n[[host.gadget]]\nserial = \"example-serial\"\naccess = [\"tty\"]\n{link}"
        ),
    )
    .unwrap();
    fs::write(
        dir.join("lab.toml"),
        format!("devices = \"{}/devs/*/device.toml\"\n", dir.display()),
    )
    .unwrap();
    fs::create_dir_all(dir.join("home")).unwrap();
    fs::create_dir_all(dir.join("fs/run/NetworkManager")).unwrap();
    let bin = dir.join("stubs");
    fs::create_dir_all(&bin).unwrap();
    let calls = dir.join("calls");
    let calls = calls.display();
    let d = dir.display();
    exe(&bin.join("root"), &format!("echo \"root $@\" >> {calls}"));
    exe(
        &bin.join("pacman"),
        &format!(
            "case \"$1\" in\n-Q) if [ -f {d}/installed ]; then read v < {d}/installed; echo \"lpoco-lab-host $v\"; else echo \"error: package 'lpoco-lab-host' was not found\" >&2; exit 1; fi ;;\n-Qkk) if [ -f {d}/altered ]; then while IFS= read -r l; do echo \"$l\" >&2; done < {d}/altered; exit 1; fi ;;\n*) echo \"pacman $@\" >> {calls} ;;\nesac"
        ),
    );
    exe(
        &bin.join("ip"),
        &format!(
            "case \"$*\" in\n\"-o -4 addr\") echo \"7: phone0    inet {network}.2/24 scope global phone0\" ;;\n\"route show default\") echo \"default via 198.51.100.1 dev eth0\" ;;\nesac"
        ),
    );
    let run = dir.join("fs/run/lpoco-share/active");
    fs::create_dir_all(&run).unwrap();
    exe(
        &bin.join("systemctl"),
        &format!(
            "echo \"systemctl $@\" >> {calls}\ncase \"$1\" in\nstart) : > {r}/phone0--eth0 ;;\nis-active) test -e {r}/phone0--eth0 ;;\nstop) {rm} -f {r}/phone0--eth0 ;;\nesac",
            r = run.display(),
            rm = which("rm").display()
        ),
    );
    Lab { dir }
}

/// The phone is silent: its address is a documentation one.
fn lab(name: &str) -> Lab {
    lab_at(name, "192.0.2.1", 23, "")
}

fn host(l: &Lab, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_lpoco-host"))
        .args(args)
        .env_clear()
        .env("HOME", l.dir.join("home"))
        .env("PATH", l.dir.join("stubs"))
        .env("USER", "lab")
        .env("LPOCO_LAB", l.dir.join("lab.toml"))
        .env("LPOCO_ROOT", l.dir.join("stubs/root"))
        .env("LPOCO_FS_ROOT", l.dir.join("fs"))
        .output()
        .unwrap()
}

/// What `verb` printed; no verb prints a phone's serial.
fn said(l: &Lab, verb: &[&str]) -> (i32, String) {
    let o = host(l, verb);
    let out = String::from_utf8_lossy(&o.stdout).into_owned();
    let err = String::from_utf8_lossy(&o.stderr).into_owned();
    assert!(
        !out.contains("example-serial") && !err.contains("example-serial"),
        "{verb:?} printed the serial:\n{out}{err}"
    );
    (o.status.code().unwrap(), format!("{out}{err}"))
}

/// Every call that would change the host.
fn changes(l: &Lab) -> Vec<String> {
    fs::read_to_string(l.dir.join("calls"))
        .unwrap_or_default()
        .lines()
        .filter(|c| c.starts_with("root ") || c.starts_with("pacman "))
        .map(str::to_string)
        .collect()
}

fn root(l: &Lab) -> String {
    l.dir.join("stubs/root").display().to_string()
}

/// The declared version, as the plan says it.
fn declared(l: &Lab) -> String {
    let (_, s) = said(l, &["plan"]);
    s.lines()
        .find_map(|x| x.strip_prefix("package lpoco-lab-host "))
        .and_then(|x| x.split(' ').next())
        .unwrap_or_else(|| panic!("{s}"))
        .to_string()
}

fn install(l: &Lab, version: &str) {
    fs::write(l.dir.join("installed"), format!("{version}\n")).unwrap();
}

fn leave(l: &Lab, path: &str) {
    let p = l.dir.join(format!("fs{path}"));
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, "old\n").unwrap();
}

fn package_dir(l: &Lab) -> PathBuf {
    l.dir.join("home/.cache/lpoco-host/package")
}

fn package_files(l: &Lab) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = fs::read_dir(package_dir(l))
        .into_iter()
        .flatten()
        .map(|e| e.unwrap().path())
        .collect();
    v.sort();
    v
}

#[test]
fn prepare_builds_one_package_and_says_the_one_root_step_and_runs_none_of_it() {
    let l = lab("prepare");
    for old in [OLD_RULES, OLD_UNIT, OLD_HELPER] {
        leave(&l, old);
    }
    fs::create_dir_all(package_dir(&l)).unwrap();
    fs::write(
        package_dir(&l).join("lpoco-lab-host-0.0-1-any.pkg.tar.gz"),
        "",
    )
    .unwrap();
    let stage = l.dir.join("home/.cache/lpoco-host/stage");
    fs::create_dir_all(&stage).unwrap();

    let (code, s) = said(&l, &["prepare", "now"]);
    assert_eq!(code, 1, "a root step is open: {s}");
    assert_eq!(s.lines().last(), Some("open root steps: 1"), "{s}");
    let files = package_files(&l);
    assert_eq!(files.len(), 1, "the older package is gone: {files:?}");
    let file = &files[0];
    assert_eq!(
        file.file_name().unwrap().to_string_lossy(),
        format!("lpoco-lab-host-{}-any.pkg.tar.gz", declared(&l))
    );
    let mode = |p: &Path| fs::metadata(p).unwrap().permissions().mode() & 0o777;
    assert_eq!((mode(&package_dir(&l)), mode(file)), (0o700, 0o600));
    assert!(!stage.exists(), "the old stage folder held the serials too");

    let r = root(&l);
    let step = format!(
        "{r} pacman -U {} && {r} rm -f -- {OLD_UNIT} {OLD_HELPER} {OLD_RULES} && {r} udevadm control --reload && {r} systemctl daemon-reload",
        file.display()
    );
    let lines: Vec<&str> = s.lines().map(str::trim).collect();
    let found: Vec<&&str> = lines.iter().filter(|x| x.contains("pacman -U")).collect();
    assert_eq!(found.len(), 1, "one step: {s}");
    let mut got: Vec<&str> = found[0].split(' ').collect();
    let mut want: Vec<&str> = step.split(' ').collect();
    // the loose files stand in one rm, in whatever order
    got.sort();
    want.sort();
    assert_eq!(got, want, "{s}");

    assert!(changes(&l).is_empty(), "{:?}", changes(&l));
    for old in [OLD_RULES, OLD_UNIT, OLD_HELPER] {
        assert!(
            l.dir.join(format!("fs{old}")).exists(),
            "{old} is left to the person"
        );
    }
    let content = packaged(&l.dir.join("home"));
    assert_eq!(content[PROFILE].0, 0o600);
    assert!(content[PROFILE].1.contains("id=Phone: Example (example)\n"));
    assert!(
        content[RULES].1.contains("NAME=\"phone0\""),
        "{}",
        content[RULES].1
    );
    assert!(content.contains_key("/usr/share/polkit-1/rules.d/50-lpoco.rules"));
    assert!(content.contains_key("/usr/lib/systemd/system/lpoco-share@.service"));
    assert_eq!(content["/usr/lib/lpoco-lab-host/lpoco-share"].0, 0o755);
}

#[test]
fn plan_names_the_package_and_its_files_and_writes_nothing() {
    let l = lab("plan");
    let (code, s) = said(&l, &["plan"]);
    assert_eq!(code, 0, "{s}");
    let version = declared(&l);
    assert!(
        s.lines()
            .any(|x| x == format!("package lpoco-lab-host {version} (not installed)")),
        "{s}"
    );
    for (path, mode) in [(RULES, "0644"), (PROFILE, "0600")] {
        assert!(
            s.lines().any(|x| x.trim() == format!("{path} ({mode})")),
            "{path}: {s}"
        );
    }
    assert!(s.contains("pacman -U "), "{s}");
    assert!(!package_dir(&l).exists() && changes(&l).is_empty(), "{s}");
}

#[test]
fn a_host_installed_as_declared_is_asked_for_nothing_and_another_version_for_the_install() {
    let l = lab("installed");
    install(&l, &declared(&l));
    let (code, s) = said(&l, &["prepare", "now"]);
    assert_eq!(code, 0, "{s}");
    assert_eq!(s.lines().last(), Some("open root steps: 0"), "{s}");
    assert!(!s.contains("pacman -U"), "{s}");
    install(&l, "0.0000000000000000-1");
    let (code, s) = said(&l, &["prepare", "now"]);
    assert_eq!(code, 1, "{s}");
    assert!(s.contains(&format!("{} pacman -U ", root(&l))), "{s}");
}

#[test]
fn check_answers_installed_as_declared_and_changed() {
    let l = lab("check");
    let (code, s) = said(&l, &["check"]);
    let version = declared(&l);
    assert_eq!(code, 0, "not installed is an open step, no failure: {s}");
    let line = format!("package lpoco-lab-host: not installed, declared {version}");
    assert!(s.lines().any(|x| x == line), "{s}");
    assert!(s.contains("root: open, not done yet: "), "{s}");
    // the line names a file only `prepare now` writes: said while it is not there, and no longer once it is
    let unwritten = "is not written yet; `lpoco host prepare now` writes it";
    assert!(s.contains(unwritten), "{s}");
    said(&l, &["prepare", "now"]);
    let (_, s) = said(&l, &["check"]);
    assert!(!s.contains(unwritten), "{s}");

    install(&l, "0.0000000000000000-1");
    let (code, s) = said(&l, &["check"]);
    assert_eq!(code, 0, "{s}");
    let line =
        format!("package lpoco-lab-host: installed 0.0000000000000000-1, declared {version}");
    assert!(s.lines().any(|x| x == line), "{s}");

    install(&l, &version);
    let (code, s) = said(&l, &["check"]);
    assert_eq!(code, 0, "{s}");
    let line = format!("package lpoco-lab-host: ok, {version} installed as declared");
    assert!(s.lines().any(|x| x == line), "{s}");

    // a profile only root reads is not measured, the rest is judged; so is one an earlier version declared under
    // another name, which the installed package still holds
    let gone = "/usr/lib/NetworkManager/system-connections/gone.nmconnection";
    fs::write(
        l.dir.join("altered"),
        format!("warning: lpoco-lab-host: {PROFILE} (failed to calculate SHA256 checksum)\nwarning: lpoco-lab-host: {gone} (failed to calculate SHA256 checksum)\n"),
    )
    .unwrap();
    let (code, s) = said(&l, &["check"]);
    assert_eq!(code, 0, "{s}");
    for path in [PROFILE, gone] {
        assert!(
            s.contains(&format!(
                "package lpoco-lab-host: not measured, contents of {path}"
            )),
            "{s}"
        );
    }

    // pacman fails and names no file: nothing is said to be unchanged
    fs::write(l.dir.join("altered"), "").unwrap();
    let (code, s) = said(&l, &["check"]);
    assert_eq!(code, 0, "{s}");
    assert!(
        s.contains("package lpoco-lab-host: not measured, its files: ")
            && !s.contains("package lpoco-lab-host: ok"),
        "{s}"
    );

    fs::write(
        l.dir.join("altered"),
        format!("warning: lpoco-lab-host: {RULES} (SHA256 checksum mismatch)\n"),
    )
    .unwrap();
    let (code, s) = said(&l, &["check"]);
    assert_eq!(code, 1, "{s}");
    assert!(
        s.contains(&format!(
            "package lpoco-lab-host: FAIL, {RULES} (SHA256 checksum mismatch)"
        )),
        "{s}"
    );
    assert!(changes(&l).is_empty(), "{:?}", changes(&l));
}

#[test]
fn check_fails_while_a_packaged_file_and_its_loose_twin_both_stand() {
    let l = lab("twin");
    leave(&l, OLD_RULES);
    // a host that has only today's loose files is no worse than it was
    let (code, s) = said(&l, &["check"]);
    assert_eq!(code, 0, "{s}");
    install(&l, &declared(&l));
    let (code, s) = said(&l, &["check"]);
    assert_eq!(code, 1, "{s}");
    let want = format!("package lpoco-lab-host: FAIL, {OLD_RULES} ");
    assert!(
        s.lines()
            .any(|x| x.starts_with(&want)
                && x.contains(&format!("{} rm -f -- {OLD_RULES}", root(&l)))),
        "{s}"
    );
}

/// A folder closed to the lab user, as root's own are; given back on drop.
struct Closed(PathBuf);

impl Closed {
    fn new(l: &Lab, path: &str) -> Closed {
        let d = l.dir.join(format!("fs{path}"));
        fs::create_dir_all(&d).unwrap();
        fs::set_permissions(&d, fs::Permissions::from_mode(0o000)).unwrap();
        Closed(d)
    }
}

impl Drop for Closed {
    fn drop(&mut self) {
        let _ = fs::set_permissions(&self.0, fs::Permissions::from_mode(0o755));
    }
}

#[test]
fn a_loose_file_in_a_folder_root_closes_is_found_by_what_the_lab_user_can_ask() {
    let l = lab("closed");
    let _polkit = Closed::new(&l, "/etc/polkit-1/rules.d");
    let _profiles = Closed::new(&l, "/etc/NetworkManager/system-connections");
    // NetworkManager says it reads no such profile; nobody can say of the rule, so the first install takes it out
    // if it is there
    exe(&l.dir.join("stubs/nmcli"), "exit 0");
    let (_, s) = said(&l, &["plan"]);
    assert!(!s.contains(OLD_PROFILE), "{s}");
    assert!(
        s.lines()
            .any(|x| x.trim().starts_with("rm -f -- ") && x.contains(OLD_POLKIT)),
        "{s}"
    );
    // installed, and no earlier prepare wrote it here: it is not asked for again
    install(&l, &declared(&l));
    let (code, s) = said(&l, &["check"]);
    assert!(code == 0 && !s.contains(OLD_POLKIT), "{s}");
    fs::remove_file(l.dir.join("installed")).unwrap();
    // NetworkManager says which files its profiles are read from; the record says prepare once wrote the rule
    exe(&l.dir.join("stubs/nmcli"), &format!("echo {OLD_PROFILE}"));
    let state = l.dir.join("home/.local/state/lpoco-host");
    fs::create_dir_all(&state).unwrap();
    fs::write(state.join("installed"), format!("0000 {OLD_POLKIT}\n")).unwrap();
    let (_, s) = said(&l, &["plan"]);
    let rm = s
        .lines()
        .find(|x| x.trim().starts_with("rm -f -- "))
        .unwrap_or_else(|| panic!("{s}"));
    assert!(rm.contains(OLD_PROFILE) && rm.contains(OLD_POLKIT), "{s}");
    assert!(s.contains("nmcli connection reload"), "{s}");
    // installed and nothing seen: the rule nobody can see is not asked for again and again, and not called well
    exe(&l.dir.join("stubs/nmcli"), "exit 0");
    install(&l, &declared(&l));
    let (_, s) = said(&l, &["plan"]);
    assert!(!s.lines().any(|x| x.trim().starts_with("rm -f -- ")), "{s}");
    let (code, s) = said(&l, &["check"]);
    assert_eq!(code, 0, "{s}");
    let want = format!("package lpoco-lab-host: not measured, whether {OLD_POLKIT} is left");
    let rm = format!("{} rm -f -- {OLD_POLKIT}", root(&l));
    assert!(
        s.lines().any(|x| x.starts_with(&want) && x.contains(&rm)),
        "{s}"
    );
}

/// A phone the lab's pin does not meet is prepared for nothing: a package built without it would take its files off
/// the host when installed, and the step's `rm` the loose ones.
#[test]
fn while_a_phone_is_held_back_no_package_is_offered_and_nothing_loose_is_taken_out() {
    let l = lab("held");
    leave(&l, OLD_RULES);
    let later = l.dir.join("devs/later-phone");
    fs::create_dir_all(&later).unwrap();
    fs::write(
        later.join("device.toml"),
        "[device]\ncodename = \"later-phone\"\n[connection]\nuser = \"u\"\naddresses = [\"198.51.100.7\"]\n[tools]\nlpoco = \"99.0.0\"\n[host]\n[[host.gadget]]\nserial = \"example-later\"\naccess = [\"tty\"]\n",
    )
    .unwrap();
    let lab_toml = l.dir.join("lab.toml");
    let text = fs::read_to_string(&lab_toml).unwrap();
    fs::write(&lab_toml, format!("{text}[tools]\nlpoco = \"0.2.0\"\n")).unwrap();

    let held = "package lpoco-lab-host: not offered while later-phone is held back";
    for installed in [None, Some("0.0000000000000000-1")] {
        if let Some(version) = installed {
            install(&l, version);
        }
        for verb in [&["plan"][..], &["check"], &["prepare", "now"]] {
            let (_, s) = said(&l, verb);
            assert!(!s.contains("example-later"), "{s}");
            // the step takes nothing out; `check` still names a loose file that hides an installed one
            assert!(
                !s.contains("pacman -U")
                    && !s
                        .lines()
                        .any(|x| x.contains("rm -f -- /etc") && !x.contains(": FAIL, ")),
                "{verb:?}: {s}"
            );
            assert!(s.contains(held), "{verb:?}: {s}");
        }
    }
}

#[test]
fn a_phone_that_does_not_answer_is_not_measured_and_nothing_is_started_for_it() {
    let l = lab("silent");
    let (_, s) = said(&l, &["check"]);
    assert!(
        s.lines()
            .any(|x| x.starts_with("share: not measured, ") && x.contains("does not answer")),
        "{s}"
    );
    let calls = fs::read_to_string(l.dir.join("calls")).unwrap_or_default();
    assert!(!calls.contains("systemctl start lpoco-share@"), "{calls}");
}

#[test]
fn revoke_says_the_one_command_that_takes_all_back_and_runs_none() {
    let listening = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listening.local_addr().unwrap().port();
    let l = lab_at("revoke", "127.0.0.1", port, "");
    let (code, s) = said(&l, &["revoke"]);
    assert_eq!(code, 0, "{s}");
    assert!(
        s.contains("nothing of the lab's system files is on this host") && !s.contains("pacman"),
        "{s}"
    );
    // loose files alone, from before the package, and then beside it
    leave(&l, OLD_RULES);
    let loose = format!(
        "{r} rm -f -- {OLD_RULES} && {r} udevadm control --reload",
        r = root(&l)
    );
    let (_, s) = said(&l, &["revoke"]);
    assert!(s.lines().any(|x| x.trim() == loose), "{s}");
    install(&l, "0.0000000000000000-1");
    let (code, s) = said(&l, &["revoke"]);
    assert_eq!(code, 0, "{s}");
    let line = format!("{} pacman -R lpoco-lab-host && {loose}", root(&l));
    assert!(s.lines().any(|x| x.trim() == line), "{s}");
    fs::remove_file(l.dir.join(format!("fs{OLD_RULES}"))).unwrap();

    let (code, s) = said(&l, &["revoke", "now"]);
    assert_eq!(code, 0, "{s}");
    let line = format!("{} rm -f -- /etc/sudoers.d/lab-agent", root(&l));
    assert!(s.lines().any(|x| x.trim() == line), "{s}");
    assert!(changes(&l).is_empty(), "{:?}", changes(&l));
}

#[test]
fn a_host_without_pacman_is_told_and_nothing_is_written() {
    let l = lab("no-pacman");
    fs::remove_file(l.dir.join("stubs/pacman")).unwrap();
    let (code, s) = said(&l, &["prepare", "now"]);
    assert_eq!(code, 1, "{s}");
    assert!(s.contains("no pacman on PATH"), "{s}");
    assert!(!package_dir(&l).exists(), "{s}");
    let (_, s) = said(&l, &["check"]);
    assert!(
        s.contains("package lpoco-lab-host: not measured, no pacman on PATH"),
        "{s}"
    );
}

#[test]
fn a_module_not_loaded_on_an_installed_host_is_loaded_by_the_same_step() {
    let l = lab_at("modules", "192.0.2.1", 23, "\"cdc_acm\"");
    install(&l, &declared(&l));
    let (code, s) = said(&l, &["prepare", "now"]);
    assert_eq!(code, 1, "{s}");
    assert!(s.contains(&format!("{} modprobe cdc_acm", root(&l))), "{s}");
}
