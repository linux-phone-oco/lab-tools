//! The user units `follow`, `clones` and `releases` write, byte for byte (capture-refactor-compare): the texts were
//! captured from the three separate copies before they became one `timer` module and must come out the same from it.
//! They differ only in description, first start after boot, start timeout and extra service lines.

use lpoco_host::{clones, follow, releases};

/// A lab.toml path that needs every escape systemd reads in an ExecStart word.
const ODD_LAB: &str = "/x y/%h$X\"\\\n.toml";

#[test]
fn the_follow_units_are_the_text_they_always_were() {
    assert_eq!(
        follow::UNIT.timer_text("15min"),
        "[Unit]\nDescription=lpoco host follow: look for a newer family release\n\n[Timer]\nOnBootSec=5min\nOnUnitActiveSec=15min\n\n[Install]\nWantedBy=timers.target\n"
    );
    assert_eq!(
        follow::UNIT.service_text(None),
        "[Unit]\nDescription=lpoco host follow: install a newer family release in a lease-free window, check it, land the pin\n\n[Service]\nType=oneshot\nExecStart=%h/.local/bin/lpoco-host follow now\n"
    );
    assert_eq!(
        follow::UNIT.service_text(Some(ODD_LAB)),
        "[Unit]\nDescription=lpoco host follow: install a newer family release in a lease-free window, check it, land the pin\n\n[Service]\nType=oneshot\nExecStart=%h/.local/bin/lpoco-host follow now --lab \"/x y/%%h$$X\\\"\\\\\\n.toml\"\n"
    );
}

#[test]
fn the_clones_units_are_the_text_they_always_were() {
    assert_eq!(
        clones::UNIT.timer_text("1h"),
        "[Unit]\nDescription=lpoco host clones: fast-forward the shared clones\n\n[Timer]\nOnBootSec=3min\nOnUnitActiveSec=1h\n\n[Install]\nWantedBy=timers.target\n"
    );
    assert_eq!(
        clones::UNIT.service_text(None),
        "[Unit]\nDescription=lpoco host clones: fast-forward each clean main checkout to origin/main, name the others\n\n[Service]\nType=oneshot\nTimeoutStartSec=10min\nExecStart=%h/.local/bin/lpoco-host clones now\n"
    );
    assert_eq!(
        clones::UNIT.service_text(Some(ODD_LAB)),
        "[Unit]\nDescription=lpoco host clones: fast-forward each clean main checkout to origin/main, name the others\n\n[Service]\nType=oneshot\nTimeoutStartSec=10min\nExecStart=%h/.local/bin/lpoco-host clones now --lab \"/x y/%%h$$X\\\"\\\\\\n.toml\"\n"
    );
}

#[test]
fn the_releases_units_are_the_text_they_always_were() {
    assert_eq!(
        releases::UNIT.timer_text("5min"),
        "[Unit]\nDescription=lpoco host releases: land a waiting release PR\n\n[Timer]\nOnBootSec=4min\nOnUnitActiveSec=5min\n\n[Install]\nWantedBy=timers.target\n"
    );
    assert_eq!(
        releases::UNIT.service_text(None),
        "[Unit]\nDescription=lpoco host releases: land each declared repository's waiting release PR with land --release\n\n[Service]\nType=oneshot\nEnvironment=AGENT_NAME=lpoco-host-releases\nTimeoutStartSec=30min\nExecStart=%h/.local/bin/lpoco-host releases now\n"
    );
    assert_eq!(
        releases::UNIT.service_text(Some(ODD_LAB)),
        "[Unit]\nDescription=lpoco host releases: land each declared repository's waiting release PR with land --release\n\n[Service]\nType=oneshot\nEnvironment=AGENT_NAME=lpoco-host-releases\nTimeoutStartSec=30min\nExecStart=%h/.local/bin/lpoco-host releases now --lab \"/x y/%%h$$X\\\"\\\\\\n.toml\"\n"
    );
}
