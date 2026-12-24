//! land-check's invocation surface, declared once with argenv.
//!
//!   land-check plan [--json]     which crates' tests a change can break, and why; runs nothing
//!   land-check test [--jobs N]   build the workspace's tests and run the planned ones
//!
//! LAND_CHECK_WHOLE=1 runs the whole workspace whatever changed.

use argenv_resolve::*;

#[derive(Clone, Copy, PartialEq, Eq, Debug, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Command {
    Plan,
    Test,
}

impl Command {
    pub const TOKENS: &'static [&'static str] = &["plan", "test"];
}

impl FromRaw for Command {
    fn from_raw(s: &str) -> Option<Command> {
        Some(match s.trim() {
            "plan" => Command::Plan,
            "test" => Command::Test,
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
        summary: "What to do: say which tests a change can break (plan), or run them (test).",
        ..Input::EMPTY
    };

    JSON: bool, Command = Input {
        key: "json",
        ty: Type::Bool,
        subcommands: &[Command::Plan],
        default: Some(false),
        arg: Some(Arg::long("json")),
        summary: "plan: the plan as JSON.",
        ..Input::EMPTY
    };

    JOBS: u64, Command = Input {
        key: "jobs",
        ty: Type::Uint,
        subcommands: &[Command::Test],
        // two of the six CPUs the agents' slice is pinned to (agents.slice): the phones' runs come first
        default: Some(2),
        arg: Some(Arg { value_name: "N", ..Arg::long("jobs") }),
        summary: "test: how many test binaries run side by side (default 2).",
        ..Input::EMPTY
    };

    WHOLE: bool = Input {
        key: "whole",
        ty: Type::Bool,
        default: Some(false),
        env: Some(Env { name: "LAND_CHECK_WHOLE", ..Env::EMPTY }),
        summary: "Run the whole workspace whatever changed.",
        ..Input::EMPTY
    };
}

pub const USAGE: &str = "Usage: land-check plan [--json]\n       land-check test [--jobs N]\n\
LAND_CHECK_WHOLE=1 runs the whole workspace whatever changed.";

/// What was asked.
pub struct Ask {
    pub command: Command,
    pub json: bool,
    pub jobs: usize,
    pub whole: bool,
}

/// Reads the words and the environment; a mistake is said with the usage.
pub fn ask() -> Result<Ask, String> {
    let model = Contract::records();
    let r = argenv_resolve::parse(&model);
    let policy = argenv_resolve::LintPolicy::default();
    let errors: Vec<String> = argenv_resolve::lint(&model, &r)
        .iter()
        .filter(|f| policy.severity(f) == argenv_resolve::Severity::Error)
        .map(|f| f.to_string())
        .collect();
    let command = Contract::COMMAND.get_from(&r);
    let words = r.positionals().len();
    match command {
        Some(command) if errors.is_empty() && words == 1 => Ok(Ask {
            command,
            json: Contract::JSON.get_from(&r).unwrap_or(false),
            jobs: usize::try_from(Contract::JOBS.get_from_or_default(&r).unwrap_or_default())
                .ok()
                .filter(|n| *n > 0)
                .ok_or_else(|| format!("--jobs is 1 or more\n\n{USAGE}"))?,
            whole: Contract::WHOLE.get_from(&r).unwrap_or(false),
        }),
        _ => Err(format!("{}\n\n{USAGE}", errors.join("\n"))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_declaration_holds() {
        assert!(
            Contract::problems().is_empty(),
            "{:#?}",
            Contract::problems()
        );
    }
}
