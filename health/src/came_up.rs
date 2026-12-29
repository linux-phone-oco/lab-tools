//! `lpoco-health came-up`: the one judge of "this start of the phone came up well from its own storage". It writes
//! nothing; a lab reads its one line of JSON and its exit status instead of judging a start itself.
//!
//! Each fact that does not hold is named in `refused` with what was read:
//!
//! - boot: the kernel names this start;
//! - uptime: /proc/uptime says how long it has run;
//! - root: `/` is the overlay over a filesystem on storage, mounted read-only (came_up/storage.rs);
//! - slot: where the phone has slots, which one it booted, and that slot's flags (came_up/slot.rs);
//! - health: this start's health report says healthy (latest.rs);
//! - up: the root's own beat wrote a lease ahead of the uptime (up.rs);
//! - petter: the petter that holds the boot takes that lease, holds a watchdog, and the boot has outlived the
//!   window it is held for with no lease (came_up/petter.rs).
//!
//! Exit: 0 well, 3 not well, 4 not yet (ask again later), 2 cannot tell. What is wrong outweighs what cannot be
//! told, and that outweighs what is early.

mod petter;
mod slot;
mod storage;

pub use petter::window as petter_window;
pub use slot::Letter;

use crate::latest;
use crate::places::Places;
use crate::up::{self, Beat};
use schemars::JsonSchema;
use serde::Serialize;

/// The answer's schema, at the release that prints it (health/schema/came-up.schema.json, held by a test).
const SCHEMA: &str = concat!(
    "https://raw.githubusercontent.com/linux-phone-oco/lab-tools/lpoco-health-v",
    env!("CARGO_PKG_VERSION"),
    "/health/schema/came-up.schema.json"
);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Verdict {
    Well,
    NotWell,
    NotYet,
    CannotTell,
}

impl Verdict {
    /// The exit status of the answer.
    pub fn code(self) -> i32 {
        match self {
            Verdict::Well => 0,
            Verdict::NotWell => 3,
            Verdict::NotYet => 4,
            Verdict::CannotTell => 2,
        }
    }

    /// What is wrong outweighs what cannot be told, and that what is early.
    fn of(refused: &[Refused]) -> Verdict {
        let any = |kind| refused.iter().any(|r| r.kind == kind);
        if any(Kind::NotWell) {
            Verdict::NotWell
        } else if any(Kind::CannotTell) {
            Verdict::CannotTell
        } else if any(Kind::NotYet) {
            Verdict::NotYet
        } else {
            Verdict::Well
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Fact {
    Boot,
    Uptime,
    Root,
    Slot,
    Health,
    Up,
    Petter,
}

/// Why a fact does not hold; there is no kind that leaves the answer well.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    NotWell,
    NotYet,
    CannotTell,
}

/// A fact's refusal, before the fact is named.
#[derive(Debug)]
pub struct Refusal {
    kind: Kind,
    why: String,
}

impl Refusal {
    fn not_well(why: impl Into<String>) -> Refusal {
        Refusal {
            kind: Kind::NotWell,
            why: why.into(),
        }
    }

    fn not_yet(why: impl Into<String>) -> Refusal {
        Refusal {
            kind: Kind::NotYet,
            why: why.into(),
        }
    }

    fn cannot_tell(why: impl Into<String>) -> Refusal {
        Refusal {
            kind: Kind::CannotTell,
            why: why.into(),
        }
    }
}

/// A fact that does not hold, with what was read.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Refused {
    pub fact: Fact,
    pub kind: Kind,
    pub why: String,
}

/// The root's own beat, as read.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Up {
    pub timer: String,
    pub last_beat: String,
    /// The lease's deadline, in seconds of uptime.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lease_deadline_s: Option<u64>,
}

