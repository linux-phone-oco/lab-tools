//! `image-install probe now`: the root script a write runs ([`crate::slot`]'s own functions, not a copy) run on the
//! phone against files the probe made itself, never a partition, so that the script is shown on that Android - its
//! shell, its tools, adb's way there - before it first writes storage. The phone is reached as a write reaches it
//! (Android answering, adbd root), the script sent as a write sends it and its sum read as a write reads it.

use crate::device::pieces_done;
use crate::install::{Apart, Device, FromAndroid};
use crate::install_tables;
use crate::slot::{self, argv, Android, BLOCK, PIECE_BLOCKS};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::path::PathBuf;

/// The folder the probe makes in the declared stage folder: every file it makes and every path its scripts name is in
/// it.
pub const FOLDER: &str = "image-install-probe";
/// The image: two whole pieces and a short last one of an odd count of blocks (36 MiB and 4 KiB).
const IMAGE_BLOCKS: u64 = 2 * PIECE_BLOCKS + PIECE_BLOCKS / 4 + 1;
/// What the target holds past the image before the write, 1 MiB: what a partition holds past a shorter image.
const TAIL_BLOCKS: u64 = 256;
/// `ulimit -f` before the script of the case whose dd fails: 16 MiB where a shell counts blocks of 512 bytes and
/// 32 MiB where it counts 1024, so that a later piece of the three fails either way.
const FILE_LIMIT: u64 = 32768;
/// How a run picks the line it takes for the sum, said in the answer (`slot::sum_said` of [`Apart::joined`]).
const ANSWER_LINE_RULE: &str = "the last line, trimmed, of standard output followed by standard error: a line on standard error after a script that went well is taken for the sum, and the step fails";
/// The lines of standard error an answer quotes.
const QUOTED: usize = 5;
/// What a line that made a folder says, and one that removed the probe's: a status alone is not believed, for adb
/// without the shell protocol ends every command with 0 (AOSP adb, client/commandline.cpp, `read_and_dump`).
const MADE: &str = "probe-made";
const REMOVED: &str = "probe-removed";

/// What the script does beyond one `dd` of a whole image: a case exercises it where the case could not hold if the
/// phone's shell or `dd` did it wrong.
#[derive(Serialize, schemars::JsonSchema, Clone, Copy, PartialEq, Eq, Debug)]
#[schemars(rename = "ProbeConstruct")]
pub enum Construct {
    /// The loop over the pieces, FIRST:COUNT words.
    #[serde(rename = "for p in FIRST:COUNT")]
    PieceLoop,
    /// A piece's first block.
    #[serde(rename = "${p%:*}")]
    PieceFirst,
    /// A piece's count of blocks.
    #[serde(rename = "${p#*:}")]
    PieceCount,
    /// `dd` reads from a piece's first block.
    #[serde(rename = "dd skip=")]
    DdSkip,
    /// `dd` writes at a piece's first block.
    #[serde(rename = "dd seek=")]
    DdSeek,
    /// `exec 3>&1` and `echo PIECE >&3`, heard from a loop whose output is a pipe's, inside `$( )` too.
    #[serde(rename = "echo PIECE >&3")]
    Descriptor3,
}

impl Construct {
    /// Where the loop sums what it reads.
    const SUMMED: [Construct; 5] = [
        Construct::PieceLoop,
        Construct::PieceFirst,
        Construct::PieceCount,
        Construct::DdSkip,
        Construct::Descriptor3,
    ];
    const ALL: [Construct; 6] = [
        Construct::PieceLoop,
        Construct::PieceFirst,
        Construct::PieceCount,
        Construct::DdSkip,
        Construct::DdSeek,
        Construct::Descriptor3,
    ];

    fn word(self) -> String {
        serde_json::to_value(self)
            .ok()
            .and_then(|v| v.as_str().map(String::from))
            .unwrap_or_default()
    }
}

/// A stream of a command.
#[derive(Serialize, schemars::JsonSchema, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "kebab-case")]
#[schemars(rename = "ProbeStream")]
pub enum Stream {
    Stdout,
    Stderr,
}

/// The line a run would take for the sum of this script.
#[derive(Serialize, schemars::JsonSchema, Clone, PartialEq, Eq, Debug)]
#[serde(deny_unknown_fields)]
#[schemars(rename = "ProbeAnswerLine")]
pub struct AnswerLine {
    pub text: String,
    /// The stream it came on: standard error whenever that holds anything, for it follows standard output.
    pub stream: Stream,
}

/// What came on standard error.
#[derive(Serialize, schemars::JsonSchema, Clone, Default, PartialEq, Eq, Debug)]
#[serde(deny_unknown_fields)]
#[schemars(rename = "ProbeStandardError")]
pub struct StandardError {
    pub lines: u64,
    /// The first of them, as they came (a byte that is no text shown as U+FFFD).
    pub first: Vec<String>,
}

impl StandardError {
    fn of(bytes: &[u8]) -> StandardError {
        let text = String::from_utf8_lossy(bytes);
        StandardError {
            lines: text.lines().count() as u64,
            first: text.lines().take(QUOTED).map(String::from).collect(),
        }
    }
}

/// What one case shows, by its name.
#[derive(Serialize, schemars::JsonSchema, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "kebab-case")]
#[schemars(rename = "ProbeCaseName")]
pub enum CaseName {
    ShortInput,
    OtherSum,
    MissingTarget,
    Write,
    BytesPastTheImage,
    ReadBack,
    WriteDdFails,
    SumDdFails,
}

