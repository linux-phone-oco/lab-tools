//! lpoco-lab's invocation surface, declared once with argenv: its commands, their arguments and the
//! environment variables it reads (backlog lpoco-lab-argenv; devlab is the same program under its old
//! name). The words are the ones clap gave it; the dispatcher in main.rs acts on the commands built here.
//!
//! argenv reads one level of subcommand: the first word is the command (`phone`, `kernel`, ...), and
//! for a command with actions the second word is its action, the rest positionals scoped to the
//! command. `TREE` is where each command is declared once: a row holds its words, what `--help`
//! prints, the inputs it takes and the `Cmd` it builds from them - so a row cannot be written without
//! its command. What `cargo test` holds (the tests below, and tests/parses.txt): every name a row lists
//! is declared, at the position and scope the row says; each row reads what it lists; every variant of
//! `Cmd` and its action enums is built by some row; and each command line builds exactly the `Cmd` it
//! built before the tree was declared once. The build refuses (`-D warnings`) a variant nothing builds.
//! argenv (0.4) has no tree of commands mapped to an enum of its own, so this is the local structure.

use crate::command::{
    Cmd, FastbootCmd, GuardCmd, JobCmd, JudgeCmd, KeeperCmd, KernelCmd, PhoneCmd, SuiteCmd,
};
use argenv_resolve::*;
use std::path::PathBuf;

/// The commands, each with the word that says it: the enum, `TOKENS` and the reading of a word, from one list.
macro_rules! commands {
    ($($variant:ident = $token:literal),+ $(,)?) => {
        #[derive(Clone, Copy, PartialEq, Eq, Debug, serde::Serialize)]
        #[serde(rename_all = "snake_case")]
        pub enum Command {
            $($variant),+
        }

        impl Command {
            pub const TOKENS: &'static [&'static str] = &[$($token),+];
            #[cfg(test)]
            pub const ALL: &'static [Command] = &[$(Command::$variant),+];
        }

        impl FromRaw for Command {
            fn from_raw(s: &str) -> Option<Command> {
                match s.trim() {
                    $($token => Some(Command::$variant),)+
                    _ => None,
                }
            }
        }
    };
}

commands! {
    Phone = "phone",
    Flash = "flash",
    Provision = "provision",
    Test = "test",
    Hear = "hear",
    Health = "health",
    Judge = "judge",
    Gather = "gather",
    Suite = "suite",
    Mcp = "mcp",
    Watch = "watch",
    Fastboot = "fastboot",
    Keeper = "keeper",
    Job = "job",
    Guard = "guard",
    Kernel = "kernel",
    Manifest = "manifest",
}

