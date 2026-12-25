//! A distro profile: the data that says which package format a base uses, where its packages are and which ones
//! the image holds. osfact's code names a format (`apk`), never a distro: the distro is this file.

use crate::root_links::{Enable, File, LinkList};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Deserialize, Serialize, Debug, Clone, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Profile {
    /// Services that must not start, by the name the init knows each by, from the parts' `services_off`: written by a
    /// pack into the composed distribution, never kept in a distribution's own file.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub service_off: Vec<String>,
    pub distro: Distro,
    /// The distribution's own base services by runlevel (`sysinit = ["udev"]`): each becomes the link its init's tool
    /// would make, as `[[enable]]` says by hand. A part's services go to the `default` level.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub services: BTreeMap<String, Vec<String>>,
    /// The distribution's own words for what a part names neutrally. A name with no entry is its own name here.
    #[serde(default, skip_serializing_if = "Names::is_empty")]
    pub names: Names,
    /// Downloads the format's tools come from, each checked by its sha256 before it is unpacked.
    #[serde(default)]
    pub pin: Vec<Pin>,
    /// Lists of paths a package ships that its install script would link, which a root built without running scripts
    /// must link itself.
    #[serde(default)]
    pub link_list: Vec<LinkList>,
    /// Links that switch services on (the ones their init system's tool would make, which a script-less install does not).
    #[serde(default)]
    pub enable: Vec<Enable>,
    /// Files the root needs that no package ships, written after the install (the boot reads them).
    #[serde(default)]
    pub file: Vec<File>,
    /// The user-mode emulators that run the scripts of a root for another machine kind, one per machine kind.
    #[serde(default)]
    pub emulator: Vec<Emulator>,
    /// More package repositories of ours, each with the public key its index is signed with: given to the package tool
    /// after the distribution's own repositories, the key added to the keys it trusts.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub repository: Vec<Repository>,
    /// What the distribution's package format says that a program writing packages for it needs: osfact reads it and
    /// passes the strings on, so a new distribution is a file, not a code change (decision
    /// 2026-12-01-osfact-package-format-differences-are-data).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub package: Option<Package>,
    /// The exact version of every package the root holds, from the packages file of an earlier pack (`pack now --pins`):
    /// the root build installs these versions and no other. Written by the pack into the composed distribution, never
    /// kept in a distribution's own file.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pinned: Vec<crate::pinned::PackageVersion>,
    /// The packages installed from files of the lab, as the device's `[package_files]` gives them: written by the pack
    /// into the composed distribution, never kept in a distribution's own file.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub package_file: Vec<crate::package_file::GivenPackage>,
    /// The packages `[package_files]` gives a file for that no part and no list names: an install that would take one
    /// from a repository is refused. Written by the pack beside `package_file`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub package_file_not_named: Vec<crate::package_file::PackageName>,
    /// deb: the archive as it stood at one date, which a root is built from and pinned to.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub snapshot: Option<Snapshot>,
    /// deb: the small system the package tool runs in, so the host needs none of the distribution's tools.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tools: Option<ToolFolder>,
    /// deb: the release's other suites, taken whole beside it (its updates, its security fixes): by the build at the
    /// snapshot's date, and by the finished root's apt.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub release_suite: Vec<ReleaseSuite>,
    /// deb: other suites of the same archive, each taken for the packages it names and no other.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub from_suite: Vec<FromSuite>,
}

/// `[[release_suite]]`: a suite of the release itself, `RELEASE-SUFFIX`, with the release's components. It names a
/// suffix only, so it can name no other release.
#[derive(Deserialize, Serialize, Debug, Clone, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ReleaseSuite {
    /// What follows the release and its hyphen (`updates`, `security`).
    pub suffix: String,
    /// The real server a root's own sources name for it, where it is not `[distro] mirror`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mirror: Option<String>,
    /// The service that keeps every state of its archive (https), where it is not `[snapshot] url`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub snapshot: Option<String>,
}

/// `[[from_suite]]`: another suite of the distribution's own archive, at the same date. Everything in it is forbidden
/// but the names in `only`, at the build and on the device, so a dependency only it can meet stops the build.
#[derive(Deserialize, Serialize, Debug, Clone, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FromSuite {
    /// Its name, best its codename: a codename stays on one release, a name like `testing` moves to the next.
    pub suite: String,
    pub components: Vec<String>,
    #[schemars(with = "Vec<String>", length(min = 1))]
    pub only: Only,
}

