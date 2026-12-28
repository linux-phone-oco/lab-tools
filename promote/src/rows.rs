//! The one table: every step of a run that changes the phone (or starts it), one row each, and for the start, the
//! middle and the end of the step what the phone holds now, what a restart would start, the way back where the run was
//! killed (`kill -9`, nothing of it runs), and where that was shown. The rows are the only way to a change: the calls
//! of [`crate::phone`] that change the phone take a token made from a row, so a change the table does not name does
//! not compile. The cells are data, here and nowhere else.
//!
//! A plan with a cell whose way back is not known is refused by its name ([`passes`]): the stricter half of the rule
//! that a cell not shown on a phone or in a virtual machine is passed only where its way back is known.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// A step of a run that changes the phone, or starts it. One variant for each place of the procedure that does it.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "kebab-case")]
pub enum Change {
    /// a system is told to go to the bootloader
    ToBootloader,
    /// with slots, before the write: the kept slot made current
    KeptActive,
    KeptStart,
    KeptMark,
    KeptToBootloader,
    KeptRestart,
    /// with slots, nothing written: the slot the run found current, started again
    FoundRestart,
    /// with slots: the other slot written
    Write,
    WrittenToBootloader,
    WrittenActive,
    WrittenStart,
    WrittenMark,
    MarkedToBootloader,
    MarkedRestart,
    /// with slots, after a failure: the kept slot again
    BackToBootloader,
    BackActive,
    BackStart,
    BackMark,
    BackKeptToBootloader,
    BackRestart,
    /// with slots, after a failure: the composition the written slot held before, from its pack
    PreviousWrite,
    PreviousToBootloader,
    PreviousActive,
    PreviousStart,
    PreviousMark,
    PreviousMarkedToBootloader,
    PreviousRestart,
    /// without slots: a phone this run sent to its bootloader, with nothing written, started again
    RestartUnwritten,
    WriteBoot,
    BootToBootloader,
    FromMemory,
    MemoryToBootloader,
    /// reads only: the kept boot partition's sum before the write of the root
    BootSumBefore,
    WriteRoot,
    /// nothing is sent: the writer's lease lapses and the bootloader starts what stands on the storage
    StartWritten,
    /// reads only: the kept boot partition's sum after the write
    BootSumAfter,
    UnhealthyToBootloader,
}

/// Where a step can die.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum Moment {
    /// before anything of the step reached the phone
    Start,
    /// while it is being done
    Middle,
    /// done, and the next step not begun
    End,
}

pub const MOMENTS: [Moment; 3] = [Moment::Start, Moment::Middle, Moment::End];

/// Where the phone is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum At {
    Bootloader,
    /// the kept slot's system, or what the phone ran before the first write
    System,
    /// a root of ours
    Root,
    /// the image from memory came to the bootloader, or entered a root of ours that stands
    BootloaderOrRoot,
    /// in a system that answers: the kept slot's, or a root of ours
    Answering,
    /// between a restart's two ends
    Starting,
    /// held by the write tool in its own image from memory, which leaves it when its lease lapses
    Writer,
    /// as the run found it
    AsFound,
}

/// What a written slot or partition holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum Content {
    /// what it held before this run
    Before,
    /// written in part: not whole
    Partial,
    /// the candidate's image
    Candidate,
    /// the candidate's, whole or in part: what a way back finds
    Touched,
    /// the composition it held before, written back from its pack
    Previous,
}

/// With slots: which slot is current, and its mark.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum Current {
    /// as the run found it
    AsFound,
    /// the kept slot, marked successful
    Kept,
    KeptUnmarked,
    /// the kept slot, its mark on it or not yet
    KeptEitherMark,
    /// the written slot, not marked: the bootloader counts its starts
    Written,
    /// the written slot, told to be marked: the bootloader has not said it yet
    WrittenMarkUnread,
    WrittenMarked,
    /// being changed: the one or the other
    Either,
}

/// What a restart starts from a moment.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum Starts {
    /// what it started before this run
    Before,
    Kept,
    /// the kept slot, not yet marked, for the tries it has left, then the other
    KeptWhileTries,
    /// the written slot for the tries it has left, then the kept slot
    Written,
    WrittenForGood,
    /// the written slot: for good where its mark took, else for its tries and then the kept slot
    WrittenIfMarked,
    /// the one being made current, or the other
    Either,
    /// the written boot image: with no whole root of ours it goes to the bootloader by its word
    WrittenBoot,
    /// the written or kept boot image with the written root
    NewRoot,
    /// the kept boot image with a root that is not whole or not there: the bootloader, by its word
    KeptBootNoRoot,
    /// a boot partition with no whole image: what the bootloader does is the lab's `no_valid_boot`
    NoValidBoot,
}

/// How the phone comes home where the run was killed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum Way {
    /// nothing to do: the phone is as it was, or as it is to be
    Nothing,
    /// a plain restart from the bootloader
    Restart,
    /// with slots: the kept slot made current and marked
    Kept,
    /// with slots: the kept slot, then the previous composition written back to the other from its pack
    KeptThenPrevious,
    /// without slots: the lab's put-back command, from the bootloader
    PutBack,
    /// only a person at the phone, by the lab's `hands`
    Hands,
    /// no way back is known
    Unknown,
}

