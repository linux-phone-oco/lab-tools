//! lpoco-lab (devlab): the device lab for Linux phones - for any device, from its manifest (device.toml).
//!
//!   devlab phone find              which address answers
//!   devlab phone sh   < script     run commands as the user (script on stdin)
//!   devlab phone root < script     run commands as root
//!   devlab phone put LOCAL REMOTE  copy a file to the phone
//!   devlab phone reboot            reboot and wait until it answers again
//!   devlab phone outside-login     what its sshd offers an outside login: the key and no password
//!   devlab kernel install NAME VMLINUZ DTB MODULES.tgz | try NAME | log | remove NAME | keep|unkeep NAME now
//!   devlab test                    the device's checks, now
//!   devlab hear                    a tone on each speaker, heard through the lab's microphone
//!   devlab health                  against everything that worked before; exit 1 on a regression
//!   devlab judge read|first|discard NAME | candidate NAME --against N   whether a composition is proven, no worse than N
//!   devlab judge accepted NAME | compare BEFORE AFTER [--expected IDS] | word NAME --within S   what was accepted; two reports held; a boot image that ends in fastboot
//!   devlab suite put now [--runner FILE | --built-runner] | run | latest   the health suite on the phone itself
//!   devlab gather now [--land] [--docs DIR]  the phone's reports into the lab machine's state, their runs into this lab's base (docs with --docs)
//!   devlab mcp                    the phone for any agent: an MCP server (stdio)
//!   devlab fastboot state | getvar NAME | boot now IMAGE | reboot now | set-active now SLOT   by serial
//!   devlab keeper take|renew|release NAME | status   the phone's keeper, one at a time
//!   devlab job start NAME SCRIPT | status|log|stop NAME | list   a long job as a user unit that holds the lab awake while it runs
//!   devlab guard tool              the phone's way, held for agents: no ssh/scp to a phone outside devlab (a hook)
//!   devlab watch                   after every boot: health, silent when well, a journal line when not
//!                                  a test kernel beside stock, tried once, never stranding the phone

mod cli; // the command line, declared once with argenv
mod command; // what it asks for, as types
mod device;
mod door;
mod door_marks;
mod door_status;
mod fastboot;
mod flash;
mod gather;
mod guard;
mod health;
mod hear;
mod hold;
mod job;
mod judge;
mod keeper;
mod kernel;
mod mcp;
mod notify;
mod outcome;
mod outside_login;
mod phone;
mod provision;
mod reports;
mod suite;
mod usb_timeline;
mod watch;
mod which_system;

use anyhow::{bail, Context, Result};
use command::{
    Cmd, FastbootCmd, GuardCmd, JobCmd, JudgeCmd, KeeperCmd, KernelCmd, PhoneCmd, SuiteCmd,
};
use std::io::Write;
use std::path::{Path, PathBuf};

struct Cli {
    device: Option<PathBuf>,
    connection: Option<String>,
    cmd: Cmd,
}

const VERSION: &str = env!("CARGO_PKG_VERSION");

/// A usage mistake: said with the usage of what was meant, exit 2; of `phone sh|root`, whose exit is a
/// command's status, the door's own number.
fn usage_error(found: &cli::Found, said: &str) -> ! {
    let usage = cli::usage(found);
    match found {
        cli::Found::Leaf(n) if door_status::is_door(n.path) => {
            let failed = door_status::Ending::DoorFailed;
            // a standard error that takes nothing changes no status
            let _ = writeln!(
                std::io::stderr(),
                "lpoco-lab: {}: {said}\n\n{usage}\n{}",
                failed.name(),
                failed.line()
            );
            std::process::exit(failed.number().into());
        }
        _ => {
            eprintln!("lpoco-lab: {said}\n\n{usage}");
            std::process::exit(2);
        }
    }
}

/// The device of this command line, on the connection it names, and the file it was read from.
fn load_device(file: Option<&Path>, connection: Option<&str>) -> Result<(device::Device, PathBuf)> {
    let (device, file) = device::Device::load(file, &std::env::current_dir()?)?;
    device.remember_addresses();
    Ok((device.on(connection)?, file))
}

