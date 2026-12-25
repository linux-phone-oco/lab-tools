//! The init adapter: what a distribution's init needs to start a service named neutrally (design.md section 4). A
//! part says `services = ["rmtfs"]`; the init a distribution names (`init = "openrc"`) turns it into the link or the
//! preset its own tool would make, and the package the init needs for it. A second init is one more type here and
//! one more line in `INITS`; nothing else changes.

use crate::root_links::{self, Enable, File};
use crate::root_tree::RootTree;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// The level a part's services go to, in an init that has levels.
pub const PART_LEVEL: &str = "default";

/// The image's one preset file, which composing writes from every service's line.
pub const PRESET_FILE: &str = "etc/systemd/system-preset/50-osfact.preset";

/// How an init switches one service on in the root: the one shape its own tool would make.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Wired {
    /// A link in the root (OpenRC: `rc-update add`): its path relative to the root and the absolute path it points to.
    Link { path: String, target: String },
    /// A line of a preset file (systemd.preset(5)): the file's path relative to the root and the line.
    Preset { file: String, line: String },
}

impl Wired {
    /// Where the service is wired, in words: said when one service is wired two ways.
    pub fn place(&self) -> String {
        match self {
            Wired::Link { path, .. } => path.clone(),
            Wired::Preset { file, line } => format!("{file}: {line}"),
        }
    }
}

/// What enabling one service puts in the root.
pub struct Wiring {
    pub how: Wired,
    /// The package the init needs for the service, beside the service's own.
    pub package: Option<String>,
}

/// What the init needs to run the firmware-linking script at boot, in its own shapes.
pub struct ServiceFiles {
    /// Where the init reads the service from (an absolute path in the root).
    pub path: String,
    /// The service's text.
    pub body: String,
    /// The file mode: a script is run, a unit is read.
    pub mode: u32,
    /// What the package depends on for the init to run it.
    pub depends: Vec<String>,
    /// The package's post-install script: switches the service on at first install.
    pub post_install: String,
}

pub trait InitSystem {
    /// The service NAME that runs SCRIPT early in boot, before the drivers load, and its switching on at install. FIRST_INSTALL is the
    /// shell condition the distribution says a first install has (`mechanism::first_install_guard`).
    fn early_service(
        &self,
        layer: &str,
        name: &str,
        script: &str,
        description: &str,
        first_install: &str,
    ) -> ServiceFiles;

    /// Enables SERVICE (the init's name for it) of PACKAGE at LEVEL, or says why the init cannot.
    fn enable(&self, service: &str, package: &str, level: &str) -> Result<Wiring, String>;

    /// Whether the init switches a unit on by a preset its package ships (systemd), as against a link in the root (OpenRC).
    fn presets_units(&self) -> bool;

    /// The folders of a root, relative to it, that this init reads and no other part of a system does: a file there is
    /// said to this init. A file under none of them is not the init's to judge.
    fn reads(&self) -> &'static [&'static str];

    /// The file of a root, relative to it, whose mtime this init takes as the earliest the clock can be; none where the
    /// init reads no file of the image for that on its own.
    fn clock_floor(&self) -> Option<&'static str>;

    /// Whether a built ROOT has the service switched on as WIRED says, in this init's own shape: what was found, or
    /// what is missing. A wiring of another init's shape is refused.
    fn switched_on(&self, root: &RootTree, wired: &Wired) -> Result<String, String>;

    /// The commands, in order, that switch on in the tree at ROOT just built the services the image's own FILES wire
    /// for this init, and then ask of each that it is on - none, where what the root holds already starts them
    /// (OpenRC's links) or the image wires no service. Every one of them is the same program.
    fn switch_on_at_build(&self, root: &Path, files: &[File]) -> Vec<Vec<String>>;

    /// Judges what COMMAND, one of `switch_on_at_build`, PRINTED: one that ends 0 may still say its unit is off, and
    /// the build stops there, before an image is written. Nothing to judge where the init runs no command (OpenRC).
    fn judge_switch_on(&self, _command: &[String], _printed: &str) -> Result<(), String> {
        Ok(())
    }

    /// Why NAME cannot be the init's name of a service, where it cannot.
    fn refuses_name(&self, _name: &str) -> Result<(), String> {
        Ok(())
    }

    /// Keeps SERVICE, which a package of ROOT brings, from starting, in this init's own shape: what was done. A service
    /// no package brings is refused: its name is spelled wrong, or its package left the image.
    fn keep_off(&self, root: &RootTree, service: &str) -> Result<String, String>;

    /// Whether SERVICE is in a built ROOT and kept from starting: how, or what still starts it.
    fn kept_off(&self, root: &RootTree, service: &str) -> Result<String, String>;

    /// The file that has SERVICE run at a boot that finds none of FILES (relative to the root), where this init needs
    /// one for that. One of them taken away on purpose stays away.
    fn runs_without(&self, service: &str, files: &[String]) -> Option<File>;
}