impl Way {
    /// The name the table prints it by.
    pub fn name(self) -> &'static str {
        match self {
            Way::Nothing => "none",
            Way::Restart => "RESTART",
            Way::Kept => "KEPT",
            Way::KeptThenPrevious => "KEPT+PREVIOUS",
            Way::PutBack => "PUT-BACK",
            Way::Hands => "HANDS",
            Way::Unknown => "NOT KNOWN",
        }
    }
}

/// Where a cell was shown. Only a phone, the phone from memory and a virtual machine are "shown": the stand-in shows
/// the procedure, not the phone.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum Kind {
    Phone,
    Memory,
    Vm,
    StandIn,
    Inferred,
    Design,
    NotKnown,
}

impl Kind {
    pub fn known(self) -> bool {
        matches!(self, Kind::Phone | Kind::Memory | Kind::Vm)
    }

    pub fn parse(word: &str) -> Option<Kind> {
        match word {
            "phone" => Some(Kind::Phone),
            "memory" => Some(Kind::Memory),
            "vm" => Some(Kind::Vm),
            "inferred" => Some(Kind::Inferred),
            "design" => Some(Kind::Design),
            _ => None,
        }
    }

    fn said(self) -> &'static str {
        match self {
            Kind::Phone => "on the phone",
            Kind::Memory => "on the phone, from memory",
            Kind::Vm => "in a virtual machine",
            Kind::StandIn => "in the stand-in only",
            Kind::Inferred => "inferred, not shown",
            Kind::Design => "by design or by source, not shown",
            Kind::NotKnown => "NOT KNOWN",
        }
    }
}

/// Where a cell was shown, and the pointer the lab gives for it (a record's id, a document).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Shown {
    pub kind: Kind,
    pub pointer: Option<String>,
}

/// What a lab declares of one cell (`[procedures.promote] evidence`): `STEP/MOMENT=KIND:POINTER`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Evidence {
    pub change: Change,
    pub moment: Moment,
    pub shown: Shown,
}

impl Evidence {
    pub fn parse(said: &str) -> Result<Evidence, String> {
        let bad = || {
            format!(
                "[procedures.promote] evidence {said:?} is no evidence: STEP/start|middle|end=phone|memory|vm|inferred|design:POINTER, a STEP as the table names it"
            )
        };
        let (cell, what) = said.split_once('=').ok_or_else(bad)?;
        let (change, moment) = cell.split_once('/').ok_or_else(bad)?;
        let (kind, pointer) = what.split_once(':').ok_or_else(bad)?;
        let word = |w: &str| serde_json::Value::String(w.to_string());
        if pointer.is_empty() {
            return Err(bad());
        }
        Ok(Evidence {
            change: serde_json::from_value(word(change)).map_err(|_| bad())?,
            moment: serde_json::from_value(word(moment)).map_err(|_| bad())?,
            shown: Shown {
                kind: Kind::parse(kind).ok_or_else(bad)?,
                pointer: Some(pointer.to_string()),
            },
        })
    }
}

/// What holds at one moment of one step.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Cell {
    pub moment: Moment,
    pub at: At,
    /// the written slot, or the boot partition
    pub target: Content,
    /// the root's partition, of a phone without slots
    pub root: Option<Content>,
    /// with slots
    pub current: Option<Current>,
    /// what a restart would start
    pub restart: Starts,
    /// the way back where the run was killed here
    pub back: Way,
    /// the write tool runs on where the run was killed here: the way back begins when it has ended
    pub wait_for_writer: bool,
    /// what at this moment only a person at the phone can end: a run goes on only with somebody there
    pub hands: Option<String>,
    pub shown: Shown,
}

/// Where Ctrl-C or a closing terminal during the step leaves the phone, by the run's own way backs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum Ends {
    /// as the run found it
    AsFound,
    /// with slots: on the kept slot, marked
    Kept,
    /// with slots: the previous composition on the written slot, current and marked
    Previous,
    /// in the bootloader, the storage holding what was written
    Bootloader,
    /// with slots: the written slot current and marked, the default; its own restart not seen, the next run only looks
    Marked,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Row {
    pub change: Change,
    /// the call, or what happens
    pub does: String,
    /// start, middle, end
    pub cells: Vec<Cell>,
    /// where Ctrl-C or a hang-up leaves the phone: an interruption
    pub ctrl_c: Ends,
    /// where the step fails, not interrupted: the way back, where it is another than an interruption's
    pub failure: Option<Way>,
    /// what else is known of this step
    pub note: Option<String>,
}

impl Row {
    pub fn id(&self) -> String {
        said_of(&self.change)
    }

    pub fn cell(&self, moment: Moment) -> Option<&Cell> {
        self.cells.iter().find(|c| c.moment == moment)
    }
}

/// The kebab-case word of a unit variant, as it is serialized.
fn said_of<T: Serialize>(value: &T) -> String {
    serde_json::to_value(value)
        .ok()
        .and_then(|v| v.as_str().map(str::to_string))
        .unwrap_or_default()
}

impl Change {
    /// The name the table, the log and the print call this step by.
    pub fn id(self) -> String {
        said_of(&self)
    }
}

/// The three phones the table has rows for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum Plan {
    /// a slot written while the phone keeps the other
    Slots,
    /// no slots: the boot partition and the root's
    BootAndRoot,
    /// no slots: the root's partition alone, the boot partition kept
    RootOnly,
}

