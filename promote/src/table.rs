//! The table as it is asked for, `lpoco-promote table`: in words for a person, and in JSON of a committed schema for
//! a program (`schema/table.schema.json`). Without a device.toml it is the table of every plan; with a lab's, the
//! table of that lab's plan, with its slots, its words and the evidence it declares. No phone is reached.

use crate::declared::Declared;
use crate::rows::{self, Names, Plan, Row, Way};
use schemars::JsonSchema;
use serde::Serialize;
use std::path::Path;

/// The `$schema` of the JSON answer: its schema at this release's tag.
pub const SCHEMA: &str = concat!(
    "https://raw.githubusercontent.com/linux-phone-oco/lab-tools/lpoco-promote-v",
    env!("CARGO_PKG_VERSION"),
    "/promote/schema/table.schema.json"
);

/// What the write tool's process is asked by where a run was killed.
const ENDED: &str =
    "see first that the write tool has ended: `pgrep -af 'image-install run now'` names nothing";

/// The answer of `lpoco-promote table --json`.
#[derive(Debug, Serialize, JsonSchema)]
pub struct Table {
    #[serde(rename = "$schema")]
    pub schema: String,
    /// `[procedures.promote] lane` of the device.toml the table was asked for
    pub lane: Option<String>,
    pub plans: Vec<PlanTable>,
    /// what each way back a cell names is
    pub ways: Vec<WayWords>,
}

/// The rows of one plan of writing.
#[derive(Debug, Serialize, JsonSchema)]
pub struct PlanTable {
    pub plan: Plan,
    /// with slots: the letter of the slot that stays
    pub kept: Option<String>,
    /// with slots: the letter of the slot that is written
    pub written: Option<String>,
    pub rows: Vec<Row>,
}

/// One way back, as a cell names it.
#[derive(Debug, Serialize, JsonSchema)]
pub struct WayWords {
    pub way: Way,
    /// as the print names it
    pub name: String,
    pub said: String,
}

/// The lab's words of the ways back. Where the lab has not said one, its key stands in `<>`.
struct Commands {
    /// the lab's tool asked for this phone: every command of the bootloader goes through it
    lab: String,
    mark_kept: String,
    previous_plan: String,
    mark: String,
    put_back: String,
}

fn lab_of(device: &str) -> String {
    format!("devlab --device {device}")
}

impl Default for Commands {
    fn default() -> Commands {
        Commands {
            lab: lab_of("<device.toml>"),
            mark_kept: "<mark_kept>".into(),
            previous_plan: "<previous_plan>".into(),
            mark: "<mark>".into(),
            put_back: "<put_back>".into(),
        }
    }
}

fn ways(plans: &[PlanTable], names: &Names, lab: &Commands) -> Vec<WayWords> {
    let (k, w, hands) = (&names.kept, &names.written, &names.hands);
    let set_active = |slot: &str| format!("`{} fastboot set-active now {slot}`", lab.lab);
    let reboot = format!("`{} fastboot reboot now`", lab.lab);
    let kept = format!(
        "with the phone in its bootloader (HANDS: {hands}): {}, {reboot}; slot {k}'s system up, `{}`",
        set_active(k),
        lab.mark_kept
    );
    let said = |way: Way| {
        match way {
        Way::Nothing => "nothing to do: the phone starts a system of its own".to_string(),
        Way::Restart => format!(
            "restart the phone (from its bootloader {reboot}; HANDS: {hands}): it then starts what the row's RESTART \
             column says"
        ),
        Way::Kept => kept.clone(),
        Way::KeptThenPrevious => format!(
            "{ENDED}; {kept}; then `image-install run now --plan {}` with the phone's serial in the variable the plan \
             names, bring the phone to its bootloader (HANDS: {hands}), {}, {reboot}, and in that root `{}`",
            lab.previous_plan,
            set_active(w),
            lab.mark
        ),
        Way::PutBack => format!(
            "{ENDED}; with the phone in its bootloader (HANDS: {hands}): `{}`, which writes the dumps the plan names",
            lab.put_back
        ),
        Way::Hands => format!("a person at the phone brings it to its bootloader or a system (HANDS: {hands}); from there the way back is as the row's other cells say"),
        Way::Unknown => "no way back is known: a plan through this cell is refused".to_string(),
    }
    };
    let mut used: Vec<Way> = Vec::new();
    let backs = plans
        .iter()
        .flat_map(|p| &p.rows)
        .flat_map(|r| r.cells.iter().map(|c| c.back).chain(r.failure));
    for way in backs {
        if !used.contains(&way) {
            used.push(way);
        }
    }
    used.into_iter()
        .map(|way| WayWords {
            way,
            name: way.name().to_string(),
            said: said(way),
        })
        .collect()
}