/// The wiring is not one this init makes.
fn not_this_inits(init: &str, wired: &Wired) -> String {
    format!("{} is not how {init} switches a service on", wired.place())
}

/// Runlevel links to `/etc/init.d` scripts, each script in the package's `-openrc` subpackage.
struct Openrc;

impl InitSystem for Openrc {
    fn early_service(
        &self,
        layer: &str,
        name: &str,
        script: &str,
        description: &str,
        first_install: &str,
    ) -> ServiceFiles {
        // the sysinit test stays as idempotence on a reinstall; the first-install guard is the distribution's (apk runs post-install on a first install only)
        ServiceFiles {
            path: format!("/etc/init.d/{name}"),
            body: format!(
                "#!/sbin/openrc-run\n# generated by osfact\ndescription=\"{description}\"\n\ndepend() {{\n    need dev\n    before modules hwdrivers\n}}\n\nstart() {{\n    ebegin \"Linking the vendor firmware\"\n    {script}\n    eend $?\n}}\n"
            ),
            mode: 0o755,
            depends: vec!["openrc".to_string()],
            post_install: format!(
                "#!/bin/sh\n# the firmware is wanted when the drivers load: sysinit, on a first install only (an upgrade keeps the runlevel the user chose)\nif command -v rc-update >/dev/null 2>&1 && {first_install} && ! rc-update show sysinit 2>/dev/null | grep -q '^ *{name} '; then\n    rc-update add {name} sysinit || echo \"{layer}: rc-update failed; add the service to sysinit by hand\" >&2\nfi\n"
            ),
        }
    }

    fn presets_units(&self) -> bool {
        false
    }

    fn reads(&self) -> &'static [&'static str] {
        OPENRC_READS
    }

    /// Its `swclock` service sets the clock from a file it saved at shutdown (openrc 0.55, init.d/swclock.in): kept
    /// state, not the image's, and no root switches that service on by itself.
    fn clock_floor(&self) -> Option<&'static str> {
        None
    }

    fn enable(&self, service: &str, package: &str, level: &str) -> Result<Wiring, String> {
        Ok(Wiring {
            how: Wired::Link {
                path: format!("etc/runlevels/{level}/{service}"),
                target: format!("/etc/init.d/{service}"),
            },
            package: Some(format!("{package}-openrc")),
        })
    }

    fn switched_on(&self, root: &RootTree, wired: &Wired) -> Result<String, String> {
        let Wired::Link { path, target } = wired else {
            return Err(not_this_inits("openrc", wired));
        };
        match root.link(path) {
            None => return Err(format!("{path} is not a link in the root")),
            Some(found) if &found != target => {
                return Err(format!("{path} points to {found}, not {target}"))
            }
            Some(_) => {}
        }
        if root.find(target).is_none() {
            return Err(format!(
                "{path} points to {target}, which is not in the root"
            ));
        }
        Ok(format!("{path} -> {target}"))
    }

    fn switch_on_at_build(&self, _root: &Path, _files: &[File]) -> Vec<Vec<String>> {
        Vec::new()
    }

    /// The service taken out of every runlevel (rc-update(8), `--all del`).
    fn keep_off(&self, root: &RootTree, service: &str) -> Result<String, String> {
        script_a_package_brings(root, service)?;
        let links = runlevel_links(root, service)?;
        for link in &links {
            std::fs::remove_file(link).map_err(|e| format!("{}: {e}", link.display()))?;
        }
        Ok(format!(
            "{service} is in no runlevel ({} left)",
            links.len()
        ))
    }

    fn kept_off(&self, root: &RootTree, service: &str) -> Result<String, String> {
        let script = script_a_package_brings(root, service)?;
        match runlevel_links(root, service)?.first() {
            None => Ok(format!("{script} is in no runlevel")),
            Some(link) => Err(format!(
                "{service} is in a runlevel: {}",
                link.strip_prefix(root.dir()).unwrap_or(link).display()
            )),
        }
    }

    /// A service's script asks by itself whether its files are there.
    fn runs_without(&self, _service: &str, _files: &[String]) -> Option<File> {
        None
    }
}

