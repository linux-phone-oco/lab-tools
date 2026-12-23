//! The deb adapter of the package-format interface: mmdebstrap installs the profile's packages into a directory, run as
//! the root of the build's user namespace (so its `root` mode has the CAP_SYS_ADMIN it asks for, and the scripts run
//! as that namespace's root). mmdebstrap is the deb format's own tool, called as apk is: from the host, with apt, dpkg and
//! tar (what it checks first), not downloaded. The source of every argument is named in tests/rootfs_deb.rs (its header).
//! The distribution's archive keys are the ones its keyring package ships (`keys_package`, a pinned .deb of the pool
//! unpacked whole), never the host's apt keys. A foreign machine kind runs its scripts under the profile's emulator, a
//! .deb of the pool unpacked the same way (ar, then its data tar). A repository of ours is one more source line, its key
//! one more file among the keys apt is given (tests/deb_pins_keyring_repository.rs).

use crate::distro::Profile;
use crate::pkgformat::{
    self, Archive, Fetch, InstallStep, KeptPackages, PackageFormat, Source, Tools, EMULATOR_DIR,
};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

pub struct Deb;

const INSTALLER: &str = "mmdebstrap";
/// Under WORK, where the keyring package is unpacked.
const KEYS_DIR: &str = "keys-pkg";
/// Where the keyring package leaves its archive keys, one armored file each (measured: `tar -t` of
/// the keyring package of tests/rootfs_deb.rs; apt's trusted parts folder, apt-secure(8)).
const KEYS_IN_PACKAGE: &str = "etc/apt/trusted.gpg.d";
/// What a package that is the same on every machine kind says for its architecture (deb policy 5.6.8).
const ARCH_ALL: &str = "all";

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

impl PackageFormat for Deb {
    fn fetches(
        &self,
        profile: &Profile,
        host_arch: &str,
        target_arch: &str,
    ) -> Result<Vec<Fetch>, String> {
        architecture(target_arch)?;
        let keys = profile.distro.keys_package.as_deref().ok_or(
            "a deb profile names the package of its archive keys: keys_package = \"...\" (the host's apt keys are not used)",
        )?;
        // the keyring package is in the first component the profile lists (the archive's main one); a profile that lists it elsewhere is refused by the failed download naming its URL
        let main = profile
            .distro
            .repositories
            .first()
            .ok_or("the profile lists no repository")?;
        let mut wanted = vec![pool_fetch(
            profile, keys, main, None, ARCH_ALL, KEYS_DIR, None,
        )?];
        if target_arch != host_arch {
            let e = profile.emulator_for(target_arch).ok_or_else(|| {
                format!("the profile has no [[emulator]] for {target_arch}: the scripts of a root for another machine kind than the host's ({host_arch}) need one")
            })?;
            wanted.push(pool_fetch(
                profile,
                &e.package,
                &e.repository,
                e.source.as_deref(),
                architecture(host_arch)?,
                EMULATOR_DIR,
                Some(&e.program),
            )?);
        }
        Ok(wanted)
    }

    fn tools(&self, work: &Path) -> Tools {
        // the installer is the host's; the keys are the keyring package's, unpacked under WORK
        Tools {
            installer: INSTALLER.into(),
            keys: work.join(KEYS_DIR).join(KEYS_IN_PACKAGE),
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
        // never installed from the archive in place of a folder that was given
        if let Source::Kept(_) = from {
            self.kept()?;
        }
        if !p.pinned.is_empty() {
            // an archive keeps only a package's current version, so a pinned deb root needs the archive as it was (a
            // snapshot), not NAME=VERSION arguments: not built yet, and never installed unpinned instead
            return Err(format!(
                "the deb adapter installs no pinned versions yet (docs item {PINS_ITEM}): {} pins were given",
                p.pinned.len()
            ));
        }
        let d = &p.distro;
        let mut cmd: Vec<String> = [
            &*tools.installer.to_string_lossy(),
            "--mode=root",
            "--variant=minbase",
        ]
        .map(String::from)
        .to_vec();
        // the keys apt trusts while mmdebstrap runs: this folder alone, never stored in the root (mmdebstrap(1) --keyring)
        cmd.push(format!("--keyring={}", tools.keys.display()));
        // an arch the adapter has no name for was refused at fetches; the profile's own word then stands
        cmd.push(format!(
            "--architectures={}",
            architecture(arch).unwrap_or(arch)
        ));
        if arch != std::env::consts::ARCH {
            // the namespace's own binfmt registration runs the foreign programs; the host's arch-test check cannot see it (mmdebstrap(1))
            cmd.push("--skip=check/qemu".into());
        }
        cmd.push(format!("--components={}", d.repositories.join(",")));
        cmd.push(format!("--include={}", d.packages.join(",")));
        cmd.push(d.release.clone());
        cmd.push(tree.to_string_lossy().into_owned());
        cmd.push(d.mirror.clone());
        // one more source line each, as mmdebstrap takes a whole `deb URL SUITE COMPONENTS` after the first mirror
        for repo in &p.repository {
            cmd.push(format!(
                "deb {} {} {}",
                repo.url,
                repo.suite.as_deref().unwrap_or_default(),
                repo.components.join(" ")
            ));
        }
        Ok(vec![InstallStep::Run(cmd)])
    }

    fn kept(&self) -> Result<&dyn KeptPackages, String> {
        // a .deb has no signature of its own: the archive signs the index that names it, so keeping a root's packages
        // is keeping that index too, and nothing here has an apt to prove it with
        Err(format!(
            "the deb adapter keeps no package files and installs from none yet (docs item {PINS_ITEM})"
        ))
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

/// The docs backlog item that makes the deb adapter install pinned versions.
const PINS_ITEM: &str = "osfact-deb-pack-installs-pinned-versions";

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

/// One pinned package of the pool, for the machine kind ARCH (`all` for a package that is the same on every one).
fn pool_fetch(
    profile: &Profile,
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
            "{}/pool/{repository}/{}/{source}/{file}",
            profile.distro.mirror,
            pool_prefix(source)
        ),
        package: package.to_string(),
        file,
        into: into.to_string(),
        archive: Archive::Deb,
        only: only.map(String::from),
    })
}
