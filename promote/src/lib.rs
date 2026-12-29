//! lpoco-promote: the one procedure that makes a judged candidate a phone's default, and the only step of the flow
//! that writes a phone's storage. A lab runs it as a procedure of its own, three lines that name its device
//! (`examples/promote.rs`); everything else is `[procedures.promote]` of its device.toml (README.md).
//!
//! `run` reads as the procedure: the moments of the write said, the gate, the write of the phone's shape with its way
//! back, the start from storage judged, the proposed default. Every step that changes the phone runs the gate first
//! (`Promote::passed`) and asks for the step before it (`Promote::after`), so no `--from` reaches a write alone.
//!
//! What is said goes through the runner's [`say!`](lpoco_attended::say!): nothing of a run depends on a terminal.

// a print that panics on a closed stream would stop a write half way
#![deny(clippy::print_stdout, clippy::print_stderr)]

mod checks;
mod declared;
mod disk;
mod entered;
mod gate;
mod health;
mod join;
mod marked;
mod partitions;
mod phone;
mod plan;
pub mod records;
pub mod rows;
mod run_log;
mod slots;
mod sum;
pub mod table;
mod way_back;

pub use run_log::{puts_back, shown};

use declared::{Declared, Shape};
use entered::Entered;
use gate::Passed;
use lpoco_attended::{
    procedure, record, record_synced, run_info, run_step, say, say_err, signalled, Kind, Step,
};
use phone::Phone;
use rows::{Change, Row};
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
    /// set_active to the written slot was sent
    activation_sent: bool,
    /// a write to storage was begun
    write_sent: bool,
    /// the root's partition was written (a phone without slots)
    root_written: bool,
    /// this run sent the phone to its bootloader from a system it ran
    sent_to_bootloader: bool,
    /// the phone was told to go to its bootloader, and a signal ended the run before it was seen there
    bootloader_awaited: bool,
    /// the kept slot is being made the default again (a phone with slots): a signal here leaves it unmarked
    keeping: bool,
    /// the written slot's mark was read back: its composition is the default, and a signal undoes nothing
    marked: bool,
    /// that record for the next run is on the disk ([`marked`])
    marker_kept: bool,
    /// the marked default was told to start
    restart_sent: bool,
    /// the slot current when this run first asked the bootloader (a phone with slots)
    found: Option<declared::Slot>,
    /// a system this run started did not come up: nothing of this run restarts the phone into one again
    did_not_come_up: bool,
    /// the moment the run is in
    moment: Option<Row>,
}

