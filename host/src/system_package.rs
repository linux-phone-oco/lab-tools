//! How the host stands to the package of its system files: what is declared, what its package manager says is
//! installed, what earlier versions left loose in /etc, and the one root step that closes the difference. `plan`,
//! `check`, `prepare` and `revoke` read it here; `prepare` writes the package's file. Nothing here runs as root.

use crate::host_files::{recorded_files, replace_file};
use crate::measure::{gadget_group, kernel_modules_present, module_loaded, on_path};
use crate::state::State;
use lpoco_host::check_answer::not_failing;
use lpoco_host::package::{loose_twin, Package, PackageKind, PACKAGE};
use lpoco_host::pacman::{self, Installed, UNREAD};
use lpoco_host::root_step::{self, Loose, Presence};
use lpoco_host::{modules_of, LinkManager, OLD_NM_DIR, UDEV_DIR};
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::process::Command as Proc;

/// What a host without a package kind is told.
const NO_KIND: &str = "no pacman on PATH (the only package kind built so far)";

pub(crate) struct System {
    pub(crate) package: Package,
    /// None: this host has none of the package kinds that are built
    pub(crate) kind: Option<PackageKind>,
    pub(crate) installed: Installed,
    /// what stands loose where the package now puts it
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
    let installed = kind.map_or_else(|| Installed::NotMeasured(NO_KIND.into()), installed_now);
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
        kind,
        installed,
        loose,
        modprobe,
    }
}

/// A root command as a person pastes it: behind the root prefix as it is declared.
pub(crate) fn as_typed(st: &State, cmd: &[String]) -> String {
    root_step::one_line(&st.root, &[cmd.to_vec()]).unwrap_or_default()
}

fn installed_now(kind: PackageKind) -> Installed {
    match kind {
        PackageKind::Pacman => match Proc::new("pacman")
            .args(["-Q", PACKAGE])
            .env("LC_ALL", "C")
            .output()
        {
            Ok(o) => pacman::installed(
                o.status.success(),
                &String::from_utf8_lossy(&o.stdout),
                &String::from_utf8_lossy(&o.stderr),
            ),
            Err(e) => Installed::NotMeasured(format!("cannot run pacman: {e}")),
        },
    }
}

