//! The apk adapter of the package-format interface: apk-tools-static installs into a directory as the root of a user
//! namespace of the build, scripts and triggers included, checked against the distro's keys.
//! The source of every argument is named in tests/rootfs_apk.rs (its header), and of kept package files in
//! tests/pack_kept_packages.rs (its header).

use crate::distro::Profile;
use crate::package_file::PackageName;
use crate::pinned::PackageVersion;
use crate::pkgformat::{
    self, AfterBuild, Archive, Fetch, FetchKept, GivenSource, InstallStep, KeptPackages,
    PackageFormat, Source, Tools, EMULATOR_DIR,
};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

pub struct Apk;

const TOOLS_PACKAGE: &str = "apk-tools-static";

/// The packages a root is asked to hold, one name a line: apk's own file, which it reads before every
/// change and writes after it.
const WORLD: &str = "etc/apk/world";

/// Under WORK, what one build installs the lab's files from (docs decision
/// 2026-12-23-a-package-file-of-the-lab-is-said-in-device-toml): a repository of them alone (`repo`), the keys apk trusts
/// while it installs (`keys`), what signs its index (`sign`) and an empty folder the other sources are asked in (`ask`).
const LAB: &str = "lab";
/// Under WORK, the lab's files under the names a repository serves them by: what a pack keeps of them.
const LAB_HELD: &str = "lab-held";
/// The key the lab's index is signed with, made for one build, its private half removed once it has signed.
const LAB_KEY_NAME: &str = "osfact-lab.rsa.pub";

/// The virtual package a pinned install hangs its pins on while it runs (apk's `add --virtual`), removed before the
/// root is done. A pinned install is four steps: apk makes the tree's empty database; the world is written, the base
/// set by name; `add --virtual` installs everything in one transaction, each package at its pinned version and none of
/// the pins in the world; `del` takes the holder away. Measured with apk-tools-static 3.0.9-r0, scripts run, against an
/// index holding newer releases: the tree of the unpinned install of the same versions (docs research
/// apk-installs-pinned-versions-as-the-unpinned-install-does). The name sorts after every package's, on purpose: a
/// holder read first orders the install by the pins' names, and a file then meets its owner's group before the script
/// that makes it (measured: dbus-daemon-launch-helper before dbus).
pub const PINS_HOLDER: &str = "zz-osfact-pins";

impl PackageFormat for Apk {
    fn fetches(
        &self,
        profile: &Profile,
        host_arch: &str,
        target_arch: &str,
    ) -> Result<Vec<Fetch>, String> {
        let keys = profile.distro.keys_package.as_deref().ok_or(
            "an apk profile names the package of its signing keys: keys_package = \"...\"",
        )?;
        let mut wanted = vec![
            (
                TOOLS_PACKAGE.to_string(),
                first_repository(profile)?.to_string(),
                "tools".to_string(),
            ),
            (
                keys.to_string(),
                first_repository(profile)?.to_string(),
                "keys-pkg".to_string(),
            ),
        ];
        if target_arch != host_arch {
            let e = profile.emulator_for(target_arch).ok_or_else(|| {
                format!("the profile has no [[emulator]] for {target_arch}: the scripts of a root for another machine kind than the host's ({host_arch}) need one")
            })?;
            wanted.push((
                e.package.clone(),
                e.repository.clone(),
                EMULATOR_DIR.to_string(),
            ));
        }
        wanted
            .into_iter()
            .map(|(package, repository, into)| {
                let pin = profile.pinned(&package)?;
                let file = format!("{package}-{}.apk", pin.version);
                let base = format!(
                    "{}/v{}/{repository}/{host_arch}",
                    profile.distro.mirror, profile.distro.release
                );
                Ok(Fetch {
                    url: format!("{base}/{file}"),
                    sha256: pin.sha256.clone(),
                    kept: pin.kept.clone(),
                    package,
                    file,
                    into,
                    archive: Archive::TarGz,
                    only: None,
                })
            })
            .collect()
    }

    fn tools(&self, work: &Path) -> Tools {
        Tools {
            installer: work.join("tools/sbin/apk.static"),
            keys: work.join("keys-pkg/usr/share/apk/keys"),
            work: work.to_path_buf(),
        }
    }

