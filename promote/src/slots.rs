//! The write on a phone with slots: the slot the phone is not on written by image-install and read back, made
//! active, started once by the bootloader from storage, judged, and only then marked successful. The kept slot is
//! never written; the put-back makes it active and marks it, two named writes.

use crate::declared::{Slot, Slots};
use crate::rows::{SlotMoment, Table};
use crate::{health, Promote};
use lpoco_attended::{group, run_group, say, signalled, Kind, Step};

const KEPT: &str = "the kept slot is current";
const WRITTEN: &str = "the other slot is written";
const ACTIVE: &str = "the written slot is active";
const STARTED: &str = "started from storage";
const HEALTHY: &str = "healthy from storage";
const COMPARED: &str = "as from memory";
const MARKED: &str = "marked successful";

pub fn run(p: &Promote, slots: &Slots) {
    run_group(
        group("before the write", [p.gate(), on_the_kept_slot(p, slots)])
            .way_back(as_it_was_found(p, slots)),
    );
    run_group(
        group(
            "the new default",
            [
                write(p, slots),
                make_active(p, slots),
                start_from_storage(p, slots),
                healthy(p),
                compared(p),
                mark(p, slots),
            ],
        )
        .way_back(put_back(p, slots)),
    );
    run_group(group("the default holds", [holds(p)]).settling());
}

fn enter(p: &Promote, slots: &Slots, moment: SlotMoment) {
    let row = Table::of(&p.phone.d).slot(slots, moment);
    p.enter(row);
}

/// Whether the kept slot's system (or the written slot's Android) answers by the plan's own probe.
fn android_answers(p: &Promote) -> Result<bool, String> {
    let (probe, _) = p
        .passed()?
        .plan
        .android
        .clone()
        .ok_or("the plan says no from_android")?;
    Ok(p.phone.program(&probe, "", p.phone.one_ask())?.status == Some(0))
}

/// The phone brought to its bootloader, from the kept slot's system or from the written root.
fn to_the_bootloader(p: &Promote) -> Result<(), String> {
    if p.phone.in_fastboot()? {
        return Ok(());
    }
    if android_answers(p)? {
        let (_, reboot) = p
            .passed()?
            .plan
            .android
            .clone()
            .ok_or("the plan says no from_android")?;
        return p.sent_to_the_bootloader(|| {
            let said = p.phone.program(&reboot, "", p.phone.one_ask())?;
            if said.status != Some(0) {
                return Err(format!("`{}` failed: {}", reboot.join(" "), said.both()));
            }
            wait_for_the_bootloader(p)
        });
    } else if p.phone.root_answers() {
        return p.sent_to_the_bootloader(|| p.phone.root_to_fastboot());
    }
    wait_for_the_bootloader(p)
}

/// The bootloader waited for, saying how it is reached by hand where it does not come.
fn wait_for_the_bootloader(p: &Promote) -> Result<(), String> {
    p.phone
        .wait_for_fastboot()
        .map_err(|e| format!("{e}; HANDS: {}", p.phone.d.table.hands))
}

/// The kept slot's system, started from the bootloader and waited for.
fn start_the_kept_system(p: &Promote) -> Result<(), String> {
    p.phone.restart_from_fastboot()?;
    p.phone
        .wait(p.phone.d.table.root_wait, "the kept slot's system", || {
            android_answers(p)
        })
}

/// What is said of a kept slot whose system did not come up, or that could not be given its mark: the phone is not
/// restarted, and what gives the slot its tries again.
fn do_not_restart(p: &Promote, slots: &Slots, where_it_is: &str, why: &str) -> String {
    let kept = slots.kept.letter();
    // where a signal ended this the way back does it again: nothing is given to type against it
    if signalled().is_some() {
        return format!(
            "slot {kept} is current and NOT marked: {why}. The way back does it again now: DO NOT RESTART the phone, leave it and this run alone"
        );
    }
    let mark = slots.mark_kept.words().join(" ");
    format!(
        "slot {kept} is current and NOT marked: {why}. {where_it_is}: DO NOT RESTART IT as it is - each restart spends a try; `fastboot set_active {kept}` gives it one again, then, its system up, `{mark}` marks it. HANDS: {}",
        p.phone.d.table.hands
    )
}

/// What is said of a marked slot whose system did not come up: it is not restarted before somebody has looked, by
/// this run's way backs neither. A wait a signal ended says nothing of the system, and holds no way back.
fn did_not_come_up(p: &Promote, slot: Slot, why: &str) -> String {
    if let Some(signal) = signalled() {
        return format!(
            "slot {} is current and marked, and {signal} ended the wait for its system: {why}",
            slot.letter()
        );
    }
    p.state.borrow_mut().did_not_come_up = true;
    format!(
        "slot {} is current and marked, and its system did not come up: {why}. DO NOT RESTART IT before somebody has looked at it. HANDS: {}",
        slot.letter(),
        p.phone.d.table.hands
    )
}