/// The one line printed.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Answer {
    #[serde(rename = "$schema")]
    pub schema: &'static str,
    pub verdict: Verdict,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub boot_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub uptime_s: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub root: Option<storage::Root>,
    /// Whether the phone has boot slots; absent when its partitions cannot be read.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub has_slots: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub slot: Option<slot::Slot>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub health: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub up: Option<Up>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub petter: Option<petter::Petter>,
    pub refused: Vec<Refused>,
}

/// The facts gathered so far that did not hold.
#[derive(Default)]
struct Refusals(Vec<Refused>);

impl Refusals {
    /// What the fact gave, or its refusal noted.
    fn take<T>(&mut self, fact: Fact, read: Result<T, Refusal>) -> Option<T> {
        read.map_err(|Refusal { kind, why }| self.0.push(Refused { fact, kind, why }))
            .ok()
    }
}

/// Every fact of this start, asked now.
pub fn judge(places: &Places) -> Answer {
    let mut refused = Refusals::default();
    let boot_id = refused.take(Fact::Boot, boot_id(places));
    let uptime = refused.take(
        Fact::Uptime,
        up::uptime(places).map_err(Refusal::cannot_tell),
    );
    let partitions = storage::partitions(places);
    let has_slots = partitions.as_ref().ok().map(|p| slot::has_slots(p));
    let root = refused.take(Fact::Root, storage::root(places, &partitions));
    let slot = match (&partitions, has_slots) {
        (Ok(partitions), Some(true)) => {
            refused.take(Fact::Slot, slot::booted(places, partitions, root.as_ref()))
        }
        _ => None,
    };
    let health = refused.take(Fact::Health, health(places));
    let declared = up::declaration(places);
    let up = refused.take(Fact::Up, writer(places, &declared, uptime));
    let lease = declared.ok().flatten().map(|declared| declared.lease);
    let petter = refused.take(Fact::Petter, petter::held(places, uptime, lease.as_deref()));
    Answer {
        schema: SCHEMA,
        verdict: Verdict::of(&refused.0),
        boot_id,
        uptime_s: uptime,
        root,
        has_slots,
        slot,
        health,
        up,
        petter,
        refused: refused.0,
    }
}

/// The proof that a start came up well from storage, on a phone with slots: what marks a boot slot takes it by value,
/// and only the judge makes one.
pub struct CameUp {
    letter: Letter,
    bootable: bool,
}

impl CameUp {
    /// The slot that came up.
    pub fn letter(&self) -> Letter {
        self.letter
    }

    /// Whether qbootctl reads it bootable.
    pub fn bootable(&self) -> bool {
        self.bootable
    }
}

/// [`judge`], with its proof where it says well of a phone with slots.
pub fn proven(places: &Places) -> (Answer, Option<CameUp>) {
    let answer = judge(places);
    let proof = match (answer.verdict, &answer.slot) {
        (Verdict::Well, Some(slot)) => Some(CameUp {
            letter: slot.letter,
            bootable: slot.bootable,
        }),
        _ => None,
    };
    (answer, proof)
}

/// The root on storage as the judge reads it, or why this root is not one: for a report's facts.
pub fn root_on_storage(places: &Places) -> Result<storage::Root, String> {
    storage::root(places, &storage::partitions(places)).map_err(|refusal| refusal.why)
}

/// Whether the root is held in memory.
pub fn root_in_memory(places: &Places) -> Result<bool, String> {
    storage::in_memory(places).map_err(|refusal| refusal.why)
}

/// The booted slot and its flags, asked without judging the start; none where the phone has no slots.
pub fn booted_slot(places: &Places) -> Result<Option<slot::Slot>, String> {
    let partitions = storage::partitions(places);
    let read = partitions.as_ref().map_err(Clone::clone)?;
    if !slot::has_slots(read) {
        return Ok(None);
    }
    // a root that is not the storage one still has the other two sources of its slot
    let root = storage::root(places, &partitions).ok();
    slot::booted(places, read, root.as_ref())
        .map(Some)
        .map_err(|refusal| refusal.why)
}

