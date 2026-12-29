//! lpoco-attended: a lane's attended procedure as a plain list of named steps. The entry file reads like a
//! shell script; the plumbing lives here: the arguments (`--dry-run`, `--log`, `--device`, `--until FIRST_PROMPT`, `--stage`, `--help`), running each step,
//! stopping the run at the first that fails and naming it, the prompt-and-wait point, the log a lane files.
//! The phone is reached through devlab (`devlab --device FILE phone sh|root`, the script on its standard input).
//! `procedure(name, device)` finds that device's `device.toml` (`--device FILE`, else from the folder upwards), refuses a
//! manifest that is another phone's, and hands devlab that very file, so two phones on the bench are never mixed up.
//! A file to copy: `examples/attended.rs`.
//!
//! ```no_run
//! use lpoco_attended::prelude::*;
//! fn main() {
//!     let _run = procedure("boot the kernel", "xiaomi-surya");
//!     step("the phone answers", || phone().sh("true"));
//!     ask_author("plug the cable in / the logo shows");
//!     check_from("the driver is bound", "research:2026-11-23-lsmod", || phone().sh("lsmod").map(|m| m.contains("pmicwdt")));
//! }
//! ```
//!
//! A [`Step`] is the one step type: a name, what kind it is (do, check, ask), the bring-up step id it is keyed
//! to where one exists, and what it runs. The attended runner here runs a chain of them with a person at hand;
//! the unattended step runner (bringup-step-runner) takes the same value, so an attended procedure and a nightly
//! health run are the same chain. A library step (like [`steps::ask`]) is a function that returns a `Step`.
//!
//! This file is the surface only: what an entry file may name, in its modules by purpose - `procedure` (the run's
//! beginning and end), `entry` (the verbs), `group`, `run` (one step), `step` (the model), `phone`, `config`,
//! `bounds` (deadlines), `window` (an image's reboot window), `way_back` (the way backs owed), `log`, `state`, `out`
//! (what is said to the terminal, which nothing depends on: [`say!`] and [`say_err!`], never `println!`),
//! `own_output` (a real run holds its standard output and error itself: its caller's death reaches neither a lab's
//! own `println!` nor a program it starts).

// a print that panics on a closed stream would stop a run half way, its way backs among what is left undone
#![deny(clippy::print_stdout, clippy::print_stderr)]

pub mod bench;
mod bounds;
#[doc(hidden)]
pub mod call;
mod cli;
mod config;
mod device;
mod entry;
mod group;
pub mod install;
mod log;
mod notify;
mod out; // what is said, whatever the terminal does
mod outside;
mod own_output;
mod phone;
mod procedure;
mod program;
pub(crate) mod prompt;
mod run;
mod source;
mod state;
mod step;
pub mod steps;
mod stop;
mod values;
mod way_back;
mod window;

pub use bounds::retry;
pub use config::{dev, proc, stage, unknown_stage};
pub use entry::{
    ask_author, check, check_from, check_from_within, confirm, hold_button, listen_for, look_for,
    press_power, replug_usb, step, swipe, touch, unplug_usb,
};
pub use group::{group, run_group, Group, Item};
pub use out::{say_err_line, say_line, terminal_err, terminal_out, Terminal};
pub use phone::{phone, phone_on, Phone};
pub use procedure::{procedure, refuse_renamed_flags, Run};
pub use program::{ended_by, host, record, record_synced, run_info, signalled, RunInfo};
pub use run::run_step;
pub use step::{Kind, Outcome, Step};
pub use values::Val;

pub(crate) use bounds::host_call;
pub(crate) use config::{ask_person, config, declared, stop, sysfs_usb};
pub(crate) use log::note;
pub(crate) use phone::{devlab, ensure_image};
pub(crate) use way_back::leave_with;

/// The reader of device.toml this library is built with, and its types: a lab's steps crate reads the file through
/// it and pins lpoco-attended alone, so it never holds a second release that reads the same file by other rules.
pub use lpoco_manifest as manifest;

/// Of osfact, what a lab's procedure reads with and the reader above offers: a phone's boot image and `[boot]`
/// as a type. They are taken through lpoco-manifest, never named beside it, so there is one osfact in a lab's
/// build and one pin here to move.
pub mod osfact {
    pub use lpoco_manifest::{android_bootimg, boot};
}

/// Everything an entry file needs, in one line: `use lpoco_attended::prelude::*;`.
pub mod prelude {
    pub use crate::bench::{bench, Act, ActKind, Bench};
    pub use crate::{
        ask_author, check, check_from, check_from_within, confirm, dev, group, hold_button,
        listen_for, look_for, phone, phone_on, press_power, proc, procedure, replug_usb, retry,
        run_group, run_step, stage, step, swipe, touch, unknown_stage, unplug_usb, Group, Item,
        Kind, Outcome, Step, Val,
    };
}
