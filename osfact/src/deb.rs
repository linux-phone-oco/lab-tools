//! The deb adapter of the package-format interface. A deb root is made by the distribution's own tool, mmdebstrap,
//! which needs apt, dpkg and perl, so it comes with a small system of that distribution or not at all: the profile's
//! `[tools]` pins a base system and the packages added to it, osfact unpacks it under the build's WORK and runs
//! everything in it (`chroot`), in the user namespace the root is built in. The host needs none of apt, dpkg or
//! mmdebstrap. In order: the tool folder; the signed indexes of the archive as of `[snapshot] date`; what the root
//! needs, listed by apt before anything is installed; each file held to the sha256 its index says; mmdebstrap, from
//! those files alone; and the sources the finished root's own apt reads, which name the distribution's real servers.
//! The release's other suites (`[[release_suite]]`: its updates and security fixes) are taken whole beside it. Another
//! suite (`[[from_suite]]`) is forbidden but for the names in its `only`, at the build and, by the same preferences
//! file, on the device. The source of every argument is named in tests/rootfs_deb.rs and tests/deb_dated_root.rs.
//! The keys apt trusts are the ones the keys package ships (`keys_package`), never the host's. A foreign machine kind
//! runs its scripts under the profile's emulator, a .deb unpacked on the host (ar, then its data tar).

use crate::distro::{Profile, Snapshot, ToolFolder};
use crate::pinned::PackageVersion;
use crate::pkgformat::{
    self, AfterBuild, Archive, Fetch, Get, GivenSource, Indexed, InstallStep, KeptPackages, Listed,
    OfFiles, PackageFormat, Place, Source, Tools, EMULATOR_DIR, FILE_EPOCH,
};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

pub struct Deb;

const INSTALLER: &str = "mmdebstrap";
/// Under WORK, where the keyring package is unpacked.
const KEYS_DIR: &str = "keys-pkg";
/// Where the keyring package leaves its archive keys, one armored file each (measured: `tar -t` of
/// the keyring package of tests/rootfs_deb.rs; apt's trusted parts folder, apt-secure(8)).
const KEYS_IN_PACKAGE: &str = "etc/apt/trusted.gpg.d";
/// What a package that is the same on every machine kind says for its architecture (deb policy 5.6.8).
const ARCH_ALL: &str = "all";

/// Under WORK: the tool folder's base and packages as downloaded, the tool folder itself, the dated package files of
/// the archive a pack's builds share, the dated indexes one run's builds share, and the files the last build installed
/// from.
const TOOL_BASE: &str = "tool-base";
const TOOL_BASE_FILE: &str = "tool-base.tar.gz";
const TOOL_DEBS: &str = "tool-debs";
const TOOL_ROOT: &str = "tool-root";
const ARCHIVE: &str = "archive";
const INDEXES: &str = "indexes";
const HELD: &str = "held";
/// Inside the tool folder, osfact's own places (all below /srv, which the base leaves empty).
const DEBS: &str = "srv/debs";
const KEYS: &str = "srv/keys";
const MIRROR: &str = "srv/mirror";
const APT_SOURCES: &str = "srv/sources.list";
const PREFERENCES: &str = "srv/preferences";
/// The source of the lab's files, and its index.
const LAB: &str = "srv/lab";
const PACKAGES: &str = "Packages";
const APT_STATUS: &str = "srv/state/status";
const TREE: &str = "srv/tree";
/// In the root: the preferences that keep a suite to its named packages, and its sources.
const ROOT_PREFERENCES: &str = "etc/apt/preferences.d/osfact-suites";
const ROOT_SOURCES: &str = "etc/apt/sources.list";
const ROOT_KEYRINGS: &str = "etc/apt/keyrings";

/// deb's name for a machine kind of the build (Rust's `std::env::consts::ARCH` spelling).
pub fn architecture(machine: &str) -> Result<&'static str, String> {
    match machine {
        "aarch64" => Ok("arm64"),
        "x86_64" => Ok("amd64"),
        other => Err(format!(
            "the deb adapter has no name for machine kind {other}"
        )),
    }
}

/// What a deb distribution declares for its root to be built, or the words that say what is missing.
fn declared(profile: &Profile) -> Result<(&Snapshot, &ToolFolder), String> {
    let snapshot = profile.snapshot.as_ref().ok_or(
        "a deb root is taken from the archive as of one date: the distribution declares [snapshot] url and date (osfact/README.md)",
    )?;
    let tools = profile.tools.as_ref().ok_or(
        "a deb root is made by a small system of the distribution's own: the distribution declares [tools] arch, mirror, base and packages (osfact/README.md); the host's mmdebstrap is not used",
    )?;
    Ok((snapshot, tools))
}

