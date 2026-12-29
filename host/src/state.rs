//! Everything the verbs need, read once: the lab's declaration and each device's `[host]` table (each read from
//! its clone's origin/main), the places the invocation names, the token.

use crate::cli::Contract;
use crate::github::token_of;
use argenv_resolve::{InputResolveExt, Resolution};
use lpoco_host::{
    asset_fits, expand_home, find_devices, one_per_codename, parse_device, parse_lab, pin_misses,
    Device, Devices, Lab, DEFAULT_DEVICES, DEFAULT_ROOT, FAMILY_URL,
};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command as Proc;
use std::time::UNIX_EPOCH;

/// Everything the verbs need, read once.
pub(crate) struct State {
    pub(crate) home: String,
    pub(crate) user: Option<String>,
    pub(crate) path: String,
    pub(crate) root: Vec<String>,
    pub(crate) devices: Vec<Device>,
    /// every manifest found, before one-per-codename: the watchers go by lab repository folder
    pub(crate) found: Vec<Device>,
    pub(crate) missed: Vec<String>,
    /// phones the lab's pin does not meet that declare something for the host: left out of `devices`
    pub(crate) held: Vec<String>,
    pub(crate) reads: Vec<String>,
    /// the newest change of the declaring files read, in Unix seconds: what dates the values package
    pub(crate) declared_at: u64,
    pub(crate) lab_path: String,
    /// where follow reads the releases list
    pub(crate) releases_url: String,
    /// the git remote follow reads the family's tags from (None: only the releases list)
    pub(crate) tags_url: Option<String>,
    /// the token follow asks GitHub's API with (GITHUB_TOKEN); None: unauthenticated
    pub(crate) token: Option<String>,
    /// the time of day follow judges its window by, HH:MM; None: the system clock
    pub(crate) clock: Option<String>,
    pub(crate) lab: Lab,
    pub(crate) fs_root: String,
    /// where release assets are fetched from; None when this host fits none (then cargo builds)
    pub(crate) release_base: Option<String>,
    /// where other projects' releases are (a tool pinned by repository, tag and asset)
    pub(crate) github: String,
}

pub(crate) fn load(r: &Resolution) -> Result<State, String> {
    let home = Contract::HOME.get_from(r).ok_or("HOME is not set")?;
    let lab_path = absolute(
        &Contract::LAB
            .get_from(r)
            .unwrap_or_else(|| default_lab(&home)),
    );
    let lab_read = declared_text(Path::new(&lab_path))?;
    let lab = parse_lab(Path::new(&lab_path), &lab_read.text)?;
    let root = Contract::ROOT
        .get_from(r)
        .or_else(|| lab.root.clone())
        .unwrap_or_else(|| DEFAULT_ROOT.to_string());
    let patterns = lab
        .devices
        .as_ref()
        .map(Devices::patterns)
        .unwrap_or_else(|| vec![DEFAULT_DEVICES.to_string()]);
    let mut devices = Vec::new();
    let mut reads: Vec<String> = lab_read.how.into_iter().collect();
    let mut declared_at = lab_read.changed;
    for p in find_devices(&patterns, &home)? {
        let read = declared_text(&p)?;
        reads.extend(read.how);
        declared_at = declared_at.max(read.changed);
        devices.push(parse_device(&p, &read.text)?);
    }
    let found = devices.clone();
    let (devices, mut notes) = one_per_codename(devices);
    let mut devices = devices;
    let misses = pin_misses(&lab, &devices);
    let mut missed: Vec<String> = misses.iter().map(|(_, m)| m.clone()).collect();
    missed.append(&mut notes);
    let held = misses
        .iter()
        .filter(|(d, _)| !d.host.gadget.is_empty() || !d.host.modules.is_empty())
        .map(|(d, _)| d.codename.clone())
        .collect();
    let skip: Vec<PathBuf> = misses.iter().map(|(d, _)| d.path.clone()).collect();
    devices.retain(|d| !skip.contains(&d.path));
    Ok(State {
        lab_path: lab_path.clone(),
        clock: Contract::CLOCK.get_from(r),
        token: token_of(Contract::TOKEN.get_from(r))?,
        tags_url: Contract::TAGS.get_from(r).or_else(|| {
            Contract::RELEASES
                .get_from(r)
                .is_none()
                .then(|| FAMILY_URL.to_string())
        }),
        releases_url: Contract::RELEASES.get_from(r).unwrap_or_else(|| {
            "https://api.github.com/repos/linux-phone-oco/lab-tools/releases?per_page=100"
                .to_string()
        }),
        path: Contract::PATH.get_from(r).unwrap_or_default(),
        fs_root: Contract::FS_ROOT.get_from(r).unwrap_or_default(),
        release_base: asset_fits(std::env::consts::OS, std::env::consts::ARCH).then(|| {
            Contract::RELEASE_BASE
                .get_from(r)
                .unwrap_or_else(|| format!("{FAMILY_URL}/releases/download"))
        }),
        github: Contract::GITHUB
            .get_from(r)
            .unwrap_or_else(|| "https://github.com".to_string()),
        user: Contract::USER.get_from(r),
        home,
        root: root.split_whitespace().map(String::from).collect(),
        devices,
        found,
        missed,
        held,
        reads,
        declared_at,
        lab,
    })
}