/// Units switched on by a preset (systemd.preset(5)): no levels, the unit comes with the package.
struct Systemd;

impl InitSystem for Systemd {
    fn early_service(
        &self,
        layer: &str,
        name: &str,
        script: &str,
        description: &str,
        first_install: &str,
    ) -> ServiceFiles {
        ServiceFiles {
            path: format!("/usr/lib/systemd/system/{name}.service"),
            body: format!(
                "# generated by osfact\n[Unit]\nDescription={description}\nDefaultDependencies=no\nAfter=systemd-udevd.service\nBefore=systemd-udev-trigger.service sysinit.target\n\n[Service]\nType=oneshot\nRemainAfterExit=yes\nExecStart={script}\n\n[Install]\nWantedBy=sysinit.target\n"
            ),
            mode: 0o644,
            depends: Vec::new(),
            post_install: format!(
                "#!/bin/sh\n# the firmware is wanted when the drivers load: on a first install only (an upgrade keeps what the user chose); a chroot has no running systemd and enables as well\nif command -v systemctl >/dev/null 2>&1 && {first_install}; then\n    systemctl enable {name}.service || echo \"{layer}: systemctl enable failed; enable the service by hand\" >&2\nfi\n"
            ),
        }
    }

    fn presets_units(&self) -> bool {
        true
    }

