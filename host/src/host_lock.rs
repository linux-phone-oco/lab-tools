//! The host's lock for the run that changes it: `prepare now` and `follow now` take it before they read anything the
//! other run may be changing (lock.rs is the lock itself). A follow that finds it held waits; a prepare is refused.

use crate::cli::{Command, Contract};
use argenv_resolve::{InputResolveExt, Resolution};
use lpoco_host::lock;

/// What taking the lock came to.
pub(crate) enum Taken {
    /// The run goes on; the lock (None for a run that changes nothing) is held until it is dropped.
    Go(Option<lock::Lock>),
    /// Another run holds it and this one is a follow: it has said so, and ends well.
    Waits,
}

pub(crate) fn take_for(r: &Resolution, command: Command, now: bool) -> Result<Taken, String> {
    if !(now && matches!(command, Command::Prepare | Command::Follow)) {
        return Ok(Taken::Go(None));
    }
    let home = Contract::HOME.get_from(r).ok_or("HOME is not set")?;
    match lock::take(&home) {
        Ok(l) => Ok(Taken::Go(Some(l))),
        Err(lock::Refused::Held(pid)) if matches!(command, Command::Follow) => {
            println!("waits: another lpoco-host run (pid {pid}) is changing the host; the next timer run follows");
            Ok(Taken::Waits)
        }
        Err(refused) => Err(format!(
            "{}: wait for it, then run again",
            refused.said(&lock::lock_path(&home))
        )),
    }
}
