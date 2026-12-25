//! The write on a phone without slots: the boot partition first, the written boot image started from memory, then
//! the root's partition, each written and read back by image-install by its name; the start from storage judged.
//! Nothing puts the old content back: a start that does not hold leaves the phone in its bootloader, saying what the
//! storage holds. The order and its grounds: surya-lab procedures/first-write.md.
//!
//! On a later default the new boot image finds the old default's root and enters it, after its write and from memory:
//! it is sent back to the bootloader by the word, and the write goes on.

use crate::rows::{NamedMoment, Table};
use crate::{health, Promote};
use lpoco_attended::{group, record, run_group, say, Kind, Step};

const READY: &str = "in the bootloader";
const BOOT: &str = "the boot partition is written";
const MEMORY: &str = "the written boot image starts from memory";
const ROOT: &str = "the root is written";
const STARTED: &str = "started from storage";
const HEALTHY: &str = "healthy from storage";

pub fn run(p: &Promote) {
    run_group(group("before the write", [p.gate(), ready(p)]).way_back(as_it_was_found(p)));
    run_group(
        group(
            "the new default",
            [
                write_boot(p),
                from_memory(p),
                write_root(p),
                start_from_storage(p),
                healthy(p),
                compared(p),
            ],
        )
        .way_back(rest_in_fastboot(p)),
    );
    run_group(group("the default holds", [holds(p)]).settling());
}

fn enter(p: &Promote, moment: NamedMoment) {
    let row = Table::of(&p.phone.d).named(moment);
    p.enter(row);
}

/// The partition of the n-th write, in the declared order (boot, then the root).
fn label(p: &Promote, n: usize) -> Result<String, String> {
    Ok(p.passed()?.plan.writes[n].to.clone())
}

fn ready(p: &Promote) -> Step {
    p.step(
        Kind::Do,
        "the phone in its bootloader: its product, its battery",
        |p| {
            p.passed()?;
            p.put_down(&what_puts_it_back(p)?)?;
            enter(p, NamedMoment::Untouched);
            if !p.phone.in_fastboot()? {
                if !p.phone.root_answers() {
                    return Err(format!(
                        "the phone is neither in its bootloader nor answering as the written root; HANDS: {}",
                        p.phone.d.table.hands
                    ));
                }
                p.sent_to_the_bootloader(|| p.phone.root_to_fastboot())?;
            }
            p.phone.is_this_phone()?;
            p.phone.battery_is_enough()?;
            p.did(READY);
            Ok(())
        },
    )
}

/// A refusal before any write: a phone this run sent to its bootloader is started again as it was.
fn as_it_was_found(p: &Promote) -> Step {
    p.step(
        Kind::Do,
        "where nothing was written, start a phone this run sent to its bootloader again",
        |p| {
            let (written, sent) = {
                let s = p.state.borrow();
                (s.write_sent, s.sent_to_bootloader)
            };
            if written || !sent {
                return Ok(());
            }
            p.await_the_bootloader(|| Ok(p.phone.root_answers()))?;
            if p.phone.in_fastboot()? {
                p.phone.restart_from_fastboot()?;
                say!("nothing was written: the phone is started again, as it was found");
            }
            Ok(())
        },
    )
}

/// One partition written: the phone is this one, in its bootloader, with the battery for it.
fn about_to_write(p: &Promote) -> Result<(), String> {
    if !p.phone.in_fastboot()? {
        return Err("the phone is not in its bootloader: nothing is written".into());
    }
    p.phone.is_this_phone()?;
    p.phone.battery_is_enough()
}

/// The written boot image comes to the bootloader by itself, or enters a root of ours that stands (a later default)
/// and is sent there by the word.
fn back_in_the_bootloader(p: &Promote) -> Result<(), String> {
    p.phone.wait(
        p.phone.d.table.fastboot_wait,
        "the bootloader or the root",
        || Ok(p.phone.in_fastboot()? || p.phone.root_answers()),
    )?;
    if !p.phone.in_fastboot()? {
        p.phone.root_to_fastboot()?;
    }
    Ok(())
}

fn write_boot(p: &Promote) -> Step {
    p.step(
        Kind::Do,
        "image-install writes the boot partition and reads it back",
        |p| {
            let passed = p.passed()?;
            p.after(READY)?;
            about_to_write(p)?;
            let label = label(p, 0)?;
            enter(p, NamedMoment::WritingBoot);
            p.state.borrow_mut().write_sent = true;
            p.phone
                .image_install(&passed.plan, &["--partition", &label])?;
            enter(p, NamedMoment::BootWritten);
            // the writer's lease lapses, and the bootloader starts what was just written
            back_in_the_bootloader(p).map_err(|e| {
                format!("the written boot image did not come to the bootloader: {e}")
            })?;
            p.did(BOOT);
            Ok(())
        },
    )
}