    fn root_tree(
        &self,
        p: &Profile,
        tools: &Tools,
        tree: &Path,
        arch: &str,
        from: Source,
    ) -> Result<Vec<InstallStep>, String> {
        let lab = (!p.package_file.is_empty()).then(|| tools.work.join(LAB));
        let on = |root: &Path, first: bool, lab: Option<&Path>, verb: &[&str]| {
            let mut cmd = on_tree(p, tools, root, arch, from, first, lab);
            cmd.extend(verb.iter().map(|w| w.to_string()));
            cmd
        };
        let apk = |first: bool, verb: &[&str], names: Vec<String>| {
            let mut cmd = on(tree, first, lab.as_deref(), verb);
            cmd.extend(names);
            InstallStep::Run(cmd)
        };
        let mut steps = Vec::new();
        if let Some(lab) = &lab {
            steps.extend(self.lab_source(p, tools, lab, arch, from));
            // asked of every source but the lab's, before anything is installed
            steps.extend(p.package_file.iter().map(|given| InstallStep::NotCarried {
                command: on(&lab.join("ask"), false, None, &["search", "-x"]),
                name: given.name.clone(),
            }));
        }
        let held = (lab.is_some() || !p.package_file_not_named.is_empty()).then(|| {
            InstallStep::HoldGiven {
                add: on(tree, false, lab.as_deref(), &["add"]),
                index: lab
                    .as_deref()
                    .map(|lab| lab_index(lab, arch))
                    .unwrap_or_default(),
                database: tree.join(self.database()),
                names: p.package_file.iter().map(|g| g.name.clone()).collect(),
                not_named: p.package_file_not_named.clone(),
            }
        });
        let base = p.distro.packages.clone();
        if p.pinned.is_empty() {
            steps.push(apk(true, &["add"], base));
            steps.extend(held);
            return Ok(steps);
        }
        // apk orders an install by its world, name by name: the holder is read last, so the base set orders the install
        // as it does unpinned and the holder only says which version of each
        if let Some(later) = base.iter().find(|name| name.as_str() >= PINS_HOLDER) {
            return Err(format!(
                "package {later} sorts after {PINS_HOLDER}, the package the pins hang on: the pinned install would not be ordered as the unpinned one"
            ));
        }
        let mut pins: Vec<String> = p
            .pinned
            .iter()
            .map(|v| format!("{}={}", v.name, v.version))
            .collect();
        pins.sort();
        steps.extend([
            apk(true, &["add"], Vec::new()),
            InstallStep::Write {
                path: tree.join(WORLD),
                text: base.iter().map(|name| format!("{name}\n")).collect(),
            },
            apk(false, &["add", "--virtual", PINS_HOLDER], pins),
            apk(false, &["del", PINS_HOLDER], Vec::new()),
        ]);
        steps.extend(held);
        Ok(steps)
    }

    fn kept(&self) -> Result<&dyn KeptPackages, String> {
        Ok(self)
    }

    fn takes_package_files(&self, _name: &str) -> Result<(), String> {
        Ok(())
    }

    /// INFO is the file's `.PKGINFO`. apk asks a repository for a file as NAME-VERSION.apk, the index's version.
    fn file_stanza(
        &self,
        name: &str,
        info: &str,
        arch: &str,
        _size: u64,
        _sha256: &str,
    ) -> Result<(String, String), String> {
        let field = |of: &str| {
            info.lines()
                .find_map(|l| l.strip_prefix(of)?.strip_prefix(" = "))
                .ok_or_else(|| format!("package {name}: the file says no {of}"))
        };
        let (package, version, built_for) = (field("pkgname")?, field("pkgver")?, field("arch")?);
        if package != name {
            return Err(format!(
                "package {name}: the file [package_files] gives for it is of package {package}"
            ));
        }
        if built_for != arch && built_for != "noarch" {
            return Err(format!(
                "package {name}: the file is built for {built_for}, and the root is {arch}'s"
            ));
        }
        // the characters of apk's versions, so that the file's name stays one name in a folder
        let plain = |c: char| c.is_ascii_alphanumeric() || "._-~".contains(c);
        if version.is_empty() || !version.chars().all(plain) {
            return Err(format!(
                "package {name}: the file's version {version:?} is none"
            ));
        }
        Ok((format!("{name}-{version}.apk"), info.to_string()))
    }