contract! {
    COMMAND: Command = Input {
        key: "command",
        ty: Type::Enum,
        allowed: Command::TOKENS,
        arg: Some(Arg::positional(0)),
        summary: "What to do.",
        ..Input::EMPTY
    };

    // --- the words after the command or its action ---

    NOW: String, Command = Input {
        key: "now",
        ty: Type::String,
        subcommands: &[Command::Flash, Command::Provision, Command::Gather],
        arg: Some(Arg { value_name: "NOW", ..Arg::positional(0) }),
        summary: "The word `now`: it changes the phone or this lab, so it is said.",
        ..Input::EMPTY
    };

    IMAGE: String, Command = Input {
        key: "image",
        ty: Type::String,
        subcommands: &[Command::Flash],
        arg: Some(Arg { value_name: "IMAGE", ..Arg::positional(1) }),
        summary: "The image to flash.",
        ..Input::EMPTY
    };

    BOOTLOADER_FILE: String, Command = Input {
        key: "bootloader_file",
        ty: Type::String,
        subcommands: &[Command::Flash],
        arg: Some(Arg { value_name: "BOOTLOADER", ..Arg::positional(2) }),
        summary: "The bootloader image.",
        ..Input::EMPTY
    };

    ACTION_NOW: String, Command = Input {
        key: "action_now",
        ty: Type::String,
        subcommands: &[Command::Suite, Command::Fastboot],
        arg: Some(Arg { value_name: "NOW", ..Arg::positional(1) }),
        summary: "The word `now`: it changes the phone, so it is said.",
        ..Input::EMPTY
    };

    KERNEL_NOW: String, Command = Input {
        key: "kernel_now",
        ty: Type::String,
        subcommands: &[Command::Kernel],
        arg: Some(Arg { value_name: "NOW", ..Arg::positional(2) }),
        summary: "The word `now`: it changes which kernel the phone boots.",
        ..Input::EMPTY
    };

    JOB_NAME: String, Command = Input {
        key: "job_name",
        ty: Type::String,
        subcommands: &[Command::Job],
        arg: Some(Arg { value_name: "NAME", ..Arg::positional(1) }),
        summary: "The job's name: letters, digits, '.', '_' and '-'; its unit is lpoco-job-NAME.",
        ..Input::EMPTY
    };

    JOB_SCRIPT: String, Command = Input {
        key: "job_script",
        ty: Type::String,
        subcommands: &[Command::Job],
        arg: Some(Arg { value_name: "SCRIPT", ..Arg::positional(2) }),
        summary: "The executable the job runs; its output is the job's log.",
        ..Input::EMPTY
    };

    NAME: String, Command = Input {
        key: "name",
        ty: Type::String,
        subcommands: &[Command::Kernel, Command::Keeper, Command::Fastboot],
        arg: Some(Arg { value_name: "NAME", ..Arg::positional(1) }),
        summary: "The kernel entry's name, the keeper's, or the bootloader variable's.",
        ..Input::EMPTY
    };

    VMLINUZ: String, Command = Input {
        key: "vmlinuz",
        ty: Type::String,
        subcommands: &[Command::Kernel],
        arg: Some(Arg { value_name: "VMLINUZ", ..Arg::positional(2) }),
        summary: "The kernel image (EFI) on the lab machine.",
        ..Input::EMPTY
    };

    DTB_FILE: String, Command = Input {
        key: "dtb_file",
        ty: Type::String,
        subcommands: &[Command::Kernel],
        arg: Some(Arg { value_name: "DTB", ..Arg::positional(3) }),
        summary: "The device tree on the lab machine.",
        ..Input::EMPTY
    };

    MODULES: String, Command = Input {
        key: "modules",
        ty: Type::String,
        subcommands: &[Command::Kernel],
        arg: Some(Arg { value_name: "MODULES", ..Arg::positional(4) }),
        summary: "A tar.gz holding lib/modules/RELEASE.",
        ..Input::EMPTY
    };

    COMPOSITION: String, Command = Input {
        key: "composition",
        ty: Type::String,
        subcommands: &[Command::Judge],
        arg: Some(Arg { value_name: "COMPOSITION", ..Arg::positional(1) }),
        summary: "The composition judged: the name of its [images.NAME] (proven-5).",
        ..Input::EMPTY
    };

    FROM_IMAGE: String, Command = Input {
        key: "from_image",
        ty: Type::String,
        subcommands: &[Command::Judge],
        arg: Some(Arg { value_name: "IMAGE", ..Arg::long("from-image") }),
        summary: "The [images.NAME] this start was of, where it is not the composition's own (the image that holds a boot lease for the hour).",
        ..Input::EMPTY
    };

    AGAINST: String, Command = Input {
        key: "against",
        ty: Type::String,
        subcommands: &[Command::Judge],
        arg: Some(Arg { value_name: "N", ..Arg::long("against") }),
        summary: "The proven composition the candidate is held to: no check of its baseline worse.",
        ..Input::EMPTY
    };

    BEFORE: String, Command = Input {
        key: "before",
        ty: Type::String,
        subcommands: &[Command::Judge],
        arg: Some(Arg { value_name: "BEFORE", ..Arg::positional(1) }),
        summary: "The earlier report (its JSON lines), a file on this machine.",
        ..Input::EMPTY
    };

    AFTER: String, Command = Input {
        key: "after",
        ty: Type::String,
        subcommands: &[Command::Judge],
        arg: Some(Arg { value_name: "AFTER", ..Arg::positional(2) }),
        summary: "The later report, held to BEFORE.",
        ..Input::EMPTY
    };

    EXPECTED: String, Command = Input {
        key: "expected",
        ty: Type::String,
        subcommands: &[Command::Judge],
        arg: Some(Arg { value_name: "IDS", ..Arg::long("expected") }),
        summary: "The checks expected to differ, their ids words apart (component/test, or the test alone).",
        ..Input::EMPTY
    };

    SAME: String, Command = Input {
        key: "same",
        ty: Type::String,
        subcommands: &[Command::Judge],
        arg: Some(Arg { value_name: "IDS", ..Arg::long("same") }),
        summary: "The checks whose words must not change (a count they print cannot be told otherwise), their ids words apart.",
        ..Input::EMPTY
    };

    WITHIN: String, Command = Input {
        key: "within",
        ty: Type::String,
        subcommands: &[Command::Judge, Command::Phone],
        arg: Some(Arg { value_name: "SECONDS", ..Arg::long("within") }),
        summary: "Seconds. judge word: after the boot, within which the phone must be in fastboot again (1 to 180). phone sh and root: from the start, within which the whole verb is over (1 or more), or it exits 242.",
        ..Input::EMPTY
    };

    LOCAL: String, Command = Input {
        key: "local",
        ty: Type::String,
        subcommands: &[Command::Phone],
        arg: Some(Arg { value_name: "LOCAL", ..Arg::positional(1) }),
        summary: "A file on the lab machine.",
        ..Input::EMPTY
    };

    REMOTE: String, Command = Input {
        key: "remote",
        ty: Type::String,
        subcommands: &[Command::Phone],
        arg: Some(Arg { value_name: "REMOTE", ..Arg::positional(2) }),
        summary: "Where it goes on the phone.",
        ..Input::EMPTY
    };

    TEST: String, Command = Input {
        key: "test",
        ty: Type::String,
        subcommands: &[Command::Suite],
        arg: Some(Arg { value_name: "TEST", ..Arg::positional(1) }),
        summary: "The phone's test to switch (suite list says them).",
        ..Input::EMPTY
    };

    FB_IMAGE: String, Command = Input {
        key: "fb_image",
        ty: Type::String,
        subcommands: &[Command::Fastboot],
        arg: Some(Arg { value_name: "IMAGE", ..Arg::positional(2) }),
        summary: "The Android boot image to boot from memory.",
        ..Input::EMPTY
    };

    SLOT: String, Command = Input {
        key: "slot",
        ty: Type::String,
        subcommands: &[Command::Fastboot],
        arg: Some(Arg { value_name: "SLOT", ..Arg::positional(2) }),
        summary: "The slot to make active: a or b.",
        ..Input::EMPTY
    };

    // --- flags ---

    DEVICE: String = Input {
        key: "device",
        ty: Type::String,
        arg: Some(Arg { value_name: "DEVICE", ..Arg::long("device") }),
        summary: "The device manifest (default: device.toml here or in a folder above).",
        ..Input::EMPTY
    };

    CONNECTION: String, Command = Input {
        key: "connection",
        ty: Type::String,
        subcommands: &[Command::Phone, Command::Suite, Command::Health, Command::Judge, Command::Watch],
        arg: Some(Arg { value_name: "NAME", ..Arg::long("connection") }),
        summary: "The named connection to reach the phone by ([connections.NAME] in device.toml); none: the default [connection].",
        ..Input::EMPTY
    };

    DTB: String, Command = Input {
        key: "dtb",
        ty: Type::String,
        subcommands: &[Command::Flash, Command::Kernel],
        arg: Some(Arg { value_name: "DTB", ..Arg::long("dtb") }),
        summary: "A device tree to put in the image's place for it (flash), or to boot NAME's kernel and modules with, once, as the entry NAME-dt (kernel try).",
        ..Input::EMPTY
    };

    AS_IS: bool, Command = Input {
        key: "as_is",
        ty: Type::Bool,
        subcommands: &[Command::Flash],
        default: Some(false),
        arg: Some(Arg::long("as-is")),
        summary: "Bake in nothing but access - to tell an image's fault from ours.",
        ..Input::EMPTY
    };

    PLACED: bool, Command = Input {
        key: "placed",
        ty: Type::Bool,
        subcommands: &[Command::Hear, Command::Health],
        default: Some(false),
        arg: Some(Arg::long("placed")),
        summary: "The word that the microphone has been placed by the phone (its keeper told, and agreed).",
        ..Input::EMPTY
    };

    HEAR: bool, Command = Input {
        key: "hear",
        ty: Type::Bool,
        subcommands: &[Command::Health],
        default: Some(false),
        arg: Some(Arg::long("hear")),
        summary: "Listen too: play a tone on each speaker and hear it through the lab's microphone.",
        ..Input::EMPTY
    };

    DOCS: String, Command = Input {
        key: "docs",
        ty: Type::String,
        subcommands: &[Command::Gather],
        arg: Some(Arg { value_name: "DOCS", ..Arg::long("docs") }),
        summary: "File into docs at this place instead (default: the lab itself when it has a devicebase.toml, else ../docs).",
        ..Input::EMPTY
    };

    WATCH_ASK: String, Command = Input {
        key: "watch_ask",
        ty: Type::String,
        subcommands: &[Command::Watch],
        arg: Some(Arg { value_name: "[status]", ..Arg::positional(0) }),
        summary: "The word `status`: what this device's watcher last saw and filed, and whether that failed, instead of watching.",
        ..Input::EMPTY
    };

    SSH_HOST: String, Command = Input {
        key: "ssh_host",
        ty: Type::String,
        subcommands: &[Command::Guard],
        arg: Some(Arg { value_name: "HOST", ..Arg::positional(1) }),
        summary: "The host ssh is about to log in to (the stanza's %h).",
        ..Input::EMPTY
    };

    ALSO_TERMINALLESS: bool, Command = Input {
        key: "also_without_a_terminal",
        ty: Type::Bool,
        subcommands: &[Command::Guard],
        default: Some(false),
        arg: Some(Arg::long("also-without-a-terminal")),
        summary: "Hold to the door what has no controlling terminal too, not only an agent's session: a user unit an agent started, and a person's own timer or shortcut as well.",
        ..Input::EMPTY
    };

    SSH_CHECK: bool, Command = Input {
        key: "check",
        ty: Type::Bool,
        subcommands: &[Command::Guard],
        default: Some(false),
        arg: Some(Arg::long("check")),
        summary: "Print nothing to install: say whether ssh reads the stanza for a lab phone (exit 1 when not).",
        ..Input::EMPTY
    };

    SSH_CONFIG_FILE: String, Command = Input {
        key: "ssh_config",
        ty: Type::String,
        subcommands: &[Command::Guard],
        arg: Some(Arg { value_name: "FILE", ..Arg::long("ssh-config") }),
        summary: "With --check: read this file as ssh's config, not the user's own.",
        ..Input::EMPTY
    };

    JSON: bool, Command = Input {
        key: "json",
        ty: Type::Bool,
        subcommands: &[Command::Watch],
        default: Some(false),
        arg: Some(Arg::long("json")),
        summary: "With status: as data (its $schema names host/schema/watch-status.schema.json), not as lines.",
        ..Input::EMPTY
    };

    LAND: bool, Command = Input {
        key: "land",
        ty: Type::Bool,
        subcommands: &[Command::Gather],
        default: Some(false),
        arg: Some(Arg::long("land")),
        summary: "Land it too: in lpoco-lab's own clone of the lab (and of docs, with --docs or a lab without a base), through `land`.",
        ..Input::EMPTY
    };

    RUNNER: String, Command = Input {
        key: "runner",
        ty: Type::String,
        subcommands: &[Command::Suite],
        arg: Some(Arg { value_name: "FILE", ..Arg::long("runner") }),
        summary: "A runner built elsewhere, copied with the generic checks - to try what is not released yet. (Alone, the built runner is now --built-runner.) Without --runner and --built-runner, the Alpine package (lpoco-health).",
        ..Input::EMPTY
    };

    BUILT_RUNNER: bool, Command = Input {
        key: "built_runner",
        ty: Type::Bool,
        subcommands: &[Command::Suite],
        default: Some(false),
        arg: Some(Arg::long("built-runner")),
        summary: "The runner built (health/build.sh) from the lab-tools this lpoco-lab was built from, whose generic checks it carries.",
        ..Input::EMPTY
    };

    HERE: bool, Command = Input {
        key: "here",
        ty: Type::Bool,
        subcommands: &[Command::Suite],
        default: Some(false),
        arg: Some(Arg::long("here")),
        summary: "The lab's checks and manifest as this clone holds them, not as its main has them - to try a check before it lands.",
        ..Input::EMPTY
    };

    REASON: String, Command = Input {
        key: "reason",
        ty: Type::String,
        subcommands: &[Command::Suite],
        arg: Some(Arg { value_name: "REASON", ..Arg::long("reason") }),
        summary: "Why: a test is never switched off without one.",
        ..Input::EMPTY
    };

    BY: String, Command = Input {
        key: "by",
        ty: Type::String,
        subcommands: &[Command::Suite],
        arg: Some(Arg { value_name: "BY", ..Arg::long("by") }),
        summary: "Who asks (devlab by default).",
        ..Input::EMPTY
    };

    CMDLINE: String, Command = Input {
        key: "cmdline",
        ty: Type::String,
        subcommands: &[Command::Kernel],
        arg: Some(Arg { value_name: "CMDLINE", ..Arg::long("cmdline") }),
        summary: "Extra kernel options for this entry only (e.g. dyndbg=\"file drivers/soundwire/* +p\").",
        ..Input::EMPTY
    };

    BOOTLOADER: bool, Command = Input {
        key: "bootloader",
        ty: Type::Bool,
        subcommands: &[Command::Fastboot],
        default: Some(false),
        arg: Some(Arg::long("bootloader")),
        summary: "Come back into fastboot instead of leaving it.",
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
        arg: Some(Arg { short: Some('V'), ..Arg::long("version") }),
        summary: "Print the version (the lpoco family's one version) and stop.",
        ..Input::EMPTY
    };

    // --- the environment it reads (the readers are in flash.rs, provision.rs, watch.rs, phone.rs, hear.rs, device.rs) ---

    PHONE_PASS: String = Input {
        key: "phone_pass",
        ty: Type::String,
        env: Some(Env::new("PHONE_PASS")),
        summary: "The phone user's password, when ssh keys are not set up yet (a private file's value, never in a repository).",
        ..Input::EMPTY
    };

    DEVLAB_MICROPHONE: String = Input {
        key: "devlab_microphone",
        ty: Type::String,
        env: Some(Env::new("DEVLAB_MICROPHONE")),
        summary: "The lab's microphone: the capture device hear listens through.",
        ..Input::EMPTY
    };

    LPOCO_ATTENDED_NOTIFY: String = Input {
        key: "lpoco_attended_notify",
        ty: Type::String,
        env: Some(Env::new("LPOCO_ATTENDED_NOTIFY")),
        summary: "The mode-600 file that says where the author is reached on his phone (~/.config/lpoco-attended/notify when none is given), the one lpoco-attended reads: lines server, topic and token (optional) of an ntfy server; watch publishes one message to the topic when the phone's health changes.",
        ..Input::EMPTY
    };

    HOME: String = Input {
        key: "home",
        ty: Type::String,
        env: Some(Env::new("HOME")),
        summary: "The lab user's home: devlab's state is kept under ~/.local/state/devlab.",
        ..Input::EMPTY
    };

    CLAUDECODE: String = Input {
        key: "claudecode",
        ty: Type::String,
        env: Some(Env::new("CLAUDECODE")),
        summary: "Claude Code sets it in every command of an agent's session: how `guard ssh-meets` tells an agent's ssh from a person's.",
        ..Input::EMPTY
    };
}

