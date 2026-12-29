//! The two declarations the host is prepared from: the lab's `lab.toml` and each device's `[host]` table, read and checked.

use crate::family::{FAMILY, OLD_NAMES};
use crate::{clones, releases, timer};
use serde::Deserialize;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// Root is asked for only by `prepare now`, behind sudo with the author's typed password at a terminal: no standing
/// grant.
pub const DEFAULT_ROOT: &str = "sudo";
pub const DEFAULT_DEVICES: &str = "~/Projects/linux-phone-oco/*/device.toml";

#[derive(Deserialize, Debug, Clone)]
#[serde(untagged)]
pub enum ToolPin {
    /// `lpoco = "0.2.0"`: the family, installed with cargo from its release tags.
    Version(String),
    /// A script of another repository at a commit. `version` is a label for the reader only: a script is judged by its
    /// `rev` stamp, never by `--version`.
    Script {
        git: String,
        path: String,
        rev: String,
        version: String,
    },
    /// A release asset of another project's GitHub repository at a tag, installed only when its `.sha256` matches
    /// (`repository = "owner/name"`, `tag`, `asset`); never built, so a release without it installs nothing.
    Release {
        repository: String,
        tag: String,
        asset: String,
        /// For a release that ships a tar.gz and one file of `HASH  NAME` lines, not a bare binary with a `.sha256`:
        /// the checksums file's name in the release; the asset is then the archive and `member` the file installed.
        checksums: Option<String>,
        /// For a release that ships an archive and no checksums file (shellcheck): the archive's own sha256, pinned
        /// here, 64 hex digits; `member` is then the path of the file inside the archive (folders allowed).
        sha256: Option<String>,
        /// The file of the archive installed as the tool (with `checksums` or `sha256`).
        member: Option<String>,
        /// User timers the tag ships under `packaging/systemd/NAME.service` and `NAME.timer`: written as user units and enabled.
        #[serde(default)]
        timers: Vec<String>,
        /// Where, under the lab user's home, the timers' environment file is written (mode 600) from `env`.
        env_file: Option<String>,
        /// `KEY = "value"` lines of that file; a leading `~/` in a value is the home.
        #[serde(default)]
        env: BTreeMap<String, String>,
    },
}

/// `devices = "glob"` or `devices = ["glob", ...]`: where the device manifests are.
#[derive(Deserialize, Debug, Clone)]
#[serde(untagged)]
pub enum Devices {
    One(String),
    Many(Vec<String>),
}

impl Devices {
    pub fn patterns(&self) -> Vec<String> {
        match self {
            Devices::One(s) => vec![s.clone()],
            Devices::Many(v) => v.clone(),
        }
    }
}

#[derive(Deserialize, Debug, Default, Clone)]
#[serde(deny_unknown_fields)]
pub struct Lab {
    pub devices: Option<Devices>,
    pub root: Option<String>,
    /// A group the lab user already holds: each gadget node gets it and mode 0660, so access does not wait on the seat's uaccess ACL.
    pub gadget_group: Option<String>,
    #[serde(default)]
    pub tools: BTreeMap<String, ToolPin>,
    /// `[follow]`: the host follows the family's releases by itself (`lpoco host follow`, run by a user timer).
    pub follow: Option<Follow>,
    /// `[clones]`: the shared clones kept at origin/main by a user timer (`lpoco host clones`).
    pub clones: Option<Clones>,
    /// `[releases]`: a waiting release PR of these repositories landed by a user timer (`lpoco host releases`).
    pub releases: Option<Releases>,
}

#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct Releases {
    /// Clones under the lab user's home (`~/Projects/linux-phone-oco/lab-tools`) whose release PR is landed.
    pub repos: Vec<String>,
    /// How often the timer looks, as systemd says it: `5min`.
    pub every: String,
    /// The longest one run may take, the same way (`120min`): a release that queues behind a landing waits for its
    /// turn inside it. Unset is the unit's own 30min.
    pub limit: Option<String>,
}

#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct Clones {
    /// Folders under the lab user's home (`~/Projects/linux-phone-oco`): each is a clone, or holds clones.
    pub folders: Vec<String>,
    /// How often the timer looks, as systemd says it: `15min`.
    pub every: String,
}