/// The node of the boot partition of slot `letter`.
pub fn boot_node(places: &Places, letter: Letter) -> Result<String, String> {
    let name = format!("boot_{}", letter.word());
    let partitions = storage::partitions(places)?;
    let named: Vec<&storage::Partition> = partitions.iter().filter(|p| p.name == name).collect();
    match named.as_slice() {
        [one] => Ok(one.node.clone()),
        more => Err(format!("{} partitions are named {name}", more.len())),
    }
}

/// `lpoco-health came-up`: the answer on one line, and its exit status.
pub fn run(places: &Places) -> Result<i32, String> {
    let answer = judge(places);
    println!(
        "{}",
        serde_json::to_string(&answer).map_err(|e| format!("came-up: {e}"))?
    );
    Ok(answer.verdict.code())
}

/// The kernel's name of this start (/proc/sys/kernel/random/boot_id, random(4)).
fn boot_id(places: &Places) -> Result<String, Refusal> {
    let id = crate::read(&places.boot_id);
    if id.is_empty() {
        return Err(Refusal::cannot_tell(format!(
            "{} says nothing",
            places.boot_id.display()
        )));
    }
    Ok(id)
}

/// The verdict of this start's report, by the rule `lpoco-health verdict` answers with - the lines of a day the phone
/// holds by itself left out: they judge that run, and say nothing of this start.
fn health(places: &Places) -> Result<String, Refusal> {
    let of_the_start = |f: &crate::Finding| !crate::day::judges(&f.test);
    match latest::answer_of(places, of_the_start).map_err(Refusal::cannot_tell)? {
        latest::Answer::Healthy(words) => Ok(words),
        latest::Answer::Unhealthy(words) => Err(Refusal::not_well(words)),
        latest::Answer::NoReport(words) => Err(Refusal::not_yet(words)),
    }
}

/// The root writes its own lease: its timer runs, its last beat wrote, and the deadline lies ahead (up.rs, as the
/// check `root-says-up` reads them).
fn writer(
    places: &Places,
    declared: &Result<Option<up::Declared>, String>,
    uptime: Option<u64>,
) -> Result<Up, Refusal> {
    let declared = declared
        .as_ref()
        .map_err(|e| Refusal::cannot_tell(e.clone()))?
        .as_ref()
        .ok_or_else(|| Refusal::not_well("no up.env: the root writes no lease of its own"))?;
    let writer = up::writer(places, declared);
    let said = format!(
        "lpoco-up.timer {}; the last beat: {}; the lease says {}",
        writer.timer,
        writer.beat,
        writer
            .deadline
            .map_or("no deadline".to_string(), |d| d.to_string())
    );
    if !writer.runs() {
        return Err(match writer.timer.as_str() {
            "not said" => Refusal::cannot_tell(said),
            _ => Refusal::not_well(said),
        });
    }
    match writer.beat {
        Beat::Wrote => {}
        Beat::NoneYet | Beat::Running => return Err(Refusal::not_yet(said)),
        Beat::Unwell | Beat::Failed { .. } => return Err(Refusal::not_well(said)),
        Beat::Unsaid => return Err(Refusal::cannot_tell(said)),
    }
    let now = uptime.ok_or_else(|| Refusal::cannot_tell("the uptime is not known"))?;
    if !writer.ahead(now) {
        return Err(Refusal::not_well(format!(
            "{said}, the uptime is {now} s: the lease is not ahead"
        )));
    }
    Ok(Up {
        timer: writer.timer,
        last_beat: writer.beat.to_string(),
        lease_deadline_s: writer.deadline,
    })
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_answer_has_the_committed_schema() {
        schema_from_types::hold::<super::Answer>("schema/came-up.schema.json");
    }

    #[test]
    fn the_answer_names_its_schema_at_this_release() {
        assert_eq!(
            super::SCHEMA,
            schema_from_types::raw_url(
                "linux-phone-oco/lab-tools",
                &format!("lpoco-health-v{}", env!("CARGO_PKG_VERSION")),
                "health/schema/came-up.schema.json",
            )
        );
    }
}