/// The command line, read once through its argenv declaration (cli.rs).
fn parse() -> Cli {
    use argenv_resolve::InputResolveExt;
    use cli::Contract as C;
    let model = C::records();
    let r = argenv_resolve::parse(&model);
    if C::VERSION.get_from(&r).unwrap_or(false) {
        println!("lpoco-lab {VERSION}");
        std::process::exit(0);
    }
    let words = r.positionals().to_vec();
    let found = cli::find(&words);
    if C::HELP.get_from(&r).unwrap_or(false) {
        print!("{}", cli::usage(&found));
        std::process::exit(0);
    }
    // a mistake in the words is a usage mistake: exit 2 with the usage, as clap had it (exit 1 stays for what a command itself says)
    let policy = argenv_resolve::LintPolicy::default();
    let errors: Vec<String> = argenv_resolve::lint(&model, &r)
        .iter()
        .filter(|f| policy.severity(f) == argenv_resolve::Severity::Error)
        .map(|f| f.to_string())
        .collect();
    if !errors.is_empty() {
        usage_error(&found, &errors.join("\n"));
    }
    match cli::env_in(&r) {
        Ok(e) => cli::set_env(e),
        Err(said) => usage_error(&found, &said),
    }
    let node = match &found {
        cli::Found::Leaf(n) => *n,
        cli::Found::Unknown(w) => usage_error(&found, &format!("unrecognized command '{w}'")),
        cli::Found::Group(_) => usage_error(&found, "an action is needed"),
        cli::Found::Top => usage_error(&found, "a command is needed"),
    };
    // flags are scoped by argenv to the command; the action it was given to is checked here, from the tree
    for (key, v) in r.values() {
        let given = v.source == argenv_resolve::Source::Arg;
        let is_flag = model
            .iter()
            .any(|m| m.key == *key && m.arg.as_ref().is_some_and(|a| a.position.is_none()));
        if given
            && is_flag
            && !node.flags.contains(&key.as_str())
            && !["device", "help", "version"].contains(&key.as_str())
        {
            usage_error(
                &found,
                &format!(
                    "--{} does not apply to {}",
                    key.replace('_', "-"),
                    node.path.join(" ")
                ),
            );
        }
    }
    if words.len() > node.path.len() + node.args.len() {
        usage_error(
            &found,
            &format!(
                "unexpected argument '{}'",
                words[node.path.len() + node.args.len()]
            ),
        );
    }
    // the row that was found builds its command; a word it needs and lacks is a usage mistake too
    let cmd = match (node.build)(&cli::Given::new(&r)) {
        Ok(cmd) => cmd,
        Err(said) => usage_error(&found, &said),
    };
    Cli {
        device: C::DEVICE.get_from(&r).map(PathBuf::from),
        connection: C::CONNECTION.get_from(&r),
        cmd,
    }
}

/// Two reports compared and said as one JSON object; exit 1 where the later lost a check nobody expected to.
fn compared(before: &Path, after: &Path, expected: Option<&str>, same: Option<&str>) -> Result<()> {
    let text = |file: &Path| {
        std::fs::read_to_string(file).with_context(|| format!("reading {}", file.display()))
    };
    let expected: Vec<&str> = expected.unwrap_or_default().split_whitespace().collect();
    let same: Vec<&str> = same.unwrap_or_default().split_whitespace().collect();
    let out = judge::compare(&text(before)?, &text(after)?, &expected, &same)?;
    println!("{}", serde_json::to_string(&out)?);
    if !out.holds() {
        std::process::exit(1);
    }
    Ok(())
}

/// The judgement said, and exit 1 when the composition is refused.
fn judged(
    device: &device::Device,
    here: &std::path::Path,
    composition: &str,
    against: Option<&str>,
) -> Result<()> {
    let judged = judge::judge(device, here, composition, against)?;
    println!("{}", judge::words(composition, against, &judged));
    if !judged.refused.is_empty() {
        std::process::exit(1);
    }
    Ok(())
}