impl PackageFormat for Deb {
    fn fetches(
        &self,
        profile: &Profile,
        host_arch: &str,
        target_arch: &str,
    ) -> Result<Vec<Fetch>, String> {
        architecture(target_arch)?;
        let (_, tools) = declared(profile)?;
        if tools.arch != host_arch {
            return Err(format!(
                "[tools] is a tool folder for {} hosts, and this host is {host_arch}",
                tools.arch
            ));
        }
        let keys = profile.distro.keys_package.as_deref().ok_or(
            "a deb profile names the package of its archive keys: keys_package = \"...\" (the host's apt keys are not used)",
        )?;
        // the keyring package is in the first component the profile lists (the archive's main one); a profile that lists it elsewhere is refused by the failed download naming its URL
        let main = profile
            .distro
            .repositories
            .first()
            .ok_or("the profile lists no repository")?;
        let mirror = &tools.mirror;
        let mut wanted = vec![pool_fetch(
            profile, mirror, keys, main, None, ARCH_ALL, KEYS_DIR, None,
        )?];
        if target_arch != host_arch {
            let e = profile.emulator_for(target_arch).ok_or_else(|| {
                format!("the profile has no [[emulator]] for {target_arch}: the scripts of a root for another machine kind than the host's ({host_arch}) need one")
            })?;
            wanted.push(pool_fetch(
                profile,
                mirror,
                &e.package,
                &e.repository,
                e.source.as_deref(),
                architecture(host_arch)?,
                EMULATOR_DIR,
                Some(&e.program),
            )?);
        }
        let copied = |package: &str, file: &str, url: String, sha256: &str, into: String| Fetch {
            package: package.to_string(),
            file: file.to_string(),
            url,
            sha256: sha256.to_string(),
            kept: None,
            into,
            archive: Archive::Copy,
            only: None,
        };
        wanted.push(copied(
            TOOL_BASE,
            TOOL_BASE_FILE,
            tools.base.url.clone(),
            &tools.base.sha256,
            TOOL_BASE.to_string(),
        ));
        for tool in &tools.packages {
            let file = file_of(&tool.file);
            wanted.push(copied(
                file.split('_').next().unwrap_or(file),
                file,
                format!("{mirror}/{}", tool.file),
                &tool.sha256,
                TOOL_DEBS.to_string(),
            ));
        }
        Ok(wanted)
    }

    fn tools(&self, work: &Path) -> Tools {
        // the installer is the tool folder's; the keys are the keyring package's, unpacked under WORK
        Tools {
            installer: INSTALLER.into(),
            keys: work.join(KEYS_DIR).join(KEYS_IN_PACKAGE),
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
        let (snapshot, _) = declared(p)?;
        let build = Build {
            profile: p,
            tools,
            tree,
            arch: architecture(arch)?,
            foreign: arch != std::env::consts::ARCH,
            date: &snapshot.date,
            feeds: feeds(p, snapshot),
            root: tools.work.join(TOOL_ROOT),
            from,
        };
        let mut steps = build.tool_folder();
        steps.extend(build.signed_indexes());
        steps.push(build.what_the_root_needs());
        steps.extend(build.install());
        steps.extend(build.the_roots_own_apt());
        Ok(steps)
    }

    fn kept(&self) -> Result<&dyn KeptPackages, String> {
        Ok(self)
    }

    fn warnings(&self, profile: &Profile) -> Vec<String> {
        let release = &profile.distro.release;
        let fixed = profile.release_suite.iter().any(|s| s.suffix == "security");
        (!fixed)
            .then(|| format!("no [[release_suite]] with suffix \"security\": the root is built without {release}-security, and its own apt has no source for its security fixes"))
            .into_iter()
            .collect()
    }
    fn build_records(&self) -> &'static [&'static str] {
        // dpkg's and apt's logs and ldconfig's cache name the build's own times and paths: a build record, not the system
        &[
            "var/log/dpkg.log",
            "var/log/alternatives.log",
            "var/log/apt/history.log",
            "var/log/apt/term.log",
            "var/cache/ldconfig/aux-cache",
        ]
    }

    fn build_folders(&self, work: &Path) -> Vec<PathBuf> {
        vec![work.join(TOOL_ROOT)]
    }

    fn indexes(&self, work: &Path) -> Option<PathBuf> {
        Some(work.join(INDEXES))
    }

    fn listed(&self, text: &str, prefixes: &[String]) -> Result<Vec<Listed>, String> {
        // apt-get --print-uris: one line a file, `'URI' NAME SIZE HASH` (apt-get(8), --print-uris)
        let files = text
            .lines()
            .filter(|line| line.starts_with('\''))
            .map(|line| listed_file(line, prefixes))
            .collect::<Result<Vec<_>, _>>()?;
        if files.is_empty() {
            return Err(format!("apt listed no file to install:\n{text}"));
        }
        Ok(files)
    }

    fn takes_package_files(&self, _name: &str) -> Result<(), String> {
        Ok(())
    }

