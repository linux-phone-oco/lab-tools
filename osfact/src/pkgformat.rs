//! The package-format interface: what a format must say for osfact to make a root tree from a profile without
//! root. A format is a name in a profile (`format = "apk"`); its adapter lives in its own module (`apk`), so a
//! second format (deb) is one more adapter and one more line in `for_format`, and nothing else changes.

use crate::distro::Profile;
use crate::package_file::{GivenPackage, PackageName};
use crate::pinned::PackageVersion;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

/// Under WORK, where the emulator's package is unpacked.
pub const EMULATOR_DIR: &str = "emulator";

/// Every file's time, so a root is the same twice (2026-01-01 UTC), and the time the packages' scripts are told.
pub const FILE_EPOCH: &str = "1767225600";

/// How a download is unpacked into its folder.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Archive {
    /// A gzip tar (an apk).
    TarGz,
    /// An ar archive whose data.tar.xz holds the files (a deb, deb(5)).
    Deb,
    /// Left as it is, a copy in its folder: the format's own steps read it.
    Copy,
}

/// One download the format's tools come from: a pinned file, unpacked into `WORK/into`.
pub struct Fetch {
    pub package: String,
    pub file: String,
    pub url: String,
    pub sha256: String,
    /// Our kept copy of the exact file, tried when `url` no longer has it.
    pub kept: Option<String>,
    pub into: String,
    pub archive: Archive,
    /// The one file of the download wanted (path inside it), when the rest is not: a deb only; None unpacks all.
    pub only: Option<String>,
}

/// The tools a root tree is made with, once their downloads are unpacked under WORK.
pub struct Tools {
    pub installer: PathBuf,
    pub keys: PathBuf,
    pub work: PathBuf,
}

/// One step of an install into a tree.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InstallStep {
    /// A command (program first) of the format's tool.
    Run(Vec<String>),
    /// A file of the format's own, written whole before the next command reads it.
    Write { path: PathBuf, text: String },
    /// Files put end to end into one.
    Join { parts: Vec<PathBuf>, into: PathBuf },
    /// A command whose output is checked: each line of it that starts with `field` says one of `allowed`.
    Only {
        command: Vec<String>,
        field: &'static str,
        allowed: Vec<String>,
    },
    /// One file of the source, got where the install reads it.
    Get(Get),
    /// What the install needs, asked before anything is installed: each of `names` some source gives (`indexes`), and
    /// `command` with those names lists the files to install (`PackageFormat::listed`); all that is missing is said at
    /// once. The files listed are held to `pins` when there are any, and to what `files` says of the lab's; then each is
    /// got, into `held` under its name, and into its place.
    Needed {
        command: Vec<String>,
        names: Vec<String>,
        indexes: Vec<Indexed>,
        places: Vec<Place>,
        held: PathBuf,
        once: PathBuf,
        pins: Vec<PackageVersion>,
        files: OfFiles,
    },
    /// The packages that are files of the lab, made a source the install reads.
    GivenSource(GivenSource),
    /// Refused when `command` with `name` after it lists a package: a source of the root carries the name, or a
    /// package that provides it, so it could stand in the lab's place. It ends with 1 and says nothing where none does.
    NotCarried {
        command: Vec<String>,
        name: PackageName,
    },
    /// After the install: each of `names` holds in the root's `database` the version and the checksum the lab's index
    /// (`index` prints it) gives it, and `add` with `NAME=VERSION` of each holds it there; none of `not_named`, given a
    /// file that no part names, is installed.
    HoldGiven {
        add: Vec<String>,
        index: Vec<String>,
        database: PathBuf,
        names: Vec<PackageName>,
        not_named: Vec<PackageName>,
    },
}

/// What `[package_files]` says of the packages an install lists.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct OfFiles {
    /// Each is listed from its file.
    pub given: Vec<GivenPackage>,
    /// Given a file that no part names: none of these is listed.
    pub not_named: Vec<PackageName>,
}

