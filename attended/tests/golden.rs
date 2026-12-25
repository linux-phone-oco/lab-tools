//! The whole of a run pinned: what the runner says on standard output and standard error, the exit code, and the
//! log it files, line by line (the second each line was written at left out), for the examples run by rust-script
//! against this very checkout - dry and real, with the exit codes 0, 1, 2 and 3 (and the ones a signal gives).
//! Every other test here asserts one fact of a run; this one holds the run's words and order whole, so a change
//! that only moves code (capture-refactor-compare) cannot move a word unseen. The golden files are in
//! `tests/golden/`; for a run that is meant to say something new, `UPDATE_GOLDEN=1` writes `NAME.txt.new` beside its
//! file and still fails - the diff of the two is the review of what the runner now says, and the move is by hand.

mod common;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};
use std::time::{Duration, Instant};

fn root() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
}

/// What the runner said and filed, as the golden file holds it: the folder of the run is `<DIR>`, the number of a
/// thread in a panic's report is `<ID>`, the log lines have no seconds.
fn said_of(dir: &Path, code: Option<i32>, out: &str, err: &str, log: &str) -> String {
    let here = |t: &str| {
        // whether the test's own process is held to the agents' CPUs is the host's doing: a held real run says one
        // more line before it goes on, stepped outside or not (the two lines of src/outside.rs)
        let t: String = t
            .split_inclusive('\n')
            .filter(|l| {
                !l.contains(": held to the agents' CPUs: stepping out ")
                    && !l.contains(" and cannot step outside (")
            })
            .collect();
        let t = t.replace(&dir.display().to_string(), "<DIR>");
        let mut said = String::new();
        let mut rest = t.as_str();
        while let Some(at) = rest.find("thread 'main' (") {
            let (head, tail) = rest.split_at(at + "thread 'main' (".len());
            said.push_str(head);
            said.push_str("<ID>");
            rest = tail.trim_start_matches(|c: char| c.is_ascii_digit());
        }
        said + rest
    };
    let log: String = log
        .lines()
        .map(|l| match l.split_once(' ') {
            Some((secs, rest)) if secs.bytes().all(|b| b.is_ascii_digit()) => rest.to_string(),
            _ => l.to_string(),
        })
        .map(|l| here(&l) + "\n")
        .collect();
    format!(
        "exit: {}\n--- stdout\n{}--- stderr\n{}--- log\n{log}",
        code.map_or("none".to_string(), |c| c.to_string()),
        here(out),
        here(err)
    )
}

/// The run held to its golden file. Where it differs (or there is none) and `UPDATE_GOLDEN=1` is set, what the run
/// said is written beside it as `NAME.txt.new` and the test still fails: the pin never passes by rewriting itself.
fn pin(name: &str, said: &str) {
    let file = root().join("tests/golden").join(format!("{name}.txt"));
    let want = fs::read_to_string(&file).ok();
    if want.as_deref() == Some(said) {
        return;
    }
    if std::env::var_os("UPDATE_GOLDEN").is_some() {
        let new = file.with_extension("txt.new");
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(&new, said).unwrap();
        panic!(
            "the run {name} says something new: written to {} - review it (diff), then mv it over {}",
            new.display(),
            file.display()
        );
    }
    match want {
        None => panic!(
            "no golden file {} (UPDATE_GOLDEN=1 writes NAME.txt.new to review)",
            file.display()
        ),
        Some(want) => assert_eq!(
            said, want,
            "the run {name} no longer says what its golden file holds"
        ),
    }
}

fn pin_output(name: &str, dir: &Path, o: &Output, log: &Path) {
    pin(
        name,
        &said_of(
            dir,
            o.status.code(),
            &String::from_utf8_lossy(&o.stdout),
            &String::from_utf8_lossy(&o.stderr),
            &fs::read_to_string(log).unwrap_or_default(),
        ),
    );
}

fn tmp(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("lpoco-golden-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    fs::write(
        d.join("device.toml"),
        "[device]\ncodename = \"xiaomi-surya\"\n",
    )
    .unwrap();
    d
}