    fn file_stanza(
        &self,
        name: &str,
        control: &str,
        arch: &str,
        size: u64,
        sha256: &str,
    ) -> Result<(String, String), String> {
        let field = |of: &str| {
            control
                .lines()
                .find_map(|l| l.strip_prefix(of)?.strip_prefix(':'))
                .map(str::trim)
                .ok_or_else(|| format!("package {name}: the file says no {of}"))
        };
        if control
            .trim_end()
            .lines()
            .any(|line| line.trim().is_empty())
        {
            return Err(format!(
                "package {name}: the file's control holds an empty line, which would start another entry of the index"
            ));
        }
        let (package, version, built_for) =
            (field("Package")?, field("Version")?, field("Architecture")?);
        if package != name {
            return Err(format!(
                "package {name}: the file [package_files] gives for it is of package {package}"
            ));
        }
        if built_for != arch && built_for != ARCH_ALL {
            return Err(format!(
                "package {name}: the file is built for {built_for}, and the root is {arch}'s"
            ));
        }
        // the version's characters (deb-version(7)), so that the name stays one name in a folder
        let plain = |c: char| c.is_ascii_alphanumeric() || ".+-:~".contains(c);
        if version.is_empty() || !version.chars().all(plain) {
            return Err(format!(
                "package {name}: the file's version {version:?} is none"
            ));
        }
        // the name an archive serves it under (deb policy 5.6.12: no epoch)
        let file = format!("{name}_{}_{built_for}.deb", without_epoch(version));
        let stanza = format!(
            "{}\nFilename: {file}\nSize: {size}\nSHA256: {sha256}\n",
            control.trim_end()
        );
        Ok((file, stanza))
    }

    fn database(&self) -> &'static str {
        "var/lib/dpkg/status"
    }

    fn installed_versions(&self, text: &str) -> Result<BTreeMap<String, String>, String> {
        // a package installed for two machine kinds has two stanzas of one name: refused, not said as one
        pkgformat::each_once(text.split("\n\n").filter_map(installed_package))
    }

    fn index_names(&self, text: &str) -> Result<BTreeSet<String>, String> {
        let mut names = BTreeSet::new();
        for stanza in pkgformat::stanzas(text) {
            let field = |name: &str| {
                stanza
                    .lines()
                    .find_map(|l| l.strip_prefix(name)?.strip_prefix(':'))
                    .map(str::trim)
            };
            let package = field("Package").ok_or_else(|| {
                let first = stanza.lines().next().unwrap_or_default();
                format!("a stanza has no Package: field (it starts '{first}')")
            })?;
            names.insert(package.to_string());
            // Provides: a comma-separated list, each name with an optional version in brackets (deb-control(5))
            let provided = field("Provides").unwrap_or_default().split(',');
            names.extend(
                provided
                    .filter_map(|p| p.split(['(', ' ']).find(|word| !word.is_empty()))
                    .map(str::to_string),
            );
        }
        Ok(names)
    }
}

/// A kept folder of a deb root holds the signed indexes it was resolved from and each package file, so apt reads it as
/// it read the archive: no index is made and no key of ours signs one. The list of the tool folder is kept beside its
/// files.
impl KeptPackages for Deb {
    fn files(
        &self,
        profile: &Profile,
        arch: &str,
        packages: &[PackageVersion],
        present: &BTreeSet<String>,
    ) -> BTreeSet<String> {
        let arch = architecture(arch).unwrap_or(arch);
        // the names of the indexes need no date: a distribution without one has no root to keep
        let snapshot = Snapshot {
            url: String::new(),
            date: String::new(),
        };
        let mut files: BTreeSet<String> = feeds(profile, &snapshot)
            .iter()
            .enumerate()
            .flat_map(|(n, feed)| feed.indexes(n, arch).into_iter().map(|i| i.name))
            .collect();
        files.extend(packages.iter().map(|p| {
            let file = |arch| format!("{}_{}_{arch}.deb", p.name, without_epoch(&p.version));
            let all = file(ARCH_ALL);
            if present.contains(&all) {
                all
            } else {
                file(arch)
            }
        }));
        files
    }

    fn files_dir(&self, source: &Path, _arch: &str) -> PathBuf {
        source.to_path_buf()
    }

    fn source(
        &self,
        _files: &[PathBuf],
        _tools: &Tools,
        _source: &Path,
        _arch: &str,
    ) -> Vec<InstallStep> {
        // the install reads the files as they are kept: apt holds the indexes to the archive's signature
        Vec::new()
    }

    fn after_build(&self, work: &Path) -> AfterBuild<'_> {
        AfterBuild::Held(work.join(HELD))
    }

    fn tool_list(&self, profile: &Profile) -> Option<Result<String, String>> {
        let tools = profile.tools.as_ref()?;
        Some(toml::to_string(tools).map_err(|e| format!("the tool folder's list: {e}")))
    }

    fn tool_differences(&self, profile: &Profile, list: &str) -> Result<Vec<String>, String> {
        let (_, pinned) = declared(profile)?;
        Ok(differences(&read_tool_list(list)?, pinned))
    }

    fn use_tool_list(&self, profile: &mut Profile, list: &str) -> Result<(), String> {
        profile.tools = Some(read_tool_list(list)?);
        Ok(())
    }
}

