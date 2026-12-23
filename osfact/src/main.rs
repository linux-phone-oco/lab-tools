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
                "os-factory: a device's installable image. Commands: compose --device FILE --distro FILE --format json; verify --root DIR|TARBALL --composition FILE; install now --plan FILE --dry-run; rootfs now --device FILE --distro FILE --out DIR; boot now --device FILE --built DIR --out DIR; pack now --device FILE --distro FILE --built DIR --out DIR [--commons DIR] [--with PARTS]; init now --device NAME --out DIR."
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
        "osfact needs a command: install, rootfs, boot, pack, ramdisk, init, schema, check, compose or verify (see --help)",
    )?;
    match command {
        Command::Schema => return schema(r),
        Command::Check => return check(r),
        Command::Compose => return compose(r),
        Command::Verify => return verify(r),
        _ => {}
    }
    Contract::VERB
        .get_from(r)
        .ok_or("a command that acts needs the verb now: osfact COMMAND now ...")?;
    match command {
        Command::Install => install(r),
        Command::Rootfs => rootfs(r),
        Command::Boot => boot(r),
        Command::Tree => tree(r),
        Command::Pack => pack(r),
        Command::Init => init(r),
        Command::Ramdisk => ramdisk(r),
        Command::Schema | Command::Check | Command::Compose | Command::Verify => {
            unreachable!("answered above")
        }
    }
}

fn schema(r: &Resolution) -> Result<(), String> {
    let kind = Contract::KIND.get_from(r).ok_or(
        "schema needs --kind KIND (declaration, distro, install, part, composition or image-set)",
    )?;
    print!(
        "{}",
        osfact::schema::of(osfact::schema::Kind::parse(&kind)?)
    );
    Ok(())
}

/// Prints the composition of the device, the distribution and the parts named, as data. Nothing is built or written,
/// and a refusal prints no half answer.
fn compose(r: &Resolution) -> Result<(), String> {
    let Format::Json = Contract::FORMAT
        .get_from(r)
        .ok_or("compose needs --format json (the one form it prints)")?;
    let composed = composition_of(&image_request(r, "compose")?)?;
    print!("{}", osfact::composition::json(&composed));
    Ok(())
}

/// The composition of what was asked, of a device file whose [install] reads too.
fn composition_of(
    request: &osfact::pack::ImageRequest,
) -> Result<osfact::composition::Composed, String> {
    install_reads(&request.device_file)?;
    osfact::composition::of(request)
}

/// Refuses a device file whose [install] osfact does not read: making images reads none of it, and a command refuses
/// the whole of a device file. Asked before anything is made of the file.
fn install_reads(device_file: &std::path::Path) -> Result<(), String> {
    let file = device_file.display().to_string();
    osfact::install_tables::check(&read(&file)?).map_err(|e| format!("{file}: {e}"))?;
    Ok(())
}

/// The device, the distribution and the parts a composition is made from, as COMMAND was given them.
fn image_request(r: &Resolution, command: &str) -> Result<osfact::pack::ImageRequest, String> {
    let need = |v: Option<String>, flag: &str| v.ok_or(format!("{command} needs {flag}"));
    Ok(osfact::pack::ImageRequest {
        device_file: need(Contract::DEVICE.get_from(r), "--device FILE")?.into(),
        distro_file: need(Contract::DISTRO.get_from(r), "--distro FILE")?.into(),
        commons: Contract::COMMONS.get_from(r).map(Into::into),
        with: with_list(Contract::WITH.get_from(r)),
    })
}

/// Checks a built root against its composition and prints a pass or fail line for each thing asked of it; any fail
/// fails the command. The root is only read.
fn verify(r: &Resolution) -> Result<(), String> {
    let given = Contract::ROOT
        .get_from(r)
        .ok_or("verify needs --root DIR|TARBALL")?;
    let composed = composition_given(r)?;
    let root = osfact::root_tree::RootTree::open(std::path::Path::new(&given))?;
    let lines = osfact::verify::root(&composed, &root)?;
    for line in &lines {
        println!("{line}");
    }
    match osfact::verify::failed(&lines) {
        0 => Ok(()),
        n => Err(format!(
            "verify: {n} of {} answers of {given} fail",
            lines.len()
        )),
    }
}

