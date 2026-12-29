//! How the host stands to the two packages of its system files: what is declared, what its package manager says is
//! installed, what earlier versions left loose in /etc, and the one root step that closes the difference. `plan`,
//! `check`, `prepare` and `revoke` read it here; `prepare` writes the values package's file. Nothing here runs as root.

use crate::host_files::{recorded_files, replace_file};
use crate::measure::{gadget_group, kernel_modules_present, module_loaded, on_path};
use crate::state::State;
use lpoco_host::check_answer::not_failing;
use lpoco_host::package::{
    loose_twin, Package, PackageKind, Version, PUBLIC_FILES, PUBLIC_PACKAGE, VALUES_PACKAGE,
};
use lpoco_host::pacman::{self, Installed, UNREAD};
use lpoco_host::root_step::{self, Loose, Presence};
use lpoco_host::{modules_of, LinkManager, OLD_NM_DIR, UDEV_DIR};
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::process::Command as Proc;

/// What a host without a package kind is told.
const NO_KIND: &str = "no pacman on PATH (the only package kind built so far)";

/// Where the public package comes from, as a person is told.
const REPOSITORY: &str = "[grenudi]";

pub(crate) struct System {
    /// what holds this lab's values, built here
    pub(crate) package: Package,
    /// the version `package` is called
    pub(crate) version: Version,
    /// None: this host has none of the package kinds that are built
    pub(crate) kind: Option<PackageKind>,
    /// the values package on this host
    installed: Installed,
    /// the public package on this host
    public: Installed,
    /// what stands loose where the packages now put it
    pub(crate) loose: Vec<Loose>,
    modprobe: Vec<String>,
}

pub(crate) fn look(st: &State) -> System {
    let package = Package::declared(
        &st.devices,
        gadget_group(st).as_deref(),
        LinkManager::detect(&st.fs_root),
        st.user.as_deref(),
    );
    let kind = PackageKind::detect(&|program| on_path(&st.path, program).is_some());
    let asked = |name: &str| {
        kind.map_or_else(
            || Installed::NotMeasured(NO_KIND.into()),
            |kind| installed_now(kind, name),
        )
    };
    let installed = asked(VALUES_PACKAGE);
    let public = asked(PUBLIC_PACKAGE);
    let version = declared_version(st, &package, kind, &installed);
    let loose = loose_files(st, &package, !matches!(installed, Installed::Version(_)));
    let modprobe = if kernel_modules_present(&st.fs_root) {
        modules_of(&st.devices)
            .into_iter()
            .filter(|m| !module_loaded(&st.fs_root, m))
            .collect()
    } else {
        Vec::new()
    };
    System {
        package,
        version,
        kind,
        installed,
        public,
        loose,
        modprobe,
    }
}

/// A root command as a person pastes it: behind the root prefix as it is declared.
pub(crate) fn as_typed(st: &State, cmd: &[String]) -> String {
    root_step::one_line(&st.root, &[cmd.to_vec()]).unwrap_or_default()
}

/// The version of the values package: by what is installed and what was built here before, and the date of the
/// declaring files.
fn declared_version(
    st: &State,
    package: &Package,
    kind: Option<PackageKind>,
    installed: &Installed,
) -> Version {
    let installed = match installed {
        Installed::Version(v) => Version::parse(v),
        _ => None,
    };
    let written = kind.and_then(|kind| {
        fs::read_dir(package_dir(&st.home))
            .ok()?
            .filter_map(|e| kind.written(&e.ok()?.file_name().to_string_lossy()))
            .max_by_key(|v| v.stamp)
    });
    package.version(st.declared_at, installed.as_ref(), written.as_ref())
}

