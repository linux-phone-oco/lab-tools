//! The suite check lab-pieces (backlog health-reports-pieces): the phone reports what lab pieces it holds -
//! each declared file's git blob id and each lab-tools package's version, one row apiece, reading only.
//! Run here against a made-up phone under LPOCO_HEALTH_ROOT with a made-up `apk` or `dpkg-query`; the blob id is
//! the one `git hash-object` gives for the same file. `lpoco host check` compares these rows with what the lab
//! pins (backlog phone-pieces-drift-named).

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

const CHECK: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/suite/checks/base/94-lab-pieces.sh"
);
const LIB: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/suite/lib.sh");

fn phone(name: &str, env: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!("pieces-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(root.join("etc/lpoco-health")).unwrap();
    fs::create_dir_all(root.join("bin")).unwrap();
    fs::write(root.join("etc/lpoco-health/health.env"), env).unwrap();
    // an apk that says what the phone's database says
    let apk = root.join("bin/apk");
    fs::write(
        &apk,
        "#!/bin/sh\n[ \"$1 $2\" = 'list --installed' ] || exit 2\n\
         echo 'musl-1.2.5-r9 aarch64 {musl} (MIT) [installed]'\n\
         echo 'lpoco-health-0.12.1-r0 aarch64 {lpoco-health} (MIT OR Apache-2.0) [installed]'\n",
    )
    .unwrap();
    assert!(Command::new("chmod")
        .arg("755")
        .arg(&apk)
        .status()
        .unwrap()
        .success());
    root
}

fn run(root: &Path) -> String {
    let o = Command::new("timeout")
        .args(["20", "sh", CHECK])
        .env("LPOCO_HEALTH_ROOT", root)
        .env("LPOCO_HEALTH_LIB", LIB)
        .env(
            "PATH",
            format!(
                "{}:{}",
                root.join("bin").display(),
                std::env::var("PATH").unwrap()
            ),
        )
        .output()
        .unwrap();
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    String::from_utf8_lossy(&o.stdout).into_owned()
}

fn git_blob(file: &Path) -> String {
    let o = Command::new("git")
        .arg("hash-object")
        .arg(file)
        .output()
        .unwrap();
    String::from_utf8_lossy(&o.stdout).trim().to_string()
}

#[test]
fn a_declared_file_and_a_package_each_report_a_row() {
    let root = phone(
        "both",
        "PIECE_FILES='/etc/lpoco/awake.conf'\nPIECE_PACKAGES='lpoco-health'\n",
    );
    fs::create_dir_all(root.join("etc/lpoco")).unwrap();
    // a body with a NUL and no final newline: the blob id is of the bytes, not of the lines
    fs::write(root.join("etc/lpoco/awake.conf"), b"gate=one\0two").unwrap();
    let out = run(&root);
    let blob = git_blob(&root.join("etc/lpoco/awake.conf"));
    assert_eq!(blob.len(), 40, "git hash-object gives a blob id");
    let rows: Vec<&str> = out.lines().collect();
    assert_eq!(rows.len(), 2, "one row per file and per package: {out}");
    assert!(
        rows.iter().any(
            |r| r.starts_with("pass piece-file:/etc/lpoco/awake.conf lab-pieces ")
                && r.ends_with(&format!("/etc/lpoco/awake.conf {blob}"))
        ),
        "{out}"
    );
    assert!(
        rows.iter().any(
            |r| r.starts_with("pass piece-package-lpoco-health lab-pieces ")
                && r.ends_with("lpoco-health 0.12.1-r0")
        ),
        "{out}"
    );
}

#[test]
fn a_file_or_package_the_phone_lacks_is_named_missing() {
    let root = phone(
        "lacks",
        "PIECE_FILES='/etc/nowhere'\nPIECE_PACKAGES='lpoco-ghost'\n",
    );
    let out = run(&root);
    assert!(out.contains("/etc/nowhere missing"), "{out}");
    assert!(out.contains("lpoco-ghost missing"), "{out}");
}

#[test]
fn unsaid_the_lab_tools_package_is_the_one_reported() {
    let root = phone("plain", "DEVICE='p'\n");
    let out = run(&root);
    assert!(out.contains("lpoco-health 0.12.1-r0"), "{out}");
    assert_eq!(out.lines().count(), 1, "{out}");
}

#[test]
fn a_declared_user_config_reports_its_blob_and_its_package_defaults_and_an_undeclared_one_is_not_read(
) {
    let root = phone(
        "config",
        "PIECE_CONFIGS='/home/u/hook.sh=/usr/share/x/hook.sh /home/u/profile /home/u/gone=/usr/share/x/gone'\n",
    );
    fs::create_dir_all(root.join("home/u")).unwrap();
    fs::create_dir_all(root.join("usr/share/x")).unwrap();
    fs::write(root.join("home/u/hook.sh"), b"edited\n").unwrap();
    fs::write(root.join("usr/share/x/hook.sh"), b"shipped\n").unwrap();
    fs::write(root.join("home/u/profile"), b"export X=1\n").unwrap();
    fs::write(root.join("home/u/undeclared"), b"never read\n").unwrap();
    let out = run(&root);
    let b = |p: &str| git_blob(&root.join(p));
    assert!(
        out.contains(&format!(
            "/home/u/hook.sh {} {}",
            b("home/u/hook.sh"),
            b("usr/share/x/hook.sh")
        )),
        "{out}"
    );
    assert!(
        out.contains(&format!("/home/u/profile {} -", b("home/u/profile"))),
        "against the base's copy there is no default blob: {out}"
    );
    assert!(out.contains("/home/u/gone missing missing"), "{out}");
    assert!(!out.contains("undeclared"), "{out}");
}

/// What `dpkg-query -W lpoco-health` printed on surya's packed Debian root (trixie, run in a virtual machine):
/// linux-phone-oco/surya-lab ac83a71, research/surya-bare-root-first-boot/2026-12-23-root-health-vm/output.txt,
/// line 11 - name, a tab, the version.
const SURYA_DPKG: &str = "lpoco-health\t0.64.2";

/// The format the check asks dpkg in: surya-lab's debian/in-the-root.sh asks its root the same one.
const DPKG_FORMAT: &str = "${Package} ${Version} ${db:Status-Status}\\n";

/// One row of dpkg's answer in `DPKG_FORMAT` for surya's captured package, with a status word of dpkg-query(1):
/// `installed`, or `config-files` for a removed package that left its configuration behind.
fn dpkg_row(status: &str) -> String {
    let (name, version) = SURYA_DPKG.split_once('\t').unwrap();
    format!("{name} {version} {status}")
}

/// A made-up root's `bin/NAME` running `body` under sh.
fn stub(root: &Path, name: &str, body: &str) {
    let tool = root.join("bin").join(name);
    let _ = fs::remove_file(&tool);
    fs::write(&tool, format!("#!/bin/sh\n{body}\n")).unwrap();
    assert!(Command::new("chmod")
        .arg("755")
        .arg(&tool)
        .status()
        .unwrap()
        .success());
}

/// A `dpkg-query` that answers the one question the check asks with these rows.
fn dpkg_query(root: &Path, rows: &[String]) {
    let rows: String = rows.iter().map(|r| format!(" '{r}'")).collect();
    stub(
        root,
        "dpkg-query",
        &format!(
            "[ \"$1 $2\" = '-W -f' ] && [ \"$3\" = '{DPKG_FORMAT}' ] || exit 2\nprintf '%s\\n'{rows}"
        ),
    );
}

/// The file a package tool keeps its database in (osfact's adapters, osfact/src/apk.rs and deb.rs, `database`).
const APK_DATABASE: &str = "lib/apk/db/installed";
const DPKG_DATABASE: &str = "var/lib/dpkg/status";

/// Gives the root a database; the check asks the tool about it and never reads the file itself.
fn database(root: &Path, at: &str) {
    let file = root.join(at);
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(file, b"held\n").unwrap();
}

/// A root with no package tool of its own, and a PATH that reaches none of the host's: only what the check
/// itself runs.
fn bare(name: &str) -> PathBuf {
    let root = phone(name, "DEVICE='p'\n");
    fs::remove_file(root.join("bin/apk")).unwrap();
    for tool in ["awk", "tr"] {
        let o = Command::new("sh")
            .args(["-c", &format!("command -v {tool}")])
            .output()
            .unwrap();
        let host = String::from_utf8(o.stdout).unwrap();
        std::os::unix::fs::symlink(host.trim(), root.join("bin").join(tool)).unwrap();
    }
    root
}

/// The check with nothing but the root's own `bin` on the PATH.
fn run_alone(root: &Path) -> String {
    let path = format!("PATH={}", root.join("bin").display());
    let o = Command::new("timeout")
        .args(["20", "env", &path, "/bin/sh", CHECK])
        .env("LPOCO_HEALTH_ROOT", root)
        .env("LPOCO_HEALTH_LIB", LIB)
        .output()
        .unwrap();
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    String::from_utf8_lossy(&o.stdout).into_owned()
}

#[test]
fn a_debian_root_reports_the_version_dpkg_holds() {
    let root = bare("debian");
    dpkg_query(&root, &[dpkg_row("installed")]);
    database(&root, DPKG_DATABASE);
    assert_eq!(
        run_alone(&root),
        "pass piece-package-lpoco-health lab-pieces lpoco-health 0.64.2\n"
    );
}

#[test]
fn a_package_dpkg_has_removed_is_named_missing_though_its_version_is_still_listed() {
    let root = bare("removed");
    dpkg_query(&root, &[dpkg_row("config-files")]);
    database(&root, DPKG_DATABASE);
    assert_eq!(
        run_alone(&root),
        "pass piece-package-lpoco-health lab-pieces lpoco-health missing\n"
    );
}

/// The one row of a root whose packages cannot be asked, whatever the reason said.
fn assert_not_known(out: &str) {
    assert_eq!(out.lines().count(), 1, "{out}");
    assert!(
        out.starts_with("skip piece-packages lab-pieces ")
            && out.ends_with(": the packages are not known\n"),
        "{out}"
    );
}

#[test]
fn a_root_with_no_package_tool_says_not_known_and_no_row_says_missing() {
    assert_not_known(&run_alone(&bare("neither")));
}

#[test]
fn a_package_tool_that_fails_says_not_known_and_no_row_says_missing() {
    let apk = bare("apk-fails");
    stub(&apk, "apk", "exit 1");
    assert_not_known(&run_alone(&apk));
    let dpkg = bare("dpkg-fails");
    stub(&dpkg, "dpkg-query", "exit 2");
    database(&dpkg, DPKG_DATABASE);
    assert_not_known(&run_alone(&dpkg));
    // dpkg's database and no dpkg-query: apk, which would answer, holds nothing of this root's
    let no_query = bare("dpkg-without-query");
    stub(&no_query, "apk", "exit 0");
    database(&no_query, DPKG_DATABASE);
    assert_not_known(&run_alone(&no_query));
}

#[test]
fn a_root_with_both_programs_is_asked_by_the_one_whose_database_it_holds() {
    // a Debian root that also carries the apk program, with no apk database
    let debian = phone("debian-with-apk", "DEVICE='p'\n");
    dpkg_query(&debian, &[dpkg_row("installed")]);
    database(&debian, DPKG_DATABASE);
    let out = run(&debian);
    assert!(out.ends_with("lpoco-health 0.64.2\n"), "{out}");

    // an Alpine root that also carries the dpkg program: no dpkg database, an empty one, or one in use
    for (name, dpkg_holds) in [
        ("alpine-no-dpkg-database", None),
        ("alpine-empty-dpkg", Some("")),
        ("alpine-used-dpkg", Some("held\n")),
    ] {
        let alpine = phone(name, "DEVICE='p'\n");
        dpkg_query(&alpine, &[dpkg_row("installed")]);
        database(&alpine, APK_DATABASE);
        if let Some(holds) = dpkg_holds {
            database(&alpine, DPKG_DATABASE);
            fs::write(alpine.join(DPKG_DATABASE), holds).unwrap();
        }
        let out = run(&alpine);
        assert!(out.ends_with("lpoco-health 0.12.1-r0\n"), "{name}: {out}");
    }
}