impl CaseName {
    pub fn word(self) -> &'static str {
        match self {
            CaseName::ShortInput => "short-input",
            CaseName::OtherSum => "other-sum",
            CaseName::MissingTarget => "missing-target",
            CaseName::Write => "write",
            CaseName::BytesPastTheImage => "bytes-past-the-image",
            CaseName::ReadBack => "read-back",
            CaseName::WriteDdFails => "write-dd-fails",
            CaseName::SumDdFails => "sum-dd-fails",
        }
    }

    fn shows(self) -> &'static str {
        match self {
            CaseName::ShortInput => {
                "a staged copy shorter than the image is refused before anything is written"
            }
            CaseName::OtherSum => {
                "a staged copy whose sha256 is not the image's is refused before anything is written"
            }
            CaseName::MissingTarget => {
                "a node that is not there is refused, and nothing is made in its place"
            }
            CaseName::Write => {
                "the write's script writes in pieces, each said on descriptor 3, says the sha256 of what the target then holds over the image's length as its answer line, and nothing on standard error"
            }
            CaseName::BytesPastTheImage => {
                "every piece is where it belongs, the bytes past the image's length are as they were and the target keeps its length"
            }
            CaseName::ReadBack => {
                "the read-back script alone says the same sum, and nothing on standard error"
            }
            CaseName::WriteDdFails => {
                "a dd of the write that fails part way ends the script, which says no sum (the failure is made by `ulimit -f` before the script)"
            }
            CaseName::SumDdFails => {
                "what the script says where a dd it sums by reads nothing (the read-back of a folder): never the image's sum"
            }
        }
    }
}

/// What the device did in a case, held to what the case shows.
#[derive(Serialize, schemars::JsonSchema, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "kebab-case")]
#[schemars(rename = "ProbeVerdict")]
pub enum Verdict {
    /// It did what the case shows.
    Holds,
    /// It did otherwise.
    Fails,
    /// The case did not come about on this device, or was not run: nothing is known by it.
    NotShown,
}

/// One case as it ran.
#[derive(Serialize, schemars::JsonSchema, Clone, Debug)]
#[serde(deny_unknown_fields)]
#[schemars(rename = "ProbeCase")]
pub struct CaseResult {
    pub case: CaseName,
    pub shows: String,
    pub verdict: Verdict,
    /// The line Android's root shell was given.
    pub line: String,
    /// The line's exit status; null where it was not run or not heard.
    pub status: Option<i32>,
    /// The pieces it said done on descriptor 3, counted on standard output as a run counts them.
    pub pieces: u64,
    /// What this case shows of the script's constructs where it holds.
    pub exercises: Vec<Construct>,
    /// What it printed besides its pieces (standard output, then standard error).
    pub said: String,
    pub stderr: StandardError,
    /// Null where the line was not run or not heard.
    pub answer_line: Option<AnswerLine>,
    /// Why the verdict is what it is, where the line's words do not say it.
    pub note: Option<String>,
}

/// The probe's answer (`schema/probe.schema.json`).
#[derive(Serialize, schemars::JsonSchema, Clone, Debug)]
#[serde(deny_unknown_fields)]
#[schemars(rename = "ProbeAnswer")]
pub struct Answer {
    #[serde(rename = "$schema")]
    pub schema: String,
    pub device: String,
    /// Every case holds and nothing the probe made is left.
    pub held: bool,
    /// The folder the probe made on the device.
    pub folder: String,
    pub image_bytes: u64,
    pub image_sha256: String,
    /// How a run picks its answer line from what a script said.
    pub answer_line_rule: String,
    /// The script, given a dd that fails while it sums, was shown to end with status 0 and to say a sum all the same:
    /// a write is then refused only because that sum is not the image's. False: not shown (see case `sum-dd-fails`).
    pub sums_past_a_failed_dd: bool,
    pub cases: Vec<CaseResult>,
    /// What the probe could not remove, and why; null where nothing of it is left.
    pub left: Option<String>,
}

impl Answer {
    pub fn json(&self) -> String {
        let mut text = serde_json::to_string_pretty(self).expect("an answer is JSON");
        text.push('\n');
        text
    }

    /// The answer as plain lines.
    pub fn lines(&self) -> Vec<String> {
        let mut out = vec![format!(
            "probe of {}: the write's own script on files in {}, an image of {} bytes (sha256 {})",
            self.device, self.folder, self.image_bytes, self.image_sha256
        )];
        for c in &self.cases {
            let verdict = match c.verdict {
                Verdict::Holds => "holds",
                Verdict::Fails => "FAILS",
                Verdict::NotShown => "NOT SHOWN",
            };
            let status = c
                .status
                .map_or("not heard".into(), |s| format!("status {s}"));
            out.push(format!(
                "{}: {verdict} - {status}, {} pieces: {}",
                c.case.word(),
                c.pieces,
                c.shows
            ));
            if !c.exercises.is_empty() {
                let shown: Vec<String> = c.exercises.iter().map(|e| e.word()).collect();
                out.push(format!("  exercises: {}", shown.join(", ")));
            }
            if let Some(note) = &c.note {
                out.push(format!("  {note}"));
            }
            if c.stderr.lines != 0 {
                out.push(format!(
                    "  standard error, {} lines, the first: {}",
                    c.stderr.lines,
                    c.stderr.first.join(" | ")
                ));
            }
            if c.verdict != Verdict::Holds && !c.said.is_empty() {
                out.push(format!("  it said: {}", c.said.replace('\n', " | ")));
            }
        }
        out.push(format!("a run's answer line is {}", self.answer_line_rule));
        out.push(if self.sums_past_a_failed_dd {
            "the script SUMS PAST A FAILED DD: status 0 and a sum of what was read; a write is refused only by comparing that sum".into()
        } else {
            "whether the script sums past a failed dd: not shown".into()
        });
        out.push(match &self.left {
            None => "removed: everything the probe made".into(),
            Some(left) => format!("NOT removed: {left}"),
        });
        out
    }
}

