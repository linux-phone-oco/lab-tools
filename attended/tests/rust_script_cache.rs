//! The checks' rust-script cache is this checkout's own (backlog rust-script-cache-owned): a script a test runs
//! is built under this target folder's tmp, never in ~/.cache/rust-script, which every checkout and every lab's
//! procedures share and whose built files nothing prunes (rust-script clears only its generated projects, after
//! 7 days). Two checks started together then never build one entry, and the cache
//! ends with the target folder (`make land-check` starts it empty).
//!
//! Where rust-script builds is read from its source, rust-script 0.36.0: src/platform.rs `cache_dir()` is
//! `dirs::cache_dir()/rust-script` (XDG_CACHE_HOME on Linux), `binary_cache_path()` its `binaries`, and
//! src/main.rs `command_to_execute` runs `binaries/release/PKG_ID`, PKG the script's file name.

use std::fs;

mod common;

#[test]
fn a_script_the_checks_run_is_built_under_this_target_folder() {
    let dir = std::env::temp_dir().join(format!("lpoco-cache-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let script = dir.join("owned.rs");
    fs::write(&script, "fn main() {\n    println!(\"built\");\n}\n").unwrap();

    let o = common::quiet("rust-script")
        .arg(&script)
        .output()
        .expect("rust-script is on the lab machine");
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    assert_eq!(String::from_utf8_lossy(&o.stdout), "built\n");

    let built = common::checks_cache_home().join("rust-script/binaries/release");
    assert!(
        built.starts_with(env!("CARGO_TARGET_TMPDIR")),
        "{} is not under this target folder",
        built.display()
    );
    let ours = fs::read_dir(&built)
        .map(|entries| {
            entries
                .filter_map(Result::ok)
                .any(|e| e.file_name().to_string_lossy().starts_with("owned_"))
        })
        .unwrap_or(false);
    assert!(
        ours,
        "no owned_* binary under {}: the script was built in another cache",
        built.display()
    );
    let _ = fs::remove_dir_all(&dir);
}