    /// apk writes the index of the files itself. `--allow-untrusted` is for this one command, over files each held to
    /// the sha256 `[package_files]` says: a lab's package carries no signature, and its sum is the trust.
    fn given_index(
        &self,
        source: &GivenSource,
        files: &[PathBuf],
        _entries: &[String],
    ) -> Vec<InstallStep> {
        let keys = source.scratch.with_file_name("keys");
        let unsigned = source.scratch.join("index.tar.gz");
        let mut index = vec![
            source.installer.to_string_lossy().into_owned(),
            "--keys-dir".into(),
            keys.to_string_lossy().into_owned(),
        ];
        index.extend(
            [
                "--allow-untrusted",
                "index",
                "--rewrite-arch",
                &source.arch,
                "--output",
            ]
            .map(String::from),
        );
        index.push(unsigned.to_string_lossy().into_owned());
        index.extend(files.iter().map(|f| f.to_string_lossy().into_owned()));
        let mut steps = vec![InstallStep::Run(index)];
        steps.extend(signed_index(
            &source.scratch,
            &keys,
            LAB_KEY_NAME,
            &unsigned,
            &source.index,
        ));
        steps
    }

    /// NAME=VERSION is what `apk upgrade` holds to, `-a` included, against a newer version in a repository and against
    /// a package that provides the name; the pin apk writes for a file, NAME><CHECKSUM, gives way to `-a`. One case
    /// `-a` still takes: a repository that later publishes the same NAME=VERSION with other bytes, or provides exactly
    /// it. A pack refuses a name its sources carry, and the name and versions are the lab's own (all probed with
    /// apk-tools 3.0.9, 2026-12-24).
    fn held_names(
        &self,
        index: &str,
        database: &str,
        names: &[PackageName],
    ) -> Result<Vec<String>, String> {
        let (versions, installed) = (
            self.installed_versions(index)?,
            self.installed_versions(database)?,
        );
        let (sums, held) = (self.checksums(index)?, self.checksums(database)?);
        names
            .iter()
            .map(|name| {
                let name = name.as_str();
                let version = versions
                    .get(name)
                    .ok_or_else(|| format!("package {name}: the lab's source has no {name}"))?;
                if installed.get(name) != Some(version) || held.get(name) != sums.get(name) {
                    return Err(format!(
                        "package {name}: [package_files] gives it as a file, and the root does not hold that file's package"
                    ));
                }
                Ok(format!("{name}={version}"))
            })
            .collect()
    }

    fn build_records(&self) -> &'static [&'static str] {
        // apk's log names the build's own directory and times: a build record, not part of the system; so is the lock
        // file a second apk command on the same tree leaves (the pinned install runs three)
        &["var/log/apk.log", "lib/apk/db/lock"]
    }

    fn database(&self) -> &'static str {
        "lib/apk/db/installed"
    }

    fn installed_versions(&self, text: &str) -> Result<BTreeMap<String, String>, String> {
        // one stanza per installed package, its lines `P:NAME` and `V:VERSION` (the database is the index format with
        // the files added)
        pkgformat::each_once(text.split("\n\n").filter_map(|stanza| {
            let field = |key: &str| stanza.lines().find_map(|l| l.strip_prefix(key));
            let name = field("P:")?;
            Some(match field("V:") {
                Some(version) => Ok((name.to_string(), version.to_string())),
                None => Err(format!("package {name} has no V: line (its version)")),
            })
        }))
    }

    /// A name a package provides is one the root has, as apk counts it: `apk add NAME` is met by that package
    /// (`p:`), so a part that names a package and another that names one providing it both hold.
    fn installed(&self, text: &str) -> Result<BTreeSet<String>, String> {
        self.installed_versions(text)?; // a name installed twice is refused, as of the versions
        self.index_names(text)
    }

    fn index_names(&self, text: &str) -> Result<BTreeSet<String>, String> {
        let mut names = BTreeSet::new();
        for stanza in pkgformat::stanzas(text) {
            let field = |key: &str| stanza.lines().find_map(|l| l.strip_prefix(key));
            let package = field("P:").ok_or_else(|| {
                let first = stanza.lines().next().unwrap_or_default();
                format!("a stanza has no P: line (it starts '{first}')")
            })?;
            names.insert(package.to_string());
            // p: what the package provides, space-separated, each name with an optional =VERSION
            let provided = field("p:").unwrap_or_default().split_whitespace();
            names.extend(
                provided
                    .filter_map(|p| p.split('=').next())
                    .map(str::to_string),
            );
        }
        Ok(names)
    }
}