pub const PLANS: [Plan; 3] = [Plan::Slots, Plan::BootAndRoot, Plan::RootOnly];

impl Plan {
    /// Every step a run of this phone can take, in the order of a run that passes, the way backs' after it.
    pub fn changes(self) -> Vec<Change> {
        use Change::*;
        match self {
            Plan::Slots => vec![
                ToBootloader,
                KeptActive,
                KeptStart,
                KeptMark,
                KeptToBootloader,
                KeptRestart,
                FoundRestart,
                Write,
                WrittenToBootloader,
                WrittenActive,
                WrittenStart,
                WrittenMark,
                MarkedToBootloader,
                MarkedRestart,
                BackToBootloader,
                BackActive,
                BackStart,
                BackMark,
                BackKeptToBootloader,
                BackRestart,
                PreviousWrite,
                PreviousToBootloader,
                PreviousActive,
                PreviousStart,
                PreviousMark,
                PreviousMarkedToBootloader,
                PreviousRestart,
            ],
            Plan::BootAndRoot => vec![
                ToBootloader,
                RestartUnwritten,
                WriteBoot,
                BootToBootloader,
                FromMemory,
                MemoryToBootloader,
                WriteRoot,
                StartWritten,
                UnhealthyToBootloader,
            ],
            Plan::RootOnly => vec![
                BootSumBefore,
                ToBootloader,
                RestartUnwritten,
                FromMemory,
                MemoryToBootloader,
                WriteRoot,
                StartWritten,
                BootSumAfter,
                UnhealthyToBootloader,
            ],
        }
    }

    pub fn said(self) -> &'static str {
        match self {
            Plan::Slots => "a phone with slots",
            Plan::BootAndRoot => "no slots: boot and root written",
            Plan::RootOnly => "no slots: the root alone written, boot kept",
        }
    }
}

/// What the table takes from the lab's declaration.
#[derive(Debug, Clone, Default)]
pub struct Lab {
    /// with slots: the pack that writes the previous composition back is declared
    pub previous: bool,
    pub evidence: Vec<Evidence>,
}

/// One moment as the data below says it.
struct C(At, Content, Current, Starts, Way);

/// One moment of a phone without slots: where, boot, root, what a restart starts, the way back.
struct N(At, Content, Content, Starts, Way);

/// A cell's data: where, the written target, the root's partition, the current slot, what a restart starts, the way.
type CellData = (At, Content, Option<Content>, Option<Current>, Starts, Way);

struct Data {
    does: &'static str,
    cells: [CellData; 3],
    ctrl_c: Ends,
    failure: Option<Way>,
    /// the moments only a person can end, and what it is there
    hands: &'static [(Moment, &'static str)],
    note: Option<&'static str>,
}

/// What a start of what this run wrote can do that nothing on the phone has been shown to end.
const HANGS: &[(Moment, &str)] = &[(
    Moment::Middle,
    "what starts here may hang, and nothing shown on a phone restarts it",
)];
const HANGS_FROM_STORAGE: &[(Moment, &str)] = &[
    (
        Moment::Start,
        "what was written starts by itself and may hang: nothing shown on a phone restarts it",
    ),
    (
        Moment::Middle,
        "what was written starts by itself and may hang: nothing shown on a phone restarts it",
    ),
];
const NO_TRIES_LEFT: &[(Moment, &str)] = &[(
    Moment::Middle,
    "a marked slot has no tries left to fall through: a root that does not come up stays up to a person",
)];
const BOOT_WRITTEN: &[(Moment, &str)] = &[
    (
        Moment::Middle,
        "a torn boot partition goes to the bootloader by a bootloader's source only: else a person's",
    ),
    (
        Moment::End,
        "the new boot image may hang, and nothing shown on a phone restarts it",
    ),
];

fn slot(does: &'static str, ctrl_c: Ends, cells: [C; 3]) -> Data {
    Data {
        does,
        cells: cells.map(|C(at, target, current, restart, back)| {
            (at, target, None, Some(current), restart, back)
        }),
        ctrl_c,
        failure: None,
        hands: &[],
        note: None,
    }
}

fn named(does: &'static str, ctrl_c: Ends, cells: [N; 3]) -> Data {
    Data {
        does,
        cells: cells
            .map(|N(at, boot, root, restart, back)| (at, boot, Some(root), None, restart, back)),
        ctrl_c,
        failure: None,
        hands: &[],
        note: None,
    }
}

fn noted(mut data: Data, note: &'static str) -> Data {
    data.note = Some(note);
    data
}

fn needs_a_person(mut data: Data, hands: &'static [(Moment, &'static str)]) -> Data {
    data.hands = hands;
    data
}

fn fails_to(mut data: Data, way: Way) -> Data {
    data.failure = Some(way);
    data
}