    fn reads(&self) -> &'static [&'static str] {
        SYSTEMD_READS
    }

    /// The clock is started no earlier than the newest of the built-in epoch, this file's mtime and timesyncd's kept
    /// file (systemd v257, src/core/clock-warp.c `clock_apply_epoch`; the path is EPOCH_CLOCK_FILE,
    /// src/basic/constants.h).
    fn clock_floor(&self) -> Option<&'static str> {
        Some("usr/lib/clock-epoch")
    }

    fn enable(&self, service: &str, _package: &str, level: &str) -> Result<Wiring, String> {
        if level != PART_LEVEL {
            return Err(format!(
                "systemd has no runlevel '{level}' (a service is enabled or not): {service}"
            ));
        }
        self.refuses_name(service)?;
        Ok(Wiring {
            how: Wired::Preset {
                file: PRESET_FILE.to_string(),
                line: format!("{PRESET_ENABLE}{}", unit_of(service)),
            },
            package: None,
        })
    }

    fn switched_on(&self, root: &RootTree, wired: &Wired) -> Result<String, String> {
        let Wired::Preset { file, line } = wired else {
            return Err(not_this_inits("systemd", wired));
        };
        let unit = line
            .strip_prefix(PRESET_ENABLE)
            .ok_or_else(|| format!("{file}: '{line}' enables nothing"))?;
        if !root.read(file)?.lines().any(|l| l == line) {
            return Err(format!("{file} has no line '{line}'"));
        }
        let at = UNIT_PATHS
            .iter()
            .map(|dir| format!("{dir}/{unit}"))
            .find(|path| root.find(path).is_some())
            .ok_or_else(|| {
                format!(
                    "'{line}' in {file}, but the root has no unit {unit} in {}",
                    UNIT_PATHS.join(", ")
                )
            })?;
        let state = enable_state(root, unit)?;
        Ok(format!("'{line}' in {file}, unit {at}, {state}"))
    }

    /// The unit masked (systemctl(1), `mask`: a link to /dev/null under the unit's name in etc/systemd/system), so
    /// neither its own install, another unit nor an upgrade of its package starts it. Not a `disable` line of the
    /// preset: that undoes only the unit's own links, and a unit another one wants would start all the same.
    fn keep_off(&self, root: &RootTree, service: &str) -> Result<String, String> {
        unit_a_package_brings(root, service)?;
        let mask = mask_of(service);
        root_links::enable(root.dir(), &mask)?;
        Ok(format!("{} -> {}", mask.path, mask.target))
    }

    fn kept_off(&self, root: &RootTree, service: &str) -> Result<String, String> {
        let unit = unit_a_package_brings(root, service)?;
        let mask = mask_of(service);
        match root.link(&mask.path) {
            Some(target) if target == mask.target => {
                Ok(format!("unit {unit} is masked by {}", mask.path))
            }
            _ => Err(format!(
                "unit {unit} is not masked: {} is no link to {}",
                mask.path, mask.target
            )),
        }
    }

    /// A drop-in of the service's unit (systemd.unit(5)): its own conditions are taken back, a first boot among them,
    /// and it runs where none of FILES is there. The empty machine id a root is left with makes no first boot
    /// (machine-id(5)), so a unit that waits for one never runs.
    fn runs_without(&self, service: &str, files: &[String]) -> Option<File> {
        let conditions: String = files
            .iter()
            .map(|file| format!("ConditionPathExists=!/{file}\n"))
            .collect();
        Some(File {
            path: format!("{}/{}.d/50-osfact.conf", UNIT_PATHS[0], unit_of(service)),
            content: format!("[Unit]\nConditionFirstBoot=\n{conditions}"),
            mode: 0o644,
        })
    }

    /// The image's preset applied to the units it names, by systemctl on the tree, then each asked to be on
    /// (systemctl(1): `--root`, `preset UNIT...`, `is-enabled`; `enable-only` switches nothing off; a unit the named
    /// ones pull in with `Also=` is switched on with them). A first boot would apply every preset to every unit, the
    /// distribution's own choices over, so the build does not rest on one (decision
    /// 2026-12-03-osfact-switches-its-composed-units-on-at-build); where a root's machine id does make its boot a
    /// first boot, that boot applies the same preset again and changes nothing. The preset file is the one composing
    /// writes, one `enable UNIT` a line (compose.rs, `preset_file`): a path with one owner. A unit without an
    /// `[Install]` section these commands end 0 over (`is-enabled` calls it static): `judge_switch_on` reads the word.
    fn switch_on_at_build(&self, root: &Path, files: &[File]) -> Vec<Vec<String>> {
        let units: Vec<&str> = files
            .iter()
            .filter(|f| f.path == PRESET_FILE)
            .flat_map(|f| f.content.lines())
            .filter_map(|line| line.strip_prefix(PRESET_ENABLE))
            .collect();
        if units.is_empty() {
            return Vec::new();
        }
        let root = root.to_string_lossy();
        let systemctl = |words: &[&str]| -> Vec<String> {
            [SYSTEMCTL, "--root", &root]
                .iter()
                .chain(words)
                .map(|s| s.to_string())
                .collect()
        };
        let preset = [&["preset", PRESET_MODE][..], &units[..]].concat();
        std::iter::once(systemctl(&preset))
            .chain(units.iter().map(|unit| systemctl(&[IS_ENABLED, unit])))
            .collect()
    }

    /// The word `is-enabled` printed, by verify's rule (`STATES_ENABLED`).
    fn judge_switch_on(&self, command: &[String], printed: &str) -> Result<(), String> {
        let [.., asked, unit] = command else {
            return Ok(());
        };
        let state = printed.trim();
        if asked != IS_ENABLED || STATES_ENABLED.contains(&state) {
            return Ok(());
        }
        Err(format!(
            "systemctl --root is-enabled {unit} says '{state}': the preset did not switch it on{}",
            means(state)
        ))
    }

    fn refuses_name(&self, name: &str) -> Result<(), String> {
        match name.strip_suffix(SERVICE_KIND) {
            None => Ok(()),
            Some(stem) => Err(format!(
                "systemd's name of a service is said without {SERVICE_KIND}: '{stem}', not '{name}'"
            )),
        }
    }
}

/// Where a service's script is, or the refusal of one no package brings.
fn script_a_package_brings(root: &RootTree, service: &str) -> Result<String, String> {
    let script = format!("etc/init.d/{service}");
    root.find(&script)
        .map(|_| script.clone())
        .ok_or_else(|| format!("no package of the root brings service {service}: no {script}"))
}

/// The links that start SERVICE, one a runlevel at most, in the order of the runlevels' names: each level is looked up
/// inside the root, so a level that is a link never leads out of it.
fn runlevel_links(root: &RootTree, service: &str) -> Result<Vec<PathBuf>, String> {
    let Some(levels) = root.find("etc/runlevels") else {
        return Ok(Vec::new());
    };
    let unread = |e: std::io::Error| format!("{}: {e}", levels.display());
    let mut links = Vec::new();
    for level in std::fs::read_dir(&levels).map_err(unread)? {
        let name = level.map_err(unread)?.file_name();
        let level = root.find(&format!("etc/runlevels/{}", name.to_string_lossy()));
        let link = level.map(|dir| dir.join(service));
        links.extend(link.filter(|at| std::fs::symlink_metadata(at).is_ok()));
    }
    links.sort();
    links.dedup();
    Ok(links)
}