/// The names a suite gives, at least one: a suite cannot be taken whole this way.
#[derive(Deserialize, Serialize, Debug, Clone)]
#[serde(try_from = "Vec<String>", into = "Vec<String>")]
pub struct Only(Vec<String>);

impl Only {
    pub fn names(&self) -> &[String] {
        &self.0
    }
}

impl TryFrom<Vec<String>> for Only {
    type Error = &'static str;
    fn try_from(names: Vec<String>) -> Result<Only, Self::Error> {
        if names.is_empty() {
            return Err("only names at least one package");
        }
        Ok(Only(names))
    }
}

impl From<Only> for Vec<String> {
    fn from(only: Only) -> Vec<String> {
        only.0
    }
}

/// `[snapshot]`: the distribution's archive as it was at one moment.
#[derive(Deserialize, Serialize, Debug, Clone, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Snapshot {
    /// The service that keeps every state of the archive (https): below it, one folder for each date.
    pub url: String,
    /// The date the root's packages are taken at (`YYYYMMDDTHHMMSSZ`): the one place it is said. A pack given the
    /// packages file of an earlier one takes that file's date.
    pub date: String,
}

impl Snapshot {
    /// The archive as it was at the date: what `dists/` and `pool/` are below.
    pub fn archive(&self) -> String {
        format!("{}/{}", self.url, self.date)
    }
}

/// `[tools]`: a base system and the packages added to it, each file pinned by its sha256.
#[derive(Deserialize, Serialize, Debug, Clone, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ToolFolder {
    /// The machine kind the tool folder's programs run on (the host's, as `--arch` spells one).
    pub arch: String,
    /// The archive the tool packages, the keys package and the emulator are fetched from (https): a dated one, so the
    /// pinned files stay there. Its date is this list's, not the root's.
    pub mirror: String,
    pub base: ToolBase,
    /// The packages added to the base, one a line.
    pub packages: Vec<ToolFile>,
}

/// The base system of a tool folder, a gzip tar of its tree.
#[derive(Deserialize, Serialize, Debug, Clone, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ToolBase {
    pub url: String,
    pub sha256: String,
}

/// One package file added to the base.
#[derive(Deserialize, Serialize, Debug, Clone, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ToolFile {
    /// Its path below the tools' mirror, as the archive's index says it (`Filename:`): the name in it holds the
    /// package and its version (`pool/.../NAME_VERSION_ARCH.deb`).
    pub file: String,
    pub sha256: String,
}

impl ToolFolder {
    /// Refuses an address that is not https, a path that is none below the mirror and a sum that is no sha256.
    pub(crate) fn check(&self) -> Result<(), String> {
        for url in [&self.mirror, &self.base.url] {
            if !url.starts_with("https://") {
                return Err(format!("[tools] {url} is not https"));
            }
        }
        for file in &self.packages {
            if !crate::root_links::plain(&file.file) {
                return Err(format!(
                    "[tools] {:?} is not a path below the mirror",
                    file.file
                ));
            }
        }
        let sums =
            std::iter::once(&self.base.sha256).chain(self.packages.iter().map(|f| &f.sha256));
        for sum in sums {
            let hex = |c| matches!(c, '0'..='9' | 'a'..='f');
            if sum.len() != 64 || !sum.chars().all(hex) {
                return Err(format!("[tools] {sum:?} is not a sha256"));
            }
        }
        Ok(())
    }
}