/// The composition verify checks against: the file compose printed, or the one made here from the device and the
/// distribution; both given is refused, since they could differ.
fn composition_given(r: &Resolution) -> Result<osfact::composition::Composed, String> {
    let Some(file) = Contract::COMPOSITION.get_from(r) else {
        return composition_of(&image_request(r, "verify without --composition")?);
    };
    let composes = [
        Contract::DEVICE.get_from(r),
        Contract::DISTRO.get_from(r),
        Contract::COMMONS.get_from(r),
        Contract::WITH.get_from(r),
    ];
    if composes.iter().any(Option::is_some) {
        return Err(
            "verify takes --composition FILE or what composes one (--device, --distro, --commons, --with), not both"
                .into(),
        );
    }
    osfact::composition::read(&read(&file)?).map_err(|e| format!("{file}: {e}"))
}

/// Checks each file given, all of them, and fails once with every refusal.
fn check(r: &Resolution) -> Result<(), String> {
    let device = Contract::DEVICE.get_from(r);
    let distro = Contract::DISTRO.get_from(r);
    let plan = Contract::PLAN.get_from(r);
    let built = Contract::BUILT.get_from(r);
    let commons = Contract::COMMONS.get_from(r);
    let given = Contract::INDEX.get_from(r);
    let index = with_list(given.clone());
    if given.is_some() && index.is_empty() {
        return Err("check --index names no file".into());
    }
    if !index.is_empty() && distro.is_none() {
        return Err(
            "check --index holds the packages of one distribution: it needs --distro".into(),
        );
    }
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
        let given = distro.as_deref().map(distribution_named);
        note(
            &file,
            read(&file).and_then(|t| {
                osfact::install_tables::check(&t).map_err(|e| format!("{file}: {e}"))?;
                osfact::relations::declaration(
                    &file,
                    &t,
                    built.as_deref().map(std::path::Path::new),
                )?;
                osfact::plan::way_back_waits(&file, &t)?;
                match &given {
                    // a --distro file that does not read is refused as itself; which distribution it is, is not known
                    Some(None) => Ok(()),
                    known => osfact::relations::composed_distributions(
                        &file,
                        &t,
                        known.as_ref().and_then(|name| name.as_deref()),
                    ),
                }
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
            read(&file).and_then(|t| osfact::plan::plan(&file, &t)),
        );
    }
    if device.is_some() || distro.is_some() || commons.is_some() {
        note(
            "the parts",
            parts_tree(
                device.as_deref(),
                distro.as_deref(),
                commons.as_deref(),
                &index,
            ),
        );
    }
    if refused.is_empty() {
        Ok(())
    } else {
        Err(refused.join("\n"))
    }
}

/// The name of the distribution a --distro file is of; none when the file does not read (check says that of the
/// file itself).
fn distribution_named(file: &str) -> Option<String> {
    let profile = osfact::distro::read(&read(file).ok()?).ok()?;
    Some(profile.distro.name)
}

/// The parts beside the device and the distribution and in the commons: each read, its needs found, and each one
/// composed alone with the distribution (when one is given), so a loop, an unknown need or a name the distribution has
/// no package for is found before a pack; with index files, a package none of them holds too.
fn parts_tree(
    device: Option<&str>,
    distro: Option<&str>,
    commons: Option<&str>,
    index: &[String],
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
    let mut refused = osfact::compose::each(profile.clone(), &loaded)
        .err()
        .unwrap_or_default();
    if let (Some(profile), false) = (&profile, index.is_empty()) {
        let of_files = device.map(|d| given_as_files(d, &profile.distro.name));
        // an index that does not read is one more refusal, beside what composing found
        refused.extend(
            not_in_index(profile, &loaded, index, of_files.unwrap_or_default())
                .unwrap_or_else(|e| vec![e]),
        );
    }
    if refused.is_empty() {
        Ok(())
    } else {
        Err(refused.join("\n"))
    }
}

/// The packages the device gives DISTRIBUTION as files of the lab (`[package_files]`): no index holds them. A
/// declaration that does not read gives none; check says that of the declaration itself.
fn given_as_files(device: &str, distribution: &str) -> Vec<String> {
    let declared = read(device)
        .ok()
        .and_then(|text| osfact::declaration::check(&text).ok());
    let files = declared.and_then(|d| d.package_files);
    files
        .iter()
        .flat_map(|f| f.names(distribution))
        .map(ToString::to_string)
        .collect()
}

/// The packages the distribution and each part install that neither the index files given nor a file of the lab
/// (`of_files`) holds.
fn not_in_index(
    profile: &osfact::distro::Profile,
    loaded: &[osfact::tree::Loaded],
    files: &[String],
    of_files: Vec<String>,
) -> Result<Vec<String>, String> {
    let format = osfact::pkgformat::for_format(&profile.distro.format)?;
    let files: Vec<std::path::PathBuf> = files.iter().map(Into::into).collect();
    let index = osfact::pkgformat::Index::read(format.as_ref(), &files)?.and_holds(of_files);
    Ok(osfact::compose::not_in_index(profile, loaded, &index))
}

fn ramdisk(r: &Resolution) -> Result<(), String> {
    let need = |v: Option<String>, flag: &str| v.ok_or(format!("ramdisk needs {flag}"));
    let release = need(Contract::RELEASE.get_from(r), "--release RELEASE")?;
    let out = out_dir(need(Contract::OUT.get_from(r), "--out DIR")?)?;
    let request = osfact::pack::ImageRequest {
        device_file: need(Contract::DEVICE.get_from(r), "--device FILE")?.into(),
        distro_file: need(Contract::DISTRO.get_from(r), "--distro FILE")?.into(),
        commons: Contract::COMMONS.get_from(r).map(Into::into),
        with: with_list(Contract::WITH.get_from(r)),
    };
    install_reads(&request.device_file)?;
    let image = osfact::pack::compose_image(&request)?;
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

/// The root of one distribution for one device, as COMMAND was asked for it.
fn root_request(r: &Resolution, command: &str) -> Result<osfact::pack::RootRequest, String> {
    let need = |v: Option<String>, flag: &str| v.ok_or(format!("{command} needs {flag}"));
    Ok(osfact::pack::RootRequest {
        device_file: need(Contract::DEVICE.get_from(r), "--device FILE")?.into(),
        distro_file: need(Contract::DISTRO.get_from(r), "--distro FILE")?.into(),
        commons: Contract::COMMONS.get_from(r).map(Into::into),
        with: with_list(Contract::WITH.get_from(r)),
        pins: Contract::PINS.get_from(r).map(Into::into),
        kept: Contract::KEPT.get_from(r).map(Into::into),
        kept_tools: Contract::KEPT_TOOLS.get_from(r).unwrap_or(false),
        image: Contract::IMAGE.get_from(r),
        out: out_dir(need(Contract::OUT.get_from(r), "--out DIR")?)?,
        size_mib: Contract::SIZE_MIB.get_from(r).ok_or(format!(
            "{command} needs --size-mib (declared with a default)"
        ))?,
        dry_run: Contract::DRY_RUN.get_from(r).unwrap_or(false),
    })
}

fn pack(r: &Resolution) -> Result<(), String> {
    let request = osfact::pack::Request {
        root: root_request(r, "pack")?,
        built: Contract::BUILT
            .get_from(r)
            .ok_or("pack needs --built DIR")?
            .into(),
    };
    let (device_file, image) = (&request.root.device_file, request.root.image.as_deref());
    install_reads(device_file)?;
    let declared = osfact::pack::read_declaration(device_file, image)?;
    osfact::plan::before_pack(&request, &declared)?;
    let packed = osfact::pack::make(&request, &declared)?;
    osfact::plan::write_plan(&request, &declared, &packed)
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
        source: Contract::SOURCE.get_from(r).map(Into::into),
    })
}

