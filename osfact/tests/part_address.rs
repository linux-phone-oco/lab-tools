//! A part says an interface's address as a fact, the distribution says which program sets it, and an adapter writes that
//! program's file: first case, lab/usb-access on a systemd distribution, where nothing read its etc/network/interfaces
//! (google-walleye-lab research usb0-reader-on-debian; docs item osfact-file-names-its-reader).
//!
//! Where each expected value comes from (a check names its source):
//! the address and the interfaces file: tests/fixtures/google-walleye/parts/lab/usb-access.toml, walleye's own part,
//!   captured: a root that is proven holds that text, so the adapter writes the same bytes;
//! the networkd file: systemd.network(5), "[MATCH] SECTION", RequiredForOnline=, Address=, ConfigureWithoutCarrier=;
//! the netmask of each prefix length: counted here from the length.

mod common;

use osfact::compose::{self, Image};
use osfact::distro;
use osfact::part;
use osfact::root_links::File;
use osfact::tree::{self, Roots};
use std::fs;

const USB_ACCESS: &str = include_str!("fixtures/google-walleye/parts/lab/usb-access.toml");
const INTERFACES: &str = "etc/network/interfaces";
const SAID: &str =
    "for = \"usb\"\n[[network]]\ninterface = \"usb0\"\naddress = \"172.16.43.1/24\"\n";

fn composed(test: &str, distribution: &str, parts: &[(&str, &str)]) -> Result<Image, String> {
    let text = fs::read_to_string(common::distribution_file(distribution)).expect("shipped");
    composed_in(test, &text, parts)
}

fn composed_in(test: &str, distribution: &str, parts: &[(&str, &str)]) -> Result<Image, String> {
    let dir = common::packing::scratch(&format!("address-{test}"));
    fs::create_dir_all(dir.join("parts")).expect("parts");
    for (name, text) in parts {
        fs::write(dir.join(format!("parts/{name}.toml")), text).expect("a part");
    }
    let loaded = tree::load(&Roots {
        device: Some(dir.clone()),
        distro: None,
        commons: None,
    })
    .expect("the parts read");
    let named: Vec<String> = parts.iter().map(|(name, _)| name.to_string()).collect();
    let profile = distro::read(distribution).expect("reads");
    let image = compose::image(profile, &loaded, &named).map_err(|e| e.join("\n"));
    let _ = fs::remove_dir_all(&dir);
    image
}

fn file<'a>(image: &'a Image, path: &str) -> Option<&'a File> {
    image.profile.file.iter().find(|f| f.path == path)
}

#[test]
fn ifupdown_s_file_is_the_one_a_proven_root_holds_byte_for_byte() {
    let image = composed("ifupdown", "alpine", &[("usb", SAID)]).expect("composes");
    let proven = part::read(USB_ACCESS).expect("walleye's part");
    let proven = proven.file.iter().find(|f| f.path == INTERFACES);
    let (written, proven) = (
        file(&image, INTERFACES).expect("written"),
        proven.expect("captured"),
    );
    assert_eq!(written.content, proven.content);
    assert_eq!(written.mode, proven.mode);
    // its reader is the distribution's own service, which nothing switches on a second time
    assert!(image.wired.iter().any(|s| s.name == "networking"));
    assert_eq!(image.resolved[0].files, [INTERFACES], "the part's own file");
}

/// Walleye's part as it is today still composes where its file is read, and gives the same root.
#[test]
fn a_part_that_places_the_file_itself_composes_where_it_is_read() {
    let image = composed("today", "alpine", &[("usb", USB_ACCESS)]).expect("composes");
    assert!(file(&image, INTERFACES).is_some());
}

#[test]
fn networkd_gets_a_file_an_interface_and_is_switched_on() {
    let image = composed("networkd", "debian", &[("usb", SAID)]).expect("composes");
    assert_eq!(
        file(&image, "etc/systemd/network/50-usb0.network")
            .expect("written")
            .content,
        "[Match]\nName=usb0\n\n[Link]\nRequiredForOnline=no\n\n[Network]\nAddress=172.16.43.1/24\nConfigureWithoutCarrier=yes\n"
    );
    assert!(file(&image, INTERFACES).is_none());
    let preset = file(&image, "etc/systemd/system-preset/50-osfact.preset").expect("a preset");
    assert_eq!(preset.content, "enable systemd-networkd.service\n");
    // its unit's Also= brings one that waits two minutes for a link that must be online, and none must be
    // (systemd 257.13-1~deb13u1, usr/lib/systemd/system/systemd-networkd.service)
    assert_eq!(image.profile.service_off, ["systemd-networkd-wait-online"]);
}

#[test]
fn a_part_that_keeps_the_network_s_service_off_is_refused() {
    let off = "for = \"quiet\"\nservices_off = [\"systemd-networkd\"]\n";
    let refused = composed("off", "debian", &[("a", off), ("b", SAID)]).expect_err("on and off");
    assert!(
        refused.contains("systemd-networkd") && refused.contains("keeps it off"),
        "{refused}"
    );
}