/// `[package]`: the per-format words of the distribution's packages.
#[derive(Deserialize, Serialize, Debug, Clone, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Package {
    /// The key the packaging tool (nfpm) knows the format by: its own word, which `[distro].format` (the name of the
    /// adapter osfact has) need not be.
    pub packager: String,
    /// How a dependency with a version bound is written in this format.
    #[serde(default)]
    pub dependency: DependencyForm,
    /// The packages (this format's names) whose tools write a phone's boot image: what the boot glue depends on.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub bootimg_tools: Vec<String>,
    /// The distribution's target in an exported source tree (its Makefile's `install-TARGET`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub export: Option<ExportTarget>,
    /// The release the format's files carry (apk: `0`), said to nfpm and named by `{release}` in `file_name`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub release: Option<String>,
    /// The file a package is written to, a template of `{name}`, `{version}`, `{release}` and `{arch}` (the form each
    /// format's tools expect: `{name}_{version}_{arch}.deb`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file_name: Option<String>,
    /// How the format spells the architecture `{arch}` stands for.
    #[serde(default)]
    pub arch: ArchWords,
    /// The tool that builds the initramfs, and so how the modules a phone needs are added to it ([`InitramfsTool`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub initramfs: Option<Initramfs>,
    /// How a new kernel makes the phone's boot image: the mechanism that calls the script ([`BootTriggerKind`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub boot_trigger: Option<BootTrigger>,
    /// How the phone's vendor firmware reaches the kernel ([`FirmwareKind`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub firmware: Option<Firmware>,
    /// How a package script knows it runs on a first install, not an upgrade ([`FirstInstall`]); absent is `always`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first_install: Option<FirstInstall>,
}

/// `[package.initramfs]`: the tool that builds the initramfs.
#[derive(Deserialize, Serialize, Debug, Clone, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Initramfs {
    pub tool: InitramfsTool,
}

/// The initramfs tools osfact knows how to give a module list (each form is implemented once, in `mechanism`).
#[derive(Deserialize, Serialize, Debug, Clone, Copy, PartialEq, Eq, schemars::JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum InitramfsTool {
    /// a features.d file of globs and a scriptlet that lists the feature in mkinitfs.conf
    Mkinitfs,
    /// `add_drivers+=` in a dracut.conf.d file
    Dracut,
    /// `MODULES+=()` in a mkinitcpio.conf.d file
    Mkinitcpio,
    /// a hook script calling `manual_add_modules`
    InitramfsTools,
}

/// `[package.boot_trigger]`: what runs the script that writes the boot image after a kernel is installed.
#[derive(Deserialize, Serialize, Debug, Clone, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BootTrigger {
    pub kind: BootTriggerKind,
}

/// The mechanisms that run a script after a kernel is installed.
#[derive(Deserialize, Serialize, Debug, Clone, Copy, PartialEq, Eq, schemars::JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum BootTriggerKind {
    /// a script in /etc/kernel-hooks.d (the package format has no trigger of its own to write)
    KernelHooks,
    /// a kernel-install(8) plugin
    KernelInstall,
    /// a libalpm hook
    LibalpmHook,
}

/// `[package.firmware]`: how the vendor firmware reaches the kernel's loader.
#[derive(Deserialize, Serialize, Debug, Clone, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Firmware {
    pub kind: FirmwareKind,
}

/// The ways the firmware of a phone is made available.
#[derive(Deserialize, Serialize, Debug, Clone, Copy, PartialEq, Eq, schemars::JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum FirmwareKind {
    /// an extractor's entry (droid-juicer) tells what to copy out of the phone's partitions
    Extract,
    /// a service of the init links the files from the partitions mounted read-only
    Service,
}

/// How a package script tells a first install from an upgrade (what the format's package manager passes it).
#[derive(Deserialize, Serialize, Debug, Clone, Copy, PartialEq, Eq, schemars::JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum FirstInstall {
    /// every run counts as the first
    Always,
    /// the second argument, the old version, is empty
    OldVersionEmpty,
    /// the first argument, the count of installed instances, is 1
    InstallCountOne,
}

/// `[package.arch]`: the format's words for an architecture. nfpm's `arm64` is the one osfact is given.
#[derive(Deserialize, Serialize, Debug, Clone, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ArchWords {
    /// The word of a package that is for no one architecture (`all`, `noarch`, `any`: each format its own).
    #[serde(default = "ArchWords::independent_word")]
    pub independent: String,
    /// An architecture (as nfpm says it) the format spells another way (`arm64 = "aarch64"`); the others stay.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub names: BTreeMap<String, String>,
}

impl ArchWords {
    fn independent_word() -> String {
        "all".to_string()
    }
}

impl Default for ArchWords {
    fn default() -> Self {
        ArchWords {
            independent: Self::independent_word(),
            names: BTreeMap::new(),
        }
    }
}

