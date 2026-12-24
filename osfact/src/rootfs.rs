//! The root file system of an image, made without root: a root tree installed by the profile's package format as the
//! root of a user namespace of the build, its packages' install scripts run (under the profile's user-mode emulator
//! when the root is of another machine kind), an ext4 image of its tar (mke2fs -d), built twice and compared. The package
//! files it was installed from are kept beside it (`kept`); given such a folder, it installs from that and nothing
//! else. `--dry-run` prints each command and runs none. Source of the image steps: see tests/rootfs_apk.rs.

use crate::clock_floor::{self, ClockFloor};
use crate::distro::{self, PerMachineForm, Profile};
use crate::package_file::{self, GivenPackage, PackageName};
use crate::pkgformat::{
    self, AfterBuild, Archive, Get, GivenSource, Indexed, InstallStep, KeptPackages, Listed,
    OfFiles, PackageFormat, Place, Source, Tools, FILE_EPOCH,
};
use crate::root_tree::RootTree;
use crate::{after_scripts, initsys, kept, namespace, pinned, root_links};
use image_set::digest::sha256;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

/// In OUT, the versions the root holds: the root's own packages file, kept outside the image.
pub const PACKAGES_FILE: &str = "packages";
/// The image's file system id and hash seed: fixed, so the image is the same twice.
const FS_UUID: &str = "7e1c3a52-0b6d-4f0e-9a41-2d8a6c1e5b90";

pub struct Request {
    pub distro_file: PathBuf,
    pub arch: String,
    pub out: PathBuf,
    pub size_mib: u64,
    pub dry_run: bool,
    /// A kept folder: the distribution's pinned packages are installed from its files, and from nowhere else.
    pub kept: Option<PathBuf>,
    /// The tool folder the kept folder lists, in place of the distribution's pins: asked by a person, never assumed.
    pub kept_tools: bool,
}

/// What the procedure does, in order; each step is one named call below. The files the root was installed from are
/// kept by `keep`, which a caller runs once it takes the root.
pub fn make(req: &Request) -> Result<(), String> {
    make_of(req, &read_profile(&req.distro_file)?)
}

/// `make` of a profile the caller holds: a dry run lists a root no distribution file says yet, its pins included.
pub fn make_of(req: &Request, profile: &Profile) -> Result<(), String> {
    let format = pkgformat::for_format(&profile.distro.format)?;
    let sh = Shell { dry: req.dry_run };
    if !req.dry_run {
        kept_stands(&*format, profile, &req.arch, &req.out, req.kept.as_deref())?;
    }
    let work = req.out.join("work");
    sh.run(&["mkdir", "-p", path(&work)], &[])?;
    let (profile, said) = with_the_kept_tools(&*format, profile.clone(), req)?;
    if let Some(said) = said {
        say(&said);
    }
    let profile = &profile;
    fetch_tools(
        &sh,
        &*format,
        profile,
        &work,
        &req.arch,
        req.kept.as_deref(),
    )?;
    let source = source_of_kept(&sh, &*format, profile, req, &work)?;
    let source = source.as_deref();
    if let Some(indexes) = format.indexes(&work) {
        sh.run(&["rm", "-rf", path(&indexes)], &[])?;
    }
    let built = build_image(&sh, &*format, profile, req, source, 1).and_then(|first| {
        let second = build_image(&sh, &*format, profile, req, source, 2)?;
        Ok((first, second))
    });
    // what an install made under the namespace's other ids goes, whether it ended well or not; a format that leaves none
    // leaves a failed build's trees to be looked at
    let mut left = format.build_folders(&work);
    if built.is_err() && !left.is_empty() {
        left.extend(["tree-1", "tree-2"].map(|tree| work.join(tree)));
    }
    let removed = remove_as_the_namespace_s_root(&sh, &left);
    let (first, second) = match (built, removed) {
        (Ok(built), Ok(())) => built,
        (Ok(_), Err(e)) | (Err(e), Ok(())) => return Err(e),
        (Err(e), Err(left)) => return Err(format!("{e}; and {left}")),
    };
    publish(&sh, req, &first, &second)?;
    for warning in format.warnings(profile) {
        say(&warning);
    }
    say(&ClockFloor::of(profile)?.said());
    Ok(())
}

/// Removes FOLDERS as the root of a namespace of the build: they hold files of its other ids, which the caller cannot
/// remove. Nothing under another file system is removed.
fn remove_as_the_namespace_s_root(sh: &Shell, folders: &[PathBuf]) -> Result<(), String> {
    if folders.is_empty() {
        return Ok(());
    }
    let mut rm = ["rm", "-rf", "--one-file-system"]
        .map(String::from)
        .to_vec();
    rm.extend(folders.iter().map(|f| f.to_string_lossy().into_owned()));
    sh.run_all(&namespace::enter(&rm), &[])
}

fn read_profile(file: &Path) -> Result<Profile, String> {
    let text = fs::read_to_string(file).map_err(|e| format!("{}: {e}", file.display()))?;
    distro::read(&text)
}

/// A kept folder already in OUT is never changed: a pack that would keep other files is refused before anything is
/// built. A format that keeps none yet touches no folder.
pub fn kept_stands(
    format: &dyn PackageFormat,
    profile: &Profile,
    arch: &str,
    out: &Path,
    given: Option<&Path>,
) -> Result<(), String> {
    let Ok(keeps) = format.kept() else {
        return Ok(());
    };
    let folder = out.join(kept::DIR);
    // a folder that is not there holds no file
    let present = kept::files(&folder).unwrap_or_default();
    let wanted =
        (!profile.pinned.is_empty()).then(|| keeps.files(profile, arch, &profile.pinned, &present));
    let may_not = package_file::sums_not_passed_on(&profile.package_file);
    kept::stands(&folder, wanted.as_ref(), given, &may_not)
}

/// The profile whose tool folder the root is made with, and what is said of it. A kept folder that lists a tool folder
/// is held to the profile's pins: where the two name other files the build is refused, unless a person asks for the
/// kept ones (`kept_tools`), and then what differs is said.
fn with_the_kept_tools(
    format: &dyn PackageFormat,
    mut profile: Profile,
    req: &Request,
) -> Result<(Profile, Option<String>), String> {
    let list = req
        .kept
        .as_deref()
        .and_then(|folder| kept::tool(folder, kept::TOOL_LIST));
    let (Ok(keeps), Some(list)) = (format.kept(), list) else {
        if req.kept_tools {
            return Err("--kept-tools: no kept folder that lists a tool folder was given".into());
        }
        return Ok((profile, None));
    };
    let text = fs::read_to_string(&list).map_err(|e| format!("{}: {e}", list.display()))?;
    let differ = keeps.tool_differences(&profile, &text)?.join("; ");
    if !req.kept_tools {
        if differ.is_empty() {
            return Ok((profile, None));
        }
        return Err(format!(
            "{} names other tool files than the distribution's [tools] pins: {differ}. To make the root with the kept ones all the same, say --kept-tools",
            list.display()
        ));
    }
    keeps.use_tool_list(&mut profile, &text)?;
    let differ = if differ.is_empty() {
        "the files the distribution pins".to_string()
    } else {
        format!("not the distribution's pins: {differ}")
    };
    let said = format!(
        "tools: --kept-tools: the tool folder {} lists, {differ}",
        list.display()
    );
    Ok((profile, Some(said)))
}

/// Where a kept folder was given: the source the format makes of its files, under WORK/source, for both builds.
fn source_of_kept(
    sh: &Shell,
    format: &dyn PackageFormat,
    profile: &Profile,
    req: &Request,
    work: &Path,
) -> Result<Option<PathBuf>, String> {
    let Some(folder) = &req.kept else {
        return Ok(None);
    };
    let keeps = format.kept()?;
    if profile.pinned.is_empty() {
        return Err(
            "a kept folder is installed at its pins, and the distribution pins no package".into(),
        );
    }
    // a folder that does not read holds no file: `take` says why it does not
    let present = kept::files(folder).unwrap_or_default();
    let wanted = keeps.files(profile, &req.arch, &profile.pinned, &present);
    let source = work.join("source");
    let files_dir = keeps.files_dir(&source, &req.arch);
    sh.run(&["rm", "-rf", path(&source)], &[])?;
    sh.step(
        &format!(
            "take the {} package files of {}, each held to its {}",
            wanted.len(),
            folder.display(),
            kept::SUMS
        ),
        || kept::take(folder, &wanted, &files_dir),
    )?;
    let apart = match keeps.lab_files_held(work) {
        Some(_) => lab_names(keeps, profile, &req.arch, &profile.pinned, &present),
        None => BTreeSet::new(),
    };
    let files: Vec<PathBuf> = wanted
        .difference(&apart)
        .map(|name| files_dir.join(name))
        .collect();
    let tools = trust_our_repositories(sh, profile, format.tools(work), work)?;
    make_source(
        sh,
        format,
        &source,
        keeps.source(&files, &tools, &source, &req.arch),
    )?;
    Ok(Some(source))
}

/// The names of the files, among those of PACKAGES, that hold the lab's (PROFILE's package files).
fn lab_names(
    keeps: &dyn KeptPackages,
    profile: &Profile,
    arch: &str,
    packages: &[pinned::PackageVersion],
    present: &BTreeSet<String>,
) -> BTreeSet<String> {
    let lab: Vec<pinned::PackageVersion> = packages
        .iter()
        .filter(|p| of_the_lab(profile, &p.name))
        .cloned()
        .collect();
    keeps.files(profile, arch, &lab, present)
}

fn of_the_lab(profile: &Profile, name: &str) -> bool {
    profile.package_file.iter().any(|g| g.name.as_str() == name)
}

/// The steps that make SOURCE, in order. A step that fails takes SOURCE with it: a key made to sign it never stays.
fn make_source(
    sh: &Shell,
    format: &dyn PackageFormat,
    source: &Path,
    steps: Vec<InstallStep>,
) -> Result<(), String> {
    for step in steps {
        if let Err(e) = install_step(sh, format, step) {
            return Err(match fs::remove_dir_all(source) {
                Ok(()) => e,
                Err(kept) => format!("{e}; and {} is not removed: {kept}", source.display()),
            });
        }
    }
    Ok(())
}

