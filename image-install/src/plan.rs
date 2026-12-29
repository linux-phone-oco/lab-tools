//! The plan: how the images of an image set reach the device, as the declaration's [install] says - install.toml (the
//! boot from RAM, and the push and entry of the root) and the plans of the declared steps, each in the words
//! `install::read` accepts, with the images' sha256 the set says. What makes the images is not named here: the set
//! and the declaration are all a plan is made from (`images_of`, `write_plan`).

use crate::battery::NotPassed;
use crate::declaration::{self, Declaration};
use crate::install::{
    self, Compression, Connection, Enter, Image, Install, Plan, RootConnection, Step, StepAction,
    Transport, WayBack, WayBackAction,
};
use crate::install_tables::{self, DeclaredInstall, Identity, InstallTables, Root};
use crate::lease::Lease;
use crate::partition_run;
use crate::partition_write;
use crate::schema;
use crate::slot::{self, SlotStep, SlotStepText};
use crate::slot_start::{PartitionRoot, ToBootloader};
use image_set::{digest, ImageSet};
use std::fs;
use std::path::Path;

/// One image a plan names: its file and its sha256.
pub type Measured = (String, String);

/// The three images a plan can name, by what each is of the image set.
pub struct Images {
    pub rootfs: Measured,
    pub boot: Measured,
    pub root: Measured,
}

/// The images of a set, each the file beside the set's own (`set_file`), for the device of `codename`. Refused: a set
/// for another device, one that lists no file of one of the three names or in another form than the plan carries it
/// in (a pack's set has all three; the root image or the boot image made alone has one).
pub fn images_of(codename: &str, set_file: &Path, set: &ImageSet) -> Result<Images, String> {
    let at = set_file.display();
    if set.compatible != codename {
        return Err(format!(
            "{at}: the set is for {}, the declaration is of {codename}",
            set.compatible
        ));
    }
    let absolute = std::path::absolute(set_file).map_err(|e| format!("{at}: {e}"))?;
    let folder = absolute
        .parent()
        .ok_or(format!("{at}: it is in no folder"))?;
    let of = |name: &str, format: &str| -> Result<Measured, String> {
        let file = set.files.iter().find(|f| f.name == name).ok_or(format!(
            "{at}: it lists no {name} (a plan is made of the files of a pack: rootfs, boot and root)"
        ))?;
        if file.format != format {
            return Err(format!(
                "{at}: {name} is {}, and a plan carries it as {format}",
                file.format
            ));
        }
        let path = folder.join(file.filename.as_str());
        Ok((
            path.to_string_lossy().into_owned(),
            file.sha256.as_str().to_string(),
        ))
    };
    Ok(Images {
        rootfs: of("rootfs", "ext4")?,
        boot: of("boot", "android-bootimg")?,
        root: of("root", "tar+gzip")?,
    })
}

/// A declaration no plan can be made from is refused, then what it says of the install is said - the previous forms
/// it is written in and the lease the plan carries. It needs no image: `image-install check --image` asks it before
/// anything is built.
pub fn rehearse(file: &str, declaration: &str, image: Option<&str>) -> Result<(), String> {
    let decl = install_tables::check(declaration).map_err(|e| format!("{file}: {e}"))?;
    if says_no_install(&decl) {
        return Ok(());
    }
    // the plans are made once, only to refuse a declaration one cannot be planned from
    plan_text_for_image(declaration, &Images::unmeasured(), image)
        .and_then(|_| write_plan_text_for_image(declaration, &Images::unmeasured()))
        .and_then(|_| root_plan_text_for_image(declaration, &Images::unmeasured(), image))
        .map_err(|e| format!("{file}: {e}"))?;
    for form in decl.previous_forms() {
        say(&format!("warning: {file}: {}", form.warning()));
    }
    say(&lease_said(&decl, image)?);
    Ok(())
}

/// Whether a declaration says nothing of how an image reaches the device: no `[install]`, and no `[boot] back_wait`.
/// Its images are made and no plan of them is. One that says either is planned from, or refused.
fn says_no_install(decl: &DeclaredInstall) -> bool {
    decl.install.is_none() && decl.back_wait().is_err()
}

/// Refuses a declaration that has `[install]` and does not say how long the way back waits, which every plan carries.
/// `image-install check --device` asks it, so that check passes nothing a plan refuses for it.
pub fn way_back_waits(file: &str, declaration: &str) -> Result<(), String> {
    let decl = install_tables::check(declaration).map_err(|e| format!("{file}: {e}"))?;
    if says_no_install(&decl) {
        return Ok(());
    }
    decl.back_wait()
        .map(drop)
        .map_err(|e| refusal(file, "boot.back_wait", e))
}

/// What `image-install check --device` asks of a declaration: its [install] reads and says how long the way back
/// waits, and a plan of it is made, as `plan` will: of the image named, or of each image that declares a lease where
/// none is named (a set then has to name its image), or of no named image where the device declares no lease.
pub fn check_declaration(file: &str, declaration: &str, image: Option<&str>) -> Result<(), String> {
    way_back_waits(file, declaration)?;
    if image.is_some() {
        return rehearse(file, declaration, image);
    }
    let decl = install_tables::check(declaration).map_err(|e| format!("{file}: {e}"))?;
    let leased: Vec<&str> = decl
        .install
        .iter()
        .flat_map(|i| i.lease.by_image().keys().map(String::as_str))
        .collect();
    if leased.is_empty() {
        return rehearse(file, declaration, None);
    }
    leased
        .iter()
        .try_for_each(|image| rehearse(file, declaration, Some(image)))?;
    say(&format!(
        "note: {file}: a plan needs the name of its image in the set: this device declares a lease per image"
    ));
    Ok(())
}

