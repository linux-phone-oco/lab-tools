//! `lpoco lab gather` keeps the phone's health reports on the lab machine, never in the lab's repository (docs item
//! gather-keeps-reports-in-the-lab-machines-state; design one-flow-and-lab-layout.md section 8, S1). The phone is a
//! stand-in (`ssh` runs the tool's own scripts with the phone's report folder from a folder); the lab is a real git
//! repository with its own base (devicebase.toml) and a bare origin; `tad` files a run by writing its id (and its
//! `--system`) into data/test_runs.json, as the tool reads it back, refuses every command the real one does not
//! have, and `land` pushes to origin's main. Run names, boot ids and rows are made up, in the runner's shape
//! (health/src/main.rs: run, boot, component, test, outcome, detail); the lines `tad statements` lists test-run
//! with are tad 0.19.1's own, of surya-lab's records without and with a `--system string?` parameter.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

struct Lab(PathBuf);

impl Drop for Lab {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn script(file: &Path, body: &str) {
    use std::os::unix::fs::PermissionsExt;
    std::fs::write(file, format!("#!/bin/sh\n{body}\n")).unwrap();
    std::fs::set_permissions(file, std::fs::Permissions::from_mode(0o755)).unwrap();
}

fn git(dir: &Path, args: &[&str]) -> String {
    let o = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(["-c", "user.name=t", "-c", "user.email=t@t"])
        .args(args)
        .output()
        .unwrap();
    assert!(o.status.success(), "git {args:?}: {o:?}");
    String::from_utf8(o.stdout).unwrap()
}

fn report(run: &str, boot: &str) -> String {
    format!(
        "{{\"run\":\"{run}\",\"boot\":\"{boot}\",\"device\":\"xiaomi-surya\",\"component\":\"kernel\",\"test\":\"no-oops\",\"outcome\":\"pass\",\"detail\":\"0\"}}\n"
    )
}

/// The stand-in `tad`, listing test-run with these parameters.
fn tad(parameters: &str) -> String {
    format!(
        r#"case "$1 $2" in
  'record test-run')
    run=$4; system=''
    while [ $# -gt 0 ]; do [ "$1" = --system ] && system=",\"system\":\"$2\""; shift; done
    mkdir -p data; printf '{{"id":"%s"%s}}\n' "$run" "$system" >> data/test_runs.json;;
  'record derive-'*) ;;
  'canon ') ;;
  'statements ') echo '  test-run {parameters}  - One run of a phone'"'"'s health suite, filed';;
  *) echo "tad: '$1' is not a command" >&2; exit 1;;
esac"#
    )
}

const PARAMETERS: &str = "--run string --report string [--gaps list]";
const WITH_SYSTEM: &str = "--run string --report string [--gaps list] [--system string]";

impl Lab {
    /// A lab whose test-run record takes `--system`.
    fn new(name: &str) -> Lab {
        Lab::listing(name, WITH_SYSTEM)
    }