/// The pinned downloads, each checked by its sha256 before it is unpacked into WORK/<into>: taken from the tools
/// folder of a kept folder where one is given and holds it.
fn fetch_tools(
    sh: &Shell,
    format: &dyn PackageFormat,
    profile: &Profile,
    work: &Path,
    arch: &str,
    given: Option<&Path>,
) -> Result<(), String> {
    let dl = work.join("dl");
    sh.run(&["mkdir", "-p", path(&dl)], &[])?;
    let mut emptied = BTreeSet::new();
    for f in format.fetches(profile, std::env::consts::ARCH, arch)? {
        let file = dl.join(&f.file);
        let kept = given.and_then(|folder| kept::tool(folder, &f.file));
        if let (Some(folder), None) = (given, &kept) {
            say(&format!(
                "pinned: {} is not in {}: it is downloaded as the profile says, unless OUT already holds it",
                f.file,
                folder.join(kept::TOOLS).display()
            ));
        }
        if let Some(kept) = kept {
            sh.step(
                &format!(
                    "take {} from {}",
                    f.file,
                    kept.parent().map(path).unwrap_or_default()
                ),
                || copy(&kept, &file),
            )?;
        } else if !sh.dry && file.exists() && sha256(&file)? == f.sha256 {
            say(&format!("pinned: {} already downloaded", f.file));
        } else {
            let mut urls = vec![f.url.as_str()];
            urls.extend(f.kept.as_deref());
            if let [_, kept] = urls[..] {
                if sh.dry {
                    say(&format!("(if the mirror no longer has {}: {kept})", f.file));
                }
            }
            download_from(&urls, |url| curl(sh, url, &file))?;
        }
        sh.check(&format!("{} sha256 is {}", f.file, f.sha256), || {
            held_to(&file, &f.sha256)
        })?;
        let into = work.join(&f.into);
        // several downloads may share a folder: it is emptied before the first, of what an earlier run left
        if emptied.insert(f.into.clone()) {
            sh.run(&["rm", "-rf", path(&into)], &[])?;
            sh.run(&["mkdir", "-p", path(&into)], &[])?;
        }
        unpack(sh, f.archive, &file, &into, f.only.as_deref())?;
    }
    Ok(())
}

fn curl(sh: &Shell, url: &str, into: &Path) -> Result<(), String> {
    sh.run(
        &[
            "curl",
            "-sSfL",
            "--proto",
            "=https",
            "--proto-redir",
            "=https",
            "--retry",
            "3",
            url,
            "-o",
            path(into),
        ],
        &[],
    )
}

fn held_to(file: &Path, sum: &str) -> Result<(), String> {
    let got = sha256(file)?;
    (got == sum).then_some(()).ok_or(format!(
        "{}: sha256 is {got}, not the pinned {sum}",
        file.display()
    ))
}

fn copy(from: &Path, to: &Path) -> Result<(), String> {
    fs::copy(from, to)
        .map(drop)
        .map_err(|e| format!("{} to {}: {e}", from.display(), to.display()))
}

/// One file of a source into its place (`Get`): from where the pack holds it, from an earlier fetch of the pack, or
/// fetched; a file whose signed index says a sha256 is held to it, whichever it came from.
fn get(sh: &Shell, file: &Get) -> Result<(), String> {
    let from = file.url.as_deref().unwrap_or_else(|| path(&file.held));
    sh.step(&format!("get {from} to {}", file.to.display()), || {
        if !file.held.exists() {
            let url = file
                .url
                .as_deref()
                .ok_or_else(|| format!("{} is not in the kept folder", file.held.display()))?;
            let stays = file.once.as_deref().unwrap_or(&file.held);
            let whole = match &file.sha256 {
                Some(sum) => stays.exists() && sha256(stays)? == *sum,
                None => stays.exists(),
            };
            if !whole {
                fetch(sh, url, stays)?;
            }
            if stays != file.held {
                copy(stays, &file.held)?;
            }
        }
        if let Some(sum) = &file.sha256 {
            held_to(&file.held, sum)?;
        }
        if let Some(dir) = file.to.parent() {
            fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        }
        copy(&file.held, &file.to)
    })
}

/// URL into FILE, whole or not at all.
fn fetch(sh: &Shell, url: &str, file: &Path) -> Result<(), String> {
    if let Some(dir) = file.parent() {
        fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    }
    let part = PathBuf::from(format!("{}.part", file.display()));
    curl(sh, url, &part)?;
    fs::rename(&part, file).map_err(|e| format!("{}: {e}", file.display()))
}

/// One download from the first URL that answers: the distribution's mirror, then our kept copy when the pin names one.
/// Returns the URL that answered; when none does, the failure names every URL tried.
pub fn download_from(
    urls: &[&str],
    mut get: impl FnMut(&str) -> Result<(), String>,
) -> Result<String, String> {
    let mut failed = Vec::new();
    for url in urls {
        match get(url) {
            Ok(()) => return Ok((*url).to_string()),
            Err(e) => failed.push(format!("{url}: {e}")),
        }
    }
    let keep = if urls.len() == 1 {
        "; a mirror keeps only the current revision of a package: keep our copy of the pinned file and name it in the pin (kept = \"https://...\")"
    } else {
        ""
    };
    Err(format!(
        "no copy of the download answered: {}{keep}",
        failed.join("; ")
    ))
}

/// The member of a .deb that holds its files: every pinned deb here is xz (measured on qemu-user, deb(5)).
const DEB_DATA: &str = "data.tar.xz";

/// One download unpacked into its folder.
fn unpack(
    sh: &Shell,
    archive: Archive,
    file: &Path,
    into: &Path,
    only: Option<&str>,
) -> Result<(), String> {
    match archive {
        Archive::TarGz if only.is_some() => Err(format!(
            "{}: a single file is taken from a deb only, not from a tar.gz",
            file.display()
        )),
        Archive::TarGz => sh.run(&["tar", "-xzf", path(file), "-C", path(into)], &[]),
        Archive::Copy => sh.run(&["cp", path(file), path(into)], &[]),
        Archive::Deb => {
            sh.run(
                &["ar", "x", path(file), "--output", path(into), DEB_DATA],
                &[],
            )?;
            let data = into.join(DEB_DATA);
            // the members of a deb data tar start with "./"
            let member = only.map(|o| format!("./{o}"));
            let mut cmd = vec!["tar", "-xf", path(&data), "-C", path(into)];
            cmd.extend(member.as_deref());
            sh.run(&cmd, &[])
        }
    }
}

/// Where one root tree is made, from what, and into which tar.
pub struct TreeJob {
    pub distro_file: PathBuf,
    pub arch: String,
    pub work: PathBuf,
    pub tree: PathBuf,
    pub tarball: PathBuf,
    /// The source the format made of a kept folder: installed from in place of the profile's repositories.
    pub source: Option<PathBuf>,
}

/// One whole build: the tree and its tar (in the build's user namespace), then the image of the tar. Returns the image's path.
fn build_image(
    sh: &Shell,
    format: &dyn PackageFormat,
    profile: &Profile,
    req: &Request,
    source: Option<&Path>,
    n: u32,
) -> Result<PathBuf, String> {
    let work = req.out.join("work");
    let tree = work.join(format!("tree-{n}"));
    let img = work.join(format!("build-{n}.ext4"));
    let job = TreeJob {
        distro_file: req.distro_file.clone(),
        arch: req.arch.clone(),
        work,
        tarball: PathBuf::from(format!("{}.tar", tree.display())),
        tree,
        source: source.map(Path::to_path_buf),
    };
    say(&format!(
        "build {n}: install the packages into {}",
        job.tree.display()
    ));
    tree_in_namespace(sh, format, profile, &job)?;
    say(&format!("build {n}: make the ext4 image"));
    make_image(sh, profile, &job.tarball, &img, req.size_mib)?;
    Ok(img)
}

/// The tree and its tar are made as the root of a user namespace of the build: osfact itself, run there (`osfact tree
/// now`), so the package tool, its scripts and the tar all see the owners the scripts set. A dry run says the steps
/// the namespace would run, and runs none.
fn tree_in_namespace(
    sh: &Shell,
    format: &dyn PackageFormat,
    profile: &Profile,
    job: &TreeJob,
) -> Result<(), String> {
    if sh.dry {
        say("in a user namespace of the build (unshare --map-auto --map-root-user --mount), as its root:");
        return make_tree(sh, format, profile, job);
    }
    let me = std::env::current_exe().map_err(|e| format!("osfact's own path: {e}"))?;
    let mut inner = [
        path(&me),
        "tree",
        "now",
        "--distro",
        path(&job.distro_file),
        "--arch",
        &job.arch,
        "--work",
        path(&job.work),
        "--tree",
        path(&job.tree),
        "--tarball",
        path(&job.tarball),
    ]
    .map(String::from)
    .to_vec();
    if let Some(source) = &job.source {
        inner.extend(["--source".to_string(), path(source).to_string()]);
    }
    let command = namespace::enter(&inner);
    if sh.dry {
        say(&format!(
            "in a user namespace of the build, as its root: {}",
            command.join(" ")
        ));
        return make_tree(sh, format, profile, job);
    }
    sh.run_through(&command)
}

/// `osfact tree now`: inside the namespace, the root tree of the profile with its scripts run, tidied and tarred.
pub fn tree(job: &TreeJob) -> Result<(), String> {
    namespace::require_own()?;
    // the scripts create files: their modes never depend on the caller's umask
    rustix::process::umask(rustix::fs::Mode::from_raw_mode(0o022));
    let text = fs::read_to_string(&job.distro_file)
        .map_err(|e| format!("{}: {e}", job.distro_file.display()))?;
    let profile = distro::read(&text)?;
    let format = pkgformat::for_format(&profile.distro.format)?;
    // what the build's first stage refuses, refused here too: the tree is never made with a made-up machine kind
    format.fetches(&profile, std::env::consts::ARCH, &job.arch)?;
    make_tree(&Shell { dry: false }, &*format, &profile, job)
}