fn read_tool_list(list: &str) -> Result<ToolFolder, String> {
    let tools: ToolFolder =
        toml::from_str(list).map_err(|e| format!("the tool folder's list: {e}"))?;
    tools.check()?;
    Ok(tools)
}

/// Each way the files KEPT names are not the files PINNED names, by their sha256: the addresses are where a file is
/// fetched from and say nothing of what it is.
fn differences(kept: &ToolFolder, pinned: &ToolFolder) -> Vec<String> {
    let files = |tools: &ToolFolder| -> BTreeMap<String, String> {
        let base = (TOOL_BASE_FILE.to_string(), tools.base.sha256.clone());
        let packages = tools
            .packages
            .iter()
            .map(|f| (file_of(&f.file).to_string(), f.sha256.clone()));
        std::iter::once(base).chain(packages).collect()
    };
    let (kept_files, pinned_files) = (files(kept), files(pinned));
    let names: BTreeSet<&String> = kept_files.keys().chain(pinned_files.keys()).collect();
    let mut differ: Vec<String> = names
        .into_iter()
        .filter_map(
            |name| match (kept_files.get(name), pinned_files.get(name)) {
                (Some(kept), Some(pinned)) if kept == pinned => None,
                (Some(kept), Some(pinned)) => {
                    Some(format!("{name} (kept sha256 {kept}, pinned {pinned})"))
                }
                (Some(_), None) => Some(format!("{name} (kept, not pinned)")),
                (None, _) => Some(format!("{name} (pinned, not kept)")),
            },
        )
        .collect();
    if kept.arch != pinned.arch {
        differ.push(format!("arch (kept {}, pinned {})", kept.arch, pinned.arch));
    }
    differ
}

/// One source of a root's packages.
struct Feed<'a> {
    /// The address its `dists/` and `pool/` are below, at the build.
    url: String,
    /// The address the finished root's apt reads it from.
    server: &'a str,
    suite: String,
    components: &'a [String],
    /// What the archive holds at a date never changes; a repository of ours does.
    dated: bool,
    /// The names it gives, none for a source taken whole.
    only: &'a [String],
    /// The file name of its own key, none for the archive's suites.
    key: Option<&'a str>,
}

/// One index file of a source.
struct Index {
    /// Its name in the cache and in a kept folder.
    name: String,
    /// Its path below the source.
    path: String,
}

impl Feed<'_> {
    /// The signed `InRelease` and each component's package index, for programs of ARCH.
    fn indexes(&self, n: usize, arch: &str) -> Vec<Index> {
        let suite = &self.suite;
        let flat = suite.replace('/', "_");
        let mut indexes = vec![Index {
            name: format!("{n}.{flat}.InRelease"),
            path: format!("dists/{suite}/InRelease"),
        }];
        indexes.extend(self.components.iter().map(|component| Index {
            name: format!("{n}.{flat}.{component}.{arch}.Packages.xz"),
            path: format!("dists/{suite}/{component}/binary-{arch}/Packages.xz"),
        }));
        indexes
    }
}

/// Every source of the root's packages: the release, its other suites, the suites that give named packages, our
/// repositories.
fn feeds<'a>(p: &'a Profile, snapshot: &Snapshot) -> Vec<Feed<'a>> {
    let d = &p.distro;
    let release = Feed {
        url: snapshot.archive(),
        server: &d.mirror,
        suite: d.release.clone(),
        components: &d.repositories,
        dated: true,
        only: &[],
        key: None,
    };
    let mut feeds = vec![release];
    feeds.extend(p.release_suite.iter().map(|s| Feed {
        url: format!(
            "{}/{}",
            s.snapshot.as_ref().unwrap_or(&snapshot.url),
            snapshot.date
        ),
        server: s.mirror.as_ref().unwrap_or(&d.mirror),
        suite: format!("{}-{}", d.release, s.suffix),
        components: &d.repositories,
        dated: true,
        only: &[],
        key: None,
    }));
    feeds.extend(p.from_suite.iter().map(|s| Feed {
        url: snapshot.archive(),
        server: &d.mirror,
        suite: s.suite.clone(),
        components: &s.components,
        dated: true,
        only: s.only.names(),
        key: None,
    }));
    feeds.extend(p.repository.iter().map(|r| Feed {
        url: r.url.clone(),
        server: &r.url,
        suite: r.suite.clone().unwrap_or_default(),
        components: &r.components,
        dated: false,
        only: &[],
        key: Some(&r.key_name),
    }));
    feeds
}