/// Why the procedure cannot start: said, and exit 2 before anything.
fn cannot_start(why: String) -> ! {
    say_err!("promote: {why}");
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
                until: Default::default(),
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
            say!("  gate: {line}");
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

    /// Says what puts the phone back and puts it on the disk, before anything of the phone is changed: a run that is
    /// killed, or a lab machine that loses power, leaves it in its log. Nothing is changed where it cannot be put.
    fn put_down(&self, lines: &[String]) -> Result<(), String> {
        record_synced("put-back", "", lines).map_err(|e| {
            format!("{e}: nothing is written where what puts the phone back cannot be kept")
        })?;
        for line in lines {
            say!("{line}");
        }
        Ok(())
    }

    /// `send` tells a system this run reaches to go to the bootloader, and sees the phone there. Where a signal ends
    /// that half way, the way backs still wait for it before they read where the phone is.
    fn sent_to_the_bootloader(
        &self,
        send: impl FnOnce() -> Result<(), String>,
    ) -> Result<(), String> {
        {
            let mut state = self.state.borrow_mut();
            state.sent_to_bootloader = true;
            state.bootloader_awaited = true;
        }
        let came = send();
        if came.is_ok() || signalled().is_none() {
            self.state.borrow_mut().bootloader_awaited = false;
        }
        came
    }

    /// In a way back: the phone a signal left on its way to the bootloader is waited for there. A word the signal
    /// cut before it arrived never brings it: the system it was for, `still_up`, then answers.
    fn await_the_bootloader(
        &self,
        still_up: impl FnOnce() -> Result<bool, String>,
    ) -> Result<(), String> {
        if !self.state.borrow().bootloader_awaited {
            return Ok(());
        }
        if let Err(why) = self.phone.wait_for_fastboot() {
            if !still_up()? {
                return Err(why);
            }
        }
        self.state.borrow_mut().bootloader_awaited = false;
        Ok(())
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

    /// The run takes a step of the table: its row is said and logged before anything of it is done, and the token
    /// for its call is given.
    fn change(&self, change: Change) -> Result<Entered, String> {
        let d = &self.phone.d;
        let row = rows::row(d.plan_kind(), change, &d.lab_says());
        let token = entered::enter(&row, &d.names(), |said| self.phone.mask(said))?;
        self.state.borrow_mut().moment = Some(row);
        Ok(token)
    }

    /// What a way back says first: the step the run stopped in.
    fn say_where_it_stopped(&self) {
        match &self.state.borrow().moment {
            Some(row) => say!(
                "the run stopped at this step:\n{}",
                self.phone.mask(&self.phone.d.names().row(row))
            ),
            None => say!("the run stopped before anything was changed"),
        }
    }

    /// The table of this phone's write, what is lost for good, and - where the plan is on this machine - every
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
        say!(
            "promote {} over {over} on lane {}; written: {}",
            d.table.candidate,
            d.table.lane,
            d.writes.join(", ")
        );
        let names = d.names();
        let rows = rows::rows(d.plan_kind(), &d.lab_says());
        let hands = rows::needing_hands(&rows);
        if !hands.is_empty() {
            say!(
                "HANDS: only a person at the phone can end these moments of this run: {}. HANDS: {}. Nothing is written without --hands, which says somebody is at the phone for the whole run",
                hands.join(", "),
                d.table.hands
            );
        }
        for row in &rows {
            say!("{}", self.phone.mask(&names.row(row)));
        }
        self.say_the_plan();
    }

    fn say_the_plan(&self) {
        let d = &self.phone.d;
        let file = d.path(&d.table.plan);
        if !file.is_file() {
            say!(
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
            Shape::Slots(_) => vec![Vec::new()],
            Shape::Partitions => plan
                .writes
                .iter()
                .map(|w| vec!["--partition", w.to.as_str()])
                .collect(),
        };
        // where the write fails, the previous composition is written back by its own plan
        let previous = d.table.previous_plan.as_ref().map(|file| {
            plan::read_previous(d, d.path(file)).unwrap_or_else(|e| {
                cannot_start(
                    self.phone
                        .mask(&format!("the previous_plan is refused: {e}")),
                )
            })
        });
        let lines = each
            .iter()
            .map(|more| (&plan, more.as_slice()))
            .chain(previous.iter().map(|previous| (previous, [].as_slice())));
        for (plan, more) in lines {
            if let Err(e) = self.phone.image_install_dry_run(plan, more) {
                cannot_start(e);
            }
        }
    }

    fn say_what_is_lost(&self, plan: Option<&plan::Plan>) {
        let d = &self.phone.d;
        say!("LOST FOR GOOD by this write (the author is told before the first):");
        match &d.shape {
            Shape::Slots(slots) => {
                let written = slots.kept.other().letter();
                let back = match &d.table.previous_plan {
                    Some(plan) => format!("written back from {plan} only where this write fails"),
                    None => "nothing in this procedure puts it back".into(),
                };
                for write in &d.writes {
                    say!(
                        "  what {} holds now: {back}",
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
                    say!("  what {write} holds now: {back}");
                }
            }
        }
    }

    /// The default is recorded by the lab, never by this program: the one line of its device.toml to change is said
    /// and logged. No copy of the file is written: it holds the phone's serial.
    fn propose_the_default(&self) -> Step {
        let candidate = self.phone.d.table.candidate.clone();
        let name = format!("the lab's change: default = {candidate:?}, for the lab to land");
        self.step(Kind::Do, &name, move |p| {
            p.after("the default holds")?;
            say!("WRITTEN, not yet PROVEN FROM STORAGE: {candidate} is on the phone and started once. Later starts from storage and an hour, judged against its memory starts, prove it.");
            let line = p.phone.mask(&format!(
                "the lab's change, to make and land: in {}, [procedures.promote] default = {candidate:?}",
                p.phone.run.device.display()
            ));
            say!("{line}");
            record("propose", "", &line);
            Ok(())
        })
    }

    fn beside_the_log(&self, name: &str) -> Option<PathBuf> {
        let log = std::path::absolute(&self.phone.run.log).ok()?;
        log.parent().map(|d| d.join(name))
    }
}