/// The steps in the namespace, in order: the empty tree, the emulator for another machine kind, the packages with
/// their scripts, what the scripts leave tidied, what the profile declares, the tar.
fn make_tree(
    sh: &Shell,
    format: &dyn PackageFormat,
    profile: &Profile,
    job: &TreeJob,
) -> Result<(), String> {
    let tools = trust_our_repositories(sh, profile, format.tools(&job.work), &job.work)?;
    sh.run(&["rm", "-rf", path(&job.tree)], &[])?;
    sh.run(&["mkdir", "-p", path(&job.tree)], &[])?;
    // the root directory's mode goes into the image: fixed, never the caller's umask
    sh.run(&["chmod", "0755", path(&job.tree)], &[])?;
    register_emulator(sh, profile, &job.work, &job.arch)?;
    let switch_on =
        initsys::for_init(&profile.distro.init)?.switch_on_at_build(&job.tree, &profile.file);
    if let Some(tool) = switch_on.first().and_then(|command| command.first()) {
        // the init's own tool is the host's: asked for before the install, not after it
        sh.run(&[tool, "--version"], &[])?;
    }
    let from = match &job.source {
        Some(source) => Source::Kept(source),
        None => Source::Archive,
    };
    for step in format.root_tree(profile, &tools, &job.tree, &job.arch, from)? {
        install_step(sh, format, step)?;
    }
    tidy_after_scripts(sh, format, profile, &job.tree)?;
    link_what_the_profile_declares(sh, profile, &job.tree, &switch_on)?;
    say_the_versions_held(sh, format, profile, job)?;
    let floor = ClockFloor::of(profile)?;
    tar_tree(sh, &job.tree, &job.tarball, &floor)
}

/// One step a format asked for.
fn install_step(sh: &Shell, format: &dyn PackageFormat, step: InstallStep) -> Result<(), String> {
    // a fixed environment for the scripts: the same bytes whoever builds
    let env = [
        ("SOURCE_DATE_EPOCH", FILE_EPOCH),
        ("TZ", "UTC"),
        ("LC_ALL", "C"),
    ];
    match step {
        InstallStep::Run(command) => sh.run_all(&command, &env),
        InstallStep::Write { path: file, text } => sh.step(
            &format!(
                "write {}: {}",
                file.display(),
                text.split_whitespace().collect::<Vec<_>>().join(" ")
            ),
            || fs::write(&file, &text).map_err(|e| format!("{}: {e}", file.display())),
        ),
        InstallStep::Join { parts, into } => sh.step(
            &format!(
                "join {} into {}",
                parts
                    .iter()
                    .map(|p| path(p))
                    .collect::<Vec<_>>()
                    .join(" and "),
                into.display()
            ),
            || join(&parts, &into),
        ),
        InstallStep::Only {
            command,
            field,
            allowed,
        } => {
            let said = sh.output(&command, &env)?;
            sh.check(
                &format!("every {field} line it prints says {}", allowed.join(" or ")),
                || only(&said, field, &allowed).map_err(|e| format!("{}: {e}", command.join(" "))),
            )
        }
        InstallStep::Get(file) => get(sh, &file),
        InstallStep::Needed {
            mut command,
            names,
            indexes,
            places,
            held,
            once,
            pins,
            files,
        } => {
            if sh.dry {
                command.extend(names);
                sh.listing(&command, &env)?;
                say("get each file it lists, each held to the sha256 it says");
                return Ok(());
            }
            let mut texts = Vec::new();
            for index in &indexes {
                texts.push((index, sh.output(&index.print, &env)?));
            }
            let (ungiven, missing) = lacking(format, &texts, &names)?;
            command.extend(names.into_iter().filter(|name| !ungiven.contains(name)));
            let said = with_the_rest(missing, sh.listing(&command, &env))?;
            for file in needed(format, &said, &places, &held, &once, &pins, &files)? {
                get(sh, &file)?;
            }
            Ok(())
        }
        InstallStep::GivenSource(source) => given_source(sh, format, &source),
        InstallStep::NotCarried { mut command, name } => {
            command.push(name.to_string());
            let listed = sh.found(&command)?;
            not_carried(&name, &listed)
        }
        InstallStep::HoldGiven {
            add,
            index,
            database,
            names,
            not_named,
        } => {
            let held = hold_given(sh, format, add, &index, &database, &names, &not_named)?;
            if held.is_empty() {
                return Ok(());
            }
            sh.run_all(&held, &env)
        }
    }
}

/// LISTED is what the other sources hold under NAME: any line is a package that could stand in the lab's place.
fn not_carried(name: &PackageName, listed: &str) -> Result<(), String> {
    if listed.trim().is_empty() {
        return Ok(());
    }
    Err(format!(
        "package {name}: [package_files] gives it as a file, and a source of the root carries it too ({}): one name is one source's",
        listed.split_whitespace().collect::<Vec<_>>().join(", ")
    ))
}

/// After the install (`InstallStep::HoldGiven`): none of NOT_NAMED is installed, and each of NAMES is the lab's
/// package. Returns the command that holds them at their versions; none where there is none to hold.
fn hold_given(
    sh: &Shell,
    format: &dyn PackageFormat,
    mut add: Vec<String>,
    index: &[String],
    database: &Path,
    names: &[PackageName],
    not_named: &[PackageName],
) -> Result<Vec<String>, String> {
    if sh.dry {
        for name in not_named {
            say(&format!(
                "check: package {name} is not installed: given a file that no part names"
            ));
        }
        for name in names {
            say(&format!(
                "hold package {name} at the version of the lab's file"
            ));
        }
        return Ok(Vec::new());
    }
    let installed =
        fs::read_to_string(database).map_err(|e| format!("{}: {e}", database.display()))?;
    let versions = format.installed_versions(&installed)?;
    for name in not_named {
        if let Some(version) = versions.get(name.as_str()) {
            return Err(format!(
                "package {name}: [package_files] gives a file for it and no part names it, and the install took {name} {version} from a repository: name it in a part"
            ));
        }
    }
    if names.is_empty() {
        return Ok(Vec::new());
    }
    let index = sh.output(index, &[])?;
    add.extend(format.held_names(&index, &installed, names)?);
    Ok(add)
}

/// The lab's files made a source (`InstallStep::GivenSource`): each held to its sum, asked what it is, served under the
/// name its format gives it with their index, and put where the files of the root's sources are.
fn given_source(
    sh: &Shell,
    format: &dyn PackageFormat,
    source: &GivenSource,
) -> Result<(), String> {
    if sh.dry {
        for given in &source.files {
            say(&format!(
                "make a source of the lab's files in {}: package {}, its file held to sha256 {}",
                source.dir.display(),
                given.name,
                given.sha256.as_str()
            ));
        }
        return Ok(());
    }
    let refused = |at: &Path, e: std::io::Error| format!("{}: {e}", at.display());
    fs::create_dir_all(&source.dir).map_err(|e| refused(&source.dir, e))?;
    fs::create_dir_all(&source.held).map_err(|e| refused(&source.held, e))?;
    let (mut files, mut index) = (Vec::new(), Vec::new());
    for given in &source.files {
        let from = given_file(given, source.kept.as_deref())?;
        // a name the format's tool reads the file by before its own name is known
        let staged = source.dir.join(format!("{}.given", given.name));
        copy(&from, &staged)?;
        held_to(&staged, given.sha256.as_str())?;
        let mut print = source.print.clone();
        print.push(format!("{}/{}.given", source.inside, given.name));
        let control = sh.output(&print, &[("LC_ALL", "C")])?;
        let size = fs::metadata(&staged)
            .map_err(|e| refused(&staged, e))?
            .len();
        let (name, stanza) = format.file_stanza(
            given.name.as_str(),
            &control,
            &source.arch,
            size,
            given.sha256.as_str(),
        )?;
        let served = source.dir.join(&name);
        fs::rename(&staged, &served).map_err(|e| refused(&served, e))?;
        let held = source.held.join(&name);
        // a kept source's file is where the files are held, under this name: a copy onto itself would empty it
        if held != from {
            copy(&served, &held)?;
        }
        files.push(served);
        index.push(stanza);
    }
    make_source(
        sh,
        format,
        &source.scratch,
        format.given_index(source, &files, &index),
    )
}

/// The file of a package of the lab: the kept folder's of its sum where the root is built from one, which is then the
/// only place a file is taken from; else the lab's.
fn given_file(given: &GivenPackage, kept: Option<&Path>) -> Result<PathBuf, String> {
    let (name, sum) = (&given.name, given.sha256.as_str());
    let Some(folder) = kept else {
        return given.file.clone().ok_or_else(|| {
            format!("package {name}: the composed distribution says no file for it")
        });
    };
    // a deb's file is NAME_VERSION_ARCH.deb, an apk's NAME-VERSION.apk; its sum says which it is
    let of_it = [format!("{name}_"), format!("{name}-")];
    for file in kept::files(folder)?
        .iter()
        .filter(|f| of_it.iter().any(|start| f.starts_with(start)))
    {
        let file = folder.join(file);
        if sha256(&file)? == sum {
            return Ok(file);
        }
    }
    Err(format!(
        "package {name}: the kept folder holds no file of it with sha256 {sum}, which [package_files] says"
    ))
}

/// Each package of the lab's files is listed from its file, by the file's sum, and none that no part names is listed:
/// a repository that offers such a package as well would else put its own in the file's place without a word.
fn held_to_their_files(listed: &[Listed], files: &OfFiles) -> Result<(), String> {
    let of = |name: &str| listed.iter().find(|f| f.package.name == name);
    for given in &files.given {
        let name = &given.name;
        match of(name.as_str()) {
            Some(file) if file.sha256 == given.sha256.as_str() => {}
            Some(file) => {
                return Err(format!(
                    "package {name}: [package_files] gives it as a file, and the install would take {name} {} from a repository instead",
                    file.package.version
                ))
            }
            None => {
                return Err(format!(
                    "package {name}: given as a file, and the install lists no file of it"
                ))
            }
        }
    }
    for name in &files.not_named {
        if let Some(file) = of(name.as_str()) {
            return Err(format!(
                "package {name}: [package_files] gives a file for it and no part names it, and the install would take {name} {} from a repository: name it in a part",
                file.package.version
            ));
        }
    }
    Ok(())
}

