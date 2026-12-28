//! The write on a phone without slots. Two plans: the boot partition and the root's (the boot partition first, the
//! written boot image started from memory, then the root's partition), or the root's alone, the boot partition kept
//! and its sum read before and after. Each partition is written and read back by image-install by its name; the start
//! from storage judged. Nothing puts the old content back: a start that does not hold leaves the phone in its
//! bootloader, saying what the storage holds. The order and its grounds: surya-lab procedures/first-write.md. Every
//! change takes its row of the table ([`crate::rows`]).
//!
//! On a later default the new boot image finds the old default's root and enters it, after its write and from memory:
//! it is sent back to the bootloader by the word, and the write goes on.

use crate::rows::{Change, Plan};
use crate::{health, Promote};
use lpoco_attended::{group, record, run_group, say, Kind, Step};

const READY: &str = "in the bootloader";
const BOOT: &str = "the boot partition is written";
const MEMORY: &str = "the written boot image starts from memory";
const ROOT: &str = "the root is written";
const STARTED: &str = "started from storage";
const KEPT_BOOT: &str = "the boot partition is as it was";
const HEALTHY: &str = "healthy from storage";

pub fn run(p: &Promote) {
    run_group(group("before the write", [p.gate(), ready(p)]).way_back(as_it_was_found(p)));
    let steps = match p.phone.d.plan_kind() {
        Plan::RootOnly => vec![
            from_memory(p),
            write_root(p),
            start_from_storage(p),
            boot_as_it_was(p),
            healthy(p),
            compared(p),
        ],
        _ => vec![
            write_boot(p),
            from_memory(p),
            write_root(p),
            start_from_storage(p),
            healthy(p),
            compared(p),
        ],
    };
    run_group(group("the new default", steps).way_back(rest_in_fastboot(p)));
    run_group(group("the default holds", [holds(p)]).settling());
}

fn root_only(p: &Promote) -> bool {
    p.phone.d.plan_kind() == Plan::RootOnly
}

/// The partition of the boot image where the plan writes it, or keeps it: the root's is the last write.
fn root_label(p: &Promote) -> Result<String, String> {
    let passed = p.passed()?;
    let root = passed.plan.writes.last().ok_or("the plan writes nothing")?;
    Ok(root.to.clone())
}

/// The kept boot partition holds the plan's boot image, byte for byte as far as it goes, read by the root the phone
/// runs.
fn the_kept_boot_is_the_plans(p: &Promote, when: &str) -> Result<(), String> {
    let passed = p.passed()?;
    let image = &passed.plan.boot;
    let length = std::fs::metadata(&image.file)
        .map_err(|e| format!("cannot read {}: {e}", image.file.display()))?
        .len();
    let partition = p.phone.d.boot_partition();
    let sum = p.phone.partition_sum(partition, length).map_err(|e| {
        format!("the sum of {partition} {when} the write of the root was not read: {e}")
    })?;
    if sum != image.sha256 {
        return Err(format!(
            "{when} the write of the root, {partition} begins with {sum}, and the plan's boot image is {}: the boot partition is not the kept one",
            image.sha256
        ));
    }
    say!("  {partition} {when} the write of the root: the plan's boot image, {sum}");
    record("sum", partition, &sum);
    Ok(())
}