/// The source of the lab's files: each file is the lab's (`GivenPackage::file`) or, in a build from a kept folder, the
/// folder's of the same sum. It is held to that sum, asked what it is (`print` with its path as the tool folder names it,
/// below `inside`), put into `dir` under the name `PackageFormat::file_stanza` gives it, and into `held`, where the files
/// of the root's sources are; then the index of them all is made at `index` by the format's steps
/// (`PackageFormat::given_index`), which keep what they make for that alone in `scratch`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GivenSource {
    pub files: Vec<GivenPackage>,
    pub kept: Option<PathBuf>,
    pub print: Vec<String>,
    pub dir: PathBuf,
    pub inside: String,
    pub index: PathBuf,
    pub held: PathBuf,
    /// The format's word for the root's machine kind.
    pub arch: String,
    /// The format's tool, for the steps that make the index.
    pub installer: PathBuf,
    /// A folder that is removed when a step that makes the index fails.
    pub scratch: PathBuf,
}

/// The package indexes of one source.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Indexed {
    pub suite: String,
    /// The command that prints them, unpacked.
    pub print: Vec<String>,
    /// The names it gives, where it gives only some.
    pub only: Option<Vec<String>>,
}

/// One file of a source: had from `held` if it is there, from `once` if a fetch of the pack left it there, else from
/// `url`; held to `sha256` when the source's signed index says one; then copied to `to`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Get {
    /// None where the source is a kept folder: nothing is fetched.
    pub url: Option<String>,
    pub sha256: Option<String>,
    pub held: PathBuf,
    /// Where a file that never changes under its address stays for every build of the pack.
    pub once: Option<PathBuf>,
    pub to: PathBuf,
}

/// One source an install reads, as the listing command spells its files.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Place {
    /// How the listing's addresses of this source start.
    pub prefix: String,
    /// The address the files are fetched below; none where the source is a kept folder.
    pub url: Option<String>,
    /// The folder the install reads them from.
    pub dir: PathBuf,
}

/// One package file an install needs, as the format's tool listed it from the signed indexes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Listed {
    /// The place it is in (its index in the `places` given).
    pub place: usize,
    /// Its path below that place.
    pub path: String,
    pub package: PackageVersion,
    pub sha256: String,
}

/// What a root's packages are installed from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source<'a> {
    /// The profile's repositories.
    Archive,
    /// A source the format made of kept package files (`KeptPackages::source`), and nothing else.
    Kept(&'a Path),
}

/// How a format keeps the package files a root was installed from, and installs from kept ones.
pub trait KeptPackages {
    /// The names of the files a kept folder of a root of ARCH holding PACKAGES holds; PRESENT are the names one holds
    /// now, where a package file's name says more than its package and version.
    fn files(
        &self,
        profile: &Profile,
        arch: &str,
        packages: &[PackageVersion],
        present: &BTreeSet<String>,
    ) -> BTreeSet<String>;
    /// Under SOURCE, the folder the files of a source for a root of ARCH lie in.
    fn files_dir(&self, source: &Path, arch: &str) -> PathBuf;
    /// The steps, in order, that make a source to install from of FILES, already in `files_dir`: each is taken only
    /// when a key TOOLS trusts signed it and it is of ARCH or of every architecture.
    fn source(
        &self,
        files: &[PathBuf],
        tools: &Tools,
        source: &Path,
        arch: &str,
    ) -> Vec<InstallStep>;
    /// Where a root's files come from once it is made, WORK being the build's folder.
    fn after_build(&self, work: &Path) -> AfterBuild<'_>;
    /// Where the lab's files lie once a build made their source, where the format's kept source and its fetch after a
    /// build take only what a repository vouches for: the lab's files are then their own source's, and are kept from
    /// here. None where the builds' own folder holds them with the rest.
    fn lab_files_held(&self, _work: &Path) -> Option<PathBuf> {
        None
    }
    /// The list that names the files of the format's tool folder, kept beside them; none where the tools need none.
    fn tool_list(&self, _profile: &Profile) -> Option<Result<String, String>> {
        None
    }
    /// Each way the tool folder a kept LIST names differs from the one the profile pins.
    fn tool_differences(&self, _profile: &Profile, _list: &str) -> Result<Vec<String>, String> {
        Ok(Vec::new())
    }
    /// The tool folder a kept list names, in place of the profile's: asked only where a person said so.
    fn use_tool_list(&self, _profile: &mut Profile, _list: &str) -> Result<(), String> {
        Ok(())
    }
}

/// Where the files of a made root are had from, to be kept.
pub enum AfterBuild<'a> {
    /// The builds installed from the files in this folder, each held to the sha256 its signed index says before
    /// anything read it: those are kept, and nothing is fetched after.
    Held(PathBuf),
    /// The install keeps none: they are fetched from the repositories and held to the root's record.
    Fetch(&'a dyn FetchKept),
}