fn installed_now(kind: PackageKind, name: &str) -> Installed {
    match kind {
        PackageKind::Pacman => match Proc::new("pacman")
            .args(["-Q", name])
            .env("LC_ALL", "C")
            .output()
        {
            Ok(o) => pacman::installed(
                name,
                o.status.success(),
                &String::from_utf8_lossy(&o.stdout),
                &String::from_utf8_lossy(&o.stderr),
            ),
            Err(e) => Installed::NotMeasured(format!("cannot run pacman: {e}")),
        },
    }
}

/// The files of the installed package its manager does not find as installed; an error when it cannot be asked.
fn altered_now(kind: PackageKind, name: &str) -> Result<Vec<pacman::Altered>, String> {
    match kind {
        PackageKind::Pacman => {
            let o = Proc::new("pacman")
                .args(["-Qkk", name])
                .env("LC_ALL", "C")
                .output()
                .map_err(|e| format!("cannot run pacman: {e}"))?;
            let said = [o.stdout, o.stderr].concat();
            let altered = pacman::altered(name, &String::from_utf8_lossy(&said));
            if altered.is_empty() && !o.status.success() {
                return Err(format!(
                    "pacman -Qkk failed ({}) and named no file",
                    o.status
                ));
            }
            Ok(altered)
        }
    }
}

/// The places a version before the packages wrote what these hold, and the rule file of each declared phone
/// (one that now gives no rule was still written, holding none).
fn loose_files(st: &State, package: &Package, not_yet_installed: bool) -> Vec<Loose> {
    let public = PUBLIC_FILES
        .iter()
        .filter(|_| !package.files.is_empty())
        .copied();
    let mut places: Vec<String> = package
        .files
        .iter()
        .map(|f| f.path.as_str())
        .chain(public)
        .filter_map(loose_twin)
        .chain(
            st.devices
                .iter()
                .filter(|d| !d.host.gadget.is_empty())
                .map(|d| format!("{UDEV_DIR}/70-lpoco-{}.rules", d.codename)),
        )
        .collect();
    places.sort();
    places.dedup();
    let written = recorded_files(&st.home);
    places
        .into_iter()
        .filter_map(|path| {
            let may_be = not_yet_installed || written.contains(&path);
            presence(st, &path, may_be).map(|presence| Loose { path, presence })
        })
        .collect()
}

/// Whether the file at `path` stands, as far as the lab user can tell. A folder root closes is answered by who
/// reads it (NetworkManager says which files its profiles come from); where nobody can, `may_be` says whether it is
/// still to be taken for possible: an earlier `prepare` recorded it, or no package is installed yet, so the first
/// install's `rm` takes it out if it is there.
fn presence(st: &State, path: &str, may_be: bool) -> Option<Presence> {
    match fs::symlink_metadata(format!("{}{path}", st.fs_root)) {
        Ok(_) => Some(Presence::There),
        Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied => {
            let listed = path
                .starts_with(OLD_NM_DIR)
                .then(network_manager_files)
                .flatten();
            match listed {
                Some(files) => files.iter().any(|f| f == path).then_some(Presence::There),
                None => may_be.then_some(Presence::Unseen),
            }
        }
        Err(_) => None,
    }
}

/// The files NetworkManager's connections are read from; None when it cannot be asked.
fn network_manager_files() -> Option<Vec<String>> {
    let o = Proc::new("nmcli")
        .args(["-t", "-f", "FILENAME", "connection", "show"])
        .output()
        .ok()?;
    o.status.success().then(|| {
        String::from_utf8_lossy(&o.stdout)
            .lines()
            .map(str::to_string)
            .collect()
    })
}

impl System {
    /// Where `prepare now` writes the values package's file; None when there is no file to write.
    pub(crate) fn file(&self, st: &State) -> Option<String> {
        let kind = self
            .kind
            .filter(|_| !self.package.files.is_empty() && st.held.is_empty())?;
        Some(format!(
            "{}/{}",
            package_dir(&st.home),
            kind.file_name(&self.version)
        ))
    }

