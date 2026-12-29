//! The host's system files are two packages (decision 2026-12-12, split 2026-12-29): the public `lpoco-lab-host`,
//! which comes from the signed repository and holds nothing of any lab, and `lpoco-lab-host-values`, which `prepare
//! now` builds here from the declarations. `prepare now` says the one root step a person runs, `plan` and `check` say
//! how the host stands to both, `revoke` says how the values go. Nothing here runs as root: the root prefix and
//! pacman are stubs, and every phone, serial and address is made up (192.0.2.0/24 is for documentation, RFC 5737).

mod common;
mod package_file;
use common::which;
use package_file::{packaged, pkginfo};
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::time::{Duration, UNIX_EPOCH};

const PUBLIC: &str = "lpoco-lab-host";
const VALUES: &str = "lpoco-lab-host-values";
const RULES: &str = "/usr/lib/udev/rules.d/70-lpoco-example-phone.rules";
const PROFILE: &str = "/usr/lib/NetworkManager/system-connections/phone0.nmconnection";
const POLKIT: &str = "/usr/share/polkit-1/rules.d/50-lpoco.rules";
const HELPER: &str = "/usr/lib/lpoco-lab-host/lpoco-share";
const UNIT: &str = "/usr/lib/systemd/system/lpoco-share@.service";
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
/// network, and a pacman that answers for each package from the files `installed-NAME` and `altered-NAME`.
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
            "case \"$1\" in\n-Q) if [ -f {d}/installed-$2 ]; then read v < {d}/installed-$2; echo \"$2 $v\"; else echo \"error: package '$2' was not found\" >&2; exit 1; fi ;;\n-Qkk) if [ -f {d}/altered-$2 ]; then while IFS= read -r l; do echo \"$l\" >&2; done < {d}/altered-$2; exit 1; fi ;;\n*) echo \"pacman $@\" >> {calls} ;;\nesac"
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

/// The declared version of the values package, as the plan says it.
fn declared(l: &Lab) -> String {
    let (_, s) = said(l, &["plan"]);
    s.lines()
        .find_map(|x| x.strip_prefix("package lpoco-lab-host-values "))
        .and_then(|x| x.split(' ').next())
        .unwrap_or_else(|| panic!("{s}"))
        .to_string()
}

fn install(l: &Lab, name: &str, version: &str) {
    fs::write(
        l.dir.join(format!("installed-{name}")),
        format!("{version}\n"),
    )
    .unwrap();
}

/// Both packages installed, the values one as declared.
fn install_both(l: &Lab) {
    install(l, PUBLIC, "1-1");
    install(l, VALUES, &declared(l));
}

fn uninstall(l: &Lab, name: &str) {
    fs::remove_file(l.dir.join(format!("installed-{name}"))).unwrap();
}

/// What `pacman -Qkk NAME` warns of.
fn altered(l: &Lab, name: &str, warnings: &str) {
    fs::write(l.dir.join(format!("altered-{name}")), warnings).unwrap();
}

fn leave(l: &Lab, path: &str) {
    let p = l.dir.join(format!("fs{path}"));
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, "old\n").unwrap();
}

