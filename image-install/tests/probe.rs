//! `probe now` against a stand-in phone whose shell is this host's `sh` and whose stage folder is a folder of this
//! test: the lines the probe gives are run, not answered for. What Android's own shell and tools do with them is what
//! the probe is for, and no test here says it.

mod common;

use common::walleye::declaration;
use image_install::install::{Apart, Device, Shell, WayBack};
use image_install::probe::{Answer, CaseName, Construct, Probe, Stream, Verdict};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::process::Command;

/// What the stand-in does other than a phone that does everything it is asked.
#[derive(Default)]
struct Faults {
    /// A push to a name that ends so ends with status 1.
    push_to: Option<&'static str>,
    /// Every shell line ends with status 0, as with an adb that does not pass a status on.
    status_lost: bool,
    /// A line that contains this is not heard.
    unheard: Option<String>,
    /// A line that contains the first runs, and adb ends the command with this status and these words on standard
    /// error, as where it loses the phone.
    adb_ends: Option<(&'static str, i32, &'static str)>,
    /// A line that contains this ends with status 1 and is not run.
    refused: Option<&'static str>,
    /// A line the shell runs with the first text read as the second, as by a shell or a `dd` that does it wrong.
    misread: Option<(String, String)>,
    /// Said on standard error after each script that sums, with whatever status it ends.
    noise: Option<&'static str>,
}

/// The stand-in: its shell lines in the order given.
#[derive(Default)]
struct Sh {
    faults: Faults,
    lines: Vec<String>,
}

impl Sh {
    fn run_line(&mut self, line: &str) -> Result<Apart, String> {
        self.lines.push(line.to_string());
        if self
            .faults
            .unheard
            .as_ref()
            .is_some_and(|part| line.contains(part))
        {
            return Err("adb: device offline".into());
        }
        if self.faults.refused.is_some_and(|part| line.contains(part)) {
            return Ok(Apart {
                status: 1,
                out: Vec::new(),
                err: "rm: Read-only file system".into(),
            });
        }
        let read = match &self.faults.misread {
            Some((from, to)) => line.replace(from, to),
            None => line.to_string(),
        };
        let out = Command::new("sh")
            .args(["-c", &read])
            .output()
            .map_err(|e| e.to_string())?;
        let mut err = out.stderr;
        if line.contains("| sha256sum") {
            err.extend(self.faults.noise.unwrap_or_default().bytes());
        }
        let mut status = match out.status.code() {
            _ if self.faults.status_lost => 0,
            code => code.unwrap_or(-1),
        };
        if let Some((part, end, words)) = self.faults.adb_ends {
            if line.contains(part) {
                status = end;
                err.extend(words.bytes());
            }
        }
        Ok(Apart {
            status,
            out: out.stdout,
            err,
        })
    }
}

impl Device for Sh {
    fn boot(&mut self, _: &str) -> Result<(), String> {
        panic!("a probe boots nothing")
    }
    fn connect(&mut self, _: u32) -> Result<(), String> {
        panic!("a probe opens no root shell of a ramdisk")
    }
    fn shell(&mut self, _: &str, _: u32) -> Result<Shell, String> {
        panic!("a probe opens no root shell of a ramdisk")
    }
    fn send(&mut self, _: u16, _: &str, _: u32) -> Result<u64, String> {
        panic!("a probe sends over adb")
    }
    fn way_back(&mut self, _: &WayBack) -> Result<(), String> {
        panic!("a probe takes the phone nowhere")
    }
    fn back_on(&mut self, _: &[String], _: u32) -> Result<(), String> {
        panic!("a probe takes the phone nowhere")
    }
    fn host(&mut self, _: &[String], _: u32) -> Result<(), String> {
        Ok(())
    }
    fn said(&mut self, argv: &[String], _: u32) -> Result<Shell, String> {
        let words: Vec<&str> = argv.iter().map(String::as_str).collect();
        let said = |status, text: &str| {
            Ok(Shell {
                status,
                text: text.into(),
            })
        };
        match words[..] {
            ["adb", "-s", "{serial}", "root" | "wait-for-device"] => said(0, ""),
            ["adb", "-s", "{serial}", "push", from, to] => {
                if self.faults.push_to.is_some_and(|end| to.ends_with(end)) {
                    return said(1, "adb: error: failed to copy: No space left on device");
                }
                std::fs::copy(from, to).map_err(|e| e.to_string())?;
                said(0, "1 file pushed")
            }
            ["adb", "-s", "{serial}", "shell", "id -u"] => said(0, "0\n"),
            ["adb", "-s", "{serial}", "shell", line] => self.run_line(line).map(Apart::joined),
            _ => Err(format!("not a command of a probe: {words:?}")),
        }
    }
    fn said_apart(&mut self, argv: &[String], _: u32) -> Result<Apart, String> {
        let words: Vec<&str> = argv.iter().map(String::as_str).collect();
        match words[..] {
            ["adb", "-s", "{serial}", "shell", line] => self.run_line(line),
            _ => Err(format!("not a shell line of a probe: {words:?}")),
        }
    }
}