/// Under a kept source: the keys apk trusts while it installs from it, and the repository it installs from.
const SOURCE_KEYS: &str = "keys";
const SOURCE_REPOSITORY: &str = "repo";
/// The key a kept source's index is signed with: made for one pack, its private half removed once it has signed.
const SOURCE_KEY: &str = "sign.key";
const SOURCE_KEY_NAME: &str = "osfact-kept.rsa.pub";

/// Each kept file is held by three commands, in this order, against the keys of the keys dir. `apk verify` reads the
/// whole file: a trusted key signed its control part, and its data is what that part says. `apk index` reads the
/// control part alone, so it would take altered data that `apk add` refuses only once it is installing; it says each
/// file's architecture as it is, which `verify` does not ask. `apk index --rewrite-arch` then writes the index in the
/// form the archive serves its own, made by the command it is made with (abuild.in). That index is signed as
/// abuild-sign.in signs it (a tar of the signature with no end records, gzipped, before the index), which `apk` offers
/// no command for; RSA256 is its `-t RSA256`.
impl FetchKept for Apk {
    /// An install downloads no package of installed size 0 and keeps none (`--cache-packages` neither), so the files
    /// are fetched: `--recursive` is the form of `apk fetch` that takes versions.
    fn fetch(
        &self,
        profile: &Profile,
        tools: &Tools,
        versions: &[PackageVersion],
        arch: &str,
        root: &Path,
        into: &Path,
    ) -> Vec<String> {
        let mut cmd: Vec<String> = [
            &*tools.installer.to_string_lossy(),
            "--root",
            &root.to_string_lossy(),
            "--keys-dir",
            &tools.keys.to_string_lossy(),
            "--arch",
            arch,
            "--no-cache",
            "--no-interactive",
        ]
        .map(String::from)
        .to_vec();
        for repository in archive_repositories(profile) {
            cmd.extend(["-X".into(), repository]);
        }
        cmd.extend(["fetch", "--recursive", "--output"].map(String::from));
        cmd.push(into.to_string_lossy().into_owned());
        cmd.extend(versions.iter().map(|v| format!("{}={}", v.name, v.version)));
        cmd
    }

    fn index(
        &self,
        files: &[PathBuf],
        tools: &Tools,
        index: &Path,
    ) -> (Vec<InstallStep>, Vec<String>) {
        let index = index.to_string_lossy();
        let steps = [vec!["verify"], vec!["index", "--output", &index]]
            .into_iter()
            .map(|words| InstallStep::Run(on_files(tools, &words, files)))
            .collect();
        let print = ["tar", "-xzOf", &index, "APKINDEX"].map(String::from);
        (steps, print.to_vec())
    }

    fn checksums(&self, text: &str) -> Result<BTreeMap<String, String>, String> {
        // `C:` is the identity of the package's file, the same in the index and in the database
        pkgformat::each_once(pkgformat::stanzas(text).filter_map(|stanza| {
            let field = |key: &str| stanza.lines().find_map(|l| l.strip_prefix(key));
            let name = field("P:")?;
            Some(match field("C:") {
                Some(sum) => Ok((name.to_string(), sum.to_string())),
                None => Err(format!("package {name} has no C: line (its checksum)")),
            })
        }))
    }
}

impl KeptPackages for Apk {
    fn files(
        &self,
        _profile: &Profile,
        _arch: &str,
        packages: &[PackageVersion],
        _present: &BTreeSet<String>,
    ) -> BTreeSet<String> {
        // the name the archive serves each package under
        packages
            .iter()
            .map(|p| format!("{}-{}.apk", p.name, p.version))
            .collect()
    }
    fn files_dir(&self, source: &Path, arch: &str) -> PathBuf {
        source.join(SOURCE_REPOSITORY).join(arch)
    }

