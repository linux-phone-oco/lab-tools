//! lpoco-promote: the promotion procedure's table, asked without a phone. The procedure itself is the library, run
//! by a lab's own entry file; this program reaches no phone and changes nothing.
//!
//!   lpoco-promote table [--json] [--device FILE]   each step that changes the phone, where a run that dies in it
//!                                                  leaves the phone and the way back; --json the same as JSON
//!                                                  (schema/table.schema.json); --device the table of that lab's plan

use argenv_resolve::*;
use std::io::Write as _;
use std::path::PathBuf;

#[derive(Clone, Copy, PartialEq, Eq, Debug, serde::Serialize)]
#[serde(rename_all = "snake_case")]
enum Command {
    Table,
}

impl FromRaw for Command {
    fn from_raw(s: &str) -> Option<Command> {
        (s.trim() == "table").then_some(Command::Table)
    }
}

contract! {
    COMMAND: Command = Input {
        key: "command",
        ty: Type::Enum,
        allowed: &["table"],
        arg: Some(Arg::positional(0)),
        summary: "table: each step of a promotion that changes the phone, what the phone holds where a run dies in it, and the way back.",
        ..Input::EMPTY
    };

    JSON: bool = Input {
        key: "json",
        ty: Type::Bool,
        default: Some(false),
        arg: Some(Arg::long("json")),
        summary: "The answer as JSON (schema/table.schema.json).",
        ..Input::EMPTY
    };

    DEVICE: String = Input {
        key: "device",
        ty: Type::String,
        arg: Some(Arg { value_name: "FILE", ..Arg::long("device") }),
        summary: "A lab's device.toml: the table of the plan its [procedures.promote] declares, with its slots, its words and its evidence. Without it, the table of every plan.",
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
}

fn usage() -> String {
    let mut out = String::from(
        "Usage: lpoco-promote table [--json] [--device FILE]\n\nThe promotion procedure's table. Reaches no phone.\n\nArguments:\n",
    );
    for r in &Contract::records() {
        let sig = r.usage();
        if !sig.is_empty() {
            let summary = r.summary.clone().unwrap_or_default();
            out.push_str(&format!("  {sig:<22} {summary}\n"));
        }
    }
    out
}

fn run(r: &Resolution) -> Result<String, String> {
    if Contract::HELP.get_from(r).unwrap_or(false) {
        return Ok(usage());
    }
    Contract::COMMAND
        .get_from(r)
        .ok_or("lpoco-promote needs a command: table (see --help)")?;
    let device = Contract::DEVICE.get_from(r).map(PathBuf::from);
    let json = Contract::JSON.get_from(r).unwrap_or(false);
    lpoco_promote::table::answer(device.as_deref(), json)
}

fn main() {
    let r = Contract::parse_and_lint(OnProblems::FailOnError);
    match run(&r) {
        // a reader that closes early (a pager, `head`) ends the print, not the program with a panic
        Ok(text) => {
            let _ = std::io::stdout().write_all(text.as_bytes());
        }
        Err(e) => {
            eprintln!("lpoco-promote: {e}");
            std::process::exit(2);
        }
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
