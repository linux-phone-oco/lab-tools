//! A repository's exceptions, by path, kind and count, never by value: `KIND COUNT PATH  # reason`, a line each.
//! Exactly COUNT values of that kind in that file pass; one more or one fewer fails, so the list only says what
//! is there.

use std::collections::BTreeMap;

use crate::Kind;

/// The file read from a repository's root.
pub const FILE: &str = "text-tidy-allow.txt";

/// Path and kind to the count excused.
pub type Exceptions = BTreeMap<(String, Kind), usize>;

/// The exceptions a list holds. A line without a reason, a kind, a count or a path is refused by its number.
pub fn parse(text: &str) -> Result<Exceptions, String> {
    let mut excused = Exceptions::new();
    for (number, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let bad = |why: &str| format!("{FILE}:{}: {why}", number + 1);
        let (entry, reason) = line.split_once("  #").ok_or_else(|| bad("no reason"))?;
        if reason.trim().is_empty() {
            return Err(bad("no reason"));
        }
        let mut words = entry.trim().splitn(3, ' ');
        let (Some(kind), Some(count), Some(path)) = (words.next(), words.next(), words.next())
        else {
            return Err(bad("not KIND COUNT PATH"));
        };
        let kind = Kind::of_word(kind).ok_or_else(|| bad("no such kind"))?;
        let count = count
            .parse()
            .ok()
            .filter(|&n| n > 0)
            .ok_or_else(|| bad("no count"))?;
        if excused
            .insert((path.trim().to_string(), kind), count)
            .is_some()
        {
            return Err(bad("this path and kind stand already"));
        }
    }
    Ok(excused)
}