/// The probe's own folder. Its one way in is a declared stage folder, and the only paths it gives are of its own
/// files: no argument points a script anywhere else.
struct Folder {
    stage: String,
    path: String,
}

/// A name in the probe's folder.
#[derive(Clone, Copy)]
enum Name {
    /// The staged copy of the image, as a write stages one.
    Staged,
    /// The file written in the partition's place.
    Target,
    /// A staged copy one block long.
    Short,
    /// The file the write whose dd fails goes to.
    Cut,
    /// No file: what a node that is not there is.
    Absent,
    /// A folder, which a dd opens and cannot read.
    Unreadable,
}

impl Name {
    const FILES: [Name; 5] = [
        Name::Staged,
        Name::Target,
        Name::Short,
        Name::Cut,
        Name::Absent,
    ];

    fn word(self) -> &'static str {
        match self {
            Name::Staged => "staged",
            Name::Target => "target",
            Name::Short => "short",
            Name::Cut => "cut",
            Name::Absent => "absent",
            Name::Unreadable => "unreadable",
        }
    }
}

/// Refuses a folder where a name is no plain file: under /dev, /proc, /sys or /config, or the root itself.
fn holds_files(folder: &str) -> Result<(), String> {
    match folder.split('/').find(|part| !matches!(*part, "" | ".")) {
        Some(top @ ("dev" | "proc" | "sys" | "config")) => Err(format!(
            "it lies under /{top}, where a name is a device or the kernel's own"
        )),
        Some(_) => Ok(()),
        None => Err("it is the root folder".into()),
    }
}

/// What the device resolved the stage folder to, held to the rules of a declared one: the whole answer is that path,
/// so a warning or a tool's complaint beside it is none.
fn resolved_holds_files(answer: &str) -> Result<(), String> {
    slot::plain_path(answer).and_then(|()| holds_files(answer))
}

/// A name the host's shell reads as a variable's: it is printed in a line a person is told to run.
fn variable(name: &str) -> Result<(), String> {
    let word = |c: char| c.is_ascii_alphanumeric() || c == '_';
    if name.chars().all(word) && name.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_') {
        Ok(())
    } else {
        Err(format!(
            "[device] serial_env = {name:?}: it is not a variable's name (letters, digits and _, no digit first)"
        ))
    }
}

/// Why a command's end is adb's and not the line's: adb ends with 255 where the link drops under a line (AOSP adb,
/// client/commandline.cpp, `read_and_dump_protocol`: "OpenSSH returns 255 on unexpected disconnection"), and says its
/// own words on standard error, with another status than 0, where it reaches no device. Neither says what the line did.
fn lost(status: i32, err: &[u8]) -> Option<String> {
    let said = String::from_utf8_lossy(err);
    let own = said
        .lines()
        .find(|l| l.starts_with("adb: ") || l.starts_with("error: "));
    match (status, own) {
        (0, _) => None,
        (255, _) => Some("adb lost the device under the line (status 255)".into()),
        (status, _) if status < 0 => Some("adb was ended by a signal".into()),
        (status, Some(own)) => Some(format!("adb said {own:?} and ended with status {status}")),
        _ => None,
    }
}

impl Folder {
    fn in_stage(stage: &str) -> Result<Folder, String> {
        slot::plain_path(stage)
            .and_then(|()| holds_files(stage))
            .map_err(|why| format!("[install.android] stage = {stage:?}: {why}"))?;
        Ok(Folder {
            stage: stage.into(),
            path: format!("{}/{FOLDER}", stage.trim_end_matches('/')),
        })
    }

    fn file(&self, name: Name) -> String {
        format!("{}/{}", self.path, name.word())
    }

    fn resolve_line(&self) -> String {
        format!("readlink -f {}", self.stage)
    }

    /// Fails where anything is at that name, a link too: the probe works only in a folder it has just made. It says
    /// `made` only then, as an adb that passes no status on still carries the word.
    fn make_line(&self) -> String {
        format!("mkdir -m 700 {} && echo {MADE}", self.path)
    }

    fn unreadable_line(&self) -> String {
        format!("mkdir {} && echo {MADE}", self.file(Name::Unreadable))
    }

    /// Each name the probe gives, removed one by one and the folder after: nothing else is removed, and what is
    /// left is listed.
    fn remove_line(&self) -> String {
        let files = Name::FILES.map(|n| self.file(n)).join(" ");
        let (inner, path) = (self.file(Name::Unreadable), &self.path);
        format!(
            "rm -f {files}; rmdir {inner}; rmdir {path}; if [ -e {path} ] || [ -h {path} ]; then ls -A {path}; exit 1; fi; echo {REMOVED}"
        )
    }
}