/// What puts the phone back on its kept slot, as commands somebody can type where this run is gone.
fn what_puts_it_back(p: &Promote, slots: &Slots) -> Vec<String> {
    let kept = slots.kept.letter();
    let lab = |words: &[&str]| p.phone.lab_argv(words).join(" ");
    let lines = [
        format!("to put the phone back on slot {kept} where a run ended without saying how ({{serial}} is [fastboot] serial of device.toml):"),
        format!("  with the phone in its bootloader: {}", lab(&["fastboot", "set-active", "now", kept])),
        format!("  then: {}", lab(&["fastboot", "reboot", "now"])),
        format!("  then, the kept system up: {}", slots.mark_kept.words().join(" ")),
        format!("  to reach the bootloader by hand: {}", p.phone.d.table.hands),
    ];
    lines.iter().map(|l| p.phone.mask(l)).collect()
}

/// The two named writes that make the kept slot the default again: it is made active, and marked successful by its
/// own system; both read back from the bootloader, the phone left in it. The mark is asked again while the system
/// is still coming up. A signal that ends this leaves it owed: the way back does it again.
fn keep(p: &Promote, slots: &Slots) -> Result<(), String> {
    // a read the signal cut is why one gets here with a marked slot: no write is begun after a signal
    if let Some(signal) = signalled() {
        return Err(format!("stopped by {signal}: the kept slot is not touched"));
    }
    p.state.borrow_mut().keeping = true;
    let kept = make_kept_and_mark(p, slots);
    if kept.is_ok() || signalled().is_none() {
        p.state.borrow_mut().keeping = false;
    }
    kept
}

/// A signal may have ended the wait for a system that is still starting: waited for, until the phone is in its
/// bootloader or a system answers, and can be told something.
fn wait_for_the_phone(p: &Promote) -> Result<(), String> {
    p.phone.wait(
        p.phone.d.table.root_wait,
        "the bootloader or a system",
        || Ok(p.phone.in_fastboot()? || android_answers(p)? || p.phone.root_answers()),
    )
}

/// Where a signal ended [`keep`]: the phone is on its way to the bootloader, the kept system still starting, or up.
/// Waited for, brought to its bootloader, and kept again.
fn keep_again(p: &Promote, slots: &Slots) -> Result<(), String> {
    await_the_bootloader(p)
        .and_then(|()| wait_for_the_phone(p))
        .and_then(|()| to_the_bootloader(p))
        .map_err(|e| {
            do_not_restart(
                p,
                slots,
                "The phone could not be brought to its bootloader",
                &e,
            )
        })?;
    keep(p, slots)
}

/// The word to the bootloader was sent from the kept slot's system or from a root of ours.
fn await_the_bootloader(p: &Promote) -> Result<(), String> {
    p.await_the_bootloader(|| Ok(android_answers(p)? || p.phone.root_answers()))
}

fn make_kept_and_mark(p: &Promote, slots: &Slots) -> Result<(), String> {
    p.phone.set_active(slots.kept)?;
    start_the_kept_system(p).map_err(|e| {
        do_not_restart(
            p,
            slots,
            "The kept system did not come up, the phone is where it stopped",
            &e,
        )
    })?;
    let mark = p.phone.d.argv(slots.mark_kept.words());
    let marked = p
        .phone
        .wait(p.phone.d.table.root_wait, "the kept slot's mark", || {
            Ok(p.phone.program(&mark, "", p.phone.one_ask())?.status == Some(0))
        });
    let marked_why = marked.err().map_or(String::new(), |e| format!(" ({e})"));
    to_the_bootloader(p).map_err(|e| {
        do_not_restart(
            p,
            slots,
            "The phone could not be brought to its bootloader",
            &format!("{e}{marked_why}"),
        )
    })?;
    p.phone.slot_is_good(slots.kept).map_err(|why| {
        do_not_restart(
            p,
            slots,
            "The phone is in its bootloader",
            &format!("{why}{marked_why}"),
        )
    })
}