/// The declared environment, read once through the contract (the readers call `env()`, never std::env).
pub struct EnvIn {
    pub phone_pass: Option<String>,
    pub microphone: Option<String>,
    pub home: Option<String>,
    pub notify: Option<String>,
    /// this run is in an agent's session
    pub agent_session: bool,
}

impl EnvIn {
    /// The notify file: the one named, else lpoco-attended's own under the home.
    pub fn notify_path(&self) -> std::path::PathBuf {
        match &self.notify {
            Some(p) => p.into(),
            None => std::path::PathBuf::from(self.home.clone().unwrap_or_default())
                .join(".config/lpoco-attended/notify"),
        }
    }
}

/// Read the declared variables from a resolved command line; a value the contract refuses is said.
pub fn env_in(r: &argenv_resolve::Resolution) -> Result<EnvIn, String> {
    Ok(EnvIn {
        phone_pass: Contract::PHONE_PASS.get_from(r),
        microphone: Contract::DEVLAB_MICROPHONE
            .get_from(r)
            .map(|m| m.trim().to_string())
            .filter(|m| !m.is_empty()),
        home: Contract::HOME.get_from(r),
        notify: Contract::LPOCO_ATTENDED_NOTIFY
            .get_from(r)
            .filter(|p| !p.trim().is_empty()),
        agent_session: Contract::CLAUDECODE
            .get_from(r)
            .is_some_and(|v| !v.is_empty()),
    })
}

static ENV: std::sync::OnceLock<EnvIn> = std::sync::OnceLock::new();

/// Keep the environment the command line was resolved with.
pub fn set_env(e: EnvIn) {
    let _ = ENV.set(e);
}

/// The declared environment: from main's parse, else (a unit test) resolved from the process as it stands.
pub fn env() -> &'static EnvIn {
    #[cfg(test)]
    let e = ENV.get_or_init(|| {
        let r = argenv_resolve::parse(&Contract::records());
        env_in(&r).unwrap_or_else(|e| panic!("{e}"))
    });
    #[cfg(not(test))]
    let e = ENV
        .get()
        .expect("cli::set_env runs in parse() before any reader");
    e
}

/// What a command's row reads of the resolved command line - the one place a value is taken from it, so a
/// missing positional is said the same way everywhere. Under test it notes which inputs were read, to hold
/// a row's `args` and `flags` to what its constructor takes.
pub struct Given<'a> {
    resolution: &'a Resolution,
    #[cfg(test)]
    read: std::cell::RefCell<Vec<&'static str>>,
}

