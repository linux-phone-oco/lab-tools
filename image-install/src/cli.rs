//! image-install's invocation surface, declared once with argenv.
//!
//!   image-install plan now --device FILE --set FILE [--put-back] [--dry-run]   make the plans of an image set (image-set.json, beside its image files) as the declaration's [install] says, beside the set: install.toml (boot from RAM, and the push and entry of the root); where the declaration declares steps, install-steps.toml and install-steps-left-to-itself.toml; where it declares [install.partition_write], install-write.toml. With --put-back none of those: the plans that put a composition back or repair one half written, install-steps-put-back.toml and install-write-put-back.toml, which go on whatever the battery answers ([install.battery] not_passed = "goes on")
//!   image-install run now --plan FILE [--partition NAME] [--dry-run]   run a plan: an install.toml (boot from RAM, push the root compressed, enter it, the way back on a failure), an install-steps.toml (the device's declared steps: write to the slot it is not on, read back, activate) or an install-write.toml (boot the writer from RAM, write the image of the partition named by --partition and read it back); refused where the declaration the plan names reads differently than when it was made; --dry-run lists its commands, says the same of the declaration and changes nothing
//!   image-install check [--device FILE [--image NAME]] [--plan FILE]   check each file given: the declaration's [install] reads and says how long its way back waits; with --image, a plan of that image can be made of it (asked before anything is built); the declaration a plan names reads as when it was made, and its images are the files whose sha256 it names; changes nothing
//!   image-install probe now --device FILE [--json] [--dry-run]   run the script a slot write runs, and its read-back, on the phone against files the probe makes in a folder of its own in [install.android] stage, never a partition; each case's verdict, then the folder removed; --json the answer as JSON (schema/probe.schema.json); --dry-run lists each line it would give the phone; ends with another status than 0 unless every case holds
//!   image-install schema --kind install|probe   print the JSON Schema of install.toml or of a probe's answer, projected from the types

use argenv_resolve::*;

#[derive(Clone, Copy, PartialEq, Eq, Debug, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Command {
    Plan,
    Run,
    Check,
    Probe,
    Schema,
}

impl FromRaw for Command {
    fn from_raw(s: &str) -> Option<Command> {
        match s.trim() {
            "plan" => Some(Command::Plan),
            "run" => Some(Command::Run),
            "check" => Some(Command::Check),
            "probe" => Some(Command::Probe),
            "schema" => Some(Command::Schema),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Verb {
    Now,
}

impl FromRaw for Verb {
    fn from_raw(s: &str) -> Option<Verb> {
        match s.trim() {
            "now" => Some(Verb::Now),
            _ => None,
        }
    }
}

contract! {
    COMMAND: Command = Input {
        key: "command",
        ty: Type::Enum,
        allowed: &["plan", "run", "check", "probe", "schema"],
        arg: Some(Arg::positional(0)),
        summary: "What to do (plan: make the plans of an image set; run: run a plan on the device; probe: try a write's script on the phone against files of its own; check, schema: see the usage above).",
        ..Input::EMPTY
    };

    VERB: Verb, Command = Input {
        key: "verb",
        ty: Type::Enum,
        allowed: &["now"],
        subcommands: &[Command::Plan, Command::Run, Command::Probe],
        arg: Some(Arg::positional(0)),
        summary: "now: say it means to act (a command that changes state needs an explicit verb).",
        ..Input::EMPTY
    };

    DEVICE: String, Command = Input {
        key: "device",
        ty: Type::String,
        subcommands: &[Command::Plan, Command::Check, Command::Probe],
        arg: Some(Arg { value_name: "FILE", ..Arg::long("device") }),
        summary: "plan, check, probe: the device's declaration (its [device], [boot] back_wait and [install]).",
        ..Input::EMPTY
    };

    SET: String, Command = Input {
        key: "set",
        ty: Type::String,
        subcommands: &[Command::Plan],
        arg: Some(Arg { value_name: "FILE", ..Arg::long("set") }),
        summary: "plan: the image set (image-set.json) of the images; they lie beside it, and so do the plans made.",
        ..Input::EMPTY
    };

    PUT_BACK: bool, Command = Input {
        key: "put_back",
        ty: Type::Bool,
        subcommands: &[Command::Plan],
        arg: Some(Arg::long("put-back")),
        summary: "plan: make only the plans that put a composition back or repair one (install-steps-put-back.toml, install-write-put-back.toml); they ask the battery and go on whatever it answers. Never for a first write.",
        ..Input::EMPTY
    };

    PLAN: String, Command = Input {
        key: "plan",
        ty: Type::String,
        subcommands: &[Command::Run, Command::Check],
        arg: Some(Arg { value_name: "FILE", ..Arg::long("plan") }),
        summary: "run, check: the plan (install.toml, install-steps.toml or install-write.toml) of the image; refused while the declaration it names reads differently.",
        ..Input::EMPTY
    };

    PARTITION: String, Command = Input {
        key: "partition",
        ty: Type::String,
        subcommands: &[Command::Run],
        arg: Some(Arg { value_name: "NAME", ..Arg::long("partition") }),
        summary: "run, with a plan of writes: the one partition written, by its partlabel; only where those the plan declares before it already hold their images.",
        ..Input::EMPTY
    };

    IMAGE: String, Command = Input {
        key: "image",
        ty: Type::String,
        subcommands: &[Command::Check],
        arg: Some(Arg { value_name: "NAME", ..Arg::long("image") }),
        summary: "check: the name the image will have, as the device names its images: a plan of it is made and refused as `plan` would ([install.lease.NAME] is its lease).",
        ..Input::EMPTY
    };

    KIND: String, Command = Input {
        key: "kind",
        ty: Type::String,
        subcommands: &[Command::Schema],
        arg: Some(Arg { value_name: "KIND", ..Arg::long("kind") }),
        summary: "schema: the kind whose JSON Schema is printed (install, probe).",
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
        summary: "Print the version and stop.",
        ..Input::EMPTY
    };

    DRY_RUN: bool, Command = Input {
        key: "dry_run",
        ty: Type::Bool,
        subcommands: &[Command::Plan, Command::Run, Command::Probe],
        arg: Some(Arg::long("dry-run")),
        summary: "plan, run, probe: only list what would be written or run; nothing is written or changed.",
        ..Input::EMPTY
    };

    JSON: bool, Command = Input {
        key: "json",
        ty: Type::Bool,
        subcommands: &[Command::Probe],
        arg: Some(Arg::long("json")),
        summary: "probe: the answer as JSON (schema/probe.schema.json), not as lines.",
        ..Input::EMPTY
    };
}

/// The usage `--help` prints: every declared argument with its summary.
pub fn usage(name: &str, about: &str) -> String {
    let mut out = format!("Usage: {name} [OPTIONS] [ARGS]\n\n{about}\n\nArguments:\n");
    for r in Contract::records() {
        let sig = r.usage();
        if !sig.is_empty() {
            out.push_str(&format!(
                "  {sig:<22} {}\n",
                r.summary.clone().unwrap_or_default()
            ));
        }
    }
    out
}