/// What of NAMES no source gives, and the words for it and for each name a source's `only` lists that its suite does
/// not hold, from the TEXT of each source's indexes: a whole source gives all it holds, one with `only` those names.
fn lacking(
    format: &dyn PackageFormat,
    sources: &[(&Indexed, String)],
    names: &[String],
) -> Result<(Vec<String>, Option<String>), String> {
    let mut given = BTreeSet::new();
    let mut absent = Vec::new();
    for (source, text) in sources {
        let held = format.index_names(text)?;
        let Some(only) = &source.only else {
            given.extend(held);
            continue;
        };
        let (there, not): (Vec<&String>, Vec<&String>) =
            only.iter().partition(|name| held.contains(*name));
        given.extend(there.into_iter().cloned());
        absent.extend(not.into_iter().map(|name| {
            format!(
                "suite {} holds no {name}, which its only names",
                source.suite
            )
        }));
    }
    let ungiven: Vec<String> = names
        .iter()
        .filter(|name| !given.contains(*name))
        .cloned()
        .collect();
    if !ungiven.is_empty() {
        absent.insert(0, format!("no source gives {}", ungiven.join(", ")));
    }
    let said = (!absent.is_empty()).then(|| absent.join("; "));
    Ok((ungiven, said))
}

/// The listing of what there is, and what is MISSING beside it: both are said at once.
fn with_the_rest(
    missing: Option<String>,
    listed: Result<String, String>,
) -> Result<String, String> {
    match (missing, listed) {
        (None, listed) => listed,
        (Some(missing), Ok(_)) => Err(missing),
        (Some(missing), Err(e)) => Err(format!("{missing}; and of the rest: {e}")),
    }
}

/// The files the listing SAID names, each to be got; when there are pins, the versions listed are exactly those, and
/// what FILES says of the lab's packages holds, before anything is installed.
fn needed(
    format: &dyn PackageFormat,
    said: &str,
    places: &[Place],
    held: &Path,
    once: &Path,
    pins: &[pinned::PackageVersion],
    files: &OfFiles,
) -> Result<Vec<Get>, String> {
    let prefixes: Vec<String> = places.iter().map(|p| p.prefix.clone()).collect();
    let listed = format.listed(said, &prefixes)?;
    if !pins.is_empty() {
        let versions = listed
            .iter()
            .map(|f| (f.package.name.clone(), f.package.version.clone()))
            .collect();
        pinned::held(pins, &versions)
            .map_err(|e| format!("the archive's packages at this date are not the pins: {e}"))?;
    }
    held_to_their_files(&listed, files)?;
    say(&format!("the root needs {} package files", listed.len()));
    listed
        .into_iter()
        .map(|file| {
            let name = file.path.rsplit('/').next().unwrap_or(&file.path);
            let place = &places[file.place];
            Ok(Get {
                url: place.url.as_ref().map(|url| format!("{url}/{}", file.path)),
                sha256: Some(file.sha256.clone()),
                held: held.join(name),
                once: Some(once.join(name)),
                to: place.dir.join(&file.path),
            })
        })
        .collect()
}

fn join(parts: &[PathBuf], into: &Path) -> Result<(), String> {
    let mut bytes = Vec::new();
    for part in parts {
        bytes.extend(fs::read(part).map_err(|e| format!("{}: {e}", part.display()))?);
    }
    fs::write(into, bytes).map_err(|e| format!("{}: {e}", into.display()))
}

/// Refuses TEXT when a line of it that starts with FIELD says none of ALLOWED, naming the stanza it is in.
fn only(text: &str, field: &str, allowed: &[String]) -> Result<(), String> {
    for stanza in pkgformat::stanzas(text) {
        let other = stanza
            .lines()
            .filter_map(|line| line.strip_prefix(field))
            .find(|value| !allowed.iter().any(|a| a == value));
        if let Some(value) = other {
            return Err(format!(
                "a stanza says {field}{value}, not {}:\n{stanza}",
                allowed.join(" or ")
            ));
        }
    }
    Ok(())
}

/// The package files of the root `make` built into OUT/kept with their SHA256SUMS: exactly those of the packages the
/// root holds (OUT/packages), with what the format installs them by, and the pinned build tools in a folder of their
/// own, with the list that names them where the format has one. From a kept folder they are its files; else the files
/// the builds installed from, where the format's install held each to its signed index; else they are fetched from the
/// repositories once the root is made, each held to a key the build trusts and to the checksum the root records. An
/// OUT/kept that is there stays as it is. A format that keeps none yet says why.
pub fn keep(req: &Request) -> Result<(), String> {
    let profile = read_profile(&req.distro_file)?;
    let format = pkgformat::for_format(&profile.distro.format)?;
    let sh = Shell { dry: req.dry_run };
    let keeps = match format.kept() {
        Ok(keeps) => keeps,
        Err(why) => {
            say(&format!("package files not kept: {why}"));
            return Ok(());
        }
    };
    let (profile, _) = with_the_kept_tools(&*format, profile, req)?;
    let work = req.out.join("work");
    let mut build_tools: BTreeMap<String, PathBuf> = format
        .fetches(&profile, std::env::consts::ARCH, &req.arch)?
        .into_iter()
        .map(|f| (f.file.clone(), work.join("dl").join(f.file)))
        .collect();
    let folder = req.out.join(kept::DIR);
    let after = keeps.after_build(&work);
    let held_to = match after {
        AfterBuild::Held(_) => "the sha256 its signed index says",
        AfterBuild::Fetch(_) => "a trusted key and to the checksum the root records",
    };
    let from = match (&req.kept, &after) {
        (Some(given), _) => format!("those of {}", given.display()),
        (None, AfterBuild::Held(_)) => "those the builds installed from".to_string(),
        (None, AfterBuild::Fetch(_)) => {
            "fetched from the repositories at the root's versions".to_string()
        }
    };
    sh.step(
        &format!(
            "keep the package files of the root in {}, {from}, each held to {held_to}, with their {}, and the build tools in its {}",
            folder.display(),
            kept::SUMS,
            kept::TOOLS
        ),
        || {
            if let Some(list) = keeps.tool_list(&profile) {
                let file = work.join("dl").join(kept::TOOL_LIST);
                fs::write(&file, list?).map_err(|e| format!("{}: {e}", file.display()))?;
                build_tools.insert(kept::TOOL_LIST.to_string(), file);
            }
            let packages = req.out.join(PACKAGES_FILE);
            let said = fs::read_to_string(&packages)
                .map_err(|e| format!("{}: {e}", packages.display()))?;
            let versions = pinned::read(&said)?;
            let tools = trust_our_repositories(&sh, &profile, format.tools(&work), &work)?;
            let taken = keeps.files_dir(&work.join("source"), &req.arch);
            let present = match (&req.kept, &after) {
                (Some(_), _) => kept::files(&taken)?,
                (None, AfterBuild::Held(held)) => kept::files(held)?,
                (None, AfterBuild::Fetch(_)) => BTreeSet::new(),
            };
            let wanted = keeps.files(&profile, &req.arch, &versions, &present);
            // the lab's files, where no repository vouches for them: kept from the lab's own source, held to their sums
            let apart = keeps.lab_files_held(&work);
            let lab = match &apart {
                Some(_) => lab_names(keeps, &profile, &req.arch, &versions, &present),
                None => BTreeSet::new(),
            };
            let of_repositories: Vec<pinned::PackageVersion> = versions
                .iter()
                .filter(|p| apart.is_none() || !of_the_lab(&profile, &p.name))
                .cloned()
                .collect();
            let found = match (&req.kept, &after) {
                (Some(_), _) => named(&taken, &wanted),
                // all of them: one the root does not hold is said, not left out
                (None, AfterBuild::Held(held)) => named(held, &present),
                (None, AfterBuild::Fetch(fetch)) => {
                    let (root, into) = (work.join("fetch-root"), work.join("fetched"));
                    sh.run(&["rm", "-rf", path(&into)], &[])?;
                    sh.run(&["mkdir", "-p", path(&root), path(&into)], &[])?;
                    let command =
                        fetch.fetch(&profile, &tools, &of_repositories, &req.arch, &root, &into);
                    let repository = wanted.difference(&lab).cloned().collect();
                    let mut found = fetched(&sh, &command, &into, &repository)?;
                    if let Some(held) = &apart {
                        found.extend(named(held, &lab));
                    }
                    found
                }
            };
            if let AfterBuild::Fetch(fetch) = &after {
                if apart.is_some() {
                    held_each_to_its_sum(keeps, &profile, &req.arch, &versions, &found)?;
                }
                let files: Vec<PathBuf> = found
                    .iter()
                    .filter(|(name, _)| !lab.contains(*name))
                    .map(|(_, file)| file.clone())
                    .collect();
                let (steps, print) = fetch.index(&files, &tools, &work.join("held.tar.gz"));
                for step in steps {
                    install_step(&sh, &*format, step)?;
                }
                let database = format!("./{}", format.database());
                let root = sh.output(
                    &["tar", "-xOf", path(&root_tar(&req.out)), &database].map(String::from),
                    &[],
                )?;
                let mut root = fetch.checksums(&root)?;
                root.retain(|name, _| apart.is_none() || !of_the_lab(&profile, name));
                vouched(&root, &fetch.checksums(&sh.output(&print, &[])?)?)?;
            }
            let may_not = package_file::sums_not_passed_on(&profile.package_file);
            if !kept::write(&folder, &wanted, &found, &build_tools, &may_not)? {
                say(&format!(
                    "{} holds these package files already: left as it is",
                    folder.display()
                ));
            }
            Ok(())
        },
    )
}

/// Refuses the file of FOUND that holds a package of the lab where it is not there, or its sha256 is not the one
/// `[package_files]` gives that package (PROFILE's package files; PACKAGES are the root's versions).
fn held_each_to_its_sum(
    keeps: &dyn KeptPackages,
    profile: &Profile,
    arch: &str,
    packages: &[pinned::PackageVersion],
    found: &BTreeMap<String, PathBuf>,
) -> Result<(), String> {
    for given in &profile.package_file {
        let of_it: Vec<pinned::PackageVersion> = packages
            .iter()
            .filter(|p| p.name == given.name.as_str())
            .cloned()
            .collect();
        for name in keeps.files(profile, arch, &of_it, &BTreeSet::new()) {
            let file = found
                .get(&name)
                .ok_or_else(|| format!("package {}: {name} is not there to keep", given.name))?;
            held_to(file, given.sha256.as_str())
                .map_err(|e| format!("package {}: {e}", given.name))?;
        }
    }
    Ok(())
}