/// One root's build, as the steps say it.
struct Build<'a> {
    profile: &'a Profile,
    tools: &'a Tools,
    tree: &'a Path,
    arch: &'static str,
    foreign: bool,
    date: &'a str,
    feeds: Vec<Feed<'a>>,
    /// The tool folder.
    root: PathBuf,
    from: Source<'a>,
}

impl Build<'_> {
    fn at(&self, inside: &str) -> String {
        self.root.join(inside).to_string_lossy().into_owned()
    }

    /// The base unpacked, the packages added by its own dpkg, and apt's word that none of their dependencies is
    /// missing.
    fn tool_folder(&self) -> Vec<InstallStep> {
        let work = &self.tools.work;
        let root = self.at("");
        let root = root.trim_end_matches('/');
        let base = work.join(TOOL_BASE).join(TOOL_BASE_FILE);
        let of = |folder: &Path| format!("{}/.", folder.to_string_lossy());
        let mut anew = Vec::new();
        // the files of an earlier build's sources are not this one's
        if self.from == Source::Archive {
            let held = self.held().0;
            let held = held.to_string_lossy();
            anew = vec![run(&["rm", "-rf", &held]), run(&["mkdir", "-p", &held])];
        }
        anew.extend([
            // the mounts an earlier build made ended with its namespace; nothing under another file system is removed
            run(&["rm", "-rf", "--one-file-system", root]),
            run(&["mkdir", "-p", root]),
            run(&[
                "tar",
                "-xzf",
                &base.to_string_lossy(),
                "-C",
                root,
                "--exclude=./dev",
                "--exclude=dev/*",
            ]),
            // mmdebstrap copies these two into the root it makes, and they name this folder, not the root
            run(&[
                "rm",
                "-f",
                &self.at("etc/hostname"),
                &self.at("etc/resolv.conf"),
            ]),
            run(&[
                "mkdir",
                "-p",
                &self.at("proc"),
                &self.at("dev"),
                &self.at(DEBS),
                &self.at(TREE),
                &self.at("srv/state/lists/partial"),
                &self.at("srv/cache/archives/partial"),
            ]),
            run(&["mount", "--rbind", root, root]),
            run(&["mount", "--rbind", "/proc", &self.at("proc")]),
            run(&["mount", "--rbind", "/dev", &self.at("dev")]),
            run(&["cp", "-R", &of(&work.join(TOOL_DEBS)), &self.at(DEBS)]),
            self.inside(&["dpkg", "-i", "--force-depends", "-R", "/srv/debs"]),
            self.inside(&["apt-get", "check"]),
            run(&["cp", "-R", &of(&self.tools.keys), &self.at(KEYS)]),
        ]);
        anew
    }

    /// Where this build holds the files of its sources under their names, and where a dated package file stays for every
    /// build of the pack, and for the next pack into the same folder: each is held to its sha256 whenever it is taken.
    fn held(&self) -> (PathBuf, PathBuf) {
        let held = match self.from {
            Source::Archive => self.tools.work.join(HELD),
            Source::Kept(folder) => folder.to_path_buf(),
        };
        (held, self.tools.work.join(ARCHIVE).join(self.date))
    }

    fn address(&self, feed: &Feed) -> Option<String> {
        matches!(self.from, Source::Archive).then(|| feed.url.clone())
    }

    fn mirror(&self, n: usize) -> PathBuf {
        self.root.join(MIRROR).join(n.to_string())
    }

    /// The line of each source as apt in the tool folder reads it. A dated or a kept index is past its `Valid-Until`;
    /// a repository's own is held to it. The lab's files, where the image takes any, are a source of their own with no
    /// signature: each file is held to the sum the device's declaration says before apt reads it.
    fn source_lines(&self) -> impl Iterator<Item = String> + '_ {
        let kept = matches!(self.from, Source::Kept(_));
        let lab = (!self.profile.package_file.is_empty())
            .then(|| format!("deb [trusted=yes] copy:///{LAB} ./"));
        (0..)
            .zip(&self.feeds)
            .map(move |(n, feed)| {
                let frozen = if feed.dated || kept {
                    "[check-valid-until=no] "
                } else {
                    ""
                };
                format!(
                    "deb {frozen}copy:///{MIRROR}/{n} {} {}",
                    feed.suite,
                    feed.components.join(" ")
                )
            })
            .chain(lab)
    }

    /// The indexes of every source, held to the archive's signature by apt, with the suites that take only named
    /// packages kept to them.
    fn signed_indexes(&self) -> Vec<InstallStep> {
        let (held, _) = self.held();
        let once = Deb.indexes(&self.tools.work).expect("deb keeps one");
        let mut steps = Vec::new();
        for (n, feed) in self.feeds.iter().enumerate() {
            for index in feed.indexes(n, self.arch) {
                steps.push(InstallStep::Get(Get {
                    url: self
                        .address(feed)
                        .map(|url| format!("{url}/{}", index.path)),
                    sha256: None,
                    held: held.join(&index.name),
                    once: feed.dated.then(|| once.join(&index.name)),
                    to: self.mirror(n).join(&index.path),
                }));
            }
        }
        if let Some(text) = preferences(&self.feeds) {
            steps.push(write(self.root.join(PREFERENCES), text));
        }
        steps.extend(self.given_source());
        let lines: String = self.source_lines().map(|line| line + "\n").collect();
        steps.push(write(self.root.join(APT_SOURCES), lines));
        steps.push(write(self.root.join(APT_STATUS), String::new()));
        steps.push(self.apt(&["update", "--error-on=any"]));
        steps
    }

    /// What mmdebstrap will install (the essential set, apt, the required set and the profile's packages, as its
    /// variant `minbase` chooses them), asked of apt before anything is installed: what no source has is named, all at
    /// once, and each file is got and held to the sha256 the signed index says.
    fn what_the_root_needs(&self) -> InstallStep {
        let suite = &self.profile.distro.release;
        let of_the_release = format!(
            "?narrow(?or(?archive(^{suite}$),?codename(^{suite}$)),?architecture({}),",
            self.arch
        );
        let essential = format!("{of_the_release}?essential)");
        let required = format!("{of_the_release}?and(?priority(required),?not(?essential)))");
        let InstallStep::Run(command) =
            self.apt(&["--yes", "--print-uris", "install", &essential, &required])
        else {
            unreachable!("apt is run")
        };
        let (held, once) = self.held();
        let lab = (!self.profile.package_file.is_empty()).then(|| Indexed {
            suite: "the lab's files".to_string(),
            print: vec!["cat".to_string(), self.at(&format!("{LAB}/{PACKAGES}"))],
            only: None,
        });
        let lab_place = (!self.profile.package_file.is_empty()).then(|| Place {
            prefix: format!("copy:/{LAB}/"),
            url: None,
            dir: self.root.join(LAB),
        });
        InstallStep::Needed {
            command,
            names: std::iter::once("apt".to_string())
                .chain(self.profile.distro.packages.iter().cloned())
                .collect(),
            indexes: self
                .feeds
                .iter()
                .enumerate()
                .map(|(n, feed)| self.indexed(n, feed))
                .chain(lab)
                .collect(),
            places: (0..)
                .zip(&self.feeds)
                .map(|(n, feed)| Place {
                    prefix: format!("copy:/{MIRROR}/{n}/"),
                    url: self.address(feed),
                    dir: self.mirror(n),
                })
                .chain(lab_place)
                .collect(),
            held,
            once,
            pins: self.profile.pinned.clone(),
            files: OfFiles {
                given: self.profile.package_file.clone(),
                not_named: self.profile.package_file_not_named.clone(),
            },
        }
    }

    /// The package indexes of the source at N, as apt took them.
    fn indexed(&self, n: usize, feed: &Feed) -> Indexed {
        let mut print = vec!["xz".to_string(), "-dc".to_string()];
        print.extend(
            feed.indexes(n, self.arch)
                .iter()
                .skip(1)
                .map(|i| self.mirror(n).join(&i.path).to_string_lossy().into_owned()),
        );
        Indexed {
            suite: feed.suite.clone(),
            print,
            only: (!feed.only.is_empty()).then(|| feed.only.to_vec()),
        }
    }

    /// The lab's files made a source (`InstallStep::GivenSource`) in the tool folder, where the image takes any.
    fn given_source(&self) -> Option<InstallStep> {
        let files = &self.profile.package_file;
        if files.is_empty() {
            return None;
        }
        let InstallStep::Run(print) = self.inside(&["dpkg-deb", "--field"]) else {
            unreachable!("a command in the tool folder is run")
        };
        Some(InstallStep::GivenSource(GivenSource {
            files: files.clone(),
            kept: match self.from {
                Source::Archive => None,
                Source::Kept(folder) => Some(folder.to_path_buf()),
            },
            print,
            dir: self.root.join(LAB),
            inside: format!("/{LAB}"),
            index: self.root.join(LAB).join(PACKAGES),
            held: self.held().0,
            arch: self.arch.to_string(),
            installer: self.tools.installer.clone(),
            scratch: self.root.join(LAB),
        }))
    }

    /// mmdebstrap, from the files got and no others, into the tree.
    fn install(&self) -> Vec<InstallStep> {
        let mut cmd: Vec<String> = [INSTALLER, "--mode=root", "--variant=minbase"]
            .map(String::from)
            .to_vec();
        // the keys apt trusts while mmdebstrap runs: this folder alone, never stored in the root (mmdebstrap(1) --keyring)
        cmd.push(format!("--keyring=/{KEYS}"));
        cmd.push(format!("--architectures={}", self.arch));
        if self.foreign {
            // the namespace's own binfmt registration runs the foreign programs; arch-test cannot see it (mmdebstrap(1))
            cmd.push("--skip=check/qemu".into());
        }
        cmd.push(format!(
            "--include={}",
            self.profile.distro.packages.join(",")
        ));
        if preferences(&self.feeds).is_some() {
            cmd.push(format!(
                "--setup-hook=upload /{PREFERENCES} /{ROOT_PREFERENCES}"
            ));
        }
        cmd.push(self.profile.distro.release.clone());
        cmd.push(format!("/{TREE}"));
        cmd.extend(self.source_lines());
        let args: Vec<&str> = cmd.iter().map(String::as_str).collect();
        vec![
            run(&[
                "mount",
                "--bind",
                &self.tree.to_string_lossy(),
                &self.at(TREE),
            ]),
            self.inside(&args),
        ]
    }

    /// The sources.list of the finished root, in place of the one mmdebstrap wrote, which names the build's folders:
    /// each source the build read, from the server a device reads it from; a repository of ours with its key beside it.
    fn the_roots_own_apt(&self) -> Vec<InstallStep> {
        let keys: Vec<&str> = self.feeds.iter().filter_map(|feed| feed.key).collect();
        let text = self
            .feeds
            .iter()
            .map(|feed| {
                let signed = feed
                    .key
                    .map(|key| format!("[signed-by=/{ROOT_KEYRINGS}/{key}] "))
                    .unwrap_or_default();
                format!(
                    "deb {signed}{} {} {}\n",
                    feed.server,
                    feed.suite,
                    feed.components.join(" ")
                )
            })
            .collect();
        let mut steps = vec![write(self.tree.join(ROOT_SOURCES), text)];
        let keyrings = self.tree.join(ROOT_KEYRINGS);
        if !keys.is_empty() {
            steps.push(run(&["mkdir", "-p", &keyrings.to_string_lossy()]));
        }
        steps.extend(keys.iter().map(|key| {
            run(&[
                "cp",
                &self.at(&format!("{KEYS}/{key}")),
                &keyrings.join(key).to_string_lossy(),
            ])
        }));
        steps
    }

    /// A command run inside the tool folder, in an environment that is the build's and not the host's.
    fn inside(&self, args: &[&str]) -> InstallStep {
        let epoch = format!("SOURCE_DATE_EPOCH={FILE_EPOCH}");
        let root = self.at("");
        let mut cmd = vec![
            "chroot",
            root.trim_end_matches('/'),
            "/usr/bin/env",
            "-i",
            "PATH=/usr/sbin:/usr/bin",
            "HOME=/root",
            "LC_ALL=C",
            "TZ=UTC",
            &epoch,
        ];
        cmd.extend(args);
        run(&cmd)
    }

    /// apt inside the tool folder, reading the build's sources, preferences and keys and no others, with an empty
    /// status: what it lists is a root from nothing.
    fn apt(&self, args: &[&str]) -> InstallStep {
        let arch = self.arch;
        let options = [
            format!("Dir::Etc::SourceList=/{APT_SOURCES}"),
            "Dir::Etc::SourceParts=/dev/null".to_string(),
            format!("Dir::Etc::Preferences=/{PREFERENCES}"),
            "Dir::Etc::PreferencesParts=/dev/null".to_string(),
            format!("Dir::Etc::TrustedParts=/{KEYS}/"),
            "Dir::State=/srv/state".to_string(),
            format!("Dir::State::Status=/{APT_STATUS}"),
            "Dir::Cache=/srv/cache".to_string(),
            format!("APT::Architecture={arch}"),
            format!("APT::Architectures={arch}"),
            "APT::Install-Recommends=0".to_string(),
            "Acquire::ForceHash=sha256".to_string(),
        ];
        let mut cmd = vec!["apt-get"];
        for option in &options {
            cmd.extend(["-o", option]);
        }
        cmd.extend(args);
        self.inside(&cmd)
    }
}

