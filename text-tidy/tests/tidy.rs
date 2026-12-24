//! Every value below is made up here (no captured text): the forms are those the labs' captures take - a kernel
//! log's colons, a D-Bus path's underscores, a DHCP lease's client identifier, `ip addr`'s link-local address.
//! Values that the check must refuse are put together from parts, so that this file passes the check itself.

use std::collections::HashSet;
use std::path::Path;
use std::process::Command;

use text_tidy::standins::StandIns;
use text_tidy::{allow, find, luhn, Kind};

fn mac(sep: &str) -> String {
    ["0a", "1b", "2c", "3d", "4e", "5f"].join(sep)
}

fn home(last: u8) -> String {
    format!("192.168.{}.{last}", 99)
}

fn imei() -> String {
    format!("{}{}", "3569380356", "43809")
}

fn refused(line: &str) -> Vec<Kind> {
    find(line)
        .into_iter()
        .filter(|f| !f.value.is_harmless())
        .map(|f| f.value.kind())
        .collect()
}

#[test]
fn each_written_form_is_found() {
    for sep in [":", "-", "_"] {
        assert_eq!(
            refused(&format!("wlan0: with {} now", mac(sep))),
            [Kind::Mac],
            "{sep}"
        );
    }
    assert_eq!(refused(&format!("dev_{}/fd0", mac("_"))), [Kind::Mac]);
    assert_eq!(
        refused(&format!("10 {} x * 01:{}", mac(":"), mac(":"))),
        [Kind::Mac, Kind::Mac]
    );
    assert_eq!(
        refused(&format!("BD Address: {} ACL", mac(":").to_uppercase())),
        [Kind::Mac]
    );
    assert_eq!(refused(&format!("bdaddr={}", mac(""))), [Kind::Mac]);
    assert_eq!(
        refused(&format!("wlan0 up, address {}/24.", home(7))),
        [Kind::Ipv4]
    );
    assert_eq!(
        refused(&format!(
            "inet6 {}::81b:2cff:{}/64 scope link",
            "fe80", "fe3d:4e5f"
        )),
        [Kind::Ipv6]
    );
    assert_eq!(
        refused(&format!("addr {}::7: up", "fd12:3456")),
        [Kind::Ipv6]
    );
    assert_eq!(refused(&format!("\"imei\":\"{}\"", imei())), [Kind::Imei]);
}

#[test]
fn what_says_nothing_of_a_place_passes() {
    for line in [
        "00:00:5e:00:53:01 52:54:00:12:34:56 ff:ff:ff:ff:ff:ff 00:00:00:00:00:00",
        "192.0.2.1 198.51.100.7 127.0.0.1 172.16.42.1 172.16.44.255 255.255.255.0 8.8.8.8",
        "megasas: 07.734.00.00-rc1 version 1.02.0.100 oid 1.3.6.1.4.1",
        "SHA256 aa:bb:cc:dd:ee:ff:aa:bb:cc:dd:ee:ff 12:34:56 std::io::Error dead::beef",
        "2001:db8::1 fe80::1 fe80::5054:ff:fe12:3456 ::1",
        "max_idle_ns: 1911260446275000 ns, 000000000000000, 17:14.015777652",
    ] {
        assert!(refused(line).is_empty(), "{line}");
    }
    assert!(luhn(&imei()));
    assert!(
        refused(&format!("+{}", imei())).is_empty(),
        "a telephone number"
    );
}

#[test]
fn the_same_value_has_the_same_stand_in_in_every_form() {
    let mut map = StandIns::default();
    let first = masked(
        &mut map,
        &format!("{} {} gw {}\n", mac(":"), mac("-").to_uppercase(), home(1)),
    );
    assert_eq!(first, "00:00:5e:00:53:01 00-00-5E-00-53-01 gw 192.0.2.1\n");
    let mut again = StandIns::parse(&map.text()).unwrap();
    assert_eq!(
        masked(&mut again, &format!("serial {} at {}/24", mac(""), home(1))),
        "serial 00005e005301 at 192.0.2.1/24"
    );
    assert!(refused(&first).is_empty());
}

fn masked(map: &mut StandIns, text: &str) -> String {
    String::from_utf8(map.mask(text.as_bytes(), &HashSet::new()).unwrap()).unwrap()
}