/// Which lease the plan carries, said with the plan: an image named with a slip makes a plan without one.
fn lease_said(decl: &DeclaredInstall, image: Option<&str>) -> Result<String, String> {
    let Some(tables) = &decl.install else {
        return Ok("lease: none (the declaration has no [install])".into());
    };
    let of = image.map_or(String::new(), |i| format!(" for image {i}"));
    if let Some(l) = tables.lease.of(image)? {
        return Ok(format!(
            "lease{of}: {} every {} s, {} s ahead, never past {} s of uptime",
            l.path, l.period, l.reach, l.hard_limit
        ));
    }
    let others: Vec<&str> = tables.lease.by_image().keys().map(String::as_str).collect();
    Ok(if others.is_empty() {
        format!("lease{of}: none (no image of the device declares one)")
    } else {
        format!(
            "lease{of}: none (declared for {}): the boot ends at the image's own window",
            others.join(", ")
        )
    })
}

/// install.toml in `out`: the images with their sha256, and the steps the declaration's [install] allows - the boot
/// from RAM alone, or with [install.connection] the push of the root image and its entry too; then the plans of the
/// declared steps, and of the writes to named partitions (install-write.toml). Each names the declaration it was
/// made from, `device_file`, whose text is `declaration`. `image` is the image's name, as the device names its
/// images. A dry run says the files and writes none.
pub fn write_plan(
    out: &Path,
    device_file: &Path,
    declaration: &str,
    images: &Images,
    image: Option<&str>,
    dry_run: bool,
) -> Result<(), String> {
    if says_no_install(&install_tables::check(declaration)?) {
        say("install plan: none (the declaration has no [install], and its [boot] no back_wait)");
        return Ok(());
    }
    let plan_file = out.join("install.toml");
    let command = format!("image-install run now --plan {}", plan_file.display());
    say(&format!("install plan: {}", plan_file.display()));
    if dry_run {
        say(&format!("install: {command}"));
        return Ok(());
    }
    let text = naming(
        &plan_text_for_image(declaration, images, image)?,
        &Declaration::of(device_file, declaration)?,
    )?;
    fs::write(&plan_file, text).map_err(|e| format!("{}: {e}", plan_file.display()))?;
    say(&format!("install: {command}"));
    write_steps_plans(out, device_file, declaration, images, image)?;
    write_partitions_plan(out, device_file, declaration, images)?;
    write_root_plan(out, device_file, declaration, images, image)
}

/// The plans that put a composition back, or repair one half written (`plan --put-back`): the plans of the declared
/// steps and of the writes as `plan` makes them, each saying `[install.battery] not_passed = "goes on"`, in files of
/// their own - no other plan is made, so no first write says it. Refused where the declaration holds no floor, and
/// where it makes no plan that writes. `image_name` as for `write_plan`; a dry run says the files and writes none.
pub fn write_put_back_plans(
    out: &Path,
    device_file: &Path,
    declaration: &str,
    images: &Images,
    image_name: Option<&str>,
    dry_run: bool,
) -> Result<(), String> {
    if install_tables::check(declaration)?.battery().is_none() {
        return Err("--put-back: the declaration has no [install.battery], so no battery floor is held: the plans `plan` makes without it put back as they are".into());
    }
    let (steps, no_steps) = match steps_plan_text_for_image(declaration, images, image_name)? {
        StepsPlan::Plan(text) => (Some(text), String::new()),
        StepsPlan::NotMade(why) => (None, why),
    };
    let writes = write_plan_text_for_image(declaration, images)?;
    let plans: Vec<(&str, &str, String)> = [
        (PUT_BACK_STEPS_PLAN, "", steps),
        (PUT_BACK_WRITE_PLAN, " --partition NAME", writes),
    ]
    .into_iter()
    .filter_map(|(file, more, text)| Some((file, more, text?)))
    .collect();
    if plans.is_empty() {
        return Err(format!(
            "--put-back: the declaration makes no plan that writes (declared steps plan: none ({no_steps}); no [install.partition_write])"
        ));
    }
    let named = Declaration::of_saying(device_file, declaration, NotPassed::GoesOn)?;
    for (name, more, text) in plans {
        let file = out.join(name);
        if !dry_run {
            let text = naming(&going_on(&text)?, &named)?;
            fs::write(&file, text).map_err(|e| format!("{}: {e}", file.display()))?;
        }
        say(&format!(
            "put-back plan, going on whatever the battery answers ([install.battery] not_passed = \"goes on\"): {}",
            file.display()
        ));
        say(&format!(
            "put back: image-install run now --plan {}{more}",
            file.display()
        ));
    }
    Ok(())
}

