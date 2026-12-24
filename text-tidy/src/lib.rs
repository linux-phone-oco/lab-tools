//! What tracked text may not hold: the finder ([`find`]) the check and the mask share, the stand-ins
//! ([`standins`]), the lab machine's map of them ([`map`]) and a repository's exceptions ([`allow`]).
//! What it does not find is in the crate's README; a tool that keeps captured text calls
//! [`map::locked`] and [`standins::StandIns::mask`].

use std::fmt;
use std::net::{Ipv4Addr, Ipv6Addr};
use std::sync::OnceLock;

use regex::Regex;

pub mod allow;
pub mod map;
pub mod standins;

/// The kinds found. `Name` is a name a person wrote into the map; [`find`] knows none.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Kind {
    Mac,
    Ipv4,
    Ipv4Public,
    Ipv6,
    Imei,
    Serial,
    Name,
}

impl Kind {
    pub const ALL: [Kind; 7] = [
        Kind::Mac,
        Kind::Ipv4,
        Kind::Ipv4Public,
        Kind::Ipv6,
        Kind::Imei,
        Kind::Serial,
        Kind::Name,
    ];

    pub fn word(self) -> &'static str {
        match self {
            Kind::Mac => "hardware-address",
            Kind::Ipv4 => "private-ipv4",
            Kind::Ipv4Public => "public-ipv4",
            Kind::Ipv6 => "ipv6",
            Kind::Imei => "imei",
            Kind::Serial => "serial",
            Kind::Name => "name",
        }
    }

    pub fn of_word(word: &str) -> Option<Kind> {
        Kind::ALL.into_iter().find(|k| k.word() == word)
    }
}

/// A value, whatever its written form. It prints its kind only.
#[derive(Clone, PartialEq, Eq, Hash)]
pub enum Value {
    Mac([u8; 6]),
    Ipv4(Ipv4Addr),
    Ipv6(Ipv6Addr),
    Imei(String),
    Serial(String),
}

impl fmt::Debug for Value {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Value({})", self.kind().word())
    }
}

impl Value {
    pub fn kind(&self) -> Kind {
        match self {
            Value::Mac(_) => Kind::Mac,
            Value::Ipv4(a) if ipv4_is_home(*a) => Kind::Ipv4,
            Value::Ipv4(_) => Kind::Ipv4Public,
            Value::Ipv6(_) => Kind::Ipv6,
            Value::Imei(_) => Kind::Imei,
            Value::Serial(_) => Kind::Serial,
        }
    }

    /// A value that says nothing about a place or a device: the documentation and benchmarking ranges, the
    /// stand-ins, what virtual machines, protocols and software fix, the lab's own USB network (172.16.40.0 to
    /// 172.16.49.255) and the hardware addresses spelling it, well-known public resolvers.
    pub fn is_harmless(&self) -> bool {
        match self {
            Value::Mac(m) => mac_is_harmless(*m),
            Value::Ipv4(a) => ipv4_is_harmless(*a),
            Value::Ipv6(a) => ipv6_is_harmless(*a),
            // an unallocated type code, what the stand-ins use, and the all-one-digit fillers
            Value::Imei(d) => {
                d.starts_with("00000000") || d.bytes().all(|b| Some(b) == d.bytes().next())
            }
            Value::Serial(s) => {
                s.starts_with("STANDIN")
                    || s == "0123456789ABCDEF"
                    || s.bytes().all(|b| Some(b) == s.bytes().next())
            }
        }
    }
}

fn mac_is_harmless(m: [u8; 6]) -> bool {
    matches!(m, [0x00, 0x00, 0x5e, 0x00, 0x53, _]) // documentation, RFC 7042
        || matches!(m, [0x02, 0x00, 0x5e, 0x53, _, _]) // the stand-ins past the documentation range
        || matches!(m, [0x02, 0x42, 0xac, 0x10, 40..=49, _]) // a gadget's address spelling the lab's USB network
        || matches!(m, [0x52, 0x54, 0x00, ..]) // QEMU's
        || matches!(m, [0x01, 0x00, 0x5e, ..] | [0x01, 0x80, 0xc2, ..] | [0x33, 0x33, ..]) // multicast
        || m == [0; 6]
        || m == [0xff; 6]
}