/// The files of FOLDER under NAMES.
fn named(folder: &Path, names: &BTreeSet<String>) -> BTreeMap<String, PathBuf> {
    names
        .iter()
        .map(|name| (name.clone(), folder.join(name)))
        .collect()
}

/// The files a fetch left in INTO, by name. The command may end well having fetched nothing: each file of WANTED must
/// be there, and what the command printed says why one is not.
fn fetched(
    sh: &Shell,
    command: &[String],
    into: &Path,
    wanted: &BTreeSet<String>,
) -> Result<BTreeMap<String, PathBuf>, String> {
    let said = sh.said(command)?;
    let found: BTreeMap<String, PathBuf> = kept::files(into)?
        .into_iter()
        .map(|name| {
            let file = into.join(&name);
            (name, file)
        })
        .collect();
    let missing: Vec<&str> = wanted
        .iter()
        .filter(|name| !found.contains_key(*name))
        .map(String::as_str)
        .collect();
    if missing.is_empty() {
        return Ok(found);
    }
    Err(format!(
        "the repositories did not give the files of what the root installed (have they moved on since the build?), so nothing is kept; the fetch said: {}; not fetched: {}",
        said.trim(),
        missing.join(", ")
    ))
}

/// Each package of ROOT, as the root's database records it, against the checksum of its file in FILES.
fn vouched(
    root: &BTreeMap<String, String>,
    files: &BTreeMap<String, String>,
) -> Result<(), String> {
    let other: Vec<&str> = root
        .iter()
        .filter(|(name, sum)| files.get(*name) != Some(sum))
        .map(|(name, _)| name.as_str())
        .collect();
    if other.is_empty() {
        return Ok(());
    }
    Err(format!(
        "the root records another checksum than the file's, or no file, so nothing is kept: {}",
        other.join(", ")
    ))
}

/// The root says the version of every package it holds (`pinned::PACKAGES_PATH`), read from the format's database now
/// that the install ran; a root built from pins must hold exactly them. A copy is left beside the tar, for the build to
/// keep outside the image.
fn say_the_versions_held(
    sh: &Shell,
    format: &dyn PackageFormat,
    profile: &Profile,
    job: &TreeJob,
) -> Result<(), String> {
    // a dry run installs nothing, so it has no database to read
    let versions = if sh.dry {
        Default::default()
    } else {
        versions_held(format, &job.tree)?
    };
    if !profile.pinned.is_empty() {
        sh.check(
            &format!(
                "the root holds exactly its {} pinned versions",
                profile.pinned.len()
            ),
            || pinned::held(&profile.pinned, &versions),
        )?;
    }
    sh.step(
        &format!(
            "write the version of every installed package to {}",
            pinned::PACKAGES_PATH
        ),
        || {
            let date = profile.snapshot.as_ref().map(|s| s.date.as_str());
            let files: Vec<pinned::FromFile> = profile
                .package_file
                .iter()
                .map(GivenPackage::from_file)
                .collect();
            let said = pinned::root_text(date, &files, &versions);
            let in_root = job.tree.join(pinned::PACKAGES_PATH);
            let beside = packages_beside(&job.tarball);
            if let Some(dir) = in_root.parent() {
                fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
            }
            // never over a file a part or the distribution placed there: the root build writes it
            fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&in_root)
                .and_then(|mut f| std::io::Write::write_all(&mut f, said.as_bytes()))
                .map_err(|e| format!("{}: {e}", in_root.display()))?;
            fs::write(&beside, said).map_err(|e| format!("{}: {e}", beside.display()))
        },
    )
}

/// What the format's database in TREE says is installed, each package with its version.
fn versions_held(
    format: &dyn PackageFormat,
    tree: &Path,
) -> Result<std::collections::BTreeMap<String, String>, String> {
    let database = tree.join(format.database());
    let text = fs::read_to_string(&database).map_err(|e| format!("{}: {e}", database.display()))?;
    format
        .installed_versions(&text)
        .map_err(|e| format!("{}: {e}", database.display()))
}

/// The copy of a tree's packages file kept beside its tar (`tree-1.tar` gives `tree-1.packages`).
fn packages_beside(tarball: &Path) -> PathBuf {
    tarball.with_extension("packages")
}

/// the format trusts one keys dir: with repositories of ours, a copy of the format's keys with each repository's key written
/// into it (WORK/keys). With none, the format's own keys stay as they are.
fn trust_our_repositories(
    sh: &Shell,
    profile: &Profile,
    tools: Tools,
    work: &Path,
) -> Result<Tools, String> {
    if profile.repository.is_empty() {
        return Ok(tools);
    }
    let keys = work.join("keys");
    sh.run(&["rm", "-rf", path(&keys)], &[])?;
    sh.run(&["cp", "-r", path(&tools.keys), path(&keys)], &[])?;
    for repo in &profile.repository {
        sh.step(
            &format!("write the key {} into the keys dir", repo.key_name),
            || add_key(&keys, repo),
        )?;
    }
    Ok(Tools { keys, ..tools })
}

/// One repository's key into the keys dir: never over a key already there (the distribution's, or another repository's).
pub fn add_key(keys: &Path, repo: &distro::Repository) -> Result<(), String> {
    use std::io::Write;
    let target = keys.join(&repo.key_name);
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&target)
        .map_err(|e| match e.kind() {
            std::io::ErrorKind::AlreadyExists => format!(
                "repository {}: a key named {} is already among the keys the format trusts, and a key never replaces one",
                repo.url, repo.key_name
            ),
            _ => format!("repository {}: {}: {e}", repo.url, target.display()),
        })?;
    file.write_all(repo.key.as_bytes())
        .map_err(|e| format!("{}: {e}", target.display()))
}

/// A root for another machine kind than the host's: the namespace's own binfmt_misc gets the profile's emulator
/// (flag F). Same machine kind: nothing to register.
fn register_emulator(sh: &Shell, profile: &Profile, work: &Path, arch: &str) -> Result<(), String> {
    if arch == std::env::consts::ARCH {
        return Ok(());
    }
    let emulator = profile.emulator_for(arch).ok_or_else(|| {
        format!("the profile has no [[emulator]] for {arch}: its scripts cannot run on this machine kind")
    })?;
    let program = work.join(pkgformat::EMULATOR_DIR).join(&emulator.program);
    sh.step(
        &format!(
            "mount the namespace's own binfmt_misc and register {} for {arch} (flag F)",
            program.display()
        ),
        || namespace::register_emulator(arch, &program),
    )
}

/// The scripts ran: what they leave that names the build or one machine goes, the shadow file's last-change day is fixed.
fn tidy_after_scripts(
    sh: &Shell,
    format: &dyn PackageFormat,
    profile: &Profile,
    tree: &Path,
) -> Result<(), String> {
    sh.step(
        "remove the build's records and the tools' backup files",
        || after_scripts::remove_leftovers(tree, format.build_records()),
    )?;
    sh.step(
        &format!(
            "{} the files that name one machine: {}",
            match profile.distro.per_machine_form {
                PerMachineForm::Empty => "empty",
                PerMachineForm::Absent => "remove",
            },
            profile.distro.per_machine.join(", ")
        ),
        || {
            for done in after_scripts::settle_per_machine(
                tree,
                &profile.distro.per_machine,
                profile.distro.per_machine_form,
            )? {
                say(&format!("settled {done}"));
            }
            Ok(())
        },
    )?;
    if !profile.distro.made_at_first_boot.is_empty() {
        sh.step(
            &format!(
                "remove the files each machine makes at its first boot: {}",
                profile.distro.made_at_first_boot.join(", ")
            ),
            || {
                for done in after_scripts::settle_per_machine(
                    tree,
                    &profile.distro.made_at_first_boot,
                    PerMachineForm::Absent,
                )? {
                    say(&format!("removed {done}"));
                }
                Ok(())
            },
        )?;
    }
    let day = after_scripts::day_of(FILE_EPOCH.parse().map_err(|e| format!("{e}"))?);
    sh.step(
        &format!("set the shadow file's last-change day to {day}"),
        || after_scripts::fix_last_change(tree, day).map(|_| ()),
    )
}

/// What the profile declares and no script makes: the links it names, the services it switches on, the files it
/// writes, what its init still needs run to start the services those files wire, and the services it keeps off; then
/// the paths it requires.
fn link_what_the_profile_declares(
    sh: &Shell,
    profile: &Profile,
    tree: &Path,
    switch_on: &[Vec<String>],
) -> Result<(), String> {
    for spec in &profile.link_list {
        if sh.dry {
            say(&format!(
                "link every path of {} to {}",
                spec.list, spec.target
            ));
        } else {
            let made = root_links::apply(tree, spec)?;
            say(&format!(
                "linked {made} paths of {} to {}",
                spec.list, spec.target
            ));
        }
    }
    for spec in &profile.enable {
        if sh.dry {
            say(&format!("enable {} -> {}", spec.path, spec.target));
        } else {
            let made = root_links::enable(tree, spec)?;
            say(&format!(
                "{} {}",
                if made { "enabled" } else { "kept" },
                spec.path
            ));
        }
    }
    for spec in &profile.file {
        if sh.dry {
            say(&format!("write {}", spec.path));
        } else {
            let made = root_links::place(tree, spec)?;
            say(&format!(
                "{} {}",
                if made { "wrote" } else { "kept" },
                spec.path
            ));
        }
    }
    let mut printed = Vec::new();
    for command in switch_on {
        printed.push((command, sh.output(command, &[])?));
    }
    if !switch_on.is_empty() {
        sh.check("every unit the image wires is said to be enabled", || {
            let init = initsys::for_init(&profile.distro.init)?;
            let off: Vec<String> = printed
                .iter()
                .filter_map(|(command, said)| init.judge_switch_on(command, said).err())
                .collect();
            off.is_empty().then_some(()).ok_or(off.join("\n"))
        })?;
    }
    for service in &profile.service_off {
        sh.step(&format!("keep service {service} off"), || {
            let init = initsys::for_init(&profile.distro.init)?;
            let done = init.keep_off(&RootTree::open(tree)?, service)?;
            say(&format!("off: {done}"));
            Ok(())
        })?;
    }
    sh.check(
        &format!("the root has {}", profile.distro.required_paths.join(", ")),
        || root_links::require(tree, &profile.distro.required_paths),
    )
}