    fn listing(name: &str, parameters: &str) -> Lab {
        let d = std::env::temp_dir().join(format!("lpoco-gather-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        for sub in ["home", "bin", "phone", "lab"] {
            std::fs::create_dir_all(d.join(sub)).unwrap();
        }
        let phone = d.join("phone").display().to_string();
        script(
            &d.join("bin/ssh"),
            &format!(
                "case \"$*\" in *' true') exit 0;; esac\n\
                 sed -e 's|/var/lib/lpoco-health|{phone}|g' | sh -s"
            ),
        );
        script(&d.join("bin/tad"), &tad(parameters));
        script(&d.join("bin/land"), "git push -q origin HEAD:main");
        let key = d.join("id_test");
        std::fs::write(&key, "not a real key\n").unwrap();
        std::fs::set_permissions(&key, std::os::unix::fs::PermissionsExt::from_mode(0o600))
            .unwrap();
        let lab = d.join("lab");
        std::fs::write(
            lab.join("device.toml"),
            format!(
                "[device]\ncodename = \"xiaomi-surya\"\n\
                 [connection]\nlogin = \"key\"\nidentity = \"{}\"\nuser = \"root\"\naddresses = [\"10.9.9.8\"]\n",
                key.display()
            ),
        )
        .unwrap();
        std::fs::write(lab.join("devicebase.toml"), "parts = 1\n").unwrap();
        std::fs::write(lab.join("Makefile"), "land-regen:\n\ttad canon\n").unwrap();
        let origin = d.join("origin.git");
        git(&d, &["init", "-q", "--bare", "-b", "main", "origin.git"]);
        git(&lab, &["init", "-q", "-b", "main"]);
        git(&lab, &["add", "."]);
        git(&lab, &["commit", "-qm", "the lab"]);
        git(&lab, &["remote", "add", "origin", origin.to_str().unwrap()]);
        git(&lab, &["push", "-q", "origin", "main"]);
        Lab(d)
    }

    fn on_phone(&self, run: &str, boot: &str) {
        std::fs::write(self.0.join(format!("phone/{run}.jsonl")), report(run, boot)).unwrap();
    }

    fn gather(&self) -> String {
        let (done, said) = self.try_gather();
        assert!(done, "{said}");
        said
    }

    /// Whether the gathering went through, and what it said.
    fn try_gather(&self) -> (bool, String) {
        let path = format!(
            "{}:{}",
            self.0.join("bin").display(),
            std::env::var("PATH").unwrap()
        );
        let o = Command::new(env!("CARGO_BIN_EXE_lpoco-lab"))
            .args(["gather", "now", "--land"])
            .current_dir(self.0.join("lab"))
            .env("HOME", self.0.join("home"))
            .env("PATH", path)
            .env_remove("PHONE_PASS")
            .stdin(Stdio::null())
            .output()
            .unwrap();
        let said = format!(
            "{}{}",
            String::from_utf8_lossy(&o.stdout),
            String::from_utf8_lossy(&o.stderr)
        );
        (o.status.success(), said)
    }

    /// The reports kept on the lab machine, by name.
    fn kept(&self) -> Vec<String> {
        let dir = self.0.join("home/.local/state/devlab/xiaomi-surya/reports");
        let mut names: Vec<String> = std::fs::read_dir(dir)
            .map(|d| {
                d.map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
                    .collect()
            })
            .unwrap_or_default();
        names.sort();
        names
    }

    fn main_now(&self) -> String {
        git(&self.0.join("origin.git"), &["rev-parse", "main"])
    }

    fn on_main(&self, path: &str) -> String {
        git(
            &self.0.join("origin.git"),
            &["ls-tree", "-r", "--name-only", "main", path],
        )
    }

    fn filed(&self) -> String {
        git(
            &self.0.join("origin.git"),
            &["show", "main:data/test_runs.json"],
        )
    }
}

/// Surya's own system: the sums of surya-lab's [procedures.surya-kept-base] and the strings of its written kernel.
const OWN_SYSTEM: &str = r##"[own_system]
composition_sha256 = "fbb6430f6b310ed646f49041d035f08667dd537675b4def399ad924f79e4bfd5"
packages_sha256 = "1ab25d85251a7fc312b1fa9e0bd2ddf5d997963beb3556205b886bc986bb55d6"
kernel_release = "7.1.0-sm7150-proven-3"
kernel_version = "#1 SMP PREEMPT 2026-12-25 00:00:00 UTC"
kernel_build_id = "674cfcaff8d2d390c7c2a691c3c1101f54ab8fd8"
"##;

/// Three reports on the phone of a lab that declares its own system: its own (captured from lpoco-health on a root
/// on storage), a candidate's (the same on a root in memory) and one of an older lpoco-health (no such facts).
fn three_systems(lab: &Lab) {
    let repo = lab.0.join("lab");
    let declared = std::fs::read_to_string(repo.join("device.toml")).unwrap() + OWN_SYSTEM;
    std::fs::write(repo.join("device.toml"), declared).unwrap();
    git(&repo, &["commit", "-qam", "the phone's own system"]);
    git(&repo, &["push", "-q", "origin", "main"]);
    let phone = lab.0.join("phone");
    std::fs::write(
        phone.join("20261228-100000.jsonl"),
        include_str!("fixtures/which-system/written.jsonl"),
    )
    .unwrap();
    std::fs::write(
        phone.join("20261228-100001.jsonl"),
        include_str!("fixtures/which-system/memory.jsonl"),
    )
    .unwrap();
    lab.on_phone("20261228-100002", "cccccccc-3333");
}

#[test]
fn a_record_that_takes_a_system_is_told_each_reports_own() {
    let lab = Lab::new("named");
    three_systems(&lab);
    lab.gather();
    assert_eq!(
        lab.filed(),
        "{\"id\":\"20261228-100000\",\"system\":\"own\"}\n\
         {\"id\":\"20261228-100001\",\"system\":\"candidate\"}\n\
         {\"id\":\"20261228-100002\",\"system\":\"not_known\"}\n"
    );
}

#[test]
fn a_record_that_takes_no_system_gets_the_phones_own_alone_and_the_rest_wait() {
    let lab = Lab::listing("unnamed", PARAMETERS);
    three_systems(&lab);
    let said = lab.gather();
    assert_eq!(lab.filed(), "{\"id\":\"20261228-100000\"}\n");
    assert!(
        said.contains("2 wait: the record test-run takes no --system"),
        "{said}"
    );
    assert!(!said.contains("their run is filed already"), "{said}");
    // they wait where they are kept: nothing more is filed or landed
    let before = lab.main_now();
    assert!(lab.gather().contains("2 wait"), "still waiting");
    assert_eq!(lab.main_now(), before);
    assert_eq!(lab.kept().len(), 3, "none is lost");
}

/// A candidate that waits for the record and is then promoted stays what it was: its own system is what the lab
/// declared when the report was brought.
#[test]
fn a_report_that_waits_is_filed_as_it_was_judged_when_brought() {
    let lab = Lab::listing("judged", PARAMETERS);
    three_systems(&lab);
    // a trial of another build of the kernel, from storage
    std::fs::write(
        lab.0.join("phone/20261228-100003.jsonl"),
        include_str!("fixtures/which-system/written.jsonl").replace(
            "674cfcaff8d2d390c7c2a691c3c1101f54ab8fd8",
            "0011223344556677889900112233445566778899",
        ),
    )
    .unwrap();
    lab.gather();
    // the trial is promoted, and the record now takes a system
    let repo = lab.0.join("lab");
    // the gathering before landed on origin's main
    git(&repo, &["pull", "-q", "origin", "main"]);
    let promoted = std::fs::read_to_string(repo.join("device.toml"))
        .unwrap()
        .replace(
            "674cfcaff8d2d390c7c2a691c3c1101f54ab8fd8",
            "0011223344556677889900112233445566778899",
        );
    std::fs::write(repo.join("device.toml"), promoted).unwrap();
    git(&repo, &["commit", "-qam", "promoted"]);
    git(&repo, &["push", "-q", "origin", "main"]);
    script(&lab.0.join("bin/tad"), &tad(WITH_SYSTEM));
    lab.gather();
    let filed = lab.filed();
    assert!(
        filed.contains("{\"id\":\"20261228-100003\",\"system\":\"candidate\"}"),
        "{filed}"
    );
}

/// The watcher records the error it gets: what `land` said must be in it.
#[test]
fn a_landing_that_is_refused_is_told_in_lands_own_words() {
    let lab = Lab::new("refused");
    lab.on_phone("20261224-101500", "aaaaaaaa-1111");
    script(
        &lab.0.join("bin/land"),
        "echo 'land: the check build is red' >&2; exit 1",
    );
    script(&lab.0.join("bin/gh"), "exit 0");
    let (done, said) = lab.try_gather();
    assert!(!done, "{said}");
    // the error, not the journal's lines before it
    let error = said.split_once("Error: ").map_or("", |(_, error)| error);
    assert!(
        error.contains("did not go through") && error.contains("the check build is red"),
        "{said}"
    );
}

#[test]
fn a_report_is_kept_in_the_lab_machines_state_and_never_committed() {
    let lab = Lab::new("state");
    lab.on_phone("20261224-101500", "aaaaaaaa-1111");
    let said = lab.gather();
    assert!(said.contains("brought from the phone: 1"), "{said}");
    assert_eq!(lab.kept(), ["20261224-101500.jsonl"]);
    assert!(
        lab.filed().contains("\"20261224-101500\""),
        "its rows are filed and landed"
    );
    assert_eq!(
        lab.on_main("tests/results"),
        "",
        "no report in the lab's repository"
    );
    assert!(!lab.0.join("lab/tests/results").exists());
    // a second gather brings nothing, files nothing and lands nothing
    let before = lab.main_now();
    let said = lab.gather();
    assert!(said.contains("brought from the phone: 0"), "{said}");
    assert_eq!(
        lab.main_now(),
        before,
        "no report is committed again: {said}"
    );
}

#[test]
fn a_second_start_under_the_same_run_name_is_kept_and_filed_beside_the_first() {
    let lab = Lab::new("same-name");
    // a phone with no clock stamps two starts of one build alike; the boot id tells them apart
    lab.on_phone("19700101-000218", "4a7817bc-f926");
    lab.gather();
    lab.on_phone("19700101-000218", "4dde3f06-8dab");
    let said = lab.gather();
    assert!(said.contains("brought from the phone: 1"), "{said}");
    assert_eq!(
        lab.kept(),
        ["19700101-000218-4dde3f06.jsonl", "19700101-000218.jsonl"]
    );
    let filed = lab.filed();
    assert!(filed.contains("\"19700101-000218\""), "{filed}");
    assert!(filed.contains("\"19700101-000218-4dde3f06\""), "{filed}");
    let before = lab.main_now();
    assert!(lab.gather().contains("brought from the phone: 0"));
    assert_eq!(lab.main_now(), before);
}

#[test]
fn a_report_a_lab_still_holds_in_git_is_not_overwritten_or_taken_for_another() {
    let lab = Lab::new("unmoved");
    let repo = lab.0.join("lab");
    std::fs::create_dir_all(repo.join("tests/results")).unwrap();
    std::fs::create_dir_all(repo.join("data")).unwrap();
    std::fs::write(
        repo.join("tests/results/19700101-000218.jsonl"),
        report("19700101-000218", "4a7817bc-f926"),
    )
    .unwrap();
    std::fs::write(
        repo.join("data/test_runs.json"),
        "{\"id\":\"19700101-000218\"}\n",
    )
    .unwrap();
    git(&repo, &["add", "."]);
    git(&repo, &["commit", "-qm", "a report gathered the old way"]);
    git(&repo, &["push", "-q", "origin", "main"]);
    // the phone has another start's report of the same name
    lab.on_phone("19700101-000218", "4dde3f06-8dab");
    lab.gather();
    assert_eq!(lab.kept(), ["19700101-000218-4dde3f06.jsonl"]);
    assert!(lab.filed().contains("\"19700101-000218-4dde3f06\""));
    assert_eq!(
        lab.on_main("tests/results"),
        "tests/results/19700101-000218.jsonl\n",
        "what the lab holds is left as it is"
    );
    // the lab's layout step takes its reports out of git; a third start of the name is still another
    let repo = lab.0.join("lab");
    git(&repo, &["pull", "-q", "origin", "main"]);
    git(&repo, &["rm", "-qr", "tests/results"]);
    git(&repo, &["commit", "-qm", "reports leave git"]);
    git(&repo, &["push", "-q", "origin", "main"]);
    lab.on_phone("19700101-000218", "99999999-0000");
    lab.gather();
    assert!(
        lab.filed().contains("\"19700101-000218-99999999\""),
        "{}",
        lab.filed()
    );
}

#[test]
fn a_report_whose_run_the_base_holds_already_with_no_copy_here_is_said_not_filed() {
    let lab = Lab::new("no-copy");
    let repo = lab.0.join("lab");
    std::fs::create_dir_all(repo.join("data")).unwrap();
    std::fs::write(
        repo.join("data/test_runs.json"),
        "{\"id\":\"19700101-000218\"}\n",
    )
    .unwrap();
    git(&repo, &["add", "."]);
    git(
        &repo,
        &["commit", "-qm", "a run filed from another machine"],
    );
    git(&repo, &["push", "-q", "origin", "main"]);
    lab.on_phone("19700101-000218", "4dde3f06-8dab");
    let said = lab.gather();
    assert!(
        said.contains("not filed, their run is filed already: 19700101-000218"),
        "{said}"
    );
}

#[test]
fn the_phones_latest_report_is_known_and_a_report_cut_short_waits() {
    let lab = Lab::new("latest");
    lab.on_phone("20261223-120000", "aaaaaaaa-1111");
    // a phone with no clock: the latest run has the smaller name
    lab.on_phone("19700101-000218", "4dde3f06-8dab");
    let phone = lab.0.join("phone");
    std::os::unix::fs::symlink("19700101-000218.jsonl", phone.join("latest.jsonl")).unwrap();
    // the runner is still writing this one: its last line has no end
    let whole = report("20261224-101500", "bbbbbbbb-2222");
    std::fs::write(
        phone.join("20261224-101500.jsonl"),
        &whole[..whole.len() / 2],
    )
    .unwrap();
    lab.gather();
    assert_eq!(
        lab.kept(),
        [
            "19700101-000218.jsonl",
            "20261223-120000.jsonl",
            "latest.jsonl"
        ]
    );
    let latest = lab
        .0
        .join("home/.local/state/devlab/xiaomi-surya/reports/latest.jsonl");
    assert_eq!(
        std::fs::read_link(latest).unwrap(),
        Path::new("19700101-000218.jsonl")
    );
    std::fs::write(phone.join("20261224-101500.jsonl"), whole).unwrap();
    assert!(lab.gather().contains("brought from the phone: 1"));
    assert!(lab.filed().contains("\"20261224-101500\""));
}
