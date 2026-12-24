//! What tracked text may not hold, and the stand-in for each: one finder, used by the check (which refuses) and by
//! the mask (which replaces), so the two can never disagree about what a value is.

use std::net::{Ipv4Addr, Ipv6Addr};
use std::sync::OnceLock;

use regex::Regex;

pub mod allow;
pub mod standins;

/// The kinds found.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    Mac,
    Ipv4,
    Ipv6,
    Imei,
}

impl Kind {
    pub fn word(self) -> &'static str {
        match self {
            Kind::Mac => "hardware-address",
            Kind::Ipv4 => "private-ipv4",
            Kind::Ipv6 => "ipv6",
            Kind::Imei => "imei",
        }
    }
}

/// A value, whatever its written form.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Value {
    Mac([u8; 6]),
    Ipv4(Ipv4Addr),
    Ipv6(Ipv6Addr),
    Imei(String),
}

impl Value {
    pub fn kind(&self) -> Kind {
        match self {
            Value::Mac(_) => Kind::Mac,
            Value::Ipv4(_) => Kind::Ipv4,
            Value::Ipv6(_) => Kind::Ipv6,
            Value::Imei(_) => Kind::Imei,
        }
    }

    /// A value that says nothing about a place or a device: the documentation ranges, what virtual machines and
    /// protocols fix, and the lab's own USB network (172.16.40.0 to 172.16.49.255).
    pub fn is_harmless(&self) -> bool {
        match self {
            Value::Mac(m) => mac_is_harmless(*m),
            Value::Ipv4(a) => !ipv4_is_private(*a),
            Value::Ipv6(a) => ipv6_is_harmless(*a),
            // an unallocated type code, what the stand-ins use, and the all-one-digit fillers
            Value::Imei(d) => {
                d.starts_with("00000000") || d.bytes().all(|b| Some(b) == d.bytes().next())
            }
        }
    }
}

fn mac_is_harmless(m: [u8; 6]) -> bool {
    matches!(m, [0x00, 0x00, 0x5e, 0x00, 0x53, _]) // documentation, RFC 7042
        || matches!(m, [0x52, 0x54, 0x00, ..]) // QEMU's
        || matches!(m, [0x01, 0x00, 0x5e, ..] | [0x01, 0x80, 0xc2, ..] | [0x33, 0x33, ..]) // multicast
        || m == [0; 6]
        || m == [0xff; 6]
}

fn ipv4_is_private(a: Ipv4Addr) -> bool {
    let [o0, o1, o2, _] = a.octets();
    let lab = o0 == 172 && o1 == 16 && (40..=49).contains(&o2);
    let carrier = o0 == 100 && (64..128).contains(&o1);
    // a whole range's own name (10.0.0.0/8) and what software fixes (cloud metadata, QEMU's user network, Docker's and
    // libvirt's bridges) say nothing of a place
    let fixed = matches!(
        a.octets(),
        [10, 0, 0, 0]
            | [172, 16, 0, 0]
            | [192, 168, 0, 0]
            | [169, 254, 0, 0]
            | [100, 64, 0, 0]
            | [169, 254, 169, 254]
            | [10, 0, 2, 2]
            | [10, 0, 2, 15]
            | [172, 17, 0, 1]
            | [192, 168, 122, 1]
    );
    (a.is_private() || a.is_link_local() || carrier) && !lab && !fixed
}

/// The hardware address an IPv6 interface identifier was made from (modified EUI-64), when it was.
pub fn mac_of(a: Ipv6Addr) -> Option<[u8; 6]> {
    let o = a.octets();
    (o[11] == 0xff && o[12] == 0xfe).then(|| [o[8] ^ 2, o[9], o[10], o[13], o[14], o[15]])
}

fn ipv6_is_harmless(a: Ipv6Addr) -> bool {
    let first = a.segments()[0];
    let range =
        a.segments()[1..].iter().all(|&s| s == 0) && matches!(first, 0xfc00 | 0xfd00 | 0x2000);
    if range || (first == 0x2001 && a.segments()[1] == 0x0db8) {
        return true;
    }
    match mac_of(a) {
        Some(m) => mac_is_harmless(m),
        // without a hardware address in it: a home's own (unique local) and routed (global) addresses are refused
        None => first & 0xfe00 != 0xfc00 && first & 0xe000 != 0x2000,
    }
}

