//! The stand-ins of one lab machine: the same value always gets the same one, so that evidence still reads.
//!
//! The map's lines: `KIND<tab>VALUE<tab>STAND-IN`. KIND `name` (written by hand: a host name, a network name) is
//! found and replaced as a whole word, whatever its case.

use std::collections::{HashMap, HashSet};
use std::fmt;
use std::net::{Ipv4Addr, Ipv6Addr};

use crate::allow::Public;
use crate::{find, luhn, mac_of, mac_value, Kind, Value};

#[derive(Clone, Default)]
pub struct StandIns {
    values: Vec<(Value, Value)>,
    of: HashMap<Value, Value>,
    taken: HashSet<Value>,
    names: Vec<(String, String)>,
}

/// Counts only: a map is the key back to the values.
impl fmt::Debug for StandIns {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "StandIns({} values, {} names)",
            self.values.len(),
            self.names.len()
        )
    }
}

/// The documentation ranges first, then the benchmarking range (RFC 2544).
fn ipv4_pool() -> impl Iterator<Item = Ipv4Addr> {
    let documentation = [[192, 0, 2], [198, 51, 100], [203, 0, 113]]
        .into_iter()
        .flat_map(|[a, b, c]| (1..=254).map(move |d| Ipv4Addr::new(a, b, c, d)));
    let benchmarking = (18..=19u8)
        .flat_map(|b| (0..=255u8).flat_map(move |c| (1..=254u8).map(move |d| (b, c, d))))
        .map(|(b, c, d)| Ipv4Addr::new(198, b, c, d));
    documentation.chain(benchmarking)
}

/// The documentation range first (RFC 7042), then our own 02:00:5E:53:xx:xx.
fn mac_pool() -> impl Iterator<Item = [u8; 6]> {
    let documentation = (1..=255).map(|n| [0x00, 0x00, 0x5e, 0x00, 0x53, n]);
    let ours = (0..=u16::MAX).map(|n| {
        let [high, low] = n.to_be_bytes();
        [0x02, 0x00, 0x5e, 0x53, high, low]
    });
    documentation.chain(ours)
}

impl StandIns {
    pub fn parse(text: &str) -> Result<StandIns, String> {
        let mut map = StandIns::default();
        for (number, line) in text.lines().enumerate() {
            if line.trim().is_empty() || line.starts_with('#') {
                continue;
            }
            let bad = || {
                format!(
                    "stand-in map line {}: not KIND, VALUE, STAND-IN",
                    number + 1
                )
            };
            let mut parts = line.split('\t');
            let (Some(kind), Some(value), Some(stand_in), None) =
                (parts.next(), parts.next(), parts.next(), parts.next())
            else {
                return Err(bad());
            };
            if value.is_empty() || stand_in.is_empty() {
                return Err(bad());
            }
            // read by the kind the line declares, never guessed from the value's shape
            let kind = Kind::of_word(kind).ok_or_else(bad)?;
            if kind == Kind::Name {
                map.names.push((value.into(), stand_in.into()));
                continue;
            }
            let one = |text: &str| read_as(kind, text).ok_or_else(bad);
            map.keep(one(value)?, one(stand_in)?);
        }
        Ok(map)
    }

    fn keep(&mut self, value: Value, stand_in: Value) {
        self.taken.insert(stand_in.clone());
        self.of.insert(value.clone(), stand_in.clone());
        self.values.push((value, stand_in));
    }

    /// The map as its file holds it. Its first line keeps a map that holds nothing yet from being an empty file.
    pub fn text(&self) -> String {
        let mut out =
            String::from("# text-tidy's stand-ins: the key back to the values, never in git\n");
        for (value, stand_in) in &self.values {
            out += &format!(
                "{}\t{}\t{}\n",
                value.kind().word(),
                written(value),
                written(stand_in)
            );
        }
        for (name, stand_in) in &self.names {
            out += &format!("name\t{name}\t{stand_in}\n");
        }
        out
    }

    /// Where a name of the map stands in the line, as a whole word.
    pub fn names_in(&self, line: &str) -> usize {
        let low = line.to_lowercase();
        self.names
            .iter()
            .map(|(name, _)| whole_words(&low, &name.to_lowercase()).count())
            .sum()
    }

    fn free<T>(
        &self,
        kind: Kind,
        mut pool: impl Iterator<Item = T>,
        of: fn(T) -> Value,
    ) -> Result<Value, String> {
        pool.by_ref()
            .map(of)
            .find(|v| !self.taken.contains(v))
            .ok_or_else(|| format!("no {} stand-in is left", kind.word()))
    }

