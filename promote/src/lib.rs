//! lpoco-promote: the one procedure that makes a judged candidate a phone's default, and the only step of the flow
//! that writes a phone's storage. A lab runs it as a procedure of its own, three lines that name its device
//! (`examples/promote.rs`); everything else is `[procedures.promote]` of its device.toml (README.md).
//!
//! `run` reads as the procedure: the moments of the write said, the gate, the write of the phone's shape with its way
//! back, the start from storage judged, the proposed default. Every step that changes the phone runs the gate first
//! (`Promote::passed`) and asks for the step before it (`Promote::after`), so no `--from` reaches a write alone.

mod checks;
mod declared;
mod disk;
mod gate;
mod health;
mod join;
mod partitions;
mod phone;
mod plan;
pub mod records;
pub mod rows;
mod run_log;
mod slots;
mod sum;
mod way_back;

pub use run_log::{puts_back, shown};

use declared::{Declared, Shape};
use gate::Passed;
use lpoco_attended::{procedure, record, run_info, run_step, Kind, Step};
use phone::Phone;
use rows::{Row, Table};
use std::cell::RefCell;
use std::collections::BTreeSet;
use std::path::PathBuf;
use std::rc::Rc;

/// The procedure for the device `device` (its codename, as its device.toml says it).
pub fn run(device: &str) {
    let _run = procedure("promote", device);
    let p = Promote::declared();
    p.say_every_moment();
    match p.phone.d.shape.clone() {
        Shape::Slots(slots) => slots::run(&p, &slots),
        Shape::Partitions => partitions::run(&p),
    }
    run_step(p.propose_the_default());
}

/// The run: what was declared, what the gate found and how far the steps came.
#[derive(Clone)]
struct Promote {
    phone: Phone,
    state: Rc<RefCell<State>>,
}

#[derive(Default)]
struct State {
    passed: Option<Rc<Passed>>,
    done: BTreeSet<&'static str>,
    /// the tries the bootloader gave the written slot, read back after set_active
    tries: Option<u32>,
    /// set_active to the written slot was sent
    activation_sent: bool,
    /// a write to storage was begun
    write_sent: bool,
    /// the root's partition was written (a phone without slots)
    root_written: bool,
    /// this run sent the phone to its bootloader from a system it ran
    sent_to_bootloader: bool,
    /// the slot current when this run first asked the bootloader (a phone with slots)
    found: Option<declared::Slot>,
    /// the moment the run is in
    moment: Option<Row>,
}

/// Why the procedure cannot start: said, and exit 2 before anything.
fn cannot_start(why: String) -> ! {
    eprintln!("promote: {why}");
    record("FAIL", "declaration", &why);
    std::process::exit(2)
}

impl Promote {
    fn declared() -> Promote {
        let run = run_info();
        let d = Declared::read(&run.device).unwrap_or_else(|e| cannot_start(e));
        Promote {
            phone: Phone {
                run: Rc::new(run),
                d: Rc::new(d),
            },
            state: Rc::default(),
        }
    }

    /// A step of the procedure, with the run at hand.
    fn step(
        &self,
        kind: Kind,
        name: &str,
        run: impl FnOnce(&Promote) -> Result<(), String> + 'static,
    ) -> Step {
        let p = self.clone();
        // a failure is printed and logged by the runner: the serial is taken out of it here
        Step::new(kind, name, move || run(&p).map_err(|e| p.phone.mask(&e)))
    }

    /// The gate's findings: run once, by the first step that asks, whatever step that is.
    fn passed(&self) -> Result<Rc<Passed>, String> {
        if let Some(passed) = self.state.borrow().passed.clone() {
            return Ok(passed);
        }
        let passed = Rc::new(gate::pass(&self.phone)?);
        for line in &passed.said {
            println!("  gate: {line}");
            record("gate", "", line);
        }
        self.state.borrow_mut().passed = Some(passed.clone());
        Ok(passed)
    }

    fn gate(&self) -> Step {
        let name = format!(
            "the gate: {} judged, this very write shown and read, the way back held, the root's programs",
            self.phone.d.table.candidate
        );
        self.step(Kind::Check, &name, |p| p.passed().map(drop))
    }

    fn did(&self, what: &'static str) {
        self.state.borrow_mut().done.insert(what);
    }

    /// The step before this one passed in this run: a write is never reached alone.
    fn after(&self, what: &str) -> Result<(), String> {
        if self.state.borrow().done.contains(what) {
            Ok(())
        } else {
            Err(format!(
                "out of order: the step \"{what}\" did not pass in this run, and nothing is changed without it (run the procedure from its beginning)"
            ))
        }
    }

    /// The run enters a moment: its row is said and logged before anything of it is done.
    fn enter(&self, row: Row) {
        println!("{}", row.lines());
        let json = serde_json::to_string(&row).expect("a row is plain data");
        record("row", &row.id, &json);
        self.state.borrow_mut().moment = Some(row);
    }

    /// What a way back says first: the moment the run stopped in.
    fn say_where_it_stopped(&self) {
        match &self.state.borrow().moment {
            Some(row) => println!("the run stopped at this moment:\n{}", row.lines()),
            None => println!("the run stopped before anything was changed"),
        }
    }

