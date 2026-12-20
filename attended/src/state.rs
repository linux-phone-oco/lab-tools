//! The run's one mutable record: the log, the step being run, the groups open, the window and the deadline.

use std::fs::File;
use std::sync::Mutex;

pub(crate) struct State {
    pub(crate) log: Option<File>,
    pub(crate) n: u32,
    /// the step being run: what the phone says is filed under it
    pub(crate) step: String,
    /// every step name this run has met, for the names `--from` is checked against
    pub(crate) seen: Vec<String>,
    /// whether the step `--from` names has come
    pub(crate) from_reached: bool,
    /// how many steps `--from` skipped
    pub(crate) skipped: u32,
    /// the names of the groups being run, outermost first: a step is logged under them
    pub(crate) groups: Vec<String>,
    /// the image booted last and the bounds of the steps since its boot, in order
    pub(crate) window: Option<(String, Vec<(String, u32)>)>,
    /// the end of the running step's declared bound and that bound in seconds: every call in the step gets the time left
    pub(crate) deadline: Option<(std::time::Instant, u32)>,
}

pub(crate) static STATE: Mutex<State> = Mutex::new(State {
    log: None,
    n: 0,
    step: String::new(),
    seen: Vec::new(),
    from_reached: false,
    skipped: 0,
    groups: Vec::new(),
    window: None,
    deadline: None,
});