/// The files of the installed package its manager does not find as installed; an error when it cannot be asked.
fn altered_now(kind: PackageKind) -> Result<Vec<pacman::Altered>, String> {
    match kind {
        PackageKind::Pacman => {
            let o = Proc::new("pacman")
                .args(["-Qkk", PACKAGE])
                .env("LC_ALL", "C")
                .output()
                .map_err(|e| format!("cannot run pacman: {e}"))?;
            let said = [o.stdout, o.stderr].concat();
            let altered = pacman::altered(&String::from_utf8_lossy(&said));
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

/// The places a version before the package wrote what this one holds, and the rule file of each declared phone
/// (one that now gives no rule was still written, holding none).
fn loose_files(st: &State, package: &Package, not_yet_installed: bool) -> Vec<Loose> {
    let mut places: Vec<String> = package
        .files
        .iter()
        .filter_map(|f| loose_twin(&f.path))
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
    /// Where `prepare now` writes the package's file; None when there is no file to write.
    pub(crate) fn file(&self, st: &State) -> Option<String> {
        let kind = self
            .kind
            .filter(|_| !self.package.files.is_empty() && st.held.is_empty())?;
        Some(format!(
            "{}/{}",
            package_dir(&st.home),
            kind.file_name(&self.package)
        ))
    }

    /// Declared files that nothing on this host can deliver.
    pub(crate) fn undelivered(&self) -> bool {
        self.kind.is_none() && !self.package.files.is_empty()
    }

    fn as_declared(&self) -> bool {
        self.installed == Installed::Version(self.package.version())
    }

    /// Why the package is not offered: a phone's declaration is left out of it, so installing it would take that
    /// phone's files off the host.
    pub(crate) fn not_offered(st: &State) -> Option<String> {
        (!st.held.is_empty()).then(|| {
            format!(
                "package {PACKAGE}: not offered while {} is held back (the lab's pin of lpoco does not meet its own): the package would not hold its files",
                st.held.join(", ")
            )
        })
    }

    /// Takes back what the lab put on this host: the package where one is installed, and every loose file from
    /// before it.
    pub(crate) fn take_back(&self) -> Vec<Vec<String>> {
        let remove = self
            .kind
            .filter(|_| self.installed != Installed::Absent)
            .map(PackageKind::remove_command);
        root_step::take_back(remove, &self.loose)
    }

    /// The commands of the one root step. With nothing that can deliver the package, or a phone left out of it,
    /// nothing loose is taken out: it is what the host still stands on.
    pub(crate) fn commands(&self, st: &State) -> Vec<Vec<String>> {
        let offered = self.kind.filter(|_| st.held.is_empty());
        // no file while a phone is held back, so no install either
        let install = offered
            .zip(self.file(st))
            .filter(|_| !self.as_declared())
            .map(|(kind, file)| kind.install_command(&file));
        let loose: &[Loose] = if offered.is_some() { &self.loose } else { &[] };
        // an install restarts the module loader itself
        let modprobe: &[String] = if install.is_some() {
            &[]
        } else {
            &self.modprobe
        };
        root_step::root_commands(install, loose, modprobe)
    }

    /// The word the plan puts beside the package's name and version.
    pub(crate) fn state(&self) -> String {
        match &self.installed {
            Installed::Absent => "not installed".into(),
            Installed::NotMeasured(why) => format!("not measured, {why}"),
            Installed::Version(_) if self.as_declared() => "installed as declared".into(),
            Installed::Version(other) => format!("installed: {other}"),
        }
    }

    /// The package's file, built and put where only this user reads it, the older ones and the stage folder of the
    /// versions before the package taken away: each holds the phones' serials.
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
        replace_file(&file, &kind.archive(&self.package)?, 0o600).map_err(said)
    }

    /// The package as written and the one step left to a person; the last line is its count, for a program.
    pub(crate) fn say_step(&self, st: &State) {
        if let Some(file) = self.file(st) {
            println!(
                "package: {PACKAGE} {} is at {file}; it holds this lab's serials, keep it on this machine",
                self.package.version()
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
        let line = root_step::one_line(&st.root, &self.commands(st));
        if let Some(line) = &line {
            println!("the host is not yet as declared; run this at your own terminal (prepare runs nothing as root):");
            println!("    {line}");
        }
        println!("open root steps: {}", usize::from(line.is_some()));
    }

    /// What `check` says of the package and of each thing it leaves open; returns the failures.
    pub(crate) fn judge(&self, st: &State) -> i32 {
        let version = self.package.version();
        let bad = match (&self.installed, self.kind) {
            _ if self.package.files.is_empty() => 0,
            (Installed::NotMeasured(why), _) => {
                println!("package {PACKAGE}: not measured, {why}");
                0
            }
            (Installed::Absent, _) => {
                println!("package {PACKAGE}: not installed, declared {version}");
                0
            }
            (Installed::Version(other), Some(kind)) => {
                let (bad, files_measured) = self.judge_installed(st, kind);
                if !self.as_declared() {
                    println!("package {PACKAGE}: installed {other}, declared {version}");
                } else if bad == 0 && files_measured {
                    println!("package {PACKAGE}: ok, {version} installed as declared");
                } else if bad == 0 {
                    println!("package {PACKAGE}: {version} installed as declared; whether its files are unchanged is not measured");
                }
                bad
            }
            (Installed::Version(_), None) => 0,
        };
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
                "package {PACKAGE}: {file} is not written yet; `lpoco host prepare now` writes it"
            );
        }
        bad
    }

    /// The installed files held against what was installed, and against what stands loose beside them: the failures,
    /// and whether the files could be asked about at all.
    fn judge_installed(&self, st: &State, kind: PackageKind) -> (i32, bool) {
        let mut bad = 0;
        let asked = altered_now(kind);
        let measured = asked.is_ok();
        let altered = asked.unwrap_or_else(|why| {
            println!("package {PACKAGE}: not measured, its files: {why}");
            Vec::new()
        });
        for a in altered {
            // a file pacman cannot read is not measured, whatever is declared now: a change of its mode, size or time
            // is a warning of its own
            if a.reason == UNREAD {
                println!("package {PACKAGE}: not measured, contents of {} (only root reads it); its owner, mode, size and time are as installed", a.path);
                continue;
            }
            bad += 1;
            let again = self.file(st).map_or_else(String::new, |f| {
                format!(
                    "; `{}` puts the declared one there",
                    as_typed(st, &kind.install_command(&f))
                )
            });
            println!("package {PACKAGE}: FAIL, {} ({}){again}", a.path, a.reason);
        }
        for loose in self.loose.iter().filter(|l| l.presence == Presence::There) {
            let twin = self
                .package
                .files
                .iter()
                .find(|f| loose_twin(&f.path).as_deref() == Some(loose.path.as_str()));
            if let Some(twin) = twin {
                bad += 1;
                let rm = ["rm", "-f", "--", &loose.path].map(String::from);
                println!(
                    "package {PACKAGE}: FAIL, {} is left from before the package beside {}: `{}`",
                    loose.path,
                    twin.path,
                    as_typed(st, &rm)
                );
            }
        }
        for loose in self.loose.iter().filter(|l| l.presence == Presence::Unseen) {
            let rm = ["rm", "-f", "--", &loose.path].map(String::from);
            println!(
                "package {PACKAGE}: not measured, whether {} is left from before the package (only root reads its folder); `{}` takes it out if it is",
                loose.path,
                as_typed(st, &rm)
            );
        }
        (bad, measured)
    }
}

fn package_dir(home: &str) -> String {
    format!("{home}/.cache/lpoco-host/package")
}