/// The cells. `K` is the kept slot and `W` the written one; a phone without slots writes boot and root.
fn data(plan: Plan, change: Change) -> Data {
    use At::{
        Answering as A, AsFound as Found, Bootloader as B, BootloaderOrRoot as BR, Root as R,
        Starting as G, System as S, Writer as X,
    };
    use Change as Do;
    use Content::{
        Before as Old, Candidate as New, Partial as Part, Previous as Prev, Touched as T,
    };
    use Current::{
        AsFound as F, Either as E, Kept as K, KeptEitherMark as Kk, KeptUnmarked as Ku,
        Written as W, WrittenMarkUnread as Wu, WrittenMarked as Wm,
    };
    use Ends::{AsFound, Bootloader, Kept, Marked, Previous};
    use Starts::*;
    use Way::{KeptThenPrevious as KP, Nothing as No, PutBack as PF, Restart as Rs};
    let kept = Way::Kept;
    // what stands on the boot partition once the root is being written
    let boot = if plan == Plan::RootOnly { Old } else { New };
    let no_root = if plan == Plan::RootOnly {
        KeptBootNoRoot
    } else {
        WrittenBoot
    };
    let root_before = if plan == Plan::RootOnly {
        Before
    } else {
        WrittenBoot
    };
    match change {
        Do::ToBootloader if plan == Plan::Slots => slot(
            "a system is told to go to the bootloader",
            AsFound,
            [
                C(Found, Old, F, Before, No),
                C(G, Old, F, Before, Rs),
                C(B, Old, F, Before, Rs),
            ],
        ),
        Do::ToBootloader => named(
            "a root of ours is told to go to the bootloader",
            AsFound,
            [
                N(Found, Old, Old, Before, No),
                N(G, Old, Old, Before, Rs),
                N(B, Old, Old, Before, Rs),
            ],
        ),
        Do::KeptActive => slot(
            "fastboot set_active K",
            Kept,
            [
                C(B, Old, F, Before, Rs),
                C(B, Old, E, Either, kept),
                C(B, Old, Ku, KeptWhileTries, kept),
            ],
        ),
        Do::KeptStart => slot(
            "fastboot reboot, into slot K",
            Kept,
            [
                C(B, Old, Ku, KeptWhileTries, kept),
                C(G, Old, Ku, KeptWhileTries, kept),
                C(S, Old, Ku, KeptWhileTries, kept),
            ],
        ),
        Do::KeptMark => slot(
            "mark_kept: slot K marked successful",
            Kept,
            [
                C(S, Old, Ku, KeptWhileTries, kept),
                C(S, Old, E, KeptWhileTries, kept),
                C(S, Old, K, Starts::Kept, No),
            ],
        ),
        // its mark may not be on it: the word is also sent where `mark_kept` failed, and after a signal
        Do::KeptToBootloader => slot(
            "the kept system is told to go to the bootloader",
            Kept,
            [
                C(S, Old, Kk, KeptWhileTries, kept),
                C(G, Old, Kk, KeptWhileTries, kept),
                C(B, Old, Kk, KeptWhileTries, kept),
            ],
        ),
        Do::KeptRestart => slot(
            "fastboot reboot, into slot K",
            Kept,
            [
                C(B, Old, K, Starts::Kept, Rs),
                C(G, Old, K, Starts::Kept, No),
                C(S, Old, K, Starts::Kept, No),
            ],
        ),
        Do::FoundRestart => slot(
            "nothing was written: fastboot reboot, into the slot the run found current",
            AsFound,
            [
                C(B, Old, F, Before, Rs),
                C(G, Old, F, Before, No),
                C(R, Old, F, Before, No),
            ],
        ),
        Do::Write => noted(
            slot(
                "image-install writes slot W and reads it back",
                Previous,
                [
                    C(S, Old, K, Starts::Kept, KP),
                    C(S, Part, K, Starts::Kept, KP),
                    C(S, New, K, Starts::Kept, KP),
                ],
            ),
            "a flash of boot_W by fastboot clears W's successful mark (the bootloader's source); a write from a system by dd leaves it",
        ),
        Do::WrittenToBootloader => slot(
            "the kept system is told to go to the bootloader",
            Previous,
            [
                C(S, New, K, Starts::Kept, KP),
                C(G, New, K, Starts::Kept, KP),
                C(B, New, K, Starts::Kept, KP),
            ],
        ),
        Do::WrittenActive => noted(
            slot(
                "fastboot set_active W, its tries and flags read back",
                Previous,
                [
                    C(B, New, K, Starts::Kept, KP),
                    C(B, New, E, Either, KP),
                    C(B, New, W, Written, KP),
                ],
            ),
            "the run goes on only where the bootloader then says W unmarked, with tries: a marked W would start for good",
        ),
        Do::WrittenStart => needs_a_person(
            noted(
                slot(
                    "fastboot reboot, one counted start of slot W",
                    Previous,
                    [
                        C(B, New, W, Written, KP),
                        C(G, New, W, Written, KP),
                        C(R, New, W, Written, KP),
                    ],
                ),
                "the bootloader goes to K only where W's start ends in a restart. A start that hangs is ended by what the candidate carries, as its run of a hanging root showed in a virtual machine; on a phone that is not shown: else HANDS",
            ),
            HANGS,
        ),
        Do::WrittenMark => slot(
            "mark: the written root marks slot W successful",
            Previous,
            [
                C(R, New, W, Written, KP),
                C(R, New, Wu, WrittenIfMarked, KP),
                C(R, New, Wu, WrittenIfMarked, No),
            ],
        ),
        Do::MarkedToBootloader => noted(
            slot(
                "the written root is told to go to the bootloader",
                Previous,
                [
                    C(R, New, Wu, WrittenIfMarked, No),
                    C(G, New, Wu, WrittenIfMarked, Rs),
                    C(B, New, Wu, WrittenIfMarked, Rs),
                ],
            ),
            "once the bootloader has said W marked, Ctrl-C or a hang-up ends as in the next step: nothing more is written",
        ),
        Do::MarkedRestart => fails_to(
            needs_a_person(
                noted(
                    slot(
                        "fastboot reboot, into slot W for good",
                        Marked,
                        [
                            C(B, New, Wm, WrittenForGood, Rs),
                            C(G, New, Wm, WrittenForGood, No),
                            C(R, New, Wm, WrittenForGood, No),
                        ],
                    ),
                    "the mark is read back: W is the default. A failure is that it does not come up, and it is not settled: a marked slot has no tries left to fall through. A restart that could not be sent is no failure of the default: it stays marked, as after an interruption",
                ),
                NO_TRIES_LEFT,
            ),
            Way::KeptThenPrevious,
        ),
        Do::BackToBootloader => slot(
            "way back: the system that answers is told to go to the bootloader",
            Previous,
            [
                C(A, T, E, Either, KP),
                C(G, T, E, Either, KP),
                C(B, T, E, Either, KP),
            ],
        ),
        Do::BackActive => slot(
            "way back: fastboot set_active K",
            Previous,
            [
                C(B, T, E, Either, KP),
                C(B, T, E, Either, KP),
                C(B, T, Ku, KeptWhileTries, KP),
            ],
        ),
        Do::BackStart => slot(
            "way back: fastboot reboot, into slot K",
            Previous,
            [
                C(B, T, Ku, KeptWhileTries, KP),
                C(G, T, Ku, KeptWhileTries, KP),
                C(S, T, Ku, KeptWhileTries, KP),
            ],
        ),
        Do::BackMark => slot(
            "way back: mark_kept, slot K marked successful",
            Previous,
            [
                C(S, T, Ku, KeptWhileTries, KP),
                C(S, T, E, KeptWhileTries, KP),
                C(S, T, K, Starts::Kept, KP),
            ],
        ),
        Do::BackKeptToBootloader => slot(
            "way back: the kept system is told to go to the bootloader",
            Previous,
            [
                C(S, T, Kk, KeptWhileTries, KP),
                C(G, T, Kk, KeptWhileTries, KP),
                C(B, T, Kk, KeptWhileTries, KP),
            ],
        ),
        Do::BackRestart => slot(
            "way back: fastboot reboot, into slot K",
            Previous,
            [
                C(B, T, K, Starts::Kept, KP),
                C(G, T, K, Starts::Kept, KP),
                C(S, T, K, Starts::Kept, KP),
            ],
        ),
        Do::PreviousWrite => slot(
            "way back: image-install writes the previous composition to slot W",
            Previous,
            [
                C(S, T, K, Starts::Kept, KP),
                C(S, Part, K, Starts::Kept, KP),
                C(S, Prev, K, Starts::Kept, KP),
            ],
        ),
        Do::PreviousToBootloader => slot(
            "way back: the kept system is told to go to the bootloader",
            Previous,
            [
                C(S, Prev, K, Starts::Kept, KP),
                C(G, Prev, K, Starts::Kept, KP),
                C(B, Prev, K, Starts::Kept, KP),
            ],
        ),
        Do::PreviousActive => slot(
            "way back: fastboot set_active W",
            Previous,
            [
                C(B, Prev, K, Starts::Kept, KP),
                C(B, Prev, E, Either, KP),
                C(B, Prev, W, Written, KP),
            ],
        ),
        Do::PreviousStart => needs_a_person(
            slot(
                "way back: fastboot reboot, one counted start of slot W",
                Previous,
                [
                    C(B, Prev, W, Written, KP),
                    C(G, Prev, W, Written, KP),
                    C(R, Prev, W, Written, KP),
                ],
            ),
            HANGS,
        ),
        Do::PreviousMark => slot(
            "way back: mark, the previous root marks slot W successful",
            Previous,
            [
                C(R, Prev, W, Written, KP),
                C(R, Prev, Wu, WrittenIfMarked, KP),
                C(R, Prev, Wu, WrittenIfMarked, No),
            ],
        ),
        Do::PreviousMarkedToBootloader => slot(
            "way back: the previous root is told to go to the bootloader",
            Previous,
            [
                C(R, Prev, Wu, WrittenIfMarked, No),
                C(G, Prev, Wu, WrittenIfMarked, Rs),
                C(B, Prev, Wu, WrittenIfMarked, Rs),
            ],
        ),
        Do::PreviousRestart => needs_a_person(
            slot(
                "way back: fastboot reboot, into slot W for good",
                Previous,
                [
                    C(B, Prev, Wm, WrittenForGood, Rs),
                    C(G, Prev, Wm, WrittenForGood, No),
                    C(R, Prev, Wm, WrittenForGood, No),
                ],
            ),
            NO_TRIES_LEFT,
        ),
        Do::RestartUnwritten => named(
            "fastboot reboot: nothing was written",
            AsFound,
            [
                N(B, Old, Old, Before, Rs),
                N(G, Old, Old, Before, No),
                N(S, Old, Old, Before, No),
            ],
        ),
        Do::WriteBoot => needs_a_person(
            noted(
                named(
                    "image-install writes the boot partition; its lease lapses and the phone starts it",
                    Bootloader,
                    [
                        N(B, Old, Old, Before, PF),
                        N(X, Part, Old, NoValidBoot, PF),
                        N(G, New, Old, WrittenBoot, PF),
                    ],
                ),
                "the first block is cleared first and written last: a cut leaves no header. The new boot image enters no root that is not ours; with an earlier default's root it enters that one, a pair never judged. The boot partition is written FIRST, because more of the states half way through that order have something shown to bring the phone to the bootloader (a new boot image before an old root, or before a root in part). Open: a boot partition torn by a cut - here, and in the order root first at its second write - goes to the bootloader by a bootloader's source only, not shown in either order",
            ),
            BOOT_WRITTEN,
        ),
        Do::BootToBootloader => named(
            "an earlier default's root, entered by the new boot image, is told to go to the bootloader",
            Bootloader,
            [
                N(R, New, Old, WrittenBoot, PF),
                N(G, New, Old, WrittenBoot, PF),
                N(B, New, Old, WrittenBoot, PF),
            ],
        ),
        Do::BootSumBefore => named(
            "reads: the boot partition's sum, held to the plan's boot image",
            AsFound,
            [
                N(Found, Old, Old, Before, No),
                N(Found, Old, Old, Before, No),
                N(Found, Old, Old, Before, No),
            ],
        ),
        Do::FromMemory => needs_a_person(
            named(
                "fastboot boot: the boot image started from memory",
                if plan == Plan::RootOnly {
                    AsFound
                } else {
                    Bootloader
                },
                [
                    N(B, boot, Old, root_before, if plan == Plan::RootOnly { Rs } else { PF }),
                    N(G, boot, Old, root_before, if plan == Plan::RootOnly { Rs } else { PF }),
                    N(BR, boot, Old, root_before, if plan == Plan::RootOnly { Rs } else { PF }),
                ],
            ),
            HANGS,
        ),
        Do::MemoryToBootloader => named(
            "a root the image from memory entered is told to go to the bootloader",
            if plan == Plan::RootOnly {
                AsFound
            } else {
                Bootloader
            },
            [
                N(R, boot, Old, root_before, if plan == Plan::RootOnly { No } else { PF }),
                N(G, boot, Old, root_before, if plan == Plan::RootOnly { Rs } else { PF }),
                N(B, boot, Old, root_before, if plan == Plan::RootOnly { Rs } else { PF }),
            ],
        ),
        Do::WriteRoot => noted(
            named(
                "image-install writes the root's partition; its lease lapses and the phone starts it",
                Bootloader,
                [
                    N(B, boot, Old, root_before, PF),
                    N(X, boot, Part, no_root, PF),
                    N(G, boot, New, NewRoot, PF),
                ],
            ),
            "a cut write of the root leaves the boot image standing: it enters no broken root and gives the bootloader word (shown in a virtual machine and from memory, not after a cut write on a phone)",
        ),
        Do::StartWritten => needs_a_person(
            noted(
                named(
                    "nothing is sent: the start of what was written, from storage",
                    Bootloader,
                    [
                        N(G, boot, New, NewRoot, PF),
                        N(G, boot, New, NewRoot, PF),
                        N(R, boot, New, NewRoot, PF),
                    ],
                ),
                "a start that hangs is ended by what the candidate carries, as its run of a hanging root showed in a virtual machine; on a phone that is not shown: else HANDS. The root is judged after this: until the run says its checks passed it is not judged",
            ),
            HANGS_FROM_STORAGE,
        ),
        Do::BootSumAfter => noted(
            named(
                "reads: the boot partition's sum again, held to the plan's boot image",
                Bootloader,
                [
                    N(R, boot, New, NewRoot, PF),
                    N(R, boot, New, NewRoot, PF),
                    N(R, boot, New, NewRoot, PF),
                ],
            ),
            "the health verdict and the comparison follow: until the run says they passed the root is not judged",
        ),
        Do::UnhealthyToBootloader => named(
            "the written root is told to go to the bootloader: its start did not hold",
            Bootloader,
            [
                N(R, boot, New, NewRoot, PF),
                N(G, boot, New, NewRoot, PF),
                N(B, boot, New, NewRoot, PF),
            ],
        ),
    }
}

