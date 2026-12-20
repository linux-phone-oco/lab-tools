//! The one step type: its name and kind, what it runs, and how the closure says it went.

use crate::bench;
use std::fmt::Display;

/// The one step type: serves this runner and the unattended one.
pub struct Step {
    pub name: String,
    pub kind: Kind,
    /// the bring-up step id (a step of the docs base) this step carries out, where one exists
    pub id: Option<String>,
    /// who does it where it is physical: a bench's name, `person` for the person at the bench
    pub doer: Option<String>,
    /// where the value this check expects came from (see [`check_from`]); `None` for a step that is not an entry file's check
    ///
    /// [`check_from`]: crate::check_from
    pub source: Option<String>,
    /// an entry file's check: the dry run refuses it unless it names a source
    pub(crate) needs_source: bool,
    /// the seconds the step may take at most ([`Step::within`]); none says it is not known yet
    pub(crate) bound: Option<u32>,
    /// the step boots this `[images.NAME]` and waits this long for it: the steps after it are held to the image's `self_reboot_window`
    pub(crate) boots: Option<(String, u32)>,
    /// the step reboots the phone another way: the window of the image booted before it is over
    pub(crate) closes_window: bool,
    run: Box<dyn FnOnce() -> Result<(), String>>,
}

impl Step {
    pub fn new<R: Outcome>(kind: Kind, name: &str, run: impl FnOnce() -> R + 'static) -> Step {
        Step {
            name: name.to_string(),
            kind,
            id: None,
            doer: None,
            source: None,
            needs_source: false,
            bound: None,
            boots: None,
            closes_window: false,
            run: Box::new(move || run().outcome()),
        }
    }

    /// Say the most seconds the step may take. At run time the bound is the step's deadline: each call to the phone
    /// inside it gets the time left and is cut there, failing the step naming the bound; so is a host command (a
    /// gate, `image ensure`, a `way_back` line) and a wait that tries again (the boot wait), which end at the bound too.
    /// After a boot of an image that declares a `self_reboot_window`, the run is refused (a dry run too) at the first
    /// step whose bound ends past it, naming the steps. A boot's own bound is a deadline like any other, over its
    /// gates, its image ensure and its wait; in the window it opens it still counts as its wait for the image, which
    /// starts at the boot.
    pub fn within(mut self, seconds: u32) -> Step {
        self.bound = Some(seconds);
        self
    }

    /// The step boots the image `name` and waits `wait` seconds for it: its window starts here.
    pub(crate) fn boots_image(mut self, name: &str, wait: u32) -> Step {
        self.boots = Some((name.to_string(), wait));
        self
    }

    /// The step reboots the phone: the window of an image booted earlier ends here.
    pub(crate) fn ends_window(mut self) -> Step {
        self.closes_window = true;
        self
    }

    /// Name where the value the step expects came from.
    pub fn sourced(mut self, source: &str) -> Step {
        self.source = Some(source.to_string());
        self
    }

    /// Key the step to the bring-up step it carries out.
    pub fn keyed(mut self, id: &str) -> Step {
        self.id = Some(id.to_string());
        self
    }

    /// Name who does the step.
    pub fn by(mut self, doer: &str) -> Step {
        self.doer = Some(doer.to_string());
        self
    }

    /// Whether the run waits for the author at this step: it asks, and a person is the one asked.
    pub(crate) fn prompts(&self) -> bool {
        self.kind == Kind::Ask && self.doer.as_deref().is_none_or(|d| d == bench::PERSON)
    }

    /// Run it: the part both runners share.
    pub fn execute(self) -> Result<(), String> {
        (self.run)()
    }
}

/// What a step does with the world.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    /// changes something
    Do,
    /// only looks
    Check,
    /// waits for the author
    Ask,
}

impl Kind {
    pub(crate) fn word(self) -> &'static str {
        match self {
            Kind::Do => "step",
            Kind::Check => "check",
            Kind::Ask => "ask",
        }
    }
}

/// How a step's closure says it went: nothing means it went well, `false` that it did not hold, an `Err` why not.
/// A `Result` of any of these, and a `String` (a command's output), count by what is inside.
pub trait Outcome {
    fn outcome(self) -> Result<(), String>;
}

impl Outcome for () {
    fn outcome(self) -> Result<(), String> {
        Ok(())
    }
}

impl Outcome for String {
    fn outcome(self) -> Result<(), String> {
        Ok(())
    }
}

impl Outcome for bool {
    fn outcome(self) -> Result<(), String> {
        if self {
            Ok(())
        } else {
            Err("it did not hold".into())
        }
    }
}

impl<T: Outcome, E: Display> Outcome for Result<T, E> {
    fn outcome(self) -> Result<(), String> {
        self.map_err(|e| e.to_string())?.outcome()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_a_closure_returns_counts_by_what_is_inside() {
        assert!(().outcome().is_ok());
        assert!(Ok::<_, String>(true).outcome().is_ok());
        assert!(Ok::<_, String>(false).outcome().is_err());
        assert_eq!(Err::<(), _>("no").outcome(), Err("no".to_string()));
    }
}
