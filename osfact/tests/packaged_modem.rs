//! The proof of item lab-built-programs-into-an-alpine-root: the three modem programs Alpine v3.24 does not have as a
//! phone needs them - rmtfs answering modem_fsg_oem, tqftpserv with the short-WRQ fix and diag-router - are packages of
//! our one signed repository, and a composition that names them packs a root holding them that `osfact verify` passes.
//!
//! A lab's phone takes them only by name: a phone that has Alpine's and never named ours keeps Alpine's.
//!
//! Where each expected value comes from (a check names its source):
//! the three, the two faults of Alpine's and "eb4b9a0 or later": the item's note in linux-phone-oco/docs (2026-12-24);
//! Alpine v3.24's versions (rmtfs 1.3-r0, tqftpserv 1.1.1-r0) and the sha512 of its rmtfs.confd, rmtfs.initd,
//!   udev.rules and tqftpserv.initd: the APKBUILDs of aports branch 3.24-stable, community/rmtfs and community/tqftpserv;
//! the name qcom-diag: postmarketOS pmaports modem/qcom-diag;
//! the tqftpserv and diag commits and the two storage-table entries: google-walleye-lab build/modem-tools.nix and
//!   build/modem-tools-rmtfs-fsg-oem.patch (the builds its runs 42-46 used);
//! diag-router before rmtfs starts the modem: docs decision 2026-12-20-walleye-modem-diag-router-first;
//! one package per declaration, `name` = `pkgname`, one repository's equal keys: the conveyor's README, as
//!   tests/packaged_neard.rs has it;
//! the `P:`, `V:` and `p:` lines of an installed database: tests/fixtures/apk/installed-provider, stanzas of
//!   lib/apk/db/installed of the root this file's ignored test packed.
//!
//! The ignored test builds the three APKBUILDs as the conveyor does (abuild in alpine:3.24, for the host's own machine
//! kind, signed with a key made for the run) and packs a walleye-shaped composition from that repository, served over
//! https on this machine. It needs docker, openssl, the network, unshare with subordinate ids and Linux >= 6.7:
//!     cargo test -p osfact --test packaged_modem -- --include-ignored

use osfact::pkgformat;
use sha2::{Digest, Sha512};
use std::fs;
use std::net::{TcpListener, TcpStream};
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::Duration;

/// Our name, and the name of another's package it stands in for: Alpine's, Alpine's, postmarketOS's.
const PACKAGES: [(&str, &str); 3] = [
    ("rmtfs-fsg-oem", "rmtfs"),
    ("tqftpserv-git", "tqftpserv"),
    ("diag-router", "qcom-diag"),
];

/// The packages workflow without its comments.
fn workflow() -> String {
    read(".github/workflows/packages.yml")
        .lines()
        .filter(|l| !l.trim_start().starts_with('#'))
        .collect::<Vec<_>>()
        .join("\n")
}

fn lab_tools(file: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join(file)
}