/// The apt preferences that keep each suite with `only` to those packages: everything of it forbidden, the named ones
/// taken from it first. Said by the suite's name and by its codename, whichever the profile's word is
/// (apt_preferences(5): `release a=` and `release n=`).
fn preferences(feeds: &[Feed]) -> Option<String> {
    let text: String = feeds
        .iter()
        .filter(|feed| !feed.only.is_empty())
        .flat_map(|feed| ["a", "n"].map(|by| (feed, by)))
        .map(|(feed, by)| {
            let release = format!("Pin: release {by}={}", feed.suite);
            format!(
                "Package: *\n{release}\nPin-Priority: -1\n\nPackage: {}\n{release}\nPin-Priority: 990\n\n",
                feed.only.join(" ")
            )
        })
        .collect();
    (!text.is_empty()).then_some(text)
}

fn run(words: &[&str]) -> InstallStep {
    InstallStep::Run(words.iter().map(|w| w.to_string()).collect())
}

fn write(path: PathBuf, text: String) -> InstallStep {
    InstallStep::Write { path, text }
}

/// One line of apt's list: `'URI' NAME SIZE SHA256:HEX`. NAME is the file as apt names it, with the version's epoch;
/// the address is the archive's, without it.
fn listed_file(line: &str, prefixes: &[String]) -> Result<Listed, String> {
    let refused = |why: &str| format!("apt's list: {why}: {line}");
    let words: Vec<&str> = line.split_whitespace().collect();
    let [address, name, _size, hash] = words[..] else {
        return Err(refused("not an address, a name, a size and a hash"));
    };
    let address = address.trim_matches('\'');
    let (place, path) = prefixes
        .iter()
        .enumerate()
        .find_map(|(n, prefix)| address.strip_prefix(prefix.as_str()).map(|rest| (n, rest)))
        .ok_or_else(|| refused("a file of no source the build gave"))?;
    let path = unescaped(path).ok_or_else(|| refused("an address that does not read"))?;
    let sha256 = hash
        .strip_prefix("SHA256:")
        .filter(|sum| sum.len() == 64)
        .ok_or_else(|| refused("no sha256"))?;
    let name = unescaped(name).ok_or_else(|| refused("a name that does not read"))?;
    let parts: Vec<&str> = name.trim_end_matches(".deb").split('_').collect();
    let [package, version, _arch] = parts[..] else {
        return Err(refused("not NAME_VERSION_ARCH.deb"));
    };
    if !crate::root_links::plain(&path) {
        return Err(refused("a path that leaves the source"));
    }
    Ok(Listed {
        place,
        path,
        package: PackageVersion {
            name: package.to_string(),
            version: version.to_string(),
        },
        sha256: sha256.to_string(),
    })
}