/// A plan's text saying that it goes on past the battery's floor.
fn going_on(text: &str) -> Result<String, String> {
    let mut plan = install::read(text)?;
    plan.install
        .battery
        .as_mut()
        .ok_or("--put-back: the plan made carries no [install.battery]")?
        .not_passed = NotPassed::GoesOn;
    text_of(&plan, "the plan")
}

/// install-partition-root.toml, where `[install.partition_root]` names a partlabel.
fn write_root_plan(
    out: &Path,
    device_file: &Path,
    declaration: &str,
    images: &Images,
    image_name: Option<&str>,
) -> Result<(), String> {
    let Some(text) = root_plan_text_for_image(declaration, images, image_name)? else {
        return Ok(());
    };
    let text = naming(&text, &Declaration::of(device_file, declaration)?)?;
    let file = out.join(PARTITION_ROOT_PLAN);
    fs::write(&file, text).map_err(|e| format!("{}: {e}", file.display()))?;
    say(&format!("root on a partition plan: {}", file.display()));
    say(&format!(
        "enter the root from memory: image-install run now --plan {}",
        file.display()
    ));
    Ok(())
}

/// install-write.toml: the plan that writes the declared images to partitions by name, where the declaration says
/// `[install.partition_write]`; a declaration that says none is not spoken of.
fn write_partitions_plan(
    out: &Path,
    device_file: &Path,
    declaration: &str,
    images: &Images,
) -> Result<(), String> {
    let Some(text) = write_plan_text_for_image(declaration, images)? else {
        return Ok(());
    };
    let text = naming(&text, &Declaration::of(device_file, declaration)?)?;
    let file = out.join(WRITE_PLAN);
    fs::write(&file, text).map_err(|e| format!("{}: {e}", file.display()))?;
    say(&format!("partition write plan: {}", file.display()));
    say(&format!(
        "write one partition a run, in the declared order: image-install run now --plan {} --partition NAME",
        file.display()
    ));

    Ok(())
}

/// The text of install-write.toml for one declaration and the images of a set: the declared writer booted from RAM,
/// its lease, and the set's images written to the partitions of their partlabels and read back. None where the
/// declaration declares no `[install.partition_write]`.
pub fn write_plan_text_for_image(
    declaration: &str,
    images: &Images,
) -> Result<Option<String>, String> {
    let decl = install_tables::check(declaration)?;
    let Some(i) = &decl.install else {
        return Ok(None);
    };
    let Some(partition_write) = i.partition_write.clone() else {
        return Ok(None);
    };
    let back_wait = decl.back_wait()?;
    let connection = i.connection.clone().ok_or("[install.partition_write] is declared and [install.connection] is not (the image from memory is told over it what to write)")?;
    let way_back = i.way_back.as_ref().ok_or("[install.partition_write] is declared and [install.way_back] is not (its back_on: what says the device is back)")?;
    // the writer is started from memory and written nowhere; what is written comes from the set
    let writer = &partition_write.writer;
    let writer_image = (writer.file.clone(), writer.sha256.as_str().to_string());
    let mut image = vec![planned_image(partition_write::WRITER, &writer_image, None)];
    for p in &partition_write.partition {
        if image.iter().any(|m| m.name == p.write()) {
            continue;
        }
        image.push(match p.write() {
            "boot" => planned_image("boot", &images.boot, None),
            "rootfs" => planned_image("rootfs", &images.rootfs, None),
            // planned as what it is, and refused by `install::read`: a partition takes no archive
            "root" => planned_image("root", &images.root, Some(Compression::Gzip)),
            other => {
                return Err(format!(
                    "[install.partition_write] write = {other:?}: the set's images are rootfs, boot and root"
                ))
            }
        });
    }
    // the writer's lease, whatever the set's image is named
    let lease = i.lease.of(Some(&writer.lease))?.cloned();
    let restart = partition_write::restart_line(partition_write.restart_word);
    let back_on = way_back.back_on.clone().ok_or("[install.way_back] declares no back_on (the host command, as argv, that ends with status 0 once the device is on its known good: the way back is confirmed by it)")?;
    // a device restarted into its bootloader is confirmed there, not by what its known good answers
    let back_on = match partition_write.restart_word {
        None => back_on,
        Some(partition_write::RestartWord::Bootloader) => i.from_android.as_ref().map_or_else(
            || {
                ["fastboot", "-s", "{serial}", "getvar", "product"]
                    .map(String::from)
                    .to_vec()
            },
            |f| f.fastboot.clone(),
        ),
    };
    let install = Install {
        device: decl.device.codename.clone(),
        serial_env: serial_env_of(&decl.device),
        target_slot: None,
        kept_slot: None,
        declaration: None,
        connection: Some(connection.without_started_slot()),
        root_connection: None,
        from_android: i.from_android.clone(),
        battery: decl.battery(),
        lease,
        android: None,
        image,
        slot_step: Vec::new(),
        partition_root: None,
        partition_write: Some(partition_write),
        step: vec![Step::boot_from_ram(partition_write::WRITER)],

        // whatever [install] after says of a boot from RAM: a write leaves the device in the image that wrote
        after: install::After::Stay,
        way_back: WayBack {
            via: Transport::Shell,
            action: WayBackAction::Reboot,
            wait: back_wait,
            // image-install's own line, whatever `command` says of a boot from RAM's restart
            command: Some(restart.into()),
            root_command: None,
            back_on: Some(back_on),
            to_bootloader: None,
        },
    };
    let text = text_of(&Plan { install }, WRITE_PLAN)?;
    install::read(&text)?; // what is written is what install now reads
    Ok(Some(text))
}

