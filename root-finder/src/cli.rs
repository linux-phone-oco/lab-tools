//! The invocation surface, declared once with argenv.

use argenv_resolve::*;

contract! {
    PARTITION: String = Input {
        key: "partition",
        ty: Type::String,
        arg: Some(Arg { value_name: "PARTNAME", ..Arg::long("partition") }),
        summary: "The partition's name in its table (required).",
        ..Input::EMPTY
    };

    LABEL: String = Input {
        key: "label",
        ty: Type::String,
        arg: Some(Arg { value_name: "LABEL", ..Arg::long("label") }),
        summary: "The volume label a whole root of ours has (required).",
        ..Input::EMPTY
    };

    SYS: String = Input {
        key: "sys",
        ty: Type::String,
        arg: Some(Arg { value_name: "DIR", ..Arg::long("sys") }),
        summary: "Where sysfs is mounted (default /sys).",
        ..Input::EMPTY
    };

    DEV: String = Input {
        key: "dev",
        ty: Type::String,
        arg: Some(Arg { value_name: "DIR", ..Arg::long("dev") }),
        summary: "Where the device nodes are (default /dev).",
        ..Input::EMPTY
    };

    WAIT: u64 = Input {
        key: "wait",
        ty: Type::Uint,
        arg: Some(Arg { value_name: "SECONDS", ..Arg::long("wait") }),
        default: Some(20),
        summary: "How long to wait for the partition to be listed.",
        ..Input::EMPTY
    };

    PORT: u64 = Input {
        key: "port",
        ty: Type::Uint,
        arg: Some(Arg { value_name: "PORT", ..Arg::long("port") }),
        summary: "Say the line to whoever connects to this TCP port; one who answers with the word ends the wait.",
        ..Input::EMPTY
    };

    LISTEN_FOR: u64 = Input {
        key: "listen_for",
        ty: Type::Uint,
        arg: Some(Arg { value_name: "SECONDS", ..Arg::long("listen-for") }),
        default: Some(45),
        summary: "How long the port is served.",
        ..Input::EMPTY
    };

    WORD: String = Input {
        key: "word",
        ty: Type::String,
        arg: Some(Arg { value_name: "WORD", ..Arg::long("word") }),
        summary: "The restart word, given to --restart, and the answer on the port that ends the wait.",
        ..Input::EMPTY
    };

    RESTART: String = Input {
        key: "restart",
        ty: Type::String,
        arg: Some(Arg { value_name: "PROGRAM", ..Arg::long("restart") }),
        summary: "After saying, run PROGRAM --command WORD (lab-tools' restart2). None: print and end.",
        ..Input::EMPTY
    };

    FOR_ENTRY: bool = Input {
        key: "for_entry",
        ty: Type::Bool,
        arg: Some(Arg::long("for-entry")),
        summary: "The caller enters the root on exit 0 alone: needs --port and --word, takes no --restart.",
        ..Input::EMPTY
    };

    HELP: bool = Input {
        key: "help",
        ty: Type::Bool,
        arg: Some(Arg { short: Some('h'), ..Arg::long("help") }),
        summary: "Print this usage and stop.",
        ..Input::EMPTY
    };
}

/// The longest wait an argument may ask for.
const LONGEST_S: u64 = 3600;

/// What one line of arguments asks.
pub struct Line {
    pub partition: String,
    pub label: String,
    pub sys: String,
    pub dev: String,
    pub wait_s: u64,
    pub serve: Option<(u16, u64)>,
    pub word: Option<String>,
    /// the program to run with the word once all is said
    pub restart: Option<(String, String)>,
}

impl Line {
    pub fn of(r: &Resolution) -> Result<Line, String> {
        let (Some(partition), Some(label)) =
            (Contract::PARTITION.get_from(r), Contract::LABEL.get_from(r))
        else {
            return Err("--partition and --label are required".into());
        };
        // an empty label is every filesystem that has none; a superblock holds 16 bytes of one
        if partition.is_empty() || label.is_empty() || label.len() > 16 {
            return Err("--partition is a name, --label a volume label of 1 to 16 bytes".into());
        }
        // a wait without an end would be a phone without one, and a huge one overflows the clock's sum
        let seconds = |given: Option<u64>, default: u64| match given.unwrap_or(default) {
            fine @ 0..=LONGEST_S => Ok(fine),
            _ => Err(format!("--wait and --listen-for are at most {LONGEST_S} s")),
        };
        let wait_s = seconds(Contract::WAIT.get_from(r), 20)?;
        let listen_s = seconds(Contract::LISTEN_FOR.get_from(r), 45)?;
        let serve = match Contract::PORT.get_from(r) {
            Some(port) => Some((
                u16::try_from(port).map_err(|_| "--port is a TCP port")?,
                listen_s,
            )),
            None => None,
        };
        let word = Contract::WORD.get_from(r);
        let restart = match (Contract::RESTART.get_from(r), &word) {
            (Some(program), Some(word)) => Some((program, word.clone())),
            (Some(_), None) => return Err("--restart needs --word".into()),
            (None, _) => None,
        };
        // a caller that enters a root is told no by the word over the port, and passes this flag so that a finder
        // whose 0 the word does not take away refuses its line
        if Contract::FOR_ENTRY.get_from(r).unwrap_or(false)
            && (serve.is_none() || word.is_none() || restart.is_some())
        {
            return Err("--for-entry takes --port and --word, and no --restart".into());
        }
        Ok(Line {
            partition,
            label,
            sys: Contract::SYS.get_from(r).unwrap_or_else(|| "/sys".into()),
            dev: Contract::DEV.get_from(r).unwrap_or_else(|| "/dev".into()),
            wait_s,
            serve,
            word,
            restart,
        })
    }
}

pub fn usage() -> String {
    let mut out = String::from(
        "Usage: lpoco-root-finder --partition PARTNAME --label LABEL [--for-entry] [--port PORT --listen-for SECONDS] [--restart PROGRAM --word WORD]\n\nSay whether the one partition of that name holds a whole root of ours; it reads only. Exit: 0 root, 1 no root of ours,\n2 could not read, 3 ours and written to, 4 the restart program came back, 5 the word came over the port (whatever was found: enter no root), 6 the port\nfor the word could not be taken (enter no root), 64 a wrong line or this help.\n--restart restarts whatever was found, a root too.\n\nArguments:\n",
    );
    for r in &Contract::records() {
        let sig = r.usage();
        if !sig.is_empty() {
            out.push_str(&format!(
                "  {sig:<24} {}\n",
                r.summary.clone().unwrap_or_default()
            ));
        }
    }
    out
}