/// A path as the current folder reaches it: the units run elsewhere, so they are given it whole.
fn absolute(p: &str) -> String {
    if p.starts_with('/') {
        return p.to_string();
    }
    match std::env::current_dir() {
        Ok(d) => d.join(p).display().to_string(),
        Err(_) => p.to_string(),
    }
}

/// Where lab.toml is when none is given.
pub(crate) fn default_lab(home: &str) -> String {
    expand_home("~/Projects/grenudi/lab-machine/lab.toml", home)
}

/// lab.toml as origin's main has it when it is in a clone, else as the file lies.
pub(crate) fn declared_lab_text(st: &State) -> Result<String, String> {
    declared_text(Path::new(&st.lab_path)).map(|d| d.text)
}

/// A declaration as it was read.
struct Declared {
    text: String,
    /// what was read: the commit, how far the checkout is behind it, whether the working file differs; or why the
    /// file as it lies was read. None for a plain file outside any clone, which has nothing to say.
    how: Option<String>,
    /// when what was read last changed, in Unix seconds: the commit's time, else the file's; 0 when neither is known
    changed: u64,
}

/// A declaration (`lab.toml`, `device.toml`) as its repository says it: a clone is fetched (never prompting, bounded)
/// and the file is read from `origin/main`, so a stale checkout cannot hide a `[host]` table.
fn declared_text(p: &Path) -> Result<Declared, String> {
    let file = |how: Option<String>| -> Result<Declared, String> {
        let text =
            fs::read_to_string(p).map_err(|e| format!("cannot read {}: {e}", p.display()))?;
        let changed = fs::metadata(p)
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map_or(0, |d| d.as_secs());
        Ok(Declared { text, how, changed })
    };
    let lie = |why: &str| {
        file(Some(format!(
            "{}: the file as it lies ({why})",
            p.display()
        )))
    };
    let Some(dir) = p.parent() else {
        return file(None);
    };
    let git = |args: &[&str]| -> Result<Vec<u8>, String> {
        let o = Proc::new("git")
            .arg("-C")
            .arg(dir)
            .args([
                "-c",
                "http.lowSpeedLimit=1000",
                "-c",
                "http.lowSpeedTime=15",
            ])
            .args(args)
            .env("GIT_TERMINAL_PROMPT", "0")
            .env(
                "GIT_SSH_COMMAND",
                "ssh -o BatchMode=yes -o ConnectTimeout=10",
            )
            .output()
            .map_err(|e| e.to_string())?;
        if o.status.success() {
            Ok(o.stdout)
        } else {
            Err(String::from_utf8_lossy(&o.stderr).trim().to_string())
        }
    };
    // what git answers with, the declaration itself among it: taken as written or not at all
    let not_text = |what: &str| format!("{what}: not text (UTF-8)");
    let words = |args: &[&str]| -> Result<String, String> {
        String::from_utf8(git(args)?).map_err(|_| not_text(&format!("git {}", args.join(" "))))
    };
    let top = match words(&["rev-parse", "--show-toplevel"]) {
        Ok(t) if !t.trim().is_empty() => PathBuf::from(t.trim()),
        Ok(_) => return file(None),
        Err(e) if e.contains("not a git repository") => return file(None),
        Err(e) => return lie(&format!("git refused: {e}")),
    };
    let Some(rel) = p
        .canonicalize()
        .ok()
        .and_then(|c| c.strip_prefix(&top).ok().map(Path::to_path_buf))
    else {
        return lie("it lies outside its clone");
    };
    let fetch = git(&["fetch", "--quiet", "origin"]);
    let stale = match &fetch {
        Ok(_) => String::new(),
        Err(e) => format!("; fetch failed, origin/main as last fetched: {e}"),
    };
    if git(&["rev-parse", "--verify", "--quiet", "origin/main"]).is_err() {
        return lie(&format!("no origin/main{stale}"));
    }
    let Ok(shown) = git(&["show", &format!("origin/main:{}", rel.display())]) else {
        return lie(&format!("not in origin/main{stale}"));
    };
    // main's own copy that is no text is an error: the file as it lies is no stand-in for it
    let text = String::from_utf8(shown)
        .map_err(|_| not_text(&format!("{} at origin/main", p.display())))?;
    let sha = words(&["rev-parse", "--short", "origin/main"]).unwrap_or_default();
    let behind = match words(&["rev-list", "--count", "HEAD..origin/main"]) {
        Ok(n) if !n.trim().is_empty() => n.trim().to_string(),
        _ => "unknown".to_string(),
    };
    let differs = match fs::read_to_string(p) {
        Ok(w) if w != text => "; the working file differs and is ignored",
        _ => "",
    };
    // the pathspec is taken from the clone's top, as `origin/main:PATH` above is
    let last = format!(":(top){}", rel.display());
    let changed = words(&["log", "-1", "--format=%ct", "origin/main", "--", &last])
        .ok()
        .and_then(|t| t.trim().parse().ok())
        .unwrap_or(0);
    Ok(Declared {
        text,
        how: Some(format!(
            "{} from origin/main {}, checkout {behind} behind{differs}{stale}",
            p.display(),
            sha.trim()
        )),
        changed,
    })
}

