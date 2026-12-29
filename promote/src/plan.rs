//! The one place that reads image-install's plan, through image-install's own library: what it writes where, the
//! images by their sums, and how the run it makes ends. The procedure holds it to the lab's declared writes; a
//! change of the plan's shape is a change here and nowhere else.

use crate::declared::{Declared, Shape, ToPhone};
use image_install::battery::NotPassed;
use image_install::install::{After, Install};
use image_install::slot::SlotStep;
use std::path::PathBuf;

/// The name of the boot image and of the root's filesystem image in a plan.
const BOOT: &str = "boot";
const ROOTFS: &str = "rootfs";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Image {
    pub file: PathBuf,
    pub sha256: String,
}

/// One write of the plan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Write {
    /// the image written: `boot` or `rootfs`
    pub image: String,
    /// `NAME_{other}` or a partlabel
    pub to: String,
    /// for a partition by name: the file that puts it back, where one does
    pub put_back_by: Option<String>,
}

#[derive(Debug, Clone)]
pub struct Plan {
    pub file: PathBuf,
    /// of the plan's file: what a record of a run or of a reading names
    pub sha256: String,
    pub boot: Image,
    pub rootfs: Image,
    /// in the order written
    pub writes: Vec<Write>,
    /// a phone in Android: the plan's own commands that ask it and send it to its bootloader
    pub android: Option<(Vec<String>, Vec<String>)>,
    /// the variable image-install reads the phone's serial from
    pub serial_env: String,
    /// for a write by name: how long after its end the writer still holds the phone (its lease's reach)
    pub writer_reach: u32,
    /// the plan's way back files, one for each partition a file puts back
    pub way_back: Vec<PutBack>,
    /// the device the plan is for, by its codename
    pub device: String,
    /// where it asks the battery: what its run does with an answer that does not pass
    pub battery: Option<NotPassed>,
}

/// A file of this machine that puts a partition back.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PutBack {
    pub partition: String,
    pub file: String,
    pub sha256: String,
}

/// The write's own plan, read and held to what the lab declares: it writes exactly the declared writes, leaves the
/// phone where the procedure takes over, and keeps its way home. It is held to the battery's floor: a plan that goes
/// on past it is a put-back's.
pub fn read(d: &Declared) -> Result<Plan, String> {
    let plan = read_at(d, d.path(&d.table.plan))?;
    match plan.battery {
        Some(NotPassed::GoesOn) => Err(format!(
            "{}: it says [install.battery] not_passed = \"goes on\", so it is a put-back's plan: a write is held to the battery's floor (make its plan without --put-back)",
            plan.file.display()
        )),
        _ => Ok(plan),
    }
}

/// With slots, the plan of the previous composition (`previous_plan`), held as the write's own is. It is run on a
/// phone that may be half written, so one that asks the battery goes on whatever the answer: a plan that would refuse
/// is not a way back.
pub fn read_previous(d: &Declared, file: PathBuf) -> Result<Plan, String> {
    let previous = read_at(d, file)?;
    match previous.battery {
        Some(NotPassed::Refuses) => Err("it asks the battery and does not say [install.battery] not_passed = \"goes on\": under the floor, or with no answer, the put-back would be refused - make it with `image-install plan now ... --put-back` in the previous pack's folder (install-steps-put-back.toml)".into()),
        Some(NotPassed::GoesOn) | None => Ok(previous),
    }
}