    /// The value's stand-in, made and remembered when it has none yet. One already given never changes.
    pub fn stand_in(&mut self, value: &Value) -> Result<Value, String> {
        if let Some(s) = self.of.get(value) {
            return Ok(s.clone());
        }
        // a serial number is the same in either case
        if let Value::Serial(serial) = value {
            let known = self.values.iter().find_map(|(v, s)| match v {
                Value::Serial(v) if v.eq_ignore_ascii_case(serial) => Some(s),
                _ => None,
            });
            if let Some(s) = known {
                return Ok(s.clone());
            }
        }
        let kind = value.kind();
        let made = match value {
            Value::Mac(_) => self.free(kind, mac_pool(), Value::Mac)?,
            Value::Ipv4(a) => {
                // the host's own last number when it is free: a gateway still reads as one
                let own = Ipv4Addr::new(192, 0, 2, a.octets()[3]);
                self.free(kind, std::iter::once(own).chain(ipv4_pool()), Value::Ipv4)?
            }
            Value::Ipv6(a) => match mac_of(*a) {
                Some(mac) => self.eui64(*a, mac)?,
                None => self.free(kind, 1..=u32::MAX, |n| {
                    let [high, low] = [(n >> 16) as u16, n as u16];
                    Value::Ipv6(Ipv6Addr::new(0x2001, 0x0db8, 0, 0, 0, 0, high, low))
                })?,
            },
            Value::Imei(_) => self.free(kind, 1..1_000_000u32, |n| {
                let body = format!("{n:014}");
                let check = (0..10)
                    .find(|c| luhn(&format!("{body}{c}")))
                    .unwrap_or_default();
                Value::Imei(format!("{body}{check}"))
            })?,
            Value::Serial(_) => self.free(kind, 1..1_000_000u32, |n| {
                Value::Serial(format!("STANDIN{n:04}"))
            })?,
        };
        self.keep(value.clone(), made.clone());
        Ok(made)
    }

    /// An address made from a hardware address: the stand-in's hardware address, under a documentation prefix of
    /// its own for each prefix seen.
    fn eui64(&mut self, a: Ipv6Addr, mac: [u8; 6]) -> Result<Value, String> {
        let prefix = |a: Ipv6Addr| {
            [
                a.segments()[0],
                a.segments()[1],
                a.segments()[2],
                a.segments()[3],
            ]
        };
        let nets = self.values.iter().filter_map(|(v, s)| match (v, s) {
            (Value::Ipv6(v), Value::Ipv6(s)) if mac_of(*v).is_some() => {
                Some((prefix(*v), s.segments()[3]))
            }
            _ => None,
        });
        let (mut net, mut highest) = (None, 0);
        for (seen, its) in nets {
            highest = highest.max(its);
            if seen == prefix(a) {
                net = Some(its);
            }
        }
        let net = match net {
            Some(n) => n,
            None => highest
                .checked_add(1)
                .ok_or("no ipv6 prefix stand-in is left")?,
        };
        let Value::Mac(m) = self.stand_in(&Value::Mac(mac))? else {
            return Err("a hardware address's stand-in is one".into());
        };
        let word = |high: u8, low: u8| u16::from_be_bytes([high, low]);
        Ok(Value::Ipv6(Ipv6Addr::new(
            0x2001,
            0x0db8,
            0,
            net,
            word(m[0] ^ 2, m[1]),
            word(m[2], 0xff),
            word(0xfe, m[3]),
            word(m[4], m[5]),
        )))
    }

    /// The bytes with every value that is not harmless replaced, in the form it was written in; then every hardware
    /// address already known written without separators, every serial already known wherever it stands as a word,
    /// and every name. Kinds in `skip` and the values declared public are left as they are, and so are all other
    /// bytes, text or not. UTF-16 text is refused: none of it would be seen.
    pub fn mask(
        &mut self,
        bytes: &[u8],
        skip: &HashSet<Kind>,
        public: &Public,
    ) -> Result<Vec<u8>, String> {
        if matches!(bytes, [0xff, 0xfe, ..] | [0xfe, 0xff, ..]) {
            return Err("the text is UTF-16: it is not masked".into());
        }
        let text = latin1(bytes);
        let mut out = String::with_capacity(text.len());
        for line in text.split_inclusive('\n') {
            let mut at = 0;
            for f in find(line) {
                if f.value.is_harmless() || skip.contains(&f.value.kind()) || public.holds(&f.value)
                {
                    continue;
                }
                let stand_in = self.stand_in(&f.value)?;
                out += &line[at..f.start];
                out += &in_form_of(&line[f.start..f.end], &stand_in);
                at = f.end;
            }
            out += &line[at..];
        }
        if !skip.contains(&Kind::Mac) {
            out = self.bare_macs(&out, public);
        }
        if !skip.contains(&Kind::Serial) {
            for (value, stand_in) in &self.values {
                let (Value::Serial(from), Value::Serial(to)) = (value, stand_in) else {
                    continue;
                };
                if !public.holds(value) {
                    out = replace_word(&out, from, to);
                }
            }
        }
        if !skip.contains(&Kind::Name) {
            for (from, to) in &self.names {
                out = replace_name(&out, &latin1(from.as_bytes()), &latin1(to.as_bytes()));
            }
        }
        // every char came from one byte, or from a stand-in that did
        Ok(out.chars().map(|c| c as u8).collect())
    }