impl<'a> Given<'a> {
    pub fn new(resolution: &'a Resolution) -> Given<'a> {
        Given {
            resolution,
            #[cfg(test)]
            read: Default::default(),
        }
    }

    #[cfg(test)]
    fn note(&self, key: &'static str) {
        self.read.borrow_mut().push(key);
    }

    #[cfg(not(test))]
    fn note(&self, _key: &'static str) {}

    /// A positional the command requires: its word, or the usage mistake that says which is missing.
    pub fn arg(&self, input: &Input<String, Command>) -> Result<String, String> {
        self.note(input.key);
        input.get_from(self.resolution).ok_or_else(|| {
            format!(
                "the argument {} is needed",
                input.arg.map_or("", |a| a.value_name)
            )
        })
    }

    /// A flag that takes a value, when it was given.
    pub fn opt(&self, input: &Input<String, Command>) -> Option<String> {
        self.note(input.key);
        input.get_from(self.resolution)
    }

    /// A flag that stands alone: said or not.
    pub fn flag(&self, input: &Input<bool, Command>) -> bool {
        self.note(input.key);
        input.get_from(self.resolution).unwrap_or(false)
    }
}

/// What a leaf builds its command from.
pub type Build = fn(&Given) -> Result<Cmd, String>;

/// A command that only lists its actions (`phone`, `kernel`, ...): it is never run itself.
pub struct Group {
    pub name: &'static str,
    pub summary: &'static str,
}

/// A command or action that runs: what it says, the positionals it takes (keys, in order), the flags it
/// knows, and how to build the `Cmd` it is from them.
pub struct Leaf {
    pub path: &'static [&'static str],
    pub summary: &'static str,
    pub args: &'static [&'static str],
    pub flags: &'static [&'static str],
    pub build: Build,
}

/// One row of the tree.
pub enum Node {
    Group(Group),
    Leaf(Leaf),
}

impl Node {
    /// The words that say it: the command, then its action.
    fn path(&self) -> &[&'static str] {
        match self {
            Node::Group(g) => std::slice::from_ref(&g.name),
            Node::Leaf(l) => l.path,
        }
    }

    fn summary(&self) -> &'static str {
        match self {
            Node::Group(g) => g.summary,
            Node::Leaf(l) => l.summary,
        }
    }
}

const fn group(name: &'static str, summary: &'static str) -> Node {
    Node::Group(Group { name, summary })
}

const fn leaf(
    path: &'static [&'static str],
    summary: &'static str,
    args: &'static [&'static str],
    flags: &'static [&'static str],
    build: Build,
) -> Node {
    Node::Leaf(Leaf {
        path,
        summary,
        args,
        flags,
        build,
    })
}

type C = Contract;