/// A plan of this phone, read and held to what the lab declares.
fn read_at(d: &Declared, file: PathBuf) -> Result<Plan, String> {
    let text = std::fs::read_to_string(&file)
        .map_err(|e| format!("cannot read the plan {}: {e}", file.display()))?;
    let install = image_install::install::read(&text)?.install;
    let image = |name: &str| {
        install
            .image
            .iter()
            .find(|m| m.name == name)
            .map(|m| Image {
                file: PathBuf::from(&m.file),
                sha256: m.sha256.clone(),
            })
            .ok_or_else(|| format!("the plan lists no image {name:?}"))
    };
    let (writes, way_back, writer_reach) = match d.shape {
        Shape::Slots(_) => (slot_writes(&install)?, Vec::new(), 0),
        Shape::Partitions => {
            let (writes, way_back) = partition_writes(d, &install)?;
            let reach = install
                .lease
                .as_ref()
                .ok_or("the plan of writes keeps no lease")?
                .reach;
            (writes, way_back, reach)
        }
    };
    held_to_the_declared(d, &writes)?;
    // the procedure's moments name the first write by name the boot partition: the lab names them in the plan's order
    if matches!(d.shape, Shape::Partitions) && writes.iter().map(|w| &w.to).ne(d.writes.iter()) {
        return Err(format!(
            "[procedures.promote] writes names {}, and the plan writes {} in that order: name them as they are written",
            d.writes.join(" "),
            writes.iter().map(|w| w.to.as_str()).collect::<Vec<_>>().join(" ")
        ));
    }
    if install.after != After::Stay {
        return Err("the plan's after is not \"stay\": it would take the phone back after a good write, and the procedure takes over where the plan ends".into());
    }
    let android = install
        .from_android
        .as_ref()
        .map(|a| {
            let to_phone = |argv: &[String]| {
                ToPhone::parse(argv.to_vec())
                    .map(|c| d.argv(c.words()))
                    .map_err(|e| format!("the plan's [install.from_android]: {e}"))
            };
            Ok::<_, String>((to_phone(&a.probe)?, to_phone(&a.reboot)?))
        })
        .transpose()?;
    if matches!(d.shape, Shape::Slots(_)) && android.is_none() {
        return Err(
            "the plan says no [install.from_android]: the kept slot's system is asked by it".into(),
        );
    }
    // a write of the root alone lists no boot image: the one that stays on the boot partition is the lab's
    let boot = if writes.iter().any(|w| w.image == BOOT) || matches!(d.shape, Shape::Slots(_)) {
        image(BOOT)?
    } else {
        kept_boot(d)?
    };
    Ok(Plan {
        sha256: crate::sum::of_file(&file)?,
        boot,
        rootfs: image(ROOTFS)?,
        writes,
        android,
        serial_env: install.serial_env.clone(),
        battery: install.battery.as_ref().map(|b| b.not_passed),
        device: install.device.clone(),
        writer_reach,
        way_back,
        file,
    })
}

/// The boot image a write of the root alone keeps: the written one where the lab names it (`word`), else the
/// candidate's own.
fn kept_boot(d: &Declared) -> Result<Image, String> {
    let name = d.table.word.as_ref().unwrap_or(&d.table.candidate);
    let image = d.image(name)?;
    let sha256 = image.sha256.ok_or(format!(
        "device.toml declares no [images.{name}] sha256: the kept boot partition is held to it"
    ))?;
    Ok(Image {
        file: image.path,
        sha256,
    })
}

/// A slot phone's plan writes and does nothing else: the procedure makes the slot active and puts it back itself.
fn slot_writes(i: &Install) -> Result<Vec<Write>, String> {
    if i.partition_write.is_some() || i.slot_step.is_empty() {
        return Err("the plan writes no slot: [procedures.promote] writes names a slot's partitions, so the plan is install-steps.toml".into());
    }
    // image-install runs no plan without it: said here, before the phone is restarted
    image_install::slot::target_of(i).map_err(|e| format!("the plan: {e}"))?;
    i.slot_step
        .iter()
        .map(|step| match step {
            SlotStep::Write { image, to, .. } => Ok(Write {
                image: image.clone(),
                to: to.said(),
                put_back_by: None,
            }),
            SlotStep::Activate => Err("the plan activates the slot it writes: the procedure makes it active itself, after the write is read back (declare the writes alone, no `activate` and no `start`)".to_string()),
            SlotStep::Start | SlotStep::StartAndStay => Err("the plan starts the slot it writes: the procedure's start from storage is the phone's own (declare the writes alone, no `activate` and no `start`)".to_string()),
        })
        .collect()
}

