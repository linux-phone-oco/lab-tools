//! What the run was set up with, and what an entry file and its steps read from it: the stage, the device's keys, its own values.

use crate::prompt;
use crate::values::{self, Val};
use crate::way_back::leave_with;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::OnceLock;

/// The stage of the procedure asked for with `--stage NAME`, none for the whole: the entry file matches on it, one
/// checklist per stage, and sends a name it does not know to [`unknown_stage`].
pub fn stage() -> Option<String> {
    STAGE_ASKED.store(true, Ordering::Relaxed);
    config().stage.clone()
}

/// A `--stage` the procedure has not got: name it and the known ones, end the run with exit 2.
pub fn unknown_stage(asked: &str, known: &[&str]) -> ! {
    crate::say_err!(
        "{}: no stage {asked:?}; the stages are: {}",
        config().name,
        known.join(", ")
    );
    leave_with(2)
}

/// The value at a dotted key of the device's `device.toml` (`dev("health.battery_floor_mv")`): the table that owns
/// the fact. A key the file does not say ends the run with exit 2 naming it. Read it where the entry file builds its
/// steps, not inside a step's closure: a dry run does not run closures, so only a read made outside one is found by it.
pub fn dev(key: &str) -> Val {
    values::find(&config().raw, key).unwrap_or_else(|| stop(&format!("device.toml has no {key}")))
}

/// A value of this procedure's own `[procedures.NAME]` table (`proc("window")`); NAME is the procedure's name in
/// lowercase words joined by `-`. Only what no other table owns goes there. A missing key ends the run as `dev` does.
pub fn proc(key: &str) -> Val {
    let name = words(&config().name);
    if name.is_empty() {
        stop("the procedure's name has no letters or digits, so it has no [procedures.NAME] table")
    }
    let table = format!("procedures.{name}.{key}");
    values::find(&config().raw, &table)
        .unwrap_or_else(|| stop(&format!("device.toml has no {table}")))
}

/// End the run with exit 2 and the reason: a procedure that cannot know a value it needs must not start.
pub(crate) fn stop(why: &str) -> ! {
    crate::say_err!("{}: {why}", config().name);
    leave_with(2)
}

/// A key a step needs from the device's device.toml, or the run ends with exit 2 naming the key, the file and the step
/// (in a dry run too). A step reads it when it is built, so in a real run the steps before it have already run: put the
/// steps that read a key first, or dry-run the procedure before the real run.
pub(crate) fn declared<T>(
    key: &str,
    step: &str,
    find: impl FnOnce(&lpoco_manifest::Manifest) -> Option<T>,
) -> T {
    let c = config();
    find(&c.manifest).unwrap_or_else(|| {
        crate::say_err!(
            "{}: {} has no {key}, which {step} reads",
            c.name,
            c.device.display()
        );
        leave_with(2)
    })
}

/// Ask the person one prompt: the terminal and the answer file, whichever answers first.
pub(crate) fn ask_person(p: &prompt::Prompt) -> Result<prompt::Answer, String> {
    let c = config();
    prompt::ask(&c.prompt_files, p, c.answer_limit)
}

pub(crate) fn sysfs_usb() -> &'static str {
    &config().sysfs_usb
}

/// Lowercase words joined by `-`: how a procedure's name is written as a table name.
fn words(name: &str) -> String {
    name.split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_ascii_lowercase)
        .collect::<Vec<_>>()
        .join("-")
}

pub(crate) struct Config {
    pub(crate) dry: bool,
    /// `--export`: a dry run that also runs each check, its phone scripts logged and not sent
    pub(crate) export: bool,
    pub(crate) until_first_prompt: bool,
    pub(crate) stage: Option<String>,
    /// `--hands`: somebody is at the phone and can use its buttons
    pub(crate) hands: bool,
    /// where a procedure keeps what its next run must know
    pub(crate) state_home: std::path::PathBuf,
    /// start at the step of this name; the steps before it are skipped
    pub(crate) from: Option<String>,
    /// the device.toml of the procedure's device, the one devlab is handed
    pub(crate) device: std::path::PathBuf,
    /// the log the run writes
    pub(crate) log: std::path::PathBuf,
    /// what that file declares: steps read their keys from it
    pub(crate) manifest: lpoco_manifest::Manifest,
    /// the same file as the tables it says, for the keys a procedure reads by name
    pub(crate) raw: toml::Value,
    pub(crate) devlab: String,
    /// the lpoco-bringup program that ensures an image a recipe makes
    pub(crate) bringup: String,
    pub(crate) sysfs_usb: String,
    /// the longest one call to the phone may take; none unless asked for
    pub(crate) call_limit: Option<std::time::Duration>,
    /// how long the output of a call that has ended may take to end (call::DEFAULT_TAIL unless asked for)
    pub(crate) tail_limit: std::time::Duration,
    /// where a pending prompt is filed and its answer file read: DIR/DEVICE
    pub(crate) prompt_files: prompt::Files,
    /// the longest a prompt waits for the author when the terminal has nothing to give; none unless asked for
    pub(crate) answer_limit: Option<std::time::Duration>,
    pub(crate) name: String,
}

pub(crate) static CONFIG: OnceLock<Config> = OnceLock::new();
/// whether the entry file asked for its stage: a `--stage` it never looks at must not run the whole procedure
pub(crate) static STAGE_ASKED: AtomicBool = AtomicBool::new(false);

pub(crate) fn config() -> &'static Config {
    CONFIG
        .get()
        .expect("lpoco-attended: call procedure(name, device) before the first step")
}