    /// Every moment of this phone's write, what is lost for good, and - where the plan is on this machine - every
    /// line the write tool would send. Said before anything, in a dry run and in a run.
    fn say_every_moment(&self) {
        let d = &self.phone.d;
        let over = d
            .table
            .default
            .as_deref()
            .map_or("no default: this is the FIRST N".to_string(), |n| {
                format!("the default {n}")
            });
        println!(
            "promote {} over {over} on lane {}; written: {}",
            d.table.candidate,
            d.table.lane,
            d.writes.join(", ")
        );
        for row in Table::of(d).all() {
            println!("{}", row.lines());
        }
        self.say_the_plan();
    }

    fn say_the_plan(&self) {
        let d = &self.phone.d;
        let file = d.path(&d.table.plan);
        if !file.is_file() {
            println!(
                "the plan is not on this machine ({}): the write tool's lines are not listed",
                file.display()
            );
            self.say_what_is_lost(None);
            return;
        }
        let plan = plan::read(d);
        let plan = match plan {
            Ok(plan) => plan,
            Err(e) if self.phone.run.dry => {
                cannot_start(self.phone.mask(&format!("the plan is refused: {e}")))
            }
            // a real run refuses it again at the gate, by name
            Err(_) => return,
        };
        self.say_what_is_lost(Some(&plan));
        if !self.phone.run.dry {
            return;
        }
        let each: Vec<Vec<&str>> = match d.shape {
            Shape::Slots(_) => vec![vec!["--dry-run"]],
            Shape::Partitions => plan
                .writes
                .iter()
                .map(|w| vec!["--partition", w.to.as_str(), "--dry-run"])
                .collect(),
        };
        for more in each {
            if let Err(e) = self.phone.image_install(&plan, &more) {
                cannot_start(e);
            }
        }
    }

    fn say_what_is_lost(&self, plan: Option<&plan::Plan>) {
        let d = &self.phone.d;
        println!("LOST FOR GOOD by this write (the author is told before the first):");
        match &d.shape {
            Shape::Slots(slots) => {
                let written = slots.kept.other().letter();
                for write in &d.writes {
                    println!(
                        "  what {} holds now: nothing in this procedure puts it back",
                        write.replace("{other}", written)
                    );
                }
            }
            Shape::Partitions => {
                for write in &d.writes {
                    let back = plan
                        .and_then(|p| p.writes.iter().find(|w| &w.to == write))
                        .map(|w| w.put_back_by.clone());
                    let back = match back {
                        // a dump's folder is often named by the phone's serial
                        Some(Some(file)) => {
                            format!("restorable only from {}", self.phone.mask(&file))
                        }
                        Some(None) => "nothing puts it back".into(),
                        None => "restorable only from the way back files the plan names".into(),
                    };
                    println!("  what {write} holds now: {back}");
                }
            }
        }
    }

    /// The default is recorded by the lab, never by this program: the device.toml with the new default is written
    /// beside the log, for the lab to land.
    fn propose_the_default(&self) -> Step {
        let candidate = self.phone.d.table.candidate.clone();
        let name =
            format!("the proposed device.toml: default = {candidate:?}, for the lab to land");
        self.step(Kind::Do, &name, move |p| {
            p.after("the default holds")?;
            let device = &p.phone.run.device;
            let text = std::fs::read_to_string(device)
                .map_err(|e| format!("cannot read {}: {e}", device.display()))?;
            let proposed = with_default(&text, &candidate)?;
            let beside = p
                .beside_the_log(&format!("device.toml.default-{candidate}"))
                .ok_or("the log has no folder")?;
            std::fs::write(&beside, proposed)
                .map_err(|e| format!("cannot write {}: {e}", beside.display()))?;
            println!("WRITTEN, not yet PROVEN FROM STORAGE: {candidate} is on the phone and started once. Later starts from storage and an hour, judged against its memory starts, prove it.");
            println!(
                "the lab's change, prepared and not committed: {}\n  see it: git diff --no-index {} {}",
                beside.display(),
                device.display(),
                beside.display()
            );
            Ok(())
        })
    }

    fn beside_the_log(&self, name: &str) -> Option<PathBuf> {
        let log = std::path::absolute(&self.phone.run.log).ok()?;
        log.parent().map(|d| d.join(name))
    }
}

/// The device.toml with `[procedures.promote] default` set, everything else as it was written.
fn with_default(text: &str, candidate: &str) -> Result<String, String> {
    let mut document: toml_edit::DocumentMut = text
        .parse()
        .map_err(|e| format!("device.toml does not read: {e}"))?;
    let table = document
        .get_mut("procedures")
        .and_then(|p| p.get_mut("promote"))
        .and_then(toml_edit::Item::as_table_mut)
        .ok_or("device.toml has no [procedures.promote] table to set the default in")?;
    table["default"] = toml_edit::value(candidate);
    Ok(document.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_proposed_default_changes_one_line_and_keeps_the_labs_words() {
        let lab = "# the phone\n[procedures.promote]\ndefault = \"proven-4\"   # N\ncandidate = \"proven-5\"\n";
        let out = with_default(lab, "proven-5").unwrap();
        assert!(out.contains("default = \"proven-5\""), "{out}");
        assert!(out.starts_with("# the phone\n"), "{out}");
        let first = with_default(
            "[procedures.promote]\ncandidate = \"proven-6\"\n",
            "proven-6",
        )
        .unwrap();
        assert!(first.contains("default = \"proven-6\""), "{first}");
        assert!(with_default("[device]\n", "x").is_err());
    }
}
