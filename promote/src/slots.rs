//! The write on a phone with slots: the slot the phone is not on written by image-install and read back, made
//! active, started once by the bootloader from storage, judged, and only then marked successful. The kept slot is
//! never written. After a failure the kept slot is made current and marked, and then the composition the written slot
//! held before is written back to it from its pack and started: the phone does not end on the kept system for good.
//! Every change takes its row of the table ([`crate::rows`]).

use crate::declared::{Slot, Slots};
use crate::plan::Plan;
use crate::rows::Change;
use crate::{health, marked, Promote};
use lpoco_attended::{ended_by, group, record, run_group, say, signalled, Kind, Step};

const KEPT: &str = "the kept slot is current";
const WRITTEN: &str = "the other slot is written";
const ACTIVE: &str = "the written slot is active";
const STARTED: &str = "started from storage";
const HEALTHY: &str = "healthy from storage";
const COMPARED: &str = "as from memory";
const MARKED: &str = "marked successful";

/// The table's steps of making the kept slot current again: before the write, or after a failure.
struct Keep {
    send: Change,
    active: Change,
    start: Change,
    mark: Change,
    bootloader: Change,
}

const BEFORE_THE_WRITE: Keep = Keep {
    send: Change::ToBootloader,
    active: Change::KeptActive,
    start: Change::KeptStart,
    mark: Change::KeptMark,
    bootloader: Change::KeptToBootloader,
};

const AFTER_A_FAILURE: Keep = Keep {
    send: Change::BackToBootloader,
    active: Change::BackActive,
    start: Change::BackStart,
    mark: Change::BackMark,
    bootloader: Change::BackKeptToBootloader,
};

pub fn run(p: &Promote, slots: &Slots) {
    // a dry run reads nothing an earlier run left
    let plan = (!p.phone.run.dry).then(|| crate::plan::read(&p.phone.d).ok());
    if let Some(plan) = plan.flatten().filter(|plan| marked::is_of(p, &plan.sha256)) {
        run_group(group(
            "an earlier run marked the written slot: only looked at, nothing is written",
            [look(p, slots, plan)],
        ));
        return;
    }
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
                start_from_storage(p),
                healthy(p),
                compared(p),
                mark(p, slots),
            ],
        )
        .way_back(put_back(p, slots)),
    );
    run_group(group("the default holds", [holds(p)]).settling());
    // only now is no way back owed: a signal can no longer be told that a run again only looks
    marked::forget(p);
}

/// The run after one that read the mark back and did not see the marked default's own restart: what the phone holds is
/// read, and nothing is written or sent. The default is seen to hold, or what a person does is said.
fn look(p: &Promote, slots: &Slots, plan: Plan) -> Step {
    let kept = slots.kept;
    let written = kept.other();
    p.step(
        Kind::Check,
        "the marked default, looked at: nothing is written or sent",
        move |p| {
            let w = written.letter();
            let hands = &p.phone.d.table.hands;
            let to_kept = make_active_by_hand(p, kept.letter());
            if p.phone.in_fastboot()? {
                p.phone.is_this_phone()?;
                let current = p.phone.current_slot()?;
                if current != written {
                    marked::forget(p);
                    return Err(format!(
                        "slot {} is current, not the marked slot {w}: what an earlier run marked is not what the phone starts now. Nothing was sent; run this again to promote",
                        current.letter()
                    ));
                }
                let restart = p.phone.lab_argv(&["fastboot", "reboot", "now"]).join(" ");
                let said = match p.phone.slot_is_good(written) {
                    Ok(()) => format!("slot {w} is current and marked, the phone in its bootloader: its own restart was not seen. `{restart}` starts it; run this again once it is up, it only looks. Where it does not come up, `{to_kept}` gives the phone its kept system. Nothing was sent"),
                    Err(why) => format!("slot {w} is current and was read back marked, and the bootloader does not say so now: {why}. `{to_kept}` gives the phone its kept system; then run this again. Nothing was sent"),
                };
                return Err(p.phone.mask(&said));
            }
            if let Some((probe, _)) = &plan.android {
                if p.phone.probe(probe)? {
                    marked::forget(p);
                    return Err("the Android system answers, not the marked default: what an earlier run marked is not what the phone runs now. Nothing was sent; run this again to promote".into());
                }
            }
            p.phone.wait_for_root().map_err(|e| {
                if let Some(signal) = signalled() {
                    return format!(
                        "{signal} ended the wait for the marked default: nothing is known against it, and nothing was sent. Run this again, it only looks"
                    );
                }
                p.phone.mask(&format!(
                    "the marked default does not come up: {e}. The default is not settled, and a marked slot has no tries left to fall through. HANDS: {hands}; with the phone in its bootloader `{to_kept}` gives it its kept system"
                ))
            })?;
            // a root answers: its slot's boot partition says whether it is the composition that was marked, or one
            // written by hand since
            the_slot_boots_the_plans(p, written, &plan)?;
            marked::forget(p);
            say!("seen: the marked default on slot {w} runs");
            p.did("the default holds");
            Ok(())
        },
    )
}

