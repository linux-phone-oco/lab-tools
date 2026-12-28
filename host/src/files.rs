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
            let (seen, content) = (read(&dst), rules_text(d, group));
            // a gadget that asks no access and no name gives no rule: no root step for a file that would hold
            // none; one the host already holds is still brought to what is declared
            if holds_a_rule(&content) || seen != Seen::Absent {
                files.push(FileChange {
                    seen,
                    content,
                    serials: d.host.gadget.iter().map(|g| g.serial.clone()).collect(),
                    dst,
                });
            }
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

/// Whether a rule file's text holds anything but comments.
fn holds_a_rule(text: &str) -> bool {
    text.lines()
        .map(str::trim)
        .any(|l| !l.is_empty() && !l.starts_with('#'))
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

    fn device(gadget: &str) -> Device {
        let text = format!("[device]\ncodename = \"some-phone\"\n[[host.gadget]]\nserial = \"some-serial\"\n{gadget}");
        crate::declaration::parse_device(std::path::Path::new("device.toml"), &text).unwrap()
    }

    fn rule_files(d: Device, seen: Seen) -> Vec<FileChange> {
        files_for(&[d], None, None, None, &|_| seen.clone())
    }

    #[test]
    fn a_gadget_that_asks_no_access_and_no_name_gives_no_rule_file() {
        assert!(rule_files(device("access = []\n"), Seen::Absent).is_empty());
    }

    #[test]
    fn a_gadget_that_asks_access_gives_its_rule_file() {
        let files = rule_files(device("access = [\"tty\"]\n"), Seen::Absent);
        assert_eq!(files.len(), 1);
        assert!(files[0].content.contains("ATTRS{serial}==\"some-serial\""));
    }

    #[test]
    fn a_rule_file_the_host_holds_is_still_brought_to_a_declaration_that_asks_none() {
        let held = Seen::Text("ACTION!=\"remove\", ATTRS{serial}==\"some-serial\"\n".into());
        let files = rule_files(device("access = []\n"), held);
        assert_eq!(files.len(), 1);
        assert!(files[0].changed() && !holds_a_rule(&files[0].content));
    }
}
