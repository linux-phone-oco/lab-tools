//! text-tidy's invocation surface, declared once with argenv.

use std::path::PathBuf;

use argenv_resolve::*;
use text_tidy::map::Start;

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
        summary: "A folder in the repository whose tracked files are read (default: here).",
        ..Input::EMPTY
    };

    MAP: String = Input {
        key: "map",
        ty: Type::String,
        arg: Some(Arg { value_name: "FILE", ..Arg::long("map") }),
        env: Some(Env::new("TEXT_TIDY_MAP")),
        summary: "The lab machine's map of values to stand-ins, outside every repository. mask reads and adds to it; check, when it is there, refuses its names too.",
        ..Input::EMPTY
    };

    NEW_MAP: bool = Input {
        key: "new_map",
        ty: Type::Bool,
        arg: Some(Arg::long("new-map")),
        summary: "mask: there is no map yet, start one at --map.",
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

/// What a command line asks for.
pub enum Command {
    Say(String),
    Check {
        repo: PathBuf,
        map: Option<PathBuf>,
    },
    Mask {
        repo: PathBuf,
        map: PathBuf,
        start: Start,
    },
}

struct Environment;

impl EnvSource for Environment {
    fn get(&self, name: &str) -> Option<String> {
        std::env::var(name).ok()
    }
    fn names(&self) -> Vec<String> {
        std::env::vars_os()
            .filter_map(|(name, _)| name.into_string().ok())
            .collect()
    }
}

/// The command a line asks for; one the declaration does not allow, or a word too many, is refused.
pub fn read(args: Vec<String>) -> Result<Command, String> {
    let records = Contract::records();
    let r = Invocation {
        args: &args,
        env: &Environment,
    }
    .resolve(&records);
    let errors: Vec<String> = lint(&records, &r)
        .iter()
        .filter(|f| f.severity() == Severity::Error)
        .map(ToString::to_string)
        .collect();
    if !errors.is_empty() {
        return Err(format!("{}\n\n{}", errors.join("; "), usage()));
    }
    if Contract::HELP.get_from(&r).unwrap_or(false) {
        return Ok(Command::Say(usage()));
    }
    if Contract::VERSION.get_from(&r).unwrap_or(false) {
        return Ok(Command::Say(format!(
            "text-tidy {}\n",
            env!("CARGO_PKG_VERSION")
        )));
    }
    if r.positionals().len() > 1 {
        return Err(format!("a word too many\n\n{}", usage()));
    }
    let repo = PathBuf::from(Contract::REPO.get_from(&r).unwrap_or_else(|| ".".into()));
    let map = Contract::MAP.get_from(&r).map(PathBuf::from);
    let start = match Contract::NEW_MAP.get_from(&r).unwrap_or(false) {
        true => Start::New,
        false => Start::Existing,
    };
    match (Contract::COMMAND.get_from(&r).as_deref(), map) {
        (Some("check"), map) if start == Start::Existing => Ok(Command::Check { repo, map }),
        (Some("mask"), Some(map)) => Ok(Command::Mask { repo, map, start }),
        (Some("mask"), None) => Err("mask takes --map FILE".into()),
        _ => Err(usage()),
    }
}

/// The usage `--help` prints, read from the declaration above.
pub fn usage() -> String {
    let mut out = String::from(
        "Usage: text-tidy check [--repo FOLDER] [--map FILE]\n       text-tidy mask --map FILE [--new-map] [--repo FOLDER]\n\nTracked text holds only stand-ins. check names file, line and kind, never the value.\nAn exception is a line of text-tidy-allow.txt at the root: KIND COUNT PATH  # reason.\nExit 0: nothing left; 1: something is; 2: it could not be done.\n\nArguments:\n",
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