/// The row of one step of a run of `plan`.
pub fn row(plan: Plan, change: Change, lab: &Lab) -> Row {
    let data = data(plan, change);
    let cells = MOMENTS
        .into_iter()
        .zip(data.cells)
        .map(|(moment, (at, target, root, current, restart, back))| {
            let back = match back {
                Way::KeptThenPrevious if !lab.previous => Way::Unknown,
                back => back,
            };
            // a run killed before the write returned leaves the write tool running, even one that has written nothing yet
            let writing = moment != Moment::End
                && matches!(
                    change,
                    Change::Write | Change::PreviousWrite | Change::WriteBoot | Change::WriteRoot
                );
            // the middle of a change of the flags is the bootloader's own: the stand-in cannot say what it leaves
            let not_known = current == Some(Current::Either) || restart == Starts::NoValidBoot;
            let declared = lab
                .evidence
                .iter()
                .find(|e| e.change == change && e.moment == moment);
            let shown = match declared {
                Some(e) => e.shown.clone(),
                None => Shown {
                    kind: if not_known {
                        Kind::NotKnown
                    } else {
                        Kind::StandIn
                    },
                    pointer: None,
                },
            };
            let hands = data
                .hands
                .iter()
                .find(|(m, _)| *m == moment)
                .map(|(_, what)| what.to_string());
            Cell {
                moment,
                at,
                target,
                root,
                current,
                restart,
                back,
                wait_for_writer: writing,
                hands,
                shown,
            }
        })
        .collect();
    // a way back that writes is the lab's declared one; with none declared, a person's
    let failure = data.failure.map(|way| match way {
        Way::KeptThenPrevious if !lab.previous => Way::Hands,
        way => way,
    });
    Row {
        change,
        does: data.does.to_string(),
        cells,
        ctrl_c: data.ctrl_c,
        failure,
        note: data.note.map(str::to_string),
    }
}

