// SPDX-License-Identifier: MIT OR Apache-2.0
//! `lpoco-health after-boot`: what lpoco-health.timer (OnBootSec=120s) is under systemd, for an init that has no timers
//! (OpenRC): wait the settle time, then run the runner once. The init script starts it in the background.

use std::process::Command;
use std::time::Duration;

/// Waits `settle` seconds, then runs `runner run` (this program when `runner` is empty) and returns its exit code.
pub fn after_boot(settle: u64, runner: &str) -> i32 {
    std::thread::sleep(Duration::from_secs(settle));
    let program = if runner.is_empty() {
        match std::env::current_exe() {
            Ok(p) => p.display().to_string(),
            Err(e) => {
                eprintln!("lpoco-health: cannot find itself to run: {e}");
                return 2;
            }
        }
    } else {
        runner.to_string()
    };
    match Command::new(&program).arg("run").status() {
        Ok(s) => s.code().unwrap_or(1),
        Err(e) => {
            eprintln!("lpoco-health: cannot run {program}: {e}");
            2
        }
    }
}