/// The boot partition of `slot` begins with the plan's boot image, read by the root the phone runs.
fn the_slot_boots_the_plans(p: &Promote, slot: Slot, plan: &Plan) -> Result<(), String> {
    let image = &plan.boot;
    let length = std::fs::metadata(&image.file)
        .map_err(|e| format!("cannot read {}: {e}", image.file.display()))?
        .len();
    let partition = format!("boot_{}", slot.letter());
    let sum = p.phone.partition_sum(&partition, length)?;
    if sum == image.sha256 {
        return Ok(());
    }
    marked::forget(p);
    Err(format!(
        "a root answers, and {partition} begins with {sum}, not the plan's boot image {}: the phone does not run what an earlier run marked. Nothing was sent; run this again to promote",
        image.sha256
    ))
}

/// Whether the kept slot's system (or the written slot's Android) answers by the plan's own probe.
fn android_answers(p: &Promote) -> Result<bool, String> {
    let (probe, _) = p
        .passed()?
        .plan
        .android
        .clone()
        .ok_or("the plan says no from_android")?;
    p.phone.probe(&probe)
}

/// The phone brought to its bootloader, from the kept slot's system or from the written root: the step `change`.
fn to_the_bootloader(p: &Promote, change: Change) -> Result<(), String> {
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
        let entered = p.change(change)?;
        return p.sent_to_the_bootloader(|| {
            p.phone.send_system_to_bootloader(&entered, &reboot)?;
            wait_for_the_bootloader(p)
        });
    } else if p.phone.root_answers() {
        let entered = p.change(change)?;
        return p.sent_to_the_bootloader(|| p.phone.root_to_fastboot(&entered));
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
fn start_the_kept_system(p: &Promote, change: Change) -> Result<(), String> {
    let entered = p.change(change)?;
    p.phone.restart_from_fastboot(&entered)?;
    p.phone
        .wait(p.phone.d.table.root_wait, "the kept slot's system", || {
            android_answers(p)
        })
}

/// The command of this machine that makes `slot` current with the phone in its bootloader: it names the phone, so it
/// cannot reach another one.
fn make_active_by_hand(p: &Promote, slot: &str) -> String {
    p.phone
        .lab_argv(&["fastboot", "set-active", "now", slot])
        .join(" ")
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
    let active = make_active_by_hand(p, kept);
    format!(
        "slot {kept} is current and NOT marked: {why}. {where_it_is}: DO NOT RESTART IT as it is - each restart spends a try; `{active}` gives it one again, then, its system up, `{mark}` marks it. HANDS: {}",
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

/// The command of this machine that writes the previous composition back, where this run is gone.
fn writes_the_previous(p: &Promote) -> Result<String, String> {
    let passed = p.passed()?;
    let previous = passed
        .previous
        .as_ref()
        .ok_or("no previous composition is declared (previous_plan)")?;
    Ok(format!(
        "{} run now --plan {} (with {} set to the phone's serial)",
        p.phone
            .d
            .table
            .image_install
            .as_deref()
            .unwrap_or("image-install"),
        previous.file.display(),
        previous.serial_env
    ))
}

/// What puts the phone back, as commands somebody can type where this run is gone.
fn what_puts_it_back(p: &Promote, slots: &Slots) -> Result<Vec<String>, String> {
    let kept = slots.kept.letter();
    let written = slots.kept.other().letter();
    let lab = |words: &[&str]| p.phone.lab_argv(words).join(" ");
    let lines = [
        "where the run was killed, first see that image-install has ended: `pgrep -af 'image-install run now'` names nothing".to_string(),
        format!("before any of the lines below, remove what a run again would trust: `rm -f {}`", marked::file(p).display()),
        format!("to put the phone back on slot {kept} where a run ended without saying how ({{serial}} is [fastboot] serial of device.toml):"),
        format!("  with the phone in its bootloader: {}", lab(&["fastboot", "set-active", "now", kept])),
        format!("  then: {}", lab(&["fastboot", "reboot", "now"])),
        format!("  then, the kept system up: {}", slots.mark_kept.words().join(" ")),
        format!("then, to write what slot {written} held before back to it, the kept system up: {}", writes_the_previous(p)?),
        format!("  then, with the phone in its bootloader: {}", lab(&["fastboot", "set-active", "now", written])),
        format!("  then: {}; and its root up: `{}` on it", lab(&["fastboot", "reboot", "now"]), slots.mark),
        format!("  to reach the bootloader by hand: {}", p.phone.d.table.hands),
    ];
    Ok(lines.iter().map(|l| p.phone.mask(l)).collect())
}

/// The two named writes that make the kept slot the default again: it is made active, and marked successful by its
/// own system; both read back from the bootloader, the phone left in it. The mark is asked again while the system
/// is still coming up. A signal that ends this leaves it owed: the way back does it again.
fn keep(p: &Promote, slots: &Slots, steps: &Keep) -> Result<(), String> {
    // a read the signal cut is why one gets here with a marked slot: no write is begun after a signal
    if let Some(signal) = signalled() {
        return Err(format!("stopped by {signal}: the kept slot is not touched"));
    }
    p.state.borrow_mut().keeping = true;
    let kept = make_kept_and_mark(p, slots, steps);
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
fn keep_again(p: &Promote, slots: &Slots, steps: &Keep) -> Result<(), String> {
    await_the_bootloader(p)
        .and_then(|()| wait_for_the_phone(p))
        // the kept slot is current now, marked or not: the row of the word sent from it, not of the run's first word
        .and_then(|()| to_the_bootloader(p, steps.bootloader))
        .map_err(|e| {
            do_not_restart(
                p,
                slots,
                "The phone could not be brought to its bootloader",
                &e,
            )
        })?;
    keep(p, slots, steps)
}

/// The word to the bootloader was sent from the kept slot's system or from a root of ours.
fn await_the_bootloader(p: &Promote) -> Result<(), String> {
    p.await_the_bootloader(|| Ok(android_answers(p)? || p.phone.root_answers()))
}

fn make_kept_and_mark(p: &Promote, slots: &Slots, steps: &Keep) -> Result<(), String> {
    let entered = p.change(steps.active)?;
    p.phone.set_active(&entered, slots.kept)?;
    start_the_kept_system(p, steps.start).map_err(|e| {
        do_not_restart(
            p,
            slots,
            "The kept system did not come up, the phone is where it stopped",
            &e,
        )
    })?;
    let mark = p.phone.d.argv(slots.mark_kept.words());
    let entered = p.change(steps.mark)?;
    let marked = p
        .phone
        .wait(p.phone.d.table.root_wait, "the kept slot's mark", || {
            p.phone.mark_kept(&entered, &mark)
        });
    let marked_why = marked.err().map_or(String::new(), |e| format!(" ({e})"));
    to_the_bootloader(p, steps.bootloader).map_err(|e| {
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
        p.put_down(&what_puts_it_back(p, &slots)?)?;
        to_the_bootloader(p, BEFORE_THE_WRITE.send)?;
        // read before anything can refuse, so that a phone sent here from our own default can be started again
        let current = p.phone.current_slot()?;
        p.state.borrow_mut().found = Some(current);
        p.phone.is_this_phone()?;
        p.phone.battery_is_enough()?;
        // our own default runs, or an earlier run left the kept slot unmarked
        if current != slots.kept || p.phone.slot_is_good(slots.kept).is_err() {
            keep(p, &slots, &BEFORE_THE_WRITE)?;
        }
        p.phone.slot_is_good(slots.kept)?;
        start_the_kept_system(p, Change::KeptRestart)
            .map_err(|e| did_not_come_up(p, slots.kept, &format!("{e}; nothing was written")))?;
        p.did(KEPT);
        Ok(())
    })
}

/// The bootloader left for a system, where it holds the phone and the current slot is marked successful and is the
/// kept one, or the one this run found it on (our own default), and that system waited for; else said why the phone
/// stays.
fn leave_for_the_kept_system(p: &Promote, slots: &Slots, change: Change) -> Result<(), String> {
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
        start_the_kept_system(p, change)
    } else {
        // our own default, as the phone was found
        let entered = p.change(Change::FoundRestart)?;
        p.phone
            .restart_from_fastboot(&entered)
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
                keep_again(p, &slots, &BEFORE_THE_WRITE)?;
            }
            let sent = p.state.borrow().sent_to_bootloader;
            if sent {
                leave_for_the_kept_system(p, &slots, Change::KeptRestart)?;
            }
            Ok(())
        },
    )
}

fn write(p: &Promote, slots: &Slots) -> Step {
    let name = format!(
        "image-install writes slot {} and reads it back",
        slots.kept.other().letter()
    );
    p.step(Kind::Do, &name, move |p| {
        let passed = p.passed()?;
        p.after(KEPT)?;
        // the slot an earlier mark was about is written anew
        marked::forget(p);
        let entered = p.change(Change::Write)?;
        p.state.borrow_mut().write_sent = true;
        p.phone.image_install(&entered, &passed.plan, &[])?;
        p.did(WRITTEN);
        Ok(())
    })
}

/// `slot` made current from the bootloader, the tries it is then given, and that it is not marked: a marked one
/// would be started for good, with no way to the kept slot.
fn activate(p: &Promote, slots: &Slots, change: Change) -> Result<u32, String> {
    let written = slots.kept.other();
    p.phone.is_this_phone()?;
    match p.phone.battery_is_enough() {
        // the floor keeps a write from being begun; this one has been, and the slot holds the composition again
        Err(why) if matches!(change, Change::PreviousActive) => {
            say!("  {why}");
            say!("  the put-back goes on: a phone half written is worse off refused than tried");
            record("battery", "put-back", &why);
        }
        heard => heard?,
    }
    if p.phone.current_slot()? != slots.kept {
        return Err(format!(
            "the current slot is not {}: the phone is not where the write left it",
            slots.kept.letter()
        ));
    }
    let entered = p.change(change)?;
    p.state.borrow_mut().activation_sent = true;
    p.phone.set_active(&entered, written)?;
    tries_of(p, written)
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
        to_the_bootloader(p, Change::WrittenToBootloader)?;
        activate(p, &slots, Change::WrittenActive)?;
        p.did(ACTIVE);
        Ok(())
    })
}

