//! The apk adapter of the package-format interface: apk-tools-static installs into a directory as the root of a user
//! namespace of the build, scripts and triggers included, checked against the distro's keys.
//! The source of every argument is named in tests/rootfs_apk.rs (its header), and of kept package files in
//! tests/pack_kept_packages.rs (its header).

use crate::distro::Profile;
use crate::pinned::PackageVersion;
use crate::pkgformat::{
    self, Archive, Fetch, InstallStep, KeptPackages, PackageFormat, Source, Tools, EMULATOR_DIR,
};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

pub struct Apk;

const TOOLS_PACKAGE: &str = "apk-tools-static";

/// The packages a root is asked to hold, one name a line: apk's own file, which it reads before every
/// change and writes after it.
const WORLD: &str = "etc/apk/world";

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
        let apk = |first: bool, verb: &[&str], names: Vec<String>| {
            let mut cmd = on_tree(p, tools, tree, arch, from, first);
            cmd.extend(verb.iter().map(|w| w.to_string()));
            cmd.extend(names);
            InstallStep::Run(cmd)
        };
        let base = p.distro.packages.clone();
        if p.pinned.is_empty() {
            return Ok(vec![apk(true, &["add"], base)]);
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
        Ok(vec![
            apk(true, &["add"], Vec::new()),
            InstallStep::Write {
                path: tree.join(WORLD),
                text: base.iter().map(|name| format!("{name}\n")).collect(),
            },
            apk(false, &["add", "--virtual", PINS_HOLDER], pins),
            apk(false, &["del", PINS_HOLDER], Vec::new()),
        ])
    }

    fn kept(&self) -> Result<&dyn KeptPackages, String> {
        Ok(self)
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
impl KeptPackages for Apk {
    fn file_name(&self, package: &PackageVersion) -> String {
        format!("{}-{}.apk", package.name, package.version)
    }

    fn cached_name(&self, file: &str) -> Option<String> {
        // apk keeps NAME-VERSION.apk in its cache with eight hex digits of the package's identity before `.apk`
        let stem = file.strip_suffix(".apk")?;
        let identity = |part: &str| part.len() == 8 && part.chars().all(|c| c.is_ascii_hexdigit());
        let served = match stem.rsplit_once('.') {
            Some((served, part)) if identity(part) => served,
            _ => stem,
        };
        Some(format!("{served}.apk"))
    }

    fn files_dir(&self, source: &Path, arch: &str) -> PathBuf {
        source.join(SOURCE_REPOSITORY).join(arch)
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
        // apk on every kept file, by the keys the build trusts
        let on_files = |words: &[&str]| -> Vec<String> {
            let mut cmd = vec![
                tools.installer.to_string_lossy().into_owned(),
                "--keys-dir".into(),
                tools.keys.to_string_lossy().into_owned(),
            ];
            cmd.extend(words.iter().map(|w| w.to_string()));
            cmd.extend(files.iter().map(|f| f.to_string_lossy().into_owned()));
            cmd
        };
        let signature = format!(".SIGN.RSA256.{SOURCE_KEY_NAME}");
        let keys = at(SOURCE_KEYS);
        let public = format!("{keys}/{SOURCE_KEY_NAME}");
        vec![
            run(&["mkdir", "-p", &keys]),
            run(&[
                "cp",
                "-R",
                &format!("{}/.", tools.keys.to_string_lossy()),
                &keys,
            ]),
            InstallStep::Run(on_files(&["verify"])),
            // the index as the files say it: --rewrite-arch would call a file of any architecture this root's
            InstallStep::Run(on_files(&["index", "--output", &at("as-said.tar.gz")])),
            InstallStep::Only {
                command: ["tar", "-xzOf", &at("as-said.tar.gz"), "APKINDEX"]
                    .map(String::from)
                    .to_vec(),
                field: "A:",
                allowed: vec![arch.to_string(), "noarch".to_string()],
            },
            InstallStep::Run(on_files(&[
                "index",
                "--rewrite-arch",
                arch,
                "--output",
                &at("index.tar.gz"),
            ])),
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
                &at("index.tar.gz"),
            ]),
            run(&[
                "tar",
                "-C",
                &source.to_string_lossy(),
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
                parts: vec![source.join("signature.tar.gz"), source.join("index.tar.gz")],
                into: self.files_dir(source, arch).join("APKINDEX.tar.gz"),
            },
            run(&["rm", &at(SOURCE_KEY)]),
        ]
    }
}

/// apk on TREE, up to its verb, installing from FROM; FIRST makes the tree's database.
fn on_tree(
    p: &Profile,
    tools: &Tools,
    tree: &Path,
    arch: &str,
    from: Source,
    first: bool,
) -> Vec<String> {
    let d = &p.distro;
    let keys = match from {
        Source::Archive { .. } => tools.keys.clone(),
        Source::Kept(source) => source.join(SOURCE_KEYS),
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
    match from {
        // the files fetched stay in the cache, which is outside the tree
        Source::Archive { cache } => cmd.extend([
            "--cache-dir".into(),
            cache.to_string_lossy().into_owned(),
            "--cache-packages".into(),
        ]),
        // no cache and no network; without a cache apk asks to be told that a package of a local folder stays
        Source::Kept(_) => {
            cmd.extend(["--no-cache", "--no-network", "--force-non-repository"].map(String::from))
        }
    }
    cmd.extend(["--no-interactive", "--arch", arch].map(String::from));
    let repositories: Vec<String> = match from {
        Source::Archive { .. } => d
            .repositories
            .iter()
            .map(|repo| format!("{}/v{}/{repo}", d.mirror, d.release))
            .chain(p.repository.iter().map(|repo| repo.url.clone()))
            .collect(),
        Source::Kept(source) => vec![source
            .join(SOURCE_REPOSITORY)
            .to_string_lossy()
            .into_owned()],
    };
    for repository in repositories {
        cmd.extend(["-X".into(), repository]);
    }
    cmd
}

fn first_repository(p: &Profile) -> Result<&str, String> {
    p.distro
        .repositories
        .first()
        .map(String::as_str)
        .ok_or_else(|| "the profile lists no repository".to_string())
}