    fn after_build(&self, _work: &Path) -> AfterBuild<'_> {
        AfterBuild::Fetch(self)
    }

    fn lab_files_held(&self, work: &Path) -> Option<PathBuf> {
        Some(work.join(LAB_HELD))
    }

    fn source(
        &self,
        files: &[PathBuf],
        tools: &Tools,
        source: &Path,
        arch: &str,
    ) -> Vec<InstallStep> {
        let at = |name: &str| source.join(name).to_string_lossy().into_owned();
        let run = |words: &[&str]| InstallStep::Run(words.iter().map(|w| w.to_string()).collect());
        // the index as the files say it: --rewrite-arch would call a file of any architecture this root's
        let (held, as_said) = self.index(files, tools, &source.join("as-said.tar.gz"));
        let keys = at(SOURCE_KEYS);
        let mut steps = vec![
            run(&["mkdir", "-p", &keys]),
            run(&[
                "cp",
                "-R",
                &format!("{}/.", tools.keys.to_string_lossy()),
                &keys,
            ]),
        ];
        steps.extend(held);
        steps.extend([
            InstallStep::Only {
                command: as_said,
                field: "A:",
                allowed: vec![arch.to_string(), "noarch".to_string()],
            },
            InstallStep::Run(on_files(
                tools,
                &[
                    "index",
                    "--rewrite-arch",
                    arch,
                    "--output",
                    &at("index.tar.gz"),
                ],
                files,
            )),
        ]);
        steps.extend(signed_index(
            source,
            &source.join(SOURCE_KEYS),
            SOURCE_KEY_NAME,
            &source.join("index.tar.gz"),
            &self.files_dir(source, arch).join("APKINDEX.tar.gz"),
        ));
        steps
    }
}

/// The steps that sign UNSIGNED, an index, with a key made for them and removed once it has signed, into INTO, as
/// abuild-sign.in signs it: a tar of the signature with no end records, gzipped, before the index. SCRATCH holds what
/// they make, KEYS gets the public half as NAME. apk offers no command for it; RSA256 is its `-t RSA256`.
fn signed_index(
    scratch: &Path,
    keys: &Path,
    name: &str,
    unsigned: &Path,
    into: &Path,
) -> Vec<InstallStep> {
    let at = |file: &str| scratch.join(file).to_string_lossy().into_owned();
    let run = |words: &[&str]| InstallStep::Run(words.iter().map(|w| w.to_string()).collect());
    let signature = format!(".SIGN.RSA256.{name}");
    let public = keys.join(name).to_string_lossy().into_owned();
    let unsigned_at = unsigned.to_string_lossy().into_owned();
    vec![
        run(&["openssl", "genrsa", "-out", &at(SOURCE_KEY), "2048"]),
        run(&[
            "openssl",
            "rsa",
            "-in",
            &at(SOURCE_KEY),
            "-pubout",
            "-out",
            &public,
        ]),
        run(&[
            "openssl",
            "dgst",
            "-sha256",
            "-sign",
            &at(SOURCE_KEY),
            "-out",
            &at(&signature),
            &unsigned_at,
        ]),
        run(&[
            "tar",
            "-C",
            &scratch.to_string_lossy(),
            "--format=ustar",
            "--owner=0",
            "--group=0",
            "--numeric-owner",
            "--blocking-factor=1",
            "-cf",
            &at("signature.tar"),
            &signature,
        ]),
        // the two end records of the tar, 512 bytes each: the index follows the signature in one stream
        run(&["truncate", "-s", "-1024", &at("signature.tar")]),
        run(&["gzip", "-n", "-9", "-f", &at("signature.tar")]),
        InstallStep::Join {
            parts: vec![scratch.join("signature.tar.gz"), unsigned.to_path_buf()],
            into: into.to_path_buf(),
        },
        run(&["rm", &at(SOURCE_KEY)]),
    ]
}

/// The command that prints the index of the lab's repository under LAB, for a root of ARCH.
fn lab_index(lab: &Path, arch: &str) -> Vec<String> {
    let index = lab.join("repo").join(arch).join("APKINDEX.tar.gz");
    ["tar", "-xzOf", &index.to_string_lossy(), "APKINDEX"]
        .map(String::from)
        .to_vec()
}