/// The declaring files say they were last changed at `at` (Unix seconds).
fn changed_at(l: &Lab, at: u64) {
    for f in ["lab.toml", "devs/example-phone/device.toml"] {
        let f = fs::File::options().write(true).open(l.dir.join(f)).unwrap();
        f.set_modified(UNIX_EPOCH + Duration::from_secs(at))
            .unwrap();
    }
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

/// The words of the one line that installs, sorted: the loose files stand in one `rm`, in whatever order.
fn words(line: &str) -> Vec<&str> {
    let mut words: Vec<&str> = line.split(' ').collect();
    words.sort();
    words
}

#[test]
fn prepare_builds_the_values_package_and_says_the_one_root_step_and_runs_none_of_it() {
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
        format!("{VALUES}-{}-any.pkg.tar.gz", declared(&l))
    );
    let mode = |p: &Path| fs::metadata(p).unwrap().permissions().mode() & 0o777;
    assert_eq!((mode(&package_dir(&l)), mode(file)), (0o700, 0o600));
    assert!(!stage.exists(), "the old stage folder held the serials too");

    let r = root(&l);
    let step = format!(
        "{r} pacman -S --needed {PUBLIC} && {r} pacman -U {} && {r} rm -f -- {OLD_UNIT} {OLD_HELPER} {OLD_RULES} && {r} udevadm control --reload && {r} systemctl daemon-reload",
        file.display()
    );
    let lines: Vec<&str> = s.lines().map(str::trim).collect();
    let found: Vec<&&str> = lines.iter().filter(|x| x.contains("pacman -U")).collect();
    assert_eq!(found.len(), 1, "one step: {s}");
    assert_eq!(words(found[0]), words(&step), "{s}");
    assert!(
        found[0].find("pacman -S").unwrap() < found[0].find("pacman -U").unwrap()
            && found[0].find("pacman -U").unwrap() < found[0].find("rm -f").unwrap(),
        "nothing is taken away before both are installed: {s}"
    );

    assert!(changes(&l).is_empty(), "{:?}", changes(&l));
    for old in [OLD_RULES, OLD_UNIT, OLD_HELPER] {
        assert!(
            l.dir.join(format!("fs{old}")).exists(),
            "{old} is left to the person"
        );
    }
    let content = packaged(&l.dir.join("home"));
    assert_eq!(
        content.keys().map(String::as_str).collect::<Vec<_>>(),
        vec![PROFILE, RULES, POLKIT],
        "only what holds this lab's values: the public files are not built here"
    );
    assert_eq!(content[PROFILE].0, 0o600);
    assert!(content[PROFILE].1.contains("id=Phone: Example (example)\n"));
    assert!(
        content[RULES].1.contains("NAME=\"phone0\""),
        "{}",
        content[RULES].1
    );
    assert!(content[POLKIT].1.contains("subject.user == \"lab\""));
    let info = pkginfo(&l.dir.join("home"));
    for line in [
        format!("pkgname = {VALUES}"),
        format!("pkgver = {}", declared(&l)),
        "arch = any".into(),
        format!("depend = {PUBLIC}"),
        "packager = lpoco host".into(),
    ] {
        assert!(info.lines().any(|x| x == line), "{line}: {info}");
    }
}

/// `STAMP` of a values version `STAMP.SUM-1`.
fn stamp(version: &str) -> u64 {
    let (stamp, _) = version.split_once('.').unwrap();
    stamp.parse().unwrap()
}

#[test]
fn the_same_declarations_give_the_same_file_and_a_change_a_newer_version() {
    let l = lab("version");
    changed_at(&l, 1_700_000_000);
    said(&l, &["prepare", "now"]);
    let first = declared(&l);
    assert_eq!(
        stamp(&first),
        1_700_000_000,
        "the declaring files' newest change, not the clock: {first}"
    );
    let built = |l: &Lab| fs::read(package_file::file(&l.dir.join("home"))).unwrap();
    let bytes = built(&l);
    said(&l, &["prepare", "now"]);
    assert_eq!(built(&l), bytes, "the same inputs give the same file");

    // another content, whose files say an older time (an older commit checked out): still newer
    let device = l.dir.join("devs/example-phone/device.toml");
    let text = fs::read_to_string(&device).unwrap();
    fs::write(&device, text.replace("192.0.2.2/24", "192.0.2.3/24")).unwrap();
    changed_at(&l, 1_600_000_000);
    said(&l, &["prepare", "now"]);
    let second = declared(&l);
    assert_eq!(stamp(&second), 1_700_000_001, "{first} then {second}");
    assert_eq!(package_files(&l).len(), 1);

    // installed, and the file gone from the cache: the installed version still counts
    install(&l, PUBLIC, "1-1");
    install(&l, VALUES, &second);
    fs::remove_dir_all(package_dir(&l)).unwrap();
    fs::write(&device, &text).unwrap();
    changed_at(&l, 1_600_000_000);
    let third = declared(&l);
    assert_eq!(stamp(&third), 1_700_000_002, "{second} then {third}");
}

