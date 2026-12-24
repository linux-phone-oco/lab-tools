//! Every value below is made up here (no captured text): the forms are those captures take - a kernel log's
//! colons, a D-Bus path's underscores, a DHCP lease's client identifier, `ip addr`'s link-local address, tcpdump's
//! ports. Values that the check must refuse are put together from parts, so that this file passes the check itself.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use text_tidy::map::{self, Start};
use text_tidy::standins::StandIns;
use text_tidy::{allow, find, luhn, Kind, Value};

fn mac(sep: &str) -> String {
    ["0a", "1b", "2c", "3d", "4e", "5f"].join(sep)
}

fn home(last: u8) -> String {
    format!("192.168.{}.{last}", 99)
}

/// An invented one: a reporting body's two digits, ones, and its check digit.
fn imei() -> String {
    let body = format!("35{}", "1".repeat(12));
    (0..10)
        .map(|c| format!("{body}{c}"))
        .find(|d| luhn(d))
        .unwrap()
}

fn serial() -> String {
    format!("ZZ{}", "9XQ7TEST01")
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
    let link = || format!("{}::81b:2cff:{}", "fd99", "fe3d:4e5f");
    let dotted = || ["0a1b", "2c3d", "4e5f"].join(".");
    let short = || ["a", "1b", "2", "3d", "4e", "f"].join(":");
    for (line, kind) in [
        (format!("wlan0: with {} now", mac(":")), Kind::Mac),
        (format!("with {} now", mac("-")), Kind::Mac),
        (format!("dev_{}/fd0", mac("_")), Kind::Mac),
        (format!("url?m={}&x", mac("%3A")), Kind::Mac),
        (format!("BD Address: {} ACL", mac(" ")), Kind::Mac),
        (format!("mac {} up", short()), Kind::Mac),
        (format!("arp {}.", dotted()), Kind::Mac),
        (format!("mac-address={}", mac("")), Kind::Mac),
        (format!("Address: {}", mac("")), Kind::Mac),
        (format!("androidboot.wifimacaddr={}", mac("")), Kind::Mac),
        (format!("[ro.boot.btmacaddr]: [{}]", mac("")), Kind::Mac),
        (format!("renamed to enx{}", mac("")), Kind::Mac),
        (format!("mac:{}", mac(":")), Kind::Mac),
        (format!("MAC-{}", mac("-")), Kind::Mac),
        (format!("\x1b[1m{}\x1b[0m", mac(":")), Kind::Mac),
        (format!("\"a\\n{}\"", mac(":")), Kind::Mac),
        (format!("up, address {}/24.", home(7)), Kind::Ipv4),
        (format!("IP {}.443 > x", home(5)), Kind::Ipv4),
        (format!("[::ffff:{}]:22", home(5)), Kind::Ipv4),
        (format!("ip {}.{}", "192.168", "099.007"), Kind::Ipv4),
        (
            // a range given back by its protocol (6to4's anycast): no subscriber's
            format!("from {}.{} port", "192.88", "99.12"),
            Kind::Ipv4Public,
        ),
        (format!("ssh -v {} now", home(9)), Kind::Ipv4),
        (format!("nc -v {} 22", home(9)), Kind::Ipv4),
        (format!("ANDROID_SERIAL={} adb", serial()), Kind::Serial),
        (format!("PHONE_SERIAL={}", serial()), Kind::Serial),
        (format!("Serial\t\t: {}", serial()), Kind::Serial),
        (format!("serial-number = {}", serial()), Kind::Serial),
        (format!("{{\"serial\": \"{}\"}}", serial()), Kind::Serial),
        (
            format!("inet6 {}::81b:2cff:{}/64", "fe80", "fe3d:4e5f"),
            Kind::Ipv6,
        ),
        (format!("inet6:{}", link()), Kind::Ipv6),
        (format!("IP6 {}.443 > x", link()), Kind::Ipv6),
        (format!("addr {}::7: up", "fd12:3456"), Kind::Ipv6),
        (format!("\"imei\":\"{}\"", imei()), Kind::Imei),
        (format!("androidboot.serialno={}", serial()), Kind::Serial),
        (format!("usb 3-1: SerialNumber: {}", serial()), Kind::Serial),
        (format!("  iSerial     3 {}", serial()), Kind::Serial),
        (format!("serial = \"{}\"", serial()), Kind::Serial),
        (format!("E: ID_SERIAL_SHORT={}", serial()), Kind::Serial),
    ] {
        assert_eq!(refused(&line), [kind], "{line:?}");
    }
    assert_eq!(
        refused(&format!("10 {} x * 01:{}", mac(":"), mac(":"))),
        [Kind::Mac, Kind::Mac]
    );
}

