//! What is true at every moment of a write, as data: for each moment, what is on the phone, what it starts if it
//! dies there, how we get back in, what is said about it, and what that rests on. The procedure prints the table in
//! a dry run, and logs each row as it enters that moment; the tests hold each logged row to what a stand-in phone
//! then holds and to what its modelled bootloader starts. The form is surya-lab procedures/first-write.md's.

use crate::declared::{Declared, Shape, Slot, Slots};
use serde::{Deserialize, Serialize};

/// What a written partition holds at a moment.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Holds {
    /// what it held before this run
    Before,
    /// the whole image or nothing that reads as one (or, before it is first touched, what it held)
    WholeOrNothing,
    /// the candidate's image, read back equal
    Candidate,
}

/// What the phone starts if it dies at this moment.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "starts", rename_all = "kebab-case")]
pub enum Starts {
    /// what it started before this run
    Before,
    /// the kept slot
    KeptSlot,
    /// the written slot, at least `at_least` and at most `at_most` times more (none: not bounded), then the kept slot
    WrittenSlot {
        at_least: Option<u32>,
        at_most: Option<u32>,
    },
    /// the written slot, for good: the bootloader counts no more
    WrittenSlotForGood,
    /// while the current slot is being changed, or is not marked yet: the one being made current for its tries, then
    /// the other where the bootloader still holds it, else its fastboot
    EitherSlot,
    /// the old boot image until the partition's first block is cleared, the bootloader's fastboot while it is, then
    /// the written image: as [`Starts::WrittenBoot`]
    BootBeingWritten { old_root: bool },
    /// the written boot image: with a whole written root, that root; with none whole, fastboot by its word; with
    /// the earlier default's root still there (`old_root`), it enters that one, a pair never judged
    WrittenBoot { old_root: bool },
    /// the written boot image with the written root; a root that is not up in time goes to fastboot by the word
    NewDefault,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Row {
    pub id: String,
    pub moment: String,
    /// each written partition by its name on the phone
    pub now: Vec<(String, Holds)>,
    /// with slots: the current slot's letter and whether it is marked successful (none: being marked); none at all
    /// while the current slot is being changed
    pub current: Option<(String, Option<bool>)>,
    pub if_it_dies_here: Starts,
    pub starts_said: String,
    pub back_in: String,
    pub said: String,
    pub rests_on: String,
}

impl Row {
    /// The row as the dry run and the run print it.
    pub fn lines(&self) -> String {
        let now: Vec<String> = self
            .now
            .iter()
            .map(|(p, h)| {
                let holds = match h {
                    Holds::Before => "as before",
                    Holds::WholeOrNothing => "whole or nothing",
                    Holds::Candidate => "the candidate's, read back",
                };
                format!("{p} {holds}")
            })
            .collect();
        let current = self
            .current
            .as_ref()
            .map_or(String::new(), |(slot, marked)| {
                let mark = match marked {
                    Some(true) => "marked successful",
                    Some(false) => "not marked",
                    None => "being marked",
                };
                format!("; current slot {slot}, {mark}")
            });
        format!(
            "moment {}: {}\n  on the phone now: {}{current}\n  if it dies here:  {}\n  back in:          {}\n  said:             {}\n  rests on:         {}",
            self.id,
            self.moment,
            now.join("; "),
            self.starts_said,
            self.back_in,
            self.said,
            self.rests_on
        )
    }
}

/// The moments of a write to a slot's partitions. `tries`: what the bootloader said it gives the written slot, read
/// back after set_active.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SlotMoment {
    /// the phone runs the other slot (a default of ours): the kept one is being made current, nothing written
    ReachingKept,
    Untouched,
    Writing,
    Written,
    Activating,
    Active {
        tries: Option<u32>,
    },
    /// started from storage, its health not read
    Started {
        tries: Option<u32>,
    },
    Marking {
        tries: Option<u32>,
    },
    Marked,
    /// the put-back's two writes, neither read back yet
    PuttingBack,
    PutBack,
}

/// The moments of a write to named partitions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NamedMoment {
    Untouched,
    WritingBoot,
    BootWritten,
    WritingRoot,
    BothWritten,
    Healthy,
    Unhealthy,
}

pub struct Table<'a> {
    d: &'a Declared,
}

/// The parts of a row that are not the partitions it names.
struct Said {
    id: &'static str,
    moment: String,
    starts: Starts,
    starts_said: String,
    back_in: String,
    said: String,
    rests_on: String,
}

