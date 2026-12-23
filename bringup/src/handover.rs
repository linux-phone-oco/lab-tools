//! What the bring-up init gains with `[boot] hand_over = true`: the shell's `switch_root`, which asks the init
//! (handover/switch_root.sh), the check that the root can be started (handover/probe.sh) and PID 1's answer and
//! hand-over (handover/pid1.sh). The init writes the first two out at its start, so a ramdisk needs no new file.
//! Without the declaration every text here is what the init had before.

const ASK: &str = include_str!("handover/switch_root.sh");
const PROBE: &str = include_str!("handover/probe.sh");
const PID1: &str = include_str!("handover/pid1.sh");

/// The end of an init that hands over to nothing.
const STAY: &str = "say \"ready\"\nwhile :; do sleep 3600; done\n";

/// The texts at init.sh's places.
pub(crate) struct Texts {
    /// before any shell is offered: what the hand-over keeps and the two scripts written out
    pub setup: String,
    /// after the log window's writer is started: its process kept, to end it at the hand-over
    pub window_loop: &'static str,
    /// after the serial shell's loop is started, the same
    pub shell_loop: &'static str,
    /// how the init ends: the loop that answers, or the plain wait
    pub end: &'static str,
}

pub(crate) fn texts(declared: bool) -> Texts {
    if !declared {
        return Texts {
            setup: String::new(),
            window_loop: "",
            shell_loop: "",
            end: STAY,
        };
    }
    Texts {
        setup: format!(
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
        window_loop: "WINDOW_LOOP=$!\n",
        shell_loop: "    SHELL_LOOP=$!\n",
        end: PID1,
    }
}
