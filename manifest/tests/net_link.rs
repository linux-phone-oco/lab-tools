//! The host's side of a phone's USB network, declared on its `[[host.gadget]]`: `net_name` (the interface name, by
//! the kernel's rules for one), `net_address` (the host's end, a host address with a prefix in the phone's own
//! subnet) and `net_label` (what a person is shown). Addresses here are the documentation ranges (RFC 5737).

use lpoco_manifest::Manifest;

const PHONE: &str = "[device]\ncodename = \"vendor-phone\"\n[connection]\nuser = \"u\"\naddresses = [\"192.0.2.2\"]\n";
const GADGET: &str = "[[host.gadget]]\nserial = \"example-serial\"\naccess = [\"tty\"]\n";

fn parse(head: &str, gadget: &str) -> Result<Manifest, String> {
    Manifest::parse(&format!("{head}{GADGET}{gadget}"))
}

fn refused(head: &str, gadget: &str, words: &[&str]) {
    let e = match parse(head, gadget) {
        Ok(_) => panic!("accepted: {gadget}"),
        Err(e) => e,
    };
    for w in words {
        assert!(e.contains(w), "{gadget}: the refusal lacks {w:?}: {e}");
    }
}

#[test]
fn a_link_declares_its_name_the_hosts_address_and_a_label() {
    let m = parse(
        PHONE,
        "net_name = \"phone-example\"\nnet_address = \"192.0.2.1/24\"\nnet_label = \"Phone: Vendor One (example)\"\n",
    )
    .unwrap();
    let g = &m.host.gadget[0];
    assert_eq!(g.net_name.as_deref(), Some("phone-example"));
    assert_eq!(g.net_address.as_deref(), Some("192.0.2.1/24"));
    assert_eq!(g.net_label.as_deref(), Some("Phone: Vendor One (example)"));
}

#[test]
fn a_gadget_without_them_is_read_as_before() {
    let m = parse(PHONE, "").unwrap();
    let g = &m.host.gadget[0];
    assert_eq!(
        (&g.net_name, &g.net_address, &g.net_label),
        (&None, &None, &None)
    );
}

#[test]
fn an_interface_name_the_kernel_or_a_rule_file_would_refuse_is_refused() {
    for name in [
        "a234567890123456",
        "a/b",
        "a b",
        "a\\tb",
        "a:b",
        "a%d",
        "a\\\"b",
        "",
        ".",
        "..",
        "-a",
        "caf\u{e9}",
    ] {
        refused(
            PHONE,
            &format!("net_name = \"{name}\"\n"),
            &["net_name", "host.gadget #1", "example-serial"],
        );
    }
    assert!(parse(PHONE, "net_name = \"a23456789012345\"\n").is_ok());
}

#[test]
fn one_interface_name_on_two_gadgets_is_refused() {
    let second =
        "[[host.gadget]]\nserial = \"other-serial\"\naccess = []\nnet_name = \"phone-example\"\n";
    refused(
        PHONE,
        &format!("net_name = \"phone-example\"\n{second}"),
        &["net_name", "declared twice"],
    );
}

#[test]
fn an_address_that_is_not_a_host_address_with_a_prefix_is_refused() {
    for (address, why) in [
        ("192.0.2.1", "a.b.c.d/n"),
        ("phone.example/24", "IPv4"),
        ("192.0.2.1/0", "prefix"),
        ("192.0.2.1/33", "prefix"),
        ("192.0.2.1/+24", "prefix"),
        ("192.0.2.0/24", "network"),
        ("192.0.2.255/24", "broadcast"),
        ("0.0.0.0/24", "host address"),
        ("0.0.2.1/24", "host address"),
        ("127.0.0.1/8", "host address"),
        ("240.0.0.1/24", "host address"),
        ("224.0.0.1/24", "host address"),
        ("255.255.255.255/32", "host address"),
    ] {
        refused(
            PHONE,
            &format!("net_name = \"phone-example\"\nnet_address = \"{address}\"\n"),
            &["net_address", why],
        );
    }
}

#[test]
fn the_hosts_address_lies_in_the_subnet_of_an_address_of_the_phone_and_is_not_that_address() {
    let link =
        |address: &str| format!("net_name = \"phone-example\"\nnet_address = \"{address}\"\n");
    for outside in ["198.51.100.1/24", "192.0.2.5/31", "192.0.2.1/32"] {
        refused(PHONE, &link(outside), &["net_address", "subnet"]);
    }
    refused(
        PHONE,
        &link("192.0.2.2/24"),
        &["net_address", "phone's own"],
    );
    for inside in ["192.0.2.1/30", "192.0.2.3/31", "192.0.2.254/24"] {
        assert!(parse(PHONE, &link(inside)).is_ok(), "{inside}");
    }
}

#[test]
fn any_address_the_phone_declares_counts_of_every_connection_and_its_early_shell() {
    let link = "net_name = \"phone-example\"\nnet_address = \"198.51.100.1/24\"\n";
    for more in [
        "shell_address = \"198.51.100.2\"\n",
        "[connections.other]\nuser = \"u\"\naddresses = [\"198.51.100.2\"]\n",
        "[connections.other]\nuser = \"u\"\naddresses = []\nshell_address = \"198.51.100.2\"\n",
    ] {
        let head = format!("{PHONE}{more}");
        assert!(parse(&head, link).is_ok(), "{more}");
    }
}

#[test]
fn a_phone_that_declares_no_ipv4_address_has_no_subnet_to_be_outside_of() {
    let link = "net_name = \"phone-example\"\nnet_address = \"198.51.100.1/24\"\n";
    for head in [
        "[device]\ncodename = \"vendor-phone\"\n",
        "[device]\ncodename = \"vendor-phone\"\n[connection]\nuser = \"u\"\naddresses = [\"phone.example\"]\n",
    ] {
        assert!(parse(head, link).is_ok(), "{head}");
    }
}

#[test]
fn a_label_is_a_line_a_keyfile_keeps_as_written() {
    for (label, why) in [
        ("", "empty"),
        ("   ", "empty"),
        (" a", "space"),
        ("a ", "space"),
        ("a\\nb", "control"),
        ("a\\u0007", "control"),
        ("a\\\\sb", "backslash"),
    ] {
        refused(
            PHONE,
            &format!("net_name = \"phone-example\"\nnet_label = \"{label}\"\n"),
            &["net_label", why],
        );
    }
}

#[test]
fn an_address_or_a_label_needs_the_name_of_the_link() {
    refused(
        PHONE,
        "net_address = \"192.0.2.1/24\"\n",
        &["net_address needs a net_name"],
    );
    refused(
        PHONE,
        "net_label = \"x\"\n",
        &["net_label needs a net_name"],
    );
}

#[test]
fn the_schema_carries_the_label() {
    assert!(lpoco_manifest::schema().contains("\"net_label\""));
}
