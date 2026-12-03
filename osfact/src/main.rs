// SPDX-License-Identifier: MIT OR Apache-2.0
//! osfact: the command. See cli.rs for the invocation surface.

mod cli;

use argenv_resolve::{InputResolveExt, OnProblems, Resolution};
use cli::{Command, Contract, Format};

const VERSION: &str = env!("CARGO_PKG_VERSION");

fn main() {
    let r = Contract::parse_and_lint(OnProblems::FailOnError);
    if Contract::HELP.get_from(&r).unwrap_or(false) {
        print!(
            "{}",
            cli::usage(
                "osfact",
                "os-factory: a device's installable image. Commands: compose --device FILE --distro FILE --format json; install now --plan FILE --dry-run; rootfs now --distro FILE --arch ARCH --out DIR; pack now --device FILE --distro FILE --built DIR --out DIR [--commons DIR] [--with PARTS]; init now --device NAME --out DIR."
            )
        );
        return;
    }
    if Contract::VERSION.get_from(&r).unwrap_or(false) {
        println!("osfact {VERSION}");
        return;
    }
    if let Err(e) = run(&r) {
        eprintln!("osfact: {e}");
        std::process::exit(2);
    }
}

fn run(r: &Resolution) -> Result<(), String> {
    let command = Contract::COMMAND.get_from(r).ok_or(
        "osfact needs a command: install, rootfs, pack, ramdisk, init, schema, check or compose (see --help)",
    )?;
    match command {
        Command::Schema => return schema(r),
        Command::Check => return check(r),
        Command::Compose => return compose(r),
        _ => {}
    }
    Contract::VERB
        .get_from(r)
        .ok_or("a command that acts needs the verb now: osfact COMMAND now ...")?;
    match command {
        Command::Install => install(r),
        Command::Rootfs => rootfs(r),
        Command::Tree => tree(r),
        Command::Pack => pack(r),
        Command::Init => init(r),
        Command::Ramdisk => ramdisk(r),
        Command::Schema | Command::Check | Command::Compose => unreachable!("answered above"),
    }
}

fn schema(r: &Resolution) -> Result<(), String> {
    let kind = Contract::KIND
        .get_from(r)
        .ok_or("schema needs --kind KIND (declaration, distro, install, part or composition)")?;
    print!(
        "{}",
        osfact::schema::of(osfact::schema::Kind::parse(&kind)?)
    );
    Ok(())
}

/// Prints the composition of the device, the distribution and the parts named, as data. Nothing is built or written,
/// and a refusal prints no half answer.
fn compose(r: &Resolution) -> Result<(), String> {
    let need = |v: Option<String>, flag: &str| v.ok_or(format!("compose needs {flag}"));
    let Format::Json = Contract::FORMAT
        .get_from(r)
        .ok_or("compose needs --format json (the one form it prints)")?;
    let composed = osfact::composition::of(&osfact::pack::ImageRequest {
        device_file: need(Contract::DEVICE.get_from(r), "--device FILE")?.into(),
        distro_file: need(Contract::DISTRO.get_from(r), "--distro FILE")?.into(),
        commons: Contract::COMMONS.get_from(r).map(Into::into),
        with: with_list(Contract::WITH.get_from(r)),
    })?;
    print!("{}", osfact::composition::json(&composed));
    Ok(())
}