#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct Follow {
    /// How often the timer looks, as systemd says it: `15min`.
    pub every: String,
    /// When a follow may install, local time, `02:00-05:00` (it may cross midnight); any time when none is given.
    pub window: Option<String>,
}

pub use lpoco_manifest::{Access, Gadget, HostTable};

/// What the host needs from one device's manifest.
#[derive(Debug, Clone)]
pub struct Device {
    pub path: PathBuf,
    pub codename: String,
    pub host: HostTable,
    pub lpoco_pin: Option<String>,
    pub fastboot_serial: Option<String>,
    /// The phone's own address on its USB network (the manifest's first `[connection] addresses`): where the lab's side of it is found.
    pub usb_address: Option<String>,
    /// `[connection] shell_port`: where the phone is asked whether it answers.
    pub shell_port: Option<u16>,
    /// The serial and the manufacturer string of `[boot.gadget]`, what the gadget the bring-up init makes shows on the bus.
    pub boot_gadget: Option<(String, String)>,
    /// Files the manifest puts on the phone (`[[flash.overlay]]`, `[[provision.install]]`).
    pub pieces: Vec<Piece>,
    /// Config files the phone keeps outside any git (`[[user_config]]`), each against its package default or the base's copy.
    pub user_configs: Vec<lpoco_manifest::UserConfig>,
}

/// One declared phone-side file: `from` in the device repository, `to` on the phone (a `root:` prefix, the image's root, is dropped).
#[derive(Debug, Clone, PartialEq)]
pub struct Piece {
    pub from: String,
    pub to: String,
}

/// A lab declaration already read: `path` names it, `text` is what it says (the working file, or origin/main's).
pub fn parse_lab(path: &Path, text: &str) -> Result<Lab, String> {
    let lab: Lab = toml::from_str(text).map_err(|e| format!("{}: {e}", path.display()))?;
    validate_lab(&lab).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(lab)
}

pub fn read_device(path: &Path) -> Result<Device, String> {
    let text = std::fs::read_to_string(path)
        .map_err(|e| format!("cannot read {}: {e}", path.display()))?;
    parse_device(path, &text)
}

/// A device manifest already read: `path` names it, `text` is what it says (the working file, or origin/main's).
pub fn parse_device(path: &Path, text: &str) -> Result<Device, String> {
    let v: toml::Value = toml::from_str(text).map_err(|e| format!("{}: {e}", path.display()))?;
    let m =
        lpoco_manifest::Manifest::parse(text).map_err(|e| format!("{}: {e}", path.display()))?;
    let str_at = |t: &str, k: &str| {
        v.get(t)
            .and_then(|t| t.get(k))
            .and_then(|x| x.as_str())
            .map(str::to_string)
    };
    let codename = str_at("device", "codename")
        .ok_or_else(|| format!("{}: [device] codename is missing", path.display()))?;
    let host = m.host.clone();
    let at = |e: String| format!("{}: {e}", path.display());
    safe_word("codename", &codename).map_err(at)?;
    for g in &host.gadget {
        // the serial is a phone's own: it is never printed, not even a refused one
        safe_word("gadget serial", &g.serial).map_err(|_| {
            at(
                "a gadget serial must be letters, digits, '.', '_' or '-', and not start with '-'"
                    .into(),
            )
        })?;
        if let Some(n) = &g.net_name {
            safe_word("gadget net_name", n).map_err(at)?;
            if n.len() > 15 || n == "." {
                return Err(at(format!(
                    "gadget net_name {n:?} is longer than 15 characters, an interface name's limit"
                )));
            }
        }
    }
    for g in &host.gadget {
        if let Some(a) = &g.net_address {
            if g.net_name.is_none() {
                return Err(at("gadget net_address needs a net_name: the link config matches the interface by that name".into()));
            }
            valid_cidr(a).map_err(|e| at(format!("gadget net_address {a:?}: {e}")))?;
        }
    }
    let mut names: Vec<&String> = Vec::new();
    for n in host.gadget.iter().filter_map(|g| g.net_name.as_ref()) {
        if names.contains(&n) {
            return Err(at(format!("gadget net_name {n:?} is declared twice")));
        }
        names.push(n);
    }
    for m in &host.modules {
        safe_word("module", m).map_err(at)?;
    }
    for c in &host.commands {
        safe_word("command", c).map_err(at)?;
    }
    for t in &host.targets {
        safe_word("target", t).map_err(at)?;
    }
    let boot_gadget = m.boot.as_ref().and_then(|b| b.gadget.as_ref()).map(|g| {
        (
            g.serial.as_str().to_string(),
            g.manufacturer.as_str().to_string(),
        )
    });
    // udev reads these characters in a match as a pattern, not as the string's own
    if let Some((_, maker)) = &boot_gadget {
        if maker.contains(['*', '?', '[', '|']) {
            return Err(at(format!(
                "[boot.gadget] manufacturer {maker:?} holds a character udev reads as a pattern"
            )));
        }
    }
    Ok(Device {
        path: path.to_path_buf(),
        codename,
        host,
        lpoco_pin: str_at("tools", "lpoco"),
        fastboot_serial: str_at("fastboot", "serial"),
        usb_address: v
            .get("connection")
            .and_then(|c| c.get("addresses"))
            .and_then(|a| a.as_array())
            .and_then(|a| a.first())
            .and_then(|a| a.as_str())
            .map(str::to_string),
        shell_port: m.connection.as_ref().and_then(|c| c.shell_port),
        boot_gadget,
        pieces: pieces_of(&v),
        user_configs: m.user_config.clone(),
    })
}