/// `blocks` blocks of bytes of their own, each word by its place and `seed` (splitmix64): a piece read from or written
/// to the wrong place changes the sum.
fn content(seed: u64, blocks: u64) -> Vec<u8> {
    (0..blocks * BLOCK / 8)
        .flat_map(|word| {
            let mut x = (seed << 56 ^ word).wrapping_add(0x9e37_79b9_7f4a_7c15);
            x = (x ^ (x >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
            x = (x ^ (x >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
            (x ^ (x >> 31)).to_le_bytes()
        })
        .collect()
}

fn sha256(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// What this host sends and what it knows of it: the image and what the target holds before the write. The sums the
/// device must say are counted here, never taken from the device.
struct Input {
    image: Vec<u8>,
    before: Vec<u8>,
    image_sum: String,
    before_sum: String,
    /// The target once written: the image, then what it held past the image's length.
    written_sum: String,
}

impl Input {
    fn made() -> Input {
        let image = content(1, IMAGE_BLOCKS);
        let before = content(2, IMAGE_BLOCKS + TAIL_BLOCKS);
        let written = [&image[..], &before[image.len()..]].concat();
        Input {
            image_sum: sha256(&image),
            before_sum: sha256(&before),
            written_sum: sha256(&written),
            image,
            before,
        }
    }

    /// The files sent, each by its name on the device.
    fn files(&self) -> [(Name, &[u8]); 3] {
        [
            (Name::Staged, &self.image),
            (Name::Target, &self.before),
            (Name::Short, &self.image[..BLOCK as usize]),
        ]
    }
}

/// The host's own folder of the files sent, removed with them however the probe ends.
struct HostFiles(PathBuf);

impl HostFiles {
    fn made() -> Result<HostFiles, String> {
        let moment = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        let dir = std::env::temp_dir().join(format!("{FOLDER}-{}-{moment}", std::process::id()));
        std::fs::create_dir(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        Ok(HostFiles(dir))
    }

    fn write(&self, name: Name, bytes: &[u8]) -> Result<String, String> {
        let file = self.0.join(name.word());
        std::fs::write(&file, bytes).map_err(|e| format!("{}: {e}", file.display()))?;
        Ok(file.display().to_string())
    }
}

impl Drop for HostFiles {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// What a case's line must do.
enum Expect {
    /// End with another status than 0, saying these words, after this many pieces.
    Refused { words: &'static str, pieces: u64 },
    /// End with status 0 after this many pieces, its last line the image's sum.
    ImageSum { pieces: u64 },
    /// End with status 0, its first word this sum (`sha256sum`).
    Sum(String),
    /// End with another status inside the write, which a failed dd stops, and say no sum.
    WriteStops,
    /// End with status 0 and a sum that is not the image's.
    OtherThanTheImages,
}

/// What a line said after a case's own must say first.
enum After {
    /// This word.
    Says(String),
    /// Where the case holds by its own line: the count of bytes of the pieces its write said done.
    BytesOfThePiecesWritten,
}

/// One case: its line, what it must do, and what must be so on the device after it.
struct Case {
    name: CaseName,
    line: String,
    expect: Expect,
    exercises: &'static [Construct],
    /// A line said after the case's own, and what it must say.
    then: Option<(String, After)>,
}

/// The cases in their order: the refusals on the target as it was sent, then the write, what it left, and the dd that
/// fails. Every script is [`slot::write_script`]'s or [`slot::read_back_script`]'s, given a node of the probe's own.
fn cases(folder: &Folder, input: &Input) -> Vec<Case> {
    let (staged, target) = (folder.file(Name::Staged), folder.file(Name::Target));
    let (short, cut) = (folder.file(Name::Short), folder.file(Name::Cut));
    let absent = folder.file(Name::Absent);
    let image = input.image_sum.as_str();
    let pieces = IMAGE_BLOCKS.div_ceil(PIECE_BLOCKS);
    let write =
        |node: &str, staged: &str, sum: &str| slot::write_script(node, staged, sum, IMAGE_BLOCKS);
    let untouched = || {
        Some((
            format!("sha256sum {target}"),
            After::Says(input.before_sum.clone()),
        ))
    };
    let case = |name, line, expect, then| Case {
        name,
        line,
        expect,
        exercises: match name {
            CaseName::MissingTarget | CaseName::ReadBack => &Construct::SUMMED,
            CaseName::Write => &Construct::ALL,
            CaseName::BytesPastTheImage => &[Construct::DdSeek],
            _ => &[],
        },
        then,
    };
    vec![
        case(
            CaseName::ShortInput,
            write(&target, &short, image),
            Expect::Refused {
                words: "bytes, not the image's",
                pieces: 0,
            },
            untouched(),
        ),
        case(
            CaseName::OtherSum,
            write(&target, &staged, &input.before_sum),
            Expect::Refused {
                words: "the staged image is not the image's sha256",
                pieces,
            },
            untouched(),
        ),
        case(
            CaseName::MissingTarget,
            write(&absent, &staged, image),
            Expect::Refused {
                words: "no partition node",
                pieces,
            },
            Some((
                format!("[ -e {absent} ] && echo made || echo none"),
                After::Says("none".into()),
            )),
        ),
        case(
            CaseName::Write,
            write(&target, &staged, image),
            Expect::ImageSum { pieces: 3 * pieces },
            None,
        ),
        case(
            CaseName::BytesPastTheImage,
            format!("sha256sum {target}"),
            Expect::Sum(input.written_sum.clone()),
            None,
        ),
        case(
            CaseName::ReadBack,
            slot::read_back_script(&target, IMAGE_BLOCKS),
            Expect::ImageSum { pieces },
            None,
        ),
        case(
            CaseName::WriteDdFails,
            // an empty file of its own: a script that went on past the failed dd would not say the image's sum
            format!(
                ": > {cut}; ulimit -f {FILE_LIMIT}; {}",
                write(&cut, &staged, image)
            ),
            Expect::WriteStops,
            Some((format!("wc -c < {cut}"), After::BytesOfThePiecesWritten)),
        ),
        case(
            CaseName::SumDdFails,
            slot::read_back_script(&folder.file(Name::Unreadable), IMAGE_BLOCKS),
            Expect::OtherThanTheImages,
            None,
        ),
    ]
}

/// What a case's line said.
struct Heard {
    status: i32,
    pieces: u64,
    /// Without the lines of its pieces.
    said: String,
    stderr: StandardError,
    /// The sum as a write reads it: empty where the run would keep nothing of bytes that are no text.
    sum: String,
    /// The stream that sum's line came on.
    sum_on: Stream,
}

impl Heard {
    fn of(apart: Apart) -> Heard {
        let status = apart.status;
        let pieces = pieces_done(&apart.out);
        let stderr = StandardError::of(&apart.err);
        let sum_on = if apart.err.is_empty() {
            Stream::Stdout
        } else {
            Stream::Stderr
        };
        let shell = apart.joined();
        let said = shell
            .shown()
            .lines()
            .filter(|l| l.trim() != "PIECE")
            .collect::<Vec<_>>()
            .join("\n")
            .trim()
            .to_string();
        let sum = shell
            .kept()
            .map(|text| slot::sum_said(&text).to_string())
            .unwrap_or_default();
        Heard {
            status,
            pieces,
            said,
            stderr,
            sum,
            sum_on,
        }
    }

    fn says_a_sum(&self) -> bool {
        slot::sha256_word(&self.sum).is_ok()
    }
}

/// The verdict on what a case's line did, and why where its words do not say it.
fn judge(expect: &Expect, heard: &Heard, image_sum: &str) -> (Verdict, Option<String>) {
    let (status, pieces) = (heard.status, heard.pieces);
    let fails = |why: String| (Verdict::Fails, Some(why));
    let holds = (Verdict::Holds, None);
    match expect {
        Expect::Refused {
            words,
            pieces: want,
        } => {
            if status == 0 {
                fails("it ended with status 0: not refused".into())
            } else if !heard.said.contains(words) {
                fails(format!("it did not say {words:?}"))
            } else if pieces != *want {
                fails(format!("{want} pieces are said before this refusal"))
            } else {
                holds
            }
        }
        Expect::ImageSum { pieces: want } => {
            if status != 0 {
                fails("it did not end with status 0".into())
            } else if heard.stderr.lines != 0 {
                fails(format!(
                    "{} lines came on standard error: a write would take the last of them for the sum and fail",
                    heard.stderr.lines
                ))
            } else if heard.sum != image_sum {
                fails(format!(
                    "its last line is {:?}, not the image's sha256: a write would be refused",
                    heard.sum
                ))
            } else if pieces != *want {
                fails(format!(
                    "{want} pieces are to be said: a write waits by them"
                ))
            } else {
                holds
            }
        }
        Expect::Sum(want) => {
            let first = heard.said.split_whitespace().next().unwrap_or("");
            if status == 0 && first == want {
                holds
            } else {
                fails(format!("the file's sha256 is to be {want}"))
            }
        }
        Expect::WriteStops => {
            let of_the_staged = IMAGE_BLOCKS.div_ceil(PIECE_BLOCKS);
            if status == 0 && heard.sum == image_sum {
                (
                    Verdict::NotShown,
                    Some("the limit stopped no dd: the write went through".into()),
                )
            } else if pieces <= of_the_staged {
                (
                    Verdict::NotShown,
                    Some("the script did not get into its write".into()),
                )
            } else if status != 0 && pieces < 2 * of_the_staged && !heard.says_a_sum() {
                (
                    Verdict::Holds,
                    Some("it stopped at the failed dd and said no sum".into()),
                )
            } else {
                fails("the script went on past a failed dd of its write".into())
            }
        }
        Expect::OtherThanTheImages => {
            if heard.sum == image_sum {
                fails("it said the image's sum though its dd read nothing".into())
            } else if status == 0 && heard.says_a_sum() {
                (
                    Verdict::Holds,
                    Some(format!(
                        "status 0 and the sum {} of what dd did read: the script does not stop at a dd that fails inside a sum; a write is refused only because that sum is not the image's",
                        heard.sum
                    )),
                )
            } else {
                (
                    Verdict::NotShown,
                    Some(format!(
                        "it ended with status {status} and said no sum: what its dd did is not known"
                    )),
                )
            }
        }
    }
}

/// A probe of one device: what its declaration says of its Android, and its stage folder's probe folder.
pub struct Probe {
    device: String,
    /// The variable that holds the device's serial.
    pub serial_env: String,
    android: Android,
    from_android: FromAndroid,
    folder: Folder,
}

impl Probe {
    /// The probe a declaration (device.toml) allows: its stage folder and its way to Android, nothing else of it.
    pub fn of(declaration: &str) -> Result<Probe, String> {
        let declared = install_tables::check(declaration)?;
        let install = declared
            .install
            .ok_or("the declaration has no [install] table")?;
        let android = install
            .android
            .ok_or("probe needs [install.android] (the stage folder and the waits)")?;
        let from_android = install.from_android.ok_or(
            "probe needs [install.from_android] (the command that ends with status 0 while the phone answers in Android)",
        )?;
        if android.wait == 0 || android.write_wait == 0 || android.stall_wait == 0 {
            return Err(
                "[install.android] wait, write_wait and stall_wait are at least 1 second".into(),
            );
        }
        let serial_env = crate::plan::serial_env_of(&declared.device);
        variable(&serial_env)?;
        Ok(Probe {
            serial_env,
            device: declared.device.codename,
            folder: Folder::in_stage(&android.stage)?,
            android,
            from_android,
        })
    }

    /// The probe as its dry run says it: each line it would give the device, in order. Nothing is asked of it.
    pub fn said(&self) -> Vec<String> {
        let serial = format!("${}", self.serial_env);
        let say = |argv: Vec<String>| argv.join(" ").replace("{serial}", &serial);
        let shell = |line: &str| say(argv::android_shell(line));
        let input = Input::made();
        let folder = &self.folder;
        let a_try = self
            .from_android
            .probe_wait
            .map_or(String::new(), |s| format!(", a try up to {s} s"));
        let mut out = vec![
            format!(
                "probe of {}: the write's own script on files in {} that the probe makes and removes; no partition is named",
                self.device, folder.path
            ),
            format!(
                "Android reached as a write reaches it: `{}` (waited {} s{a_try}), `{}` (adbd restarts as root and stays so), `{}`, `{}` says 0",
                say(self.from_android.probe.clone()),
                self.android.wait,
                say(argv::android_root()),
                say(argv::android_waited_for()),
                shell("id -u"),
            ),
            format!(
                "`{}` says one path, under no /dev, /proc, /sys or /config",
                shell(&folder.resolve_line())
            ),
            format!(
                "`{}` (where anything is there already the probe stops and removes nothing), `{}`",
                shell(&folder.make_line()),
                shell(&folder.unreadable_line())
            ),
        ];
        for (name, bytes) in input.files() {
            out.push(format!(
                "`{}` ({} bytes the probe makes)",
                say(argv::stage("HOST-FILE", &folder.file(name))),
                bytes.len()
            ));
        }
        for case in cases(folder, &input) {
            out.push(format!(
                "{} ({}): `{}`",
                case.name.word(),
                case.name.shows(),
                shell(&case.line)
            ));
            if let Some((line, after)) = &case.then {
                let says = match after {
                    After::Says(word) => word,
                    After::BytesOfThePiecesWritten => "the bytes of the pieces its write said done",
                };
                out.push(format!("then `{}` says {says}", shell(line)));
            }
        }
        out.push(format!("removed: `{}`", shell(&folder.remove_line())));
        out
    }

    /// The probe, step by step. Err where nothing was probed (the phone not reached, the folder not made, the files
    /// not sent); once the folder is made it is removed however the probe goes.
    pub fn run(&self, device: &mut dyn Device) -> Result<Answer, String> {
        let input = Input::made();
        let host = HostFiles::made()?;
        slot::root_in_android(&self.from_android, self.android.wait, device)?;
        self.stage_holds_files(device)?;
        self.folder_made(device)?;
        let cases = self
            .files_sent(&input, &host, device)
            .map(|()| self.cases_run(&input, device));
        let left = self.removed(device);
        match cases {
            Ok(cases) => Ok(self.answer(&input, cases, left)),
            Err(why) => Err(match left {
                None => format!("{why}; everything the probe made is removed"),
                Some(left) => format!("{why}; NOT removed: {left}"),
            }),
        }
    }

    /// The device's words for `line`, which must end with status 0, within the seconds a piece may stand still.
    fn asked(&self, line: &str, device: &mut dyn Device) -> Result<String, String> {
        slot::asked(device, &argv::android_shell(line), self.android.stall_wait)
    }

    /// `line` done: it ends with status 0 and says `word` on a line of its own, among whatever else its tools say
    /// (standard error follows standard output).
    fn done(&self, line: &str, word: &str, device: &mut dyn Device) -> Result<(), String> {
        let said = self.asked(line, device)?;
        if said.lines().any(|l| l.trim() == word) {
            Ok(())
        } else {
            Err(format!(
                "`{line}` did not say {word:?}, whatever its status: {}",
                said.trim()
            ))
        }
    }

    /// The stage folder as the device resolves it, a link followed, is one where a name is a plain file.
    fn stage_holds_files(&self, device: &mut dyn Device) -> Result<(), String> {
        let resolved = self.asked(&self.folder.resolve_line(), device)?;
        let resolved = resolved.trim();
        resolved_holds_files(resolved).map_err(|why| {
            format!(
                "the stage folder {} is {resolved:?} on the device: {why}; nothing is made",
                self.folder.stage
            )
        })
    }

    fn folder_made(&self, device: &mut dyn Device) -> Result<(), String> {
        self.done(&self.folder.make_line(), MADE, device)
            .map_err(|why| {
                // the line holds no quote (a stage folder is letters, digits and _ - . /), so it pastes whole
                format!(
                    "the probe's folder was not made, and nothing is removed: {why}. If {} is left from an earlier probe, look at it, then run `adb -s \"${var}\" root` (the folder is root's) and `adb -s \"${var}\" shell '{}'`",
                    self.folder.path,
                    self.folder.remove_line(),
                    var = self.serial_env,
                )
            })
    }

    /// The files sent as a write sends its staged copy.
    fn files_sent(
        &self,
        input: &Input,
        host: &HostFiles,
        device: &mut dyn Device,
    ) -> Result<(), String> {
        self.done(&self.folder.unreadable_line(), MADE, device)?;
        for (name, bytes) in input.files() {
            let file = host.write(name, bytes)?;
            let to = self.folder.file(name);
            let sent = device.said(&argv::stage(&file, &to), self.android.write_wait)?;
            if sent.status != 0 {
                return Err(format!(
                    "{to} was not sent (status {}): {}",
                    sent.status,
                    sent.shown().trim()
                ));
            }
        }
        Ok(())
    }

    /// Every case in its order. A device that is not heard ends them: the rest are not run.
    fn cases_run(&self, input: &Input, device: &mut dyn Device) -> Vec<CaseResult> {
        let mut unheard: Option<String> = None;
        cases(&self.folder, input)
            .into_iter()
            .map(|case| {
                let not_run = |case: Case, why: String| CaseResult {
                    case: case.name,
                    shows: case.name.shows().into(),
                    verdict: Verdict::NotShown,
                    line: case.line,
                    status: None,
                    pieces: 0,
                    exercises: case.exercises.to_vec(),
                    said: String::new(),
                    stderr: StandardError::default(),
                    answer_line: None,
                    note: Some(why),
                };
                if let Some(why) = &unheard {
                    return not_run(case, format!("not run: {why}"));
                }
                match self.case_run(&case, &input.image_sum, device) {
                    Ok(result) => result,
                    Err(why) => {
                        unheard = Some(format!("the device was not heard in {}", case.name.word()));
                        not_run(case, why)
                    }
                }
            })
            .collect()
    }

    /// What the device said to a case's line. Err where it is not the line's own end that is heard.
    fn line_heard(&self, line: &str, device: &mut dyn Device) -> Result<Apart, String> {
        // the run's `said_moving` is this with the two streams joined
        let apart = device.said_apart(&argv::android_shell(line), self.android.stall_wait)?;
        match lost(apart.status, &apart.err) {
            Some(why) => Err(why),
            None => Ok(apart),
        }
    }

    /// One case: its line sent as a write sends its script, and held to what the case shows.
    fn case_run(
        &self,
        case: &Case,
        image_sum: &str,
        device: &mut dyn Device,
    ) -> Result<CaseResult, String> {
        let heard = Heard::of(self.line_heard(&case.line, device)?);
        let (mut verdict, mut note) = judge(&case.expect, &heard, image_sum);
        if let Some((line, after)) = &case.then {
            let want = match after {
                After::Says(word) => Some(word.clone()),
                After::BytesOfThePiecesWritten => (verdict == Verdict::Holds).then(|| {
                    let written = heard.pieces - IMAGE_BLOCKS.div_ceil(PIECE_BLOCKS);
                    (written * PIECE_BLOCKS * BLOCK).to_string()
                }),
            };
            if let Some(want) = want {
                let said = self.line_heard(line, device)?.joined();
                let said = said.shown();
                if said.split_whitespace().next() != Some(&want) {
                    verdict = Verdict::Fails;
                    note = Some(format!(
                        "after it `{line}` said {:?}, not {want}",
                        said.trim()
                    ));
                }
            }
        }
        Ok(CaseResult {
            case: case.name,
            shows: case.name.shows().into(),
            verdict,
            line: case.line.clone(),
            status: Some(heard.status),
            pieces: heard.pieces,
            exercises: case.exercises.to_vec(),
            said: heard.said,
            stderr: heard.stderr,
            answer_line: Some(AnswerLine {
                text: heard.sum,
                stream: heard.sum_on,
            }),
            note,
        })
    }

    /// The probe's files and folder removed: what is left, if anything, and why.
    fn removed(&self, device: &mut dyn Device) -> Option<String> {
        let why = self
            .done(&self.folder.remove_line(), REMOVED, device)
            .err()?;
        Some(format!("{} ({why})", self.folder.path))
    }

    fn answer(&self, input: &Input, cases: Vec<CaseResult>, left: Option<String>) -> Answer {
        // that case holds by nothing else than status 0 and another sum
        let sums_past_a_failed_dd = cases
            .iter()
            .any(|c| c.case == CaseName::SumDdFails && c.verdict == Verdict::Holds);
        Answer {
            schema: crate::schema::PROBE_SCHEMA_URL.into(),
            device: self.device.clone(),
            held: left.is_none() && cases.iter().all(|c| c.verdict == Verdict::Holds),
            folder: self.folder.path.clone(),
            image_bytes: input.image.len() as u64,
            image_sha256: input.image_sum.clone(),
            answer_line_rule: ANSWER_LINE_RULE.into(),
            sums_past_a_failed_dd,
            cases,
            left,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder() -> Folder {
        Folder::in_stage("/data/local/tmp/").expect("a stage folder")
    }

    /// Exactly the script a write runs, from the same functions: the node alone is the probe's.
    #[test]
    fn each_script_of_a_case_is_the_writes_own() {
        let (folder, input) = (folder(), Input::made());
        let at = |n| folder.file(n);
        let write = |node: Name, staged: Name, sum: &str| {
            slot::write_script(&at(node), &at(staged), sum, IMAGE_BLOCKS)
        };
        let lines: Vec<(CaseName, String)> = cases(&folder, &input)
            .into_iter()
            .map(|c| (c.name, c.line))
            .collect();
        let line = |name| &lines.iter().find(|(n, _)| *n == name).expect("a case").1;
        let image = input.image_sum.as_str();
        assert_eq!(
            *line(CaseName::Write),
            write(Name::Target, Name::Staged, image)
        );
        assert_eq!(
            *line(CaseName::ShortInput),
            write(Name::Target, Name::Short, image)
        );
        assert_eq!(
            *line(CaseName::ReadBack),
            slot::read_back_script(&at(Name::Target), IMAGE_BLOCKS)
        );
        assert!(line(CaseName::WriteDdFails).ends_with(&write(Name::Cut, Name::Staged, image)));
        // every path any line names is in the probe's folder
        for (name, line) in &lines {
            assert!(!line.contains("/dev/block"), "{name:?}: {line}");
            for word in line.split([' ', '=', ';', ')', '(']) {
                let path = word.trim_matches('"');
                assert!(
                    !path.starts_with('/')
                        || path == "/dev/null"
                        || path.starts_with("/data/local/tmp/image-install-probe/"),
                    "{name:?} names {path}"
                );
            }
        }
    }

    #[test]
    fn a_stage_folder_among_devices_is_refused() {
        for refused in [
            "/dev",
            "/dev/block/by-name",
            "//dev/block",
            "/./dev/shm",
            "/proc/1",
            "/sys/class",
            "/config/usb_gadget",
            "/",
            "/.",
            "data/local/tmp",
            "/data/../dev",
            "/data/local/tmp;reboot",
        ] {
            assert!(Folder::in_stage(refused).is_err(), "{refused}");
        }
        assert_eq!(folder().path, "/data/local/tmp/image-install-probe");
    }

    /// What the phone resolves the stage folder to is believed only where the whole answer is one such path.
    #[test]
    fn a_resolved_stage_is_one_path_and_nothing_beside_it() {
        assert_eq!(resolved_holds_files("/data/local/tmp"), Ok(()));
        for refused in [
            "",
            "/dev/shm",
            "/config/x",
            "WARNING: linker\n/dev/shm",
            "/data/local/tmp\n/dev",
            "readlink: not found",
        ] {
            assert!(resolved_holds_files(refused).is_err(), "{refused:?}");
        }
    }

    #[test]
    fn a_serial_variable_is_a_name_and_no_part_of_a_command() {
        for name in ["WALLEYE_SERIAL", "_s", "a1"] {
            assert_eq!(variable(name), Ok(()));
        }
        for name in ["", "1A", "X; reboot #", "A B", "A-B", "$(id)", "A\""] {
            assert!(variable(name).is_err(), "{name:?}");
        }
    }

    #[test]
    fn an_end_that_is_adbs_is_not_the_lines() {
        assert_eq!(lost(0, b"adb: a word"), None);
        assert_eq!(lost(1, b"no partition node x\n"), None);
        assert_eq!(lost(153, b""), None);
        for (status, err) in [
            (255, ""),
            (-1, ""),
            (1, "adb: device 'X' not found\n"),
            (1, "error: closed\n"),
        ] {
            assert!(lost(status, err.as_bytes()).is_some(), "{status} {err}");
        }
    }

    fn heard_apart(status: i32, pieces: u64, out: &str, err: &str) -> Heard {
        Heard::of(Apart {
            status,
            out: format!("{}{out}", "PIECE\n".repeat(pieces as usize)).into(),
            err: err.into(),
        })
    }

    fn heard(status: i32, pieces: u64, said: &str) -> Heard {
        heard_apart(status, pieces, said, "")
    }

    /// What a device may do that would make a case hold wrongly: a status lost on the way, a limit that stops
    /// nothing, a script that goes on past a failed dd.
    #[test]
    fn a_case_that_did_not_happen_or_went_wrong_does_not_hold() {
        let image = "a".repeat(64);
        let other = "b".repeat(64);
        let verdict = |expect: &Expect, h: Heard| judge(expect, &h, &image).0;
        let refused = Expect::Refused {
            words: "no partition node",
            pieces: 3,
        };
        assert_eq!(
            verdict(&refused, heard(1, 3, "no partition node x")),
            Verdict::Holds
        );
        assert_eq!(
            verdict(&refused, heard(0, 3, "no partition node x")),
            Verdict::Fails
        );
        assert_eq!(verdict(&refused, heard(1, 3, "")), Verdict::Fails);
        let written = Expect::ImageSum { pieces: 9 };
        assert_eq!(verdict(&written, heard(0, 9, &image)), Verdict::Holds);
        for (status, pieces, said) in [
            (1, 9, image.clone()),
            (0, 8, image.clone()),
            (0, 9, other.clone()),
            (0, 9, format!("{image}\nWARNING: a word after the sum")),
        ] {
            assert_eq!(
                verdict(&written, heard(status, pieces, &said)),
                Verdict::Fails,
                "{status} {pieces} {said}"
            );
        }
        // a word on standard error after a write that went well is what the run would take for its sum
        let noisy = heard_apart(0, 9, &format!("{image}\n"), "4096+0 records in\n\n");
        assert_eq!((noisy.sum.as_str(), noisy.sum_on), ("", Stream::Stderr));
        assert_eq!(noisy.stderr.lines, 2);
        assert_eq!(noisy.stderr.first, ["4096+0 records in", ""]);
        assert_eq!(verdict(&written, noisy), Verdict::Fails);
        // pieces are counted on standard output alone, as the run counts them
        assert_eq!(heard_apart(0, 0, "", "PIECE\n").pieces, 0);
        let stops = Expect::WriteStops;
        assert_eq!(verdict(&stops, heard(153, 4, "")), Verdict::Holds);
        assert_eq!(verdict(&stops, heard(153, 5, "")), Verdict::Holds);
        // the limit did nothing, or ended the line before its write
        assert_eq!(verdict(&stops, heard(0, 9, &image)), Verdict::NotShown);
        assert_eq!(
            verdict(&stops, heard(2, 0, "ulimit: bad")),
            Verdict::NotShown
        );
        // every piece said though a dd failed, a status of 0 and another sum, or a sum said after the failed dd
        assert_eq!(verdict(&stops, heard(153, 6, "")), Verdict::Fails);
        assert_eq!(verdict(&stops, heard(0, 9, &other)), Verdict::Fails);
        assert_eq!(verdict(&stops, heard(153, 4, &other)), Verdict::Fails);
        let other_than = Expect::OtherThanTheImages;
        assert_eq!(verdict(&other_than, heard(0, 0, &other)), Verdict::Holds);
        assert_eq!(verdict(&other_than, heard(0, 3, &image)), Verdict::Fails);
        // no sum and no end of the script's own to judge by
        for (status, said) in [(0, ""), (1, ""), (2, "syntax error"), (1, other.as_str())] {
            assert_eq!(
                verdict(&other_than, heard(status, 0, said)),
                Verdict::NotShown,
                "{status} {said}"
            );
        }
    }
}
