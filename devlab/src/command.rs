//! What a command line asks for, as types: one `Cmd` per command, its action enum where it has actions.
//! Each variant is built by a row of `cli::TREE` - the row that also says its words, arguments and
//! flags - and acted on by main.rs's dispatch. Held by `cargo test` (cli.rs): every variant of each enum
//! is built by some row (`VARIANTS` lists them), and what each row builds from which words is pinned
//! whole (tests/parses.txt). The build itself refuses (`-D warnings`) a variant nothing constructs.

use std::path::PathBuf;

/// The enums, each with the names of its variants (`VARIANTS`) beside it, from one declaration.
macro_rules! cmd_enums {
    ($(
        pub enum $name:ident {
            $($variant:ident $({ $($field:ident: $ty:ty),* $(,)? })?),+ $(,)?
        }
    )+) => {$(
        #[derive(Debug)]
        pub enum $name {
            $($variant $({ $($field: $ty),* })?),+
        }

        impl $name {
            /// The names of its variants, as `Debug` prints them.
            #[cfg(test)]
            pub const VARIANTS: &'static [&'static str] = &[$(stringify!($variant)),+];
        }
    )+};
}

cmd_enums! {
    pub enum Cmd {
        Phone { action: PhoneCmd },
        OutsideLogin,
        Flash {
            now: String,
            image: PathBuf,
            bootloader: PathBuf,
            dtb: Option<PathBuf>,
            as_is: bool,
        },
        Provision { now: String },
        Test,
        Hear { placed: bool },
        Health { hear: bool, placed: bool },
        Judge { action: JudgeCmd },
        Gather {
            now: String,
            docs: Option<PathBuf>,
            land: bool,
        },
        Suite { action: SuiteCmd },
        Mcp,
        Watch { ask: Option<String>, json: bool },
        Fastboot { action: FastbootCmd },
        Job { action: JobCmd },
        Keeper { action: KeeperCmd },
        Guard { event: GuardCmd },
        Kernel { action: KernelCmd },
        ManifestCheck,
    }

    pub enum JudgeCmd {
        Read { composition: String, from_image: Option<String> },
        First { composition: String },
        Candidate { composition: String, against: String },
        Discard { composition: String },
        Accepted { composition: String },
        Compare { before: PathBuf, after: PathBuf, expected: Option<String>, same: Option<String> },
        Word { composition: String, within: String },
    }

    pub enum JobCmd {
        Start { name: String, script: PathBuf },
        Status { name: String },
        Log { name: String },
        Stop { name: String },
        List,
    }

    pub enum KeeperCmd {
        Take { name: String },
        Renew { name: String },
        Release { name: String },
        Status,
    }

    pub enum GuardCmd {
        Tool,
        SshConfig {
            also_without_a_terminal: bool,
            check: bool,
            ssh_config: Option<PathBuf>,
        },
        SshMeets {
            also_without_a_terminal: bool,
            host: String,
        },
        SshRefuses {
            also_without_a_terminal: bool,
            host: String,
        },
    }

    pub enum KernelCmd {
        Install {
            name: String,
            vmlinuz: PathBuf,
            dtb: PathBuf,
            modules: PathBuf,
            cmdline: String,
        },
        Try {
            name: String,
            dtb: Option<PathBuf>,
            cmdline: Option<String>,
        },
        Log,
        Remove { name: String },
        Keep { name: String, now: String },
        Unkeep { name: String, now: String },
    }

    pub enum FastbootCmd {
        State,
        Getvar { name: String },
        Boot { now: String, image: PathBuf },
        Reboot { now: String, bootloader: bool },
        SetActive { now: String, slot: String },
    }

    pub enum SuiteCmd {
        Put {
            now: String,
            runner: Option<Option<PathBuf>>,
            here: bool,
        },
        Run,
        Latest,
        Off {
            test: String,
            reason: String,
            by: String,
        },
        On { test: String },
        List,
    }

    pub enum PhoneCmd {
        Find,
        Sh { within: Option<String> },
        Root { within: Option<String> },
        Put { local: String, remote: String },
        Reboot,
    }
}