#[test]
fn what_says_nothing_of_a_place_passes() {
    for line in [
        "00:00:5e:00:53:01 02:00:5e:53:00:01 52:54:00:12:34:56 ff:ff:ff:ff:ff:ff 00:00:00:00:00:00 02:42:ac:10:2b:01",
        "192.0.2.1 198.51.100.7 198.18.0.1 127.0.0.1 172.16.42.1 172.16.44.255 255.255.255.0 8.8.8.8 1.1.1.1",
        "megasas: 07.734.00.00-rc1 oid 1.3.6.1.4.1 firmware 10.4.1.223 version: 10.0.0.7 v10.1.2.3 rom_ver 1.02.0.100",
        "SHA256 aa:bb:cc:dd:ee:ff:aa:bb:cc:dd:ee:ff 12:34:56 std::io::Error dead::beef Foo::add 1:2:3:4:5:6",
        "2001:db8::1 fe80::1 fe80::5054:ff:fe12:3456 ::1 01:80:c2:00:00:0e",
        "snap_24_12_26_10_30_00.log at 24-12-26-10-30-00, dump 75 66 73 68 63 00",
        "max_idle_ns: 100000000000009 ns, 000000000000000, 17:14.015777652",
        "10.0.0.0/8 172.16.0.0/12 192.168.0.0/16 fc00::/7 2000::/3 169.254.169.254 10.0.2.15",
        "serial: desired_rate serialno: Option SerialNumber: walleye-first-boot serialno=REDACTED SerialNumber=3",
    ] {
        assert!(refused(line).is_empty(), "{line}");
    }
    assert!(
        refused(&format!("+{}", imei())).is_empty(),
        "a telephone number"
    );
}

#[test]
fn a_long_line_is_read_once() {
    let line = "key:ab ".repeat(100_000) + &format!("{}::1 ", "fd99").repeat(20_000);
    let began = std::time::Instant::now();
    assert_eq!(find(&line).len(), 20_000);
    assert!(began.elapsed().as_secs() < 20, "{:?}", began.elapsed());
}

#[test]
fn a_value_prints_its_kind_only() {
    let line = format!("{} {}", mac(":"), home(1));
    let printed = format!("{:?}", find(&line));
    assert!(
        !printed.contains("0a") && !printed.contains("99"),
        "{printed}"
    );
    let mut map = StandIns::default();
    masked(&mut map, &line);
    assert_eq!(format!("{map:?}"), "StandIns(2 values, 0 names)");
}

fn masked(map: &mut StandIns, text: &str) -> String {
    let bytes = map.mask(text.as_bytes(), &HashSet::new(), &allow::Public::default());
    String::from_utf8(bytes.unwrap()).unwrap()
}