/// Every command and action, as clap listed them: the one place each is declared.
pub const TREE: &[Node] = &[
    group("phone", "Reach the phone"),
    leaf(
        &["phone", "find"],
        "Print the address that answers",
        &[],
        &[C::CONNECTION.key],
        |_| {
            Ok(Cmd::Phone {
                action: PhoneCmd::Find,
            })
        },
    ),
    leaf(
        &["phone", "sh"],
        "Run the commands on standard input as the user; their output is passed on as it comes, byte for byte (ssh, adb), telnet carries text only and refuses other bytes. A file is better fetched with sums at both ends (item phone-gives-a-file, not built yet)",
        &[],
        &[C::CONNECTION.key, C::WITHIN.key],
        |g| {
            Ok(Cmd::Phone {
                action: PhoneCmd::Sh {
                    within: g.opt(&C::WITHIN),
                },
            })
        },
    ),
    leaf(
        &["phone", "root"],
        "Run the commands on standard input as root; their output is passed on as it comes, byte for byte (ssh, adb), telnet carries text only and refuses other bytes. A file is better fetched with sums at both ends (item phone-gives-a-file, not built yet)",
        &[],
        &[C::CONNECTION.key, C::WITHIN.key],
        |g| {
            Ok(Cmd::Phone {
                action: PhoneCmd::Root {
                    within: g.opt(&C::WITHIN),
                },
            })
        },
    ),
    leaf(
        &["phone", "put"],
        "Copy a local file to the phone",
        &[C::LOCAL.key, C::REMOTE.key],
        &[C::CONNECTION.key],
        |g| {
            Ok(Cmd::Phone {
                action: PhoneCmd::Put {
                    local: g.arg(&C::LOCAL)?,
                    remote: g.arg(&C::REMOTE)?,
                },
            })
        },
    ),
    leaf(
        &["phone", "reboot"],
        "Reboot, and wait until the phone answers again",
        &[],
        &[],
        |_| {
            Ok(Cmd::Phone {
                action: PhoneCmd::Reboot,
            })
        },
    ),
    leaf(
        &["phone", "outside-login"],
        "What the phone's sshd offers the connection's user from outside, asked from this machine: a pass for the key alone and no password, and for the connection's key logging in; one JSON line each, exit 1 on a fail. No password is sent",
        &[],
        &[C::CONNECTION.key],
        |_| Ok(Cmd::OutsideLogin),
    ),
    leaf(
        &["flash"],
        "Flash an image (say `now`): the manifest's fixes baked in, the device tree fingerprinted",
        &[C::NOW.key, C::IMAGE.key, C::BOOTLOADER_FILE.key],
        &[C::DTB.key, C::AS_IS.key],
        |g| {
            Ok(Cmd::Flash {
                now: g.arg(&C::NOW)?,
                image: g.arg(&C::IMAGE)?.into(),
                bootloader: g.arg(&C::BOOTLOADER_FILE)?.into(),
                dtb: g.opt(&C::DTB).map(PathBuf::from),
                as_is: g.flag(&C::AS_IS),
            })
        },
    ),
    leaf(
        &["provision"],
        "Provision a freshly flashed phone: packages, files, Wi-Fi (say `now`: it changes this machine's networking for a while)",
        &[C::NOW.key],
        &[],
        |g| {
            Ok(Cmd::Provision {
                now: g.arg(&C::NOW)?,
            })
        },
    ),
    leaf(
        &["test"],
        "Run the device's checks now",
        &[],
        &[],
        |_| Ok(Cmd::Test),
    ),
    leaf(
        &["hear"],
        "Listen: play a tone on each speaker and hear it through the lab's microphone",
        &[],
        &[C::PLACED.key],
        |g| {
            Ok(Cmd::Hear {
                placed: g.flag(&C::PLACED),
            })
        },
    ),
    leaf(
        &["health"],
        "The checks against everything that worked before; exit 1 on a regression",
        &[],
        &[C::HEAR.key, C::PLACED.key, C::CONNECTION.key],
        |g| {
            Ok(Cmd::Health {
                hear: g.flag(&C::HEAR),
                placed: g.flag(&C::PLACED),
            })
        },
    ),
    group(
        "judge",
        "Whether a composition is proven, no worse than N: what each start showed is read and kept, then judged",
    ),
    leaf(
        &["judge", "read"],
        "Run the suite on the phone now and keep what this start shows (report, verdict, uptime, mounts) for COMPOSITION",
        &[C::COMPOSITION.key],
        &[C::FROM_IMAGE.key, C::CONNECTION.key],
        |g| {
            Ok(Cmd::Judge {
                action: JudgeCmd::Read {
                    composition: g.arg(&C::COMPOSITION)?,
                    from_image: g.opt(&C::FROM_IMAGE),
                },
            })
        },
    ),
    leaf(
        &["judge", "first"],
        "Judge COMPOSITION's kept starts as the first N: 3 starts from memory, one read after an hour, healthy with 0 fail, known gaps each naming its item; accepted, its baseline is written; exit 1 naming each refusal",
        &[C::COMPOSITION.key],
        &[],
        |g| {
            Ok(Cmd::Judge {
                action: JudgeCmd::First {
                    composition: g.arg(&C::COMPOSITION)?,
                },
            })
        },
    ),
    leaf(
        &["judge", "candidate"],
        "Judge COMPOSITION's kept starts as N+1: as `judge first`, and no check of N's baseline worse, at most one unproven change, its parts' own checks passing; accepted, its baseline is written; exit 1 naming each refusal",
        &[C::COMPOSITION.key],
        &[C::AGAINST.key],
        |g| {
            Ok(Cmd::Judge {
                action: JudgeCmd::Candidate {
                    composition: g.arg(&C::COMPOSITION)?,
                    against: g
                        .opt(&C::AGAINST)
                        .ok_or("--against N is needed: the proven composition it is held to")?,
                },
            })
        },
    ),
    leaf(
        &["judge", "accepted"],
        "What was accepted as COMPOSITION, one JSON object (composition, kind, sha256, root_sha256, against, within, report); exit 1 where nothing was, or its image was built anew since",
        &[C::COMPOSITION.key],
        &[],
        |g| {
            Ok(Cmd::Judge {
                action: JudgeCmd::Accepted {
                    composition: g.arg(&C::COMPOSITION)?,
                },
            })
        },
    ),
    leaf(
        &["judge", "compare"],
        "Hold the report AFTER to BEFORE: one JSON object of the checks that passed before and are gone, not measured or failing after, or say otherwise where --same names them, and of those expected; exit 1 where one is not expected",
        &[C::BEFORE.key, C::AFTER.key],
        &[C::EXPECTED.key, C::SAME.key],
        |g| {
            Ok(Cmd::Judge {
                action: JudgeCmd::Compare {
                    before: PathBuf::from(g.arg(&C::BEFORE)?),
                    after: PathBuf::from(g.arg(&C::AFTER)?),
                    expected: g.opt(&C::EXPECTED),
                    same: g.opt(&C::SAME),
                },
            })
        },
    ),
    leaf(
        &["judge", "word"],
        "Judge a boot image that enters no root: started from memory 3 times, each must leave fastboot and be back in it within SECONDS (nothing is written; refused while the current slot is not marked successful); accepted, its sum is kept",
        &[C::COMPOSITION.key],
        &[C::WITHIN.key],
        |g| {
            Ok(Cmd::Judge {
                action: JudgeCmd::Word {
                    composition: g.arg(&C::COMPOSITION)?,
                    within: g
                        .opt(&C::WITHIN)
                        .ok_or("--within SECONDS is needed: how soon the phone must be in fastboot again")?,
                },
            })
        },
    ),
    leaf(
        &["judge", "discard"],
        "Set COMPOSITION's kept starts aside (none is deleted), so that they are read anew: after a read that should not count",
        &[C::COMPOSITION.key],
        &[],
        |g| {
            Ok(Cmd::Judge {
                action: JudgeCmd::Discard {
                    composition: g.arg(&C::COMPOSITION)?,
                },
            })
        },
    ),
    leaf(
        &["gather"],
        "Gather (say `now`): every report the phone keeps that this machine lacks, into its state (~/.local/state/devlab/DEVICE/reports, never a repository), and every run of them not yet filed, into test_runs and test_results of the lab's own base (it has a devicebase.toml), else of docs",
        &[C::NOW.key],
        &[C::DOCS.key, C::LAND.key],
        |g| {
            Ok(Cmd::Gather {
                now: g.arg(&C::NOW)?,
                docs: g.opt(&C::DOCS).map(PathBuf::from),
                land: g.flag(&C::LAND),
            })
        },
    ),
    group(
        "suite",
        "The phone's own health suite: put it on the phone, run it, read its latest report",
    ),
    leaf(
        &["suite", "put"],
        "Put the suite on the phone (say `now`): the runner, the checks, the manifest's [health], the timer",
        &[C::ACTION_NOW.key],
        &[
            C::RUNNER.key,
            C::BUILT_RUNNER.key,
            C::HERE.key,
            C::CONNECTION.key,
        ],
        |g| {
            let (file, built) = (g.opt(&C::RUNNER), g.flag(&C::BUILT_RUNNER));
            if file.is_some() && built {
                return Err(
                    "--runner FILE and --built-runner are two ways to say which runner: say one"
                        .into(),
                );
            }
            Ok(Cmd::Suite {
                action: SuiteCmd::Put {
                    now: g.arg(&C::ACTION_NOW)?,
                    runner: match (file, built) {
                        (Some(f), _) => Some(Some(PathBuf::from(f))),
                        (None, true) => Some(None),
                        (None, false) => None,
                    },
                    here: g.flag(&C::HERE),
                },
            })
        },
    ),
    leaf(
        &["suite", "run"],
        "Run it on the phone now, and say what it found; exit 1 when unhealthy",
        &[],
        &[C::CONNECTION.key],
        |_| {
            Ok(Cmd::Suite {
                action: SuiteCmd::Run,
            })
        },
    ),
    leaf(
        &["suite", "latest"],
        "The latest report the phone keeps, as it is (JSON lines)",
        &[],
        &[C::CONNECTION.key],
        |_| {
            Ok(Cmd::Suite {
                action: SuiteCmd::Latest,
            })
        },
    ),
    leaf(
        &["suite", "off"],
        "Switch a test off on the phone, with a reason: the phone's suite keeps it, with who and when",
        &[C::TEST.key],
        &[C::REASON.key, C::BY.key, C::CONNECTION.key],
        |g| {
            Ok(Cmd::Suite {
                action: SuiteCmd::Off {
                    test: g.arg(&C::TEST)?,
                    reason: g.opt(&C::REASON).ok_or(
                        "--reason is needed: a test is never switched off without one",
                    )?,
                    by: g.opt(&C::BY).unwrap_or_else(|| "devlab".into()),
                },
            })
        },
    ),
    leaf(
        &["suite", "on"],
        "Switch a test on again on the phone",
        &[C::TEST.key],
        &[C::CONNECTION.key],
        |g| {
            Ok(Cmd::Suite {
                action: SuiteCmd::On {
                    test: g.arg(&C::TEST)?,
                },
            })
        },
    ),
    leaf(
        &["suite", "list"],
        "The phone's tests with their switches, and the conditions it finds out about itself now",
        &[],
        &[C::CONNECTION.key],
        |_| {
            Ok(Cmd::Suite {
                action: SuiteCmd::List,
            })
        },
    ),
    leaf(
        &["mcp"],
        "lpoco-lab's door for agents: an MCP server on standard input and output",
        &[],
        &[],
        |_| Ok(Cmd::Mcp),
    ),
    leaf(
        &["watch"],
        "Watch the phone: health after every boot, silent when well, a journal line when not; `status` says what it last saw and filed",
        &[C::WATCH_ASK.key],
        &[C::JSON.key, C::CONNECTION.key],
        |g| {
            Ok(Cmd::Watch {
                ask: g.opt(&C::WATCH_ASK),
                json: g.flag(&C::JSON),
            })
        },
    ),
    group(
        "fastboot",
        "The phone over fastboot, by its manifest's serial: read it, boot an image from memory, reboot - nothing written by lpoco-lab, the slots' flags said before and after",
    ),
    leaf(
        &["fastboot", "state"],
        "Whether it is in fastboot now, and what its bootloader says of itself (read only)",
        &[],
        &[],
        |_| {
            Ok(Cmd::Fastboot {
                action: FastbootCmd::State,
            })
        },
    ),
    leaf(
        &["fastboot", "getvar"],
        "One bootloader variable (read only)",
        &[C::NAME.key],
        &[],
        |g| {
            Ok(Cmd::Fastboot {
                action: FastbootCmd::Getvar {
                    name: g.arg(&C::NAME)?,
                },
            })
        },
    ),
    leaf(
        &["fastboot", "boot"],
        "Boot an Android boot image from memory (say `now`): nothing is written; it says where the phone went and what the bootloader did to the slots' flags",
        &[C::ACTION_NOW.key, C::FB_IMAGE.key],
        &[],
        |g| {
            Ok(Cmd::Fastboot {
                action: FastbootCmd::Boot {
                    now: g.arg(&C::ACTION_NOW)?,
                    image: g.arg(&C::FB_IMAGE)?.into(),
                },
            })
        },
    ),
    leaf(
        &["fastboot", "reboot"],
        "Leave fastboot to the active slot (say `now`), or with --bootloader come back into fastboot",
        &[C::ACTION_NOW.key],
        &[C::BOOTLOADER.key],
        |g| {
            Ok(Cmd::Fastboot {
                action: FastbootCmd::Reboot {
                    now: g.arg(&C::ACTION_NOW)?,
                    bootloader: g.flag(&C::BOOTLOADER),
                },
            })
        },
    ),
    leaf(
        &["fastboot", "set-active"],
        "Make SLOT (a or b) the active one (say `now`): metadata only, and only where the manifest says [fastboot] slot_switch = true",
        &[C::ACTION_NOW.key, C::SLOT.key],
        &[],
        |g| {
            Ok(Cmd::Fastboot {
                action: FastbootCmd::SetActive {
                    now: g.arg(&C::ACTION_NOW)?,
                    slot: g.arg(&C::SLOT)?,
                },
            })
        },
    ),
    group(
        "keeper",
        "The phone's keeper: the one session that owns its flow - a lease, so two keepers never run",
    ),
    leaf(
        &["keeper", "take"],
        "Take the lease (exit 1, saying who holds it, while another keeper is live)",
        &[C::NAME.key],
        &[],
        |g| {
            Ok(Cmd::Keeper {
                action: KeeperCmd::Take {
                    name: g.arg(&C::NAME)?,
                },
            })
        },
    ),
    leaf(
        &["keeper", "renew"],
        "Renew it as the keeper works: a lease unrenewed for 90 minutes has lapsed",
        &[C::NAME.key],
        &[],
        |g| {
            Ok(Cmd::Keeper {
                action: KeeperCmd::Renew {
                    name: g.arg(&C::NAME)?,
                },
            })
        },
    ),
    leaf(
        &["keeper", "release"],
        "Give it back, as the keeper ends (found by name in every folder of leases: ignores --device; nobody holding one is done, not an error)",
        &[C::NAME.key],
        &[],
        |g| {
            Ok(Cmd::Keeper {
                action: KeeperCmd::Release {
                    name: g.arg(&C::NAME)?,
                },
            })
        },
    ),
    leaf(
        &["keeper", "status"],
        "Who keeps the phone now; or free",
        &[],
        &[],
        |_| {
            Ok(Cmd::Keeper {
                action: KeeperCmd::Status,
            })
        },
    ),
    group(
        "job",
        "A long job on the lab, as a user unit of its own that outlives the session and holds the lab awake only while it runs (needs no manifest)",
    ),
    leaf(
        &["job", "start"],
        "Run the executable SCRIPT as the unit lpoco-job-NAME (a name already claimed is refused until `job stop`)",
        &[C::JOB_NAME.key, C::JOB_SCRIPT.key],
        &[],
        |g| {
            Ok(Cmd::Job {
                action: JobCmd::Start {
                    name: g.arg(&C::JOB_NAME)?,
                    script: g.arg(&C::JOB_SCRIPT)?.into(),
                },
            })
        },
    ),
    leaf(
        &["job", "status"],
        "How the job stands: running since T, finished ok, failed (exit N), or not found",
        &[C::JOB_NAME.key],
        &[],
        |g| {
            Ok(Cmd::Job {
                action: JobCmd::Status {
                    name: g.arg(&C::JOB_NAME)?,
                },
            })
        },
    ),
    leaf(
        &["job", "log"],
        "The output of the job's current run, from the journal",
        &[C::JOB_NAME.key],
        &[],
        |g| {
            Ok(Cmd::Job {
                action: JobCmd::Log {
                    name: g.arg(&C::JOB_NAME)?,
                },
            })
        },
    ),
    leaf(
        &["job", "stop"],
        "End the job if it runs, and free its name",
        &[C::JOB_NAME.key],
        &[],
        |g| {
            Ok(Cmd::Job {
                action: JobCmd::Stop {
                    name: g.arg(&C::JOB_NAME)?,
                },
            })
        },
    ),
    leaf(
        &["job", "list"],
        "Every job and how it stands",
        &[],
        &[],
        |_| {
            Ok(Cmd::Job {
                action: JobCmd::List,
            })
        },
    ),
    group(
        "guard",
        "The ways, held for agents: what Claude Code's hooks on the lab call (needs no manifest)",
    ),
    leaf(
        &["guard", "tool"],
        "PreToolUse: the hook's JSON on standard input; ssh/scp to a phone outside lpoco-lab exits 2, saying why",
        &[],
        &[],
        |_| {
            Ok(Cmd::Guard {
                event: GuardCmd::Tool,
            })
        },
    ),
    leaf(
        &["guard", "ssh-config"],
        "Print the stanza for the lab user's ~/.ssh/config by which ssh refuses a login to a phone from an agent's session, a script's ssh too (--check: whether ssh reads it); installs nothing",
        &[],
        &[C::ALSO_TERMINALLESS.key, C::SSH_CHECK.key, C::SSH_CONFIG_FILE.key],
        |g| {
            Ok(Cmd::Guard {
                event: GuardCmd::SshConfig {
                    also_without_a_terminal: g.flag(&C::ALSO_TERMINALLESS),
                    check: g.flag(&C::SSH_CHECK),
                    ssh_config: g.opt(&C::SSH_CONFIG_FILE).map(PathBuf::from),
                },
            })
        },
    ),
    leaf(
        &["guard", "ssh-meets"],
        "The stanza's Match exec: exit 0 if this login is one to refuse",
        &[C::SSH_HOST.key],
        &[C::ALSO_TERMINALLESS.key],
        |g| {
            Ok(Cmd::Guard {
                event: GuardCmd::SshMeets {
                    also_without_a_terminal: g.flag(&C::ALSO_TERMINALLESS),
                    host: g.arg(&C::SSH_HOST)?,
                },
            })
        },
    ),
    leaf(
        &["guard", "ssh-refuses"],
        "The stanza's ProxyCommand: says why the login is refused and what to do instead, writes the try down, exits 1",
        &[C::SSH_HOST.key],
        &[C::ALSO_TERMINALLESS.key],
        |g| {
            Ok(Cmd::Guard {
                event: GuardCmd::SshRefuses {
                    also_without_a_terminal: g.flag(&C::ALSO_TERMINALLESS),
                    host: g.arg(&C::SSH_HOST)?,
                },
            })
        },
    ),
    group(
        "manifest",
        "The device manifest as the host reads it (needs no phone, no state)",
    ),
    leaf(
        &["manifest", "check"],
        "Read the manifest (--device FILE, or device.toml here or above) as every command does and say whether this version of lpoco-lab accepts it: parse and validate only, nothing written, no phone, no lease (exit 1 with the reason when not)",
        &[],
        &[],
        |_| Ok(Cmd::ManifestCheck),
    ),
    group(
        "kernel",
        "A test kernel beside the stock one: tried once, falls back to stock by itself",
    ),
    leaf(
        &["kernel", "install"],
        "Install it as a second boot entry with one try (MODULES.tgz holds lib/modules/RELEASE)",
        &[C::NAME.key, C::VMLINUZ.key, C::DTB_FILE.key, C::MODULES.key],
        &[C::CMDLINE.key],
        |g| {
            Ok(Cmd::Kernel {
                action: KernelCmd::Install {
                    name: g.arg(&C::NAME)?,
                    vmlinuz: g.arg(&C::VMLINUZ)?.into(),
                    dtb: g.arg(&C::DTB_FILE)?.into(),
                    modules: g.arg(&C::MODULES)?.into(),
                    cmdline: g.opt(&C::CMDLINE).unwrap_or_default(),
                },
            })
        },
    ),
    leaf(
        &["kernel", "try"],
        "Reboot into it once, with another device tree (--dtb) or more kernel options (--cmdline); any later boot is stock (or the kept kernel)",
        &[C::NAME.key],
        &[C::DTB.key, C::CMDLINE.key],
        |g| {
            Ok(Cmd::Kernel {
                action: KernelCmd::Try {
                    name: g.arg(&C::NAME)?,
                    dtb: g.opt(&C::DTB).map(PathBuf::from),
                    cmdline: g.opt(&C::CMDLINE),
                },
            })
        },
    ),
    leaf(
        &["kernel", "log"],
        "What a timed-out try left on the boot partition",
        &[],
        &[],
        |_| {
            Ok(Cmd::Kernel {
                action: KernelCmd::Log,
            })
        },
    ),
    leaf(
        &["kernel", "remove"],
        "Remove it and its modules",
        &[C::NAME.key],
        &[],
        |g| {
            Ok(Cmd::Kernel {
                action: KernelCmd::Remove {
                    name: g.arg(&C::NAME)?,
                },
            })
        },
    ),
    leaf(
        &["kernel", "keep"],
        "Keep it (say `now`): the default from the next boot, blessed by its first good boot; after 3 bad boots in a row stock boots by itself",
        &[C::NAME.key, C::KERNEL_NOW.key],
        &[],
        |g| {
            Ok(Cmd::Kernel {
                action: KernelCmd::Keep {
                    name: g.arg(&C::NAME)?,
                    now: g.arg(&C::KERNEL_NOW)?,
                },
            })
        },
    ),
    leaf(
        &["kernel", "unkeep"],
        "Give the default back to stock (say `now`); the kernel stays installed",
        &[C::NAME.key, C::KERNEL_NOW.key],
        &[],
        |g| {
            Ok(Cmd::Kernel {
                action: KernelCmd::Unkeep {
                    name: g.arg(&C::NAME)?,
                    now: g.arg(&C::KERNEL_NOW)?,
                },
            })
        },
    ),
];

