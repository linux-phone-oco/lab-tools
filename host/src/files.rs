//! A file of the lab user's own that the host should hold (a user unit), what it holds now, and the diff between
//! them. What root holds is the package's (package.rs), not written by these.

/// What the host holds at a path.
#[derive(Debug, Clone, PartialEq)]
pub enum Seen {
    Absent,
    Text(String),
}

/// A file the host should hold, what it holds now, and what changes with it.
#[derive(Debug, Clone)]
pub struct FileChange {
    pub dst: String,
    pub content: String,
    pub seen: Seen,
}

impl FileChange {
    pub fn changed(&self) -> bool {
        match &self.seen {
            Seen::Absent => true,
            Seen::Text(t) => *t != self.content,
        }
    }

    /// How the plan words this file.
    pub fn state(&self) -> &'static str {
        match (&self.seen, self.changed()) {
            (Seen::Absent, _) => "new",
            (Seen::Text(_), true) => "changes",
            (Seen::Text(_), false) => "as declared",
        }
    }

    /// A line diff: `+` a line the file will gain, `-` one it will lose.
    pub fn diff(&self) -> Vec<String> {
        if !self.changed() {
            return vec![];
        }
        let old: Vec<&str> = match &self.seen {
            Seen::Text(t) => t.lines().collect(),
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
        };
        assert!(!f.changed() && f.diff().is_empty());
    }
}
