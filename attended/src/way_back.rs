//! The way backs a run owes, and the ways it ends through them: a failure, a signal, a third signal on a way back that hangs.

use crate::bounds::set_deadline;
use crate::config::config;
use crate::log::note;
use crate::state::STATE;
use crate::step::Step;

thread_local! {
    /// the way backs of the groups now open that no step has started yet (a group skipped whole owes none)
    pub(crate) static PENDING: std::cell::RefCell<Vec<(u64, Option<Step>)>> = const { std::cell::RefCell::new(Vec::new()) };
    /// the way backs owed, each with the id of its group: a step of the group has begun; run in reverse order when the run fails
    static OWED: std::cell::RefCell<Vec<(u64, Step)>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// A step is about to begin: the way backs of the groups it is in are owed from now on.
pub(crate) fn arm_way_backs() {
    let armed: Vec<(u64, Step)> = PENDING.with(|p| {
        p.borrow_mut()
            .iter_mut()
            .filter_map(|(id, back)| Some((*id, back.take()?)))
            .collect()
    });
    OWED.with(|o| o.borrow_mut().extend(armed));
}

/// A settling group has passed: the way backs owed by groups no longer open (the ones that finished before it,
/// whatever their depth, and its own) are settled; those of the groups still open around it stay owed.
pub(crate) fn settle_finished() {
    let open: Vec<u64> = PENDING.with(|p| p.borrow().iter().map(|(id, _)| *id).collect());
    OWED.with(|o| o.borrow_mut().retain(|(owner, _)| open.contains(owner)));
}

/// A signal came: end the run as one that failed, through the way backs owed, with the exit code a shell gives a
/// process ended by it (128 and the number). Nothing is done when none came.
pub(crate) fn end_if_signalled(at: &str) {
    if let Some((number, name)) = crate::stop::came() {
        note(
            "SIGNAL",
            at,
            &format!("{name}: the run was stopped; the way backs owed run"),
        );
        crate::say_err!("{}: stopped by {name} at {at:?}", config().name);
        leave_with(128 + number);
    }
}

/// End the run that failed: run the way backs owed, the last owed first, then exit 1.
pub(crate) fn leave_failed() -> ! {
    leave_with(1)
}

/// Whether a way back is owed.
pub(crate) fn owes() -> bool {
    OWED.with(|o| !o.borrow().is_empty())
}

/// End the run with `code` after the way backs owed (a run that cannot go on, exit 2, leaves the phone as a failed one does).
pub(crate) fn leave_with(code: i32) -> ! {
    set_deadline(None); // a way back is not held to the bound of the step that failed
    crate::stop::leaving();
    crate::stop::watch_for_escape(escape_hung_way_back);
    let owed = OWED.with(|o| std::mem::take(&mut *o.borrow_mut()));
    for (_, back) in owed.into_iter().rev() {
        let name = back.name.clone();
        crate::say!("way back: {name}");
        note("way-back", &name, "begin");
        STATE.lock().unwrap_or_else(|e| e.into_inner()).step = name.clone();
        // one that panics is one that failed: the ones owed before it still run
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| back.execute()))
            .unwrap_or_else(|_| Err("the way back panicked".to_string()));
        STATE.lock().unwrap_or_else(|e| e.into_inner()).step.clear();
        match result {
            Ok(()) => note("way-back", &name, "ok"),
            Err(why) => {
                note("FAIL", &format!("way back {name}"), &why);
                crate::say_err!("{}: the way back {name:?} failed: {why}", config().name);
            }
        }
    }
    crate::out::drain();
    std::process::exit(code)
}

/// The third signal reached a way back that hangs: end the run (exit 3), naming the way back left unfinished.
fn escape_hung_way_back() {
    let name = STATE.lock().unwrap_or_else(|e| e.into_inner()).step.clone();
    if name.is_empty() {
        return; // between way backs or at the end: nothing hangs, the run is ending by itself
    }
    let program = config().name.clone();
    note("way-back", &name, "left unfinished by a third signal");
    crate::say_err!(
        "{program}: way back {name:?} left unfinished (a third signal ended the run); the way backs after it did not run. \
         Its command may still be running; bring the phone back by hand - look at what {name:?} does in the procedure, and at the log"
    );
    crate::out::drain();
    std::process::exit(3)
}