/// A home's or an office's own range.
fn ipv4_is_home(a: Ipv4Addr) -> bool {
    let [o0, o1, ..] = a.octets();
    let carrier = o0 == 100 && (64..128).contains(&o1);
    a.is_private() || a.is_link_local() || carrier
}

/// Public addresses everybody uses.
const WELL_KNOWN: [[u8; 4]; 12] = [
    [8, 8, 8, 8],
    [8, 8, 4, 4],
    [1, 1, 1, 1],
    [1, 0, 0, 1],
    [9, 9, 9, 9],
    [149, 112, 112, 112],
    [208, 67, 222, 222],
    [208, 67, 220, 220],
    [4, 2, 2, 1],
    [4, 2, 2, 2],
    [1, 2, 3, 4],
    [5, 6, 7, 8],
];

fn ipv4_is_harmless(a: Ipv4Addr) -> bool {
    let [o0, o1, o2, _] = a.octets();
    let lab = o0 == 172 && o1 == 16 && (40..=49).contains(&o2);
    // a whole range's own name (10.0.0.0/8) and what software fixes (cloud metadata, QEMU's user network, Docker's and
    // libvirt's bridges)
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
    lab || fixed
        || o0 == 0
        || o0 == 127
        || o0 >= 224 // multicast, reserved, netmasks
        || a.is_documentation()
        || (o0 == 198 && (o1 == 18 || o1 == 19)) // benchmarking, RFC 2544
        || WELL_KNOWN.contains(&a.octets())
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
    mac_pairs: [Regex; 3],
    mac_colons: Regex,
    mac_spaced: Regex,
    mac_dotted: Regex,
    mac_key: Regex,
    mac_bare: [Regex; 2],
    ipv4: Regex,
    version_word: Regex,
    ipv6: Regex,
    digits: Regex,
    serial: Regex,
}