/// An example with its git dependency pointed at this checkout.
fn example(dir: &Path, name: &str) -> PathBuf {
    let src = fs::read_to_string(root().join(format!("examples/{name}.rs"))).unwrap();
    let git = src
        .lines()
        .find(|l| l.starts_with("//! lpoco-attended = { git"))
        .expect("the example depends on lpoco-attended by git tag");
    let local = format!("//! lpoco-attended = {{ path = \"{}\" }}", root().display());
    let f = dir.join(format!("{name}.rs"));
    fs::write(&f, src.replace(git, &local)).unwrap();
    f
}

fn chmod(files: &[&Path]) {
    assert!(Command::new("chmod")
        .arg("+x")
        .args(files)
        .status()
        .unwrap()
        .success());
}

// ---- examples/attended.rs ------------------------------------------------------------------------------------

/// A stand-in phone: `devlab phone sh|root` runs the script on stdin with sh; `lsmod` and `uname` are its own.
fn stand_in(dir: &Path, lsmod: &str) -> PathBuf {
    let bin = dir.join("phone/bin");
    fs::create_dir_all(&bin).unwrap();
    fs::write(bin.join("lsmod"), format!("#!/bin/sh\necho '{lsmod}'\n")).unwrap();
    fs::write(bin.join("uname"), "#!/bin/sh\necho 6.1.0-pmicwdt\n").unwrap();
    let devlab = dir.join("devlab");
    fs::write(
        &devlab,
        format!(
            "#!/bin/sh\necho \"$*\" >> {calls}\nPATH={bin}:$PATH exec sh -s\n",
            calls = dir.join("calls").display(),
            bin = bin.display()
        ),
    )
    .unwrap();
    chmod(&[&devlab, &bin.join("lsmod"), &bin.join("uname")]);
    devlab
}