/// A folder of this test's own, removed with it.
struct Scratch(PathBuf);

impl Scratch {
    fn new(tag: &str) -> Scratch {
        let dir = std::env::temp_dir().join(format!("probe-test-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Scratch(dir.canonicalize().unwrap())
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn declared(stage: &Path) -> String {
    let text = declaration();
    let fixed = "stage = \"/data/local/tmp\"";
    assert!(text.contains(fixed));
    text.replace(fixed, &format!("stage = \"{}\"", stage.display()))
}

fn probe(stage: &Path) -> Probe {
    Probe::of(&declared(stage)).expect("a probe of the declaration")
}

fn names(dir: &Path) -> Vec<String> {
    std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect()
}

fn case(answer: &Answer, name: CaseName) -> &image_install::probe::CaseResult {
    answer
        .cases
        .iter()
        .find(|c| c.case == name)
        .expect("the case is answered")
}

#[test]
fn every_case_holds_the_sums_are_the_files_own_and_nothing_is_left() {
    let stage = Scratch::new("holds");
    let mut device = Sh::default();
    let answer = probe(&stage.0).run(&mut device).expect("probed");

    for c in &answer.cases {
        assert_eq!(c.verdict, Verdict::Holds, "{c:#?}");
    }
    assert!(answer.held && answer.left.is_none(), "{answer:#?}");
    assert_eq!(names(&stage.0), Vec::<String>::new());
    assert_eq!(
        answer.cases.iter().map(|c| c.case).collect::<Vec<_>>(),
        [
            CaseName::ShortInput,
            CaseName::OtherSum,
            CaseName::MissingTarget,
            CaseName::Write,
            CaseName::BytesPastTheImage,
            CaseName::ReadBack,
            CaseName::WriteDdFails,
            CaseName::SumDdFails,
        ]
    );
    // two whole pieces and a short one: three each time the image is read or written
    let pieces = |name| case(&answer, name).pieces;
    assert_eq!(pieces(CaseName::ShortInput), 0);
    assert_eq!(pieces(CaseName::OtherSum), 3);
    assert_eq!(pieces(CaseName::Write), 9);
    assert_eq!(pieces(CaseName::ReadBack), 3);
    assert!(
        (4..=5).contains(&pieces(CaseName::WriteDdFails)),
        "{answer:#?}"
    );
    assert_ne!(case(&answer, CaseName::WriteDdFails).status, Some(0));
    assert_eq!(answer.image_bytes, 9217 * 4096);
    for name in [CaseName::Write, CaseName::ReadBack] {
        assert!(
            case(&answer, name).said.ends_with(&answer.image_sha256),
            "{answer:#?}"
        );
    }
    // the script's own weakness, said as such and not hidden: a dd that fails inside a sum does not stop it
    assert!(answer.sums_past_a_failed_dd);
    let nothing: String = Sha256::digest(b"")
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    let unreadable = case(&answer, CaseName::SumDdFails);
    assert_eq!(unreadable.status, Some(0));
    assert!(unreadable.said.ends_with(&nothing), "{unreadable:#?}");
    assert!(
        answer
            .lines()
            .iter()
            .any(|l| l.contains("SUMS PAST A FAILED DD")),
        "{:#?}",
        answer.lines()
    );

    // the answer line a run would take, and the stream it came on
    for name in [CaseName::Write, CaseName::ReadBack] {
        let c = case(&answer, name);
        let line = c.answer_line.as_ref().expect("a line");
        assert_eq!(line.text, answer.image_sha256);
        assert_eq!(line.stream, Stream::Stdout);
        assert_eq!(c.stderr.lines, 0, "{c:#?}");
    }
    assert_eq!(
        case(&answer, CaseName::ShortInput)
            .answer_line
            .as_ref()
            .unwrap()
            .stream,
        Stream::Stderr
    );
    assert!(case(&answer, CaseName::ShortInput).stderr.lines >= 1);
    assert!(answer
        .answer_line_rule
        .contains("standard output followed by standard error"));
    // each construct of the script is exercised by a case that holds, and named
    assert_eq!(
        case(&answer, CaseName::Write).exercises,
        [
            Construct::PieceLoop,
            Construct::PieceFirst,
            Construct::PieceCount,
            Construct::DdSkip,
            Construct::DdSeek,
            Construct::Descriptor3,
        ]
    );
    let lines = answer.lines().join("\n");
    for construct in [
        "for p in FIRST:COUNT",
        "${p%:*}",
        "${p#*:}",
        "dd skip=",
        "dd seek=",
        "echo PIECE >&3",
    ] {
        assert!(lines.contains(construct), "{construct}: {lines}");
    }

    let json: serde_json::Value = serde_json::from_str(&answer.json()).unwrap();
    assert_eq!(json["cases"][3]["exercises"][1], "${p%:*}");
    assert_eq!(
        json["$schema"],
        format!(
            "https://raw.githubusercontent.com/linux-phone-oco/lab-tools/image-install-v{}/image-install/schema/probe.schema.json",
            env!("CARGO_PKG_VERSION")
        )
    );
    assert_eq!(json["held"], true);
    assert_eq!(json["cases"][0]["case"], "short-input");
    assert_eq!(json["cases"][0]["verdict"], "holds");
}

/// The dry run is the run: every line a probe gives the phone is printed by it, byte for byte.
#[test]
fn the_dry_run_says_each_line_a_run_gives_and_asks_nothing() {
    let stage = Scratch::new("dry");
    let probe = probe(&stage.0);
    let said = probe.said().join("\n");
    assert_eq!(names(&stage.0), Vec::<String>::new());
    let mut device = Sh::default();
    probe.run(&mut device).expect("probed");
    assert!(!device.lines.is_empty());
    for line in &device.lines {
        assert!(
            said.contains(&format!("`adb -s $WALLEYE_SERIAL shell {line}`")),
            "not said: {line}"
        );
        assert!(!line.contains("by-name"), "{line}");
    }
}

#[test]
fn a_folder_or_a_link_already_there_is_refused_and_left_as_it_was() {
    let stage = Scratch::new("there");
    let folder = stage.0.join("image-install-probe");
    std::fs::create_dir(&folder).unwrap();
    std::fs::write(folder.join("target"), "someone's").unwrap();
    let mut device = Sh::default();
    let err = probe(&stage.0).run(&mut device).unwrap_err();
    assert!(
        err.contains("was not made, and nothing is removed"),
        "{err}"
    );
    // the lines a person is told to run paste whole: each is one quoted argument of adb
    assert!(
        err.contains("`adb -s \"$WALLEYE_SERIAL\" root`")
            && err.contains("`adb -s \"$WALLEYE_SERIAL\" shell 'rm -f ")
            && err.ends_with("echo probe-removed'`"),
        "{err}"
    );
    assert_eq!(
        std::fs::read_to_string(folder.join("target")).unwrap(),
        "someone's"
    );
    assert!(
        !device.lines.iter().any(|l| l.starts_with("rm ")),
        "{:?}",
        device.lines
    );

    // an adb that passes no status on says mkdir went well: the word it did not say refuses the folder all the same
    let mut device = Sh {
        faults: Faults {
            status_lost: true,
            ..Faults::default()
        },
        ..Sh::default()
    };
    let err = probe(&stage.0).run(&mut device).unwrap_err();
    assert!(err.contains("did not say \"probe-made\""), "{err}");
    assert_eq!(names(&folder), ["target"]);
    assert_eq!(
        std::fs::read_to_string(folder.join("target")).unwrap(),
        "someone's"
    );
    assert_eq!(device.lines.len(), 2, "{:?}", device.lines);

    // a link in its place is refused the same: nothing is written where it points
    let stage = Scratch::new("there-link");
    let elsewhere = Scratch::new("there-elsewhere");
    std::fs::write(elsewhere.0.join("target"), "someone's").unwrap();
    std::os::unix::fs::symlink(&elsewhere.0, stage.0.join("image-install-probe")).unwrap();
    let err = probe(&stage.0).run(&mut Sh::default()).unwrap_err();
    assert!(err.contains("was not made"), "{err}");
    assert_eq!(names(&elsewhere.0), ["target"]);
    assert_eq!(
        std::fs::read_to_string(elsewhere.0.join("target")).unwrap(),
        "someone's"
    );
}

#[test]
fn a_stage_folder_that_leads_among_devices_on_the_phone_makes_nothing() {
    let scratch = Scratch::new("into-dev");
    let stage = scratch.0.join("stage");
    std::os::unix::fs::symlink("/dev", &stage).unwrap();
    let mut device = Sh::default();
    let err = probe(&stage).run(&mut device).unwrap_err();
    assert!(
        err.contains("under /dev") && err.contains("nothing is made"),
        "{err}"
    );
    assert_eq!(device.lines, [format!("readlink -f {}", stage.display())]);
}

#[test]
fn a_declared_stage_among_devices_is_no_probe() {
    for stage in ["/dev/block/by-name", "/sys/fs", "/proc/self"] {
        let err = Probe::of(&declared(Path::new(stage))).err().expect(stage);
        assert!(err.contains("[install.android] stage"), "{err}");
    }
}

#[test]
fn a_push_that_fails_ends_the_probe_and_the_folder_is_removed() {
    let stage = Scratch::new("push");
    let mut device = Sh {
        faults: Faults {
            push_to: Some("/target"),
            ..Faults::default()
        },
        ..Sh::default()
    };
    let err = probe(&stage.0).run(&mut device).unwrap_err();
    assert!(
        err.contains("/target was not sent") && err.contains("No space left"),
        "{err}"
    );
    assert!(
        err.contains("everything the probe made is removed"),
        "{err}"
    );
    assert_eq!(names(&stage.0), Vec::<String>::new());

    // ended before its inner folder was made: the removal complains of it on standard error and has still removed all
    let mut device = Sh {
        faults: Faults {
            refused: Some("/unreadable && "),
            ..Faults::default()
        },
        ..Sh::default()
    };
    let err = probe(&stage.0).run(&mut device).unwrap_err();
    assert!(
        err.contains("everything the probe made is removed"),
        "{err}"
    );
    assert_eq!(names(&stage.0), Vec::<String>::new());
}

#[test]
fn a_status_that_is_lost_fails_every_refusal() {
    let stage = Scratch::new("status");
    let mut device = Sh {
        faults: Faults {
            status_lost: true,
            ..Faults::default()
        },
        ..Sh::default()
    };
    let answer = probe(&stage.0).run(&mut device).expect("probed");
    assert!(!answer.held);
    for name in [
        CaseName::ShortInput,
        CaseName::OtherSum,
        CaseName::MissingTarget,
    ] {
        assert_eq!(case(&answer, name).verdict, Verdict::Fails, "{answer:#?}");
    }
    assert!(
        answer
            .lines()
            .iter()
            .any(|l| l.starts_with("short-input: FAILS")),
        "{:#?}",
        answer.lines()
    );
}

/// A line on standard error after a script that went well is what a run would take for its sum: the write and the
/// read-back fail by it, and quote it.
#[test]
fn a_word_on_standard_error_fails_the_good_write_and_the_read_back() {
    let stage = Scratch::new("noise");
    let mut device = Sh {
        faults: Faults {
            noise: Some("4096+0 records in\n4096+0 records out\n"),
            ..Faults::default()
        },
        ..Sh::default()
    };
    let answer = probe(&stage.0).run(&mut device).expect("probed");
    assert!(!answer.held);
    for name in [CaseName::Write, CaseName::ReadBack] {
        let c = case(&answer, name);
        assert_eq!(c.verdict, Verdict::Fails, "{c:#?}");
        assert_eq!(c.status, Some(0));
        assert_eq!(c.stderr.lines, 2);
        assert_eq!(c.stderr.first, ["4096+0 records in", "4096+0 records out"]);
        let line = c.answer_line.as_ref().unwrap();
        assert_eq!(
            (line.text.as_str(), line.stream),
            ("4096+0 records out", Stream::Stderr)
        );
    }
    assert!(
        answer
            .lines()
            .iter()
            .any(|l| l.contains("standard error, 2 lines, the first: 4096+0 records in")),
        "{:#?}",
        answer.lines()
    );
}

/// A phone whose shell or `dd` does a construct of the script wrong does not pass the write.
#[test]
fn a_construct_done_wrong_fails_the_write() {
    for (tag, misread) in [
        ("seek", ("seek=${p%:*}", "seek=0")),
        ("skip", ("skip=${p%:*}", "skip=0")),
        ("count", ("count=${p#*:}", "count=4096")),
        ("fd3", ("echo PIECE >&3", "echo PIECE")),
    ] {
        let stage = Scratch::new(tag);
        let mut device = Sh {
            faults: Faults {
                misread: Some((misread.0.into(), misread.1.into())),
                ..Faults::default()
            },
            ..Sh::default()
        };
        let answer = probe(&stage.0).run(&mut device).expect("probed");
        let write = case(&answer, CaseName::Write);
        assert_eq!(write.verdict, Verdict::Fails, "{tag}: {write:#?}");
        assert!(!answer.held, "{tag}");
        assert_eq!(names(&stage.0), Vec::<String>::new(), "{tag}");
    }
}

#[test]
fn a_phone_no_longer_heard_leaves_the_later_cases_not_shown() {
    let stage = Scratch::new("unheard");
    let probe = probe(&stage.0);
    let clean = probe.run(&mut Sh::default()).expect("probed");
    let mut device = Sh {
        faults: Faults {
            unheard: Some(case(&clean, CaseName::Write).line.clone()),
            ..Faults::default()
        },
        ..Sh::default()
    };
    let answer = probe.run(&mut device).expect("an answer all the same");
    assert!(!answer.held);
    for before in &answer.cases[..3] {
        assert_eq!(before.verdict, Verdict::Holds, "{before:#?}");
    }
    assert_eq!(case(&answer, CaseName::Write).verdict, Verdict::NotShown);
    for after in &answer.cases[4..] {
        assert_eq!(after.verdict, Verdict::NotShown, "{after:#?}");
        assert_eq!(after.status, None);
        assert!(
            after.note.as_ref().unwrap().starts_with("not run:"),
            "{after:?}"
        );
    }
    assert!(!answer.sums_past_a_failed_dd);
    // the removal is tried all the same, and here it is heard
    assert_eq!(answer.left, None);
    assert_eq!(names(&stage.0), Vec::<String>::new());
}

/// adb passes a phone it lost on as a command that ended: with 255 where the link drops under a line, with its own
/// words where it reaches no device. A case that would hold by another status than 0 holds by neither.
#[test]
fn an_end_that_is_adbs_shows_nothing() {
    for (tag, part, name) in [
        ("drop-write", "ulimit -f", CaseName::WriteDdFails),
        ("drop-sum", "/unreadable bs=", CaseName::SumDdFails),
        ("drop-refusal", "/absent ] ||", CaseName::MissingTarget),
    ] {
        for (status, words) in [
            (255, ""),
            (1, "adb: device 'X' not found\n"),
            (1, "error: closed\n"),
        ] {
            let stage = Scratch::new(tag);
            let mut device = Sh {
                faults: Faults {
                    adb_ends: Some((part, status, words)),
                    ..Faults::default()
                },
                ..Sh::default()
            };
            let answer = probe(&stage.0).run(&mut device).expect("probed");
            let c = case(&answer, name);
            assert_eq!(c.verdict, Verdict::NotShown, "{tag} {status}: {c:#?}");
            assert_eq!(c.status, None);
            assert!(c.note.as_ref().unwrap().contains("adb"), "{c:#?}");
            assert!(!answer.held, "{tag}");
        }
    }
}

/// The case whose dd is to fail holds only where the limit is seen to have cut the write.
#[test]
fn a_failed_dd_is_shown_by_the_file_it_cut() {
    let stage = Scratch::new("cut-size");
    let cut = format!("wc -c < {}/image-install-probe/cut", stage.0.display());
    for (from, to, verdict) in [
        // the file does not hold the pieces the script said
        (cut.as_str(), "echo 5 #", Verdict::Fails),
        // a shell whose limit stops nothing
        ("ulimit -f 32768", "true", Verdict::NotShown),
    ] {
        let mut device = Sh {
            faults: Faults {
                misread: Some((from.into(), to.into())),
                ..Faults::default()
            },
            ..Sh::default()
        };
        let answer = probe(&stage.0).run(&mut device).expect("probed");
        let c = case(&answer, CaseName::WriteDdFails);
        assert_eq!(c.verdict, verdict, "{from}: {c:#?}");
        assert!(!answer.held, "{from}");
        assert_eq!(names(&stage.0), Vec::<String>::new(), "{from}");
    }
}

#[test]
fn what_cannot_be_removed_is_said() {
    let stage = Scratch::new("left");
    let mut device = Sh {
        faults: Faults {
            refused: Some("rm -f "),
            ..Faults::default()
        },
        ..Sh::default()
    };
    let answer = probe(&stage.0).run(&mut device).expect("probed");
    assert!(!answer.held);
    let left = answer.left.as_ref().expect("said");
    assert!(
        left.contains("image-install-probe") && left.contains("Read-only"),
        "{left}"
    );
    assert!(
        answer.lines().last().unwrap().starts_with("NOT removed: "),
        "{:#?}",
        answer.lines()
    );
}

#[test]
fn the_command_takes_a_declaration_and_nothing_that_names_a_target() {
    let dir = Scratch::new("cli");
    let file = dir.0.join("device.toml");
    std::fs::write(&file, declaration()).unwrap();
    let run = |args: &[&str]| {
        let out = Command::new(env!("CARGO_BIN_EXE_image-install"))
            .args(args)
            .env_remove("WALLEYE_SERIAL")
            .output()
            .unwrap();
        (
            out.status.code(),
            String::from_utf8(out.stdout).unwrap(),
            String::from_utf8(out.stderr).unwrap(),
        )
    };
    let file = file.to_str().unwrap();

    let (status, out, err) = run(&["probe", "now", "--device", file, "--dry-run"]);
    assert_eq!(status, Some(0), "{err}");
    assert!(out.contains("no partition is named"), "{out}");
    assert!(
        out.contains("adb -s $WALLEYE_SERIAL shell set -e; exec 3>&1; size=$(wc -c < /data/local/tmp/image-install-probe/staged)"),
        "{out}"
    );
    assert!(!out.contains("/dev/block"), "{out}");

    for (args, why) in [
        (vec!["probe", "--device", file], "needs the verb now"),
        (vec!["probe", "now"], "needs --device"),
        (vec!["probe", "now", "--device", file], "$WALLEYE_SERIAL"),
        (
            vec!["probe", "now", "--device", file, "--partition", "system_a"],
            "partition",
        ),
        (
            vec!["probe", "now", "--device", file, "--plan", "install.toml"],
            "plan",
        ),
        (
            vec!["probe", "now", "--device", file, "--dry-run", "--json"],
            "a dry run prints lines",
        ),
    ] {
        let (status, _, err) = run(&args);
        assert_ne!(status, Some(0), "{args:?}");
        assert!(err.contains(why), "{args:?}: {err}");
    }
}