/// The moments of `rows` that only a person at the phone can end, as `STEP/MOMENT`.
pub fn needing_hands(rows: &[Row]) -> Vec<String> {
    rows.iter()
        .flat_map(|row| {
            row.cells
                .iter()
                .filter(|c| c.hands.is_some())
                .map(|c| format!("{}/{}", row.id(), said_of(&c.moment)))
        })
        .collect()
}

/// Every row of a plan.
pub fn rows(plan: Plan, lab: &Lab) -> Vec<Row> {
    plan.changes()
        .into_iter()
        .map(|change| row(plan, change, lab))
        .collect()
}

/// No plan passes a cell whose way back is not known, whatever the lab says it has shown of the cell: what is shown of
/// a moment does not bring the phone back from it.
pub fn passes(rows: &[Row]) -> Result<(), String> {
    for row in rows {
        if let Some(cell) = row.cells.iter().find(|c| c.back == Way::Unknown) {
            return Err(format!(
                "the step {}/{}: no way back from it is known: nothing is written",
                row.id(),
                said_of(&cell.moment)
            ));
        }
    }
    Ok(())
}

/// The lab's words the table is printed with; [`Names::default`] prints it for no phone in particular.
#[derive(Debug, Clone)]
pub struct Names {
    pub kept: String,
    pub written: String,
    pub hands: String,
    pub no_valid_boot: String,
}