/// One value in one line, at its byte range.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    pub start: usize,
    pub end: usize,
    pub value: Value,
}

struct Patterns {
    mac_runs: [Regex; 3],
    mac_bare: [Regex; 2],
    ipv4: Regex,
    ipv6: Regex,
    digits: Regex,
}

fn patterns() -> &'static Patterns {
    static P: OnceLock<Patterns> = OnceLock::new();
    P.get_or_init(|| {
        let re = |s: &str| Regex::new(s).expect("a fixed pattern");
        let run = |sep: &str| re(&format!("[0-9A-Fa-f]{{2}}(?:{sep}[0-9A-Fa-f]{{2}}){{5,}}"));
        Patterns {
            mac_runs: [run(":"), run("-"), run("_")],
            mac_bare: [
                // a key that names it, as `wifimacaddr=` or `[ro.boot.btmacaddr]: [..]`
                re(
                    r#"(?i)(?:mac(?:_?addr(?:ess)?)?|bssid|bdaddr|hwaddr)["'\]]{0,2}[ =:]+["'\[]?([0-9a-f]{12})"#,
                ),
                // systemd's interface names
                re(r"(?:enx|wlx)([0-9a-f]{12})"),
            ],
            ipv4: re(r"[0-9]{1,3}(?:\.[0-9]{1,3}){3}"),
            ipv6: re(r"[0-9A-Fa-f]{0,4}(?::[0-9A-Fa-f]{0,4}){2,7}"),
            digits: re(r"[0-9]+"),
        }
    })
}

/// The values a line holds, harmless ones too, in the order they stand.
pub fn find(line: &str) -> Vec<Found> {
    let mut found = Vec::new();
    macs(line, &mut found);
    ipv4s(line, &mut found);
    ipv6s(line, &mut found);
    imeis(line, &mut found);
    found.sort_by_key(|f| (f.start, f.end));
    let mut end = 0;
    found.retain(|f| {
        let free = f.start >= end;
        if free {
            end = f.end;
        }
        free
    });
    found
}

fn before(line: &str, at: usize) -> Option<char> {
    line[..at].chars().next_back()
}

fn after(line: &str, at: usize) -> Option<char> {
    line[at..].chars().next()
}

fn word(c: Option<char>) -> bool {
    c.is_some_and(|c| c.is_ascii_alphanumeric())
}

/// Whether what starts at `at` is the tail of a word. A colour sequence's last letter and a written `\n`, `\t` or
/// `\r` end no word.
fn inside_word(line: &str, at: usize) -> bool {
    let head = &line[..at];
    if !word(head.chars().next_back()) {
        return false;
    }
    let escaped = ["\\n", "\\t", "\\r"].iter().any(|e| head.ends_with(e));
    let coloured = head.rfind("\x1b[").is_some_and(|i| {
        let body = &head.as_bytes()[i + 2..];
        body.split_last().is_some_and(|(last, params)| {
            last.is_ascii_alphabetic() && params.iter().all(|b| b.is_ascii_digit() || *b == b';')
        })
    });
    !escaped && !coloured
}

fn macs(line: &str, found: &mut Vec<Found>) {
    let p = patterns();
    for re in &p.mac_runs {
        for m in re.find_iter(line) {
            // the first "pair" may be the end of the key before the value (`mac:..`)
            let start = match inside_word(line, m.start()) {
                true => m.start() + 3,
                false => m.start(),
            };
            if word(after(line, m.end())) {
                continue;
            }
            let pairs = (m.end() - start + 1) / 3;
            // six pairs are an address; seven that begin 01 are a DHCP client identifier that holds one; longer
            // runs are fingerprints and dumps
            let skip = match pairs {
                6 => 0,
                7 if line[start..].starts_with("01") => 3,
                _ => continue,
            };
            let start = start + skip;
            if let Some(value) = mac_value(&line[start..m.end()]) {
                found.push(Found {
                    start,
                    end: m.end(),
                    value,
                });
            }
        }
    }
    for c in p.mac_bare.iter().flat_map(|re| re.captures_iter(line)) {
        let m = c.get(1).expect("the group");
        if word(after(line, m.end())) {
            continue;
        }
        if let Some(value) = mac_value(m.as_str()) {
            found.push(Found {
                start: m.start(),
                end: m.end(),
                value,
            });
        }
    }
}