#[cfg(test)]
mod tests {
    use super::{declared_text, default_lab};

    fn git(dir: &std::path::Path, args: &[&str]) {
        let o = std::process::Command::new("git")
            .arg("-C")
            .arg(dir)
            .args(["-c", "user.name=t", "-c", "user.email=t@example.org"])
            .args(args)
            .output()
            .unwrap();
        assert!(o.status.success(), "git {args:?}: {o:?}");
    }

    #[test]
    fn a_declaration_at_origin_main_that_is_not_text_is_an_error_never_the_file_as_it_lies() {
        let dir = std::env::temp_dir().join(format!("lpoco-host-bytes-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        git(&dir, &["init", "-q", "-b", "main"]);
        let file = dir.join("device.toml");
        std::fs::write(&file, b"# a byte that is no UTF-8: \x80\n").unwrap();
        git(&dir, &["add", "device.toml"]);
        git(&dir, &["commit", "-qm", "declaration"]);
        // origin is the clone itself: its main is what was just committed
        git(&dir, &["remote", "add", "origin", "."]);
        git(&dir, &["fetch", "-q", "origin"]);
        std::fs::write(&file, "# the file as it lies is text\n").unwrap();
        let read = declared_text(&file);
        let _ = std::fs::remove_dir_all(&dir);
        let why = read.map(|d| d.text).expect_err("main's copy is not text");
        assert!(
            why.contains("origin/main") && why.contains("not text"),
            "{why}"
        );
    }

    /// The lab-machine clone lives under grenudi (grenudi/lab-machine #259): the default lab.toml is there.
    #[test]
    fn default_lab_is_the_grenudi_lab_machine_clone() {
        assert_eq!(
            default_lab("/home/x"),
            "/home/x/Projects/grenudi/lab-machine/lab.toml"
        );
    }
}