impl Default for Names {
    fn default() -> Names {
        Names {
            kept: "K".into(),
            written: "W".into(),
            hands: "the lab's `hands`".into(),
            no_valid_boot:
                "what the bootloader does with a boot partition that holds no valid image: NOT KNOWN YET".into(),
        }
    }
}

const WIDTH: usize = 100;

/// `text` in lines of at most [`WIDTH`], the later ones indented as `lead` is wide.
pub fn wrapped(lead: &str, text: &str) -> String {
    let indent = " ".repeat(lead.chars().count());
    let mut lines = vec![lead.to_string()];
    let mut empty = true;
    for word in text.split_whitespace() {
        let last = lines
            .last_mut()
            .filter(|l| empty || l.chars().count() + 1 + word.chars().count() <= WIDTH);
        match last {
            Some(line) => {
                if !empty {
                    line.push(' ');
                }
                line.push_str(word);
            }
            None => lines.push(format!("{indent}{word}")),
        }
        empty = false;
    }
    lines.join("\n")
}

impl Names {
    /// The data's `K` and `W` as the phone's slot letters.
    fn slots(&self, text: &str) -> String {
        text.split(' ')
            .map(|word| {
                let end = word.trim_end_matches([',', ':', ';', '.', '\'', 's']);
                let rest = &word[end.len()..];
                match end {
                    "K" => format!("{}{rest}", self.kept),
                    "W" => format!("{}{rest}", self.written),
                    "boot_W" => format!("boot_{}{rest}", self.written),
                    _ => word.to_string(),
                }
            })
            .collect::<Vec<_>>()
            .join(" ")
    }