fn read(file: &str) -> String {
    let path = lab_tools(file);
    fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

fn apkbuild(name: &str) -> String {
    read(&format!("packaging/{name}/APKBUILD"))
}

fn variable(apkbuild: &str, name: &str) -> String {
    apkbuild
        .lines()
        .find_map(|l| l.strip_prefix(&format!("{name}=")))
        .unwrap_or_else(|| panic!("APKBUILD has no {name}="))
        .trim_matches('"')
        .to_string()
}

fn sha512(text: &str) -> String {
    Sha512::digest(text.as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

#[test]
fn each_is_declared_as_a_package_of_the_one_repository_and_the_workflow_publishes_it() {
    let conveyor = |file: &str| -> toml::Value {
        toml::from_str(&read(file)).unwrap_or_else(|e| panic!("{file}: {e}"))
    };
    let health = conveyor("packaging/conveyor.toml");
    let workflow = workflow();
    for (name, _) in PACKAGES {
        let declared = conveyor(&format!("packaging/{name}/conveyor.toml"));
        let text = apkbuild(name);
        assert_eq!(declared["package"]["name"].as_str(), Some(name));
        assert_eq!(variable(&text, "pkgname"), name);
        assert_eq!(
            declared["package"]["tag-prefix"].as_str(),
            Some(format!("{name}-v").as_str())
        );
        assert_eq!(
            declared["alpine"]["apkbuild"].as_str(),
            Some(format!("packaging/{name}/APKBUILD").as_str())
        );
        for key in ["key", "release", "repo", "archs"] {
            assert_eq!(
                declared["alpine"][key], health["alpine"][key],
                "alpine.{key}"
            );
        }
        assert_eq!(declared["site"]["title"], health["site"]["title"]);
        assert!(
            text.lines().any(|l| l.starts_with("# Origin: ")),
            "{name}: the page names the origin from this line"
        );
        assert!(
            workflow
                .lines()
                .any(|l| l.contains(&format!("{name}-v*")) && l.contains("modem=")),
            "packages.yml takes a {name}-v tag as a modem package's"
        );
        assert!(
            workflow.lines().any(|l| l.contains("for p in ")
                && l.split_whitespace()
                    .any(|w| w.trim_end_matches(';') == format!("{name}-v"))),
            "a run given no tag publishes the newest {name}-v too"
        );
    }
}

#[test]
fn each_provides_the_name_it_stands_in_for_below_any_version_of_it() {
    let part: toml::Value =
        toml::from_str(&read("parts/qcom/modem-userland.toml")).expect("the commons part");
    let named: Vec<&str> = part["packages"]
        .as_array()
        .expect("packages")
        .iter()
        .filter_map(toml::Value::as_str)
        .collect();
    for of in ["rmtfs", "tqftpserv"] {
        assert!(named.contains(&of), "the commons part names {of}");
    }
    for (name, of) in PACKAGES {
        let text = apkbuild(name);
        // a version of our own would be a newer {of} to apk, and `apk upgrade` on any phone with this repository
        // would take it; it would also bring {of}'s own -openrc beside ours (install_if at its exact version)
        assert_eq!(variable(&text, "provides"), format!("{of}=0"), "{name}");
        assert!(
            variable(&text, "subpackages").contains("$pkgname-openrc"),
            "{name}: its own init script"
        );
        // osfact asks for a service's script by the name SERVICE-openrc (src/initsys.rs, Openrc), and without this a
        // root takes {of}-openrc beside ours: two packages with one /etc/init.d file (seen in the ignored test)
        let openrc = format!("openrc() {{\n\tdefault_openrc\n\tprovides=\"{of}-openrc=0\"\n}}\n");
        assert!(
            text.contains(&openrc),
            "{name}: its script stands for {of}-openrc"
        );
    }
}

#[test]
fn the_sources_are_the_ones_walleyes_runs_used_and_alpines_scripts_are_its_own() {
    assert!(
        apkbuild("tqftpserv-git").contains("_commit=eb4b9a04ff92d2753ededf32cc3b6ed287f6e29b\n")
    );
    assert!(apkbuild("diag-router").contains("_commit=29277ef0bcbe22468a3836b796dc525ba6df87f3\n"));
    let patch = read("packaging/rmtfs-fsg-oem/fsg-oem.patch");
    for entry in [
        "+\t{ \"/boot/modem_fsg_oem_1\", \"modem_fsg\", \"fsg\" },",
        "+\t{ \"/boot/modem_fsg_oem_2\", \"modem_fsg\", \"fsg\" },",
    ] {
        assert!(patch.lines().any(|l| l == entry), "the patch adds {entry}");
    }
    for (file, sum) in [
        (
            "rmtfs-fsg-oem/rmtfs.confd",
            "48d6fed02ecc6ae967f4040f1aec1b57df7851306e30bc03fe570233690b0eaf14aa2fc478aeac3f96189b7c5d8f5e846690967faf7de32ba8cefba03acd50c3",
        ),
        (
            "rmtfs-fsg-oem/rmtfs.initd",
            "712672f289b8b44072732a1ad6eceb567f0c5bc0e21c936381bc9e7175ae2fb7cf75cee86cec9989d50ff5b6b32354f1886eb7e2a4b48689b9eba4d2c5a8a670",
        ),
        (
            "rmtfs-fsg-oem/udev.rules",
            "cb2435c159d81d3a40d30e1355c82a3d560dc2df7d05fee95085bc80e492ac93a728258f2f1b463c04a964979760990c8c9176b22cb585cbec19ab285cd45440",
        ),
        (
            "tqftpserv-git/tqftpserv.initd",
            "9fde613a1ed53e633ab676e37245d40598deb4b6896c379054389adad5af9f110fcf95871fe31bad3f0ed9321ba3cee8a2160b95e56873719382f81063a85721",
        ),
    ] {
        assert_eq!(sha512(&read(&format!("packaging/{file}"))), sum, "{file}");
    }
}

#[test]
fn every_file_beside_a_recipe_is_the_one_its_sum_says() {
    for (name, _) in PACKAGES {
        let text = apkbuild(name);
        let mut beside = 0;
        for entry in fs::read_dir(lab_tools(&format!("packaging/{name}"))).expect("the folder") {
            let file = entry
                .expect("entry")
                .file_name()
                .into_string()
                .expect("name");
            if file == "APKBUILD" || file == "conveyor.toml" {
                continue;
            }
            let sum = sha512(&read(&format!("packaging/{name}/{file}")));
            assert!(
                text.contains(&format!("{sum}  {file}\n")),
                "{name}: the sha512sums line of {file} is {sum}"
            );
            beside += 1;
        }
        assert!(beside > 0, "{name} has its init script beside it");
    }
}

#[test]
fn diag_router_stands_before_rmtfs_starts_the_modem() {
    let script = read("packaging/diag-router/diag-router.initd");
    assert!(script.starts_with("#!/sbin/openrc-run\n"));
    assert!(script.lines().any(|l| l.trim() == "before rmtfs"));
    assert!(script.contains("command=\"/usr/bin/diag-router\""));
}

#[test]
fn a_package_that_provides_a_name_has_it_installed_as_apk_counts_it() {
    let database = read("osfact/tests/fixtures/apk/installed-provider");
    let installed = pkgformat::for_format("apk")
        .expect("apk")
        .installed(&database)
        .expect("the database reads");
    for (name, of) in PACKAGES {
        for had in [name, of] {
            assert!(installed.contains(had), "{had}: {installed:?}");
        }
    }
}

/// The three APKBUILDs built in alpine:3.24 as the conveyor builds them, their recorded sums held first (the conveyor
/// writes its own with `abuild checksum`), indexed and signed with a key made for this run.
fn build_repository(work: &Path) {
    let name = format!("lpoco-modem-apk-{}", std::process::id());
    let script = r#"
        trap 'chown -R "$OWNER" /out' EXIT
        apk add -q --no-cache alpine-sdk
        abuild-keygen -a -n -q
        . /root/.abuild/abuild.conf
        cp "$PACKAGER_PRIVKEY.pub" /etc/apk/keys/
        cp "$PACKAGER_PRIVKEY.pub" /out/key.pub
        basename "$PACKAGER_PRIVKEY.pub" > /out/key.name
        export REPODEST=/out
        for p in rmtfs-fsg-oem tqftpserv-git diag-router; do
            mkdir -p /w/lab-tools && cp -R "/packaging/$p" /w/lab-tools/
            cd "/w/lab-tools/$p"
            abuild -F fetch verify
            abuild -F checksum
            abuild -F deps fetch verify unpack prepare build
            abuild -F rootpkg
            abuild -F index
        done
    "#;
    // an earlier run's index is signed by its own key, which this run does not trust
    let _ = fs::remove_dir_all(work.join("lab-tools"));
    // the container is root: what it wrote goes back to whoever owns the folder, so a later run can write it again
    let owner = fs::metadata(work).expect("work");
    let run = Command::new("docker")
        .args(["run", "--rm", "--init", "--cpus", "4", "--name", &name])
        .arg("-e")
        .arg(format!("OWNER={}:{}", owner.uid(), owner.gid()))
        .arg("-v")
        .arg(format!(
            "{}:/packaging:ro",
            lab_tools("packaging").display()
        ))
        .arg("-v")
        .arg(format!("{}:/out", work.display()))
        .args(["alpine:3.24", "sh", "-euc", script])
        .output()
        .expect("docker runs");
    assert!(
        run.status.success(),
        "the packages build: {}\n{}",
        String::from_utf8_lossy(&run.stdout),
        String::from_utf8_lossy(&run.stderr)
    );
}

/// What a phone that has Alpine's two has of them after it adds the repository and upgrades.
fn upgraded_phone(work: &Path) -> String {
    let name = format!("lpoco-modem-phone-{}", std::process::id());
    let script = r#"
        cp /repo/key.pub "/etc/apk/keys/$(cat /repo/key.name)"
        apk add -q --no-cache openrc rmtfs tqftpserv
        echo /repo/lab-tools >> /etc/apk/repositories
        apk update -q
        apk upgrade -q
        apk list --installed 2>/dev/null
    "#;
    let run = Command::new("docker")
        .args(["run", "--rm", "--init", "--name", &name])
        .arg("-v")
        .arg(format!("{}:/repo:ro", work.display()))
        .args(["alpine:3.24", "sh", "-euc", script])
        .output()
        .expect("docker runs");
    let said = String::from_utf8_lossy(&run.stdout).into_owned();
    assert!(
        run.status.success(),
        "the phone upgrades: {said}\n{}",
        String::from_utf8_lossy(&run.stderr)
    );
    said
}

/// The run's repository served over https on this machine for as long as this lives: osfact takes a repository by an
/// https address only.
struct Served {
    server: Child,
    url: String,
    /// The certificates apk trusts while the root is built: the machine's own, and the server's made for this run.
    trusted: PathBuf,
}

impl Drop for Served {
    fn drop(&mut self) {
        let _ = self.server.kill();
        let _ = self.server.wait();
    }
}

fn serve(work: &Path) -> Served {
    let (key, certificate) = (work.join("tls.key"), work.join("tls.crt"));
    ran(Command::new("openssl")
        .args([
            "req", "-x509", "-newkey", "rsa:2048", "-nodes", "-days", "1",
        ])
        .args(["-subj", "/CN=localhost", "-addext"])
        .arg("subjectAltName=DNS:localhost")
        .arg("-keyout")
        .arg(&key)
        .arg("-out")
        .arg(&certificate));
    let trusted = work.join("trusted.pem");
    let mut bundle = fs::read("/etc/ssl/certs/ca-certificates.crt").expect("the machine's");
    bundle.extend(fs::read(&certificate).expect("the run's"));
    fs::write(&trusted, bundle).expect("trusted.pem");
    let free = TcpListener::bind("127.0.0.1:0").expect("a port");
    let port = free.local_addr().expect("its address").port();
    drop(free);
    let server = Command::new("openssl")
        .args(["s_server", "-quiet", "-WWW", "-accept"])
        .arg(format!("127.0.0.1:{port}"))
        .arg("-cert")
        .arg(&certificate)
        .arg("-key")
        .arg(&key)
        .current_dir(work.join("lab-tools"))
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("openssl s_server starts");
    let served = Served {
        server,
        url: format!("https://localhost:{port}"),
        trusted,
    };
    let listens = (0..100).any(|_| {
        std::thread::sleep(Duration::from_millis(50));
        TcpStream::connect(("127.0.0.1", port)).is_ok()
    });
    assert!(listens, "openssl s_server listens on port {port}");
    served
}

/// The shared Alpine distribution with our repository's address and key replaced by the run's own.
fn distribution(work: &Path, url: &str) -> PathBuf {
    let shared = read("osfact/distributions/alpine/distribution.toml");
    let (head, _) = shared.split_once("[[repository]]").expect("our repository");
    let key = fs::read_to_string(work.join("key.pub")).expect("the run's key");
    let key_name = fs::read_to_string(work.join("key.name")).expect("its name");
    let file = work.join("distribution.toml");
    fs::write(
        &file,
        format!(
            "{head}[[repository]]\nurl = \"{url}\"\nkey_name = \"{}\"\nkey = \"\"\"\n{key}\"\"\"\n",
            key_name.trim()
        ),
    )
    .expect("distribution.toml");
    file
}

/// google-walleye's declaration for the host's machine kind, its modem part as the lab's takes the three.
fn walleye_shaped(work: &Path) -> PathBuf {
    let dir = work.join("device");
    fs::create_dir_all(dir.join("parts")).expect("parts");
    let device = read("osfact/tests/fixtures/google-walleye/device.toml").replace(
        "arch = \"aarch64\"",
        &format!("arch = \"{}\"", std::env::consts::ARCH),
    );
    fs::write(dir.join("device.toml"), device).expect("device.toml");
    fs::write(
        dir.join("parts/modem.toml"),
        r#"for = "the Pixel 2's modem: mobile data and SMS through ModemManager"
needs = ["qcom/modem-userland"]
packages = ["modemmanager", "rmtfs-fsg-oem", "tqftpserv-git", "diag-router"]
services = ["modemmanager", "diag-router"]
"#,
    )
    .expect("modem.toml");
    dir.join("device.toml")
}

fn osfact(verb: &[&str], device: &Path, distro: &Path) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_osfact"));
    command
        .args(verb)
        .arg("--device")
        .arg(device)
        .arg("--distro")
        .arg(distro)
        .arg("--commons")
        .arg(lab_tools(""))
        .args(["--with", "modem"]);
    command
}

fn ran(command: &mut Command) -> String {
    let run = command.output().expect("runs");
    let said = format!(
        "{}{}",
        String::from_utf8_lossy(&run.stdout),
        String::from_utf8_lossy(&run.stderr)
    );
    assert!(run.status.success(), "{command:?}:\n{said}");
    said
}

/// One member of the root's tar.
fn member(tar: &Path, path: &str) -> Vec<u8> {
    let run = Command::new("tar")
        .arg("-xOf")
        .arg(tar)
        .arg(format!("./{path}"))
        .output()
        .expect("tar runs");
    assert!(run.status.success(), "the root has {path}");
    run.stdout
}

#[test]
#[ignore = "builds for real: docker, the network, unshare with subordinate ids, Linux >= 6.7"]
fn a_walleye_shaped_composition_packs_the_three_and_verify_passes() {
    let work = Path::new(env!("CARGO_TARGET_TMPDIR")).join("packaged-modem");
    let _ = fs::remove_dir_all(work.join("out"));
    fs::create_dir_all(&work).expect("work");
    build_repository(&work);
    let phone = upgraded_phone(&work);
    for kept in [
        "rmtfs-1.3-r",
        "rmtfs-openrc-1.3-r",
        "tqftpserv-1.1.1-r",
        "tqftpserv-openrc-1.1.1-r",
    ] {
        assert!(
            phone.lines().any(|l| l.starts_with(kept)),
            "the phone keeps Alpine's {kept}: {phone}"
        );
    }
    let repository = serve(&work);
    let distro = distribution(&work, &repository.url);
    let device = walleye_shaped(&work);
    let out = work.join("out");
    ran(osfact(&["rootfs", "now"], &device, &distro)
        .env("SSL_CERT_FILE", &repository.trusted)
        .arg("--out")
        .arg(&out));
    let tar = osfact::rootfs::root_tar(&out);
    let database = String::from_utf8(member(&tar, "lib/apk/db/installed")).expect("text");
    // kept beside the root: what tests/fixtures/apk/installed-provider was taken from
    fs::write(work.join("installed"), &database).expect("the database kept");
    let said = ran(osfact(&["verify"], &device, &distro)
        .arg("--root")
        .arg(&tar));
    println!("{said}");

    let versions = pkgformat::for_format("apk")
        .expect("apk")
        .installed_versions(&database)
        .expect("versions");
    for (name, of) in PACKAGES {
        assert!(versions.contains_key(name), "{name} is installed");
        assert!(
            !versions.contains_key(of),
            "{of} is not installed beside it"
        );
    }
    let holds = |path: &str, words: &str| {
        member(&tar, path)
            .windows(words.len())
            .any(|w| w == words.as_bytes())
    };
    for entry in ["/boot/modem_fsg_oem_1", "/boot/modem_fsg_oem_2"] {
        assert!(holds("usr/bin/rmtfs", entry), "rmtfs answers {entry}");
    }
    assert!(!member(&tar, "usr/bin/diag-router").is_empty());
    assert!(holds("etc/init.d/diag-router", "before rmtfs"));
}
