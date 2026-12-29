//! lpoco-health's invocation surface, declared once with argenv: its commands, their arguments and the
//! environment variables it reads. (`tone` and `data` are the checks' own helpers, with parsers of their own
//! in tone.rs and data.rs; they are dispatched before this surface is read.)
//!
//!   lpoco-health [run]                       run every test now; exit 1 when unhealthy
//!   lpoco-health latest                      print the latest report
//!   lpoco-health verdict                     exit by this start's latest report: 0 healthy, 3 unhealthy, 4 no report yet, 2 cannot tell
//!   lpoco-health list                        the tests, switches and conditions as they stand
//!   lpoco-health conditions                  what this phone finds out about itself right now
//!   lpoco-health off TEST --reason WORDS     switch a test off, with a reason (--by WHO, or LPOCO_HEALTH_BY)
//!   lpoco-health on TEST                     switch it on again
//!   lpoco-health awake [--once]             hold the kernel wake lock lpoco-awake (the lab phone's keep-awake; --once: one step)
//!   lpoco-health after-boot                  wait LPOCO_HEALTH_SETTLE seconds (120), then run once: the OpenRC form of lpoco-health.timer
//!   lpoco-health suspend plan|cycle         one controlled suspend and wake, counted (--seconds N, --settle N, --before CMD, --after CMD; the way back is the manifest's)
//!   lpoco-health brought-up                  what this root brings up, one change after another: exit 0 one at most, 3 more, 2 cannot tell
//!   lpoco-health up [check]                  one beat of the root's own lease: written while the root is well (exit 0; 3 not well; 1 cannot tell, nothing written); check: the health check's line
//!   lpoco-health came-up                     did this start come up well from storage: one line of JSON, exit 0 well, 3 not well, 4 not yet, 2 cannot tell
//!   lpoco-health mark-when-well [check]      the booted slot marked successful on came-up's well alone: exit 0 marked or no slots, 4 not marked, 2 the write did not take
//!   lpoco-health shutdown-bound arm VERB     run by systemd-shutdown's hook: end this reboot or poweroff by sysrq where it has not ended in the bound; exit 0 armed or nothing to arm, 1 nothing bounds it
//!   lpoco-health shutdown-bound check        the health check's three lines: is the next shutdown bounded, what the pstore says of the last ones, and the watchdog's time at a restart
//!   lpoco-health restart-word check          the health check's line: the restart word's program is there (nothing is run)
//!   lpoco-health day start|sample|check|end  a day the phone holds by itself: start it (--for SECONDS, or the manifest's day_s), one beat of its sampler, the health check's six lines, end it (part health/day)

use argenv_resolve::*;

#[derive(Clone, Copy, PartialEq, Eq, Debug, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Command {
    Run,
    Latest,
    Verdict,
    List,
    Conditions,
    Off,
    On,
    Suspend,
    Awake,
    #[serde(rename = "after-boot")]
    AfterBoot,
    #[serde(rename = "brought-up")]
    BroughtUp,
    Up,
    #[serde(rename = "came-up")]
    CameUp,
    #[serde(rename = "mark-when-well")]
    MarkWhenWell,
    #[serde(rename = "shutdown-bound")]
    ShutdownBound,
    #[serde(rename = "restart-word")]
    RestartWord,
    Day,
}

impl Command {
    pub const TOKENS: &'static [&'static str] = &[
        "run",
        "latest",
        "verdict",
        "list",
        "conditions",
        "off",
        "on",
        "suspend",
        "awake",
        "after-boot",
        "brought-up",
        "up",
        "came-up",
        "mark-when-well",
        "shutdown-bound",
        "restart-word",
        "day",
    ];
}

impl FromRaw for Command {
    fn from_raw(s: &str) -> Option<Command> {
        Some(match s.trim() {
            "run" => Command::Run,
            "latest" => Command::Latest,
            "verdict" => Command::Verdict,
            "list" => Command::List,
            "conditions" => Command::Conditions,
            "off" => Command::Off,
            "on" => Command::On,
            "suspend" => Command::Suspend,
            "awake" => Command::Awake,
            "after-boot" => Command::AfterBoot,
            "brought-up" => Command::BroughtUp,
            "up" => Command::Up,
            "came-up" => Command::CameUp,
            "mark-when-well" => Command::MarkWhenWell,
            "shutdown-bound" => Command::ShutdownBound,
            "restart-word" => Command::RestartWord,
            "day" => Command::Day,
            _ => return None,
        })
    }
}

