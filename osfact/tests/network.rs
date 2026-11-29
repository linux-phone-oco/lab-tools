// SPDX-License-Identifier: MIT OR Apache-2.0
//! The proof of item alpine-test-root-usb0-network (its host part): the test root brings usb0 up by its own OpenRC
//! networking - the address from /etc/network/interfaces, the lease for the lab host from dnsmasq - and a root made
//! without running install scripts gets those files and links from the profile.
//!
//! Where each expected value comes from (a check names its source):
//! the address and its lease: google-walleye-lab build/initramfs-mainline/init-display (the bring-up init: usb0 is
//!   172.16.43.1/24, one lease 172.16.43.2 for the lab host) and its device.toml `addresses = ["172.16.43.1"]`;
//! the services and their runlevels: Alpine's habit (networking in boot, the daemon in default), the init scripts in
//!   tests/fixtures/apk/init-scripts (`tar tz` of openrc-0.63.2-r0 and dnsmasq-openrc-2.92_p2-r0, Alpine v3.24 aarch64,
//!   2026-11-29); dnsmasq-openrc's init script reads `--conf-file=$cfgfile`, default /etc/dnsmasq.conf (read from the
//!   package the same day);
//! the profile: tests/fixtures/distros/alpine.toml (its `[[file]]` and `[[enable]]` tables).

use osfact::distro;
use osfact::root_links::{place, File};
use std::path::PathBuf;

const PROFILE: &str = include_str!("fixtures/distros/alpine.toml");

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("osfact-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("dir");
    dir
}

fn content(path: &str) -> String {
    let profile = distro::read(PROFILE).expect("profile");
    profile
        .file
        .iter()
        .find(|f| f.path == path)
        .unwrap_or_else(|| panic!("the profile declares no {path}"))
        .content
        .clone()
}

#[test]
fn the_interfaces_file_gives_usb0_the_labs_address_at_boot() {
    let text = content("etc/network/interfaces");
    let lines: Vec<&str> = text.lines().map(str::trim).collect();
    for want in [
        "auto usb0",
        "iface usb0 inet static",
        "address 172.16.43.1",
        "netmask 255.255.255.0",
    ] {
        assert!(lines.contains(&want), "{want:?} in:\n{text}");
    }
}

#[test]
fn dnsmasq_leases_the_one_address_to_the_host_on_usb0_only_and_does_no_dns() {
    let text = content("etc/dnsmasq.conf");
    let lines: Vec<&str> = text.lines().map(str::trim).collect();
    for want in [
        "interface=usb0",
        "bind-dynamic",
        "user=root",
        "dhcp-option=3",
        "dhcp-option=6",
        "port=0",
        "dhcp-range=172.16.43.2,172.16.43.2,255.255.255.0,12h",
    ] {
        assert!(lines.contains(&want), "{want:?} in:\n{text}");
    }
}

#[test]
fn networking_is_in_boot_and_dnsmasq_in_default() {
    let profile = distro::read(PROFILE).expect("profile");
    for (path, target) in [
        ("etc/runlevels/boot/networking", "/etc/init.d/networking"),
        ("etc/runlevels/default/dnsmasq", "/etc/init.d/dnsmasq"),
    ] {
        assert!(
            profile
                .enable
                .iter()
                .any(|e| e.path == path && e.target == target),
            "{path} -> {target} is not enabled"
        );
    }
    for pkg in ["dnsmasq", "dnsmasq-openrc"] {
        assert!(profile.distro.packages.iter().any(|p| p == pkg), "{pkg}");
    }
}

#[test]
fn a_file_is_written_once_replaced_when_it_differs_and_never_outside_the_root() {
    let tree = scratch("file");
    let spec = File {
        path: "etc/network/interfaces".into(),
        content: "auto lo\n".into(),
        mode: 0o644,
    };
    assert!(place(&tree, &spec).expect("first"));
    assert!(!place(&tree, &spec).expect("second"));
    let text = std::fs::read_to_string(tree.join("etc/network/interfaces")).expect("read");
    assert_eq!(text, "auto lo\n");
    let other = File {
        content: "auto usb0\n".into(),
        ..spec.clone()
    };
    assert!(place(&tree, &other).expect("replaced"));
    let escape = File {
        path: "../escape".into(),
        ..spec
    };
    assert!(place(&tree, &escape)
        .expect_err("outside")
        .contains("../escape"));
    let _ = std::fs::remove_dir_all(&tree);
}

#[test]
fn a_link_a_package_left_is_replaced_not_written_through_and_a_mode_change_counts() {
    let tree = scratch("file-link");
    let outside = scratch("file-link-outside").join("host");
    std::fs::write(&outside, "host\n").unwrap();
    std::fs::create_dir_all(tree.join("etc")).unwrap();
    std::os::unix::fs::symlink(&outside, tree.join("etc/x")).unwrap();
    let spec = File {
        path: "etc/x".into(),
        content: "own\n".into(),
        mode: 0o600,
    };
    assert!(place(&tree, &spec).expect("replaced"));
    assert_eq!(std::fs::read_to_string(&outside).unwrap(), "host\n");
    assert!(std::fs::symlink_metadata(tree.join("etc/x"))
        .unwrap()
        .is_file());
    let looser = File {
        mode: 0o644,
        ..spec
    };
    assert!(place(&tree, &looser).expect("mode"));
    let _ = std::fs::remove_dir_all(&tree);
}

#[test]
fn dnsmasq_runs_as_root_because_no_install_script_adds_its_user() {
    let text = content("etc/conf.d/dnsmasq");
    assert!(
        text.contains("user=\"root\"") && text.contains("group=\"root\""),
        "{text}"
    );
}