/// The plans of the declaration's `[[install.step]]`, written into `out` beside install.toml (which boots the
/// images from RAM and writes nothing): install-steps.toml, and install-steps-left-to-itself.toml where the
/// declaration's start says the device's second install.
pub fn write_steps_plans(
    out: &Path,
    device_file: &Path,
    declaration: &str,
    images: &Images,
    image_name: Option<&str>,
) -> Result<(), String> {
    let named = Declaration::of(device_file, declaration)?;
    let steps = steps_plan_text_for_image(declaration, images, image_name)?.naming(&named)?;
    let left_to_itself = left_to_itself_plan_text(declaration, images)?.naming(&named)?;
    write_steps_plan(out, steps)?;
    write_left_to_itself_plan(out, left_to_itself)
}

/// A plan's text with the declaration it was made from named in it, as every plan written to a file does.
fn naming(text: &str, declaration: &Declaration) -> Result<String, String> {
    let mut plan = install::read(text)?;
    plan.install.declaration = Some(declaration.clone());
    let named = text_of(&plan, "the plan")?;
    install::read(&named)?; // what is written is what `run` reads
    Ok(named)
}

/// A plan's text as it is written: its schema on the first line, then its tables.
fn text_of(plan: &Plan, file: &str) -> Result<String, String> {
    let tables = toml::to_string(plan).map_err(|e| format!("{file}: {e}"))?;
    Ok(format!("{}{tables}", schema::PLAN_HEADER))
}

/// install-steps.toml: the plan that writes the images to the device. Where none is made, why is said.
fn write_steps_plan(out: &Path, plan: StepsPlan) -> Result<(), String> {
    match plan {
        StepsPlan::NotMade(why) => say(&format!("declared steps plan: none ({why})")),
        StepsPlan::Plan(text) => {
            let file = out.join(STEPS_PLAN);
            fs::write(&file, text).map_err(|e| format!("{}: {e}", file.display()))?;
            say(&format!("declared steps plan: {}", file.display()));
            say(&format!(
                "install the declared steps: image-install run now --plan {}",
                file.display()
            ));
        }
    }
    Ok(())
}

/// install-steps-left-to-itself.toml, where the declaration's start says the device's second install
/// (`also_left_to_itself = true`); a declaration that says none is not spoken of.
fn write_left_to_itself_plan(out: &Path, plan: StepsPlan) -> Result<(), String> {
    if let StepsPlan::Plan(text) = plan {
        let file = out.join(LEFT_TO_ITSELF_PLAN);
        fs::write(&file, text).map_err(|e| format!("{}: {e}", file.display()))?;
        say(&format!(
            "declared steps plan, the start left to itself: {}",
            file.display()
        ));
        say(&format!(
            "start the slot written and leave it: image-install run now --plan {}",
            file.display()
        ));
    }
    Ok(())
}

/// The file of the declared steps' plan, beside the set.
pub const STEPS_PLAN: &str = "install-steps.toml";
/// The file of the plan of the declared steps with their start left to itself, beside the set.
pub const LEFT_TO_ITSELF_PLAN: &str = "install-steps-left-to-itself.toml";
/// The file of the plan of the writes to named partitions, beside the set.
pub const WRITE_PLAN: &str = "install-write.toml";

/// The files of the plans that put a composition back (`plan --put-back`): the declared steps', and the writes'.
pub const PUT_BACK_STEPS_PLAN: &str = "install-steps-put-back.toml";
pub const PUT_BACK_WRITE_PLAN: &str = "install-write-put-back.toml";

/// The plan of a phone without slots that enters its root on a partlabel, from an image started from memory.
pub const PARTITION_ROOT_PLAN: &str = "install-partition-root.toml";

/// The text of install-partition-root.toml for one declaration and the images of a set: the set's boot image booted
/// from RAM, its lease, and the root entered on the partition of the declared partlabel. Nothing is written. None
/// where the declaration declares no `[install.partition_root]` by a partlabel.
pub fn root_plan_text_for_image(
    declaration: &str,
    images: &Images,
    image_name: Option<&str>,
) -> Result<Option<String>, String> {
    let decl = install_tables::check(declaration)?;
    let Some(i) = &decl.install else {
        return Ok(None);
    };
    let Some(root) = i
        .partition_root
        .as_ref()
        .filter(|r| r.partition.label().is_some())
    else {
        return Ok(None);
    };
    refuse_a_check_of_the_path(root)?;
    let back_wait = decl.back_wait()?;
    let connection = i.connection.clone().ok_or("[install.partition_root] is declared and [install.connection] is not (the image from memory is told over it to enter the root)")?;
    let way_back = i.way_back.as_ref().ok_or("[install.partition_root] is declared and [install.way_back] is not (its command, root_command and back_on)")?;
    let install = Install {
        device: decl.device.codename.clone(),
        serial_env: serial_env_of(&decl.device),
        target_slot: None,
        kept_slot: None,
        declaration: None,
        connection: Some(connection.without_started_slot()),
        root_connection: i.root_connection.clone(),
        from_android: i.from_android.clone(),
        battery: decl.battery(),
        lease: i.lease.of(image_name)?.cloned(),
        android: None,
        image: vec![planned_image("boot", &images.boot, None)],
        slot_step: Vec::new(),
        partition_root: Some(root.clone()),
        partition_write: None,
        step: vec![Step::boot_from_ram("boot")],
        after: i.after.unwrap_or_default(),
        way_back: WayBack {
            via: Transport::Shell,
            action: WayBackAction::Reboot,
            wait: back_wait,
            command: Some(way_back.command.clone().ok_or(
                "[install.way_back] declares no command (the restart the booted image is told)",
            )?),
            root_command: way_back.root_command.clone(),
            back_on: way_back.back_on.clone(),
            to_bootloader: None,
        },
    };
    let text = text_of(&Plan { install }, PARTITION_ROOT_PLAN)?;
    install::read(&text)?; // what is written is what install now reads
    Ok(Some(text))
}