fn ready(p: &Promote) -> Step {
    p.step(
        Kind::Do,
        "the phone in its bootloader: its product, its battery",
        |p| {
            p.passed()?;
            p.put_down(&what_puts_it_back(p)?)?;
            if root_only(p) {
                p.change(Change::BootSumBefore)?;
                if !p.phone.root_answers() {
                    return Err("the boot partition's sum is read by the root the phone runs, and none answers: nothing is written".into());
                }
                the_kept_boot_is_the_plans(p, "before")?;
            }
            if !p.phone.in_fastboot()? {
                if !p.phone.root_answers() {
                    return Err(format!(
                        "the phone is neither in its bootloader nor answering as the written root; HANDS: {}",
                        p.phone.d.table.hands
                    ));
                }
                let entered = p.change(Change::ToBootloader)?;
                p.sent_to_the_bootloader(|| p.phone.root_to_fastboot(&entered))?;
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
                let entered = p.change(Change::RestartUnwritten)?;
                p.phone.restart_from_fastboot(&entered)?;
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
/// and is sent there by the word: the step `change`.
fn back_in_the_bootloader(p: &Promote, change: Change) -> Result<(), String> {
    p.phone.wait(
        p.phone.d.table.fastboot_wait,
        "the bootloader or the root",
        || Ok(p.phone.in_fastboot()? || p.phone.root_answers()),
    )?;
    if !p.phone.in_fastboot()? {
        let entered = p.change(change)?;
        p.phone.root_to_fastboot(&entered)?;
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
            let label = p.phone.d.boot_partition().to_string();
            let entered = p.change(Change::WriteBoot)?;
            p.state.borrow_mut().write_sent = true;
            p.phone
                .image_install(&entered, &passed.plan, &["--partition", &label])?;
            // the writer's lease lapses, and the bootloader starts what was just written
            back_in_the_bootloader(p, Change::BootToBootloader).map_err(|e| {
                format!("the written boot image did not come to the bootloader: {e}")
            })?;
            p.did(BOOT);
            Ok(())
        },
    )
}

fn from_memory(p: &Promote) -> Step {
    let before = if root_only(p) { READY } else { BOOT };
    p.step(
        // it starts the phone: it changes what runs, though it writes nothing
        Kind::Do,
        "the written boot image, started from memory, comes to the bootloader",
        move |p| {
            let passed = p.passed()?;
            p.after(before)?;
            let file = passed.plan.boot.file.display().to_string();
            let entered = p.change(Change::FromMemory)?;
            let said = p.phone.boot_from_memory(&entered, &file)?;
            say!("{}", said.trim_end());
            if !said.contains("left fastboot") {
                return Err(format!(
                    "the written boot image did not start from memory: {}",
                    said.trim()
                ));
            }
            back_in_the_bootloader(p, Change::MemoryToBootloader)?;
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
            let label = root_label(p)?;
            let entered = p.change(Change::WriteRoot)?;
            p.state.borrow_mut().write_sent = true;
            p.phone
                .image_install(&entered, &passed.plan, &["--partition", &label])?;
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
            // nothing is sent: the writer's lease lapses and the bootloader starts what stands on the boot partition
            p.change(Change::StartWritten)?;
            p.phone.wait_for_root()?;
            p.did(STARTED);
            Ok(())
        },
    )
}

fn boot_as_it_was(p: &Promote) -> Step {
    p.step(
        Kind::Check,
        "the boot partition is as it was, by its sum",
        |p| {
            p.after(STARTED)?;
            p.change(Change::BootSumAfter)?;
            the_kept_boot_is_the_plans(p, "after")?;
            p.did(KEPT_BOOT);
            Ok(())
        },
    )
}

fn healthy(p: &Promote) -> Step {
    let before = if root_only(p) { KEPT_BOOT } else { STARTED };
    p.step(
        Kind::Check,
        "the start from storage is healthy, 0 fail",
        move |p| {
            p.after(before)?;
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

/// What brings the phone home: before the first write a restart, after it the files and the command that put the
/// written partitions back.
fn what_puts_it_back(p: &Promote) -> Result<Vec<String>, String> {
    let passed = p.passed()?;
    let mut lines = vec![
        format!(
            "before image-install has written anything (no `run now ... --partition` line in this log), this brings the phone back as it was, from its bootloader: {}",
            p.phone.lab_argv(&["fastboot", "reboot", "now"]).join(" ")
        ),
        "where the run was killed, first see that image-install has ended: `pgrep -af 'image-install run now'` names nothing".to_string(),
        "to put back what was written:".to_string(),
    ];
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
                let written = p.state.borrow().root_written;
                let change = if written {
                    Change::UnhealthyToBootloader
                } else if root_only(p) {
                    Change::MemoryToBootloader
                } else {
                    Change::BootToBootloader
                };
                let entered = p.change(change)?;
                p.phone.root_to_fastboot(&entered)?;
                let holds = if written {
                    "the storage holds the candidate: its root written, the boot image that enters it"
                } else {
                    "the storage holds what the step above says"
                };
                say!("the phone is in its bootloader, by the word; {holds}");
                return Ok(());
            }
            Err(format!(
                "the phone neither answers nor is in its bootloader: nothing is sent to it (the writer may still hold it until its lease lapses); HANDS: {}",
                p.phone.d.table.hands
            ))
        },
    )
}
