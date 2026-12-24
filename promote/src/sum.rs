//! The sha256 of bytes and of a file, as a plan and a manifest say it.

use sha2::{Digest, Sha256};
use std::io::Read;
use std::path::Path;

pub fn of_bytes(bytes: &[u8]) -> String {
    hex(&Sha256::digest(bytes))
}

/// A file read in pieces: a root's image is larger than is kept in memory twice.
pub fn of_file(file: &Path) -> Result<String, String> {
    let said = |e: std::io::Error| format!("cannot read {}: {e}", file.display());
    let mut from = std::fs::File::open(file).map_err(said)?;
    let mut hasher = Sha256::new();
    let mut chunk = [0u8; 64 * 1024];
    loop {
        match from.read(&mut chunk).map_err(said)? {
            0 => break,
            n => hasher.update(&chunk[..n]),
        }
    }
    Ok(hex(&hasher.finalize()))
}

fn hex(digest: &[u8]) -> String {
    digest.iter().map(|b| format!("{b:02x}")).collect()
}