/// How a version bound is written: a form with `{name}`, `{op}` and `{version}`, and the operators it spells otherwise.
#[derive(Deserialize, Serialize, Debug, Clone, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DependencyForm {
    /// The bound as the format writes it (`{name}{op}{version}`, `{name} ({op} {version})`): all three are named.
    #[serde(default = "DependencyForm::plain")]
    pub form: String,
    /// An operator (`<`, `>`, `<=`, `>=`, `=`) the format spells another way (`"<" = "<<"`); the others stay.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub operators: BTreeMap<String, String>,
}

impl DependencyForm {
    fn plain() -> String {
        "{name}{op}{version}".to_string()
    }
}

impl Default for DependencyForm {
    fn default() -> Self {
        DependencyForm {
            form: Self::plain(),
            operators: BTreeMap::new(),
        }
    }
}

/// One piece of a `file_name` form: text as written, or one of the words in braces.
#[derive(Debug, PartialEq)]
enum FormPart {
    Lit(String),
    Word(&'static str),
}

/// A form read once, left to right, so a value put in for a word is never read as a word again.
fn form_parts(form: &str) -> Result<Vec<FormPart>, String> {
    const WORDS: [&str; 4] = ["name", "version", "release", "arch"];
    let mut parts = Vec::new();
    let mut rest = form;
    while !rest.is_empty() {
        let stop = rest.find(['{', '}']).unwrap_or(rest.len());
        if stop > 0 {
            parts.push(FormPart::Lit(rest[..stop].to_string()));
            rest = &rest[stop..];
            continue;
        }
        let Some(close) = rest.find('}').filter(|_| rest.starts_with('{')) else {
            return Err(format!(
                "[package] file_name {form:?} has a brace that is not a {{word}}"
            ));
        };
        let word = &rest[1..close];
        let known = WORDS.iter().find(|w| **w == word).ok_or_else(|| {
            format!("[package] file_name {form:?} names {{{word}}}, not one of {{name}} {{version}} {{release}} {{arch}}")
        })?;
        parts.push(FormPart::Word(known));
        rest = &rest[close + 1..];
    }
    Ok(parts)
}

/// `[package.export]`: where the distribution's files go in an exported tree.
#[derive(Deserialize, Serialize, Debug, Clone, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ExportTarget {
    /// The Makefile's target name (`install-TARGET`).
    pub target: String,
    /// The folder of the distribution's extra files in the exported tree.
    pub folder: String,
}

impl Package {
    /// What the table must say before any build: a dependency form that names the name, the operator and the version,
    /// operators that are ones a bound can have, and words that are one name (the export folder goes into a path).
    pub fn check(&self) -> Result<(), String> {
        let missing: Vec<&str> = ["{name}", "{op}", "{version}"]
            .into_iter()
            .filter(|p| !self.dependency.form.contains(p))
            .collect();
        if !missing.is_empty() {
            return Err(format!(
                "[package.dependency] form {:?} does not name {}",
                self.dependency.form,
                missing.join(", ")
            ));
        }
        if let Some(op) = self
            .dependency
            .operators
            .keys()
            .find(|k| !["<", ">", "<=", ">=", "="].contains(&k.as_str()))
        {
            return Err(format!(
                "[package.dependency.operators] {op:?} is not an operator of a bound (< > <= >= =)"
            ));
        }
        let name = |what: &str, s: &str| {
            if s.is_empty() || s.starts_with('.') || s.contains(['/', ' ']) {
                Err(format!("[package] {what} {s:?} is not one plain name"))
            } else {
                Ok(())
            }
        };
        name("packager", &self.packager)?;
        if let Some(form) = &self.file_name {
            let parts = form_parts(form)?;
            for need in ["name", "version"] {
                if !parts.contains(&FormPart::Word(need)) {
                    return Err(format!(
                        "[package] file_name {form:?} does not name {{{need}}}"
                    ));
                }
            }
            if self.release.is_none() && parts.contains(&FormPart::Word("release")) {
                return Err(format!(
                    "[package] file_name {form:?} names {{release}} but the table has no release"
                ));
            }
            if let Some(r) = &self.release {
                name("release", r)?;
            }
            name("arch.independent", &self.arch.independent)?;
            for (k, v) in &self.arch.names {
                name("arch.names key", k)?;
                name("arch.names value", v)?;
            }
            if form.contains('/') {
                return Err(format!(
                    "[package] file_name {form:?} holds a /: it is one file name"
                ));
            }
        }
        if let Some(e) = &self.export {
            name("export.target", &e.target)?;
            name("export.folder", &e.folder)?;
        }
        Ok(())
    }