    /// Declared files that nothing on this host can deliver.
    pub(crate) fn undelivered(&self) -> bool {
        self.kind.is_none() && !self.package.files.is_empty()
    }

    fn as_declared(&self) -> bool {
        self.installed == Installed::Version(self.version.to_string())
    }

    /// Why the package is not offered: a phone's declaration is left out of it, so installing it would take that
    /// phone's files off the host.
    pub(crate) fn not_offered(st: &State) -> Option<String> {
        (!st.held.is_empty()).then(|| {
            format!(
                "package {VALUES_PACKAGE}: not offered while {} is held back (the lab's pin of lpoco does not meet its own): the package would not hold its files",
                st.held.join(", ")
            )
        })
    }

    /// Takes back what the lab put on this host: the values package where one is installed (or the one local package
    /// of before the split), and every loose file from before the packages.
    pub(crate) fn take_back(&self) -> Vec<Vec<String>> {
        let ours = if self.old_local() {
            Some(PUBLIC_PACKAGE)
        } else {
            (self.installed != Installed::Absent).then_some(VALUES_PACKAGE)
        };
        let remove = self
            .kind
            .zip(ours)
            .map(|(kind, name)| kind.remove_command(name));
        root_step::take_back(remove, &self.loose)
    }

    /// What a revoke leaves in place, where it is installed: nothing of this lab is in the public package.
    pub(crate) fn stays(&self, st: &State) -> Option<String> {
        let kind = self
            .kind
            .filter(|_| matches!(self.public, Installed::Version(_)) && !self.old_local())?;
        Some(format!(
            "package {PUBLIC_PACKAGE} stays (nothing of this lab is in it); `{}` takes it too",
            as_typed(st, &kind.remove_command(PUBLIC_PACKAGE))
        ))
    }

    /// The commands of the one root step. With nothing that can deliver the packages, or a phone left out of the
    /// values, nothing loose is taken out: it is what the host still stands on.
    pub(crate) fn commands(&self, st: &State) -> Vec<Vec<String>> {
        let offered = self.kind.filter(|_| st.held.is_empty());
        let wanted = offered.filter(|_| !self.package.files.is_empty());
        let fetch = wanted
            .filter(|_| self.public == Installed::Absent || self.old_local())
            .map(PackageKind::fetch_command);

        // no file while a phone is held back, so no install either
        let values = wanted
            .zip(self.file(st))
            .filter(|_| !self.as_declared())
            .map(|(kind, file)| kind.install_command(&file));
        // an install of the values restarts the module loader itself
        let modprobe: &[String] = if values.is_some() {
            &[]
        } else {
            &self.modprobe
        };
        let loose: &[Loose] = if offered.is_some() { &self.loose } else { &[] };
        let install = fetch.into_iter().chain(values).collect();
        root_step::root_commands(install, loose, modprobe)
    }

    /// The word the plan puts beside the values package's name and version.
    pub(crate) fn state(&self) -> String {
        match &self.installed {
            Installed::Absent => "not installed".into(),
            Installed::NotMeasured(why) => format!("not measured, {why}"),
            Installed::Version(_) if self.as_declared() => "installed as declared".into(),
            Installed::Version(other) => format!("installed: {other}"),
        }
    }

    /// The word the plan and the check put beside the public package's name.
    pub(crate) fn public_state(&self) -> String {
        match &self.public {
            Installed::Absent => format!("not installed; it comes from {REPOSITORY}"),
            Installed::NotMeasured(why) => format!("not measured, {why}"),
            Installed::Version(v) if self.old_local() => format!("{v} installed: the local package of before the split, which holds this lab's values; {REPOSITORY}'s replaces it"),
            Installed::Version(v) => format!("{v} installed"),
        }
    }

    /// Before the split the one local package had the public one's name, `0.` and its files' sum for a version: it is
    /// this lab's, and the repository's is newer.
    fn old_local(&self) -> bool {
        matches!(&self.public, Installed::Version(v) if v.starts_with("0."))
    }

