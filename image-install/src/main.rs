//! image-install: the command. See cli.rs for the invocation surface.

mod cli;
mod outside;
mod own_output;

use argenv_resolve::{InputResolveExt, OnProblems, Resolution};
use cli::{Command, Contract};
use image_install::probe::Probe;
use image_install::{declaration, install, install_tables, partition_write, plan};
use image_set::ImageSet;
use std::io::Write;
use std::path::{Path, PathBuf};

const VERSION: &str = env!("CARGO_PKG_VERSION");

fn main() {
    let r = Contract::parse_and_lint(OnProblems::FailOnError);
    if Contract::HELP.get_from(&r).unwrap_or(false) {
        // a pipe the reader closed early is no failure of the question (`println!` would panic)
        let _ = write!(
            std::io::stdout(),
            "{}",
            cli::usage(
                "image-install",
                "Puts a device's image files on the device. Commands: plan now --device FILE --set FILE [--put-back]; run now --plan FILE [--partition NAME] --dry-run; check --device FILE [--image NAME]; probe now --device FILE [--json] --dry-run; schema --kind install|probe."

            )
        );
        return;
    }
    if Contract::VERSION.get_from(&r).unwrap_or(false) {
        let _ = writeln!(std::io::stdout(), "image-install {VERSION}");
        return;
    }
    if let Err(e) = run(&r) {
        eprintln!("image-install: {e}");
        std::process::exit(2);
    }
}

fn run(r: &Resolution) -> Result<(), String> {
    let command = Contract::COMMAND
        .get_from(r)
        .ok_or("image-install needs a command: plan, run, check, probe or schema (see --help)")?;
    match command {
        Command::Check => return check(r),
        Command::Schema => return schema(r),
        Command::Plan | Command::Run | Command::Probe => {}
    }
    Contract::VERB
        .get_from(r)
        .ok_or("a command that acts needs the verb now: image-install COMMAND now ...")?;
    match command {
        Command::Plan => plan_images(r),
        Command::Run => run_plan(r),
        Command::Probe => probe_device(r),
        Command::Check | Command::Schema => unreachable!("answered above"),
    }
}

/// The write's own script run on the device against files of the probe's own, and what each case showed.
fn probe_device(r: &Resolution) -> Result<(), String> {
    let dry_run = Contract::DRY_RUN.get_from(r).unwrap_or(false);
    let json = Contract::JSON.get_from(r).unwrap_or(false);
    if dry_run && json {
        return Err("--json is the answer of a probe that runs: a dry run prints lines".into());
    }
    if !dry_run {
        outside::step_outside();
        // a probe has no log: what a caller that is gone does not take is dropped
        own_output::take(|_| true)?;
    }
    let device_file = Contract::DEVICE
        .get_from(r)
        .ok_or("probe needs --device FILE")?;
    let probe = Probe::of(&read(&device_file)?).map_err(|e| format!("{device_file}: {e}"))?;
    if dry_run {
        for line in probe.said() {
            println!("{line}");
        }
        return Ok(());
    }
    let serial = std::env::var(&probe.serial_env).map_err(|_| {
        format!(
            "probe now needs the device's serial in ${}",
            probe.serial_env
        )
    })?;
    let answer = probe.run(&mut image_install::device::Live::new(serial, None))?;
    let said = if json {
        answer.json()
    } else {
        answer.lines().join("\n") + "\n"
    };
    // a closed pipe must not turn a probe's answer into a panic
    let _ = write!(std::io::stdout(), "{said}");
    if answer.held {
        Ok(())
    } else {
        Err("the probe did not hold: see its answer".into())
    }
}

/// The plans of an image set, written beside it: the set is read, the declaration's [install] is asked whether a plan
/// of these images can be made, then the plans are written.
fn plan_images(r: &Resolution) -> Result<(), String> {
    let device = Contract::DEVICE
        .get_from(r)
        .ok_or("plan needs --device FILE")?;
    let set_file = Contract::SET.get_from(r).ok_or("plan needs --set FILE")?;
    let declaration = read(&device)?;
    let set = ImageSet::read(&read(&set_file)?).map_err(|e| format!("{set_file}: {e}"))?;
    let codename = install_tables::check(&declaration)
        .map_err(|e| format!("{device}: {e}"))?
        .device
        .codename;
    let images = plan::images_of(&codename, Path::new(&set_file), &set)?;
    let image = set.image.as_deref();
    plan::rehearse(&device, &declaration, image)?;
    let beside = std::path::absolute(&set_file).map_err(|e| format!("{set_file}: {e}"))?;
    let make = match Contract::PUT_BACK.get_from(r).unwrap_or(false) {
        true => plan::write_put_back_plans,
        false => plan::write_plan,
    };
    make(
        beside.parent().unwrap_or(Path::new(".")),
        Path::new(&device),
        &declaration,
        &images,
        image,
        Contract::DRY_RUN.get_from(r).unwrap_or(false),
    )
}