fn mac_value(text: &str) -> Option<Value> {
    let hex: String = text.chars().filter(char::is_ascii_hexdigit).collect();
    let mut m = [0; 6];
    for (i, byte) in m.iter_mut().enumerate() {
        *byte = u8::from_str_radix(hex.get(2 * i..2 * i + 2)?, 16).ok()?;
    }
    (hex.len() == 12).then_some(Value::Mac(m))
}

fn ipv4s(line: &str, found: &mut Vec<Found>) {
    for m in patterns().ipv4.find_iter(line) {
        let lead = before(line, m.start());
        let tail = &line[m.end()..];
        // one more group is a port, as tcpdump writes it; two more make it a longer number (an OID)
        let longer = lead.is_some_and(|c| c.is_ascii_digit() || c == '.')
            || tail.starts_with(|c: char| c.is_ascii_digit())
            || tail.strip_prefix('.').is_some_and(|t| {
                let rest = t.trim_start_matches(|c: char| c.is_ascii_digit());
                rest.len() < t.len()
                    && rest
                        .strip_prefix('.')
                        .is_some_and(|r| r.starts_with(|c: char| c.is_ascii_digit()))
            });
        if longer {
            continue;
        }
        if let Ok(a) = m.as_str().parse() {
            found.push(Found {
                start: m.start(),
                end: m.end(),
                value: Value::Ipv4(a),
            });
        }
    }
}

fn ipv6s(line: &str, found: &mut Vec<Found>) {
    for m in patterns().ipv6.find_iter(line) {
        // a key's colon before the address is not part of it (`inet6:..`)
        let start = match m.as_str().find(':') {
            Some(i) if inside_word(line, m.start()) => m.start() + i + 1,
            _ => m.start(),
        };
        // `::ffff:` before a dotted address: the dotted address is the value
        let dotted = line[m.end()..]
            .strip_prefix('.')
            .is_some_and(|t| t.starts_with(|c: char| c.is_ascii_digit()));
        if word(after(line, m.end())) || dotted {
            continue;
        }
        // a sentence's colon after the address is not part of it
        let mut text = &line[start..m.end()];
        if text.ends_with(':') && !text.ends_with("::") {
            text = &text[..text.len() - 1];
        }
        if let Ok(a) = text.parse() {
            found.push(Found {
                start,
                end: start + text.len(),
                value: Value::Ipv6(a),
            });
        }
    }
}

fn imeis(line: &str, found: &mut Vec<Found>) {
    for m in patterns().digits.find_iter(line) {
        if m.len() != 15 {
            continue;
        }
        let lead = before(line, m.start());
        // part of a longer token, of a decimal number, or a telephone number
        let inside = lead.is_some_and(|c| matches!(c, '_' | '.' | '+'))
            || inside_word(line, m.start())
            || word(after(line, m.end()))
            || after(line, m.end()) == Some('_');
        if !inside && luhn(m.as_str()) {
            let value = Value::Imei(m.as_str().to_string());
            found.push(Found {
                start: m.start(),
                end: m.end(),
                value,
            });
        }
    }
}

/// Whether the last digit is the Luhn check digit of the others.
pub fn luhn(digits: &str) -> bool {
    let sum: u32 = digits
        .bytes()
        .rev()
        .enumerate()
        .map(|(i, b)| {
            let d = u32::from(b - b'0');
            match i % 2 {
                0 => d,
                _ if d > 4 => 2 * d - 9,
                _ => 2 * d,
            }
        })
        .sum();
    sum.is_multiple_of(10)
}