    /// The values package's file, built and put where only this user reads it, the older ones and the stage folder
    /// of the versions before the packages taken away: each holds the phones' serials.
    pub(crate) fn write(&self, st: &State) -> Result<(), String> {
        let _ = fs::remove_dir_all(format!("{}/.cache/lpoco-host/stage", st.home));
        let (Some(kind), Some(file)) = (self.kind, self.file(st)) else {
            return Ok(());
        };
        let dir = package_dir(&st.home);
        let said = |e: std::io::Error| format!("cannot write the package {file}: {e}");
        fs::create_dir_all(&dir).map_err(said)?;
        fs::set_permissions(&dir, fs::Permissions::from_mode(0o700)).map_err(said)?;
        for old in fs::read_dir(&dir).map_err(said)? {
            fs::remove_file(old.map_err(said)?.path()).map_err(said)?;
        }
        let bytes = kind.archive(&self.package, &self.version)?;
        replace_file(&file, &bytes, 0o600).map_err(said)
    }

    /// The package as written and the one step left to a person; the last line is its count, for a program.
    pub(crate) fn say_step(&self, st: &State) {
        if let Some(file) = self.file(st) {
            println!(
                "package: {VALUES_PACKAGE} {} is at {file}; it holds this lab's serials, keep it on this machine",
                self.version
            );
        }
        if self.undelivered() {
            println!(
                "package: not built, {NO_KIND}: {} declared system file(s) are not on this host",
                self.package.files.len()
            );
        }
        if let Some(why) = Self::not_offered(st) {
            println!("{why}");
        }
        let commands = self.commands(st);
        if self.kind.map(PackageKind::fetch_command).as_ref() == commands.first() {
            println!("package: {PUBLIC_PACKAGE} comes from {REPOSITORY}; where pacman finds no such target, run your ordinary update (`pacman -Syu`) first");
        }
        let line = root_step::one_line(&st.root, &commands);
        if let Some(line) = &line {
            println!("the host is not yet as declared; run this at your own terminal (prepare runs nothing as root):");
            println!("    {line}");
        }
        println!("open root steps: {}", usize::from(line.is_some()));
    }

    /// What `check` says of each package and of each thing it leaves open; returns the failures.
    pub(crate) fn judge(&self, st: &State) -> i32 {
        let mut bad = 0;
        if !self.package.files.is_empty() {
            bad = self.judge_values(st) + self.judge_public(st);
            self.say_unseen(st);
        }
        if let Some(why) = Self::not_offered(st) {
            println!("{why}");
        }
        for c in self.commands(st) {
            let said = format!("root: open, not done yet: {}", as_typed(st, &c));
            println!("{}", not_failing(&said));
        }
        // a line above names the file whenever the installed package is not the declared one, or not as installed
        if let Some(file) = self
            .file(st)
            .filter(|f| (bad > 0 || !self.as_declared()) && !std::path::Path::new(f).exists())
        {
            println!(
                "package {VALUES_PACKAGE}: {file} is not written yet; `lpoco host prepare now` writes it"
            );
        }
        bad
    }

    /// The values package: its version against the declared one, its files, and what stands loose beside them.
    fn judge_values(&self, st: &State) -> i32 {
        let version = &self.version;
        match (&self.installed, self.kind) {
            (Installed::NotMeasured(why), _) => {
                println!("package {VALUES_PACKAGE}: not measured, {why}");
                0
            }
            (Installed::Absent, _) => {
                println!("package {VALUES_PACKAGE}: not installed, declared {version}");
                0
            }
            (Installed::Version(other), Some(kind)) => {
                let again = self.file(st).map(|f| kind.install_command(&f));
                let (files_bad, measured) = judge_files(st, kind, VALUES_PACKAGE, again);
                let paths = self.package.files.iter().map(|f| f.path.as_str());
                let bad = files_bad + self.judge_twins(st, VALUES_PACKAGE, paths);
                if !self.as_declared() {
                    println!("package {VALUES_PACKAGE}: installed {other}, declared {version}");
                } else if bad == 0 && measured {
                    println!("package {VALUES_PACKAGE}: ok, {version} installed as declared");
                } else if bad == 0 {
                    println!("package {VALUES_PACKAGE}: {version} installed as declared; whether its files are unchanged is not measured");
                }
                bad
            }
            (Installed::Version(_), None) => 0,
        }
    }