/// A real run: outside the agents' pin, then holding its own output, the loss of its caller filed in `log`. In this
/// order: the step outside takes this process's place.
fn begin_real_run(log: PathBuf) -> Result<(), String> {
    outside::step_outside();
    own_output::take(move |why| {
        let line = format!(
            "[caller] the caller no longer takes the run's output ({why}): the run goes on\n"
        );
        std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&log)
            .and_then(|mut file| file.write_all(line.as_bytes()))
            .is_ok()
    })
}

fn run_plan(r: &Resolution) -> Result<(), String> {
    let dry_run = Contract::DRY_RUN.get_from(r).unwrap_or(false);
    let plan_file = Contract::PLAN.get_from(r).ok_or("run needs --plan FILE")?;
    // the run's log lies beside its plan: what the device said is read there when a step fails
    let log = Path::new(&plan_file).with_file_name("install.log");
    if !dry_run {
        begin_real_run(log.clone())?;
    }
    let plan = install::read(&read(&plan_file)?)?;
    let partition = Contract::PARTITION.get_from(r);
    for line in install::commands_for(&plan, partition.as_deref())? {
        println!("{line}");
    }
    // the plan holds the declaration's values as they were when it was made: asked before the device is touched, and
    // a plan of writes is run only where they can be asked
    let writes = plan.install.partition_write.as_ref();
    println!("{}", declaration::still_reads(&plan_file, &plan.install)?);

    if dry_run {
        // no dry run passes a plan the run itself refuses unasked
        image_install::slot::names_its_target(&plan.install)?;
        return plan::check_writes(&plan_file, &plan.install);
    }
    if let (Some(w), None) = (writes, &partition) {
        return Err(partition_write::name_one(w));
    }
    plan::check_images(&plan_file, &plan)?;
    let i = &plan.install;
    let serial = std::env::var(&i.serial_env)
        .map_err(|_| format!("run now needs the device's serial in ${}", i.serial_env))?;
    let mut device = image_install::device::Live::new(serial, i.connection.clone())
        .with_root(i.root_connection.clone());
    println!("the run's log: {}", log.display());
    // a terminal that is gone must not end a run either: a caller's pipe is already the run's own (begin_real_run)
    let mut say = |line: &str| {
        let _ = writeln!(std::io::stdout(), "{line}");
    };
    match partition {
        Some(label) => install::run_partition_logged(&plan, &label, &mut device, &log, &mut say),
        None => install::run_logged(&plan, &mut device, &log, &mut say),
    }
}

/// Checks each file given, both of them, and fails once with every refusal.
fn check(r: &Resolution) -> Result<(), String> {
    let device = Contract::DEVICE.get_from(r);
    let plan_file = Contract::PLAN.get_from(r);
    let image = Contract::IMAGE.get_from(r);
    if device.is_none() && plan_file.is_none() {
        return Err("check needs a file: --device or --plan".into());
    }
    if image.is_some() && device.is_none() {
        return Err("check --image is of a declaration's plan: it needs --device".into());
    }
    let mut refused = Vec::new();
    let mut note = |what: &str, result: Result<(), String>| match result {
        Ok(()) => println!("ok: {what}"),
        Err(e) => refused.push(e),
    };
    if let Some(file) = device {
        note(
            &file,
            read(&file).and_then(|t| plan::check_declaration(&file, &t, image.as_deref())),
        );
    }
    if let Some(file) = plan_file {
        note(&file, read(&file).and_then(|t| plan::check_plan(&file, &t)));
    }
    if refused.is_empty() {
        Ok(())
    } else {
        Err(refused.join("\n"))
    }
}

fn schema(r: &Resolution) -> Result<(), String> {
    let kind = Contract::KIND
        .get_from(r)
        .ok_or("schema needs --kind KIND (install, probe)")?;
    print!(
        "{}",
        image_install::schema::of(image_install::schema::Kind::parse(&kind)?)
    );
    Ok(())
}

fn read(file: &str) -> Result<String, String> {
    std::fs::read_to_string(file).map_err(|e| format!("{file}: {e}"))
}
