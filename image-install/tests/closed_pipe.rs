//! `--help` and `--version` into a pipe nobody reads any more end with status 0, not a panic.

use std::process::{Command, Stdio};

#[test]
fn help_and_version_into_a_closed_pipe_end_well() {
    for flag in ["--help", "--version"] {
        let (reader, writer) = std::io::pipe().expect("a pipe");
        drop(reader);
        let out = Command::new(env!("CARGO_BIN_EXE_image-install"))
            .arg(flag)
            .stdout(writer)
            .stderr(Stdio::piped())
            .output()
            .expect("image-install runs");
        let said = String::from_utf8_lossy(&out.stderr);
        assert_eq!(out.status.code(), Some(0), "{flag}: {said}");
        assert!(said.is_empty(), "{flag}: {said}");
    }
}
