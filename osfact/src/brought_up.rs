//! What a root brings up: which of its unproven parts are one change (docs item composed-base-counts-a-part-once).
//! A lab proves a system one change at a time, and a part that brings what only it needs is one change, not two.
//!
//! Read from what the pack wrote into the root: the composition (`part NAME RUN|unproven`, [`crate::pack`]) and, beside
//! it, what each composed part needs ([`NEEDS_PATH`]: one line `NAME NEEDED...` per composed part, a part that needs
//! nothing as its name alone). A root packed before that second file says nothing of its needs: not known, and each
//! unproven part counts, never a guess.
//!
//! The rule is here and nowhere else: the phone's composed-base check asks it of `lpoco-health brought-up`, the lab's
//! judge asks it of this module.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

/// Where the root says what each composed part needs.
pub const NEEDS_PATH: &str = "usr/share/osfact/composition-needs";

/// The needs file of parts that each need the parts named with them, in the order given.
pub fn needs_text<'a>(parts: impl IntoIterator<Item = (&'a str, &'a [String])>) -> String {
    parts
        .into_iter()
        .map(|(name, needs)| {
            let mut line = name.to_string();
            for need in needs {
                line.push(' ');
                line.push_str(need);
            }
            line.push('\n');
            line
        })
        .collect()
}

/// One change: the part on top, with the parts it needs that nothing else does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Change {
    pub part: String,
    /// In composed order; empty for a part that brings nothing with it.
    pub with: Vec<String>,
}

impl Change {
    fn alone(part: &str) -> Change {
        Change {
            part: part.to_string(),
            with: Vec::new(),
        }
    }
}

/// What a root brings up.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BroughtUp {
    /// The changes: the parts on top in composed order, then those of a loop and those [`BroughtUp::held_to`] adds.
    pub changes: Vec<Change>,
    /// Parts with no run of their own that a proven part needs: in the proven base already, so no change.
    pub in_base: Vec<String>,
    /// Whether the root says what each of its parts needs. Where it does not, each unproven part is a change.
    pub needs_known: bool,
}

/// One change after another: `TOP (with NEEDED, ...)`, or `none`; then what is in the base without a run of its own.
impl fmt::Display for BroughtUp {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let changes: Vec<String> = self
            .changes
            .iter()
            .map(|c| match c.with.as_slice() {
                [] => c.part.clone(),
                with => format!("{} (with {})", c.part, with.join(", ")),
            })
            .collect();
        if changes.is_empty() {
            f.write_str("none")?;
        } else {
            f.write_str(&changes.join(", "))?;
        }
        if !self.in_base.is_empty() {
            write!(
                f,
                " [in the base already, needed by a proven part: {}]",
                self.in_base.join(", ")
            )?;
        }
        Ok(())
    }
}

impl BroughtUp {
    /// Held to `base`, the parts the proven N holds: a part said to be in the base that N did not hold (a proven part
    /// gained the need since its run) is new after all. Those, by name; they join the changes, one with what only it
    /// needs among them, and never a part of another change. `needs`: the needs file's text, as [`read`] took it. Only
    /// one who knows N can ask this: the lab's judge, not the phone.
    pub fn held_to(&mut self, needs: &str, base: &BTreeSet<&str>) -> Vec<String> {
        let (held, gained): (Vec<String>, Vec<String>) = std::mem::take(&mut self.in_base)
            .into_iter()
            .partition(|part| base.contains(part.as_str()));
        self.in_base = held;
        let new: Vec<&str> = gained.iter().map(String::as_str).collect();
        self.changes.extend(changes(&needs_of(needs), &new));
        gained
    }
}

/// The parts a composition file names, each with its run.
pub fn parts(composition: &str) -> impl Iterator<Item = (&str, &str)> {
    composition
        .lines()
        .filter_map(|l| l.strip_prefix("part ")?.split_once(' '))
}

/// What each part needs, by name, as the needs file says it.
type Needs<'a> = BTreeMap<&'a str, Vec<&'a str>>;

fn needs_of(text: &str) -> Needs<'_> {
    text.lines()
        .filter_map(|l| {
            let mut words = l.split_whitespace();
            Some((words.next()?, words.collect()))
        })
        .collect()
}

/// What the root brings up, of its composition file's text and its needs file's (empty where it has none).
pub fn read(composition: &str, needs: &str) -> BroughtUp {
    let parts: Vec<(&str, &str)> = parts(composition).collect();
    let unproven: Vec<&str> = parts
        .iter()
        .filter(|(_, run)| *run == "unproven")
        .map(|(name, _)| *name)
        .collect();
    let needs = needs_of(needs);
    if !parts.iter().all(|(name, _)| needs.contains_key(name)) {
        return BroughtUp {
            changes: unproven.into_iter().map(Change::alone).collect(),
            in_base: Vec::new(),
            needs_known: false,
        };
    }
    let proven = parts.iter().filter(|(_, run)| *run != "unproven");
    let base = needed_by(&needs, proven.map(|(name, _)| *name));
    let (in_base, new): (Vec<&str>, Vec<&str>) =
        unproven.into_iter().partition(|name| base.contains(name));
    BroughtUp {
        changes: changes(&needs, &new),
        in_base: in_base.into_iter().map(str::to_string).collect(),
        needs_known: true,
    }
}

/// Every part that `from` need, and that those need in turn.
fn needed_by<'a>(needs: &Needs<'a>, from: impl IntoIterator<Item = &'a str>) -> BTreeSet<&'a str> {
    let mut queue: Vec<&str> = from.into_iter().collect();
    let mut needed = BTreeSet::new();
    while let Some(part) = queue.pop() {
        for need in needs.get(part).into_iter().flatten() {
            if needed.insert(*need) {
                queue.push(need);
            }
        }
    }
    needed
}

/// The changes among the `new` parts: each that no other new part needs is on top of one, and brings the new parts it
/// needs. A part two tops need stands with both: they are two changes anyway.
fn changes(needs: &Needs, new: &[&str]) -> Vec<Change> {
    let needed: BTreeSet<&str> = new
        .iter()
        .flat_map(|name| needs.get(name).into_iter().flatten().copied())
        .collect();
    let mut changes: Vec<Change> = new
        .iter()
        .filter(|name| !needed.contains(*name))
        .map(|&top| {
            let brought = needed_by(needs, [top]);
            Change {
                part: top.to_string(),
                with: new
                    .iter()
                    .filter(|name| **name != top && brought.contains(*name))
                    .map(|name| name.to_string())
                    .collect(),
            }
        })
        .collect();
    // parts that need each other in a loop have no top: each is counted
    let looped: Vec<Change> = new
        .iter()
        .filter(|name| {
            !changes
                .iter()
                .any(|c| c.part == **name || c.with.iter().any(|w| w == *name))
        })
        .map(|name| Change::alone(name))
        .collect();
    changes.extend(looped);
    changes
}