/// Checks each file given, all of them, and fails once with every refusal.
fn check(r: &Resolution) -> Result<(), String> {
    let device = Contract::DEVICE.get_from(r);
    let distro = Contract::DISTRO.get_from(r);
    let plan = Contract::PLAN.get_from(r);
    let built = Contract::BUILT.get_from(r);
    let commons = Contract::COMMONS.get_from(r);
    if built.is_some() && device.is_none() {
        return Err(
            "check --built says where the declaration's device tree is: it needs --device".into(),
        );
    }
    if device.is_none() && distro.is_none() && plan.is_none() {
        return Err("check needs a file: --device, --distro or --plan".into());
    }
    let mut refused = Vec::new();
    let mut note = |what: &str, result: Result<(), String>| match result {
        Ok(()) => println!("ok: {what}"),
        Err(e) => refused.push(e),
    };
    if let Some(file) = device.clone() {
        note(
            &file,
            read(&file).and_then(|t| {
                osfact::relations::declaration(
                    &file,
                    &t,
                    built.as_deref().map(std::path::Path::new),
                )
            }),
        );
    }
    if let Some(file) = distro.clone() {
        note(
            &file,
            read(&file).and_then(|t| osfact::relations::profile(&file, &t)),
        );
    }
    if let Some(file) = plan {
        note(
            &file,
            read(&file).and_then(|t| osfact::relations::plan(&file, &t)),
        );
    }
    if device.is_some() || distro.is_some() || commons.is_some() {
        note(
            "the parts",
            parts_tree(device.as_deref(), distro.as_deref(), commons.as_deref()),
        );
    }
    if refused.is_empty() {
        Ok(())
    } else {
        Err(refused.join("\n"))
    }
}

/// The parts beside the device and the distribution and in the commons: each read, its needs found, and each one
/// composed alone with the distribution (when one is given), so a loop, an unknown need or a name the distribution has
/// no package for is found before a pack.
fn parts_tree(
    device: Option<&str>,
    distro: Option<&str>,
    commons: Option<&str>,
) -> Result<(), String> {
    let beside = |f: Option<&str>| {
        f.and_then(|f| std::path::Path::new(f).parent().map(|p| p.to_path_buf()))
            .map(|p| {
                if p.as_os_str().is_empty() {
                    ".".into()
                } else {
                    p
                }
            })
    };
    let roots = osfact::tree::Roots {
        device: beside(device),
        distro: beside(distro),
        commons: commons.map(Into::into),
    };
    let loaded = osfact::tree::load(&roots).map_err(|e| e.join("\n"))?;
    let profile = match distro {
        Some(f) => Some(osfact::distro::read(&read(f)?).map_err(|e| format!("{f}: {e}"))?),
        None => None,
    };
    osfact::compose::each(profile, &loaded).map_err(|e| e.join("\n"))
}

fn ramdisk(r: &Resolution) -> Result<(), String> {
    let need = |v: Option<String>, flag: &str| v.ok_or(format!("ramdisk needs {flag}"));
    let release = need(Contract::RELEASE.get_from(r), "--release RELEASE")?;
    let out = out_dir(need(Contract::OUT.get_from(r), "--out DIR")?)?;
    let image = osfact::pack::compose_image(&osfact::pack::ImageRequest {
        device_file: need(Contract::DEVICE.get_from(r), "--device FILE")?.into(),
        distro_file: need(Contract::DISTRO.get_from(r), "--distro FILE")?.into(),
        commons: Contract::COMMONS.get_from(r).map(Into::into),
        with: with_list(Contract::WITH.get_from(r)),
    })?;
    let made = osfact::ramdisk::generate(&image.ramdisk, &release)?;
    std::fs::create_dir_all(&out).map_err(|e| format!("{}: {e}", out.display()))?;
    for (name, text) in [
        ("ramdisk.spec", &made.spec),
        (osfact::ramdisk::LIST, &made.list),
    ] {
        let at = out.join(name);
        std::fs::write(&at, text).map_err(|e| format!("{}: {e}", at.display()))?;
        println!("wrote {}", at.display());
    }
    Ok(())
}

fn init(r: &Resolution) -> Result<(), String> {
    use osfact::init::Kind;
    let out = Contract::OUT.get_from(r).ok_or("init needs --out DIR")?;
    let (kind, name) = match (
        Contract::DEVICE.get_from(r),
        Contract::DISTRIBUTION.get_from(r),
    ) {
        (Some(n), None) => (Kind::Device, n),
        (None, Some(n)) => (Kind::Distribution, n),
        _ => return Err("init needs --device NAME or --distribution NAME, one of them".into()),
    };
    for file in osfact::init::write(kind, &name, std::path::Path::new(&out))? {
        println!("wrote {file}");
    }
    Ok(())
}

/// The part names of `--with`, comma-separated.
fn with_list(given: Option<String>) -> Vec<String> {
    given
        .map(|w| {
            w.split(',')
                .map(|n| n.trim().to_string())
                .filter(|n| !n.is_empty())
                .collect()
        })
        .unwrap_or_default()
}

