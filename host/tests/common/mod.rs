//! What more than one of the host's tests asks of the machine.

use std::path::PathBuf;

/// The program `name` as PATH finds it: a test that needs a program this machine lacks fails, saying so.
pub fn which(name: &str) -> PathBuf {
    std::env::var_os("PATH")
        .and_then(|path| {
            std::env::split_paths(&path)
                .map(|d| d.join(name))
                .find(|f| f.is_file())
        })
        .unwrap_or_else(|| panic!("needs {name} on PATH"))
}