/// Where a service's unit is, or the refusal of one no package brings. Not the host's own folder: what is there is no
/// package's, and a mask lies there itself. A name that is only another name of a unit is refused naming the unit: with
/// the alias masked the unit still starts.
fn unit_a_package_brings(root: &RootTree, service: &str) -> Result<String, String> {
    let packaged = &UNIT_PATHS[1..];
    let name = unit_of(service);
    let at = packaged
        .iter()
        .map(|dir| format!("{dir}/{name}"))
        .find(|path| root.find(path).is_some())
        .ok_or_else(|| {
            format!(
                "no package of the root brings service {service}: no {name} in {}",
                packaged.join(", ")
            )
        })?;
    let unit = root
        .find(&at)
        .and_then(|file| file.file_name().map(PathBuf::from));
    match unit {
        Some(unit) if unit != Path::new(&name) => Err(format!(
            "service {service} is another name of {}: keep that one off",
            unit.display()
        )),
        _ => Ok(at),
    }
}

/// The link that masks a service's unit.
fn mask_of(service: &str) -> Enable {
    Enable {
        path: format!("{}/{}", UNIT_PATHS[0], unit_of(service)),
        target: "/dev/null".to_string(),
    }
}

/// The unit systemd knows NAME by: one that ends as a unit which starts a service does is that unit
/// (`lpoco-health.timer`), any other - dots and all - is the service of that name.
fn unit_of(name: &str) -> String {
    match CARRIER_KINDS.iter().any(|kind| name.ends_with(kind)) {
        true => name.to_string(),
        false => format!("{name}{SERVICE_KIND}"),
    }
}

/// How the name of a service's unit ends, and those of the units that start one (systemd.timer(5),
/// systemd.socket(5), systemd.path(5)).
const SERVICE_KIND: &str = ".service";
const CARRIER_KINDS: &[&str] = &[".timer", ".socket", ".path"];

/// systemd's own tool for a unit's state, run from the host on a root (`--root`).
const SYSTEMCTL: &str = "systemctl";

/// Applies the `enable` lines of the presets only: a unit the root already runs is never switched off (systemctl(1),
/// `--preset-mode=`).
const PRESET_MODE: &str = "--preset-mode=enable-only";

/// How a preset line starts that switches a unit on (systemd.preset(5)). Not asked here: whether a preset file
/// read before the image's own says otherwise of the same unit (the first matching line of all files wins); where the
/// host has systemctl its answer for the root covers a unit already enabled, not that order.
const PRESET_ENABLE: &str = "enable ";

/// Where an image keeps its system units, relative to the root, first found first (systemd.unit(5), table 1, without
/// the folders made at run time; `lib/` for a root whose /lib is not a link to /usr/lib).
const UNIT_PATHS: &[&str] = &[
    "etc/systemd/system",
    "usr/local/lib/systemd/system",
    "usr/lib/systemd/system",
    "lib/systemd/system",
];

/// What `systemctl is-enabled` prints for a unit that is started at boot, and for one a preset can still switch on
/// (systemctl(1), table "is-enabled output").
const STATES_ENABLED: &[&str] = &["enabled", "enabled-runtime"];
const STATE_DISABLED: &str = "disabled";
/// The word of `systemctl` that asks a unit's state.
const IS_ENABLED: &str = "is-enabled";

/// What a refusal says beside STATE: for a static unit, why and the way on.
fn means(state: &str) -> &'static str {
    match state {
        "static" => ": it has no [Install] section (systemd.unit(5)); where a timer, socket or path carries it, name that unit in the distribution's [names.services]",
        _ => "",
    }
}

/// Where systemd keeps the machine's id, and what it holds when the next boot is the machine's first (machine-id(5),
/// "First boot semantics": a missing file or this word; an empty file is not a first boot).
const MACHINE_ID: &str = "etc/machine-id";
const MACHINE_ID_FIRST_BOOT: &str = "uninitialized";