/// The files of a made root fetched after it, and held to what it records.
pub trait FetchKept {
    /// The command that fetches from the profile's repositories the file of each of VERSIONS, at that version, into the
    /// empty folder INTO; ROOT is an empty folder it takes for the system it runs for. It may end well having fetched
    /// nothing: the files in INTO say what it did.
    fn fetch(
        &self,
        profile: &Profile,
        tools: &Tools,
        versions: &[PackageVersion],
        arch: &str,
        root: &Path,
        into: &Path,
    ) -> Vec<String>;
    /// The steps that hold each of FILES whole to a key TOOLS trusts and write their index to INDEX, and the command
    /// that prints it.
    fn index(
        &self,
        files: &[PathBuf],
        tools: &Tools,
        index: &Path,
    ) -> (Vec<InstallStep>, Vec<String>);
    /// Each package TEXT (a root's database, or such an index) names, with the checksum that vouches for its file.
    fn checksums(&self, text: &str) -> Result<BTreeMap<String, String>, String>;
}

pub trait PackageFormat {
    /// The downloads (each must be pinned in the profile), for a host of the given machine kind: the format's tools and
    /// keys, and, when the root is for another machine kind (TARGET_ARCH), the profile's emulator for it.
    fn fetches(
        &self,
        profile: &Profile,
        host_arch: &str,
        target_arch: &str,
    ) -> Result<Vec<Fetch>, String>;
    /// Where the tools are after the downloads were unpacked under WORK.
    fn tools(&self, work: &Path) -> Tools;
    /// The steps, in order, that install the profile's packages into an empty TREE from FROM, scripts included:
    /// each command is run as the root of a user namespace of the build (rootfs.rs), with the emulator registered when the arch
    /// differs. A profile with pinned versions installs those and no other, and leaves the tree the unpinned install of
    /// the same versions leaves; a format that cannot yet is refused, never installed unpinned. A kept source is the
    /// only place its packages are taken from.
    fn root_tree(
        &self,
        profile: &Profile,
        tools: &Tools,
        tree: &Path,
        arch: &str,
        from: Source,
    ) -> Result<Vec<InstallStep>, String>;
    /// How the format keeps a root's package files and installs from them, or why it cannot yet.
    fn kept(&self) -> Result<&dyn KeptPackages, String>;
    /// Files the install leaves that name the build, not the system: removed from the tree, relative to it.
    fn build_records(&self) -> &'static [&'static str];
    /// What a person is told of a root of this profile that the profile leaves out.
    fn warnings(&self, _profile: &Profile) -> Vec<String> {
        Vec::new()
    }
    /// Folders under WORK an install leaves with files of the build's other ids: removed in the build's namespace once
    /// the root is taken.
    fn build_folders(&self, _work: &Path) -> Vec<PathBuf> {
        Vec::new()
    }
    /// The folder under WORK where the indexes one run fetched stay for its builds, where the format keeps one. No sum
    /// is known of them before the format's tool reads them, so a run never uses an earlier one's.
    fn indexes(&self, _work: &Path) -> Option<PathBuf> {
        None
    }
    /// The package files the TEXT of a listing names (`InstallStep::Needed`), PREFIXES being how each place's
    /// addresses start.
    fn listed(&self, _text: &str, _prefixes: &[String]) -> Result<Vec<Listed>, String> {
        Err("this package format lists no files before an install".into())
    }
    /// Where a root keeps the format's record of what is installed in it, relative to the root.
    fn database(&self) -> &'static str;
    /// Each package that record's TEXT says is installed, with its version.
    /// A record that names a package without its version, or one name twice, is refused: nothing is left out.
    fn installed_versions(&self, text: &str) -> Result<BTreeMap<String, String>, String>;
    /// The names that record's TEXT says the root has: the packages installed, and where the format's own tool counts
    /// them as had, the names they provide.
    fn installed(&self, text: &str) -> Result<BTreeSet<String>, String> {
        Ok(self.installed_versions(text)?.into_keys().collect())
    }
    /// Every name the TEXT of one unpacked repository index of the format holds: each package and each name a package
    /// provides, without versions. A stanza that names no package is refused: the text is not an index.
    fn index_names(&self, text: &str) -> Result<BTreeSet<String>, String>;
    /// Whether the format installs a package from a file of the lab (`[package_files]`): else NAME is refused.
    fn takes_package_files(&self, name: &str) -> Result<(), String> {
        Err(format!(
            "package {name}: [package_files] gives it as a file, and this package format installs none yet"
        ))
    }
    /// Each of `names` as the format's tool takes it to hold that package at the version the lab's `index` gives it,
    /// refused where the root's `database` holds another package of the name than the lab's.
    fn held_names(
        &self,
        _index: &str,
        _database: &str,
        _names: &[PackageName],
    ) -> Result<Vec<String>, String> {
        Err("this package format holds no name at a version after an install".into())
    }
    /// The steps that make the index of a source of the lab's files once each is served: `files`, each with the entry
    /// `file_stanza` made of it, in that order.
    fn given_index(
        &self,
        source: &GivenSource,
        _files: &[PathBuf],
        entries: &[String],
    ) -> Vec<InstallStep> {
        vec![InstallStep::Write {
            path: source.index.clone(),
            text: entries.join("\n"),
        }]
    }
    /// The name a source serves the file of package NAME under and its entry in that source's index, of what the file
    /// says of itself (CONTROL), its SIZE and SHA256, in a root of ARCH (the format's own word): refused when the file is
    /// another package's or of another machine kind.
    fn file_stanza(
        &self,
        name: &str,
        _control: &str,
        _arch: &str,
        _size: u64,
        _sha256: &str,
    ) -> Result<(String, String), String> {
        Err(format!(
            "package {name}: this package format writes no index entry of a file"
        ))
    }
}