fn on_the_kept_slot(p: &Promote, slots: &Slots) -> Step {
    let slots = slots.clone();
    let name = format!(
        "slot {} is the current one, marked successful; the phone, its battery",
        slots.kept.letter()
    );
    p.step(Kind::Do, &name, move |p| {
        p.passed()?;
        p.put_down(&what_puts_it_back(p, &slots))?;
        to_the_bootloader(p)?;
        // read before anything can refuse, so that a phone sent here from our own default can be started again
        let current = p.phone.current_slot()?;
        p.state.borrow_mut().found = Some(current);
        p.phone.is_this_phone()?;
        p.phone.battery_is_enough()?;
        // our own default runs, or an earlier run left the kept slot unmarked
        if current != slots.kept || p.phone.slot_is_good(slots.kept).is_err() {
            enter(p, &slots, SlotMoment::ReachingKept);
            keep(p, &slots)?;
        }
        p.phone.slot_is_good(slots.kept)?;
        enter(p, &slots, SlotMoment::Untouched);
        start_the_kept_system(p)
            .map_err(|e| did_not_come_up(p, slots.kept, &format!("{e}; nothing was written")))?;
        p.did(KEPT);
        Ok(())
    })
}

/// The bootloader left for a system, where it holds the phone and the current slot is marked successful and is the
/// kept one, or the one this run found it on (our own default), and that system waited for; else said why the phone
/// stays.
fn leave_for_the_kept_system(p: &Promote, slots: &Slots) -> Result<(), String> {
    await_the_bootloader(p)?;
    if !p.phone.in_fastboot()? {
        return Ok(());
    }
    if p.state.borrow().did_not_come_up {
        say!("the phone stays in its bootloader, not restarted: its system did not come up in this run");
        return Ok(());
    }
    let current = p.phone.current_slot()?;
    // nothing found yet: the current slot was never read, so never changed, and is the one the phone was sent from
    let known = current == slots.kept || p.state.borrow().found.is_none_or(|f| f == current);
    if !known || p.phone.slot_is_good(current).is_err() {
        say!(
            "the phone stays in its bootloader, not restarted: slot {} is current, and it is not the kept slot or the one found, marked successful",
            current.letter()
        );
        return Ok(());
    }
    if current == slots.kept {
        start_the_kept_system(p)
    } else {
        // our own default, as the phone was found
        p.phone
            .restart_from_fastboot()
            .and_then(|()| p.phone.wait_for_root())
    }
    .map_err(|e| did_not_come_up(p, current, &e))
}

/// A refusal before any write: the kept slot a signal left half made the default again is finished, and a phone
/// this run sent to its bootloader goes back to its kept system.
fn as_it_was_found(p: &Promote, slots: &Slots) -> Step {
    let slots = slots.clone();
    p.step(
        Kind::Do,
        "where nothing was written, mark a kept slot left unmarked, and start a phone this run sent to its bootloader again",
        move |p| {
            if p.state.borrow().write_sent {
                return Ok(());
            }
            let keeping = p.state.borrow().keeping;
            if keeping {
                keep_again(p, &slots)?;
            }
            let sent = p.state.borrow().sent_to_bootloader;
            if sent {
                leave_for_the_kept_system(p, &slots)?;
            }
            Ok(())
        },
    )
}

fn write(p: &Promote, slots: &Slots) -> Step {
    let slots = slots.clone();
    let name = format!(
        "image-install writes slot {} and reads it back",
        slots.kept.other().letter()
    );
    p.step(Kind::Do, &name, move |p| {
        let passed = p.passed()?;
        p.after(KEPT)?;
        enter(p, &slots, SlotMoment::Writing);
        p.state.borrow_mut().write_sent = true;
        p.phone.image_install(&passed.plan, &[])?;
        enter(p, &slots, SlotMoment::Written);
        p.did(WRITTEN);
        Ok(())
    })
}

fn make_active(p: &Promote, slots: &Slots) -> Step {
    let slots = slots.clone();
    let written = slots.kept.other();
    let name = format!(
        "set_active {}, its tries and flags read back",
        written.letter()
    );
    p.step(Kind::Do, &name, move |p| {
        p.passed()?;
        p.after(WRITTEN)?;
        to_the_bootloader(p)?;
        p.phone.is_this_phone()?;
        p.phone.battery_is_enough()?;
        if p.phone.current_slot()? != slots.kept {
            return Err(format!(
                "the current slot is not {}: the phone is not where the write left it",
                slots.kept.letter()
            ));
        }
        enter(p, &slots, SlotMoment::Activating);
        p.state.borrow_mut().activation_sent = true;
        p.phone.set_active(written)?;
        let tries = tries_of(p, written)?;
        p.state.borrow_mut().tries = Some(tries);
        enter(p, &slots, SlotMoment::Active { tries: Some(tries) });
        p.did(ACTIVE);
        Ok(())
    })
}