impl Apk {
    /// The steps that make the source of the lab's files under LAB, trusting what the install trusts and the key made
    /// for it.
    fn lab_source(
        &self,
        p: &Profile,
        tools: &Tools,
        lab: &Path,
        arch: &str,
        from: Source,
    ) -> Vec<InstallStep> {
        let repository = lab.join("repo").join(arch);
        let held = tools.work.join(LAB_HELD);
        let at = |path: &Path| path.to_string_lossy().into_owned();
        let run = |words: &[&str]| InstallStep::Run(words.iter().map(|w| w.to_string()).collect());
        let (keys, kept) = match from {
            Source::Archive => (tools.keys.clone(), None),
            Source::Kept(source) => (source.join(SOURCE_KEYS), Some(self.files_dir(source, arch))),
        };
        vec![
            run(&["rm", "-rf", &at(lab), &at(&held)]),
            run(&[
                "mkdir",
                "-p",
                &at(&repository),
                &at(&lab.join("keys")),
                &at(&lab.join("sign")),
                &at(&lab.join("ask")),
            ]),
            run(&[
                "cp",
                "-R",
                &format!("{}/.", at(&keys)),
                &at(&lab.join("keys")),
            ]),
            InstallStep::GivenSource(GivenSource {
                files: p.package_file.clone(),
                kept,
                print: ["tar", "-xzO", ".PKGINFO", "-f"].map(String::from).to_vec(),
                index: repository.join("APKINDEX.tar.gz"),
                inside: at(&repository),
                dir: repository,
                held,
                arch: arch.to_string(),
                installer: tools.installer.clone(),
                scratch: lab.join("sign"),
            }),
        ]
    }
}

/// apk on every one of FILES, by the keys the build trusts.
fn on_files(tools: &Tools, words: &[&str], files: &[PathBuf]) -> Vec<String> {
    let mut cmd = vec![
        tools.installer.to_string_lossy().into_owned(),
        "--keys-dir".into(),
        tools.keys.to_string_lossy().into_owned(),
    ];
    cmd.extend(words.iter().map(|w| w.to_string()));
    cmd.extend(files.iter().map(|f| f.to_string_lossy().into_owned()));
    cmd
}

/// apk on TREE, up to its verb, installing from FROM and, where LAB is given, from the lab's repository under it, whose
/// keys dir holds FROM's too; FIRST makes the tree's database.
fn on_tree(
    p: &Profile,
    tools: &Tools,
    tree: &Path,
    arch: &str,
    from: Source,
    first: bool,
    lab: Option<&Path>,
) -> Vec<String> {
    let keys = match (lab, from) {
        (Some(lab), _) => lab.join("keys"),
        (None, Source::Archive) => tools.keys.clone(),
        (None, Source::Kept(source)) => source.join(SOURCE_KEYS),
    };
    let mut cmd: Vec<String> = [
        &*tools.installer.to_string_lossy(),
        "--root",
        &tree.to_string_lossy(),
        "--keys-dir",
        &keys.to_string_lossy(),
    ]
    .map(String::from)
    .to_vec();
    if first {
        cmd.push("--initdb".into());
    }
    cmd.push("--no-cache".into());
    // from a kept source: no network; without a cache apk asks to be told that a package of a local folder stays
    if let Source::Kept(_) = from {
        cmd.extend(["--no-network", "--force-non-repository"].map(String::from));
    }
    cmd.extend(["--no-interactive", "--arch", arch].map(String::from));
    let repositories = match from {
        Source::Archive => archive_repositories(p),
        Source::Kept(source) => vec![source
            .join(SOURCE_REPOSITORY)
            .to_string_lossy()
            .into_owned()],
    };
    let lab = lab.map(|lab| lab.join("repo").to_string_lossy().into_owned());
    for repository in repositories.into_iter().chain(lab) {
        cmd.extend(["-X".into(), repository]);
    }
    cmd
}

/// The profile's repositories in the order apk is given them: of two that serve one name and version, the earlier
/// gives the file.
fn archive_repositories(p: &Profile) -> Vec<String> {
    let d = &p.distro;
    d.repositories
        .iter()
        .map(|repo| format!("{}/v{}/{repo}", d.mirror, d.release))
        .chain(p.repository.iter().map(|repo| repo.url.clone()))
        .collect()
}

fn first_repository(p: &Profile) -> Result<&str, String> {
    p.distro
        .repositories
        .first()
        .map(String::as_str)
        .ok_or_else(|| "the profile lists no repository".to_string())
}