impl<'a> Table<'a> {
    pub fn of(d: &'a Declared) -> Table<'a> {
        Table { d }
    }

    /// Every row of the phone's shape, as the dry run lists them.
    pub fn all(&self) -> Vec<Row> {
        match &self.d.shape {
            Shape::Slots(slots) => {
                use SlotMoment::*;
                [
                    ReachingKept,
                    Untouched,
                    Writing,
                    Written,
                    Activating,
                    Active { tries: None },
                    Started { tries: None },
                    Marking { tries: None },
                    Marked,
                    PuttingBack,
                    PutBack,
                ]
                .into_iter()
                .map(|m| self.slot(slots, m))
                .collect()
            }
            Shape::Partitions => {
                use NamedMoment::*;
                [
                    Untouched,
                    WritingBoot,
                    BootWritten,
                    WritingRoot,
                    BothWritten,
                    Healthy,
                    Unhealthy,
                ]
                .into_iter()
                .map(|m| self.named(m))
                .collect()
            }
        }
    }

    fn hands(&self) -> String {
        format!("HANDS: {}", self.d.table.hands)
    }

    pub fn slot(&self, slots: &Slots, moment: SlotMoment) -> Row {
        let kept = slots.kept.letter();
        let written = slots.kept.other().letter();
        let other = slots.kept.other();
        let current = |slot: Slot, marked: Option<bool>| Some((slot.letter().to_string(), marked));
        let kept_current = current(slots.kept, Some(true));
        let itself =
            format!("by itself, into slot {kept}, or by set_active {kept} from the bootloader");
        let its = |n: Option<u32>| {
            n.map_or(
                "as many as the bootloader says after set_active".to_string(),
                |n| n.to_string(),
            )
        };
        let counted = |tries: Option<u32>| tries.map(|t| t.saturating_sub(1));
        let put_back = format!(
            "set_active {kept} and slot {kept}'s successful mark, both from the bootloader; {}",
            self.hands()
        );
        let row = |holds: Holds, current: Option<(String, Option<bool>)>, s: Said| Row {
            id: s.id.into(),
            moment: s.moment,
            now: self
                .d
                .writes
                .iter()
                .map(|w| (w.replace("{other}", written), holds))
                .collect(),
            current,
            if_it_dies_here: s.starts,
            starts_said: s.starts_said,
            back_in: s.back_in,
            said: s.said,
            rests_on: s.rests_on,
        };
        match moment {
            SlotMoment::ReachingKept => row(
                Holds::Before,
                None,
                Said {
                    id: "S0a",
                    moment: format!("the other slot is current: slot {kept} being made current and marked"),
                    starts: Starts::EitherSlot,
                    starts_said: format!("slot {written}, as it ran, until slot {kept} is current; then slot {kept} for its tries while its mark is not written, then slot {written} again"),
                    back_in: format!("set_active {kept} from the bootloader; {}", self.hands()),
                    said: format!("nothing is written: set_active {kept} and its mark, to reach its system"),
                    rests_on: format!("slot {kept} is never written by this procedure"),
                },
            ),
            SlotMoment::Untouched => row(
                Holds::Before,
                kept_current,
                Said {
                    id: "S0",
                    moment: "nothing written".into(),
                    starts: Starts::KeptSlot,
                    starts_said: format!("slot {kept}"),
                    back_in: itself,
                    said: "nothing is written".into(),
                    rests_on: format!("slot {kept} is current and marked successful, read in the bootloader"),
                },
            ),
            SlotMoment::Writing => row(
                Holds::WholeOrNothing,
                kept_current,
                Said {
                    id: "S1",
                    moment: format!("slot {written} being written"),
                    starts: Starts::KeptSlot,
                    starts_said: format!("slot {kept}: slot {written} is not the current one"),
                    back_in: itself,
                    said: format!("slot {written} is being written; slot {kept} is not touched"),
                    rests_on: format!("the bootloader does not start a slot that is not current; fastboot flash takes the whole image into the phone's memory before it writes, so a cut in the download writes nothing, and a torn boot_{written} is in a slot that does not start"),
                },
            ),
            SlotMoment::Written => row(
                Holds::Candidate,
                kept_current,
                Said {
                    id: "S2",
                    moment: format!("slot {written} written and read back"),
                    starts: Starts::KeptSlot,
                    starts_said: format!("slot {kept}"),
                    back_in: itself,
                    said: format!("slot {written} holds the candidate; nothing starts it yet"),
                    rests_on: "the write tool's read-back of every partition by sha256".into(),
                },
            ),
            SlotMoment::Activating => row(
                Holds::Candidate,
                None,
                Said {
                    id: "S3",
                    moment: format!("slot {written} being made active"),
                    starts: Starts::EitherSlot,
                    starts_said: format!("slot {kept} while it is current; once slot {written} is, that slot as far as its tries go, then slot {kept}"),
                    back_in: put_back,
                    said: format!("slot {written} is being made the current one"),
                    rests_on: "set_active is the bootloader's own write of the slots' flags".into(),
                },
            ),
            SlotMoment::Active { tries } => row(
                Holds::Candidate,
                current(other, Some(false)),
                Said {
                    id: "S4",
                    moment: format!("slot {written} active"),
                    starts: Starts::WrittenSlot {
                        at_least: tries,
                        at_most: tries,
                    },
                    starts_said: format!("slot {written}, {} start(s), then slot {kept}; a boot image the bootloader refuses: slot {kept} at once", its(tries)),
                    back_in: put_back,
                    said: format!("slot {written} is current and not marked: the bootloader gives it {} tries", its(tries)),
                    rests_on: format!("slot-retry-count, slot-unbootable and slot-successful of slot {written} read back after set_active; the bootloader falls to slot {kept}, which it holds successful"),
                },
            ),
            SlotMoment::Started { tries } => row(
                Holds::Candidate,
                current(other, Some(false)),
                Said {
                    id: "S5",
                    moment: format!("started from slot {written}, its health not read"),
                    starts: Starts::WrittenSlot {
                        at_least: counted(tries),
                        at_most: tries,
                    },
                    starts_said: format!(
                        "only while slot {written} is not marked: a restart starts it {} more time(s) once this start's try is spent ({} if the start ended before the bootloader counted it), then slot {kept}",
                        its(counted(tries)),
                        its(tries)
                    ),
                    back_in: put_back,
                    said: format!("the one start from storage is running; slot {written} is marked only after its health"),
                    rests_on: "the tries read back when the slot was made active; the bootloader counts a try before it jumps".into(),
                },
            ),
            SlotMoment::Marking { tries } => row(
                Holds::Candidate,
                current(other, None),
                Said {
                    id: "S6",
                    moment: format!("slot {written} being marked successful"),
                    starts: Starts::WrittenSlot {
                        at_least: counted(tries),
                        at_most: None,
                    },
                    starts_said: format!("slot {written}: for good once it is marked; before that as at S5"),
                    back_in: put_back,
                    said: format!("the root's health held: slot {written} is being marked"),
                    rests_on: "the mark is read back from the bootloader before it counts".into(),
                },
            ),
            SlotMoment::Marked => row(
                Holds::Candidate,
                current(other, Some(true)),
                Said {
                    id: "S7",
                    moment: format!("slot {written} marked successful"),
                    starts: Starts::WrittenSlotForGood,
                    starts_said: format!("slot {written}, for good: the bootloader counts no more"),
                    back_in: format!("a root that does not come up is sent to the bootloader by the petter's word; then {put_back}"),
                    said: format!("slot {written} is the default"),
                    rests_on: "slot-successful read back from the bootloader; the fall-back is now the petter's alone".into(),
                },
            ),
            SlotMoment::PuttingBack => row(
                Holds::Candidate,
                None,
                Said {
                    id: "S8",
                    moment: format!("putting back: slot {kept} being made current and marked"),
                    starts: Starts::EitherSlot,
                    starts_said: format!("until slot {kept} is current, the slot that was; then slot {kept} for its tries while its mark is not written, then slot {written} where the bootloader still holds it, else its fastboot"),
                    back_in: format!("set_active {kept} from the bootloader; {}", self.hands()),
                    said: format!("putting back: set_active {kept}, then its mark"),
                    rests_on: format!("slot {kept} has not been written by this run"),
                },
            ),
            SlotMoment::PutBack => row(
                Holds::Candidate,
                kept_current,
                Said {
                    id: "S9",
                    moment: format!("put back: slot {kept} current and marked"),
                    starts: Starts::KeptSlot,
                    starts_said: format!("slot {kept}"),
                    back_in: itself,
                    said: format!("the phone is back on slot {kept}; slot {written} holds the candidate and is not started"),
                    rests_on: "both writes read back from the bootloader".into(),
                },
            ),
        }
    }

    pub fn named(&self, moment: NamedMoment) -> Row {
        let boot = self.d.writes.first().cloned().unwrap_or_default();
        let root = self.d.writes.get(1).cloned().unwrap_or_default();
        let unreadable = self.d.table.no_valid_boot.clone().unwrap_or_else(|| {
            "what the bootloader does with a boot partition that holds no valid image: NOT KNOWN YET".into()
        });
        let order = "the write tool's own order, said by it as it runs: the first block cleared by itself and flushed, what follows written and read back, the first block written last - a cut leaves no header, never an old header over a new body";
        let by_lab = "the lab machine, from fastboot".to_string();
        let old_root = self.d.table.default.is_some();
        let word = if old_root {
            "the written boot image enters the earlier default's root, which stands there: a pair never judged; the procedure sends it to the bootloader by the word"
        } else {
            "fastboot, by the written image's word: it finds no root of ours"
        };
        let row = |holds: (Holds, Holds), s: Said| Row {
            id: s.id.into(),
            moment: s.moment,
            now: vec![(boot.clone(), holds.0), (root.clone(), holds.1)],
            current: None,
            if_it_dies_here: s.starts,
            starts_said: s.starts_said,
            back_in: s.back_in,
            said: s.said,
            rests_on: s.rests_on,
        };
        use Holds::*;
        match moment {
            NamedMoment::Untouched => row(
                (Before, Before),
                Said {
                    id: "P0",
                    moment: "nothing written".into(),
                    starts: Starts::Before,
                    starts_said: "what it started before this run".into(),
                    back_in: "by itself".into(),
                    said: "nothing is written".into(),
                    rests_on: "nothing has been sent".into(),
                },
            ),
            NamedMoment::WritingBoot => row(
                (WholeOrNothing, Before),
                Said {
                    id: "P1",
                    moment: "the boot partition being written".into(),
                    starts: Starts::BootBeingWritten { old_root },
                    starts_said: format!("the old image until its first block is cleared; then fastboot ({unreadable}); once the first block is written: {word}"),
                    back_in: format!("{by_lab}; {}", self.hands()),
                    said: "the boot partition is being written; the root's partition is not touched".into(),
                    rests_on: order.into(),
                },
            ),
            NamedMoment::BootWritten => row(
                (Candidate, Before),
                Said {
                    id: "P2",
                    moment: "the boot partition written, the root's as before".into(),
                    starts: Starts::WrittenBoot { old_root },
                    starts_said: word.to_string(),
                    back_in: by_lab,
                    said: "the written boot image is on the phone; nothing of the root is written".into(),
                    rests_on: "the image's own starts from memory that each ended in fastboot with no root of ours there (judge word)".into(),
                },
            ),
            NamedMoment::WritingRoot => row(
                (Candidate, WholeOrNothing),
                Said {
                    id: "P3",
                    moment: "the root's partition being written".into(),
                    starts: Starts::WrittenBoot { old_root },
                    starts_said: format!("until the root's first block is cleared: {word}; while it is: fastboot by the word; once it is written: the written boot image with the written root"),
                    back_in: format!("{by_lab}: write again"),
                    said: "the root is being written; the old content is lost from here on".into(),
                    rests_on: format!("{order}; the label the boot image looks for is in the first block"),
                },
            ),
            NamedMoment::BothWritten => row(
                (Candidate, Candidate),
                Said {
                    id: "P4",
                    moment: "both written, read back".into(),
                    starts: Starts::NewDefault,
                    starts_said: "the written boot image with the written root; not up in time: fastboot by the word".into(),
                    back_in: format!("by itself, or the word; {}", self.hands()),
                    said: "both partitions hold the candidate".into(),
                    rests_on: "the write tool's read-backs; the image's fall-backs shown (the lapse, the killed petter)".into(),
                },
            ),
            NamedMoment::Healthy => row(
                (Candidate, Candidate),
                Said {
                    id: "P5",
                    moment: "started from storage, healthy".into(),
                    starts: Starts::NewDefault,
                    starts_said: "the written default again".into(),
                    back_in: "by itself".into(),
                    said: "WRITTEN, not yet PROVEN FROM STORAGE".into(),
                    rests_on: "this start's health verdict and its report held to the memory start's".into(),
                },
            ),
            NamedMoment::Unhealthy => row(
                (Candidate, Candidate),
                Said {
                    id: "P6",
                    moment: "in fastboot after a start that did not hold".into(),
                    starts: Starts::NewDefault,
                    starts_said: "a restart starts the written boot image and root again".into(),
                    back_in: format!("{by_lab}: the phone waits there"),
                    said: "the storage holds the candidate, which did not hold; write the proven default again by this procedure, or the way back's files".into(),
                    rests_on: "read where the phone is".into(),
                },
            ),
        }
    }
}