#[test]
fn a_file_no_program_of_the_distribution_reads_is_refused_naming_what_to_write() {
    let refused = composed("unread", "debian", &[("usb", USB_ACCESS)]).expect_err("unread");
    for word in [
        "part usb",
        INTERFACES,
        "ifupdown",
        "networkd",
        "[[network]]",
    ] {
        assert!(refused.contains(word), "no `{word}` in: {refused}");
    }
    // a distribution that does not say what sets its network is judged on nothing, as before
    let silent = fs::read_to_string(common::distribution_file("debian"))
        .expect("shipped")
        .replace("network = \"networkd\"\n", "");
    composed_in("silent", &silent, &[("usb", &own_interfaces())]).expect("not known, not refused");
    let refused = composed_in("nameless", &silent, &[("usb", SAID)]).expect_err("no program");
    assert!(refused.contains("[distro] network"), "{refused}");
}

/// udev reads the `.link` files beside networkd's own.
#[test]
fn a_link_file_beside_networkd_s_is_no_network_program_s() {
    let link =
        "for = \"a name\"\n[[file]]\npath = \"etc/systemd/network/10-x.link\"\ncontent = \"\"\n";
    let other = fs::read_to_string(common::distribution_file("debian"))
        .expect("shipped")
        .replace("network = \"networkd\"", "network = \"ifupdown\"");
    composed_in("link", &other, &[("a", link)]).expect("udev reads it");
    let refused = composed_in(
        "network",
        &other,
        &[("a", &link.replace(".link", ".network"))],
    )
    .expect_err("networkd's alone");
    assert!(refused.contains("10-x.network"), "{refused}");
}

/// A script ifup runs says no address.
#[test]
fn a_hook_beside_the_interfaces_file_is_not_told_to_say_an_address() {
    let hook = "for = \"a hook\"\n[[file]]\npath = \"etc/network/if-up.d/x\"\ncontent = \"\"\n";
    composed("hook", "debian", &[("a", hook)]).expect("judged on nothing");
}

/// Two parts, an interface each: every address is set, and each part's data names the files that say its own.
#[test]
fn two_interfaces_of_two_parts_are_both_set_and_each_part_owns_its_file() {
    let other = SAID.replace("usb0", "usb1").replace("43.1", "44.1");
    let parts = [("a", SAID), ("b", other.as_str())];
    let image = composed("both", "alpine", &parts).expect("composes");
    let text = &file(&image, INTERFACES).expect("written").content;
    assert!(
        text.contains("address 172.16.43.1\n") && text.contains("address 172.16.44.1\n"),
        "{text}"
    );
    let image = composed("each", "debian", &parts).expect("composes");
    for (part, own) in image.resolved.iter().zip(["usb0", "usb1"]) {
        let path = format!("etc/systemd/network/50-{own}.network");
        assert!(file(&image, &path).is_some());
        assert_eq!(part.files, [path], "{}", part.name);
    }
}

#[test]
fn a_distribution_names_a_program_osfact_knows_and_runs_it() {
    let shipped = fs::read_to_string(common::distribution_file("debian")).expect("shipped");
    let other =
        |name: &str| shipped.replace("network = \"networkd\"", &format!("network = \"{name}\""));
    let refused = distro::read(&other("netplan")).expect_err("unknown");
    assert!(
        refused.contains("netplan") && refused.contains("networkd"),
        "{refused}"
    );
    // ifup's file with nothing that runs ifup
    let refused = composed_in("unrun", &other("ifupdown"), &[("a", SAID)]).expect_err("unrun");
    assert!(refused.contains("service networking"), "{refused}");
}

#[test]
fn two_parts_share_an_interface_only_at_the_same_address() {
    let image = composed("same", "alpine", &[("a", SAID), ("b", SAID)]).expect("the same fact");
    let text = &file(&image, INTERFACES).expect("written").content;
    assert_eq!(text.matches("auto usb0").count(), 1, "{text}");
    let moved = SAID.replace("43.1", "44.1");
    let refused = composed("two", "alpine", &[("a", SAID), ("b", &moved)]).expect_err("two");
    for word in ["usb0", "part a", "part b"] {
        assert!(refused.contains(word), "no `{word}` in: {refused}");
    }
    let own_file = composed("file", "alpine", &[("a", SAID), ("b", &own_interfaces())]);
    let refused = own_file.expect_err("the file is the adapter's");
    assert!(refused.contains("set two ways"), "{refused}");
}

fn own_interfaces() -> String {
    format!("for = \"x\"\n[[file]]\npath = \"{INTERFACES}\"\ncontent = \"auto lo\\n\"\n")
}

#[test]
fn what_is_no_interface_or_no_address_is_refused_when_the_part_is_read() {
    for (from, to) in [
        ("usb0", ""),
        ("usb0", "usb 0"),
        ("usb0", "../usb0"),
        ("usb0", "sixteen-letters0"),
        ("172.16.43.1/24", "172.16.43.1"),
        ("172.16.43.1/24", "172.16.43.1/0"),
        ("172.16.43.1/24", "172.16.43.1/33"),
        ("172.16.43.1/24", "172.16.43.256/24"),
    ] {
        let bad = SAID.replace(from, to);
        assert!(part::read(&bad).is_err(), "{to:?} was read");
    }
}

#[test]
fn the_netmask_is_the_prefix_length_s() {
    for (prefix, netmask) in [
        (1, "128.0.0.0"),
        (20, "255.255.240.0"),
        (24, "255.255.255.0"),
        (32, "255.255.255.255"),
    ] {
        let part = SAID.replace("/24", &format!("/{prefix}"));
        let image = composed("mask", "alpine", &[("a", &part)]).expect("composes");
        let text = &file(&image, INTERFACES).expect("written").content;
        assert!(text.contains(&format!("netmask {netmask}\n")), "{text}");
    }
}