pub const ABOUT: &str = "The device lab for Linux phones, for any device from its manifest";

/// Where a command line's words lead: the command or action to run, the group whose actions to list, or nothing known.
pub enum Found {
    Top,
    Group(&'static Group),
    Leaf(&'static Leaf),
    Unknown(String),
}

fn find_group(name: &str) -> Option<&'static Group> {
    TREE.iter().find_map(|n| match n {
        Node::Group(g) if g.name == name => Some(g),
        _ => None,
    })
}

fn find_leaf(path: &[&str]) -> Option<&'static Leaf> {
    TREE.iter().find_map(|n| match n {
        Node::Leaf(l) if l.path == path => Some(l),
        _ => None,
    })
}

pub fn find(words: &[String]) -> Found {
    let Some(first) = words.first() else {
        return Found::Top;
    };
    if let Some(g) = find_group(first) {
        return match words.get(1) {
            None => Found::Group(g),
            Some(a) => match find_leaf(&[first, a]) {
                Some(l) => Found::Leaf(l),
                None => Found::Unknown(format!("{first} {a}")),
            },
        };
    }
    match find_leaf(&[first]) {
        Some(l) => Found::Leaf(l),
        None => Found::Unknown(first.clone()),
    }
}

fn record(key: &str) -> Record {
    Contract::records()
        .into_iter()
        .find(|r| r.key == key)
        .unwrap_or_else(|| panic!("cli.rs: {key} is not declared"))
}

