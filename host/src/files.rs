//! The files the host should hold, what it holds now, and the diff between them.

use crate::declaration::Device;
use crate::links::{net_links, LinkManager, NM_DIR};
use crate::needs::{modules_text, MODULES_FILE};
use crate::pieces::blob_id;
use crate::share;
use crate::udev::{rules_text, UDEV_DIR};

/// What the host holds at a path, as far as the lab user can tell.
#[derive(Debug, Clone, PartialEq)]
pub enum Seen {
    Absent,
    Text(String),
    /// a root-only folder hides it; `recorded` is the hash of the content the last install put there, if known
    Unreadable {
        recorded: Option<String>,
    },
}

/// A file the host should hold, what it holds now, and what changes with it.
#[derive(Debug, Clone)]
pub struct FileChange {
    pub dst: String,
    pub content: String,
    pub seen: Seen,
    /// gadget serials whose udev rule this file carries (to trigger them once written)
    pub serials: Vec<String>,
}

pub fn files_for(
    devices: &[Device],
    group: Option<&str>,
    manager: Option<LinkManager>,
    share_user: Option<&str>,
    read: &dyn Fn(&str) -> Seen,
) -> Vec<FileChange> {
    let mut files = Vec::new();
    let mut modules: Vec<String> = Vec::new();
    for d in devices {
        if !d.host.gadget.is_empty() {
            let dst = format!("{UDEV_DIR}/70-lpoco-{}.rules", d.codename);
            files.push(FileChange {
                seen: read(&dst),
                content: rules_text(d, group),
                serials: d.host.gadget.iter().map(|g| g.serial.clone()).collect(),
                dst,
            });
        }
        for m in &d.host.modules {
            if !modules.contains(m) {
                modules.push(m.clone());
            }
        }
    }
    if let Some(m) = manager {
        for (name, address) in net_links(devices) {
            let dst = m.file_for(&name);
            files.push(FileChange {
                seen: read(&dst),
                content: m.text(&name, &address),
                serials: vec![],
                dst,
            });
        }
    }
    if let Some(user) = share_user.filter(|u| share::valid_user(u)) {
        for (dst, content) in [
            (share::SHARE_HELPER_DST, share::helper_text()),
            (share::SHARE_UNIT_DST, share::unit_text()),
            (share::POLKIT_DST, share::polkit_text(user)),
        ] {
            files.push(FileChange {
                seen: read(dst),
                content,
                serials: vec![],
                dst: dst.into(),
            });
        }
    }
    if !modules.is_empty() {
        modules.sort();
        files.push(FileChange {
            dst: MODULES_FILE.into(),
            content: modules_text(&modules),
            seen: read(MODULES_FILE),
            serials: vec![],
        });
    }
    files
}

/// NetworkManager refuses a keyfile that is not root's and private; every other file we write is world-readable.
pub fn file_mode(dst: &str) -> &'static str {
    if dst == share::SHARE_HELPER_DST {
        return "0755";
    }
    if dst.starts_with(NM_DIR) {
        "0600"
    } else {
        "0644"
    }
}

/// The hash a record of an installed file keeps: git's blob id of its content.
pub fn content_hash(s: &str) -> String {
    blob_id(s.as_bytes())
}

impl FileChange {
    pub fn changed(&self) -> bool {
        match &self.seen {
            Seen::Absent => true,
            Seen::Text(t) => *t != self.content,
            Seen::Unreadable { recorded } => {
                recorded.as_deref() != Some(content_hash(&self.content).as_str())
            }
        }
    }

    /// How the plan words this file: changes, new, or - for one it cannot read - what it knows of it.
    pub fn state(&self) -> &'static str {
        match (&self.seen, self.changed()) {
            (Seen::Absent, _) => "new",
            (Seen::Text(_), true) => "changes",
            (Seen::Text(_), false) => "as declared",
            (Seen::Unreadable { .. }, true) => {
                "unreadable, not known yet: no record of an install of this content"
            }
            (Seen::Unreadable { .. }, false) => "as declared, unreadable: recorded at install",
        }
    }

    /// A line diff: `+` a line the file will gain, `-` one it will lose.
    pub fn diff(&self) -> Vec<String> {
        if !self.changed() {
            return vec![];
        }
        let old: Vec<&str> = match &self.seen {
            Seen::Text(t) => t.lines().collect(),
            Seen::Unreadable { .. } => return vec![],
            Seen::Absent => vec![],
        };
        let new: Vec<&str> = self.content.lines().collect();
        let mut d: Vec<String> = old
            .iter()
            .filter(|l| !new.contains(l))
            .map(|l| format!("- {l}"))
            .collect();
        d.extend(
            new.iter()
                .filter(|l| !old.contains(l))
                .map(|l| format!("+ {l}")),
        );
        d
    }
}

impl From<Option<String>> for Seen {
    fn from(o: Option<String>) -> Seen {
        o.map_or(Seen::Absent, Seen::Text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_that_is_the_same_has_no_diff() {
        let f = FileChange {
            dst: "x".into(),
            content: "a\nb\n".into(),
            seen: Seen::Text("a\nb\n".into()),
            serials: vec![],
        };
        assert!(!f.changed() && f.diff().is_empty());
    }
}