/// TEXT with each `%XX` as the byte it stands for.
fn unescaped(text: &str) -> Option<String> {
    let mut parts = text.split('%');
    let mut bytes = parts.next().unwrap_or_default().as_bytes().to_vec();
    for part in parts {
        bytes.push(u8::from_str_radix(part.get(..2)?, 16).ok()?);
        bytes.extend(part.get(2..)?.as_bytes());
    }
    String::from_utf8(bytes).ok()
}

/// What dpkg's status says of a package that is unpacked and configured (dpkg(1), "Package states": `installed`), the
/// last word of its `Status:` line (want, error flag, state). A package whose triggers still wait (`triggers-pending`,
/// `triggers-awaited`) is not counted: a built root is one whose install ran to its end.
const STATE_INSTALLED: &str = "installed";

/// The name and version of one stanza's package (its `Package:` and `Version:` fields, deb-control(5)), when its state
/// is installed: a package removed with its configuration kept (`config-files`) or left half way (`unpacked`,
/// `half-configured`) is in the file and not in the root.
fn installed_package(stanza: &str) -> Option<Result<(String, String), String>> {
    let field = |name: &str| {
        stanza
            .lines()
            .find_map(|l| l.strip_prefix(name)?.strip_prefix(':'))
            .map(str::trim)
    };
    let state = field("Status")?.split_whitespace().last()?;
    if state != STATE_INSTALLED {
        return None;
    }
    let name = field("Package")?;
    Some(match field("Version") {
        Some(version) => Ok((name.to_string(), version.to_string())),
        None => Err(format!(
            "package {name} is installed and has no Version field"
        )),
    })
}

