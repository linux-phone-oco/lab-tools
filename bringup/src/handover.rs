//! What the bring-up init gains where it hands over to a full root: the check that the root can be started
//! (handover/probe.sh) and PID 1's hand-over (handover/pid1.sh), written out by the init at its start, so a ramdisk
//! needs no new file. Two declarations ask for it: with `[boot] hand_over = true` the shell's `switch_root` asks the
//! init (handover/switch_root.sh) and pid1.sh answers; with `[boot.root]` the init hands over by itself to the root
//! it finds (handover/root.sh). Without either every text here is what the init had before.

use crate::root::Root;

const ASK: &str = include_str!("handover/switch_root.sh");
const PROBE: &str = include_str!("handover/probe.sh");
const PID1: &str = include_str!("handover/pid1.sh");

/// Where pid1.sh's functions end and its answering of the shell's ask begins.
const ANSWERS: &str = "\nsay \"ready\"\n";

/// The end of an init that hands over to nothing.
const STAY: &str = "say \"ready\"\nwhile :; do sleep 3600; done\n";

/// pid1.sh's sleep between its answer and the end of the ramdisk's services (held to the script below).
pub(crate) const SETTLE_S: u32 = 3;

/// pid1.sh's functions alone. Without the line they end at, the whole script would go into the init and its ask loop
/// would run before the root is entered.
fn functions(pid1: &str) -> Result<&str, String> {
    pid1.split_once(ANSWERS)
        .map(|(functions, _)| functions)
        .ok_or_else(|| {
            format!(
                "handover/pid1.sh has no line `{}`, where its functions end",
                ANSWERS.trim()
            )
        })
}

/// The texts at init.sh's places.
pub(crate) struct Texts {
    /// before any shell is offered: what the hand-over keeps and the scripts written out
    pub setup: String,
    /// after the log window's writer is started: its process kept, to end it at the hand-over
    pub window_loop: &'static str,
    /// after the serial shell's loop is started, the same
    pub shell_loop: &'static str,
    /// how the init ends: the loop that answers, the entry of the root, or the plain wait
    pub end: String,
}

/// The texts of an init whose shell may ask for a hand-over (`asked`), or that enters `root` by itself; root.rs
/// refuses a declaration that says both.
pub(crate) fn texts(asked: bool, root: Option<&Root>) -> Result<Texts, String> {
    let (setup, end) = match root {
        Some(root) => {
            let functions = functions(PID1)?;
            (
                format!(
                    "# [boot.root]: this init hands over to the root it finds (below)\n\
                     mkdir -p /run/handover\n\
                     SHELL_LOOP=\n\
                     WINDOW_LOOP=\n\
                     cat > /bin/handover-probe <<'HANDOVER_PROBE'\n{PROBE}HANDOVER_PROBE\n"
                ),
                format!("{functions}\n{}", root.steps()?),
            )
        }
        None if asked => (
            format!(
                "# [boot] hand_over: switch_root in this image's shell asks this init, which as PID 1 hands over (below)\n\
                 mkdir -p /run/handover\n\
                 SHELL_LOOP=\n\
                 WINDOW_LOOP=\n\
                 rm -f /bin/switch_root\n\
                 cat > /bin/switch_root <<'HANDOVER_ASK'\n{ASK}HANDOVER_ASK\n\
                 cat > /bin/handover-probe <<'HANDOVER_PROBE'\n{PROBE}HANDOVER_PROBE\n\
                 chmod 755 /bin/switch_root\n\
                 [ \"$(command -v switch_root)\" = /bin/switch_root ] || say \"this busybox's shell runs its own switch_root before /bin's: no hand-over can be asked\"\n"
            ),
            PID1.to_string(),
        ),
        None => {
            return Ok(Texts {
                setup: String::new(),
                window_loop: "",
                shell_loop: "",
                end: STAY.to_string(),
            })
        }
    };
    Ok(Texts {
        setup,
        window_loop: "WINDOW_LOOP=$!\n",
        shell_loop: "    SHELL_LOOP=$!\n",
        end,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_settle_the_window_counts_is_the_sleep_of_the_hand_over() {
        assert!(PID1.contains(&format!("\n    sleep {SETTLE_S}\n    handover_stop\n")));
    }

    #[test]
    fn a_pid1_without_the_line_its_functions_end_at_is_refused_naming_it() {
        let e = functions("handover() { :; }\nwhile :; do sleep 1; done\n").unwrap_err();
        assert!(e.contains("say \"ready\""), "{e}");
        let kept = functions(PID1).unwrap();
        // the functions, and not the loop that answers the shell's ask
        assert!(kept.contains("handover() {") && !kept.contains("/run/handover/taken"));
    }
}
