// SPDX-License-Identifier: MIT OR Apache-2.0
//! A person's answer never races the booted image's own reboot (item attended-ask-outlasts-boot-fallback; walleye's
//! run 30, research walleye-touch-guided-run-30-no-answer-glass-not-drawn in google-walleye-lab's base: the ok came
//! 166 s after the ask, the image restarts itself at 180 s, the test never drew). An ask of a person inside an
//! image's `self_reboot_window` first sends the image's `self_reboot_hold`; where the image declares none, the run
//! is refused (a dry run too) and the ask belongs before the boot.
//!
//! The stand-in phone is the init's own rule, on a clock scaled from 180 s to 5 s: it is up while fewer seconds than
//! the window have passed since its boot, or while its hold was set inside the window (google-walleye-lab
//! build/initramfs-mainline/init-late, its petter: `while [ $n -lt 90 ] || [ -e /tmp/hold ]; do ... sleep 2; done`, then the
//! reboot). The procedure is examples/library.rs, run by rust-script against this checkout.

mod common;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};
use std::time::{Duration, Instant};

/// The scaled window, in seconds: walleye's 180 (its device.toml, `[images.proven-2] self_reboot_window`).
const WINDOW: u64 = 5;
const DEVICE: &str = "xiaomi-surya";

/// What the image declares as its `self_reboot_hold`.
enum Hold {
    /// none
    None,
    /// the phone notes the second it was held (the stand-in's `/tmp/hold`)
    Stamps,
    /// a script the phone refuses
    Fails,
}