/// A file name leaves out the version's epoch (`1:10.0` is `10.0`): the deb policy, 5.6.12.
fn without_epoch(version: &str) -> &str {
    version.split_once(':').map_or(version, |(_, rest)| rest)
}

/// The last part of a path below an archive: the file's name.
fn file_of(path: &str) -> &str {
    path.rsplit_once('/').map_or(path, |(_, file)| file)
}

/// The pool folder of a source package: its first letter, or `lib` and the next for a lib* source (the deb repository
/// format, "pool").
fn pool_prefix(source: &str) -> &str {
    let cut = if source.starts_with("lib") && source.len() > 3 {
        4
    } else {
        1
    };
    source.get(..cut).unwrap_or(source)
}

/// One pinned package of the pool below MIRROR, for the machine kind ARCH (`all` for a package that is the same on
/// every one).
#[allow(clippy::too_many_arguments)]
fn pool_fetch(
    profile: &Profile,
    mirror: &str,
    package: &str,
    repository: &str,
    source: Option<&str>,
    arch: &str,
    into: &str,
    only: Option<&str>,
) -> Result<Fetch, String> {
    let pin = profile.pinned(package)?;
    let file = format!("{package}_{}_{arch}.deb", without_epoch(&pin.version));
    let source = source.unwrap_or(package);
    Ok(Fetch {
        url: format!(
            "{mirror}/pool/{repository}/{}/{source}/{file}",
            pool_prefix(source)
        ),
        sha256: pin.sha256.clone(),
        kept: pin.kept.clone(),
        package: package.to_string(),
        file,
        into: into.to_string(),
        archive: Archive::Deb,
        only: only.map(String::from),
    })
}
