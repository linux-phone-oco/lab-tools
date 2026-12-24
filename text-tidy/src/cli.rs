//! text-tidy's invocation surface, declared once with argenv.

use argenv_resolve::*;

contract! {
    COMMAND: String = Input {
        key: "command",
        ty: Type::Enum,
        allowed: &["check", "mask"],
        arg: Some(Arg::positional(0)),
        summary: "check: refuse every value that is no stand-in. mask: put the stand-ins in.",
        ..Input::EMPTY
    };

    REPO: String = Input {
        key: "repo",
        ty: Type::String,
        arg: Some(Arg { value_name: "FOLDER", ..Arg::long("repo") }),
        summary: "The repository whose tracked files are read (default: here).",
        ..Input::EMPTY
    };

    MAP: String = Input {
        key: "map",
        ty: Type::String,
        arg: Some(Arg { value_name: "FILE", ..Arg::long("map") }),
        env: Some(Env::new("TEXT_TIDY_MAP")),
        summary: "mask: the lab machine's own map of values to stand-ins, read and added to (mode 600, never in git).",
        ..Input::EMPTY
    };

    HELP: bool = Input {
        key: "help",
        ty: Type::Bool,
        arg: Some(Arg { short: Some('h'), ..Arg::long("help") }),
        summary: "Print this usage and stop.",
        ..Input::EMPTY
    };

    VERSION: bool = Input {
        key: "version",
        ty: Type::Bool,
        default: Some(false),
        arg: Some(Arg::long("version")),
        summary: "Print the version and stop.",
        ..Input::EMPTY
    };
}

/// The usage `--help` prints, read from the declaration above.
pub fn usage() -> String {
    let mut out = String::from(
        "Usage: text-tidy check [--repo FOLDER]\n       text-tidy mask --map FILE [--repo FOLDER]\n\nTracked text holds only stand-ins. check names file, line and kind, never the value; exit 1 when it finds one.\nA value known to be harmless is listed in text-tidy-allow.txt at the root: VALUE  # reason.\n\nArguments:\n",
    );
    for r in &Contract::records() {
        let sig = r.usage();
        if !sig.is_empty() {
            out.push_str(&format!(
                "  {sig:<16} {}\n",
                r.summary.clone().unwrap_or_default()
            ));
        }
    }
    out
}
