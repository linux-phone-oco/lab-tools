//! The verbs an entry file calls, each one step run through the runner: do, check, ask, and the physical acts.

use crate::run::run_step;
use crate::step::{Kind, Outcome, Step};
use crate::steps;

/// Do something; the run stops here when the closure fails.
pub fn step<R: Outcome>(name: &str, run: impl FnOnce() -> R + 'static) {
    run_step(Step::new(Kind::Do, name, run));
}

/// Look at something; the run stops here when it does not hold. Same as a step, kept apart so the file says
/// which steps only look.
///
/// The dry run (so `lpoco attended check`) refuses a check made this way: it names no source. Use [`check_from`].
pub fn check<R: Outcome>(name: &str, run: impl FnOnce() -> R + 'static) {
    let mut s = Step::new(Kind::Check, name, run);
    s.needs_source = true;
    run_step(s);
}

/// A check that names its source: where the value it expects came from, so a check typed from memory cannot pass
/// for one read from the phone. `source` is one of
/// - `research:ID`, a research row of the project's base (not looked up here: the base is not this program's);
/// - a path ending in `.md`, a doc of the repository;
/// - a path under a `research` folder, a file of text a phone printed, captured.
///
/// A path is read from the folder of the device's `device.toml`. The dry run exits 1 naming the check when the
/// source is empty, the file is not there, holds nothing, is not text, or is not under a `research` folder.
pub fn check_from<R: Outcome>(name: &str, source: &str, run: impl FnOnce() -> R + 'static) {
    let mut s = Step::new(Kind::Check, name, run).sourced(source);
    s.needs_source = true;
    run_step(s);
}

/// [`check_from`] with the most seconds it takes ([`Step::within`]): counted in the window of an image booted before it
/// (`self_reboot_window`), so a procedure can bound its checks.
pub fn check_from_within<R: Outcome>(
    name: &str,
    source: &str,
    seconds: u32,
    run: impl FnOnce() -> R + 'static,
) {
    let mut s = Step::new(Kind::Check, name, run)
        .sourced(source)
        .within(seconds);
    s.needs_source = true;
    run_step(s);
}

/// A point where the author does something and looks at something and says how it went ("what to do / what
/// to check"): `ok` goes on, anything else stops the run and is logged as what was seen.
pub fn ask_author(what: &str) {
    confirm(what);
}

/// The author's own words ("what to do / what to check"), done by the person at the bench; the same as [`ask_author`].
pub fn confirm(what: &str) {
    run_step(steps::confirm(what));
}

/// Press the power button, then check `check`.
pub fn press_power(check: &str) {
    run_step(steps::press_power(check));
}

/// Hold a button (`"volume down"`).
pub fn hold_button(button: &str, check: &str) {
    run_step(steps::hold_button(button, check));
}

/// Unplug the USB cable.
pub fn unplug_usb(check: &str) {
    run_step(steps::unplug_usb(check));
}

/// Plug the USB cable back in.
pub fn replug_usb(check: &str) {
    run_step(steps::replug_usb(check));
}

/// Touch something on the screen.
pub fn touch(target: &str, check: &str) {
    run_step(steps::touch(target, check));
}

/// Swipe (`"up from the bottom edge"`).
pub fn swipe(way: &str, check: &str) {
    run_step(steps::swipe(way, check));
}

/// Look at the phone for something.
pub fn look_for(what: &str) {
    run_step(steps::look_for(what));
}

/// Listen to the phone for something.
pub fn listen_for(what: &str) {
    run_step(steps::listen_for(what));
}
