//! The root file system of an image, made without root: a root tree installed by the profile's package format as the
//! root of a user namespace of the build, its packages' install scripts run (under the profile's user-mode emulator
//! when the root is of another machine kind), an ext4 image of its tar (mke2fs -d), built twice and compared. The package
//! files it was installed from are kept beside it (`kept`); given such a folder, it installs from that and nothing
//! else. `--dry-run` prints each command and runs none. Source of the image steps: see tests/rootfs_apk.rs.

use crate::digest::sha256;
use crate::distro::{self, PerMachineForm, Profile};
use crate::pkgformat::{self, Archive, InstallStep, PackageFormat, Source, Tools};
use crate::{after_scripts, initsys, kept, namespace, pinned, root_links};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

/// In OUT, the versions the root holds: the root's own packages file, kept outside the image.
pub const PACKAGES_FILE: &str = "packages";

/// Every file's time, so the image is the same twice (2026-01-01 UTC).
const FILE_EPOCH: &str = "1767225600";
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
        kept_stands(&*format, profile, &req.out, req.kept.as_deref())?;
    }
    let work = req.out.join("work");
    sh.run(&["mkdir", "-p", path(&work)], &[])?;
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
    let first = build_image(&sh, &*format, profile, req, source, 1)?;
    let second = build_image(&sh, &*format, profile, req, source, 2)?;
    publish(&sh, req, &first, &second)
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
    out: &Path,
    given: Option<&Path>,
) -> Result<(), String> {
    let Ok(keeps) = format.kept() else {
        return Ok(());
    };
    let wanted: BTreeSet<String> = profile.pinned.iter().map(|p| keeps.file_name(p)).collect();
    kept::stands(
        &out.join(kept::DIR),
        Some(&wanted).filter(|w| !w.is_empty()),
        given,
    )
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
    let wanted: BTreeSet<String> = profile.pinned.iter().map(|p| keeps.file_name(p)).collect();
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
    let files: Vec<PathBuf> = wanted.iter().map(|name| files_dir.join(name)).collect();
    let tools = trust_our_repositories(sh, profile, format.tools(work), work)?;
    make_source(
        sh,
        &source,
        keeps.source(&files, &tools, &source, &req.arch),
    )?;
    Ok(Some(source))
}

/// The steps that make SOURCE, in order. A step that fails takes SOURCE with it: a key made to sign it never stays.
fn make_source(sh: &Shell, source: &Path, steps: Vec<InstallStep>) -> Result<(), String> {
    for step in steps {
        if let Err(e) = install_step(sh, step) {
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
    for f in format.fetches(profile, std::env::consts::ARCH, arch)? {
        let file = dl.join(&f.file);
        let pin = profile.pinned(&f.package)?;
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
                || {
                    fs::copy(&kept, &file)
                        .map(drop)
                        .map_err(|e| format!("{}: {e}", kept.display()))
                },
            )?;
        } else if !sh.dry && file.exists() && sha256(&file)? == pin.sha256 {
            say(&format!("pinned: {} already downloaded", f.file));
        } else {
            let mut urls = vec![f.url.as_str()];
            urls.extend(pin.kept.as_deref());
            if let [_, kept] = urls[..] {
                if sh.dry {
                    say(&format!("(if the mirror no longer has {}: {kept})", f.file));
                }
            }
            download_from(&urls, |url| {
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
                        path(&file),
                    ],
                    &[],
                )
            })?;
        }
        sh.check(&format!("{} sha256 is {}", f.file, pin.sha256), || {
            let got = sha256(&file)?;
            (got == pin.sha256).then_some(()).ok_or(format!(
                "{}: sha256 is {got}, the profile pins {}",
                f.file, pin.sha256
            ))
        })?;
        let into = work.join(&f.into);
        sh.run(&["rm", "-rf", path(&into)], &[])?;
        sh.run(&["mkdir", "-p", path(&into)], &[])?;
        unpack(sh, f.archive, &file, &into, f.only.as_deref())?;
    }
    Ok(())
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
        install_step(sh, step)?;
    }
    tidy_after_scripts(sh, format, profile, &job.tree)?;
    link_what_the_profile_declares(sh, profile, &job.tree, &switch_on)?;
    say_the_versions_held(sh, format, profile, job)?;
    tar_tree(sh, &job.tree, &job.tarball)
}

/// One step a format asked for.
fn install_step(sh: &Shell, step: InstallStep) -> Result<(), String> {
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
    }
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