/// A device repo whose test image reboots itself `WINDOW` s after its boot; `hold` is its `self_reboot_hold`.
fn repo(name: &str, hold: Hold) -> PathBuf {
    let d = std::env::temp_dir().join(format!("lpoco-ask-window-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(d.join("sysusb/usb1")).unwrap();
    let hold = match hold {
        Hold::None => String::new(),
        Hold::Stamps => format!("self_reboot_hold = \"date +%s > {}/hold\"\n", d.display()),
        Hold::Fails => "self_reboot_hold = \"exit 3\"\n".to_string(),
    };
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
    // the gadget of the booted image is on the bus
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
/// on its PATH, which draws only while the phone is up by the init's rule (the module's words).
fn devlab(dir: &Path) -> PathBuf {
    let bin = dir.join("phone/bin");
    fs::create_dir_all(&bin).unwrap();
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
    assert!(Command::new("chmod")
        .arg("+x")
        .args([&devlab, &draw])
        .status()
        .unwrap()
        .success());
    devlab
}

/// examples/library.rs with its git dependency pointed at this checkout.
fn example(dir: &Path) -> PathBuf {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let src = fs::read_to_string(root.join("examples/library.rs")).unwrap();
    let git = src
        .lines()
        .find(|l| l.starts_with("//! lpoco-attended = { git"))
        .unwrap();
    let local = format!("//! lpoco-attended = {{ path = \"{}\" }}", root.display());
    let f = dir.join("library.rs");
    fs::write(&f, src.replace(git, &local)).unwrap();
    f
}

fn spawn(dir: &Path, case: &str, args: &[&str]) -> Child {
    let mut c = common::quiet("rust-script");
    c.arg(example(dir))
        .args(args)
        .env("CASE", case)
        .env("KERNEL", "z21")
        .env("LPOCO_ATTENDED_DEVLAB", devlab(dir))
        .env("LPOCO_ATTENDED_SYSFS_USB", dir.join("sysusb"))
        .env("LPOCO_ATTENDED_PROMPT_DIR", dir.join("prompts"))
        .current_dir(dir)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    c.spawn().expect("rust-script is on the lab machine")
}

fn said(o: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr)
    )
}

/// The person answers `ok` one second after the image's window has passed, counted from the ask.
fn answer_after_the_window(dir: &Path) {
    let prompt = dir.join("prompts").join(DEVICE).join("prompt");
    let until = Instant::now() + Duration::from_secs(120);
    while !prompt.exists() {
        assert!(Instant::now() < until, "the run never asked");
        std::thread::sleep(Duration::from_millis(100));
    }
    std::thread::sleep(Duration::from_secs(WINDOW + 1));
    fs::write(prompt.with_file_name("answer"), "ok\nby: test\n").unwrap();
}

#[test]
fn an_answer_that_comes_after_the_window_still_draws_the_test_when_the_image_declares_its_hold() {
    let dir = repo("held", Hold::Stamps);
    let c = spawn(&dir, "ask-in-window", &[]);
    answer_after_the_window(&dir);
    let o = c.wait_with_output().unwrap();
    let t = said(&o);
    assert_eq!(o.status.code(), Some(0), "{t}");
    assert!(dir.join("drawn").exists(), "the test never drew: {t}");
    // the hold reached the phone before the person was asked: inside the window, by the phone's own clock
    let booted: u64 = fs::read_to_string(dir.join("booted-at"))
        .unwrap()
        .trim()
        .parse()
        .unwrap();
    let held: u64 = fs::read_to_string(dir.join("hold"))
        .unwrap()
        .trim()
        .parse()
        .unwrap();
    assert!(held - booted < WINDOW, "held {held}, booted {booted}: {t}");
    assert!(
        t.contains("self_reboot_hold"),
        "the run does not say it held the reboot: {t}"
    );
}

#[test]
fn an_ask_inside_the_window_of_an_image_with_no_hold_is_refused_before_the_phone_is_touched() {
    let dir = repo("no-hold-dry", Hold::None);
    let o = spawn(&dir, "ask-in-window", &["--dry-run"])
        .wait_with_output()
        .unwrap();
    let t = said(&o);
    assert_eq!(o.status.code(), Some(1), "{t}");
    assert!(
        t.contains("z21") && t.contains("self_reboot_hold") && t.contains("before the boot"),
        "{t}"
    );
    assert!(
        !dir.join("args").exists(),
        "the dry run reached devlab: {t}"
    );
    // a real run is refused at the ask: the person is never asked a question the phone cannot wait for
    let dir = repo("no-hold-real", Hold::None);
    let o = spawn(&dir, "ask-in-window", &[])
        .wait_with_output()
        .unwrap();
    let t = said(&o);
    assert_eq!(o.status.code(), Some(1), "{t}");
    assert!(
        !dir.join("prompts").join(DEVICE).join("prompt").exists() && !dir.join("drawn").exists(),
        "{t}"
    );
}

#[test]
fn an_ok_asked_before_the_boot_is_waited_for_and_the_test_draws_with_no_hold() {
    let dir = repo("before-boot", Hold::None);
    let o = spawn(&dir, "ask-before-boot", &["--dry-run"])
        .wait_with_output()
        .unwrap();
    assert_eq!(o.status.code(), Some(0), "{}", said(&o));
    let c = spawn(&dir, "ask-before-boot", &[]);
    answer_after_the_window(&dir);
    let o = c.wait_with_output().unwrap();
    let t = said(&o);
    assert_eq!(o.status.code(), Some(0), "{t}");
    assert!(dir.join("drawn").exists(), "the test never drew: {t}");
    assert!(!dir.join("hold").exists(), "{t}");
}

#[test]
fn a_dry_run_says_the_hold_and_judges_no_bound_after_it() {
    // after the hold the deadman is off: a step of 20 s past the 3 s window is not refused
    let dir = repo("held-dry", Hold::Stamps);
    let o = spawn(&dir, "ask-in-window", &["--dry-run"])
        .wait_with_output()
        .unwrap();
    let t = said(&o);
    assert_eq!(o.status.code(), Some(0), "{t}");
    assert!(t.contains("self_reboot_hold"), "{t}");
    assert!(
        !dir.join("args").exists(),
        "the dry run reached devlab: {t}"
    );
}

#[test]
fn the_person_is_not_asked_when_the_phone_did_not_take_the_hold() {
    let dir = repo("hold-fails", Hold::Fails);
    let o = spawn(&dir, "ask-in-window", &[])
        .wait_with_output()
        .unwrap();
    let t = said(&o);
    assert_eq!(o.status.code(), Some(1), "{t}");
    assert!(t.contains("did not hold its reboot"), "{t}");
    assert!(
        !dir.join("prompts").join(DEVICE).join("prompt").exists() && !dir.join("drawn").exists(),
        "{t}"
    );
}

/// A keeper's two commands, as walleye's run 30 would be split: `--until FIRST_PROMPT` boots and leaves the author
/// alone, `--from` the ask resumes when he is there. The hold goes out before the first command ends, so the phone
/// is still up when the second one asks, whenever that is.
#[test]
fn a_run_stopped_before_its_first_prompt_holds_the_reboot_and_the_resumed_ask_still_draws() {
    let dir = repo("until-held", Hold::Stamps);
    let o = spawn(&dir, "ask-in-window", &["--until", "FIRST_PROMPT"])
        .wait_with_output()
        .unwrap();
    let t = said(&o);
    assert_eq!(o.status.code(), Some(0), "{t}");
    assert!(dir.join("hold").exists(), "the run ended with no hold: {t}");
    let c = spawn(
        &dir,
        "ask-in-window",
        &["--from", "ask the author: stand at the phone"],
    );
    answer_after_the_window(&dir);
    let o = c.wait_with_output().unwrap();
    let t = said(&o);
    assert_eq!(o.status.code(), Some(0), "{t}");
    assert!(dir.join("drawn").exists(), "the test never drew: {t}");
    // with no hold to send, the first command is refused: it would leave a phone that restarts before anyone is asked
    let dir = repo("until-no-hold", Hold::None);
    let o = spawn(
        &dir,
        "ask-in-window",
        &["--until", "FIRST_PROMPT", "--dry-run"],
    )
    .wait_with_output()
    .unwrap();
    let t = said(&o);
    assert_eq!(o.status.code(), Some(1), "{t}");
    assert!(t.contains("before the boot"), "{t}");
}

#[test]
fn an_export_files_the_hold_among_the_scripts_the_phone_would_get() {
    let dir = repo("export", Hold::Stamps);
    let log = dir.join("export.log");
    let o = spawn(
        &dir,
        "ask-in-window",
        &["--export", "--log", log.to_str().unwrap()],
    )
    .wait_with_output()
    .unwrap();
    let t = said(&o);
    assert_eq!(o.status.code(), Some(0), "{t}");
    let l = fs::read_to_string(&log).unwrap();
    assert!(
        l.lines()
            .any(|line| line.contains("script") && line.contains("date +%s >")),
        "{l}"
    );
    assert!(
        !dir.join("hold").exists(),
        "an export reached the phone: {t}"
    );
}
