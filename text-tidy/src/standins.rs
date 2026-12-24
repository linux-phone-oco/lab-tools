//! The stand-ins of one lab machine: the same value always gets the same one, so that evidence still reads. The
//! map is the key back to the real values, so it stays on the lab machine (mode 600), never in git.
//!
//! The map's lines: `KIND<tab>VALUE<tab>STAND-IN`. KIND `name` (written by hand: a host name, a network name) is
//! replaced as a whole word.

use std::collections::{HashMap, HashSet};
use std::net::{Ipv4Addr, Ipv6Addr};

use crate::{find, luhn, mac_of, Value};

#[derive(Debug, Default)]
pub struct StandIns {
    values: Vec<(Value, Value)>,
    names: Vec<(String, String)>,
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
            if kind == "name" {
                map.names.push((value.into(), stand_in.into()));
            } else {
                let one = |text: &str| find(text).first().map(|f| f.value.clone()).ok_or_else(bad);
                map.values.push((one(value)?, one(stand_in)?));
            }
        }
        Ok(map)
    }

    pub fn text(&self) -> String {
        let mut out = String::new();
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

    fn known(&self, value: &Value) -> Option<&Value> {
        self.values.iter().find(|(v, _)| v == value).map(|(_, s)| s)
    }

    /// The value's stand-in, made and remembered when it has none yet.
    pub fn stand_in(&mut self, value: &Value) -> Result<Value, String> {
        if let Some(s) = self.known(value) {
            return Ok(s.clone());
        }
        let taken: HashSet<Value> = self.values.iter().map(|(_, s)| s.clone()).collect();
        let free = |mut candidates: Box<dyn Iterator<Item = Value>>| {
            candidates
                .find(|c| !taken.contains(c))
                .ok_or_else(|| format!("no {} stand-in is left", value.kind().word()))
        };
        let made = match value {
            Value::Mac(_) => free(Box::new(
                (1..=255).map(|n| Value::Mac([0x00, 0x00, 0x5e, 0x00, 0x53, n])),
            ))?,
            Value::Ipv4(a) => {
                // the host's own last number when it is free: a gateway still reads as one
                let own = a.octets()[3];
                free(Box::new(
                    std::iter::once(own)
                        .chain(1..=254)
                        .map(|n| Value::Ipv4(Ipv4Addr::new(192, 0, 2, n))),
                ))?
            }
            Value::Ipv6(a) => match mac_of(*a) {
                Some(mac) => {
                    let Value::Mac(m) = self.stand_in(&Value::Mac(mac))? else {
                        return Err("a hardware address's stand-in is one".into());
                    };
                    let word = |high: u8, low: u8| u16::from_be_bytes([high, low]);
                    // link-local, a home's own and routed addresses of one device stay three
                    let net = match a.segments()[0] {
                        0xfe80..=0xfebf => 1,
                        0xfc00..=0xfdff => 2,
                        _ => 0,
                    };
                    Value::Ipv6(Ipv6Addr::new(
                        0x2001,
                        0x0db8,
                        0,
                        net,
                        word(m[0] ^ 2, m[1]),
                        word(m[2], 0xff),
                        word(0xfe, m[3]),
                        word(m[4], m[5]),
                    ))
                }
                None => free(Box::new((1..=u16::MAX).map(|n| {
                    Value::Ipv6(Ipv6Addr::new(0x2001, 0x0db8, 0, 0, 0, 0, 0, n))
                })))?,
            },
            Value::Imei(_) => free(Box::new((1..100_000u32).filter_map(|n| {
                (0..10)
                    .map(|check| format!("{n:014}{check}"))
                    .find(|d| luhn(d))
                    .map(Value::Imei)
            })))?,
        };
        self.values.push((value.clone(), made.clone()));
        Ok(made)
    }

    /// The bytes with every value that is neither harmless nor allowed replaced, in the form it was written in;
    /// then every hardware address already known written without separators, and every name. All other bytes are
    /// kept, text or not.
    pub fn mask(&mut self, bytes: &[u8], allowed: &HashSet<Value>) -> Result<Vec<u8>, String> {
        let text = latin1(bytes);
        let mut out = String::with_capacity(text.len());
        for line in text.split_inclusive('\n') {
            let mut at = 0;
            for f in find(line) {
                if f.value.is_harmless() || allowed.contains(&f.value) {
                    continue;
                }
                let stand_in = self.stand_in(&f.value)?;
                out += &line[at..f.start];
                out += &in_form_of(&line[f.start..f.end], &stand_in);
                at = f.end;
            }
            out += &line[at..];
        }
        let bare: HashMap<String, String> = self
            .values
            .iter()
            .filter_map(|(v, s)| match (v, s) {
                (Value::Mac(v), Value::Mac(s)) => Some((hex(v), hex(s))),
                _ => None,
            })
            .collect();
        for (from, to) in &bare {
            out = replace_word(&out, from, to, true);
        }
        for (from, to) in &self.names {
            out = replace_word(
                &out,
                &latin1(from.as_bytes()),
                &latin1(to.as_bytes()),
                false,
            );
        }
        // every char came from one byte, or from a stand-in that did
        Ok(out.chars().map(|c| c as u8).collect())
    }
}

/// Each byte as one char.
fn latin1(bytes: &[u8]) -> String {
    bytes.iter().map(|&b| char::from(b)).collect()
}

fn hex(m: &[u8; 6]) -> String {
    m.iter().map(|b| format!("{b:02x}")).collect()
}

fn written(value: &Value) -> String {
    match value {
        Value::Mac(m) => m.map(|b| format!("{b:02x}")).join(":"),
        Value::Ipv4(a) => a.to_string(),
        Value::Ipv6(a) => a.to_string(),
        Value::Imei(d) => d.clone(),
    }
}

/// The stand-in written as the value was: its separators and its case.
fn in_form_of(original: &str, stand_in: &Value) -> String {
    let upper = original.chars().any(|c| c.is_ascii_uppercase());
    let cased = |s: String| if upper { s.to_ascii_uppercase() } else { s };
    match stand_in {
        Value::Mac(m) => {
            let sep = original
                .chars()
                .find(|c| !c.is_ascii_hexdigit())
                .map(String::from)
                .unwrap_or_default();
            cased(m.map(|b| format!("{b:02x}")).join(&sep))
        }
        _ => cased(written(stand_in)),
    }
}

/// Every `from` that stands as a word of its own, replaced by `to`.
fn replace_word(text: &str, from: &str, to: &str, any_case: bool) -> String {
    let hay = if any_case {
        text.to_ascii_lowercase()
    } else {
        text.to_string()
    };
    let mut out = String::with_capacity(text.len());
    let mut at = 0;
    for (i, _) in hay.match_indices(from) {
        let end = i + from.len();
        let joined = |c: Option<char>| c.is_some_and(|c| c.is_ascii_alphanumeric());
        if i < at || joined(text[..i].chars().next_back()) || joined(text[end..].chars().next()) {
            continue;
        }
        let upper = any_case && text[i..end].chars().any(|c| c.is_ascii_uppercase());
        out += &text[at..i];
        out += &if upper {
            to.to_ascii_uppercase()
        } else {
            to.to_string()
        };
        at = end;
    }
    out + &text[at..]
}