fn flag_line(key: &str) -> String {
    let r = record(key);
    let sig = r.usage();
    format!("  {sig:<26} {}\n", r.summary.unwrap_or_default())
}

/// The usage `--help` prints, read from the declaration and the tree.
pub fn usage(found: &Found) -> String {
    match found {
        Found::Top | Found::Unknown(_) => {
            let mut out = format!("Usage: lpoco-lab [OPTIONS] COMMAND\n\n{ABOUT}\n\nCommands:\n");
            for t in TREE.iter().filter(|t| t.path().len() == 1) {
                out.push_str(&format!("  {:<10} {}\n", t.path()[0], t.summary()));
            }
            out.push_str("\nOptions:\n");
            for k in ["device", "help", "version"] {
                out.push_str(&flag_line(k));
            }
            let mut envs = String::new();
            for r in Contract::records() {
                for e in r.env_names() {
                    envs.push_str(&format!(
                        "  {e:<26} {}\n",
                        r.summary.clone().unwrap_or_default()
                    ));
                }
            }
            out.push_str(&format!("\nEnvironment:\n{envs}"));
            out
        }
        Found::Group(g) => {
            let mut out = format!(
                "Usage: lpoco-lab {} [OPTIONS] ACTION\n\n{}\n\nActions:\n",
                g.name, g.summary
            );
            for t in TREE
                .iter()
                .filter(|t| t.path().len() == 2 && t.path()[0] == g.name)
            {
                out.push_str(&format!("  {:<10} {}\n", t.path()[1], t.summary()));
            }
            out.push_str("\nOptions:\n");
            for k in ["device", "help"] {
                out.push_str(&flag_line(k));
            }
            out
        }
        Found::Leaf(t) => {
            let words: Vec<String> = t
                .args
                .iter()
                .map(|k| record(k).arg.and_then(|a| a.value_name).unwrap_or_default())
                .collect();
            let mut out = format!(
                "Usage: lpoco-lab {} [OPTIONS] {}\n\n{}\n",
                t.path.join(" "),
                words.join(" "),
                t.summary
            );
            if !t.args.is_empty() {
                out.push_str("\nArguments:\n");
                for (k, w) in t.args.iter().zip(&words) {
                    out.push_str(&format!(
                        "  {w:<26} {}\n",
                        record(k).summary.unwrap_or_default()
                    ));
                }
            }
            out.push_str("\nOptions:\n");
            for k in t.flags.iter().copied().chain(["device", "help"]) {
                out.push_str(&flag_line(k));
            }
            if crate::door_status::is_door(t.path) {
                out.push_str(&crate::door_status::help());
            }
            out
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

    fn leaves() -> impl Iterator<Item = &'static Leaf> {
        TREE.iter().filter_map(|n| match n {
            Node::Leaf(l) => Some(l),
            Node::Group(_) => None,
        })
    }

    #[test]
    fn the_tree_names_only_what_is_declared() {
        let keys: Vec<String> = Contract::records().into_iter().map(|r| r.key).collect();
        for t in leaves() {
            for k in t.args.iter().chain(t.flags) {
                assert!(keys.iter().any(|x| x == k), "{:?} names {k}", t.path);
            }
        }
    }

    #[test]
    fn every_command_token_is_one_row_and_every_row_is_a_command_token() {
        for tok in Command::TOKENS {
            let rows = TREE.iter().filter(|t| t.path() == [*tok]).count();
            assert_eq!(rows, 1, "{tok}");
        }
        for t in TREE {
            let path = t.path();
            assert!(Command::TOKENS.contains(&path[0]), "{path:?}");
            assert!(path.len() <= 2, "{path:?}");
            let same = TREE.iter().filter(|o| o.path() == path).count();
            assert_eq!(same, 1, "{path:?} is declared {same} times");
        }
    }

    #[test]
    fn a_group_has_actions_and_an_action_has_a_group() {
        for t in TREE {
            match t {
                Node::Group(g) => assert!(
                    leaves().any(|l| l.path.len() == 2 && l.path[0] == g.name),
                    "{} lists no action",
                    g.name
                ),
                Node::Leaf(l) if l.path.len() == 2 => {
                    assert!(find_group(l.path[0]).is_some(), "{:?} has no group", l.path)
                }
                Node::Leaf(_) => {}
            }
        }
    }

    fn resolve(args: &[String]) -> Resolution {
        Invocation {
            args,
            env: &std::collections::BTreeMap::new(),
        }
        .resolve(&Contract::records())
    }

    /// The command line that gives a row every word it lists and every flag that takes a value (the
    /// flags that stand alone may be left out: a constructor reads them all the same).
    fn full_line(t: &Leaf) -> Vec<String> {
        let mut args: Vec<String> = t.path.iter().map(|w| w.to_string()).collect();
        args.extend(t.args.iter().map(|_| "x".to_string()));
        for k in t.flags {
            if record(k).arg.is_some_and(|a| a.arity == 1) {
                args.push(format!("--{}", k.replace('_', "-")));
                args.push("x".into());
            }
        }
        args
    }

    /// The first word of what `Debug` prints: the variant's name.
    fn variant_of(debug: &str) -> &str {
        debug.split([' ', '(']).next().unwrap_or_default()
    }

    /// The action enum's variant a command carries, in what `Debug` prints.
    fn action_of(debug: &str) -> Option<&str> {
        let (_, rest) = debug
            .split_once("{ action: ")
            .or_else(|| debug.split_once("{ event: "))?;
        Some(variant_of(rest))
    }

    /// Every variant of `Cmd` and of each action enum is built by some row - so a missing row fails here,
    /// not only in clippy. The action enums are those the commands carry in `action` (or `event`).
    #[test]
    fn every_cmd_variant_is_built_by_some_row() {
        let built: Vec<String> = leaves()
            .map(|t| {
                let resolution = resolve(&full_line(t));
                let cmd = (t.build)(&Given::new(&resolution)).unwrap_or_else(|e| panic!("{e}"));
                format!("{cmd:?}")
            })
            .collect();
        let tops: Vec<&str> = built.iter().map(|d| variant_of(d)).collect();
        for v in Cmd::VARIANTS {
            assert!(tops.contains(v), "no row builds Cmd::{v}");
        }
        let actions: [(&str, &[&str]); 8] = [
            ("Judge", JudgeCmd::VARIANTS),
            ("Phone", PhoneCmd::VARIANTS),
            ("Suite", SuiteCmd::VARIANTS),
            ("Fastboot", FastbootCmd::VARIANTS),
            ("Job", JobCmd::VARIANTS),
            ("Keeper", KeeperCmd::VARIANTS),
            ("Guard", GuardCmd::VARIANTS),
            ("Kernel", KernelCmd::VARIANTS),
        ];
        for d in &built {
            let carries = action_of(d).is_some();
            let top = variant_of(d);
            assert_eq!(
                carries,
                actions.iter().any(|(c, _)| *c == top),
                "{top} carries an action enum, or not, and the test does not know it"
            );
        }
        for (command, variants) in actions {
            for v in variants {
                let said = built
                    .iter()
                    .any(|d| variant_of(d) == command && action_of(d) == Some(v));
                assert!(said, "no row builds {command}'s action {v}");
            }
        }
    }

    /// A row's words sit where the declaration says: its `i`th word is the input at position
    /// `path.len() - 1 + i` (the command is position 0 of its own), and every input it lists is scoped to
    /// the row's command (it may be scoped to more, or only that: it may not be left out).
    #[test]
    fn each_row_lists_its_inputs_at_their_position_and_scope() {
        for t in leaves() {
            for (i, k) in t.args.iter().enumerate() {
                let r = record(k);
                assert_eq!(
                    r.arg.and_then(|a| a.position),
                    Some((t.path.len() - 1 + i) as u16),
                    "{:?}: {k} is word {i}",
                    t.path
                );
            }
            for k in t.args.iter().chain(t.flags) {
                assert!(
                    record(k).subcommands.iter().any(|c| c == t.path[0]),
                    "{:?}: {k} is not scoped to {}",
                    t.path,
                    t.path[0]
                );
            }
        }
    }

    /// The scoping of an input is by the name serde gives the command; the word that says it is the same.
    #[test]
    fn each_command_token_is_its_serde_name() {
        assert_eq!(Command::ALL.len(), Command::TOKENS.len());
        for (c, token) in Command::ALL.iter().zip(Command::TOKENS) {
            assert_eq!(serde_json::to_value(c).unwrap(), *token);
        }
    }

    /// Which `Cmd` each command line builds, whole - read from the program before its tree was declared
    /// once (capture-refactor-compare). Distinct words per word, every flag given and left out; a swap of
    /// variants or fields between rows shows here. tests/parses.txt: `LINE => Debug of the Cmd`.
    #[test]
    fn each_command_line_builds_what_it_built_before() {
        let pinned = include_str!("../tests/parses.txt");
        assert!(pinned.lines().count() >= 50);
        for line in pinned.lines() {
            let (said, built) = line.split_once(" => ").expect(line);
            let words: Vec<String> = said.split_whitespace().map(str::to_string).collect();
            let r = resolve(&words);
            let Found::Leaf(l) = find(r.positionals()) else {
                panic!("{said}: no row");
            };
            let cmd = (l.build)(&Given::new(&r)).unwrap_or_else(|e| panic!("{said}: {e}"));
            assert_eq!(format!("{cmd:?}"), built, "{said}");
        }
    }

    /// Give a row every word and string flag it lists: what its constructor reads must be what it lists.
    #[test]
    fn each_row_reads_what_it_lists() {
        for t in leaves() {
            let args = full_line(t);
            let resolution = resolve(&args);
            let given = Given::new(&resolution);
            assert!((t.build)(&given).is_ok(), "{:?} with {args:?}", t.path);
            let read = given.read.borrow();
            for k in t.args {
                assert!(
                    read.contains(k),
                    "{:?} lists {k} and does not read it",
                    t.path
                );
            }
            for k in read.iter() {
                assert!(
                    t.args.contains(k) || t.flags.contains(k),
                    "{:?} reads {k} and does not list it",
                    t.path
                );
            }
        }
    }
}