#[test]
fn a_value_glued_to_what_stands_before_it_is_found() {
    let link = || format!("{}::81b:2cff:{}", "fd99", "fe3d:4e5f");
    for (line, kind) in [
        (format!("mac:{}", mac(":")), Kind::Mac),
        (format!("MAC-{}", mac("-")), Kind::Mac),
        (format!("\x1b[1m{}\x1b[0m", mac(":")), Kind::Mac),
        (format!("\"a\\n{}\"", mac(":")), Kind::Mac),
        (format!("androidboot.wifimacaddr={}", mac("")), Kind::Mac),
        (format!("[ro.boot.btmacaddr]: [{}]", mac("")), Kind::Mac),
        (format!("renamed to enx{}", mac("")), Kind::Mac),
        (format!("inet6:{}", link()), Kind::Ipv6),
        (format!("[::ffff:{}]:22", home(5)), Kind::Ipv4),
        (format!("IP {}.443 > x", home(5)), Kind::Ipv4),
    ] {
        assert_eq!(refused(&line), [kind], "{line:?}");
    }
    for line in [
        "10.0.0.0/8 172.16.0.0/12 192.168.0.0/16 fc00::/7 2000::/3 169.254.169.254 10.0.2.15",
        "oid 1.3.10.1.2.3.4 std::io Foo::add 01:80:c2:00:00:0e",
    ] {
        assert!(refused(line).is_empty(), "{line}");
    }
}

#[test]
fn a_map_with_an_empty_field_is_refused() {
    assert!(StandIns::parse("name\t\tlabhost\n").is_err());
}

#[test]
fn a_name_beyond_ascii_and_the_bytes_around_it_are_kept_right() {
    let mut map = StandIns::parse("name\tCafé\tplace\n").unwrap();
    assert_eq!(masked(&mut map, "at Café – ô"), "at place – ô");
}

#[test]
fn a_link_local_address_follows_its_hardware_address() {
    let mut map = StandIns::default();
    let line = format!("{} {}::81b:2cff:{}", mac(":"), "fe80", "fe3d:4e5f");
    assert_eq!(
        masked(&mut map, &line),
        "00:00:5e:00:53:01 2001:db8:0:1:200:5eff:fe00:5301"
    );
}

#[test]
fn names_are_replaced_as_whole_words() {
    let mut map = StandIns::parse("name\tmyhost\tlabhost\n").unwrap();
    assert_eq!(
        masked(&mut map, "me@myhost: myhostname myhost."),
        "me@labhost: myhostname labhost."
    );
}

#[test]
fn an_allowed_value_needs_a_reason() {
    assert!(allow::parse(&home(1)).is_err());
    assert!(allow::parse(&format!("{}  #  ", home(1))).is_err());
    assert_eq!(
        allow::parse(&format!("# about\n{}  # a guide's example\n", home(1)))
            .unwrap()
            .len(),
        1
    );
}

fn git(repo: &Path, args: &[&str]) {
    assert!(Command::new("git")
        .arg("-C")
        .arg(repo)
        .args(args)
        .status()
        .unwrap()
        .success());
}

#[test]
fn check_names_file_line_and_kind_and_no_value_then_passes_after_mask() {
    let repo = Path::new(env!("CARGO_TARGET_TMPDIR")).join("tidy-repo");
    let _ = std::fs::remove_dir_all(&repo);
    std::fs::create_dir_all(&repo).unwrap();
    git(&repo, &["init", "-q"]);
    let mut bytes = format!("first\nat {} and {}\r\n", mac(":"), home(5)).into_bytes();
    bytes.push(0xf0);
    std::fs::write(repo.join("log.txt"), &bytes).unwrap();
    git(&repo, &["add", "."]);
    let tidy = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_text-tidy"))
            .args(args)
            .arg("--repo")
            .arg(&repo)
            .output()
            .unwrap()
    };
    let checked = tidy(&["check"]);
    let said = String::from_utf8(checked.stdout).unwrap();
    assert_eq!(checked.status.code(), Some(1), "{said}");
    assert!(said.contains("log.txt:2: hardware-address"), "{said}");
    assert!(said.contains("log.txt:2: private-ipv4"), "{said}");
    assert!(
        !said.contains(&mac(":")) && !said.contains(&home(5)),
        "{said}"
    );
    let inside = repo.join("map");
    assert!(!tidy(&["mask", "--map", inside.to_str().unwrap()])
        .status
        .success());
    let map = Path::new(env!("CARGO_TARGET_TMPDIR")).join("tidy-map");
    let _ = std::fs::remove_file(&map);
    assert!(tidy(&["mask", "--map", map.to_str().unwrap()])
        .status
        .success());
    let kept = std::fs::read(repo.join("log.txt")).unwrap();
    assert_eq!(kept, b"first\nat 00:00:5e:00:53:01 and 192.0.2.5\r\n\xf0");
    assert!(tidy(&["check"]).status.success());
    use std::os::unix::fs::PermissionsExt as _;
    assert_eq!(
        std::fs::metadata(&map).unwrap().permissions().mode() & 0o777,
        0o600
    );
}