/// The writes of a plan by name, and its way back files.
fn partition_writes(d: &Declared, i: &Install) -> Result<(Vec<Write>, Vec<PutBack>), String> {
    let w = i
        .partition_write
        .as_ref()
        .ok_or("the plan writes no partition by name: the plan is install-write.toml")?;
    // the fields a way back file says are read off the type's own serialized form: they have no accessor
    let way_back: Vec<(String, String, String)> = w
        .way_back_files
        .iter()
        .map(|f| {
            let said = serde_json::to_value(f).map_err(|e| e.to_string())?;
            let key = |k: &str| {
                said[k]
                    .as_str()
                    .map(str::to_string)
                    .ok_or(format!("a way back file of the plan says no {k}"))
            };
            Ok((key("partlabel")?, key("file")?, key("sha256")?))
        })
        .collect::<Result<_, String>>()?;
    let writes: Vec<Write> = w
        .partition
        .iter()
        .map(|p| Write {
            image: p.write().to_string(),
            to: p.partlabel().as_str().to_string(),
            put_back_by: way_back
                .iter()
                .find(|(label, _, _)| label == p.partlabel().as_str())
                .map(|(_, file, _)| file.clone()),
        })
        .collect();
    let images: Vec<&str> = writes.iter().map(|w| w.image.as_str()).collect();
    if images != [BOOT, ROOTFS] && images != [ROOTFS] {
        return Err("the plan writes the boot image first and then the root, or the root alone with the boot partition kept, one partition each: surya-lab procedures/first-write.md has why".into());
    }
    // the root may be said to have nothing that puts it back; the boot partition may not: without it nothing starts
    if let Some(boot) = writes
        .first()
        .filter(|w| w.image == BOOT && w.put_back_by.is_none())
    {
        return Err(format!(
            "the plan puts nothing back on {}, which takes the boot image: a phone without slots is written only where its boot partition has a way back",
            boot.to
        ));
    }
    let back_on = i.way_back.back_on.clone().unwrap_or_default();
    let by_fastboot = back_on.first().is_some_and(|p| {
        PathBuf::from(p)
            .file_name()
            .is_some_and(|n| n == "fastboot")
    }) && back_on
        .windows(2)
        .any(|w| w[0] == "-s" && d.argv(&w[1..])[0] == d.serial)
        && back_on.windows(2).any(|w| w == ["getvar", "product"]);
    if !by_fastboot {
        return Err(format!(
            "the plan's back_on is {back_on:?}: during a write the phone's home is its bootloader, asked by its serial (fastboot -s {{serial}} getvar product), never the system the write replaces"
        ));
    }
    Ok((
        writes,
        way_back
            .into_iter()
            .map(|(partition, file, sha256)| PutBack {
                partition,
                file,
                sha256,
            })
            .collect(),
    ))
}

/// Neither more nor fewer partitions than the lab names.
fn held_to_the_declared(d: &Declared, writes: &[Write]) -> Result<(), String> {
    if let Some(w) = writes.iter().find(|w| !d.writes.contains(&w.to)) {
        return Err(format!(
            "the plan writes {}, which [procedures.promote] writes does not name ({}): nothing is written",
            w.to,
            d.writes.join(", ")
        ));
    }
    if let Some(named) = d
        .writes
        .iter()
        .find(|n| writes.iter().filter(|w| &w.to == *n).count() != 1)
    {
        return Err(format!(
            "the plan does not write {named} once, and [procedures.promote] writes names it"
        ));
    }
    if let Some(w) = writes.iter().find(|w| w.image != BOOT && w.image != ROOTFS) {
        return Err(format!(
            "the plan writes an image {:?}: a default is a boot image and a root",
            w.image
        ));
    }
    Ok(())
}