/// A check that looks at the root's folder in the booted image would look at nothing once the root is `/`.
fn refuse_a_check_of_the_path(root: &PartitionRoot) -> Result<(), String> {
    if names_path(&root.check, &root.path) {
        return Err(format!(
            "[install.partition_root] check = {:?} looks at {}: after the switch-root the root is / (e.g. /sbin/init)",
            root.check, root.path
        ));
    }
    Ok(())
}

/// The text of install.toml for one declaration and the images of a set that names no image: refused where an image
/// of the device declares a lease.
pub fn plan_text(declaration: &str, images: &Images) -> Result<String, String> {
    plan_text_for_image(declaration, images, None)
}

/// The text of install.toml for one declaration and the images of a set: what is returned is what `install::read`
/// accepts. `image_name` is the name of the image (`osfact pack --image`, which the set says): the plan carries that
/// image's lease (`[install.lease.IMAGE]`), or none where it declares none.
pub fn plan_text_for_image(
    declaration: &str,
    images: &Images,
    image_name: Option<&str>,
) -> Result<String, String> {
    let decl = install_tables::check(declaration)?;
    let back_wait = decl.back_wait()?;
    let serial_env = serial_env_of(&decl.device);

    if let Some(i) = decl.install.as_ref().filter(|i| i.connection.is_none()) {
        if i.root.is_some() {
            return Err("[install.root] is declared and [install.connection] is not (the push and the entry need the connection)".into());
        }
    }
    let boot_only_back_on = match decl.install.as_ref().filter(|i| i.connection.is_none()).and_then(|i| i.way_back.as_ref()) {
        None => None,
        Some(w) if w.command.is_some() || w.root_command.is_some() => {
            return Err("[install.way_back] names a command or root_command and [install.connection] is not declared (a boot-only way back is the fastboot reboot: it declares back_on only)".into());
        }
        Some(w) => Some(w.back_on.clone().ok_or("[install.way_back] declares no back_on (the host command, as argv, that ends with status 0 once the device is on its known good)")?),
    };
    let after = decl
        .install
        .as_ref()
        .and_then(|i| i.after)
        .unwrap_or_default();
    let from_android = decl.install.as_ref().and_then(|i| i.from_android.clone());
    let lease = match &decl.install {
        Some(i) => i.lease.of(image_name)?.cloned(),
        None => None,
    };
    let install = match decl.install.as_ref().and_then(|i| i.connection.clone()) {
        None => Install {
            device: decl.device.codename.clone(),
            serial_env,
            target_slot: None,
            kept_slot: None,
            declaration: None,
            connection: None,
            root_connection: None,
            from_android,
            battery: decl.battery(),
            lease,
            android: None,
            image: vec![
                planned_image("rootfs", &images.rootfs, None),
                planned_image("boot", &images.boot, None),
            ],
            slot_step: Vec::new(),
            partition_root: None,
            partition_write: None,

            step: vec![Step::boot_from_ram("boot")],
            after,
            way_back: WayBack {
                via: Transport::Fastboot,
                action: WayBackAction::Reboot,
                wait: back_wait,
                command: None,
                root_command: None,
                back_on: boot_only_back_on,
                to_bootloader: None,
            },
        },
        Some(connection) => {
            let i = decl.install.as_ref().expect("a connection came from it");
            let root = i
                .root
                .as_ref()
                .ok_or("[install.connection] is declared and [install.root] is not (the push and the entry of the root image)")?;
            let way_back = i
                .way_back
                .as_ref()
                .ok_or("[install.connection] is declared and [install.way_back] is not (its command: after the boot the device is no longer in fastboot)")?;
            let how = root.how.unwrap_or(Enter::Chroot);
            let root_connection = root_connection_for(root, how, i)?;
            Install {
                device: decl.device.codename.clone(),
                serial_env,
                target_slot: None,
                kept_slot: None,
                declaration: None,
                // a boot from RAM starts no slot: the line that asks a started image its slot is not its own
                connection: Some(connection.without_started_slot()),
                root_connection,
                from_android,
                battery: decl.battery(),
                lease,
                android: None,
                image: vec![
                    planned_image("boot", &images.boot, None),
                    planned_image("root", &images.root, Some(Compression::Gzip)),
                ],
                slot_step: Vec::new(),
                partition_root: None,
                partition_write: None,

                step: vec![
                    Step::boot_from_ram("boot"),
                    push_step(root),
                    enter_step(root, how),
                ],
                after,
                way_back: WayBack {
                    via: Transport::Shell,
                    action: WayBackAction::Reboot,
                    wait: back_wait,
                    command: Some(way_back.command.clone().ok_or("[install.way_back] declares no command (the restart the booted image is told)")?),
                    root_command: way_back.root_command.clone(),
                    back_on: Some(way_back.back_on.clone().ok_or("[install.way_back] declares no back_on (the host command, as argv, that ends with status 0 once the device is on its known good: the way back is confirmed by it)")?),
                    to_bootloader: None,
                },
            }
        }
    };
    let text = text_of(&Plan { install }, "install.toml")?;
    install::read(&text)?; // what is written is what install now reads
    Ok(text)
}