#[test]
fn a_declared_public_value_passes_everywhere_and_is_never_masked() {
    let dir = scratch("public");
    let repo = repository(&dir);
    let other = format!("YY{}", "4WK2TEST77");
    let device = format!("[fastboot]\nserial = \"{}\"\nslots = 2\n", serial());
    let tool = format!("phone=serialno:{}\n", serial());
    let capture = format!(
        "androidboot.serialno={} androidboot.serialno={other}\n",
        serial().to_lowercase()
    );
    let declare = |line: &str| std::fs::write(repo.join(allow::FILE), line).unwrap();
    std::fs::write(repo.join("device.toml"), &device).unwrap();
    std::fs::write(repo.join("tool.sh"), &tool).unwrap();
    std::fs::write(repo.join("capture.txt"), &capture).unwrap();
    declare("public serial device.toml fastboot.serial  # the tools name the phone by it\n");
    git(&repo, &["add", "."]);
    let (code, said) = tidy(&repo, &["check"]);
    assert_eq!(code, 1, "{said}");
    assert!(said.contains("capture.txt:1: serial"), "{said}");
    assert!(
        said.contains(" 1 values") && !said.contains("tool.sh") && !said.contains("device.toml:"),
        "{said}"
    );
    assert!(
        said.contains("public serial declared at device.toml fastboot.serial"),
        "{said}"
    );
    holds_no_value(&said);

    let map = dir.join("map");
    let at = map.to_str().unwrap();
    let (code, said) = tidy(&repo, &["mask", "--map", at, "--new-map"]);
    assert_eq!(code, 0, "{said}");
    let read = |name: &str| std::fs::read_to_string(repo.join(name)).unwrap();
    assert_eq!(read("device.toml"), device);
    assert_eq!(read("tool.sh"), tool);
    assert_eq!(read("capture.txt"), capture.replace(&other, "STANDIN0001"));
    assert_eq!(tidy(&repo, &["check"]).0, 0);

    for (line, why) in [
        (
            "public serial gone.toml fastboot.serial  # x\n",
            "the declaring file",
        ),
        (
            "public serial device.toml fastboot.name  # x\n",
            "no text at that key",
        ),
        (
            "public serial device.toml fastboot.slots  # x\n",
            "no text at that key",
        ),
        (
            "public serial ../device.toml fastboot.serial  # x\n",
            "inside the repository",
        ),
        (
            "public hardware-address device.toml fastboot.serial  # x\n",
            "only a serial can be public",
        ),
        (
            "public serial untracked.toml fastboot.serial  # x\n",
            "not a tracked regular file",
        ),
        (
            "public serial device.toml  # x\n",
            "not public KIND FILE KEY",
        ),
    ] {
        std::fs::write(repo.join("untracked.toml"), &device).unwrap();
        declare(line);
        for args in [&["check"][..], &["mask", "--map", at]] {
            let (code, said) = tidy(&repo, args);
            assert!(code == 2 && said.contains(why), "{line} {why}: {said}");
            holds_no_value(&said);
        }
    }
}

#[test]
fn a_saved_map_is_read_back_for_every_kind() {
    let dir = scratch("kinds");
    let at = dir.join("map");
    let values = [
        Value::Mac([0x0a, 0x1b, 0x2c, 0x3d, 0x4e, 0x5f]),
        Value::Ipv4([192, 168, 99, 7].into()),
        Value::Ipv4([192, 88, 99, 12].into()),
        Value::Ipv6(
            format!("{}::81b:2cff:{}", "fd99", "fe3d:4e5f")
                .parse()
                .unwrap(),
        ),
        Value::Ipv6(format!("{}::7", "fd98").parse().unwrap()),
        Value::Imei(imei()),
        Value::Serial(serial()),
    ];
    let give = |map: &mut StandIns| {
        values
            .iter()
            .map(|v| map.stand_in(v))
            .collect::<Result<Vec<_>, _>>()
    };
    let given = map::locked(&at, Start::New, give).unwrap();
    let again = map::locked(&at, Start::Existing, give).unwrap();
    assert!(given == again);
    let text = std::fs::read_to_string(&at).unwrap() + "name\tmyhost\tlabhost\n";
    assert_eq!(StandIns::parse(&text).unwrap().text(), text);
    for kind in Kind::ALL {
        assert!(text.contains(&format!("\n{}\t", kind.word())), "{kind:?}");
    }
}

#[test]
fn a_known_serial_is_masked_wherever_it_stands_and_in_either_case() {
    let dir = scratch("bare");
    let repo = repository(&dir);
    let lower = serial().to_lowercase();
    std::fs::write(repo.join("a.txt"), format!("serialno={}\n", serial())).unwrap();
    std::fs::write(
        repo.join("b.txt"),
        format!(
            "adb -s {lower} shell\n/dev/disk/by-id/usb-Phone_{}-if00\n",
            serial()
        ),
    )
    .unwrap();
    git(&repo, &["add", "."]);
    let map = dir.join("map");
    let (code, said) = tidy(
        &repo,
        &["mask", "--map", map.to_str().unwrap(), "--new-map"],
    );
    assert_eq!(code, 0, "{said}");
    assert_eq!(
        std::fs::read_to_string(repo.join("b.txt")).unwrap(),
        "adb -s STANDIN0001 shell\n/dev/disk/by-id/usb-Phone_STANDIN0001-if00\n"
    );
    let mut known = StandIns::default();
    let upper = known.stand_in(&Value::Serial(serial())).unwrap();
    assert!(known.stand_in(&Value::Serial(lower)).unwrap() == upper);
}

