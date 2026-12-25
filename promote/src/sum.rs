//! The sha256 of bytes and of a file, and the word a record says one with.

use schemars::JsonSchema;
use serde::{Deserialize, Deserializer, Serialize};
use sha2::{Digest, Sha256 as Hasher};
use std::io::Read;
use std::path::Path;

/// A sha256 as it is written: 64 characters of 0-9a-f. Anything else is no sum, the empty word included.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, JsonSchema)]
#[schemars(transparent)]
pub struct Sha256(#[schemars(regex(pattern = "^[0-9a-f]{64}$"))] String);

impl Sha256 {
    pub fn parse(word: &str) -> Result<Sha256, String> {
        if word.len() == 64 && word.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')) {
            Ok(Sha256(word.to_string()))
        } else {
            Err(format!("{word:?} is no sha256 (64 characters of 0-9a-f)"))
        }
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// The sum of a file of this machine.
    pub fn of_file(file: &Path) -> Result<Sha256, String> {
        of_file(file).map(Sha256)
    }
}

impl std::fmt::Display for Sha256 {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl<'de> Deserialize<'de> for Sha256 {
    fn deserialize<D: Deserializer<'de>>(from: D) -> Result<Sha256, D::Error> {
        Sha256::parse(&String::deserialize(from)?).map_err(serde::de::Error::custom)
    }
}

pub fn of_bytes(bytes: &[u8]) -> String {
    hex(&Hasher::digest(bytes))
}

/// A file read in pieces: a root's image is larger than is kept in memory twice.
pub fn of_file(file: &Path) -> Result<String, String> {
    let said = |e: std::io::Error| format!("cannot read {}: {e}", file.display());
    of_reader(&mut std::fs::File::open(file).map_err(said)?).map_err(said)
}

pub fn of_reader(from: &mut dyn Read) -> std::io::Result<String> {
    let mut hasher = Hasher::new();
    let mut chunk = [0u8; 64 * 1024];
    loop {
        match from.read(&mut chunk)? {
            0 => break,
            n => hasher.update(&chunk[..n]),
        }
    }
    Ok(hex(&hasher.finalize()))
}

fn hex(digest: &[u8]) -> String {
    digest.iter().map(|b| format!("{b:02x}")).collect()
}
