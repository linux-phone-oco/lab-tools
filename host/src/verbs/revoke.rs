//! `revoke`: how what the host gave the lab is taken back, said for a person to run - the values package's removal
//! and every loose file from before the packages (the public package stays, said so), and with `now` the removal of the standing grant of those versions, once the
//! host is checked and well, the share measured at least once (not merely "not known yet") and no root prefix still
//! goes through lab-agent. Nothing here runs as root.

use crate::share_check::share_checks;
use crate::state::State;
use crate::system_package::{self, as_typed};
use crate::verbs::check;
use lpoco_host::root_step;

const GRANT: &str = "/etc/sudoers.d/lab-agent";

pub(crate) fn run(st: &State, now: bool) -> Result<i32, String> {
    if now {
        return revoke_grant(st);
    }
    let system = system_package::look(st);
    match root_step::one_line(&st.root, &system.take_back()) {
        Some(line) => {
            println!("lpoco host runs nothing as root, so you take the lab's system files back:");
            println!("    {line}");
        }
        None => println!("nothing of the lab's system files is on this host"),
    }
    if let Some(stays) = system.stays(st) {
        println!("{stays}");
    }
    println!("`lpoco host revoke now` says how the standing grant of the versions before the package goes.");
    Ok(0)
}

fn revoke_grant(st: &State) -> Result<i32, String> {
    if st.root.iter().any(|w| w.contains("lab-agent")) {
        return Err(format!(
            "the root prefix still goes through lab-agent ({}): the grant is still in use",
            st.root.join(" ")
        ));
    }
    println!("revoke: checking the host first");
    if check::run(st)? != 0 {
        return Err("the check did not pass: keep the grant".into());
    }
    let (_, measured) = share_checks(st);
    if measured == 0 {
        return Err("the share was not measured on any device (is a phone attached?): keep the grant, it is the one way left to do it".into());
    }
    let rm = ["rm", "-f", "--", GRANT].map(String::from);
    println!(
        "revoke: the host is well without the standing grant; remove it at your own terminal:"
    );
    println!("    {}", as_typed(st, &rm));
    Ok(0)
}