/// The floor's file: a package's own is kept as it is, what it holds is nothing the init reads; else an empty one.
fn have_the_floor_file(tree: &Path, file: &str) -> Result<(), String> {
    // no link above it leads out of the root: `touch` would date a file of the machine
    let at = root_links::inside(tree, file)?;
    if fs::symlink_metadata(at).is_ok_and(|m| m.is_file()) {
        return Ok(());
    }
    let empty = root_links::File {
        path: file.to_string(),
        content: String::new(),
        mode: 0o644,
    };
    root_links::place(tree, &empty).map(drop)
}

/// Every file's time fixed - the clock's floor alone at the root's own date (`clock_floor`) - then the tar (owner, mode,
/// mtime, no ctime): the same bytes every time. Run in the namespace, so the owners in the tar are the ones the scripts
/// set. The tar is told no time of its own: each entry has the one the tree has.
fn tar_tree(sh: &Shell, tree: &Path, tarball: &Path, floor: &ClockFloor) -> Result<(), String> {
    // made before the times are fixed: a new file changes its folder's time
    if let ClockFloor::Dated { file, .. } = floor {
        sh.step(&format!("have the clock's floor file {file}"), || {
            have_the_floor_file(tree, file)
        })?;
    }
    let epoch = format!("@{FILE_EPOCH}");
    sh.run(
        &[
            "find",
            path(tree),
            "-exec",
            "touch",
            "-h",
            "-d",
            &epoch,
            "{}",
            "+",
        ],
        &[],
    )?;
    if let ClockFloor::Dated { file, date } = floor {
        let date = clock_floor::extended(date);
        sh.run(&["touch", "-d", &date, path(&tree.join(file))], &[])?;
    }
    sh.run(
        &[
            "tar",
            "-C",
            path(tree),
            "--sort=name",
            "--numeric-owner",
            "--format=gnu",
            "-cf",
            path(tarball),
            ".",
        ],
        &[],
    )
}

/// ext4 from the tar, every time fixed: the same bytes twice (mke2fs -d reads the tar, so no root is needed).
fn make_image(
    sh: &Shell,
    profile: &Profile,
    tarball: &Path,
    img: &Path,
    size_mib: u64,
) -> Result<(), String> {
    sh.run(&["rm", "-f", path(img)], &[])?;
    sh.run(&["truncate", "-s", &format!("{size_mib}M"), path(img)], &[])?;
    let seed = format!("hash_seed={FS_UUID}");
    sh.run(
        &[
            "mke2fs",
            "-q",
            "-F",
            "-t",
            "ext4",
            "-O",
            "^has_journal",
            "-L",
            &profile.distro.name,
            "-U",
            FS_UUID,
            "-E",
            &seed,
            "-d",
            path(tarball),
            path(img),
        ],
        &[("E2FSPROGS_FAKE_TIME", FILE_EPOCH)],
    )
}

/// The two builds must be the same bytes; the first becomes OUT/rootfs.img and its sha256 is printed.
fn publish(sh: &Shell, req: &Request, first: &Path, second: &Path) -> Result<(), String> {
    let image = req.out.join("rootfs.img");
    sh.check("the two builds are the same bytes", || {
        let (a, b) = (sha256(first)?, sha256(second)?);
        (a == b)
            .then_some(())
            .ok_or(format!(
                "the two builds differ: {a} and {b}; the trees are kept (files of the namespace's other ids): {} removes them",
                namespace::enter(&["rm".to_string(), "-rf".to_string(), req.out.join("work/tree-1").to_string_lossy().into_owned(), req.out.join("work/tree-2").to_string_lossy().into_owned()]).join(" ")
            ))
    })?;
    sh.run(&["cp", path(first), path(&image)], &[])?;
    // what the root holds, kept beside the image: the pins of a later pack of the same root (pack now --pins)
    let packages = req.out.join(PACKAGES_FILE);
    sh.run(
        &[
            "cp",
            path(&packages_beside(&root_tar(&req.out))),
            path(&packages),
        ],
        &[],
    )?;
    // the trees hold files of the namespace's other ids: only its root can remove them
    let trees =
        ["work/tree-1", "work/tree-2"].map(|t| req.out.join(t).to_string_lossy().into_owned());
    let mut rm = vec!["rm".to_string(), "-rf".to_string()];
    rm.extend(trees);
    sh.run_all(&namespace::enter(&rm), &[])?;
    if !sh.dry {
        say("built twice: equal");
        say(&format!("rootfs.img sha256 {}", sha256(&image)?));
        say(&format!(
            "packages: {} (every installed package and its version)",
            packages.display()
        ));
    }
    Ok(())
}

/// What a command printed, as words osfact records and compares: a byte that is no text is refused.
fn printed(argv: &[String], stdout: Vec<u8>) -> Result<String, String> {
    String::from_utf8(stdout)
        .map_err(|_| format!("{}: its output is not text (UTF-8)", argv.join(" ")))
}

/// Runs a command, or in a dry run prints it: the one place osfact starts a program.
struct Shell {
    dry: bool,
}

impl Shell {
    fn run(&self, argv: &[&str], env: &[(&str, &str)]) -> Result<(), String> {
        let owned: Vec<String> = argv.iter().map(|s| s.to_string()).collect();
        self.run_all(&owned, env)
    }

    /// Runs a command whose own output is the run's output (it says its steps as they happen).
    fn run_through(&self, argv: &[String]) -> Result<(), String> {
        let (program, args) = argv.split_first().ok_or("an empty command")?;
        let status = Command::new(program)
            .args(args)
            .status()
            .map_err(|e| format!("{program}: {e}"))?;
        status
            .success()
            .then_some(())
            .ok_or(format!("{} failed ({status})", argv.join(" ")))
    }

    fn run_all(&self, argv: &[String], env: &[(&str, &str)]) -> Result<(), String> {
        self.output(argv, env).map(drop)
    }

    /// Runs a command and gives what it printed (a dry run runs none and prints nothing).
    fn output(&self, argv: &[String], env: &[(&str, &str)]) -> Result<String, String> {
        self.ran(argv, env, false)?
            .map_or(Ok(String::new()), |out| printed(argv, out.stdout))
    }

    /// `output` of a command whose failure is explained in what it prints as well as in its errors: both are said.
    fn listing(&self, argv: &[String], env: &[(&str, &str)]) -> Result<String, String> {
        self.ran(argv, env, true)?
            .map_or(Ok(String::new()), |out| printed(argv, out.stdout))
    }

    /// What a search listed. `apk search` ends with 1 and says nothing where it finds nothing, which is no failure;
    /// but it ends so too where it could not read a source, with a warning on its errors: an empty list counts only
    /// where the search said nothing there. A dry run prints the command.
    fn found(&self, argv: &[String]) -> Result<String, String> {
        if self.dry {
            say(&argv.join(" "));
            return Ok(String::new());
        }
        let (program, args) = argv.split_first().ok_or("an empty command")?;
        let out = Command::new(program)
            .args(args)
            .output()
            .map_err(|e| format!("{program}: {e}"))?;
        let answered = matches!(out.status.code(), Some(0 | 1));
        if answered && (!out.stdout.is_empty() || out.stderr.is_empty()) {
            return printed(argv, out.stdout);
        }
        Err(format!(
            "{} did not answer ({}): {}",
            argv.join(" "),
            out.status,
            String::from_utf8_lossy(&out.stderr).trim()
        ))
    }

    /// Runs a command and gives all it said, on both streams: for one whose ending does not say whether it did.
    fn said(&self, argv: &[String]) -> Result<String, String> {
        Ok(self
            .ran(argv, &[], false)?
            .map(|out| String::from_utf8_lossy(&[out.stdout, out.stderr].concat()).into_owned())
            .unwrap_or_default())
    }

    /// Runs a command that must end well; a dry run prints it and runs none. A failure says its errors, or what it
    /// printed where it gave none; BOTH where the command explains itself in the two.
    fn ran(
        &self,
        argv: &[String],
        env: &[(&str, &str)],
        both: bool,
    ) -> Result<Option<std::process::Output>, String> {
        let prefix: String = env.iter().map(|(k, v)| format!("{k}={v} ")).collect();
        if self.dry {
            say(&format!("{prefix}{}", argv.join(" ")));
            return Ok(None);
        }
        let (program, args) = argv.split_first().ok_or("an empty command")?;
        let out = Command::new(program)
            .args(args)
            .envs(env.iter().copied())
            .output()
            .map_err(|e| format!("{program}: {e}"))?;
        if out.status.success() {
            return Ok(Some(out));
        }
        Err(format!("{} failed ({}): {}", argv.join(" "), out.status, {
            let err = String::from_utf8_lossy(&out.stderr);
            let printed = String::from_utf8_lossy(&out.stdout);
            let said = match (both, err.trim().is_empty()) {
                (true, false) => format!("{printed}{err}"),
                (_, true) => printed.into_owned(),
                (false, false) => err.into_owned(),
            };
            said.trim().to_string()
        }))
    }

    /// A step the run makes itself, in Rust: said as it is in a dry run, run (and fatal when it fails) otherwise.
    fn step(&self, what: &str, f: impl FnOnce() -> Result<(), String>) -> Result<(), String> {
        if self.dry {
            say(what);
            return Ok(());
        }
        f()
    }

    /// A check the run makes itself: said as a step in a dry run, run (and fatal when false) otherwise.
    fn check(&self, what: &str, f: impl FnOnce() -> Result<(), String>) -> Result<(), String> {
        if self.dry {
            say(&format!("check: {what}"));
            return Ok(());
        }
        f()
    }
}

fn say(line: &str) {
    println!("{line}");
}