pub fn expand_home(s: &str, home: &str) -> String {
    match s.strip_prefix("~/") {
        Some(rest) => format!("{home}/{rest}"),
        None => s.to_string(),
    }
}

pub fn find_devices(patterns: &[String], home: &str) -> Result<Vec<PathBuf>, String> {
    let mut v: Vec<PathBuf> = Vec::new();
    for pattern in patterns {
        let found = glob::glob(&expand_home(pattern, home))
            .map_err(|e| format!("devices {pattern}: {e}"))?
            .flatten();
        v.extend(found);
    }
    v.sort();
    v.dedup();
    Ok(v)
}

/// One manifest per codename: a lab keeps several clones and worktrees of a device's repository, and the host
/// is prepared once per device. A clone that declares no `[host]` is passed over; of those that do, the first
/// path wins and a later one that declares something else is named.
pub fn one_per_codename(devices: Vec<Device>) -> (Vec<Device>, Vec<String>) {
    let mut kept: Vec<Device> = Vec::new();
    let mut notes = Vec::new();
    for d in devices {
        let empty = d.host == HostTable::default();
        match kept.iter().position(|k| k.codename == d.codename) {
            None => kept.push(d),
            Some(i) => {
                let k_empty = kept[i].host == HostTable::default();
                if k_empty && !empty {
                    kept[i] = d;
                } else if !empty && kept[i].host != d.host {
                    notes.push(format!(
                        "{} declares another [host] than {} for {}: ignored",
                        d.path.display(),
                        kept[i].path.display(),
                        d.codename
                    ));
                }
            }
        }
    }
    (kept, notes)
}

/// An IPv4 address with its prefix, `a.b.c.d/n`, n from 1 to 32: nothing else reaches a link file.
pub fn valid_cidr(s: &str) -> Result<(), String> {
    let (a, n) = s.split_once('/').ok_or("not a.b.c.d/n")?;
    a.parse::<std::net::Ipv4Addr>()
        .map_err(|_| "not an IPv4 address".to_string())?;
    match n.parse::<u8>() {
        Ok(p) if (1..=32).contains(&p) && n.chars().all(|c| c.is_ascii_digit()) => Ok(()),
        _ => Err("the prefix is not 1 to 32".into()),
    }
}

/// A word that reaches a root command, a file name or a udev rule: letters, digits, `.`, `_`, `-`, not leading `-`.
pub fn safe_word(what: &str, s: &str) -> Result<(), String> {
    let ok = !s.is_empty()
        && s != ".."
        && !s.starts_with('-')
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || "._-".contains(c));
    if ok {
        Ok(())
    } else {
        Err(format!(
            "{what} {s:?} must be letters, digits, '.', '_' or '-', and not start with '-'"
        ))
    }
}