/// The package files of the root `make` built, as the archive serves them, into OUT/kept with their SHA256SUMS: exactly
/// those of the packages the root holds (OUT/packages), each held to a key the build trusts and to the checksum the
/// root records for it, and the pinned build tools in a folder of their own. From a kept folder they are its files;
/// else they are fetched from the repositories, once the root is made. An OUT/kept that is there stays as it is. A
/// format that keeps none yet says why.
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
    let work = req.out.join("work");
    let build_tools: BTreeMap<String, PathBuf> = format
        .fetches(&profile, std::env::consts::ARCH, &req.arch)?
        .into_iter()
        .map(|f| (f.file.clone(), work.join("dl").join(f.file)))
        .collect();
    let folder = req.out.join(kept::DIR);
    sh.step(
        &format!(
            "keep the package files of the root in {}, {}, each held to a trusted key and to the checksum the root records, with their {}, and the build tools in its {}",
            folder.display(),
            match &req.kept {
                Some(given) => format!("those of {}", given.display()),
                None => "fetched from the repositories at the root's versions".to_string(),
            },
            kept::SUMS,
            kept::TOOLS
        ),
        || {
            let packages = req.out.join(PACKAGES_FILE);
            let said = fs::read_to_string(&packages)
                .map_err(|e| format!("{}: {e}", packages.display()))?;
            let versions = pinned::read(&said)?;
            let wanted: BTreeSet<String> = versions.iter().map(|p| keeps.file_name(p)).collect();
            let tools = trust_our_repositories(&sh, &profile, format.tools(&work), &work)?;
            let found: BTreeMap<String, PathBuf> = if req.kept.is_some() {
                let taken = keeps.files_dir(&work.join("source"), &req.arch);
                wanted.iter().map(|n| (n.clone(), taken.join(n))).collect()
            } else {
                let (root, into) = (work.join("fetch-root"), work.join("fetched"));
                sh.run(&["rm", "-rf", path(&into)], &[])?;
                sh.run(&["mkdir", "-p", path(&root), path(&into)], &[])?;
                let fetch = keeps.fetch(&profile, &tools, &versions, &req.arch, &root, &into);
                fetched(&sh, &fetch, &into, &wanted)?
            };
            let files: Vec<PathBuf> = found.values().cloned().collect();
            let (steps, print) = keeps.index(&files, &tools, &work.join("held.tar.gz"));
            for step in steps {
                install_step(&sh, step)?;
            }
            let database = format!("./{}", format.database());
            let root = sh.output(
                &["tar", "-xOf", path(&root_tar(&req.out)), &database].map(String::from),
                &[],
            )?;
            vouched(
                &keeps.checksums(&root)?,
                &keeps.checksums(&sh.output(&print, &[])?)?,
            )?;
            if !kept::write(&folder, &wanted, &found, &build_tools)? {
                say(&format!(
                    "{} holds these package files already: left as it is",
                    folder.display()
                ));
            }
            Ok(())
        },
    )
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
            let said = pinned::text(&versions);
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
/// writes, and what its init still needs run to start the services those files wire; then the paths it requires.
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
    for command in switch_on {
        sh.run_all(command, &[])?;
    }
    sh.check(
        &format!("the root has {}", profile.distro.required_paths.join(", ")),
        || root_links::require(tree, &profile.distro.required_paths),
    )
}

/// Every file's time fixed, then the tar (owner, mode, mtime, no ctime): the same bytes every time. Run in the namespace,
/// so the owners in the tar are the ones the scripts set.
fn tar_tree(sh: &Shell, tree: &Path, tarball: &Path) -> Result<(), String> {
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
    let mtime = format!("--mtime={epoch}");
    sh.run(
        &[
            "tar",
            "-C",
            path(tree),
            "--sort=name",
            "--numeric-owner",
            "--format=gnu",
            &mtime,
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
        Ok(self
            .ran(argv, env)?
            .map(|out| String::from_utf8_lossy(&out.stdout).into_owned())
            .unwrap_or_default())
    }

    /// Runs a command and gives all it said, on both streams: for one whose ending does not say whether it did.
    fn said(&self, argv: &[String]) -> Result<String, String> {
        Ok(self
            .ran(argv, &[])?
            .map(|out| String::from_utf8_lossy(&[out.stdout, out.stderr].concat()).into_owned())
            .unwrap_or_default())
    }

    /// Runs a command that must end well; a dry run prints it and runs none.
    fn ran(
        &self,
        argv: &[String],
        env: &[(&str, &str)],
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
            let said = if err.trim().is_empty() {
                String::from_utf8_lossy(&out.stdout)
            } else {
                err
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
    use std::process::Command;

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
        let err = make_source(&Shell { dry: false }, &source, steps).expect_err("false fails");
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
