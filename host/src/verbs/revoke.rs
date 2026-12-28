//! `revoke now`: what it needs is the host checked and well, the share measured at least once (not merely "not
//! known yet"), and no root prefix that still goes through lab-agent. Then the standing grant goes, and the
//! host is asked whether it is gone.

use crate::share_check::share_checks;
use crate::state::State;
use crate::verbs::check;
use std::process::Command as Proc;

pub(crate) fn run(st: &State, now: bool) -> Result<i32, String> {
    if !now {
        return Err("revoke removes the standing grant: say `lpoco host revoke now` (it refuses unless the check passes)".into());
    }
    revoke(st)
}

fn revoke(st: &State) -> Result<i32, String> {
    const GRANT: &str = "/etc/sudoers.d/lab-agent";
    if st.root.iter().any(|w| w.contains("lab-agent")) {
        return Err(format!(
            "the root prefix still goes through lab-agent ({}): nothing is revoked",
            st.root.join(" ")
        ));
    }
    println!("revoke: checking the host first");
    if check::run(st)? != 0 {
        return Err("the check did not pass: nothing is revoked".into());
    }
    let (_, measured) = share_checks(st, true);
    if measured == 0 {
        return Err("the share was not measured on any device (is a phone attached?): nothing is revoked, the grant is the one way left to do it".into());
    }
    let (prog, pre) = st.root.split_first().ok_or("the root prefix is empty")?;
    println!("root: {} rm -f -- {GRANT}", st.root.join(" "));
    let status = Proc::new(prog)
        .args(pre)
        .args(["rm", "-f", "--", GRANT])
        .status()
        .map_err(|e| format!("cannot run {prog}: {e}"))?;
    if !status.success() {
        return Err(format!("removing {GRANT} failed ({status})"));
    }
    let listed = Proc::new("sudo")
        .args(["-n", "-l"])
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
        .unwrap_or_default();
    if listed.contains("NOPASSWD: /usr/bin/lab-agent") {
        return Err("the grant is still listed by sudo: another file may carry it".into());
    }
    println!("revoked: {GRANT} is gone; sudo no longer lists lab-agent as passwordless");
    Ok(0)
}