contract! {
    COMMAND: Command = Input {
        key: "command",
        ty: Type::Enum,
        allowed: Command::TOKENS,
        arg: Some(Arg::positional(0)),
        summary: "What to do (run when none is said). verdict: exit 0 healthy, 3 unhealthy, 4 no report of this start yet, 2 the report cannot be read. brought-up: exit 0 the root brings up one change at most, 3 more than one, 2 its composition cannot be read. up: exit 0 the lease written, 3 the root is not well, 1 it cannot tell; the last two write nothing. came-up: did this start come up well from storage (one line of JSON; exit 0 well, 3 not well, 4 not yet, 2 cannot tell; writes nothing). mark-when-well: on came-up's well alone, mark the booted slot successful by its letter (one line of JSON; exit 0 marked or no slots, 4 not marked, 2 the write did not take). shutdown-bound: a reboot or poweroff ended by sysrq where it has not ended in the bound of /etc/lpoco-health/shutdown-bound.",
        ..Input::EMPTY
    };

    TEST: String, Command = Input {
        key: "test",
        ty: Type::String,
        subcommands: &[Command::Off, Command::On],
        arg: Some(Arg::positional(0)),
        summary: "The test to switch (lpoco-health list says them).",
        ..Input::EMPTY
    };

    REASON: String, Command = Input {
        key: "reason",
        ty: Type::String,
        subcommands: &[Command::Off],
        arg: Some(Arg { value_name: "WORDS", ..Arg::long("reason") }),
        summary: "Why the test is off: a test is never switched off without one.",
        ..Input::EMPTY
    };

    BY: String, Command = Input {
        key: "by",
        ty: Type::String,
        subcommands: &[Command::Off],
        arg: Some(Arg { value_name: "WHO", ..Arg::long("by") }),
        env: Some(Env::new("LPOCO_HEALTH_BY")),
        summary: "Who switches it (the login by default).",
        ..Input::EMPTY
    };

    VERB: String, Command = Input {
        key: "verb",
        ty: Type::String,
        subcommands: &[Command::Suspend, Command::Up, Command::MarkWhenWell, Command::ShutdownBound, Command::RestartWord, Command::Day],
        arg: Some(Arg::positional(0)),
        summary: "suspend: plan (what a cycle would do, changing nothing) or cycle (one suspend and wake, counted). up and mark-when-well: check (the health check's line), or none for one beat. shutdown-bound: arm (what its hook runs) or check (the health check's lines). restart-word: check. day: start (mark a run's start), sample (one beat of its timer), check (the health check's six lines) or end.",
        ..Input::EMPTY
    };

    FOR: u64, Command = Input {
        key: "for",
        ty: Type::Uint,
        subcommands: &[Command::Day],
        arg: Some(Arg { value_name: "SECONDS", ..Arg::long("for") }),
        summary: "day start: the length of this run in seconds (the manifest's [health] day_s when unsaid).",
        ..Input::EMPTY
    };

    SHUTDOWN_VERB: String, Command = Input {
        key: "shutdown",
        ty: Type::String,
        subcommands: &[Command::ShutdownBound],
        arg: Some(Arg::positional(1)),
        summary: "shutdown-bound arm: the shutdown under way, as systemd-shutdown names it to its hooks (reboot or poweroff; any other is left alone).",
        ..Input::EMPTY
    };

    WATCHDOG_USEC: u64, Command = Input {
        key: "watchdog_usec",
        ty: Type::Uint,
        subcommands: &[Command::ShutdownBound],
        env: Some(Env::new("WATCHDOG_USEC")),
        summary: "shutdown-bound arm: the watchdog's time at this shutdown in microseconds, as systemd-shutdown hands it to its hooks (0 at a poweroff); the armed line says it, or without it the time the watchdog's drop-in asks for a reboot.",
        ..Input::EMPTY
    };

    SECONDS: u64, Command = Input {
        key: "seconds",
        ty: Type::Uint,
        subcommands: &[Command::Suspend],
        default: Some(15),
        arg: Some(Arg { value_name: "N", ..Arg::long("seconds") }),
        summary: "suspend: how long the phone sleeps before the RTC wakes it (default 15; the way back must outlast it).",
        ..Input::EMPTY
    };

    SETTLE: u64, Command = Input {
        key: "settle",
        ty: Type::Uint,
        subcommands: &[Command::Suspend],
        default: Some(2),
        arg: Some(Arg { value_name: "N", ..Arg::long("settle") }),
        summary: "suspend: seconds to let the phone settle after waking before it is counted again (default 2).",
        ..Input::EMPTY
    };

    BEFORE: String, Command = Input {
        key: "before",
        ty: Type::String,
        subcommands: &[Command::Suspend],
        arg: Some(Arg { value_name: "CMD", ..Arg::long("before") }),
        summary: "suspend cycle: a command (sh -c) run after the services are stopped, ahead of the suspend; if it fails the cycle is refused.",
        ..Input::EMPTY
    };

    AFTER: String, Command = Input {
        key: "after",
        ty: Type::String,
        subcommands: &[Command::Suspend],
        arg: Some(Arg { value_name: "CMD", ..Arg::long("after") }),
        summary: "suspend cycle: a command (sh -c) run once the counters are read, before the services start again; always run when --before was.",
        ..Input::EMPTY
    };

    TRACE: bool, Command = Input {
        key: "trace",
        ty: Type::Bool,
        default: Some(false),
        subcommands: &[Command::Suspend],
        arg: Some(Arg::long("trace")),
        summary: "suspend cycle: switch on the manifest's trace for this cycle ([health] suspend_trace_dyndbg: dynamic_debug sites; suspend_trace_irq: irq handler entries) before the suspend, collect what they said after the wake into the report and var/lib/lpoco-health/suspend/cycle.trace and cycle.dmesg, and switch them off again. Without it nothing is changed.",
        ..Input::EMPTY
    };

    ONCE: bool, Command = Input {
        key: "once",
        ty: Type::Bool,
        default: Some(false),
        subcommands: &[Command::Awake],
        arg: Some(Arg::long("once")),
        summary: "awake: take one step (hold or release the wake lock as the phone stands) and stop, not every 5 s.",
        ..Input::EMPTY
    };

    BOOT_SETTLE: u64, Command = Input {
        key: "settle_after_boot",
        ty: Type::Uint,
        default: Some(120),
        subcommands: &[Command::AfterBoot],
        arg: Some(Arg { value_name: "N", ..Arg::long("wait") }),
        env: Some(Env::new("LPOCO_HEALTH_SETTLE")),
        summary: "after-boot: seconds to wait after the init script starts before the runner runs (default 120, as lpoco-health.timer's OnBootSec: services start and the signal processors load for about a minute and a half).",
        ..Input::EMPTY
    };

    RUNNER: String, Command = Input {
        key: "runner",
        ty: Type::String,
        subcommands: &[Command::AfterBoot],
        arg: Some(Arg { value_name: "PROGRAM", ..Arg::long("runner") }),
        env: Some(Env::new("LPOCO_HEALTH_RUNNER")),
        summary: "after-boot: the program run once (with the argument run) after the wait; this program itself when unset; a test points it at a made-up one.",
        ..Input::EMPTY
    };

    ROOT: String = Input {
        key: "root",
        ty: Type::String,
        env: Some(Env::new("LPOCO_HEALTH_ROOT")),
        summary: "The phone's root, empty on the phone itself; a test points it at a made-up one.",
        ..Input::EMPTY
    };

    HELP: bool = Input {
        key: "help",
        ty: Type::Bool,
        default: Some(false),
        arg: Some(Arg { short: Some('h'), ..Arg::long("help") }),
        summary: "Print this usage and stop.",
        ..Input::EMPTY
    };

    VERSION: bool = Input {
        key: "version",
        ty: Type::Bool,
        default: Some(false),
        arg: Some(Arg::long("version")),
        summary: "Print the version (the lpoco family's one version) and stop.",
        ..Input::EMPTY
    };

    FORCE: bool, Command = Input {
        key: "force",
        ty: Type::Bool,
        default: Some(false),
        subcommands: &[Command::Off],
        arg: Some(Arg::long("force")),
        summary: "Switch off a test no run has named yet.",
        ..Input::EMPTY
    };
}