fn read(file: &str) -> Result<String, String> {
    std::fs::read_to_string(file).map_err(|e| format!("{file}: {e}"))
}

fn install(r: &Resolution) -> Result<(), String> {
    let plan_file = Contract::PLAN
        .get_from(r)
        .ok_or("install needs --plan FILE")?;
    let text = std::fs::read_to_string(&plan_file).map_err(|e| format!("{plan_file}: {e}"))?;
    let plan = osfact::install::read(&text)?;
    for line in osfact::install::commands(&plan)? {
        println!("{line}");
    }
    if Contract::DRY_RUN.get_from(r).unwrap_or(false) {
        return Ok(());
    }
    let i = &plan.install;
    let serial = std::env::var(&i.serial_env)
        .map_err(|_| format!("install now needs the device's serial in ${}", i.serial_env))?;
    let mut device = osfact::device::Live::new(serial, i.connection.clone())
        .with_root(i.root_connection.clone());
    // the run's log lies beside its plan: what the device said is read there when a step fails
    let log = std::path::Path::new(&plan_file).with_file_name("install.log");
    println!("the run's log: {}", log.display());
    osfact::install::run_logged(&plan, &mut device, &log, &mut |line| println!("{line}"))
}

fn pack(r: &Resolution) -> Result<(), String> {
    let need = |v: Option<String>, flag: &str| v.ok_or(format!("pack needs {flag}"));
    osfact::pack::make(&osfact::pack::Request {
        device_file: need(Contract::DEVICE.get_from(r), "--device FILE")?.into(),
        distro_file: need(Contract::DISTRO.get_from(r), "--distro FILE")?.into(),
        built: need(Contract::BUILT.get_from(r), "--built DIR")?.into(),
        commons: Contract::COMMONS.get_from(r).map(Into::into),
        with: with_list(Contract::WITH.get_from(r)),
        out: out_dir(need(Contract::OUT.get_from(r), "--out DIR")?)?,
        size_mib: Contract::SIZE_MIB
            .get_from(r)
            .ok_or("pack needs --size-mib (declared with a default)")?,
        dry_run: Contract::DRY_RUN.get_from(r).unwrap_or(false),
    })
}

/// Inside the namespace the build entered: the tree of the profile with its scripts run, tidied and tarred.
fn tree(r: &Resolution) -> Result<(), String> {
    let need = |v: Option<String>, flag: &str| v.ok_or(format!("tree needs {flag}"));
    osfact::rootfs::tree(&osfact::rootfs::TreeJob {
        distro_file: need(Contract::DISTRO.get_from(r), "--distro FILE")?.into(),
        arch: need(Contract::ARCH.get_from(r), "--arch ARCH")?,
        work: need(Contract::WORK.get_from(r), "--work DIR")?.into(),
        tree: need(Contract::TREE.get_from(r), "--tree DIR")?.into(),
        tarball: need(Contract::TARBALL.get_from(r), "--tarball FILE")?.into(),
    })
}

fn rootfs(r: &Resolution) -> Result<(), String> {
    let need = |v: Option<String>, flag: &str| v.ok_or(format!("rootfs needs {flag}"));
    osfact::rootfs::make(&osfact::rootfs::Request {
        distro_file: need(Contract::DISTRO.get_from(r), "--distro FILE")?.into(),
        arch: need(Contract::ARCH.get_from(r), "--arch ARCH")?,
        out: out_dir(need(Contract::OUT.get_from(r), "--out DIR")?)?,
        size_mib: Contract::SIZE_MIB
            .get_from(r)
            .ok_or("rootfs needs --size-mib (declared with a default)")?,
        dry_run: Contract::DRY_RUN.get_from(r).unwrap_or(false),
    })
}

/// The out directory as an absolute path: apk reads its keys directory after it enters the root tree, so a
/// relative path to it finds no key (every index "UNTRUSTED signature").
fn out_dir(given: String) -> Result<std::path::PathBuf, String> {
    std::path::absolute(&given).map_err(|e| format!("--out {given}: {e}"))
}
