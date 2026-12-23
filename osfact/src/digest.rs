//! The sha256 of a file, and whether a word is one: both sides of the crate ask these.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fs;
use std::path::Path;

pub(crate) fn sha256(file: &Path) -> Result<String, String> {
    let bytes = fs::read(file).map_err(|e| format!("{}: {e}", file.display()))?;
    Ok(Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect())
}

pub(crate) fn is_digest(word: &str) -> bool {
    word.len() == 64
        && word
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// A sha256, as a word: 64 lowercase hex digits. Read once at the edge, so a value that holds one is one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(try_from = "String", into = "String")]
#[schemars(with = "String")]
pub struct Sha256Word(String);

impl Sha256Word {
    pub fn new(word: &str) -> Result<Sha256Word, String> {
        if is_digest(word) {
            Ok(Sha256Word(word.to_string()))
        } else {
            Err(format!(
                "{word:?} is not a sha256 (64 lowercase hex digits)"
            ))
        }
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for Sha256Word {
    type Error = String;
    fn try_from(word: String) -> Result<Sha256Word, String> {
        Sha256Word::new(&word)
    }
}

impl From<Sha256Word> for String {
    fn from(word: Sha256Word) -> String {
        word.0
    }
}