    /// The file a package is written to: the form with the package's name and version, the format's release and the
    /// architecture as the format spells it (`None`: the package is for no one architecture).
    pub fn file_name(
        &self,
        name: &str,
        version: &str,
        arch: Option<&str>,
    ) -> Result<String, String> {
        let form = self.file_name.as_deref().ok_or_else(|| {
            format!(
                "the [package] table of {:?} has no file_name form",
                self.packager
            )
        })?;
        let arch = arch.map_or(self.arch.independent.as_str(), |a| {
            self.arch.names.get(a).map_or(a, String::as_str)
        });
        let mut out = String::new();
        for part in form_parts(form)? {
            match part {
                FormPart::Lit(s) => out.push_str(&s),
                FormPart::Word("name") => out.push_str(name),
                FormPart::Word("version") => out.push_str(version),
                FormPart::Word("release") => {
                    out.push_str(self.release.as_deref().ok_or_else(|| {
                        format!("file_name {form:?} names {{release}} but the table has no release")
                    })?)
                }
                FormPart::Word(_) => out.push_str(arch),
            }
        }
        Ok(out)
    }

    /// A dependency token as the format writes it: `NAME` stays, `NAME<op>VERSION` (`< > <= >= =`) takes the form.
    pub fn dependency_token(&self, token: &str) -> Result<String, String> {
        let Some(at) = token.find(['<', '>', '=']) else {
            return Ok(token.trim().to_string());
        };
        let (name, rest) = token.split_at(at);
        let (name, rest) = (name.trim(), rest.trim());
        let op_len = rest.chars().take_while(|c| "<>=".contains(*c)).count();
        let (op, version) = rest.split_at(op_len);
        let version = version.trim();
        if name.is_empty() || version.is_empty() || !["<", ">", "<=", ">=", "="].contains(&op) {
            return Err(format!(
                "dependency {token:?} is not NAME or NAME<op>VERSION with < > <= >= ="
            ));
        }
        let op = self.dependency.operators.get(op).map_or(op, String::as_str);
        Ok(self
            .dependency
            .form
            .replace("{name}", name)
            .replace("{op}", op)
            .replace("{version}", version))
    }
}

/// One more repository of packages, signed by a key the distribution's own keys do not hold.
#[derive(Deserialize, Serialize, Debug, Clone, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Repository {
    /// Its address (https): apk: the one a device's `/etc/apk/repositories` names, the format's index is below it; deb: the
    /// archive's root, below which are `dists/` and `pool/`.
    pub url: String,
    /// The file name of its public key (a name, no directory): what the key is called among the keys trusted. A deb
    /// repository's ends in `.asc`, the extension apt reads an armored key by.
    pub key_name: String,
    /// The public key as its file holds it: carried by the profile, so a composed profile is whole. Missing is refused.
    /// apk: a PEM public key; deb: an armored OpenPGP public key block.
    #[serde(default)]
    pub key: String,
    /// deb only: the suite of the repository (its `dists/SUITE`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub suite: Option<String>,
    /// deb only: the components of the suite the build takes packages from.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub components: Vec<String>,
}

impl Repository {
    /// What a repository must say before any build: an https address, a key file name that is a name, and the key; for
    /// deb also its suite and components, and an armored OpenPGP key by an `.asc` name; for any other format, no suite.
    pub fn check(&self, format: &str) -> Result<(), String> {
        let url = &self.url;
        if !url.starts_with("https://") {
            return Err(format!("repository {url}: its address is not https"));
        }
        let name = &self.key_name;
        if name.is_empty() || name.contains('/') || name.starts_with('.') {
            return Err(format!(
                "repository {url}: key_name {name:?} is not a file name (no directory, not hidden)"
            ));
        }
        let (begin, end, what) = if format == "deb" {
            if !name.ends_with(".asc") {
                return Err(format!(
                    "repository {url}: key_name {name:?} does not end in .asc, the name apt reads an armored key by"
                ));
            }
            if self.suite.as_deref().is_none_or(str::is_empty) || self.components.is_empty() {
                return Err(format!(
                    "repository {url}: a deb repository names its suite and components (suite = \"...\", components = [\"...\"])"
                ));
            }
            (
                "-----BEGIN PGP PUBLIC KEY BLOCK-----",
                "-----END PGP PUBLIC KEY BLOCK-----",
                "an armored OpenPGP public key block",
            )
        } else {
            if self.suite.is_some() || !self.components.is_empty() {
                return Err(format!(
                    "repository {url}: suite and components are a deb repository's; {format} has its address alone"
                ));
            }
            (
                "-----BEGIN PUBLIC KEY-----",
                "-----END PUBLIC KEY-----",
                "a PEM public key",
            )
        };
        if !(self.key.contains(begin) && self.key.contains(end)) {
            return Err(format!(
                "repository {url}: its public key (key = \"{begin}...{end}\", {what}) is missing or cut"
            ));
        }
        Ok(())
    }
}