/// The names the indexes of a distribution's repositories hold, read from the files given: what `osfact check --index`
/// asks before any build. It holds what its files hold and no more: a repository whose index is not given holds
/// nothing here.
#[derive(Debug)]
pub struct Index {
    files: Vec<String>,
    names: BTreeSet<String>,
}

impl Index {
    /// Reads each of FILES as an unpacked index of FORMAT (deb: a `Packages`; apk: the `APKINDEX` inside
    /// APKINDEX.tar.gz). A file that does not read, is not text or holds no package is refused naming it.
    pub fn read(format: &dyn PackageFormat, files: &[PathBuf]) -> Result<Index, String> {
        let mut index = Index {
            files: Vec::new(),
            names: BTreeSet::new(),
        };
        for file in files {
            let at = file.display();
            let text = std::fs::read_to_string(file)
                .map_err(|e| format!("{at}: {e} (an index is given unpacked, as text)"))?;
            let names = format
                .index_names(&text)
                .map_err(|e| format!("{at}: not a package index: {e}"))?;
            if names.is_empty() {
                return Err(format!("{at}: not a package index: it holds no package"));
            }
            index.names.extend(names);
            index.files.push(at.to_string());
        }
        Ok(index)
    }

    /// The index with NAMES held as well: packages given from elsewhere than a repository.
    pub fn and_holds(mut self, names: Vec<String>) -> Index {
        self.names.extend(names);
        self
    }

    /// Whether a package of this name, or one that provides it, is in the files read. A name several packages provide
    /// and none carries is held here, though the format's tool may ask which one is meant: check says a name exists,
    /// the build says whether it installs.
    pub fn holds(&self, name: &str) -> bool {
        self.names.contains(name)
    }

    /// The files read, as a refusal names them.
    pub fn files(&self) -> String {
        self.files.join(", ")
    }
}

/// The stanzas of an index or database text: its paragraphs, the empty ones left out.
pub fn stanzas(text: &str) -> impl Iterator<Item = &str> {
    text.split("\n\n").filter(|s| !s.trim().is_empty())
}

/// The packages of a record, each name once: a name met twice is refused naming it.
pub fn each_once(
    found: impl Iterator<Item = Result<(String, String), String>>,
) -> Result<BTreeMap<String, String>, String> {
    let mut versions = BTreeMap::new();
    for package in found {
        let (name, version) = package?;
        if let Some(other) = versions.insert(name.clone(), version.clone()) {
            return Err(format!(
                "package {name} is installed twice ({other} and {version})"
            ));
        }
    }
    Ok(versions)
}

pub fn for_format(format: &str) -> Result<Box<dyn PackageFormat>, String> {
    match format {
        "apk" => Ok(Box::new(crate::apk::Apk)),
        "deb" => Ok(Box::new(crate::deb::Deb)),
        other => Err(format!(
            "osfact knows no package format '{other}' (known: apk, deb)"
        )),
    }
}