/// What is made of a declaration's `[[install.step]]`.
#[derive(Debug, PartialEq, Eq)]
pub enum StepsPlan {
    /// The text of install-steps.toml: what `install::read` accepts.
    Plan(String),
    /// No plan, and why: the declaration declares no step, or not yet what carrying them out needs.
    NotMade(String),
}

impl StepsPlan {
    /// The same, its plan naming the declaration it was made from.
    fn naming(self, declaration: &Declaration) -> Result<StepsPlan, String> {
        Ok(match self {
            StepsPlan::Plan(text) => StepsPlan::Plan(naming(&text, declaration)?),
            not_made => not_made,
        })
    }
}

/// The plan of a declaration's declared steps, of a set that names no image: refused where the steps start the
/// device and an image of it declares a lease.
pub fn steps_plan_text(declaration: &str, images: &Images) -> Result<StepsPlan, String> {
    steps_plan_text_for_image(declaration, images, None)
}

/// The plan of a declaration's declared steps (`[[install.step]]`: an output written to a place of the slot the
/// device is not on, that slot activated, the device started from it), for the images of a set. The steps are carried
/// out from Android and the bootloader, so the declaration also says `[install.android]`, `[install.from_android]`
/// and the way back's `back_on`. Where a step starts the device, the plan carries what the started image needs:
/// its connection, the lease of the image (`image_name`, the set's), the root on the partition written with
/// its ssh, and the way to the bootloader.
pub fn steps_plan_text_for_image(
    declaration: &str,
    images: &Images,
    image_name: Option<&str>,
) -> Result<StepsPlan, String> {
    let decl = install_tables::check(declaration)?;
    let Some(i) = decl.install.as_ref().filter(|i| !i.step.is_empty()) else {
        return Ok(StepsPlan::NotMade(
            "the declaration declares no [[install.step]]".into(),
        ));
    };
    steps_plan_of(&decl, i, images, image_name)
}

/// The plan of a device's second install (install-steps-left-to-itself.toml), where the declaration's start step
/// says one (`also_left_to_itself = true`): the declared steps with that start handing nothing over - no lease,
/// no root, no way to the bootloader, nothing taken back - so one declaration plans both the hand-over and the
/// start left to itself (a slot's fall-back by its retry count is shown with the latter). It names no image: a
/// start that hands nothing over keeps no lease, so an image whose init reads one ends its boot by itself, at
/// its own limit - which is the boot this plan is for.
pub fn left_to_itself_plan_text(declaration: &str, images: &Images) -> Result<StepsPlan, String> {
    let decl = install_tables::check(declaration)?;
    match decl
        .install
        .as_ref()
        .and_then(InstallTables::left_to_itself)
    {
        Some(i) => steps_plan_of(&decl, &i, images, None),
        None => Ok(StepsPlan::NotMade(
            "no [[install.step]] that starts the device says also_left_to_itself = true".into(),
        )),
    }
}