/// The program that runs the programs of a root for another machine kind: a pinned package of the format.
#[derive(Deserialize, Serialize, Debug, Clone, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Emulator {
    /// The machine kind of the root's programs it runs (the `--arch` of rootfs).
    pub arch: String,
    /// The package that carries it (pinned in [[pin]]).
    pub package: String,
    /// The repository the package is in (it is downloaded for the host's machine kind).
    pub repository: String,
    /// The program's path in the unpacked package, relative to it.
    pub program: String,
    /// deb: the source package whose pool folder holds the package (pool/COMPONENT/PREFIX/SOURCE/), when it is not the package's own name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
}

#[derive(Deserialize, Serialize, Debug, Clone, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Distro {
    pub name: String,
    /// The package format: the one word osfact's code knows (`apk`, `deb`).
    pub format: String,
    pub release: String,
    pub mirror: String,
    pub repositories: Vec<String>,
    pub init: String,
    /// The program that gives its interfaces their addresses (`ifupdown`, `networkd`): what a part's `[[network]]` is
    /// written for. Without it a part that says an address is refused.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub network: Option<String>,
    pub packages: Vec<String>,
    /// The package that carries the distro's signing keys, for formats that check packages against keys.
    pub keys_package: Option<String>,
    /// Paths the finished root must have (relative to it), else the build stops naming the first one missing.
    #[serde(default)]
    pub required_paths: Vec<String>,
    /// Files a package script makes that name one machine, not the image (a machine id): emptied after the scripts, so
    /// each device makes its own at its first boot.
    #[serde(default)]
    pub per_machine: Vec<String>,
    /// The form those files are left in: `empty` (a systemd distribution reads an empty machine id as "make one at this
    /// boot") or `absent` (OpenRC's dbus reads an empty one as broken and makes an absent one with `dbus-uuidgen --ensure`).
    #[serde(default)]
    pub per_machine_form: PerMachineForm,
    /// Files a package script makes for this build that the init makes again at the first boot (ssh host keys): removed
    /// after the scripts, whatever `per_machine_form` says, so two builds are the same bytes.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub made_at_first_boot: Vec<String>,
    /// The service that makes them, by the init's name for it: it is made to run at a boot that finds none of them.
    /// Left out where the service that needs them makes them itself.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub made_at_first_boot_by: Option<String>,
    /// Names a part may want that this distribution has no package for yet (not in its index, not mapped): a part that
    /// wants one is refused naming the part and the distribution, before any build.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unpackaged: Vec<String>,
}

/// How a per-machine file is left in the finished root (the distribution says; empty where it says nothing).
#[derive(
    Deserialize, Serialize, Debug, Clone, Copy, Default, PartialEq, Eq, schemars::JsonSchema,
)]
#[serde(rename_all = "lowercase")]
pub enum PerMachineForm {
    #[default]
    Empty,
    Absent,
}

#[derive(Deserialize, Serialize, Debug, Clone, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Pin {
    pub name: String,
    pub version: String,
    pub sha256: String,
    /// Our kept copy of the exact file (https), tried when the distribution's mirror no longer has it: a mirror keeps only
    /// the current revision of a package. The sha256 above is checked whichever copy answered.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kept: Option<String>,
}

impl Profile {
    /// The emulator the profile names for programs of machine kind ARCH.
    pub fn emulator_for(&self, arch: &str) -> Option<&Emulator> {
        self.emulator.iter().find(|e| e.arch == arch)
    }