/// One run of the example under `case`: its log is the case's own, its prompt files are in the run's folder.
fn attended(dir: &Path, case: &str, lsmod: &str, args: &[&str], stdin: &str) {
    use std::io::Write;
    let devlab = stand_in(dir, lsmod);
    let log = dir.join(format!("{case}.log"));
    let mut c = common::quiet("rust-script")
        .arg(dir.join("attended.rs"))
        .args(args)
        .args(["--log", log.to_str().unwrap()])
        .env("LPOCO_ATTENDED_DEVLAB", &devlab)
        .env("LPOCO_ATTENDED_PROMPT_DIR", dir.join("prompts"))
        .current_dir(dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("rust-script is on the lab machine");
    c.stdin.take().unwrap().write_all(stdin.as_bytes()).unwrap();
    let o = c.wait_with_output().unwrap();
    pin_output(&format!("attended-{case}"), dir, &o, &log);
}

#[test]
fn the_attended_example_says_and_files_the_same_words_in_every_kind_of_run() {
    let dir = tmp("attended");
    example(&dir, "attended");
    let ok = "pmicwdt 16384 0";
    // exit 0: a dry run, a run that passes, one resumed at a step, one stopped before its first prompt
    attended(&dir, "dry", ok, &["--dry-run"], "");
    attended(&dir, "pass", ok, &[], "ok\n");
    attended(&dir, "from", ok, &["--from", "put the kernel on it"], "");
    attended(&dir, "until", ok, &["--until", "FIRST_PROMPT"], "");
    // exit 1: a check that does not hold, an answer that is not ok
    attended(&dir, "check-fails", "usb_f_fs 4096 0", &[], "ok\n");
    attended(&dir, "answer-not-ok", ok, &[], "the screen stayed black\n");
    // exit 2: a --from no step has, a --stage the procedure has not got, a device file that is not there
    attended(
        &dir,
        "unknown-from",
        ok,
        &["--dry-run", "--from", "no such step"],
        "",
    );
    attended(&dir, "no-stages", ok, &["--stage", "boot"], "");
    attended(
        &dir,
        "no-manifest",
        ok,
        &["--device", "missing/device.toml"],
        "",
    );
}

// ---- examples/groups.rs --------------------------------------------------------------------------------------

fn groups_dir(name: &str) -> PathBuf {
    let dir = tmp(name);
    example(&dir, "groups");
    let devlab = dir.join("devlab");
    fs::write(
        &devlab,
        format!(
            "#!/bin/sh\necho \"$*\" >> {}\nexec sh -s\n",
            dir.join("calls").display()
        ),
    )
    .unwrap();
    chmod(&[&devlab]);
    dir
}

fn groups_command(dir: &Path, args: &[&str], log: &Path) -> Command {
    let mut c = common::quiet("rust-script");
    c.arg(dir.join("groups.rs"))
        .args(args)
        .args(["--log", log.to_str().unwrap()])
        .env("LPOCO_ATTENDED_DEVLAB", dir.join("devlab"))
        .env("LPOCO_ATTENDED_PROMPT_DIR", dir.join("prompts"))
        // a panic's report names the variable only when it is not set
        .env_remove("RUST_BACKTRACE")
        .current_dir(dir)
        .stdin(Stdio::null());
    c
}

/// A run of the groups example with these marker files in its folder (what the example reads), and the way backs
/// it left on the phone filed with the rest.
fn groups(dir: &Path, case: &str, markers: &[(&str, &str)], args: &[&str]) {
    for (file, text) in markers {
        fs::write(dir.join(file), text).unwrap();
    }
    let _ = fs::remove_file(dir.join("waybacks"));
    let log = dir.join(format!("{case}.log"));
    let o = groups_command(dir, args, &log).output().unwrap();
    let mut said = said_of(
        dir,
        o.status.code(),
        &String::from_utf8_lossy(&o.stdout),
        &String::from_utf8_lossy(&o.stderr),
        &fs::read_to_string(&log).unwrap_or_default(),
    );
    said.push_str(&format!(
        "--- way backs left on the phone\n{}",
        fs::read_to_string(dir.join("waybacks")).unwrap_or_default()
    ));
    pin(&format!("groups-{case}"), &said);
    for (file, _) in markers {
        let _ = fs::remove_file(dir.join(file));
    }
}

/// A run in a process group of its own, as a terminal's foreground job is, its whole output in one file; a signal
/// is sent to the group when the step or the way back says it holds (a file it leaves).
fn signalled(dir: &Path, case: &str, markers: &[&str], signals: &[(&str, &[&str])]) {
    for m in markers {
        fs::write(dir.join(m), "").unwrap();
    }
    let _ = fs::remove_file(dir.join("waybacks"));
    let _ = fs::remove_file(dir.join("holding"));
    let _ = fs::remove_file(dir.join("backing"));
    let log = dir.join(format!("{case}.log"));
    let said_file = dir.join(format!("{case}.said"));
    let out = fs::File::create(&said_file).unwrap();
    let mut run: Child = {
        use std::os::unix::process::CommandExt;
        groups_command(dir, &[], &log)
            .stdout(out.try_clone().unwrap())
            .stderr(out)
            .process_group(0)
            .spawn()
            .expect("rust-script is on the lab machine")
    };
    for (waits_for, sends) in signals {
        let until = Instant::now() + Duration::from_secs(90);
        while !dir.join(waits_for).exists() {
            assert!(Instant::now() < until, "{waits_for} never appeared");
            std::thread::sleep(Duration::from_millis(100));
        }
        for signal in *sends {
            let ok = Command::new("kill")
                .args([&format!("-{signal}"), "--", &format!("-{}", run.id())])
                .status()
                .unwrap();
            assert!(ok.success());
        }
    }
    let status = run.wait().unwrap();
    let mut said = said_of(
        dir,
        status.code(),
        &fs::read_to_string(&said_file).unwrap_or_default(),
        "",
        &fs::read_to_string(&log).unwrap_or_default(),
    );
    said.push_str(&format!(
        "--- way backs left on the phone\n{}",
        fs::read_to_string(dir.join("waybacks")).unwrap_or_default()
    ));
    pin(&format!("groups-{case}"), &said);
    for m in markers {
        let _ = fs::remove_file(dir.join(m));
    }
}

#[test]
fn the_groups_example_says_and_files_the_same_words_in_every_kind_of_run() {
    let dir = groups_dir("groups");
    // exit 0: a dry run (the groups nested, the way backs listed), a pass, a resume inside a group, a run stopped
    // at --until (no prompt in it: it passes whole)
    groups(&dir, "dry", &[], &["--dry-run"]);
    groups(&dir, "pass", &[], &[]);
    groups(&dir, "from-a-step", &[], &["--from", "the work is done"]);
    groups(&dir, "from-a-group", &[], &["--from", "do the work"]);
    groups(
        &dir,
        "dry-from",
        &[],
        &["--dry-run", "--from", "the inner part"],
    );
    // exit 1: a step fails (the way backs owed run, innermost first), a step panics, a failure after a settling
    // group, a bounded step cut at its bound
    groups(&dir, "step-fails", &[("fail-here", "")], &[]);
    groups(&dir, "step-panics", &[("panic-here", "")], &[]);
    groups(
        &dir,
        "settled-then-fails",
        &[("settle-here", ""), ("fail-after", "")],
        &[],
    );
    groups(
        &dir,
        "settle-fails",
        &[("settle-here", ""), ("fail-settling", "")],
        &[],
    );
    groups(
        &dir,
        "settled-nested-then-fails",
        &[("settle-nested", ""), ("fail-after", "")],
        &[],
    );
    groups(&dir, "bound-cut", &[("bound-here", "1\n")], &[]);
    // exit 2: a --from no step or group has
    groups(&dir, "unknown-from", &[], &["--from", "no such step"]);
    // the exit a signal gives (128 and its number), the way backs run; the third signal on a way back that hangs: exit 3
    signalled(&dir, "sigint", &["hold-here"], &[("holding", &["INT"])]);
    signalled(&dir, "sigterm", &["hold-here"], &[("holding", &["TERM"])]);
    signalled(
        &dir,
        "third-signal",
        &["hold-here", "hang-back"],
        &[("holding", &["INT"]), ("backing", &["INT", "HUP"])],
    );
}

// ---- an image's reboot window, examples/library.rs -----------------------------------------------------------

const WINDOW: u64 = 5;
const DEVICE: &str = "xiaomi-surya";

/// A device repo whose test image reboots itself `WINDOW` s after its boot; `hold` is its `self_reboot_hold`.
fn window_repo(name: &str, hold: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("lpoco-golden-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(d.join("sysusb/usb1")).unwrap();
    let hold = hold.replace("<DIR>", &d.display().to_string());
    fs::write(
        d.join("device.toml"),
        format!(
            "[device]\ncodename = \"{DEVICE}\"\n[fastboot]\nserial = \"FA81\"\n[[host.gadget]]\nserial = \"s\"\naccess = [\"tty\"]\nusb_id = \"1d6b:0104\"\n\
             [boot]\nkernel_offset = 0\nramdisk_offset = 0\ntags_offset = 0\npagesize = 4096\ncmdline = \"x\"\ndevice_wait = 1\n\
             [kernels]\ntest = [\"z21\"]\nboot = \"fastboot\"\nway_back = [\"true\"]\n[images]\ndir = \"build/images\"\n\
             [images.z21]\npath = \"images-z21/boot-z21.img\"\nself_reboot_window = {WINDOW}\n{hold}"
        ),
    )
    .unwrap();
    for (at, vendor, product) in [("usb1", "1d6b", "0002"), ("1-2", "1d6b", "0104")] {
        fs::create_dir_all(d.join("sysusb").join(at)).unwrap();
        fs::write(
            d.join("sysusb").join(at).join("idVendor"),
            format!("{vendor}\n"),
        )
        .unwrap();
        fs::write(
            d.join("sysusb").join(at).join("idProduct"),
            format!("{product}\n"),
        )
        .unwrap();
        fs::write(d.join("sysusb").join(at).join("serial"), "s\n").unwrap();
    }
    d
}

/// The stand-in lab program: `fastboot boot` notes the second of the boot; a script for the phone runs with `draw`
/// on its PATH, which draws only while the phone is up by the init's rule.
fn window_devlab(dir: &Path) -> PathBuf {
    let bin = dir.join("phone/bin");
    fs::create_dir_all(&bin).unwrap();
    // the kernel the phone says it runs is the stand-in's, not this computer's
    fs::write(bin.join("uname"), "#!/bin/sh\necho 6.1.0-golden\n").unwrap();
    let draw = bin.join("draw");
    fs::write(
        &draw,
        format!(
            "#!/bin/sh\nbooted=$(cat {d}/booted-at)\nif [ -e {d}/hold ] && [ $(( $(cat {d}/hold) - booted )) -lt {WINDOW} ]; then echo drawn >> {d}/drawn; exit 0; fi\n\
             if [ $(( $(date +%s) - booted )) -lt {WINDOW} ]; then echo drawn >> {d}/drawn; exit 0; fi\n\
             echo 'the phone restarted itself: its window is gone' >&2\nexit 1\n",
            d = dir.display()
        ),
    )
    .unwrap();
    let devlab = dir.join("devlab");
    fs::write(
        &devlab,
        format!(
            "#!/bin/sh\necho \"$*\" >> {d}/args\n[ \"$1\" = --device ] && shift 2\n\
             case \"$1 $2\" in \"fastboot state\") echo 'x: S is in fastboot'; exit 0;; \"fastboot boot\") date +%s > {d}/booted-at; echo 'booted from memory'; exit 0;; esac\n\
             PATH={bin}:$PATH exec sh -s\n",
            d = dir.display(),
            bin = bin.display()
        ),
    )
    .unwrap();
    chmod(&[&devlab, &draw, &bin.join("uname")]);
    devlab
}

fn window_run(dir: &Path, args: &[&str]) -> Child {
    let mut c = common::quiet("rust-script");
    c.arg(example(dir, "library"))
        .args(args)
        .args(["--log", dir.join("run.log").to_str().unwrap()])
        .env("CASE", "ask-in-window")
        .env("KERNEL", "z21")
        .env("LPOCO_ATTENDED_DEVLAB", window_devlab(dir))
        .env("LPOCO_ATTENDED_SYSFS_USB", dir.join("sysusb"))
        .env("LPOCO_ATTENDED_PROMPT_DIR", dir.join("prompts"))
        .current_dir(dir)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    c.spawn().expect("rust-script is on the lab machine")
}

#[test]
fn a_run_with_an_ask_inside_an_images_window_says_and_files_the_same_words() {
    // exit 0: the image holds its reboot, the person answers after the window, the run goes on
    let dir = window_repo("held", "self_reboot_hold = \"date +%s > <DIR>/hold\"\n");
    let c = window_run(&dir, &[]);
    let prompt = dir.join("prompts").join(DEVICE).join("prompt");
    let until = Instant::now() + common::FIRST_SIGN;
    while !prompt.exists() {
        assert!(Instant::now() < until, "the run never asked");
        std::thread::sleep(Duration::from_millis(100));
    }
    std::thread::sleep(Duration::from_secs(WINDOW + 1));
    fs::write(prompt.with_file_name("answer"), "ok\nby: test\n").unwrap();
    let o = c.wait_with_output().unwrap();
    pin_output("window-held", &dir, &o, &dir.join("run.log"));
    // exit 1: the image declares no hold, dry and real
    let dir = window_repo("no-hold-dry", "");
    let o = window_run(&dir, &["--dry-run"]).wait_with_output().unwrap();
    pin_output("window-no-hold-dry", &dir, &o, &dir.join("run.log"));
    let dir = window_repo("no-hold-real", "");
    let o = window_run(&dir, &[]).wait_with_output().unwrap();
    pin_output("window-no-hold-real", &dir, &o, &dir.join("run.log"));
}