/// The tries the bootloader gives the slot now active; a slot with none, or given up, is not started.
fn tries_of(p: &Promote, slot: Slot) -> Result<u32, String> {
    let letter = slot.letter();
    let said = p.phone.slot_flag("slot-retry-count", slot)?;
    let tries: u32 = said.parse().map_err(|_| {
        format!("slot-retry-count:{letter} is {said:?}: what a restart starts would not be known")
    })?;
    let unbootable = p.phone.slot_flag("slot-unbootable", slot)?;
    let successful = p.phone.slot_flag("slot-successful", slot)?;
    if tries == 0 || unbootable != "no" {
        return Err(format!(
            "slot {letter} after set_active: {tries} tries, unbootable {unbootable}: the bootloader would not start it"
        ));
    }
    say!("  slot {letter} after set_active: retry count {tries}, unbootable {unbootable}, successful {successful}");
    Ok(tries)
}

fn start_from_storage(p: &Promote, slots: &Slots) -> Step {
    let slots = slots.clone();
    let name = "one start from storage, by the bootloader: the written root answers";
    p.step(Kind::Do, name, move |p| {
        p.after(ACTIVE)?;
        let tries = p.state.borrow().tries;
        enter(p, &slots, SlotMoment::Started { tries });
        p.phone.restart_from_fastboot()?;
        p.phone.wait_for_root()?;
        p.did(STARTED);
        Ok(())
    })
}

fn healthy(p: &Promote) -> Step {
    p.step(
        Kind::Check,
        "the start from storage is healthy, 0 fail",
        |p| {
            p.after(STARTED)?;
            health::the_root_has_its_programs(p)?;
            health::verdict(p)?;
            p.did(HEALTHY);
            Ok(())
        },
    )
}

fn compared(p: &Promote) -> Step {
    p.step(
        Kind::Check,
        "every check the memory start passed passes from storage",
        |p| {
            p.after(HEALTHY)?;
            health::as_from_memory(p)?;
            p.did(COMPARED);
            Ok(())
        },
    )
}

fn mark(p: &Promote, slots: &Slots) -> Step {
    let slots = slots.clone();
    let written = slots.kept.other();
    let name = format!(
        "slot {} marked successful, read back from the bootloader, and started again",
        written.letter()
    );
    p.step(Kind::Do, &name, move |p| {
        p.after(COMPARED)?;
        let tries = p.state.borrow().tries;
        enter(p, &slots, SlotMoment::Marking { tries });
        p.phone.root_sh(&format!("{}\n", slots.mark))?;
        p.phone.root_to_fastboot()?;
        let marked = p.phone.slot_flag("slot-successful", written)?;
        if marked != "yes" {
            return Err(format!(
                "slot-successful:{} is {marked} after `{}`: the slot is not marked",
                written.letter(),
                slots.mark
            ));
        }
        enter(p, &slots, SlotMoment::Marked);
        p.phone.restart_from_fastboot()?;
        p.did(MARKED);
        Ok(())
    })
}

fn holds(p: &Promote) -> Step {
    p.step(Kind::Check, "the marked default answers again", |p| {
        p.after(MARKED)?;
        p.phone.wait_for_root()?;
        p.did("the default holds");
        Ok(())
    })
}

/// After a failure: where nothing was written by this run, nothing; where the slot written was never made active,
/// the phone goes back to its kept system; else the kept slot is made active and marked.
fn put_back(p: &Promote, slots: &Slots) -> Step {
    let slots = slots.clone();
    let name = format!(
        "put back: set_active {} and its mark, where the written slot was made active",
        slots.kept.letter()
    );
    p.step(Kind::Do, &name, move |p| {
        p.say_where_it_stopped();
        let (written_sent, activated) = {
            let s = p.state.borrow();
            (s.write_sent, s.activation_sent)
        };
        let kept = slots.kept.letter();
        let written = slots.kept.other().letter();
        if !written_sent {
            say!("nothing was changed by this run: the phone is left as it is");
            return Ok(());
        }
        if !activated {
            leave_for_the_kept_system(p, &slots)?;
            say!("nothing to put back: slot {written} was never made active; what image-install wrote to it, if anything, is in its words above");
            return Ok(());
        }
        // where it does not come, the word to the bootloader below says so
        let _ = wait_for_the_phone(p);
        to_the_bootloader(p)?;
        enter(p, &slots, SlotMoment::PuttingBack);
        keep(p, &slots)?;
        enter(p, &slots, SlotMoment::PutBack);
        start_the_kept_system(p).map_err(|e| did_not_come_up(p, slots.kept, &e))?;
        say!("put back: slot {kept} is current and marked successful; slot {written} holds the candidate and is not started");
        Ok(())
    })
}