#[test]
fn plan_names_both_packages_and_the_values_files_and_writes_nothing() {
    let l = lab("plan");
    let (code, s) = said(&l, &["plan"]);
    assert_eq!(code, 0, "{s}");
    let version = declared(&l);
    for line in [
        format!("package {VALUES} {version} (not installed)"),
        format!("package {PUBLIC} (not installed; it comes from [grenudi])"),
    ] {
        assert!(s.lines().any(|x| x == line), "{line}: {s}");
    }
    for (path, mode) in [(RULES, "0644"), (PROFILE, "0600"), (POLKIT, "0644")] {
        assert!(
            s.lines().any(|x| x.trim() == format!("{path} ({mode})")),
            "{path}: {s}"
        );
    }
    assert!(!s.contains(&format!("{HELPER} (")), "{s}");
    assert!(s.contains("pacman -U "), "{s}");
    assert!(!package_dir(&l).exists() && changes(&l).is_empty(), "{s}");
}

#[test]
fn a_host_installed_as_declared_is_asked_for_nothing_and_another_version_for_the_values_alone() {
    let l = lab("installed");
    install_both(&l);
    let (code, s) = said(&l, &["prepare", "now"]);
    assert_eq!(code, 0, "{s}");
    assert_eq!(s.lines().last(), Some("open root steps: 0"), "{s}");
    assert!(!s.contains("pacman -U") && !s.contains("pacman -S"), "{s}");
    // the same content under an older stamp (built on another day) is as declared
    let (_, sum) = declared(&l)
        .split_once('.')
        .map(|(a, b)| (a.to_string(), b.to_string()))
        .unwrap();
    install(&l, VALUES, &format!("1.{sum}"));
    let (code, s) = said(&l, &["prepare", "now"]);
    assert_eq!(code, 0, "{s}");
    install(&l, VALUES, "1.0000000000000000-1");
    let (code, s) = said(&l, &["prepare", "now"]);
    assert_eq!(code, 1, "{s}");
    assert!(s.contains(&format!("{} pacman -U ", root(&l))), "{s}");
    assert!(!s.contains("pacman -S"), "the public one is there: {s}");
    // the public one alone missing
    install_both(&l);
    uninstall(&l, PUBLIC);
    let (code, s) = said(&l, &["prepare", "now"]);
    assert_eq!(code, 1, "{s}");
    let line = format!("{} pacman -S --needed {PUBLIC}", root(&l));
    assert!(s.lines().any(|x| x.trim() == line), "{s}");
}

