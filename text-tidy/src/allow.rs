//! A repository's list of values known to be harmless, each with its reason: `VALUE  # reason`, a line each.

use std::collections::HashSet;

use crate::{find, Value};

/// The file read from a repository's root.
pub const FILE: &str = "text-tidy-allow.txt";

/// The values a list allows. A line with no reason, or with no value the finder knows, is refused by its number.
pub fn parse(text: &str) -> Result<HashSet<Value>, String> {
    let mut allowed = HashSet::new();
    for (number, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let bad = |why: &str| format!("{FILE}:{}: {why}", number + 1);
        let (value, reason) = line.split_once('#').ok_or_else(|| bad("no reason"))?;
        if reason.trim().is_empty() {
            return Err(bad("no reason"));
        }
        let found = find(value.trim());
        if found.is_empty() {
            return Err(bad("no value of a known kind"));
        }
        allowed.extend(found.into_iter().map(|f| f.value));
    }
    Ok(allowed)
}
