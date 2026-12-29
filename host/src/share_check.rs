//! The share exercised as the lab user, for each device that declares an address: `check` does it, `prepare` too
//! (as kubeadm runs its checks) and `revoke now` before it says how the grant goes.

use crate::state::State;
use lpoco_host::share;

/// The port asked whether a phone answers at its address, when it declares none: ssh's.
const SHELL_PORT: u16 = 22;

/// The share, exercised for each device that declares an address: (failures, devices measured ok).
pub(crate) fn share_checks(st: &State) -> (i32, i32) {
    let (mut bad, mut ok) = (0, 0);
    for d in &st.devices {
        let port = d.shell_port.unwrap_or(SHELL_PORT);
        match share::probe(&d.codename, d.usb_address.as_deref(), port, &st.fs_root) {
            share::Measured::Ok(m) => {
                ok += 1;
                println!("share {m}");
            }
            share::Measured::NotMeasured(m) => println!("share: not measured, {m}"),
            share::Measured::Failed(m) => {
                bad += 1;
                println!("share: FAIL, {m}");
            }
        }
    }
    (bad, ok)
}