#[test]
fn check_answers_for_both_packages_installed_as_declared_and_changed() {
    let l = lab("check");
    let (code, s) = said(&l, &["check"]);
    let version = declared(&l);
    assert_eq!(code, 0, "not installed is an open step, no failure: {s}");
    for line in [
        format!("package {VALUES}: not installed, declared {version}"),
        format!("package {PUBLIC}: not installed; it comes from [grenudi]"),
    ] {
        assert!(s.lines().any(|x| x == line), "{line}: {s}");
    }
    assert!(s.contains("root: open, not done yet: "), "{s}");
    // the line names a file only `prepare now` writes: said while it is not there, and no longer once it is
    let unwritten = "is not written yet; `lpoco host prepare now` writes it";
    assert!(s.contains(unwritten), "{s}");
    said(&l, &["prepare", "now"]);
    let (_, s) = said(&l, &["check"]);
    assert!(!s.contains(unwritten), "{s}");

    install(&l, PUBLIC, "1-1");
    install(&l, VALUES, "1.0000000000000000-1");
    let (code, s) = said(&l, &["check"]);
    assert_eq!(code, 0, "{s}");
    for line in [
        format!("package {VALUES}: installed 1.0000000000000000-1, declared {version}"),
        format!("package {PUBLIC}: ok, 1-1 installed"),
    ] {
        assert!(s.lines().any(|x| x == line), "{line}: {s}");
    }

    install(&l, VALUES, &version);
    let (code, s) = said(&l, &["check"]);
    assert_eq!(code, 0, "{s}");
    let line = format!("package {VALUES}: ok, {version} installed as declared");
    assert!(s.lines().any(|x| x == line), "{s}");

    // a profile only root reads is not measured, the rest is judged; so is one an earlier version declared under
    // another name, which the installed package still holds
    let gone = "/usr/lib/NetworkManager/system-connections/gone.nmconnection";
    altered(
        &l,
        VALUES,
        &format!("warning: {VALUES}: {PROFILE} (failed to calculate SHA256 checksum)\nwarning: {VALUES}: {gone} (failed to calculate SHA256 checksum)\n"),
    );
    let (code, s) = said(&l, &["check"]);
    assert_eq!(code, 0, "{s}");
    for path in [PROFILE, gone] {
        assert!(
            s.contains(&format!(
                "package {VALUES}: not measured, contents of {path}"
            )),
            "{s}"
        );
    }

    // pacman fails and names no file: nothing is said to be unchanged
    altered(&l, VALUES, "");
    let (code, s) = said(&l, &["check"]);
    assert_eq!(code, 0, "{s}");
    assert!(
        s.contains(&format!("package {VALUES}: not measured, its files: "))
            && !s.contains(&format!("package {VALUES}: ok")),
        "{s}"
    );

    altered(
        &l,
        VALUES,
        &format!("warning: {VALUES}: {RULES} (SHA256 checksum mismatch)\n"),
    );
    altered(
        &l,
        PUBLIC,
        &format!("warning: {PUBLIC}: {HELPER} (Size mismatch)\n"),
    );
    let (code, s) = said(&l, &["check"]);
    assert_eq!(code, 1, "{s}");
    for fail in [
        format!("package {VALUES}: FAIL, {RULES} (SHA256 checksum mismatch)"),
        format!("package {PUBLIC}: FAIL, {HELPER} (Size mismatch)"),
    ] {
        assert!(s.contains(&fail), "{fail}: {s}");
    }
    assert!(changes(&l).is_empty(), "{:?}", changes(&l));
}