#[test]
fn the_library_refuses_utf16_and_a_map_others_may_read() {
    let utf16: Vec<u8> = [0xff, 0xfe, b'a', 0].into();
    let mask = StandIns::default().mask(&utf16, &HashSet::new(), &allow::Public::default());
    assert!(mask.is_err());
    let dir = scratch("modes");
    let at = dir.join("map");
    map::locked(&at, Start::New, |_| Ok(())).unwrap();
    assert!(map::read(&at).unwrap().is_some());
    use std::os::unix::fs::PermissionsExt as _;
    std::fs::set_permissions(&at, std::fs::Permissions::from_mode(0o640)).unwrap();
    assert!(map::read(&at).is_err());
    assert!(map::locked(&at, Start::Existing, |_| Ok(())).is_err());
    let inside = repository(&dir).join("map");
    std::fs::write(&inside, "name\tmyhost\tlabhost\n").unwrap();
    std::fs::set_permissions(&inside, std::fs::Permissions::from_mode(0o600)).unwrap();
    assert!(map::read(&inside).is_err());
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
    let dotted = ["0a1b", "2c3d", "4e5f"].join(".");
    assert_eq!(
        masked(
            &mut again,
            &format!("{} {dotted} {} at {}/24", mac(""), mac("%3A"), home(1))
        ),
        "00005e005301 0000.5e00.5301 00%3A00%3A5E%3A00%3A53%3A01 at 192.0.2.1/24"
    );
    assert!(refused(&first).is_empty());
}

#[test]
fn each_prefix_of_one_interface_has_its_own_stand_in() {
    let mut map = StandIns::default();
    let at = |prefix: &str| format!("{prefix}::81b:2cff:{}", "fe3d:4e5f");
    let line = format!("{} {} {}", at("fe80"), at("fd99"), at("fd98"));
    assert_eq!(
        masked(&mut map, &line),
        "2001:db8:0:1:200:5eff:fe00:5301 2001:db8:0:2:200:5eff:fe00:5301 2001:db8:0:3:200:5eff:fe00:5301"
    );
}

#[test]
fn stand_ins_go_on_past_the_documentation_ranges_and_given_ones_stay() {
    let mut map = StandIns::default();
    let macs: Vec<Value> = (0..300u16)
        .map(|n| {
            let [high, low] = n.to_be_bytes();
            Value::Mac([0x0a, 0x1b, 0x2c, 0x3d, high, low])
        })
        .collect();
    let given: Vec<Value> = macs.iter().map(|m| map.stand_in(m).unwrap()).collect();
    assert!(given.iter().all(Value::is_harmless));
    assert_eq!(given.iter().collect::<HashSet<_>>().len(), 300);
    for n in 0..600u16 {
        let [high, low] = n.to_be_bytes();
        let s = map
            .stand_in(&Value::Ipv4([10, 9, high, low].into()))
            .unwrap();
        assert!(s.is_harmless());
    }
    let mut again = StandIns::parse(&map.text()).unwrap();
    assert!(macs
        .iter()
        .zip(&given)
        .all(|(m, s)| &again.stand_in(m).unwrap() == s));
}

#[test]
fn names_are_replaced_as_whole_words_in_any_case() {
    let mut map = StandIns::parse("name\tmyhost\tlabhost\nname\tCafé\tplace\n").unwrap();
    assert_eq!(
        masked(&mut map, "me@MyHost: myhostname MYHOST. at Café – ô"),
        "me@labhost: myhostname LABHOST. at place – ô"
    );
    assert!(StandIns::parse("name\t\tlabhost\n").is_err());
}

#[test]
fn an_exception_is_a_path_a_kind_and_a_count_with_a_reason() {
    for bad in [
        "hardware-address 1 a.txt",
        "hardware-address 1 a.txt  #  ",
        "hardware-address 0 a.txt  # why",
        "no-kind 1 a.txt  # why",
        "hardware-address 1  # why",
        "hardware-address 1 a  # why\nhardware-address 2 a  # why",
    ] {
        assert!(allow::parse(bad).is_err(), "{bad}");
    }
    let (good, _) = allow::parse("# about\nserial 2 a b.txt  # why\n").unwrap();
    assert_eq!(good[&("a b.txt".into(), Kind::Serial)], 2);
}