fn main() -> Result<()> {
    let cli = parse();
    if let Cmd::Guard { event } = &cli.cmd {
        return match event {
            GuardCmd::Tool => guard::tool(),
        };
    }
    if let Cmd::Job { action } = &cli.cmd {
        let said = match action {
            JobCmd::Start { name, script } => job::start(name, script)?,
            JobCmd::Status { name } => job::status(name)?,
            JobCmd::Log { name } => job::log(name)?,
            JobCmd::Stop { name } => job::stop(name)?,
            JobCmd::List => job::list()?,
        };
        println!("{said}");
        return Ok(());
    }
    if let Cmd::Keeper {
        action: KeeperCmd::Release { name },
    } = &cli.cmd
    {
        println!("{}", keeper::release(name)?);
        return Ok(());
    }
    if let Cmd::ManifestCheck = &cli.cmd {
        let file = device::Device::locate(cli.device.as_deref(), &std::env::current_dir()?)?;
        let checked = device::Device::check(&file, VERSION)?;
        for warning in &checked.warnings {
            eprintln!("warning: {warning}");
        }
        println!("{}", checked.read);
        return Ok(());
    }
    // the door: its exit is the command's status, so every ending of its own is its own number (door.rs)
    let door = match &cli.cmd {
        Cmd::Phone {
            action: PhoneCmd::Sh { within },
        } => Some((phone::Shell::User, within)),
        Cmd::Phone {
            action: PhoneCmd::Root { within },
        } => Some((phone::Shell::Root, within)),
        _ => None,
    };
    if let Some((login, within)) = door {
        door::run(&door::Asked {
            device: cli.device.as_deref(),
            connection: cli.connection.as_deref(),
            login,
            within: within.as_deref(),
        });
    }
    let (dev, file) = load_device(cli.device.as_deref(), cli.connection.as_deref())?;
    // one change to the phone at a time, whoever asks: held until this command ends
    let _held = match &cli.cmd {
        Cmd::Flash { .. } | Cmd::Provision { .. } => Some(hold::hold(&dev)?),
        Cmd::Phone {
            action: PhoneCmd::Reboot | PhoneCmd::Put { .. },
        } => Some(hold::hold(&dev)?),
        Cmd::Kernel {
            action:
                KernelCmd::Install { .. }
                | KernelCmd::Try { .. }
                | KernelCmd::Remove { .. }
                | KernelCmd::Keep { .. }
                | KernelCmd::Unkeep { .. },
        } => Some(hold::hold(&dev)?),
        Cmd::Suite {
            action: SuiteCmd::Put { .. },
        } => Some(hold::hold(&dev)?),
        _ => None,
    };
    let here = file
        .parent()
        .map(std::path::Path::to_path_buf)
        .unwrap_or_default();
    match cli.cmd {
        Cmd::Test
        | Cmd::Health { .. }
        | Cmd::Suite { .. }
        | Cmd::Judge {
            action: JudgeCmd::Read { .. },
        } if suite::not_applicable(&dev).is_some() => {
            // the health suite lives on a phone that has a login; this one has none, so it is not a blocker
            // and no password is asked (decision 2026-11-19-phone-reached-by-its-declared-transport)
            println!("{}", suite::not_applicable(&dev).expect("the guard held"));
            let only_reads = matches!(
                cli.cmd,
                Cmd::Suite {
                    action: SuiteCmd::Latest | SuiteCmd::List
                }
            );
            if !only_reads {
                std::process::exit(2);
            }
        }
        Cmd::Flash {
            now,
            image,
            bootloader,
            dtb,
            as_is,
        } => {
            if now != "now" {
                bail!("usage: lpoco-lab flash now IMAGE BOOTLOADER - it overwrites the phone");
            }
            flash::flash(&dev, &here, &image, &bootloader, dtb.as_deref(), as_is)?;
        }
        Cmd::Provision { now } => {
            if now != "now" {
                bail!("usage: lpoco-lab provision now - it shares this machine's connection with the phone for a while");
            }
            provision::provision(&dev, &here)?;
            let (well, said) = suite::after_change(&phone::Phone::find(&dev)?, false)?;
            println!("{said}");
            if !well {
                std::process::exit(1);
            }
        }
        Cmd::Hear { placed } => {
            hear::placed_or_refuse(placed)?;
            let checks = hear::hear(&dev, &phone::Phone::find(&dev)?)?;
            for c in &checks {
                println!("{:<5} {}  {}", c.outcome, c.key, c.detail);
            }
            if checks.iter().any(|c| c.outcome != "pass") {
                bail!("not every tone was heard");
            }
        }
        Cmd::Test => {
            let report = health::run_report(&dev, &here, &phone::Phone::find(&dev)?)?;
            let checks = health::parse(&report);
            for c in &checks {
                println!("{:5} {} - {}", c.outcome, c.key, c.detail);
            }
            let n = |o: &str| checks.iter().filter(|c| c.outcome == o).count();
            println!("{} pass, {} fail, {} skip", n("pass"), n("fail"), n("skip"));
            health::name_stale_pieces(&dev, &file, &report);
        }
        Cmd::Health { hear, placed } => {
            if hear {
                hear::placed_or_refuse(placed)?;
            }
            let r = health::health(&dev, &here, &file, &phone::Phone::find(&dev)?, hear)?;
            if r.is_empty() {
                println!(
                    "all is well ({} checks in the baseline)",
                    health::load_baseline(&dev).len()
                );
            } else {
                for x in &r {
                    println!("regressed: {x}");
                }
                std::process::exit(1);
            }
        }
        Cmd::Judge { action } => match action {
            JudgeCmd::Read {
                composition,
                from_image,
            } => println!(
                "{}",
                judge::read(
                    &dev,
                    &phone::Phone::find(&dev)?,
                    &composition,
                    from_image.as_deref()
                )?
            ),
            JudgeCmd::First { composition } => judged(&dev, &here, &composition, None)?,
            JudgeCmd::Candidate {
                composition,
                against,
            } => judged(&dev, &here, &composition, Some(&against))?,
            JudgeCmd::Discard { composition } => {
                println!("{}", judge::discard(&dev, &composition)?)
            }
            JudgeCmd::Accepted { composition } => println!(
                "{}",
                serde_json::to_string(&judge::accepted(&dev, &composition)?)?
            ),
            JudgeCmd::Compare {
                before,
                after,
                expected,
                same,
            } => compared(&before, &after, expected.as_deref(), same.as_deref())?,
            JudgeCmd::Word {
                composition,
                within,
            } => println!(
                "{}",
                judge::word(
                    &dev,
                    &here,
                    &composition,
                    within
                        .parse()
                        .with_context(|| format!("--within wants whole seconds, got {within:?}"))?
                )?
            ),
        },
        Cmd::Gather { now, docs, land } => {
            if now != "now" {
                bail!("usage: lpoco-lab gather now [--docs DIR] [--land] - it writes into this lab (and docs without a base)");
            }
            let waiting = &mut Default::default();
            println!("{}", gather::gather(&dev, &here, docs, land, waiting)?.said);
        }
        Cmd::Suite { action } => {
            let p = phone::Phone::find(&dev)?;
            match action {
                SuiteCmd::Put {
                    now,
                    runner,
                    here: as_is,
                } => {
                    if now != "now" {
                        bail!("usage: lpoco-lab suite put now [--runner FILE | --built-runner] [--here] - it changes the phone");
                    }
                    let runner = match runner {
                        Some(None) => Some(suite::built_runner()?),
                        Some(Some(file)) => Some(file),
                        None => None,
                    };
                    if as_is {
                        suite::put(&dev, &here, &p, runner.as_deref())?;
                    } else {
                        // what the lab's main holds - never a clone that has fallen behind (2026-11-17:
                        // a clone 40 commits behind put back checks and a gap main had left)
                        let lab =
                            gather::Place::at_main(&here, &dev.state_dir().join("places-put"))?;
                        let (main_dev, _) =
                            device::Device::load(Some(&lab.dir.join(device::MANIFEST)), &lab.dir)?;
                        eprintln!("the lab as its main has it: {}", lab.dir.display());
                        suite::put(&main_dev, &lab.dir, &p, runner.as_deref())?;
                    }
                }
                SuiteCmd::Run => {
                    let ran = suite::run(&p)?;
                    print!("{}", suite::said(&suite::rows(&ran.report)));
                    println!("the phone says: {}", ran.verdict);
                    if !ran.well {
                        std::process::exit(1);
                    }
                }
                SuiteCmd::Latest => print!("{}", suite::latest(&p)?),
                SuiteCmd::Off { test, reason, by } => {
                    print!("{}", suite::off(&p, &test, &reason, &by)?)
                }
                SuiteCmd::On { test } => print!("{}", suite::on(&p, &test)?),
                SuiteCmd::List => print!("{}", suite::list(&p)?),
            }
        }
        Cmd::Mcp => mcp::serve(dev)?,
        Cmd::Watch { ask, json } => match ask.as_deref() {
            None if !json => watch::watch(&dev, &here)?,
            Some("status") => print!("{}", watch::status(&dev, json)?),
            _ => bail!("usage: lpoco-lab watch [status [--json]]"),
        },
        Cmd::Fastboot { action } => match action {
            FastbootCmd::State => print!("{}", fastboot::state(&dev)?),
            FastbootCmd::Getvar { name } => println!("{}", fastboot::getvar(&dev, &name)?),
            FastbootCmd::Boot { now, image } => {
                if now != "now" {
                    bail!("usage: lpoco-lab fastboot boot now IMAGE - it boots the phone");
                }
                println!("{}", fastboot::boot(&dev, &image)?);
            }
            FastbootCmd::Reboot { now, bootloader } => {
                if now != "now" {
                    bail!("usage: lpoco-lab fastboot reboot now [--bootloader] - it reboots the phone");
                }
                println!("{}", fastboot::reboot(&dev, bootloader)?);
            }
            FastbootCmd::SetActive { now, slot } => {
                if now != "now" {
                    bail!("usage: lpoco-lab fastboot set-active now SLOT - it changes the phone's active slot");
                }
                println!("{}", fastboot::set_active(&dev, &slot)?);
            }
        },
        Cmd::Keeper { action } => match action {
            KeeperCmd::Take { name } => println!("{}", keeper::take(&dev, &name)?),
            KeeperCmd::Renew { name } => println!("{}", keeper::renew(&dev, &name)?),
            KeeperCmd::Release { .. } => unreachable!("answered before the manifest is read"),
            KeeperCmd::Status => println!("{}", keeper::status(&dev)),
        },
        Cmd::Guard { .. } | Cmd::Job { .. } | Cmd::ManifestCheck => {
            unreachable!("answered before the manifest is read")
        }
        Cmd::Kernel { action } => {
            let p = phone::Phone::find(&dev)?;
            match action {
                KernelCmd::Install {
                    name,
                    vmlinuz,
                    dtb,
                    modules,
                    cmdline,
                } => kernel::install(&p, &name, &vmlinuz, &dtb, &modules, &cmdline)?,
                KernelCmd::Try { name, dtb, cmdline } => {
                    let name = match (dtb, cmdline) {
                        (Some(_), Some(_)) => bail!(
                            "--dtb and --cmdline cannot be given together: try one, then the other"
                        ),
                        (Some(dtb), None) => kernel::with_dtb(&p, &name, &dtb)?,
                        (None, Some(args)) => kernel::with_cmdline(&p, &name, &args)?,
                        (None, None) => name,
                    };
                    println!("{}", outcome::try_and_report(&dev, &p, &name)?);
                    // the boot the try came to - the test kernel or stock - is measured like any other
                    let now = phone::Phone::find(&dev)?;
                    let (well, said) = suite::after_change(&now, true)?;
                    println!("{said}");
                    if !well {
                        std::process::exit(1);
                    }
                }
                KernelCmd::Log => kernel::log(&p)?,
                KernelCmd::Remove { name } => kernel::remove(&p, &name)?,
                KernelCmd::Keep { name, now } | KernelCmd::Unkeep { name, now } if now != "now" => {
                    bail!("usage: lpoco-lab kernel keep|unkeep {name} now - it changes which kernel the phone boots")
                }
                KernelCmd::Keep { name, .. } => kernel::keep(&p, &name)?,
                KernelCmd::Unkeep { name, .. } => kernel::unkeep(&p, &name)?,
            }
        }
        // its own ssh: a phone that offers too much, or refuses the key, is what it is there to say
        Cmd::OutsideLogin => {
            let checks = outside_login::measure(&dev)?;
            for c in &checks {
                println!("{}", outside_login::line(c));
            }
            if checks.iter().any(|c| c.outcome == "fail") {
                std::process::exit(1);
            }
        }
        Cmd::Phone { action } => {
            let p = phone::Phone::find(&dev)?;
            match action {
                PhoneCmd::Find => println!("{}", p.target),
                PhoneCmd::Sh { .. } | PhoneCmd::Root { .. } => unreachable!("answered by the door"),
                PhoneCmd::Put { local, remote } => p.put(&local, &remote)?,
                PhoneCmd::Reboot => {
                    let back = phone::reboot(&dev, &p)?;
                    let up = back.uptime().unwrap_or(0);
                    if up == 0 {
                        bail!("back, but its uptime could not be read");
                    }
                    println!("back: {} (up {up}s)", back.target);
                    let (well, said) = suite::after_change(&back, true)?;
                    println!("{said}");
                    if !well {
                        std::process::exit(1);
                    }
                }
            }
        }
    }
    Ok(())
}