#[test]
fn check_fails_while_a_packaged_file_and_its_loose_twin_both_stand() {
    let l = lab("twin");
    leave(&l, OLD_RULES);
    leave(&l, OLD_UNIT);
    // a host that has only today's loose files is no worse than it was
    let (code, s) = said(&l, &["check"]);
    assert_eq!(code, 0, "{s}");
    install_both(&l);
    let (code, s) = said(&l, &["check"]);
    assert_eq!(code, 1, "{s}");
    for (name, old, new) in [(VALUES, OLD_RULES, RULES), (PUBLIC, OLD_UNIT, UNIT)] {
        let want = format!("package {name}: FAIL, {old} ");
        let rm = format!("{} rm -f -- {old}", root(&l));
        assert!(
            s.lines()
                .any(|x| x.starts_with(&want) && x.contains(new) && x.contains(&rm)),
            "{want}: {s}"
        );
    }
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
    install_both(&l);
    let (code, s) = said(&l, &["check"]);
    assert!(code == 0 && !s.contains(OLD_POLKIT), "{s}");
    uninstall(&l, VALUES);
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
    install_both(&l);
    let (_, s) = said(&l, &["plan"]);
    assert!(!s.lines().any(|x| x.trim().starts_with("rm -f -- ")), "{s}");
    let (code, s) = said(&l, &["check"]);
    assert_eq!(code, 0, "{s}");
    let want = format!("package {VALUES}: not measured, whether {OLD_POLKIT} is left");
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

    let held = format!("package {VALUES}: not offered while later-phone is held back");
    for installed in [None, Some("1.0000000000000000-1")] {
        if let Some(version) = installed {
            install(&l, VALUES, version);
        }
        for verb in [&["plan"][..], &["check"], &["prepare", "now"]] {
            let (_, s) = said(&l, verb);
            assert!(!s.contains("example-later"), "{s}");
            // the step takes nothing out; `check` still names a loose file that hides an installed one
            assert!(
                !s.contains("pacman -U")
                    && !s.contains("pacman -S")
                    && !s
                        .lines()
                        .any(|x| x.contains("rm -f -- /etc") && !x.contains(": FAIL, ")),
                "{verb:?}: {s}"
            );
            assert!(s.contains(&held), "{verb:?}: {s}");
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
fn revoke_takes_the_values_back_says_the_public_one_stays_and_runs_none_of_it() {
    let listening = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listening.local_addr().unwrap().port();
    let l = lab_at("revoke", "127.0.0.1", port, "");
    let stays = format!("package {PUBLIC} stays (nothing of this lab is in it); `{} pacman -R {PUBLIC}` takes it too", root(&l));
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
    install(&l, PUBLIC, "1-1");
    install(&l, VALUES, "1.0000000000000000-1");
    let (code, s) = said(&l, &["revoke"]);
    assert_eq!(code, 0, "{s}");
    let line = format!("{} pacman -R {VALUES} && {loose}", root(&l));
    assert!(s.lines().any(|x| x.trim() == line), "{s}");
    assert!(s.lines().any(|x| x == stays), "{s}");
    fs::remove_file(l.dir.join(format!("fs{OLD_RULES}"))).unwrap();
    // only the public one is left: nothing of the lab's to take back
    uninstall(&l, VALUES);
    let (_, s) = said(&l, &["revoke"]);
    assert!(
        s.contains("nothing of the lab's system files is on this host")
            && s.lines().any(|x| x == stays),
        "{s}"
    );

    let (code, s) = said(&l, &["revoke", "now"]);
    assert_eq!(code, 0, "{s}");
    let line = format!("{} rm -f -- /etc/sudoers.d/lab-agent", root(&l));
    assert!(s.lines().any(|x| x.trim() == line), "{s}");
    assert!(changes(&l).is_empty(), "{:?}", changes(&l));
}

#[test]
fn the_local_package_of_before_the_split_is_replaced_and_never_taken_for_the_public_one() {
    let l = lab("before-split");
    // the version the one local package had: `0.` and its files' sum (commit 8470d46f)
    let old = "0.0123456789abcdef-1";
    install(&l, PUBLIC, old);
    let (_, s) = said(&l, &["prepare", "now"]);
    let fetch = format!(
        "{r} pacman -S --needed {PUBLIC} && {r} pacman -U ",
        r = root(&l)
    );
    assert!(s.lines().any(|x| x.trim().starts_with(&fetch)), "{s}");
    let (_, s) = said(&l, &["check"]);
    let was = format!("package {PUBLIC}: {old} installed: the local package of before the split, which holds this lab's values; [grenudi]'s replaces it");
    assert!(s.lines().any(|x| x == was), "{s}");
    assert!(!s.contains(&format!("package {PUBLIC}: ok")), "{s}");
    let (_, s) = said(&l, &["revoke"]);
    let remove = format!("{} pacman -R {PUBLIC}", root(&l));
    assert!(s.lines().any(|x| x.trim().starts_with(&remove)), "{s}");
    assert!(!s.contains("stays"), "{s}");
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
        s.contains(&format!(
            "package {VALUES}: not measured, no pacman on PATH"
        )),
        "{s}"
    );
}

#[test]
fn a_module_not_loaded_on_an_installed_host_is_loaded_by_the_same_step() {
    let l = lab_at("modules", "192.0.2.1", 23, "\"cdc_acm\"");
    install_both(&l);
    let (code, s) = said(&l, &["prepare", "now"]);
    assert_eq!(code, 1, "{s}");
    assert!(s.contains(&format!("{} modprobe cdc_acm", root(&l))), "{s}");
}