/// The table of every plan where no device.toml is given, else of the plan it declares, with the words it is printed
/// with.
fn table(device: Option<&Path>) -> Result<(Table, Names), String> {
    let (lane, plans, names, commands) = match device {
        None => {
            let lab = rows::Lab {
                previous: true,
                evidence: Vec::new(),
            };
            let plans = [Plan::Slots, Plan::BootAndRoot, Plan::RootOnly]
                .into_iter()
                .map(|plan| PlanTable {
                    plan,
                    kept: None,
                    written: None,
                    rows: rows::rows(plan, &lab),
                })
                .collect();
            (None, plans, Names::default(), Commands::default())
        }
        Some(device) => {
            let d = Declared::read(device)?;
            let names = d.names();
            let plan = d.plan_kind();
            let slots = plan == Plan::Slots;
            let plans = vec![PlanTable {
                plan,
                kept: slots.then(|| names.kept.clone()),
                written: slots.then(|| names.written.clone()),
                rows: rows::rows(plan, &d.lab_says()),
            }];
            let defaults = Commands::default();
            let commands = Commands {
                lab: lab_of(&device.display().to_string()),
                mark_kept: d.table.mark_kept.clone().unwrap_or(defaults.mark_kept),
                previous_plan: d
                    .table
                    .previous_plan
                    .clone()
                    .unwrap_or(defaults.previous_plan),
                mark: d.table.mark.clone().unwrap_or(defaults.mark),
                put_back: d.table.put_back.clone().unwrap_or(defaults.put_back),
            };
            (Some(d.table.lane.clone()), plans, names, commands)
        }
    };
    let ways = ways(&plans, &names, &commands);
    let table = Table {
        schema: SCHEMA.to_string(),
        lane,
        plans,
        ways,
    };
    Ok((table, names))
}

fn words(table: &Table, names: &Names) -> String {
    let mut out = vec![rows::wrapped(
        "",
        "lpoco-promote table: each step that changes the phone, and where a run that dies in it leaves the phone. At \
         the start, the middle and the end of the step: where the phone is NOW, what a RESTART would start, the way \
         back where the run was KILLED, and where that was SHOWN. A write tool under way runs on where the run is \
         killed: once it has ended the phone may hold the whole write. After Ctrl-C or a hang-up the run waits for it, \
         takes its own way back and ends as the step's \"Ctrl-C ends\" line says; a second changes nothing while the \
         way back runs, a third ends the run there. HANDS under a moment: only a person at the phone can end it, and a run \
         writes nothing without --hands. A word in <> is what the lab declares under that name in [procedures.promote].",
    )];
    for plan in &table.plans {
        out.push(String::new());
        out.push(match plan.plan {
            Plan::Slots => format!(
                "== two slots: slot {} written, slot {} kept",
                names.written, names.kept
            ),
            Plan::BootAndRoot => {
                "== no slots: the boot partition and the root's written".to_string()
            }
            Plan::RootOnly => {
                "== no slots: the root's partition alone, the boot partition kept".to_string()
            }
        });
        out.extend(plan.rows.iter().map(|row| names.row(row)));
    }
    out.push(String::new());
    out.push("== the ways back".to_string());
    out.extend(
        table
            .ways
            .iter()
            .map(|w| rows::wrapped(&format!("{}: ", w.name), &w.said)),
    );
    out.join("\n") + "\n"
}

/// What `lpoco-promote table` prints.
pub fn answer(device: Option<&Path>, json: bool) -> Result<String, String> {
    let (table, names) = table(device)?;
    if json {
        serde_json::to_string_pretty(&table)
            .map(|text| text + "\n")
            .map_err(|e| format!("the table is not printed as JSON: {e}"))
    } else {
        Ok(words(&table, &names))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_print_names_every_row_of_every_plan_within_100_columns() {
        let text = answer(None, false).unwrap_or_else(|e| panic!("{e}"));
        for plan in [Plan::Slots, Plan::BootAndRoot, Plan::RootOnly] {
            for change in plan.changes() {
                assert!(
                    text.contains(&format!("{}:", change.id())),
                    "{}",
                    change.id()
                );
            }
        }
        for line in text.lines() {
            assert!(line.chars().count() <= 100, "{line}");
        }
        // a command of a way back names the phone it is for: two phones may be attached
        let ways = text.split("== the ways back").nth(1).unwrap_or_default();
        let ways = ways.split_whitespace().collect::<Vec<_>>().join(" ");
        assert!(ways.contains("`devlab --device "), "{ways}");
        assert!(
            !ways.contains("`fastboot ") && !ways.contains("`adb "),
            "{ways}"
        );
    }
}