    /// The public package: there or not, its files, and what stands loose beside them.
    fn judge_public(&self, st: &State) -> i32 {
        match (&self.public, self.kind) {
            (Installed::Version(version), Some(kind)) if !self.old_local() => {
                let (files_bad, measured) = judge_files(st, kind, PUBLIC_PACKAGE, None);
                let bad =
                    files_bad + self.judge_twins(st, PUBLIC_PACKAGE, PUBLIC_FILES.into_iter());
                if bad == 0 && measured {
                    println!("package {PUBLIC_PACKAGE}: ok, {version} installed");
                }
                bad
            }
            _ => {
                println!("package {PUBLIC_PACKAGE}: {}", self.public_state());
                0
            }
        }
    }

    /// A loose file from before the packages beside an installed one of `name` (`installed` are its files) may be
    /// read in its place.
    fn judge_twins<'a>(
        &self,
        st: &State,
        name: &str,
        installed: impl Iterator<Item = &'a str>,
    ) -> i32 {
        let mut bad = 0;
        for path in installed {
            let twin = loose_twin(path);
            let there = self
                .loose
                .iter()
                .find(|l| l.presence == Presence::There && Some(&l.path) == twin.as_ref());
            if let Some(loose) = there {
                bad += 1;
                let rm = ["rm", "-f", "--", &loose.path].map(String::from);
                println!(
                    "package {name}: FAIL, {} is left from before the package beside {path}: `{}`",
                    loose.path,
                    as_typed(st, &rm)
                );
            }
        }
        bad
    }

    /// The loose files nobody can see, once the values are installed: said, not asked for again.
    fn say_unseen(&self, st: &State) {
        if !matches!(self.installed, Installed::Version(_)) {
            return;
        }
        for loose in self.loose.iter().filter(|l| l.presence == Presence::Unseen) {
            let rm = ["rm", "-f", "--", &loose.path].map(String::from);
            println!(
                "package {VALUES_PACKAGE}: not measured, whether {} is left from before the package (only root reads its folder); `{}` takes it out if it is",
                loose.path,
                as_typed(st, &rm)
            );
        }
    }
}

/// The installed files of `name` held against what was installed: the failures, and whether they could be asked
/// about at all. `again` installs the declared ones, where there is such a command.
fn judge_files(
    st: &State,
    kind: PackageKind,
    name: &str,
    again: Option<Vec<String>>,
) -> (i32, bool) {
    let asked = altered_now(kind, name);
    let measured = asked.is_ok();
    let altered = asked.unwrap_or_else(|why| {
        println!("package {name}: not measured, its files: {why}");
        Vec::new()
    });
    let again = again.map_or_else(String::new, |c| {
        format!("; `{}` puts the declared one there", as_typed(st, &c))
    });
    let mut bad = 0;
    for a in altered {
        // a file pacman cannot read is not measured, whatever is declared now: a change of its mode, size or time
        // is a warning of its own
        if a.reason == UNREAD {
            println!("package {name}: not measured, contents of {} (only root reads it); its owner, mode, size and time are as installed", a.path);
            continue;
        }
        bad += 1;
        println!("package {name}: FAIL, {} ({}){again}", a.path, a.reason);
    }
    (bad, measured)
}

fn package_dir(home: &str) -> String {
    format!("{home}/.cache/lpoco-host/package")
}