/// A folder of the test's own, outside every git work tree.
fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("text-tidy-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn repository(dir: &Path) -> PathBuf {
    let repo = dir.join("repo");
    std::fs::create_dir_all(&repo).unwrap();
    git(&repo, &["init", "-q"]);
    repo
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

fn tidy(repo: &Path, args: &[&str]) -> (i32, String) {
    let Output {
        status,
        stdout,
        stderr,
    } = Command::new(env!("CARGO_BIN_EXE_text-tidy"))
        .args(args)
        .current_dir(repo)
        .env_remove("TEXT_TIDY_MAP")
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&stdout).into_owned() + &String::from_utf8_lossy(&stderr);
    (status.code().unwrap(), said)
}

fn holds_no_value(said: &str) {
    for value in [mac(":"), mac("-"), mac(""), home(5), imei(), serial()] {
        assert!(!said.contains(&value), "{said}");
    }
}

#[test]
fn check_names_file_line_and_kind_and_no_value_then_passes_after_mask() {
    let dir = scratch("flow");
    let repo = repository(&dir);
    let mut bytes = format!("first\nat {} and {}\r\n", mac(":"), home(5)).into_bytes();
    bytes.push(0xf0);
    std::fs::create_dir(repo.join("sub")).unwrap();
    std::fs::write(repo.join("sub/log.txt"), &bytes).unwrap();
    std::fs::write(repo.join("kept.sh"), format!("tap {}\n", mac(":"))).unwrap();
    std::fs::write(
        repo.join(allow::FILE),
        "hardware-address 1 kept.sh  # a made-up tap\n",
    )
    .unwrap();
    git(&repo, &["add", "."]);
    // asked from a folder inside, the whole repository is read
    let (code, said) = tidy(&repo.join("sub"), &["check"]);
    assert_eq!(code, 1, "{said}");
    assert!(said.contains("sub/log.txt:2: hardware-address"), "{said}");
    assert!(said.contains("sub/log.txt:2: private-ipv4"), "{said}");
    assert!(!said.contains("kept.sh"), "{said}");
    holds_no_value(&said);

    let map = dir.join("map");
    let at = map.to_str().unwrap();
    let (code, said) = tidy(&repo, &["mask", "--map", at]);
    assert_eq!(code, 2, "a wrong path starts no map: {said}");
    let (code, said) = tidy(&repo, &["mask", "--map", at, "--new-map"]);
    assert_eq!(code, 0, "{said}");
    holds_no_value(&said);
    let kept = std::fs::read(repo.join("sub/log.txt")).unwrap();
    assert_eq!(kept, b"first\nat 00:00:5e:00:53:01 and 192.0.2.5\r\n\xf0");
    assert!(std::fs::read_to_string(repo.join("kept.sh"))
        .unwrap()
        .contains(&mac(":")));
    assert_eq!(tidy(&repo, &["check"]).0, 0);
    use std::os::unix::fs::PermissionsExt as _;
    assert_eq!(
        std::fs::metadata(&map).unwrap().permissions().mode() & 0o777,
        0o600
    );

    // one more than excused is refused and not masked over; one fewer is a stale exception
    std::fs::write(
        repo.join("kept.sh"),
        format!("tap {}\ntap {}\n", mac(":"), mac("-")),
    )
    .unwrap();
    let (code, said) = tidy(&repo, &["check"]);
    assert!(code == 1 && said.contains("1 excused, 2 found"), "{said}");
    assert_eq!(tidy(&repo, &["mask", "--map", at]).0, 1);
    std::fs::write(repo.join("kept.sh"), "tap\n").unwrap();
    let (code, said) = tidy(&repo, &["check"]);
    assert!(code == 1 && said.contains("and none is there"), "{said}");
}