fn patterns() -> &'static Patterns {
    static P: OnceLock<Patterns> = OnceLock::new();
    P.get_or_init(|| {
        let re = |s: &str| Regex::new(s).expect("a fixed pattern");
        let pairs = |sep: &str| re(&format!("[0-9A-Fa-f]{{2}}(?:{sep}[0-9A-Fa-f]{{2}}){{5,}}"));
        Patterns {
            mac_pairs: [pairs("-"), pairs("_"), pairs("%3[Aa]")],
            mac_colons: re("[0-9A-Fa-f]{1,2}(?::[0-9A-Fa-f]{1,2}){5,}"),
            // each pair a word of its own: the `AC` of a following `ACL` is none
            mac_spaced: re(r"\b[0-9A-Fa-f]{2}(?: [0-9A-Fa-f]{2}\b){5,}"),
            mac_dotted: re(r"[0-9A-Fa-f]{4}\.[0-9A-Fa-f]{4}\.[0-9A-Fa-f]{4}"),
            mac_key: re(r"(?i)(?:mac|addr|bssid|ether|\bbd\b)"),
            mac_bare: [
                // a key that names it, as `wifimacaddr=`, `Address:` or `[ro.boot.btmacaddr]: [..]`
                re(
                    r#"(?i)(?:(?:mac(?:[-_.]?addr(?:ess)?)?|bssid|bdaddr|hwaddr)["'\]]{0,2}[ =:]+|address["'\]]{0,2} *[=:] *)["'\[]?([0-9a-f]{12})"#,
                ),
                // systemd's interface names
                re(r"(?:enx|wlx)([0-9a-f]{12})"),
            ],
            ipv4: re(r"[0-9]{1,3}(?:\.[0-9]{1,3}){3}"),
            // a `v` only with the digits right after it: `ssh -v 10..` is a flag before an address
            version_word: re(r#"(?i)(?:\bv|(?:version|\bver|firmware|\bfw|release|build)[ =:"']*)$"#),
            ipv6: re(r"[0-9A-Fa-f]{0,4}(?::[0-9A-Fa-f]{0,4}){2,7}"),
            digits: re(r"[0-9]+"),
            serial: re(
                // by its usual keys; as `ANDROID_SERIAL=` or `X_SERIAL=`; /proc/cpuinfo's `Serial :` line; a JSON or
                // TOML `serial`
                r#"(?:(?i:androidboot\.serialno|serialno|serial[-_ ]?number|iserial|id_serial(?:_short)?)["'\]]{0,2}(?:[ \t]*[=:][ \t]*|[ \t]+(?:[0-9]+[ \t]+)?)|(?:\b|_)SERIAL=|^Serial[ \t]*:[ \t]*|"serial"[ \t]*:[ \t]*|\bserial *= *)["'\[]{0,2}([A-Za-z0-9]{6,})"#,
            ),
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
    serials(line, &mut found);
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

/// The last bytes before `at`, at most `most`: what is looked back at stays this short, so that a long line
/// is read once, not once for every value in it.
fn lead(line: &str, at: usize, most: usize) -> &str {
    let mut from = at.saturating_sub(most);
    while !line.is_char_boundary(from) {
        from += 1;
    }
    &line[from..at]
}

/// Whether what starts at `at` is the tail of a word. A colour sequence's last letter and a written `\n`, `\t` or
/// `\r` end no word.
fn inside_word(line: &str, at: usize) -> bool {
    let head = lead(line, at, 24);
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

fn push_mac(line: &str, start: usize, end: usize, found: &mut Vec<Found>) {
    if let Some(value) = mac_value(&line[start..end]) {
        found.push(Found { start, end, value });
    }
}

/// Six groups with any separator, each of one or two digits; `%3A` counts as a separator.
fn mac_value(text: &str) -> Option<Value> {
    let text = text.replace("%3A", ":").replace("%3a", ":");
    let groups: Vec<&str> = text
        .split(|c: char| !c.is_ascii_hexdigit())
        .filter(|g| !g.is_empty())
        .collect();
    let joined: String = match groups.len() {
        6 => groups.iter().map(|g| format!("{g:0>2}")).collect(),
        _ => groups.concat(),
    };
    if joined.len() != 12 {
        return None;
    }
    let mut m = [0; 6];
    for (i, byte) in m.iter_mut().enumerate() {
        *byte = u8::from_str_radix(joined.get(2 * i..2 * i + 2)?, 16).ok()?;
    }
    Some(Value::Mac(m))
}

fn macs(line: &str, found: &mut Vec<Found>) {
    let p = patterns();
    let runs = p.mac_pairs.iter().chain([&p.mac_colons]);
    for re in runs {
        for m in re.find_iter(line) {
            let text = m.as_str();
            let separator = if text.contains('%') {
                "%"
            } else {
                text.trim_start_matches(|c: char| c.is_ascii_hexdigit())
            };
            let separator = &separator[..1];
            // the first group may be the end of the key before the value (`mac:..`)
            let start = match inside_word(line, m.start()) {
                true => match text.find(separator) {
                    Some(i) => m.start() + i + if separator == "%" { 3 } else { 1 },
                    None => continue,
                },
                false => m.start(),
            };
            if word(after(line, m.end())) {
                continue;
            }
            let run = &line[start..m.end()];
            let groups: Vec<&str> = run
                .split(separator)
                .map(|g| match (separator, g.len()) {
                    ("%", 4) => &g[2..], // after `%`, the `3A`
                    _ => g,
                })
                .collect();
            // six groups are an address; seven that begin 01 are a DHCP client identifier that holds one; longer
            // runs are fingerprints and dumps
            let skip = match groups.len() {
                6 => 0,
                7 if groups[0] == "01" => 3,
                _ => continue,
            };
            let hexes = groups.concat();
            let lettered = hexes.bytes().any(|b| b.is_ascii_alphabetic());
            // digits only with `-` or `_` is a date and its time; a short group with no letter is a count
            if !lettered
                && (separator == "-" || separator == "_" || groups.iter().any(|g| g.len() < 2))
            {
                continue;
            }
            push_mac(line, start + skip, m.end(), found);
        }
    }
    // pairs with spaces are what every hex dump holds: only after a word that names an address
    for m in p.mac_spaced.find_iter(line) {
        if m.len() == 17
            && !word(before(line, m.start()))
            && !word(after(line, m.end()))
            && p.mac_key.is_match(lead(line, m.start(), 24))
        {
            push_mac(line, m.start(), m.end(), found);
        }
    }
    for m in p.mac_dotted.find_iter(line) {
        let joined = |c: Option<char>| word(c) || c == Some('.');
        let lettered = m.as_str().bytes().any(|b| b.is_ascii_alphabetic());
        let end_dot = line[m.end()..].starts_with('.') && !word(line[m.end()..].chars().nth(1));
        if lettered
            && !joined(before(line, m.start()))
            && (!joined(after(line, m.end())) || end_dot)
        {
            push_mac(line, m.start(), m.end(), found);
        }
    }
    for c in p.mac_bare.iter().flat_map(|re| re.captures_iter(line)) {
        let m = c.get(1).expect("the group");
        if !word(after(line, m.end())) {
            push_mac(line, m.start(), m.end(), found);
        }
    }
}

fn ipv4s(line: &str, found: &mut Vec<Found>) {
    let p = patterns();
    for m in p.ipv4.find_iter(line) {
        let before_it = before(line, m.start());
        let tail = &line[m.end()..];
        // one more group is a port, as tcpdump writes it; two more make it a longer number (an OID)
        let longer = before_it.is_some_and(|c| c.is_ascii_digit() || c == '.')
            || tail.starts_with(|c: char| c.is_ascii_digit())
            || tail.strip_prefix('.').is_some_and(|t| {
                let rest = t.trim_start_matches(|c: char| c.is_ascii_digit());
                rest.len() < t.len()
                    && rest
                        .strip_prefix('.')
                        .is_some_and(|r| r.starts_with(|c: char| c.is_ascii_digit()))
            });
        if longer || p.version_word.is_match(lead(line, m.start(), 24)) {
            continue;
        }
        // leading zeros are the same home address; a public one written so is a version (`1.02.0.100`)
        let octets: Vec<u8> = m
            .as_str()
            .split('.')
            .filter_map(|o| o.parse().ok())
            .collect();
        let padded = m
            .as_str()
            .split('.')
            .any(|o| o.len() > 1 && o.starts_with('0'));
        if let Ok(o) = <[u8; 4]>::try_from(octets) {
            let address = Ipv4Addr::from(o);
            if !padded || ipv4_is_home(address) {
                found.push(Found {
                    start: m.start(),
                    end: m.end(),
                    value: Value::Ipv4(address),
                });
            }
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
        // `::ffff:` before a dotted address: the dotted address is the value. One group after a dot is a port.
        let mut rest = &line[m.end()..];
        let mut dotted = 0;
        while let Some(t) = rest.strip_prefix('.') {
            let shorter = t.trim_start_matches(|c: char| c.is_ascii_digit());
            if shorter.len() == t.len() {
                break;
            }
            dotted += 1;
            rest = shorter;
        }
        if word(after(line, m.end())) || dotted >= 2 {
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

/// The first two digits of a type allocation code: the bodies that give them out.
const REPORTING_BODIES: [&str; 17] = [
    "01", "10", "30", "33", "35", "44", "45", "49", "50", "51", "52", "53", "54", "86", "91", "98",
    "99",
];

fn imeis(line: &str, found: &mut Vec<Found>) {
    for m in patterns().digits.find_iter(line) {
        if m.len() != 15 || !REPORTING_BODIES.contains(&&m.as_str()[..2]) {
            continue;
        }
        let lead = before(line, m.start());
        let tail = &line[m.end()..];
        // part of a longer token, of a decimal number, a telephone number, or a time with its unit
        let inside = lead.is_some_and(|c| matches!(c, '_' | '.' | '+'))
            || inside_word(line, m.start())
            || word(after(line, m.end()))
            || after(line, m.end()) == Some('_')
            || [" ns", " us", " ms"].iter().any(|u| tail.starts_with(u));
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

fn serials(line: &str, found: &mut Vec<Found>) {
    for c in patterns().serial.captures_iter(line) {
        let m = c.get(1).expect("the group");
        // a serial holds a digit; a word after such a key does not
        if m.as_str().bytes().any(|b| b.is_ascii_digit()) {
            found.push(Found {
                start: m.start(),
                end: m.end(),
                value: Value::Serial(m.as_str().to_string()),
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
