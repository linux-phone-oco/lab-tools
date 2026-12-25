//! Steps that go together under one name, nested, each group with the way back it may owe.

use crate::config::config;
use crate::log::{label, note};
use crate::run::run_step;
use crate::state::STATE;
use crate::step::Step;
use crate::way_back::{settle_finished, PENDING};
use std::sync::atomic::AtomicU64;

static NEXT_GROUP: AtomicU64 = AtomicU64::new(0);

/// A named group of steps (or of groups): `run_group(group("reach the phone", [a, b]))`. A mix of steps and groups
/// takes `Item::from` on each (`[Item::from(step), Item::from(inner_group)]`).
pub fn group<I: Into<Item>>(name: &str, items: impl IntoIterator<Item = I>) -> Group {
    Group {
        name: name.to_string(),
        items: items.into_iter().map(Into::into).collect(),
        way_back: None,
        settles: false,
    }
}

/// The steps of a group, in order, each logged under the group's name (`GROUP > STEP`); the run stops at the first
/// that fails, after the way backs of its groups.
pub fn run_group(g: Group) {
    let c = config();
    let (indent, from_here) = {
        let mut st = STATE.lock().unwrap_or_else(|e| e.into_inner());
        st.seen.push(g.name.clone());
        let named = c.from.as_deref() == Some(g.name.as_str());
        if named {
            st.from_reached = true;
        }
        ("  ".repeat(st.groups.len()), named)
    };
    let back = g
        .way_back
        .as_ref()
        .map_or(String::new(), |b| format!(" (way back: {})", b.name));
    let back = if g.settles {
        format!("{back} (settles the way backs of finished groups)")
    } else {
        back
    };
    crate::say!("{indent}group: {}{back}", g.name);
    let path = label(
        &STATE.lock().unwrap_or_else(|e| e.into_inner()).groups,
        &g.name,
    );
    note(
        "group",
        &path,
        &format!(
            "{}{back}",
            if from_here { "--from starts here" } else { "" }
        ),
    );
    STATE
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .groups
        .push(g.name);
    let id = NEXT_GROUP.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    PENDING.with(|p| p.borrow_mut().push((id, g.way_back)));
    for item in g.items {
        match item {
            Item::Step(s) => run_step(s),
            Item::Group(g) => run_group(g),
        }
    }
    PENDING.with(|p| p.borrow_mut().pop());
    if g.settles {
        settle_finished();
    }
    STATE.lock().unwrap_or_else(|e| e.into_inner()).groups.pop();
}

/// Steps that go together under one name: one line in the entry file, logged under that name, listed nested by
/// `--dry-run`, named by `--from`. It may carry a way back ([`Group::way_back`]).
pub struct Group {
    name: String,
    items: Vec<Item>,
    way_back: Option<Step>,
    settles: bool,
}

impl Group {
    /// What to do when the run fails after this group's first step began: the step runs once, after the failing
    /// step, with the way backs of the other groups open or finished, the last to begin first. A run that passes
    /// runs none; a group skipped whole by `--from` owes none; a way back that fails is named and the others
    /// still run. A group that has finished still owes its way back until a later [`Group::settling`] group
    /// (like `leave_known_good`) has passed; `--until FIRST_PROMPT` runs none, and `--from` arms the group again at
    /// its first step run. A step that panics counts as failed; so does a key `dev()` or a step needs that
    /// device.toml lacks (exit 2).
    pub fn way_back(mut self, back: Step) -> Group {
        self.way_back = Some(back);
        self
    }

    /// This group puts the phone back (like `leave_known_good`): once all its steps have passed, the way backs of the
    /// groups that finished before it (at any depth) are settled, and a later failure runs none of them, nor this
    /// group's own. The way backs of groups
    /// still open around it stay owed. A failing step in this group settles nothing: every way back owed runs.
    pub fn settling(mut self) -> Group {
        self.settles = true;
        self
    }
}

/// What a group holds: a step, or a group inside it.
pub enum Item {
    Step(Step),
    Group(Group),
}

impl From<Step> for Item {
    fn from(s: Step) -> Item {
        Item::Step(s)
    }
}

impl From<Group> for Item {
    fn from(g: Group) -> Item {
        Item::Group(g)
    }
}
