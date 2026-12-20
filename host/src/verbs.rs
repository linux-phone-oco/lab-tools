//! One module a verb of `lpoco host`, each with its one entry (`run`) on top; main.rs calls them and nothing else.
//! What two verbs share is a module beside this one (state, measure, host_files, release_install, timer_units).

pub(crate) mod check;
pub(crate) mod clones;
pub(crate) mod family;
pub(crate) mod follow;
pub(crate) mod plan;
pub(crate) mod prepare;
pub(crate) mod releases;
pub(crate) mod revoke;
pub(crate) mod targets;