#[test]
fn what_cannot_be_rewritten_fails_the_mask_and_names_are_covered() {
    let dir = scratch("cannot");
    let repo = repository(&dir);
    let utf16: Vec<u8> = [0xff, 0xfe]
        .into_iter()
        .chain(
            format!("at {}\n", home(5))
                .encode_utf16()
                .flat_map(u16::to_le_bytes),
        )
        .collect();
    std::fs::write(repo.join("wide.txt"), &utf16).unwrap();
    std::fs::write(repo.join("nul.bin"), format!("\0{}\n", mac(":"))).unwrap();
    std::os::unix::fs::symlink(format!("/srv/{}", home(5)), repo.join("link")).unwrap();
    std::fs::write(repo.join(format!("dump-{}.txt", mac("-"))), "x\n").unwrap();
    git(&repo, &["add", "."]);
    let (code, said) = tidy(&repo, &["check"]);
    assert_eq!(code, 1, "{said}");
    for line in [
        "wide.txt:1: private-ipv4",
        "nul.bin:1: hardware-address",
        "link:1: private-ipv4",
        "dump-***.txt:0: hardware-address in the file's name",
    ] {
        assert!(said.contains(line), "{line}: {said}");
    }
    holds_no_value(&said);
    let map = dir.join("map");
    let (code, said) = tidy(
        &repo,
        &["mask", "--map", map.to_str().unwrap(), "--new-map"],
    );
    assert_eq!(code, 1, "{said}");
    for why in [
        "it is UTF-16",
        "it holds NUL bytes",
        "it is a link",
        "in the name",
    ] {
        assert!(said.contains(why), "{why}: {said}");
    }
    holds_no_value(&said);
    assert_eq!(std::fs::read(repo.join("wide.txt")).unwrap(), utf16);
}

#[test]
fn what_cannot_be_done_ends_2() {
    let dir = scratch("two");
    let repo = repository(&dir);
    let map = dir.join("map");
    let at = map.to_str().unwrap();
    for args in [
        &["check", "--no-such"][..],
        &["check", "more"],
        &["clean"],
        &[],
        &["mask"],
    ] {
        assert_eq!(tidy(&repo, args).0, 2, "{args:?}");
    }
    assert_eq!(tidy(&dir, &["check"]).0, 2, "no repository");
    std::fs::write(&map, "").unwrap();
    assert_eq!(tidy(&repo, &["mask", "--map", at]).0, 2, "an empty map");
    std::fs::remove_file(&map).unwrap();
    std::fs::create_dir(&map).unwrap();
    assert_eq!(
        tidy(&repo, &["mask", "--map", at]).0,
        2,
        "an unreadable map"
    );
    assert_eq!(
        tidy(&repo, &["check", "--map", at]).0,
        2,
        "an unreadable map"
    );
    // inside any work tree, this one or another, no map is kept
    let other = repository(&dir.join("other"));
    let inside = other.join("map");
    let (code, said) = tidy(
        &repo,
        &["mask", "--map", inside.to_str().unwrap(), "--new-map"],
    );
    assert!(code == 2 && said.contains("work tree"), "{said}");
}

#[test]
fn check_refuses_the_maps_names_when_the_map_is_there() {
    let dir = scratch("names");
    let repo = repository(&dir);
    std::fs::write(repo.join("a.txt"), "on myhost\n").unwrap();
    git(&repo, &["add", "."]);
    let map = dir.join("map");
    let at = map.to_str().unwrap();
    assert_eq!(tidy(&repo, &["check", "--map", at]).0, 0, "no map: CI");
    std::fs::write(&map, "name\tmyhost\tlabhost\n").unwrap();
    use std::os::unix::fs::PermissionsExt as _;
    std::fs::set_permissions(&map, std::fs::Permissions::from_mode(0o600)).unwrap();
    let (code, said) = tidy(&repo, &["check", "--map", at]);
    assert!(code == 1 && said.contains("a.txt:1: name"), "{said}");
    assert!(!said.contains("myhost"), "{said}");
    assert_eq!(tidy(&repo, &["mask", "--map", at]).0, 0);
    assert_eq!(tidy(&repo, &["check", "--map", at]).0, 0);
}

#[test]
fn holders_of_one_map_lose_no_entry() {
    let dir = scratch("together");
    let at = dir.join("map");
    map::locked(&at, Start::New, |_| Ok(())).unwrap();
    std::thread::scope(|s| {
        for n in 0..8u8 {
            let at = &at;
            s.spawn(move || {
                for m in 0..8u8 {
                    map::locked(at, Start::Existing, |map| {
                        map.stand_in(&Value::Mac([0x0a, 0x1b, 0x2c, 0x3d, n, m]))
                    })
                    .unwrap();
                }
            });
        }
    });
    let text = std::fs::read_to_string(&at).unwrap();
    assert_eq!(text.lines().count(), 1 + 64);
    let stand_ins: HashSet<&str> = text.lines().filter_map(|l| l.split('\t').nth(2)).collect();
    assert_eq!(stand_ins.len(), 64);
}