    pub fn pinned(&self, name: &str) -> Result<&Pin, String> {
        self.pin
            .iter()
            .find(|p| p.name == name)
            .ok_or_else(|| format!("the profile pins no download for {name}"))
    }
}

/// The distributions osfact carries (`distributions/NAME/distribution.toml`), read once: the one list of them, asked
/// by what needs a distribution by name or by format. The list is the folder's own, compiled in (build.rs), so a
/// distribution added there is carried and this source names none.
pub fn carried() -> &'static [Profile] {
    const FILES: &[&str] = &include!(concat!(env!("OUT_DIR"), "/carried.rs"));
    static CARRIED: std::sync::OnceLock<Vec<Profile>> = std::sync::OnceLock::new();
    CARRIED.get_or_init(|| {
        FILES
            .iter()
            .map(|text| read(text).expect("a distribution file osfact carries reads"))
            .collect()
    })
}

pub fn read(text: &str) -> Result<Profile, String> {
    let profile: Profile =
        toml::from_str(text).map_err(|e| format!("osfact refuses this distro profile: {e}"))?;
    for r in &profile.repository {
        r.check(&profile.distro.format)
            .map_err(|e| format!("osfact refuses this distro profile: {e}"))?;
    }
    check_dated(&profile).map_err(|e| format!("osfact refuses this distro profile: {e}"))?;
    for p in &profile.pin {
        if let Some(kept) = p.kept.as_deref().filter(|k| !k.starts_with("https://")) {
            return Err(format!(
                "osfact refuses this distro profile: pin {}: its kept copy {kept} is not https",
                p.name
            ));
        }
    }
    if let Some(p) = &profile.package {
        p.check()
            .map_err(|e| format!("osfact refuses this distro profile: {e}"))?;
    }
    crate::root_links::check_file_paths(&profile.file)
        .and_then(|()| crate::mounts::check_files(&profile.file))
        .map_err(|e| format!("osfact refuses this distro profile: {e}"))?;
    crate::initsys::for_init(&profile.distro.init)
        .map_err(|e| format!("osfact refuses this distro profile: {e}"))?;
    if let Some(network) = &profile.distro.network {
        crate::netsys::for_network(network)
            .map_err(|e| format!("osfact refuses this distro profile: {e}"))?;
    }
    if let (Some(service), []) = (
        &profile.distro.made_at_first_boot_by,
        &profile.distro.made_at_first_boot[..],
    ) {
        return Err(format!(
            "osfact refuses this distro profile: made_at_first_boot_by names {service} and made_at_first_boot no file: it would run at every boot"
        ));
    }
    Ok(profile)
}

/// `[snapshot]`, `[tools]`, `[[release_suite]]` and `[[from_suite]]`, each well formed; they are a deb distribution's
/// alone. Whether a deb distribution says them is asked by the root build: reading it for its packages' words needs
/// none. A `[[repository]]` is one with a key of its own, never a suite of the distribution's archive.
fn check_dated(profile: &Profile) -> Result<(), String> {
    let said = profile.snapshot.is_some()
        || profile.tools.is_some()
        || !profile.release_suite.is_empty()
        || !profile.from_suite.is_empty();
    let distro = &profile.distro;
    if distro.format != "deb" {
        return said.then_some(()).map_or(Ok(()), |()| {
            Err(format!(
                "[snapshot], [tools], [[release_suite]] and [[from_suite]] are a deb distribution's; this one is {}",
                distro.format
            ))
        });
    }
    if let Some(snapshot) = &profile.snapshot {
        crate::pinned::check_date(&snapshot.date).map_err(|e| format!("[snapshot] date: {e}"))?;
    }
    let suites = profile.release_suite.iter();
    let snapshots = suites.filter_map(|s| s.snapshot.as_ref());
    let dated = profile.snapshot.iter().map(|s| &s.url).chain(snapshots);
    for url in dated.clone() {
        if !url.starts_with("https://") {
            return Err(format!("the dated archive {url} is not https"));
        }
    }
    for named in &profile.from_suite {
        let release = &distro.release;
        let of_the_release =
            named.suite == *release || named.suite.starts_with(&format!("{release}-"));
        if of_the_release || named.suite.is_empty() || named.components.is_empty() {
            return Err(format!(
                "[[from_suite]] {:?}: another suite than {release}'s own, with its components",
                named.suite
            ));
        }
    }
    // whatever the scheme: the same server's suite under another address is still the archive's, and so is any date of
    // the dated archive
    let place = |url: &str| {
        url.split_once("://")
            .map_or(url, |(_, at)| at)
            .trim_end_matches('/')
            .to_string()
    };
    let mirrors = profile
        .release_suite
        .iter()
        .filter_map(|s| s.mirror.as_ref());
    let archive: Vec<String> = std::iter::once(&distro.mirror)
        .chain(mirrors)
        .chain(dated)
        .map(|url| place(url))
        .collect();
    let of_the_archive = |url: &str| {
        let at = place(url);
        archive
            .iter()
            .any(|a| at == *a || at.starts_with(&format!("{a}/")))
    };
    if let Some(r) = profile.repository.iter().find(|r| of_the_archive(&r.url)) {
        return Err(format!(
            "repository {}: a suite of the distribution's own archive is a [[release_suite]] or a [[from_suite]]",
            r.url
        ));
    }
    profile.tools.as_ref().map_or(Ok(()), ToolFolder::check)
}