fn validate_lab(lab: &Lab) -> Result<(), String> {
    if let Some(f) = &lab.follow {
        timer::valid_every("[follow]", &f.every)?;
        if let Some(w) = &f.window {
            timer::parse_window("[follow]", w)?;
        }
    }
    if let Some(r) = &lab.releases {
        releases::valid(r)?;
    }
    if let Some(c) = &lab.clones {
        clones::valid(c)?;
    }
    if let Some(g) = &lab.gadget_group {
        safe_word("gadget_group", g)?;
    }
    for (name, pin) in &lab.tools {
        safe_word("tool name", name)?;
        match pin {
            ToolPin::Version(v) if name == "lpoco" => {
                if !full_version(v) {
                    return Err(format!(
                        "[tools] lpoco = {v:?} must be a full X.Y.Z: it names the release tags"
                    ));
                }
            }
            ToolPin::Version(v) if v == "unknown" => {}
            ToolPin::Version(v) => {
                return Err(format!("[tools] {name} = {v:?}: a bare version is for lpoco only; give git, path, rev and version, or \"unknown\" when it has no source yet"));
            }
            ToolPin::Script {
                git,
                path,
                rev,
                version,
            } => {
                for (w, s) in [("git", git), ("rev", rev), ("version", version)] {
                    if s.chars().any(|c| c.is_whitespace() || c.is_control())
                        || s.starts_with('-')
                        || s.is_empty()
                    {
                        return Err(format!("[tools.{name}] {w} {s:?} is not usable"));
                    }
                }
                if path.starts_with('/') || path.split('/').any(|c| c == "..") {
                    return Err(format!(
                        "[tools.{name}] path {path:?} must stay inside the repository"
                    ));
                }
            }
            ToolPin::Release {
                repository,
                tag,
                asset,
                checksums,
                sha256,
                member,
                timers,
                env_file,
                env,
            } => {
                match (checksums, sha256, member) {
                    (None, None, None) => {}
                    (Some(_), Some(_), _) => {
                        return Err(format!(
                            "[tools.{name}] checksums and sha256 both name the archive's hash: give one"
                        ))
                    }
                    (Some(c), None, Some(m)) => {
                        for (w, s) in [("checksums", c), ("member", m)] {
                            if s.is_empty()
                                || s.starts_with('-')
                                || s.contains(['/', '?', '#', '%', '\\'])
                                || s.contains("..")
                                || s.chars().any(|c| c.is_whitespace() || c.is_control())
                            {
                                return Err(format!(
                                    "[tools.{name}] {w} {s:?} must be one plain file name"
                                ));
                            }
                        }
                    }
                    (None, Some(sha), Some(m)) => {
                        if sha.len() != 64 || !sha.chars().all(|c| c.is_ascii_hexdigit()) {
                            return Err(format!(
                                "[tools.{name}] sha256 {sha:?} must be 64 hex digits"
                            ));
                        }
                        // folders are allowed (the archive's own top folder), a way out of the work folder is not
                        if m.starts_with('-')
                            || m.split('/').any(|c| c.is_empty() || c == "." || c == "..")
                            || m.contains(['?', '#', '%', '\\'])
                            || m.chars().any(|c| c.is_whitespace() || c.is_control())
                        {
                            return Err(format!(
                                "[tools.{name}] member {m:?} must be a path of plain names inside the archive"
                            ));
                        }
                    }
                    (Some(_), None, None) => {
                        return Err(format!(
                            "[tools.{name}] checksums needs member: the file of the archive to install"
                        ))
                    }
                    (None, Some(_), None) => {
                        return Err(format!(
                            "[tools.{name}] sha256 needs member: the file of the archive to install"
                        ))
                    }
                    (None, None, Some(_)) => {
                        return Err(format!(
                            "[tools.{name}] member needs checksums (the release's file of hashes) or sha256 (the archive's)"
                        ))
                    }
                }
                for (w, s) in [("repository", repository), ("tag", tag), ("asset", asset)] {
                    if s.chars().any(|c| c.is_whitespace() || c.is_control())
                        || s.starts_with('-')
                        || s.is_empty()
                    {
                        return Err(format!("[tools.{name}] {w} {s:?} is not usable"));
                    }
                }
                let url_unsafe = |s: &str| s.contains(['?', '#', '%', '\\']);
                if repository.matches('/').count() != 1
                    || repository.split('/').any(|c| c.is_empty() || c == "..")
                    || url_unsafe(repository)
                {
                    return Err(format!(
                        "[tools.{name}] repository {repository:?} must be owner/name"
                    ));
                }
                for (w, s) in [("tag", tag), ("asset", asset)] {
                    if s.contains('/') || s.contains("..") || url_unsafe(s) {
                        return Err(format!(
                            "[tools.{name}] {w} {s:?} must be one path word of the release's URL"
                        ));
                    }
                }
                valid_timers(name, timers, env_file.as_deref(), env)?;
                if FAMILY.contains(&name.as_str()) || OLD_NAMES.iter().any(|(o, _)| o == name) {
                    return Err(format!(
                        "[tools.{name}] is a program of the lpoco family: pin it with `lpoco`"
                    ));
                }
            }
        }
    }
    Ok(())
}