fn path(p: &Path) -> &str {
    p.to_str().unwrap_or("")
}

/// The root tree's tar that the ext4 image of the first build was made from: kept in OUT/work, it is what a device
/// that takes its root into RAM receives (compressed by the pack).
pub fn root_tar(out: &Path) -> PathBuf {
    out.join("work/tree-1.tar")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::package_file::PackageName;
    use image_set::digest::Sha256Word;
    use std::process::Command;

    #[test]
    fn words_a_command_printed_that_are_not_text_are_an_error_naming_it() {
        let sh = Shell { dry: false };
        let argv = ["printf", "Package: \\200\\n"].map(String::from);
        for said in [sh.output(&argv, &[]), sh.listing(&argv, &[])] {
            let why = said.expect_err("0x80 is no UTF-8");
            assert!(why.contains("printf") && why.contains("not text"), "{why}");
        }
    }

    /// Item osfact-image-carries-its-date-as-the-clocks-floor: in the tar the clock's floor alone has the root's date,
    /// and two trees give the same bytes, one with the file from a package (another time on it) and one without. The
    /// date is the shipped deb distribution's `[snapshot] date`; every other time is FILE_EPOCH,
    /// 2026-01-01. GNU tar's own listing (`--utc --full-time -tv`) says them.
    #[test]
    fn the_tar_of_a_tree_dates_the_clock_floor_alone_and_is_the_same_twice() {
        let dir = std::env::temp_dir().join(format!("osfact-floor-tar-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let floor = ClockFloor::Dated {
            file: "usr/lib/clock-epoch",
            date: "20261218T000000Z".into(),
        };
        let sh = Shell { dry: false };
        let made = |tree: &str, packaged: bool| {
            let tree = dir.join(tree);
            fs::create_dir_all(tree.join("usr/lib")).unwrap();
            fs::write(tree.join("usr/lib/os-release"), "ID=x\n").unwrap();
            if packaged {
                let file = tree.join("usr/lib/clock-epoch");
                fs::write(&file, "").unwrap();
                sh.run(&["chmod", "0644", path(&file)], &[]).unwrap();
                sh.run(&["touch", "-d", "2030-05-05T00:00:00Z", path(&file)], &[])
                    .unwrap();
            }
            for folder in [&tree, &tree.join("usr"), &tree.join("usr/lib")] {
                sh.run(&["chmod", "0755", path(folder)], &[]).unwrap();
            }
            sh.run(
                &["chmod", "0644", path(&tree.join("usr/lib/os-release"))],
                &[],
            )
            .unwrap();
            let tarball = dir.join(format!("{}.tar", tree.display()));
            tar_tree(&sh, &tree, &tarball, &floor).unwrap();
            tarball
        };
        let (one, two) = (made("one", false), made("two", true));
        assert_eq!(fs::read(&one).unwrap(), fs::read(&two).unwrap());
        let listed = sh
            .output(
                &["tar", "--utc", "--full-time", "-tvf", path(&one)].map(String::from),
                &[],
            )
            .unwrap();
        let of = |name: &str| {
            listed
                .lines()
                .find(|l| l.ends_with(&format!(" ./{name}")))
                .unwrap_or_else(|| panic!("{name} is not in the tar:\n{listed}"))
                .to_string()
        };
        assert!(
            of("usr/lib/clock-epoch").contains("2026-12-18 00:00:00"),
            "{listed}"
        );
        for other in ["usr/", "usr/lib/", "usr/lib/os-release"] {
            assert!(of(other).contains("2026-01-01 00:00:00"), "{listed}");
        }
        fs::remove_dir_all(&dir).unwrap();
    }

    /// A package's floor file is dated only inside the root: through a folder that links out of it, the build stops
    /// (`root_links::inside`).
    #[test]
    fn a_floor_file_reached_by_a_link_that_leaves_the_root_is_refused() {
        let dir = std::env::temp_dir().join(format!("osfact-floor-link-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let (tree, outside) = (dir.join("tree"), dir.join("outside"));
        fs::create_dir_all(tree.join("usr")).unwrap();
        fs::create_dir_all(&outside).unwrap();
        fs::write(outside.join("clock-epoch"), "").unwrap();
        std::os::unix::fs::symlink(&outside, tree.join("usr/lib")).unwrap();
        let why = have_the_floor_file(&tree, "usr/lib/clock-epoch").unwrap_err();
        assert!(why.contains("leaves the root"), "{why}");
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_source_a_step_of_which_fails_is_removed_with_the_key_made_for_it() {
        let dir = std::env::temp_dir().join(format!("osfact-source-failed-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let source = dir.join("source");
        fs::create_dir_all(&source).unwrap();
        let steps = vec![
            InstallStep::Write {
                path: source.join("sign.key"),
                text: "a key".into(),
            },
            InstallStep::Run(vec!["false".into()]),
            InstallStep::Run(vec!["rm".into(), "never-run".into()]),
        ];
        let err = make_source(&Shell { dry: false }, &crate::apk::Apk, &source, steps)
            .expect_err("false fails");
        assert!(err.starts_with("false failed"), "{err}");
        assert!(!source.exists(), "the source and its key stay");
    }

    /// `apk fetch --recursive` ends with status 0 when it cannot select a version, having fetched nothing: the files say
    /// whether it did, and what it printed says why (the words below stand for it: measured 2026-12-23, apk.static
    /// 3.0.9-r0, `ERROR: unable to select packages:` and each constraint it could not hold).
    #[test]
    fn a_fetch_that_leaves_a_package_s_file_out_names_it_and_says_what_was_printed() {
        let dir = std::env::temp_dir().join(format!("osfact-fetch-short-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("a-1-r0.apk"), "x").unwrap();
        let wanted: BTreeSet<String> = ["a-1-r0.apk", "b-2-r0.apk"].map(String::from).into();
        let says = ["sh", "-c", "echo unable to select: b >&2"].map(String::from);
        let sh = Shell { dry: false };
        let err = fetched(&sh, &says, &dir, &wanted).expect_err("b is not there");
        assert!(
            err.contains("b-2-r0.apk") && !err.contains("a-1-r0.apk"),
            "{err}"
        );
        assert!(err.contains("unable to select: b"), "{err}");
        fs::write(dir.join("b-2-r0.apk"), "y").unwrap();
        let found = fetched(&sh, &says, &dir, &wanted).expect("both there");
        assert_eq!(found.len(), 2);
        let _ = fs::remove_dir_all(&dir);
    }

    /// apt's list is the captured one of tests/deb_dated_root.rs (its header).
    #[test]
    fn what_apt_lists_is_held_to_the_pins_before_anything_is_got() {
        let listed = include_str!("../tests/fixtures/deb/apt-print-uris.txt");
        let places = [Place {
            prefix: "copy:/mnt/repo/".into(),
            url: Some("https://archive.test/at".into()),
            dir: "/w/mirror".into(),
        }];
        let ask = |pins: &[pinned::PackageVersion]| {
            let (held, once) = (Path::new("/w/cache"), Path::new("/w/fetched"));
            let files = OfFiles::default();
            needed(&crate::deb::Deb, listed, &places, held, once, pins, &files)
        };
        let got = ask(&[]).expect("no pins");
        let one = got
            .iter()
            .find(|g| g.held.ends_with("libqrtr1_1.1-2+b1_arm64.deb"))
            .expect("libqrtr1");
        assert_eq!(
            one.url.as_deref(),
            Some("https://archive.test/at/pool/main/q/qrtr/libqrtr1_1.1-2+b1_arm64.deb")
        );
        assert!(one.sha256.is_some() && one.to.starts_with("/w/mirror/pool"));
        let pins = pinned::read("package libqrtr1 1.0-1\n").expect("a pin");
        let err = ask(&pins).expect_err("another version");
        assert!(
            err.contains("not the pins") && err.contains("libqrtr1 1.1-2+b1 (pinned 1.0-1)"),
            "{err}"
        );
    }

    /// apt's list is captured (tests/package_files.rs, its header): a package given as a file is listed from the lab's
    /// source with that file's sum, or the run stops before anything is installed.
    #[test]
    fn a_package_given_as_a_file_is_listed_with_that_file_s_sum() {
        let listed = include_str!("../tests/fixtures/deb/lab-print-uris.txt");
        let place = |prefix: &str, dir: &str| Place {
            prefix: prefix.into(),
            url: None,
            dir: dir.into(),
        };
        let places = [
            place("copy:/srv/mirror/0/", "/w/mirror"),
            place("copy:/srv/lab/", "/w/lab"),
        ];
        let given = |sum: &str| OfFiles {
            given: vec![GivenPackage {
                name: named("osfact-lab-proof"),
                sha256: Sha256Word::new(sum).expect("a sum"),
                may_be_passed_on: false,
                file: None,
            }],
            not_named: Vec::new(),
        };
        let ask = |files: &OfFiles| {
            let (held, once) = (Path::new("/w/held"), Path::new("/w/once"));
            needed(&crate::deb::Deb, listed, &places, held, once, &[], files)
        };
        let sum = "bf088bad1d54ffc86210d28f45ec50e85808ecb1baa322b3c906da9036922c45";
        let got = ask(&given(sum)).expect("the file");
        let lab = got
            .iter()
            .find(|g| g.to.starts_with("/w/lab"))
            .expect("listed from the lab");
        assert_eq!(
            lab.held,
            Path::new("/w/held/osfact-lab-proof_1.0-1_all.deb")
        );
        assert_eq!((&lab.url, lab.sha256.as_deref()), (&None, Some(sum)));
        let err = ask(&given(&"0".repeat(64))).expect_err("another file");
        assert!(
            err.contains("osfact-lab-proof") && err.contains("1:1.0-1"),
            "{err}"
        );
        // a dependency a repository meets, given as a file that no part names
        let unnamed = OfFiles {
            given: Vec::new(),
            not_named: vec![named("libqrtr1")],
        };
        let err = ask(&unnamed).expect_err("a repository's in the file's place");
        assert!(
            err.contains("libqrtr1") && err.contains("name it in a part"),
            "{err}"
        );
    }

    fn named(name: &str) -> PackageName {
        PackageName::try_from(name.to_string()).expect("a name")
    }

    /// The lab's source without a tool folder: `print` is `cat` of the captured control (tests/package_files.rs, its
    /// header), in place of `dpkg-deb --field`.
    #[test]
    fn a_given_file_is_served_under_its_name_with_its_index_and_held_to_its_sum() {
        let dir = std::env::temp_dir().join(format!("osfact-given-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("held")).expect("held");
        let file = dir.join("proof.deb");
        fs::write(&file, "the file\n").expect("the file");
        let sum = sha256(&file).expect("its sum");
        let control = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/deb/lab-control.txt"
        );
        let source = |sum: &str, from: Option<&Path>, held: &Path| GivenSource {
            files: vec![GivenPackage {
                name: named("osfact-lab-proof"),
                sha256: Sha256Word::new(sum).expect("a sum"),
                may_be_passed_on: false,
                file: from.is_none().then(|| file.clone()),
            }],
            kept: from.map(Path::to_path_buf),
            print: ["sh", "-c", &format!("cat '{control}'")]
                .map(String::from)
                .to_vec(),
            dir: dir.join("lab"),
            inside: "/srv/lab".into(),
            index: dir.join("lab/Packages"),
            held: held.to_path_buf(),
            arch: "arm64".into(),
            installer: "dpkg-deb".into(),
            scratch: dir.join("lab"),
        };
        let make = |s: GivenSource| given_source(&Shell { dry: false }, &crate::deb::Deb, &s);
        let held = dir.join("held");
        make(source(&sum, None, &held)).expect("made");
        let name = "osfact-lab-proof_1.0-1_all.deb";
        for at in [dir.join("lab").join(name), held.join(name)] {
            assert_eq!(sha256(&at).expect("there"), sum, "{}", at.display());
        }
        let index = fs::read_to_string(dir.join("lab/Packages")).expect("its index");
        assert!(
            index.contains(&format!("Filename: {name}\nSize: 9\nSHA256: {sum}\n")),
            "{index}"
        );
        // another file than the one said
        let err = make(source(&"0".repeat(64), None, &held)).expect_err("another");
        assert!(err.contains(&sum), "{err}");
        // from a kept folder: the file of that sum, not another of the same package, and it stays as it is
        fs::write(held.join("osfact-lab-proof_0.9_all.deb"), "an older one\n").expect("another");
        fs::remove_file(&file).expect("the lab's is not read");
        make(source(&sum, Some(&held), &held)).expect("from the kept folder");
        assert_eq!(sha256(&held.join(name)).expect("there"), sum);
        let err = make(source(&"0".repeat(64), Some(&held), &held)).expect_err("none kept");
        assert!(err.contains("kept folder holds no file"), "{err}");
        let _ = fs::remove_dir_all(&dir);
    }

    /// What `apk search -x` answers: exit 1 and nothing where no source carries a name; and, where it cannot read a
    /// source, the same exit and empty list with a warning (captured from apk-tools-static 3.0.9, 2026-12-24).
    #[test]
    fn a_search_that_could_not_read_a_source_is_no_answer() {
        let sh = Shell { dry: false };
        let ask = |script: &str| sh.found(&["sh", "-c", script].map(String::from));
        assert_eq!(ask("exit 1").expect("nobody's"), "");
        assert_eq!(
            ask("echo tree-2.2.1-r0").expect("listed"),
            "tree-2.2.1-r0\n"
        );
        let warning = "WARNING: fetching https://localhost:9/v3.24/main/x86_64/APKINDEX.tar.gz: Connection refused";
        let e = ask(&format!("echo '{warning}' >&2; exit 1")).expect_err("not asked");
        assert!(e.contains("Connection refused"), "{e}");
        let e = not_carried(&named("tree"), "tree-2.2.1-r0\n").expect_err("carried");
        assert!(
            e.contains("package tree:") && e.contains("tree-2.2.1-r0"),
            "{e}"
        );
        not_carried(&named("tree"), "").expect("nobody's");
    }

    #[test]
    fn a_package_no_part_names_is_refused_when_the_install_took_it_all_the_same() {
        let dir = std::env::temp_dir().join(format!("osfact-unnamed-{}", std::process::id()));
        fs::create_dir_all(&dir).expect("dir");
        let database = dir.join("installed");
        fs::write(&database, "C:Q1aaaa=\nP:busybox\nV:1.37.0-r35\n\n").expect("database");
        let after = |not_named: &str| {
            hold_given(
                &Shell { dry: false },
                &crate::apk::Apk,
                Vec::new(),
                &[],
                &database,
                &[],
                &[named(not_named)],
            )
        };
        let e = after("busybox").expect_err("taken from a repository");
        assert!(
            e.contains("busybox 1.37.0-r35") && e.contains("name it in a part"),
            "{e}"
        );
        after("another").expect("not installed");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_file_of_a_kept_source_is_never_fetched_and_a_held_one_is_held_to_its_sum() {
        let dir = std::env::temp_dir().join(format!("osfact-get-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let mut file = Get {
            url: None,
            sha256: Some("0".repeat(64)),
            held: dir.join("a.deb"),
            once: None,
            to: dir.join("mirror/pool/a.deb"),
        };
        let sh = Shell { dry: false };
        let err = get(&sh, &file).expect_err("not there");
        assert!(err.contains("not in the kept folder"), "{err}");
        fs::write(&file.held, "x").unwrap();
        let err = get(&sh, &file).expect_err("another file");
        assert!(err.contains("not the pinned"), "{err}");
        file.sha256 = None;
        get(&sh, &file).expect("an index is apt's to hold to its signature");
        assert_eq!(fs::read_to_string(&file.to).unwrap(), "x");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_file_whose_checksum_is_not_the_one_the_root_records_is_named() {
        let sums = |of: &[(&str, &str)]| -> BTreeMap<String, String> {
            of.iter()
                .map(|(n, c)| (n.to_string(), c.to_string()))
                .collect()
        };
        let root = sums(&[("musl", "Q1a"), ("zlib", "Q1b"), ("gone", "Q1c")]);
        let err =
            vouched(&root, &sums(&[("musl", "Q1a"), ("zlib", "Q1other")])).expect_err("two differ");
        assert!(
            err.contains("zlib") && err.contains("gone") && !err.contains("musl"),
            "{err}"
        );
        vouched(&root, &root).expect("the same");
    }

    /// A whole source gives all its index holds and provides; one with `only` gives those names, and each must be in
    /// it. Everything that is not there is said at once, with what apt says of the rest.
    #[test]
    fn what_no_source_gives_is_named_all_at_once_with_what_the_listing_says_of_the_rest() {
        let source = |suite: &str, only: Option<&[&str]>| Indexed {
            suite: suite.into(),
            print: Vec::new(),
            only: only.map(|o| o.iter().map(|n| n.to_string()).collect()),
        };
        let release = source("one", None);
        let other = source("two", Some(&["named", "absent"]));
        let texts = [
            (&release, "Package: base\nProvides: virtual\n".to_string()),
            (&other, "Package: named\n\nPackage: unnamed\n".to_string()),
        ];
        let names = ["base", "virtual", "named", "unnamed", "gone"].map(String::from);
        let (dropped, said) = lacking(&crate::deb::Deb, &texts, &names).expect("reads");
        assert_eq!(dropped, ["unnamed", "gone"]);
        let said = said.expect("something is missing");
        assert!(
            said.contains("no source gives unnamed, gone")
                && said.contains("suite two holds no absent"),
            "{said}"
        );
        let err = with_the_rest(Some(said.clone()), Err("libssc2 is not installable".into()))
            .expect_err("both");
        assert!(
            err.contains(&said) && err.contains("libssc2 is not installable"),
            "{err}"
        );
        assert_eq!(
            with_the_rest(Some(said.clone()), Ok(String::new())),
            Err(said)
        );
        assert_eq!(
            with_the_rest(None, Ok("listed".into())),
            Ok("listed".into())
        );
    }

    /// The stanzas are a root's database as apk wrote it (tests/fixtures/apk/installed), the index format with the files
    /// added: each says its `A:`.
    #[test]
    fn a_stanza_that_says_another_architecture_is_refused_with_its_package() {
        let index = include_str!("../tests/fixtures/apk/installed");
        only(index, "A:", &["aarch64".into(), "noarch".into()]).expect("its own");
        let err = only(index, "A:", &["x86_64".into()]).expect_err("of another");
        assert!(
            err.contains("A:aarch64, not x86_64") && err.contains("\nP:"),
            "{err}"
        );
    }

    #[test]
    fn one_file_of_a_tar_gz_is_refused() {
        let got = unpack(
            &Shell { dry: true },
            Archive::TarGz,
            Path::new("/x.apk"),
            Path::new("/into"),
            Some("usr/bin/tool"),
        );
        assert!(got.unwrap_err().contains("a deb only"));
    }

    /// The unpack of a deb, run for real on a tiny one made here (ar's format, deb(5): a data.tar.xz member).
    #[test]
    fn a_deb_is_unpacked_by_ar_and_its_data_tar() {
        let dir = std::env::temp_dir().join(format!("osfact-deb-unpack-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let into = dir.join("into");
        fs::create_dir_all(dir.join("src/usr/bin")).unwrap();
        fs::create_dir_all(&into).unwrap();
        fs::write(dir.join("src/usr/bin/tool"), "x").unwrap();
        fs::write(dir.join("src/usr/bin/other"), "y").unwrap();
        let run = |cmd: &[&str], at: &Path| {
            let s = Command::new(cmd[0])
                .args(&cmd[1..])
                .current_dir(at)
                .status()
                .expect("runs");
            assert!(s.success(), "{cmd:?}");
        };
        run(&["tar", "-cJf", "../data.tar.xz", "."], &dir.join("src"));
        run(&["ar", "rc", "x.deb", "data.tar.xz"], &dir);
        unpack(
            &Shell { dry: false },
            Archive::Deb,
            &dir.join("x.deb"),
            &into,
            Some("usr/bin/tool"),
        )
        .expect("unpacks");
        assert_eq!(fs::read_to_string(into.join("usr/bin/tool")).unwrap(), "x");
        assert!(
            !into.join("usr/bin/other").exists(),
            "only the named file is unpacked"
        );
    }
}