fn from_memory(p: &Promote) -> Step {
    p.step(
        // it starts the phone: it changes what runs, though it writes nothing
        Kind::Do,
        "the written boot image, started from memory, comes to the bootloader",
        |p| {
            let passed = p.passed()?;
            p.after(BOOT)?;
            let file = passed.plan.boot.file.display().to_string();
            let said = p.phone.lab(&["fastboot", "boot", "now", &file])?;
            say!("{}", said.trim_end());
            if !said.contains("left fastboot") {
                return Err(format!(
                    "the written boot image did not start from memory: {}",
                    said.trim()
                ));
            }
            back_in_the_bootloader(p)?;
            p.did(MEMORY);
            Ok(())
        },
    )
}

fn write_root(p: &Promote) -> Step {
    p.step(
        Kind::Do,
        "image-install writes the root's partition and reads it back",
        |p| {
            let passed = p.passed()?;
            p.after(MEMORY)?;
            about_to_write(p)?;
            let label = label(p, 1)?;
            enter(p, NamedMoment::WritingRoot);
            p.phone
                .image_install(&passed.plan, &["--partition", &label])?;
            enter(p, NamedMoment::BothWritten);
            p.state.borrow_mut().root_written = true;
            p.did(ROOT);
            Ok(())
        },
    )
}

fn start_from_storage(p: &Promote) -> Step {
    p.step(
        Kind::Do,
        "one start from storage: the written root answers",
        |p| {
            p.after(ROOT)?;
            // nothing is sent: the writer's lease lapses and the bootloader starts the written boot image
            p.phone.wait_for_root()?;
            p.did(STARTED);
            Ok(())
        },
    )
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
            enter(p, NamedMoment::Healthy);
            p.did("as from memory");
            Ok(())
        },
    )
}

fn holds(p: &Promote) -> Step {
    p.step(Kind::Check, "the written default answers", |p| {
        p.after("as from memory")?;
        p.phone.wait_for_root()?;
        p.did("the default holds");
        Ok(())
    })
}

/// What puts the written partitions back: each file and its sum, and the command the lab declares.
fn what_puts_it_back(p: &Promote) -> Result<Vec<String>, String> {
    let passed = p.passed()?;
    let mut lines = vec!["to put back what was written:".to_string()];
    for write in &passed.plan.writes {
        let back = passed
            .plan
            .way_back
            .iter()
            .find(|f| f.partition == write.to);
        lines.push(match back {
            Some(f) => format!("  {}: {} (sha256 {})", f.partition, f.file, f.sha256),
            None => format!("  {}: nothing puts it back", write.to),
        });
    }
    if let Some(put_back) = &p.phone.d.table.put_back {
        lines.push(format!(
            "  run, with the phone in its bootloader: {put_back}"
        ));
    }
    lines.push(format!(
        "  to reach the bootloader by hand: {}",
        p.phone.d.table.hands
    ));
    Ok(lines.iter().map(|l| p.phone.mask(l)).collect())
}

/// Said and logged again where the run stops with something written.
fn say_what_puts_it_back(p: &Promote) -> Result<(), String> {
    for line in what_puts_it_back(p)? {
        say!("{line}");
        record("put-back", "", &line);
    }
    Ok(())
}

/// After a failure: nothing is put back and no partition is written; a phone that runs a root of ours is sent to
/// its bootloader by the word, and what the storage holds is said.
fn rest_in_fastboot(p: &Promote) -> Step {
    p.step(
        Kind::Do,
        "leave the phone in its bootloader where a write was begun, and say what the storage holds",
        |p| {
            p.say_where_it_stopped();
            if !p.state.borrow().write_sent {
                say!("nothing was written: nothing to do");
                return Ok(());
            }
            say_what_puts_it_back(p)?;
            // a writer still holding the phone lets its lease lapse, and the written boot image comes by its word
            let _ = p.phone.wait(
                p.phone.d.table.fastboot_wait,
                "the bootloader or the root",
                || Ok(p.phone.in_fastboot()? || p.phone.root_answers()),
            );
            if p.phone.in_fastboot()? {
                say!("the phone is in its bootloader and stays there");
                return Ok(());
            }
            if p.phone.root_answers() {
                if p.state.borrow().root_written {
                    enter(p, NamedMoment::Unhealthy);
                }
                p.phone.root_to_fastboot()?;
                say!("the phone is in its bootloader, by the word; the storage holds what the moment above says");
                return Ok(());
            }
            Err(format!(
                "the phone neither answers nor is in its bootloader: nothing is sent to it (the writer may still hold it until its lease lapses); HANDS: {}",
                p.phone.d.table.hands
            ))
        },
    )
}