/// The profile as the text `read` reads back: what a composed image hands to the root build.
pub fn write(profile: &Profile) -> Result<String, String> {
    toml::to_string(profile).map_err(|e| format!("the composed distribution: {e}"))
}

/// What a distribution file may not carry: a file or a service link is a device's or a lab's, never the distribution's
/// (design.md section 2). A file is placed by a part (`[[file]]`), a service is named by a part and linked by the init
/// adapter or said in `[services]` (`[[enable]]`). Every one found is returned, naming its path. What `pack` composes
/// carries both, so this is asked of the file as written, not of a composed profile.
pub fn only_the_distro(profile: &Profile) -> Vec<String> {
    let files = profile.file.iter().map(|f| {
        format!(
            "[[file]] {}: a file is a part's (the lab's usb0 address, a service's config), never the distribution's",
            f.path
        )
    });
    let links = profile.enable.iter().map(|e| {
        format!(
            "[[enable]] {}: a service is named by a part and linked by the init, or said in [services] when it is the distribution's own",
            e.path
        )
    });
    let off = profile.service_off.iter().map(|name| {
        format!("service_off {name}: what must stay off is a part's to say (services_off), never the distribution's")
    });
    let pins = (!profile.pinned.is_empty()).then(|| {
        format!(
            "[[pinned]]: {} pinned versions are one root's (pack now --pins FILE), never the distribution's",
            profile.pinned.len()
        )
    });
    let given = profile
        .package_file
        .iter()
        .map(|p| &p.name)
        .chain(&profile.package_file_not_named)
        .map(|name| {
            format!(
                "[[package_file]] {name}: a file of the lab is the device's to say ([package_files]), never the distribution's"
            )
        });
    files
        .chain(links)
        .chain(off)
        .chain(pins)
        .chain(given)
        .collect()
}

/// A distribution's words for the neutral names parts use (design.md section 4); a name with no entry is the
/// distribution's own name for it.
#[derive(Deserialize, Serialize, Debug, Clone, Default, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Names {
    /// A neutral package name to the distribution's packages (one or more): `qrtr = ["qrtr-tools"]`.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub packages: BTreeMap<String, Vec<String>>,
    /// A neutral service name to the name its init knows it by: `modemmanager = "ModemManager"`. systemd reads a name
    /// ending in .timer, .socket or .path as that unit (`lpoco-health = "lpoco-health.timer"`, where a timer carries
    /// the service) and any other as NAME.service, which is therefore never written.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub services: BTreeMap<String, String>,
}

impl Names {
    pub fn is_empty(&self) -> bool {
        self.packages.is_empty() && self.services.is_empty()
    }

    /// The distribution's packages for a neutral package name.
    pub fn packages_of(&self, neutral: &str) -> Vec<String> {
        self.packages
            .get(neutral)
            .cloned()
            .unwrap_or_else(|| vec![neutral.to_string()])
    }

    /// The name the init knows a neutral service name by.
    pub fn service_of<'a>(&'a self, neutral: &'a str) -> &'a str {
        self.services.get(neutral).map_or(neutral, String::as_str)
    }
}