/// The plan of one install's steps: `i` is the declaration's `[install]`, or its second install's.
fn steps_plan_of(
    decl: &DeclaredInstall,
    i: &InstallTables,
    images: &Images,
    image_name: Option<&str>,
) -> Result<StepsPlan, String> {
    let device: &Identity = &decl.device;
    let Some(android) = i.android.clone() else {
        return Ok(StepsPlan::NotMade(
            "the declaration declares [[install.step]] and no [install.android] (where an image is staged, the partitions by name, the waits): the steps are read and not carried out".into(),
        ));
    };
    let slot_step = i
        .step
        .iter()
        .enumerate()
        .map(|(n, s)| {
            {
                let via = toml::Value::String(s.via.clone()).try_into().map_err(|_| {
                    format!(
                        "via = {:?} is not a way image-install carries out (android-dd, fastboot)",
                        s.via
                    )
                })?;
                SlotStep::try_from(SlotStepText {
                    write: s.write.clone(),
                    to: s.to.clone(),
                    activate: s.activate.clone(),
                    start: s.start.clone(),
                    hand_over: s.hand_over,
                    via,
                })
            }
            .map_err(|why: String| format!("[[install.step]] {}: {why}", n + 1))
        })
        .collect::<Result<Vec<_>, String>>()?;
    let back_wait = decl.back_wait()?;
    let back_on = i
        .way_back
        .as_ref()
        .and_then(|w| w.back_on.clone())
        .ok_or("[[install.step]] is declared and [install.way_back] declares no back_on (the host command, as argv, that ends with status 0 once the device is on its known good)")?;
    let started = started_tables(i, &slot_step, image_name)?;
    let install = Install {
        device: device.codename.clone(),
        serial_env: serial_env_of(device),
        target_slot: i.target_slot,
        kept_slot: decl.kept_slot(),
        declaration: None,
        connection: started.connection,
        root_connection: started.root_connection,
        from_android: i.from_android.clone(),
        battery: decl.battery(),
        lease: started.lease,
        android: Some(android),
        image: vec![
            planned_image("rootfs", &images.rootfs, None),
            planned_image("boot", &images.boot, None),
        ],
        slot_step,
        partition_root: started.partition_root,
        partition_write: None,
        step: Vec::new(),

        after: i.after.unwrap_or_default(),
        way_back: WayBack {
            via: Transport::Fastboot,
            action: WayBackAction::Reboot,
            wait: back_wait,
            command: None,
            root_command: None,
            back_on: Some(back_on),
            to_bootloader: started.to_bootloader,
        },
    };
    let text = text_of(&Plan { install }, STEPS_PLAN)?;
    install::read(&text)?; // what is written is what install now reads
    Ok(StepsPlan::Plan(text))
}

/// What a steps plan carries only where a step starts the device from the slot written: the declaration says
/// these for its boots from RAM too, and a plan of writes and an activation boots no image.
#[derive(Default)]
struct StartedTables {
    connection: Option<Connection>,
    root_connection: Option<RootConnection>,
    lease: Option<Lease>,
    partition_root: Option<PartitionRoot>,
    to_bootloader: Option<ToBootloader>,
}

fn started_tables(
    i: &InstallTables,
    slot_step: &[SlotStep],
    image_name: Option<&str>,
) -> Result<StartedTables, String> {
    let to_bootloader = i.way_back.as_ref().and_then(|w| w.to_bootloader.clone());
    let start = slot_step.iter().find(|s| s.starts());
    if start != Some(&SlotStep::Start) {
        // these are said only for a start that hands over: a declaration that says one and hands nothing
        // over is not planned
        let declared = [
            ("[install.partition_root]", i.partition_root.is_some()),
            ("[install.way_back.to_bootloader]", to_bootloader.is_some()),
            (
                "[install.connection] started_slot",
                i.connection
                    .as_ref()
                    .is_some_and(|c| c.started_slot.is_some()),
            ),
        ];
        return match (declared.iter().find(|(_, is)| *is), start) {
            (Some((key, _)), None) => Err(format!(
                "{key} is declared and no [[install.step]] starts the device from the slot written (start = \"{{other}}\", after the activation)"
            )),
            (Some((key, _)), Some(_)) => Err(format!(
                "{key} is declared and the [[install.step]] that starts the device says hand_over = false (no root is entered and nothing is sent to an image left to itself)"
            )),
            (None, None) => Ok(StartedTables::default()),
            // left to itself, the started image is only heard: its connection, and nothing kept or sent
            (None, Some(_)) => Ok(StartedTables {
                connection: i.connection.clone(),
                ..StartedTables::default()
            }),
        };
    }
    if let Some(root) = &i.partition_root {
        refuse_a_check_of_the_path(root)?;
    }
    Ok(StartedTables {
        connection: i.connection.clone(),
        // the root's ssh is the partition root's here: a start that enters no root has none
        root_connection: i
            .partition_root
            .as_ref()
            .and_then(|_| i.root_connection.clone()),
        lease: i.lease.of(image_name)?.cloned(),
        partition_root: i.partition_root.clone(),
        to_bootloader,
    })
}

/// The push of the root image: the receiver on the device, where it writes, the seconds it may take.
fn push_step(r: &Root) -> Step {
    Step {
        action: StepAction::Push,
        via: Transport::Network,
        port: Some(r.port),
        receive: Some(r.receive.clone()),
        to: Some(r.to.clone()),
        wait: Some(r.wait),
        ..Step::boot_from_ram("root")
    }
}

/// The entry of the pushed root: a chroot in a tmpfs, the command started, the check that it runs.
fn enter_step(r: &Root, how: Enter) -> Step {
    Step {
        action: StepAction::Enter,
        via: Transport::Shell,
        how: Some(how),
        root: Some(r.path.clone()),
        size_mib: Some(r.size_mib),
        command: Some(r.command.clone()),
        check: r.check.clone(),
        check_wait: r.check_wait,
        binds: r.binds.clone(),
        ..Step::boot_from_ram("root")
    }
}

/// The variable that holds the device's serial: the declared one, or the codename's words, upper case, then SERIAL
/// (a codename "acme-one" gives ACME_ONE_SERIAL).
pub(crate) fn serial_env_of(device: &Identity) -> String {
    device.serial_env.clone().unwrap_or_else(|| {
        let words: String = device
            .codename
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() {
                    c.to_ascii_uppercase()
                } else {
                    '_'
                }
            })
            .collect();
        format!("{words}_SERIAL")
    })
}

