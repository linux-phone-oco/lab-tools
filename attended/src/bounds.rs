//! The bound of a step as a deadline: what a host command and a wait that tries again are held to.

use crate::call;
use crate::config::CONFIG;
use crate::state::STATE;
use crate::step::Outcome;
use crate::stop;
use std::process::Command;
use std::time::Duration;

/// One call to a program on this computer, held to the running step's deadline: it gets the call limit, or the time
/// the step has left when that is less (`call` none: only the deadline limits it). A call past the deadline is cut
/// and a call begun after it is not made; either is the typed [`call::CallError::Deadline`]. The one way a host
/// command (devlab, a gate, `image ensure`) is run, so a bounded step is never overrun through one.
pub(crate) fn host_call(
    cmd: Command,
    stdin: &str,
    call: Option<Duration>,
    tail: Duration,
) -> Result<std::process::Output, call::CallError> {
    let (limit, bound) = match deadline_left() {
        None => (call, None),
        Some((left, bound)) => match call {
            Some(c) if c <= left => (Some(c), None),
            _ => (Some(left), Some(bound)),
        },
    };
    if let (Some(bound), Some(l)) = (bound, limit) {
        if l.is_zero() {
            // no time left: nothing is started that would be cut at once
            return Err(call::CallError::Deadline {
                bound,
                started: false,
            });
        }
    }
    call::run_limited(cmd, stdin, limit, tail).map_err(|e| match (e, bound) {
        (call::CallError::Limit(_), Some(bound)) => call::CallError::Deadline {
            bound,
            started: true,
        },
        (e, _) => e,
    })
}

/// Try `run` up to `tries` times, `every` seconds apart, until it passes; the last failure is returned. Inside a
/// bounded step the waits end at its bound: the error then names the bound and the last failure.
pub fn retry<R: Outcome>(tries: u32, every: u64, mut run: impl FnMut() -> R) -> Result<(), String> {
    let mut last = Err("no tries".to_string());
    for t in 0..tries.max(1) {
        if t > 0 && !CONFIG.get().is_some_and(|c| c.export) {
            // a wait inside a bounded step ends at its bound: the sleep is cut short and no try is begun past it
            let passed = |last: &Result<(), String>, bound: u32| {
                let why = last
                    .as_ref()
                    .err()
                    .map_or(String::new(), |w| format!(": {w}"));
                Err(format!(
                    "the step's bound of {bound} s passed while waiting{why}"
                ))
            };
            let nap = match deadline_left() {
                None => Duration::from_secs(every),
                Some((left, bound)) => {
                    if left.is_zero() {
                        return passed(&last, bound);
                    }
                    Duration::from_secs(every).min(left)
                }
            };
            stop::sleep(nap)?;
            if let Some((left, bound)) = deadline_left() {
                if left.is_zero() {
                    return passed(&last, bound);
                }
            }
        }
        last = run().outcome();
        if last.is_ok() {
            break;
        }
    }
    last
}

/// The running step's bound becomes its deadline (none when it declares none, or when it ends): a call made inside it
/// gets the time left, not its own limit (item attended-bounds-enforced-at-run-time).
pub(crate) fn set_deadline(bound: Option<u32>) {
    STATE.lock().unwrap_or_else(|e| e.into_inner()).deadline = bound.map(|b| {
        (
            std::time::Instant::now() + Duration::from_secs(u64::from(b)),
            b,
        )
    });
}

/// The time the running step has left and its bound, when it declares one (see [`set_deadline`]).
fn deadline_left() -> Option<(Duration, u32)> {
    let (end, bound) = STATE.lock().unwrap_or_else(|e| e.into_inner()).deadline?;
    Some((
        end.saturating_duration_since(std::time::Instant::now()),
        bound,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::call::CallError;
    use std::time::Instant;

    /// held by every test that reads or sets the run's one global deadline
    static DEADLINE: std::sync::Mutex<()> = std::sync::Mutex::new(());

    fn sh(script: &str) -> Command {
        let mut c = Command::new("sh");
        c.args(["-c", script]);
        c
    }

    #[test]
    fn a_closure_is_tried_again_until_it_passes_and_fails_when_the_tries_run_out() {
        let _one = DEADLINE.lock().unwrap_or_else(|e| e.into_inner());
        let mut n = 0;
        let r = retry(3, 0, || {
            n += 1;
            n >= 3
        });
        assert_eq!((r, n), (Ok(()), 3));
        let mut m = 0;
        let r = retry(2, 0, || {
            m += 1;
            false
        });
        assert_eq!((r, m), (Err("it did not hold".to_string()), 2));
    }

    // One test, because the deadline is the run's one global and the steps of a run are one after another.
    // Item attended-bounds-cover-host-commands: host commands and a wait inside a bounded step end at its bound.
    #[test]
    fn a_host_command_and_a_retry_wait_inside_a_bounded_step_end_at_its_bound_with_a_typed_error() {
        let _one = DEADLINE.lock().unwrap_or_else(|e| e.into_inner());
        // no deadline: the call keeps its own limit, and a cut by it is the limit's kind
        set_deadline(None);
        let e = host_call(
            sh("sleep 30"),
            "",
            Some(Duration::from_millis(200)),
            call::DEFAULT_TAIL,
        )
        .unwrap_err();
        assert!(matches!(e, CallError::Limit(_)), "{e:?}");

        // a bound of 1 s: a call that would take 30 s is cut at it, naming the bound, as the deadline kind
        set_deadline(Some(1));
        let began = Instant::now();
        let e = host_call(sh("sleep 30"), "", None, call::DEFAULT_TAIL).unwrap_err();
        assert_eq!(
            e,
            CallError::Deadline {
                bound: 1,
                started: true
            }
        );
        assert!(
            began.elapsed() < Duration::from_secs(10),
            "the call was waited out"
        );
        assert!(e.to_string().contains("bound of 1 s"), "{e}");

        // a call limit longer than the time left does not hide the deadline
        set_deadline(Some(1));
        let e = host_call(
            sh("sleep 30"),
            "",
            Some(Duration::from_secs(600)),
            call::DEFAULT_TAIL,
        )
        .unwrap_err();
        assert!(
            matches!(
                e,
                CallError::Deadline {
                    bound: 1,
                    started: true
                }
            ),
            "{e:?}"
        );

        // a retry whose waits would outlast the bound ends at it (the boot wait is such a retry)
        set_deadline(Some(2));
        let began = Instant::now();
        let e = retry(60, 5, || false).unwrap_err();
        assert!(
            e.contains("bound of 2 s") && e.contains("passed while waiting"),
            "{e}"
        );
        assert!(
            began.elapsed() < Duration::from_secs(10),
            "the waits were slept out"
        );

        // the bound has passed: no call is made at all
        set_deadline(Some(0));
        let marker = std::env::temp_dir().join(format!("lpoco-bound-{}", std::process::id()));
        let _ = std::fs::remove_file(&marker);
        let e = host_call(
            sh(&format!("touch {}", marker.display())),
            "",
            None,
            call::DEFAULT_TAIL,
        )
        .unwrap_err();
        assert_eq!(
            e,
            CallError::Deadline {
                bound: 0,
                started: false
            }
        );
        assert!(!marker.exists(), "a call was made past the bound");

        // a step with no bound is not held
        set_deadline(None);
        assert!(host_call(sh("true"), "", None, call::DEFAULT_TAIL)
            .unwrap()
            .status
            .success());
    }
}