/// The usage `--help` prints: the program's line, then every declared argument and environment
/// variable with its summary, all read from the declaration above.
pub fn usage(name: &str, about: &str) -> String {
    let mut out = format!("Usage: {name} [OPTIONS] [ARGS]\n\n{about}\n");
    let records = Contract::records();
    let mut args = String::new();
    let mut envs = String::new();
    for r in &records {
        let summary = r.summary.clone().unwrap_or_default();
        let sig = r.usage();
        if !sig.is_empty() {
            args.push_str(&format!("  {sig:<22} {summary}\n"));
        }
        for e in r.env_names() {
            envs.push_str(&format!("  {e:<22} {summary}\n"));
        }
    }
    if !args.is_empty() {
        out.push_str(&format!("\nArguments:\n{args}"));
    }
    if !envs.is_empty() {
        out.push_str(&format!("\nEnvironment:\n{envs}"));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    fn resolve(args: &[&str], env: &[(&str, &str)]) -> Resolution {
        let args: Vec<String> = args.iter().map(|s| s.to_string()).collect();
        let env: BTreeMap<String, String> = env
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect();
        Invocation {
            args: &args,
            env: &env,
        }
        .resolve(&Contract::records())
    }

    #[test]
    fn the_declaration_holds() {
        assert!(
            Contract::problems().is_empty(),
            "{:#?}",
            Contract::problems()
        );
    }

    #[test]
    fn off_takes_a_test_a_reason_and_a_hand_from_the_environment() {
        let r = resolve(
            &["off", "sms-loopback", "--reason", "no plan"],
            &[("LPOCO_HEALTH_BY", "grenudi")],
        );
        assert_eq!(Contract::COMMAND.get_from(&r), Some(Command::Off));
        assert_eq!(Contract::TEST.get_from(&r).as_deref(), Some("sms-loopback"));
        assert_eq!(Contract::REASON.get_from(&r).as_deref(), Some("no plan"));
        assert_eq!(Contract::BY.get_from(&r).as_deref(), Some("grenudi"));
    }
}
