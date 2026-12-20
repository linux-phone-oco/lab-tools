//! A tool's installation as a plan: the steps that install it, what its pin says and what the host was found to have.

/// One thing a tool's installation does.
#[derive(Debug, Clone)]
pub enum Step {
    Run(Vec<String>),
    /// install a file at a mode
    Copy {
        from: String,
        to: String,
    },
    /// fetch a release asset and its `.sha256`, install it at `to` only when the hash matches; when the release
    /// has no asset, run `fallback` instead (a wrong hash never falls back)
    Release {
        url: String,
        sha_url: String,
        to: String,
        /// the same file under the program's old names (devlab is a second binary of lpoco-lab)
        also: Vec<String>,
        fallback: Vec<String>,
    },
    /// record the rev a script tool was installed at, so a later plan judges it by that and not by `--version`
    Stamp {
        to: String,
        rev: String,
    },
    /// fetch a release's archive (tar.gz, tar.xz), install `member` of it at `to` only when its hash is the one the
    /// checksums file gives for the archive's name, or the sha256 lab.toml pins; never built
    ReleaseArchive {
        url: String,
        hash: ArchiveHash,
        member: String,
        to: String,
    },
}

impl Step {
    pub fn show(&self) -> String {
        match self {
            Step::Run(a) => a.join(" "),
            Step::Copy { from, to } => format!("install -m 0755 {from} {to}"),
            Step::Release {
                url,
                sha_url,
                to,
                also: _,
                fallback,
            } if fallback.is_empty() => {
                format!("fetch {url} (hash from {sha_url}) to {to}, never built")
            }
            Step::Release {
                url,
                sha_url,
                to,
                also: _,
                fallback,
            } => format!(
                "fetch {url} (hash from {sha_url}) to {to}, else {}",
                fallback.join(" ")
            ),
            Step::Stamp { to, rev } => format!("echo {rev} > {to}"),
            Step::ReleaseArchive {
                url,
                hash,
                member,
                to,
            } => format!(
                "fetch {url} ({}), install {member} of it to {to}, never built",
                match hash {
                    ArchiveHash::SumsFile(sums_url) =>
                        format!("hash from the line for it in {sums_url}"),
                    ArchiveHash::Pinned(sha) => format!("hash pinned in lab.toml: {sha}"),
                }
            ),
        }
    }
}

/// Where an archive's expected hash comes from.
#[derive(Debug, Clone)]
pub enum ArchiveHash {
    /// the release's own file of `HASH  NAME` lines, at this URL
    SumsFile(String),
    /// the sha256 lab.toml pins
    Pinned(String),
}

#[derive(Debug, Clone)]
pub struct ToolPlan {
    pub name: String,
    pub pinned: String,
    pub found: Option<String>,
    pub steps: Vec<Step>,
    /// the program that installs this one (an old name), when it has no step of its own
    pub installed_by: Option<String>,
    /// a script tool is pinned by its rev and judged by the rev its install stamped, never by `--version`
    pub by_rev: bool,
    /// a script tool is on PATH though no stamp says which rev
    pub on_path: bool,
}

pub const NOT_KNOWN: &str = "not known yet";

impl ToolPlan {
    /// A tool the lab names but has no source to pin yet: listed, nothing installed.
    pub fn unpinned(&self) -> bool {
        self.pinned == NOT_KNOWN
    }

    pub fn ok(&self) -> bool {
        if self.unpinned() {
            return true;
        }
        if self.by_rev {
            return self.found.as_deref() == Some(self.pinned.as_str());
        }
        self.found
            .as_deref()
            .is_some_and(|f| pin_matches(&self.pinned, f))
    }

    /// What was found, in words.
    pub fn found_text(&self) -> String {
        match (&self.found, self.by_rev && self.on_path) {
            (Some(f), _) => f.clone(),
            (None, true) => "on PATH, rev not known (no stamp)".into(),
            (None, false) => "not found".into(),
        }
    }
}

/// Does `version` ("0.1.7") satisfy `pin` ("0", "0.1" or "0.1.7")? A pin names a prefix of the version.
pub fn pin_matches(pin: &str, version: &str) -> bool {
    let (p, v): (Vec<&str>, Vec<&str>) = (
        pin.trim().split('.').collect(),
        version.split('.').collect(),
    );
    p.len() <= 3 && p.len() <= v.len() && p.iter().zip(&v).all(|(a, b)| !a.is_empty() && a == b)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pin_names_a_prefix() {
        assert!(pin_matches("0.2", "0.2.0"));
        assert!(!pin_matches("0.3", "0.2.0"));
    }
}
