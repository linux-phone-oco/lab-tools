//! The invocation surface, declared once with argenv.
//!   lpoco-hang-shutdown --linux DIR --source REV --config FILE --system-map FILE --vermagic TEXT --out DIR [--jobs N]

use argenv_resolve::*;

contract! {
    LINUX: String = Input {
        key: "linux",
        ty: Type::String,
        arg: Some(Arg { value_name: "DIR", ..Arg::long("linux") }),
        summary: "A clone of the kernel. Read only: the source is taken with `git archive`, no branch is switched.",
        ..Input::EMPTY
    };

    SOURCE: String = Input {
        key: "source",
        ty: Type::String,
        arg: Some(Arg { value_name: "REV", ..Arg::long("source") }),
        summary: "The tag or commit of the kernel the module is for.",
        ..Input::EMPTY
    };

    CONFIG: String = Input {
        key: "config",
        ty: Type::String,
        arg: Some(Arg { value_name: "FILE", ..Arg::long("config") }),
        summary: "That kernel's .config.",
        ..Input::EMPTY
    };

    SYSTEM_MAP: String = Input {
        key: "system_map",
        ty: Type::String,
        arg: Some(Arg { value_name: "FILE", ..Arg::long("system-map") }),
        summary: "That kernel's System.map: every symbol the module asks for must be exported there.",
        ..Input::EMPTY
    };

    VERMAGIC: String = Input {
        key: "vermagic",
        ty: Type::String,
        arg: Some(Arg { value_name: "TEXT", ..Arg::long("vermagic") }),
        summary: "The vermagic of that kernel's own modules (modinfo -F vermagic): the built one must say the same.",
        ..Input::EMPTY
    };

    OUT: String = Input {
        key: "out",
        ty: Type::String,
        arg: Some(Arg { value_name: "DIR", ..Arg::long("out") }),
        summary: "A build folder of the caller's (about 2 GB). The module is DIR/mod/lpoco_hang_shutdown.ko; its bytes depend on this path.",
        ..Input::EMPTY
    };

    JOBS: String = Input {
        key: "jobs",
        ty: Type::String,
        arg: Some(Arg { value_name: "N", ..Arg::long("jobs") }),
        summary: "Jobs make runs at once (default 2).",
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

/// The usage `--help` prints, read from the declaration above.
pub fn usage() -> String {
    let mut out = String::from(
        "Usage: lpoco-hang-shutdown --linux DIR --source REV --config FILE --system-map FILE --vermagic TEXT --out DIR [--jobs N]\n\nBuild lpoco_hang_shutdown.ko for one kernel, check it against that kernel and print its sha256 and path. Needs clang/LLVM and no phone.\n\nArguments:\n",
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