/// A tool's declared user timers: unit names that are one word, an env file that stays under the home, env keys
/// that are variable names and values on one line; an `env` without a file, or a file without timers, has nothing to be for.
fn valid_timers(
    tool: &str,
    timers: &[String],
    env_file: Option<&str>,
    env: &BTreeMap<String, String>,
) -> Result<(), String> {
    let at = |what: &str, why: String| format!("[tools.{tool}] {what}: {why}");
    for t in timers {
        safe_word("timer", t).map_err(|e| at("timers", e))?;
    }
    if timers.is_empty() && (env_file.is_some() || !env.is_empty()) {
        return Err(at(
            "env_file",
            "an env file is for the timers; declare `timers` too".into(),
        ));
    }
    if !env.is_empty() && env_file.is_none() {
        return Err(at(
            "env",
            "needs `env_file`, the file it is written to".into(),
        ));
    }
    if let Some(f) = env_file {
        if f.is_empty()
            || f.starts_with('/')
            || f.split('/').any(|c| c.is_empty() || c == "..")
            || f.chars()
                .any(|c| c.is_whitespace() || c.is_control() || c == '%')
        {
            return Err(at(
                "env_file",
                format!("{f:?} must be a path under the home, without '..'"),
            ));
        }
    }
    for (k, v) in env {
        let key_ok = !k.is_empty()
            && !k.starts_with(|c: char| c.is_ascii_digit())
            && k.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
        if !key_ok {
            return Err(at("env", format!("{k:?} is not a variable name")));
        }
        if v.contains(['\n', '\r']) {
            return Err(at("env", format!("{k} must be on one line")));
        }
        // systemd reads EnvironmentFile values with quotes and a trailing backslash as continuation
        if v.chars().any(|c| c.is_control() || c == '"' || c == '\'') || v.ends_with('\\') {
            return Err(at(
                "env",
                format!("{k}: a value may hold no control character, quote or trailing backslash"),
            ));
        }
    }
    Ok(())
}

fn full_version(v: &str) -> bool {
    let p: Vec<&str> = v.split('.').collect();
    p.len() == 3
        && p.iter()
            .all(|x| !x.is_empty() && x.chars().all(|c| c.is_ascii_digit()))
}

fn pieces_of(v: &toml::Value) -> Vec<Piece> {
    let list = |path: &[&str]| {
        let mut at = Some(v);
        for k in path {
            at = at.and_then(|t| t.get(*k));
        }
        at.and_then(|a| a.as_array()).cloned().unwrap_or_default()
    };
    let mut out = Vec::new();
    for e in list(&["flash", "overlay"])
        .iter()
        .chain(list(&["provision", "install"]).iter())
    {
        let get = |k: &str| e.get(k).and_then(|x| x.as_str());
        if let (Some(from), Some(to)) = (get("from"), get("to")) {
            out.push(Piece {
                from: from.into(),
                to: to.strip_prefix("root:").unwrap_or(to).into(),
            });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::dev;

    #[test]
    fn a_clone_without_host_gives_way_and_a_conflict_is_named() {
        let (k, n) = one_per_codename(vec![
            dev("a", None),
            dev("b", Some("s")),
            dev("c", Some("s")),
            dev("d", Some("t")),
        ]);
        assert_eq!(k.len(), 1);
        assert_eq!(k[0].path, PathBuf::from("b"));
        assert_eq!(n.len(), 1, "{n:?}");
    }
}