/// One image as a plan names it.
fn planned_image(name: &str, (file, sha256): &Measured, compression: Option<Compression>) -> Image {
    Image {
        name: name.into(),
        file: file.clone(),
        sha256: sha256.clone(),
        compression,
    }
}

impl Images {
    /// Names and no sums: enough for `plan_text` to refuse a declaration before anything is built.
    fn unmeasured() -> Images {
        let named = |f: &str| (f.to_string(), "0".repeat(64));
        Images {
            rootfs: named("rootfs.img"),
            boot: named("boot.img"),
            root: named("root.tar.gz"),
        }
    }
}

/// What a declaration must say beyond a chroot's for a switch-root enter, each refusal naming the declaration's key:
/// the root's ssh, the command sent over it, and a check that does not look under the old root (after the handover
/// the root is `/`). A chroot declaration that sets the switch-root keys is refused too. Returns the root's ssh.
fn root_connection_for(
    root: &Root,
    how: Enter,
    i: &InstallTables,
) -> Result<Option<RootConnection>, String> {
    let root_command = i.way_back.as_ref().and_then(|w| w.root_command.as_ref());
    if how == Enter::Chroot {
        for (key, set) in [
            ("[install.root_connection]", i.root_connection.is_some()),
            ("[install.way_back] root_command", root_command.is_some()),
        ] {
            if set {
                return Err(format!("{key} is declared and [install.root] how is not \"switch-root\" (it belongs to a switch-root enter)"));
            }
        }
        return Ok(None);
    }
    if i.root_connection.is_none() {
        return Err("[install.root] says how = \"switch-root\" and [install.root_connection] is not declared (the root's ssh: once its init runs the shell is gone)".into());
    }
    if root_command.is_none() {
        return Err("[install.root] says how = \"switch-root\" and [install.way_back] declares no root_command (sent over ssh once the root has taken over)".into());
    }
    let Some(check) = root.check.as_ref() else {
        return Err("[install.root] says how = \"switch-root\" and declares no check (it answers over ssh: the only proof the root took over)".into());
    };
    if names_path(check, &root.path) {
        return Err(format!(
            "[install.root] check = {check:?} looks at {}: after a switch-root the root is / (e.g. /sbin/init)",
            root.path
        ));
    }
    Ok(i.root_connection.clone())
}

/// Whether a command line names `path` as a path of its own: at a word's start and followed by `/`, a quote, a
/// blank or the line's end - `/mm/sbin/init` and `/mm` name it, `/var/mm/x` and `/mmc` do not.
fn names_path(line: &str, path: &str) -> bool {
    line.match_indices(path).any(|(at, _)| {
        let before = line[..at].chars().next_back();
        let after = line[at + path.len()..].chars().next();
        before.is_none_or(|c| c.is_whitespace() || "\"'=&|;()<>".contains(c))
            && after.is_none_or(|c| c == '/' || c.is_whitespace() || "\"';&|()<>".contains(c))
    })
}

fn say(line: &str) {
    println!("{line}");
}

/// A refusal naming the file and the field: `FILE: field.path: why`.
fn refusal(file: &str, field: &str, why: String) -> String {
    format!("{file}: {field}: {why}")
}

/// An install.toml: read, the declaration it names reading as when it was made (said, as far as it can be checked),
/// each image a file (the path as `install` resolves it, from the current folder) whose sha256 is the one the plan
/// names.
pub fn check_plan(file: &str, text: &str) -> Result<(), String> {
    let p = install::read(text).map_err(|e| format!("{file}: {e}"))?;
    say(&declaration::still_reads(file, &p.install)?);
    slot::names_its_target(&p.install).map_err(|e| format!("{file}: {e}"))?;
    check_images(file, &p)?;
    check_writes(file, &p.install)
}

/// A plan of writes: what the lab machine holds is what it names, and the lease's hard limit can hold each write of
/// it. `check` and a dry run refuse what the run refuses of these before anything is booted. Nothing for another plan.
pub fn check_writes(file: &str, i: &install::Install) -> Result<(), String> {
    partition_write::the_lab_machine_holds(i)
        .and_then(|all| partition_run::the_lease_holds_each_write(i, &all))
        .map_err(|e| format!("{file}: {e}"))
}

/// Each image of a plan is the file whose sha256 the plan names. `run` asks it before it touches a device: a plan made
/// before the images beside it were made again names other bytes, and the boot from RAM reads no sum back.
pub fn check_images(file: &str, p: &install::Plan) -> Result<(), String> {
    for image in &p.install.image {
        let field = format!("install.image[{}].sha256", image.name);
        let at = Path::new(&image.file);
        if !digest::is_digest(&image.sha256) {
            return Err(refusal(
                file,
                &field,
                format!(
                    "'{}' is not a 64-character lowercase hex digest",
                    image.sha256
                ),
            ));
        }
        let have = digest::sha256(at).map_err(|e| {
            refusal(
                file,
                &format!("install.image[{}].file", image.name),
                format!("{}: {e}", at.display()),
            )
        })?;
        if have != image.sha256 {
            return Err(refusal(
                file,
                &field,
                format!(
                    "{} has sha256 {have}, the plan says {}",
                    at.display(),
                    image.sha256
                ),
            ));
        }
    }
    Ok(())
}