/// The root image alone: of a device, composed as a pack composes it, or of a distribution file as it is.
fn rootfs(r: &Resolution) -> Result<(), String> {
    if Contract::DEVICE.get_from(r).is_none() {
        return rootfs_of_a_distribution(r);
    }
    if Contract::ARCH.get_from(r).is_some() {
        return Err("rootfs: --arch is the device's to say ([device] arch): give --device or --arch, not both".into());
    }
    let request = root_request(r, "rootfs")?;
    install_reads(&request.device_file)?;
    let device = osfact::pack::read_device(&request.device_file, request.image.as_deref())?;
    osfact::pack::make_root(&request, &device)
}

/// The root image of a distribution file as it is. It is for no device, so no image set says which: one an earlier run
/// left in OUT names another root, and goes.
fn rootfs_of_a_distribution(r: &Resolution) -> Result<(), String> {
    let need = |v: Option<String>, flag: &str| v.ok_or(format!("rootfs needs {flag}"));
    let composes = [
        (Contract::COMMONS.get_from(r).is_some(), "--commons"),
        (Contract::WITH.get_from(r).is_some(), "--with"),
        (Contract::PINS.get_from(r).is_some(), "--pins"),
        (Contract::KEPT.get_from(r).is_some(), "--kept"),
        (
            Contract::KEPT_TOOLS.get_from(r).unwrap_or(false),
            "--kept-tools",
        ),
        (Contract::IMAGE.get_from(r).is_some(), "--image"),
    ];
    if let Some((_, flag)) = composes.iter().find(|(given, _)| *given) {
        return Err(format!(
            "rootfs {flag} is of a device's root: it needs --device FILE"
        ));
    }
    let request = osfact::rootfs::Request {
        distro_file: need(Contract::DISTRO.get_from(r), "--distro FILE")?.into(),
        arch: need(Contract::ARCH.get_from(r), "--device FILE or --arch ARCH")?,
        out: out_dir(need(Contract::OUT.get_from(r), "--out DIR")?)?,
        size_mib: Contract::SIZE_MIB
            .get_from(r)
            .ok_or("rootfs needs --size-mib (declared with a default)")?,
        dry_run: Contract::DRY_RUN.get_from(r).unwrap_or(false),
        kept: None,
        kept_tools: false,
    };
    if !request.dry_run {
        osfact::pack::withdraw_set(&request.out)?;
    }
    osfact::rootfs::make(&request)?;
    osfact::rootfs::keep(&request)
}

/// The boot image alone, of the device and the built files.
fn boot(r: &Resolution) -> Result<(), String> {
    let need = |v: Option<String>, flag: &str| v.ok_or(format!("boot needs {flag}"));
    let request = osfact::pack::BootRequest {
        device_file: need(Contract::DEVICE.get_from(r), "--device FILE")?.into(),
        built: need(Contract::BUILT.get_from(r), "--built DIR")?.into(),
        image: Contract::IMAGE.get_from(r),
        out: out_dir(need(Contract::OUT.get_from(r), "--out DIR")?)?,
        dry_run: Contract::DRY_RUN.get_from(r).unwrap_or(false),
    };
    install_reads(&request.device_file)?;
    let declared = osfact::pack::read_declaration(&request.device_file, request.image.as_deref())?;
    osfact::pack::make_boot(&request, &declared)
}

/// The out directory as an absolute path: apk reads its keys directory after it enters the root tree, so a
/// relative path to it finds no key (every index "UNTRUSTED signature").
fn out_dir(given: String) -> Result<std::path::PathBuf, String> {
    std::path::absolute(&given).map_err(|e| format!("--out {given}: {e}"))
}