/// What the host's systemctl says of UNIT in the root, in words - or why the preset line will not start it: a preset is
/// applied at a machine's first boot only, so a unit that is not enabled yet in a root past its first boot stays off,
/// and a unit that is masked or has no `[Install]` section (`static`) no preset switches on. A host without systemctl
/// leaves this unasked, and says so.
fn enable_state(root: &RootTree, unit: &str) -> Result<String, String> {
    let asked = std::process::Command::new(SYSTEMCTL)
        .arg("--root")
        .arg(root.dir())
        .args([IS_ENABLED, unit])
        .output();
    let out = match asked {
        Ok(out) => out,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return Ok("systemctl is not on the host: its state not asked".into())
        }
        Err(e) => return Err(format!("systemctl could not be asked of {unit}: {e}")),
    };
    let state = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if STATES_ENABLED.contains(&state.as_str()) {
        return Ok(format!("systemctl says {state}"));
    }
    if state != STATE_DISABLED {
        return Err(format!(
            "systemctl --root is-enabled {unit} says '{state}' ({}): the preset cannot switch it on{}",
            String::from_utf8_lossy(&out.stderr).trim(),
            means(&state)
        ));
    }
    if root.find(MACHINE_ID).is_none() {
        return Ok(format!("systemctl says {state}, the preset is applied at the first boot ({MACHINE_ID} is absent)"));
    }
    match root.read(MACHINE_ID) {
        Err(e) => Err(e),
        Ok(id) if id.trim() == MACHINE_ID_FIRST_BOOT => Ok(format!(
            "systemctl says {state}, the preset is applied at the first boot ({MACHINE_ID} says {MACHINE_ID_FIRST_BOOT})"
        )),
        Ok(_) => Err(format!(
            "systemctl --root is-enabled {unit} says {state} and {MACHINE_ID} is in the root, so its next boot is not a first boot and applies no preset"
        )),
    }
}

/// What OpenRC alone reads: a service's settings beside its script, the host's settings and the links of its runlevels
/// (openrc-run(8), "FILES": ../conf.d/${RC_SVCNAME}, /etc/rc.conf; rc-update(8): /etc/runlevels). Not etc/init.d: the
/// scripts there systemd reads too, through its SysV generator (systemd-sysv-generator(8), systemd 257: "wrapper
/// .service units for System V init scripts in /etc/init.d/*"), so a script there is not said to one init.
const OPENRC_READS: &[&str] = &["etc/conf.d", "etc/rc.conf", "etc/runlevels"];

/// What systemd alone reads: its own folders, which hold every unit and preset folder an image keeps (systemd.unit(5),
/// table 1; systemd.preset(5), "Synopsis"; `lib/` for a root whose /lib is not a link to /usr/lib).
const SYSTEMD_READS: &[&str] = &[
    "etc/systemd",
    "usr/local/lib/systemd",
    "usr/lib/systemd",
    "lib/systemd",
];

/// Makes an init's adapter.
type Adapter = fn() -> Box<dyn InitSystem>;

/// The inits osfact has an adapter for, by the name a distribution's `init` says.
const INITS: &[(&str, Adapter)] = &[
    ("openrc", || Box::new(Openrc)),
    ("systemd", || Box::new(Systemd)),
];

pub fn for_init(init: &str) -> Result<Box<dyn InitSystem>, String> {
    match INITS.iter().find(|(name, _)| *name == init) {
        Some((_, adapter)) => Ok(adapter()),
        None => Err(format!(
            "osfact knows no init '{init}' (known: {})",
            INITS
                .iter()
                .map(|(name, _)| *name)
                .collect::<Vec<_>>()
                .join(", ")
        )),
    }
}

/// What a distribution's init reads, and what only the other known inits read.
pub struct Reads {
    own: &'static [&'static str],
    others: Vec<(&'static str, &'static [&'static str])>,
}

impl Reads {
    /// For INIT, the distribution's; an init osfact has no adapter for is refused.
    pub fn of(init: &str) -> Result<Reads, String> {
        Ok(Reads {
            own: for_init(init)?.reads(),
            others: INITS
                .iter()
                .filter(|(name, _)| *name != init)
                .map(|(name, adapter)| (*name, adapter().reads()))
                .collect(),
        })
    }

    /// The init that reads PATH (relative to the root) when the distribution's does not: a file there is said to an
    /// init the root does not run, so nothing reads it. None for a path the distribution's init reads or no init does.
    pub fn only_another(&self, path: &str) -> Option<&'static str> {
        let under = |dirs: &[&str]| {
            dirs.iter()
                .any(|dir| std::path::Path::new(path).starts_with(dir))
        };
        if under(self.own) {
            return None;
        }
        self.others
            .iter()
            .find(|(_, dirs)| under(dirs))
            .map(|(name, _)| *name)
    }
}