/// The tries the bootloader gives the slot now active; a slot with none, given up, or marked, is not started.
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
    if successful != "no" {
        return Err(format!(
            "slot {letter} after set_active: successful {successful}: its start would not be counted, and nothing would bring the phone to the other slot"
        ));
    }
    say!("  slot {letter} after set_active: retry count {tries}, unbootable {unbootable}, successful {successful}");
    Ok(tries)
}

/// One counted start of the slot made current, waited for on its root.
fn start_once(p: &Promote, change: Change) -> Result<(), String> {
    let entered = p.change(change)?;
    p.phone.restart_from_fastboot(&entered)?;
    p.phone.wait_for_root()
}

fn start_from_storage(p: &Promote) -> Step {
    let name = "one start from storage, by the bootloader: the written root answers";
    p.step(Kind::Do, name, move |p| {
        p.after(ACTIVE)?;
        start_once(p, Change::WrittenStart)?;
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

/// The table's steps of marking the slot a root runs from, and starting it again.
struct Mark {
    mark: Change,
    bootloader: Change,
    restart: Change,
    /// the plan's sha256 where the mark makes this run's composition the default: read back, it is settled
    settles: Option<String>,
}

/// The root that runs marks its slot, the mark read back from the bootloader, and the slot started again.
fn mark_and_start(p: &Promote, slots: &Slots, steps: Mark) -> Result<(), String> {
    let written = slots.kept.other();
    let entered = p.change(steps.mark)?;
    p.phone.mark_written(&entered, &slots.mark)?;
    let entered = p.change(steps.bootloader)?;
    p.phone.root_to_fastboot(&entered)?;
    let marked = p.phone.slot_flag("slot-successful", written)?;
    if marked != "yes" {
        return Err(format!(
            "slot-successful:{} is {marked} after `{}`: the slot is not marked",
            written.letter(),
            slots.mark
        ));
    }
    if let Some(sha256) = &steps.settles {
        let kept = marked::keep(p, sha256);
        let mut state = p.state.borrow_mut();
        state.marked = true;
        state.marker_kept = kept;
    }
    let entered = p.change(steps.restart)?;
    p.phone.restart_from_fastboot(&entered)?;
    if steps.settles.is_some() {
        p.state.borrow_mut().restart_sent = true;
    }
    Ok(())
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
        let settles = Some(p.passed()?.plan.sha256.clone());
        mark_and_start(
            p,
            &slots,
            Mark {
                mark: Change::WrittenMark,
                bootloader: Change::MarkedToBootloader,
                restart: Change::MarkedRestart,
                settles,
            },
        )?;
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

/// The composition the written slot held before this run, written back from its pack, started once, judged and
/// marked: the phone's own system again, and the kept one behind it.
fn the_previous_again(p: &Promote, slots: &Slots) -> Result<(), String> {
    let passed = p.passed()?;
    let previous = passed
        .previous
        .as_ref()
        .ok_or("no previous composition is declared (previous_plan)")?;
    if !android_answers(p)? {
        return Err("the kept system does not answer".into());
    }
    let entered = p.change(Change::PreviousWrite)?;
    p.phone.image_install(&entered, previous, &[])?;
    to_the_bootloader(p, Change::PreviousToBootloader)?;
    activate(p, slots, Change::PreviousActive)?;
    start_once(p, Change::PreviousStart)?;
    health::verdict(p)?;
    mark_and_start(
        p,
        slots,
        Mark {
            mark: Change::PreviousMark,
            bootloader: Change::PreviousMarkedToBootloader,
            restart: Change::PreviousRestart,
            settles: None,
        },
    )?;
    p.phone.wait_for_root()
}

/// The kept slot made current and marked again where the written one was made active, and its system up: what a
/// write of the previous composition begins from.
fn on_the_kept_again(p: &Promote, slots: &Slots) -> Result<(), String> {
    let activated = p.state.borrow().activation_sent;
    if !activated {
        return leave_for_the_kept_system(p, slots, Change::BackRestart);
    }
    // where it does not come, the word to the bootloader below says so
    let _ = wait_for_the_phone(p);
    to_the_bootloader(p, AFTER_A_FAILURE.send)?;
    keep(p, slots, &AFTER_A_FAILURE)?;
    start_the_kept_system(p, Change::BackRestart).map_err(|e| did_not_come_up(p, slots.kept, &e))
}

/// Said before the put-back begins: what it writes, where, and how long it may take. It is only said: nothing of the
/// put-back waits on it.
fn say_the_put_back(p: &Promote, slots: &Slots) {
    // without a previous composition the step that writes it says so
    let Some(previous) = p.passed().ok().and_then(|passed| passed.previous.clone()) else {
        return;
    };
    let bytes: Result<u64, _> = [&previous.boot.file, &previous.rootfs.file]
        .into_iter()
        .map(|file| std::fs::metadata(file).map(|m| m.len()))
        .sum();
    let size = bytes.map_or("size not read".to_string(), |b| {
        format!("{} MiB", b.div_ceil(1 << 20))
    });
    let line = p.phone.mask(&format!(
        "PUT-BACK begins: image-install writes the previous composition ({size}, {}) to slot {}, which is then started, judged and marked. How long the write takes is not measured, and it is not cut short; each start is waited for up to {} s and judged for up to {} s. Leave the phone and the cable: another Ctrl-C changes nothing, a third leaves the put-back unfinished",
        previous.file.display(),
        slots.kept.other().letter(),
        p.phone.d.table.root_wait,
        p.phone.d.table.verdict_wait
    ));
    say!("{line}");
    record("say", "put-back", &line);
}

/// Whether the put-back has anything to do after the mark was read back. A signal leaves the settled default alone,
/// and so does a restart that could not be sent: the default was not tried. One that was started and does not answer
/// is not settled, and the way back is taken.
fn after_the_mark(p: &Promote, slots: &Slots) -> bool {
    let w = slots.kept.other().letter();
    let (restart_sent, kept) = {
        let state = p.state.borrow();
        (state.restart_sent, state.marker_kept)
    };
    let why = match ended_by() {
        Some(signal) => Some(format!(
            "{signal} came after the mark of slot {w} was read back"
        )),
        None => (!restart_sent)
            .then(|| format!("slot {w} is marked, and the restart could not be sent")),
    };
    if let Some(why) = why {
        let restart = p.phone.lab_argv(&["fastboot", "reboot", "now"]).join(" ");
        let again = if kept {
            "run this again, it only looks"
        } else {
            "DO NOT run this again before the default is seen to run: that the mark was read back could not be kept, and a run again writes anew"
        };
        say!("{}", p.phone.mask(&format!(
            "{why}: the default is settled, and nothing more is written or sent. Marked, its own restart was not seen: {again}. Where the phone stays in its bootloader, `{restart}` starts it"
        )));
        return false;
    }
    marked::forget(p);
    say!("the default is not settled: slot {w} is marked and did not come up, and a marked slot has no tries left to fall through. The way back is taken, by HANDS first where the phone answers nothing: {}", p.phone.d.table.hands);
    true
}

/// After a failure: where nothing was written by this run, nothing; else the kept slot again, and then the previous
/// composition on the written one. After the written slot's mark was read back, a signal leaves all as it is.
fn put_back(p: &Promote, slots: &Slots) -> Step {
    let slots = slots.clone();
    let name = format!(
        "put back: slot {} again, then the previous composition written back to slot {}",
        slots.kept.letter(),
        slots.kept.other().letter()
    );
    p.step(Kind::Do, &name, move |p| {
        p.say_where_it_stopped();
        let kept = slots.kept.letter();
        let written = slots.kept.other().letter();
        if !p.state.borrow().write_sent {
            say!("nothing was changed by this run: the phone is left as it is");
            return Ok(());
        }
        let marked = p.state.borrow().marked;
        if marked && !after_the_mark(p, &slots) {
            return Ok(());
        }
        say_the_put_back(p, &slots);
        on_the_kept_again(p, &slots)
            .and_then(|()| the_previous_again(p, &slots))
            .map_err(|why| {
                let active = make_active_by_hand(p, kept);
                format!(
                    "what slot {written} held before was NOT written back: {why}. The phone is where this stopped, and slot {kept} is never written: `{active}` brings its system back. What writes slot {written} back is in the log (`put-back`)"
                )
            })?;
        say!("put back: the previous composition is on slot {written}, started and marked");
        Ok(())
    })
}