    /// Every run of exactly twelve hex digits that is a hardware address the map knows.
    fn bare_macs(&self, text: &str, public: &Public) -> String {
        let mut out = String::with_capacity(text.len());
        let mut word = String::new();
        let flush = |word: &mut String, out: &mut String| {
            let known = (word.len() == 12)
                .then(|| u64::from_str_radix(word, 16).ok())
                .flatten()
                .map(|n| {
                    let b = n.to_be_bytes();
                    Value::Mac([b[2], b[3], b[4], b[5], b[6], b[7]])
                })
                .filter(|v| !public.holds(v))
                .and_then(|v| self.of.get(&v));
            match known {
                Some(stand_in) => *out += &in_form_of(word, stand_in),
                None => *out += word,
            }
            word.clear();
        };
        for c in text.chars() {
            if c.is_ascii_alphanumeric() {
                word.push(c);
            } else {
                flush(&mut word, &mut out);
                out.push(c);
            }
        }
        flush(&mut word, &mut out);
        out
    }
}

/// Each byte as one char.
fn latin1(bytes: &[u8]) -> String {
    bytes.iter().map(|&b| char::from(b)).collect()
}

fn written(value: &Value) -> String {
    match value {
        Value::Mac(m) => m.map(|b| format!("{b:02x}")).join(":"),
        Value::Ipv4(a) => a.to_string(),
        Value::Ipv6(a) => a.to_string(),
        Value::Imei(d) | Value::Serial(d) => d.clone(),
    }
}

/// The stand-in written as the value was: its separators and its case.
fn in_form_of(original: &str, stand_in: &Value) -> String {
    let upper = original.chars().any(|c| c.is_ascii_uppercase());
    let cased = |s: String| if upper { s.to_ascii_uppercase() } else { s };
    match stand_in {
        Value::Mac(m) => {
            let pairs = m.map(|b| format!("{b:02x}"));
            if original.contains('%') {
                let separator = if original.contains("%3A") {
                    "%3A"
                } else {
                    "%3a"
                };
                return cased(pairs.join("\u{1}")).replace('\u{1}', separator);
            }
            let separator = original.chars().find(|c| !c.is_ascii_hexdigit());
            cased(match separator {
                Some('.') => {
                    let all = pairs.concat();
                    format!("{}.{}.{}", &all[..4], &all[4..8], &all[8..])
                }
                Some(s) => pairs.join(&s.to_string()),
                None => pairs.concat(),
            })
        }
        Value::Serial(s) => s.clone(),
        _ => cased(written(stand_in)),
    }
}

/// A map line's value or stand-in, read as its kind.
fn read_as(kind: Kind, text: &str) -> Option<Value> {
    let value = match kind {
        Kind::Mac => mac_value(text)?,
        Kind::Ipv4 | Kind::Ipv4Public => Value::Ipv4(text.parse().ok()?),
        Kind::Ipv6 => Value::Ipv6(text.parse().ok()?),
        Kind::Imei if text.len() == 15 && text.bytes().all(|b| b.is_ascii_digit()) => {
            Value::Imei(text.into())
        }
        Kind::Serial => Value::Serial(text.into()),
        Kind::Imei | Kind::Name => return None,
    };
    Some(value)
}

/// `from` wherever it stands as a word, whatever its case, replaced by `to`.
fn replace_word(text: &str, from: &str, to: &str) -> String {
    let (low, from_low) = (text.to_ascii_lowercase(), from.to_ascii_lowercase());
    let mut out = String::with_capacity(text.len());
    let mut at = 0;
    for i in whole_words(&low, &from_low) {
        if i >= at {
            out += &text[at..i];
            out += to;
            at = i + from_low.len();
        }
    }
    out + &text[at..]
}

/// Where `name` stands as a word of its own.
fn whole_words<'a>(text: &'a str, name: &'a str) -> impl Iterator<Item = usize> + 'a {
    let joined = |c: Option<char>| c.is_some_and(|c| c.is_ascii_alphanumeric());
    text.match_indices(name).map(|(i, _)| i).filter(move |&i| {
        !joined(text[..i].chars().next_back()) && !joined(text[i + name.len()..].chars().next())
    })
}

fn replace_name(text: &str, from: &str, to: &str) -> String {
    // ASCII lowering keeps every byte's place
    let (low, from_low) = (text.to_ascii_lowercase(), from.to_ascii_lowercase());
    let mut out = String::with_capacity(text.len());
    let mut at = 0;
    for i in whole_words(&low, &from_low) {
        if i < at {
            continue;
        }
        let end = i + from_low.len();
        let all_upper = text[i..end].chars().any(|c| c.is_ascii_uppercase())
            && !text[i..end].chars().any(|c| c.is_ascii_lowercase());
        out += &text[at..i];
        out += &if all_upper {
            to.to_ascii_uppercase()
        } else {
            to.to_string()
        };
        at = end;
    }
    out + &text[at..]
}