    fn content(c: Content) -> &'static str {
        match c {
            Content::Before => "as before",
            Content::Partial => "written in part",
            Content::Candidate => "the candidate's",
            Content::Touched => "the candidate's, whole or in part",
            Content::Previous => "the previous composition",
        }
    }

    /// Where the phone is and what it holds.
    pub fn now(&self, cell: &Cell) -> String {
        let at = match cell.at {
            At::Bootloader => "in the bootloader",
            At::System => "in the kept system",
            At::Root => "in our root",
            At::BootloaderOrRoot => "in the bootloader, or in a root of ours it entered",
            At::Answering => "in the system that answered",
            At::Starting => "restarting",
            At::Writer => "held by the write tool",
            At::AsFound => "as found",
        };
        let holds = match (cell.current, cell.root) {
            (Some(current), _) => {
                let (k, w) = (&self.kept, &self.written);
                let current = match current {
                    Current::AsFound => "current slot as found".to_string(),
                    Current::Kept => format!("{k} current, marked"),
                    Current::KeptUnmarked => format!("{k} current, not marked"),
                    Current::KeptEitherMark => format!("{k} current, marked or not yet"),
                    Current::Written => format!("{w} current, not marked"),
                    Current::WrittenMarkUnread => {
                        format!("{w} current, its mark not yet read back")
                    }
                    Current::WrittenMarked => format!("{w} current, marked"),
                    Current::Either => format!("{k} or {w} current"),
                };
                format!("{current}; slot {w}: {}", Self::content(cell.target))
            }
            (None, root) => format!(
                "boot: {}; root: {}",
                Self::content(cell.target),
                root.map_or("as before", Self::content)
            ),
        };
        format!("{at}; {holds}")
    }

    /// What a restart would start.
    pub fn restart(&self, starts: Starts) -> String {
        let (k, w) = (&self.kept, &self.written);
        match starts {
            Starts::Before => "what it started before this run".into(),
            Starts::Kept => format!("slot {k}"),
            Starts::KeptWhileTries => {
                format!("slot {k} while it has a try left, then slot {w}; neither marked, then the bootloader")
            }
            Starts::Written => format!("slot {w} while it has tries, then slot {k}"),
            Starts::WrittenForGood => format!("slot {w}, for good"),
            Starts::WrittenIfMarked => {
                format!("slot {w}: for good if its mark took, else for its tries and then slot {k}")
            }
            Starts::Either => {
                "the slot current when it restarts, then the other; neither marked, then the bootloader".into()
            }
            Starts::WrittenBoot => {
                "the new boot image: no root of ours, the bootloader by its word; an earlier root of ours, not known".into()
            }
            Starts::NewRoot => "the boot image with the new root".into(),
            Starts::KeptBootNoRoot => "the kept boot image: the bootloader by its word".into(),
            Starts::NoValidBoot => self.no_valid_boot.clone(),
        }
    }

    pub fn ends(&self, ends: Ends) -> String {
        let (k, w) = (&self.kept, &self.written);
        match ends {
            Ends::AsFound => "the phone as the run found it".into(),
            Ends::Kept => format!("slot {k}, marked, its system up"),
            Ends::Previous => {
                format!("the previous composition on slot {w}, started and marked")
            }
            Ends::Bootloader => "the bootloader, the storage holding what was written".into(),
            Ends::Marked => format!(
                "marked, its own restart not seen: slot {w} stays the default, nothing more is written; the next run only looks"
            ),
        }
    }

    fn shown(shown: &Shown) -> String {
        match &shown.pointer {
            Some(pointer) => format!("{} ({pointer})", shown.kind.said()),
            None => shown.kind.said().to_string(),
        }
    }

    /// One row, for a person.
    pub fn row(&self, row: &Row) -> String {
        let mut out = vec![wrapped(&format!("{}: ", row.id()), &self.slots(&row.does))];
        for cell in &row.cells {
            let wait = if cell.wait_for_writer {
                "once the write tool has ended, "
            } else {
                ""
            };
            out.push(wrapped(
                &format!("  {:<6} now:     ", said_of(&cell.moment)),
                &self.now(cell),
            ));
            out.push(wrapped("         restart: ", &self.restart(cell.restart)));
            out.push(wrapped(
                "         killed:  ",
                &format!("{wait}way back {}", cell.back.name()),
            ));
            if let Some(what) = &cell.hands {
                out.push(wrapped("         HANDS:   ", &self.slots(what)));
            }
            out.push(wrapped("         shown:   ", &Self::shown(&cell.shown)));
        }
        out.push(wrapped("  Ctrl-C ends:    ", &self.ends(row.ctrl_c)));
        if let Some(way) = row.failure {
            let how = match way {
                Way::Hands => "no way back is declared: a person's".to_string(),
                way => format!(
                    "way back {}, taken by the run where the phone answers or is in its bootloader, else by HANDS first",
                    way.name()
                ),
            };
            out.push(wrapped(
                "  a failure ends: ",
                &format!("not settled: {how}"),
            ));
        }
        if let Some(note) = &row.note {
            out.push(wrapped("  note:           ", &self.slots(note)));
        }
        out.join("\n")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A lab's word on a cell is no way back: without the previous pack a plan with slots is refused even where
    /// every cell is declared shown.
    #[test]
    fn evidence_gives_no_way_back() {
        let shown = Shown {
            kind: Kind::Phone,
            pointer: Some("a-record".into()),
        };
        let evidence = Plan::Slots
            .changes()
            .into_iter()
            .flat_map(|change| MOMENTS.map(|moment| (change, moment)))
            .map(|(change, moment)| Evidence {
                change,
                moment,
                shown: shown.clone(),
            })
            .collect();
        let lab = Lab {
            previous: false,
            evidence,
        };
        assert!(passes(&rows(Plan::Slots, &lab)).is_err());
    }

    /// The way back of a marked default that fails writes the lab's declared pack; with none declared it is a
    /// person's. And every plan has a moment only a person can end.
    #[test]
    fn a_marked_default_that_fails_needs_the_declared_way_back_or_hands() {
        for (previous, way) in [(true, Way::KeptThenPrevious), (false, Way::Hands)] {
            let lab = Lab {
                previous,
                evidence: Vec::new(),
            };
            let row = row(Plan::Slots, Change::MarkedRestart, &lab);
            assert_eq!(row.ctrl_c, Ends::Marked);
            assert_eq!(row.failure, Some(way));
        }
        let lab = Lab {
            previous: true,
            evidence: Vec::new(),
        };
        for plan in [Plan::Slots, Plan::BootAndRoot, Plan::RootOnly] {
            assert!(!needing_hands(&rows(plan, &lab)).is_empty(), "{plan:?}");
        }
    }
}
