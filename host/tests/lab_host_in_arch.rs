//! The two packages of the lab host's system files, installed and taken back in a throwaway Arch: a container that
//! boots systemd, with a local repository standing in for `[grenudi]` (not signed), the public package built from its PKGBUILD

//! as the conveyor builds it, and the values package and every root line as `lpoco host` writes and prints them.
//! The phone, its serial, its addresses (192.0.2.0/24, RFC 5737) and the lab user are made up.
//!
//! Run it: `make land-check-lab-host-arch` (CI's job of that name). It needs docker and the network, and nothing as
//! root on the machine that runs it: the container is not privileged, except on a GitHub-hosted runner, whose docker
//! has no lesser way to boot systemd and which is thrown away.

use std::collections::{BTreeMap, BTreeSet};
use std::io::Write;
use std::process::{Command, Stdio};

const IMAGE: &str = "archlinux:latest";
const USER: &str = "trialuser";
const SERIAL: &str = "example-serial-0001";
const LABEL: &str = "Phone: Example (example)";
/// What of the made lab no public file may say.
const LAB_VALUES: [&str; 6] = [SERIAL, "192.0.2.", USER, LABEL, "example-phone", "phone0"];

const RULES: &str = "/usr/lib/udev/rules.d/70-lpoco-example-phone.rules";
const PROFILE: &str = "/usr/lib/NetworkManager/system-connections/phone0.nmconnection";
const POLKIT: &str = "/usr/share/polkit-1/rules.d/50-lpoco.rules";
const MODULES: &str = "/usr/lib/modules-load.d/lpoco.conf";
const HELPER: &str = "/usr/lib/lpoco-lab-host/lpoco-share";
const UNIT: &str = "/usr/lib/systemd/system/lpoco-share@.service";
const LICENSE: &str = "/usr/share/licenses/lpoco-lab-host/LICENSE";

const OLD_RULES: &str = "/etc/udev/rules.d/70-lpoco-example-phone.rules";
const OLD_PROFILE: &str = "/etc/NetworkManager/system-connections/phone0.nmconnection";
const OLD_POLKIT: &str = "/etc/polkit-1/rules.d/50-lpoco.rules";
const OLD_MODULES: &str = "/etc/modules-load.d/lpoco.conf";
const OLD_HELPER: &str = "/usr/local/libexec/lpoco-share";
const OLD_UNIT: &str = "/etc/systemd/system/lpoco-share@.service";
const OLD: [&str; 6] = [
    OLD_RULES,
    OLD_PROFILE,
    OLD_POLKIT,
    OLD_MODULES,
    OLD_HELPER,
    OLD_UNIT,
];

/// Files of the admin's own beside the lab's, which no step may touch.
const BYSTANDERS: [&str; 2] = [
    "/etc/udev/rules.d/99-bystander.rules",
    "/etc/NetworkManager/system-connections/bystander.nmconnection",
];

#[test]
#[ignore = "needs docker and the network: it boots a throwaway Arch container and installs into it"]
fn the_lab_host_installs_and_is_taken_back_in_a_throwaway_arch() {
    let arch = Arch::boot();
    arch.install_what_the_trial_needs();
    arch.build_and_serve_the_public_package();
    arch.start_the_system_services();
    arch.make_the_lab();

    let step = arch.prepare();
    arch.lay_down_what_the_previous_release_wrote();
    let before = arch.files();
    let step_with_old_files = arch.prepare();
    assert_ne!(step, step_with_old_files, "the old files are in the line");
    arch.run_as_printed(&step_with_old_files);
    let first = arch.installed_version();
    arch.say_what_pacman_says();
    arch.the_old_files_are_gone_and_nothing_else_was_touched(&before);
    arch.the_installed_files_pass_their_own_checkers();
    arch.check_finds_both_as_declared();

    arch.network_manager_needs_the_reload();
    arch.a_hand_changed_profile_is_found_and_put_back();
    arch.a_changed_declaration_is_a_newer_version(&first);
    arch.revoke_takes_the_values_back_and_leaves_the_public_package(&before);
    arch.removing_the_public_package_leaves_nothing(&before);
}

/// The container: removed when dropped, and by its own timer should the test never get there.
struct Arch {
    name: String,
}

/// What a command in the container said: its exit status, and both streams together.
struct Said {
    status: i32,
    text: String,
}

fn docker(args: &[&str], stdin: &str) -> Said {
    let mut child = Command::new("docker")
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("docker");
    child
        .stdin
        .take()
        .unwrap()
        .write_all(stdin.as_bytes())
        .unwrap();
    let o = child.wait_with_output().unwrap();
    Said {
        status: o.status.code().unwrap_or(-1),
        text: String::from_utf8_lossy(&[o.stdout, o.stderr].concat()).into_owned(),
    }
}

fn repo() -> String {
    let host = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    host.parent().unwrap().display().to_string()
}

impl Arch {
    fn boot() -> Arch {
        let name = format!("lpoco-lab-host-trial-{}", std::process::id());
        let program = format!("{}:/opt/lpoco-host:ro", env!("CARGO_BIN_EXE_lpoco-host"));
        let recipe = format!("{}/packaging/arch/lpoco-lab-host:/src/pkg:ro", repo());
        let license = format!("{}/LICENSE:/src/LICENSE:ro", repo());
        let mut args = vec![
            "run",
            "-d",
            "--rm",
            "--name",
            &name,
            "--cgroupns=private",
            "--tmpfs",
            "/run",
            "--tmpfs",
            "/tmp:exec",
            "-v",
            &program,
            "-v",
            &recipe,
            "-v",
            &license,
        ];
        // a program a nix toolchain built asks for its loader there
        if std::path::Path::new("/nix/store").is_dir() {
            args.extend(["-v", "/nix/store:/nix/store:ro"]);
        }
        if std::env::var("RUNNER_ENVIRONMENT").as_deref() == Ok("github-hosted") {
            args.push("--privileged");
        } else {
            args.extend(["--security-opt", "writable-cgroups=true"]);
        }
        args.extend([IMAGE, "/usr/lib/systemd/systemd"]);
        let run = docker(&args, "");
        assert_eq!(run.status, 0, "{}", run.text);
        let arch = Arch { name: name.clone() };
        let digest = docker(
            &[
                "image",
                "inspect",
                "--format",
                "{{index .RepoDigests 0}}",
                IMAGE,
            ],
            "",
        );
        println!("image: {}", digest.text.trim());
        // `degraded` is booted too: the container cannot start every unit of a machine
        let up = arch.root(
            "for i in $(seq 60); do s=$(systemctl is-system-running 2>/dev/null || true); case $s in running|degraded) echo $s; exit 0;; esac; sleep 1; done; exit 1",
        );
        println!("systemd: {}", up.trim());
        arch.root("systemd-run --on-active=25m /usr/bin/systemctl poweroff");
        arch
    }

    fn try_root(&self, script: &str) -> Said {
        docker(&["exec", "-i", &self.name, "sh", "-eu"], script)
    }

    /// Runs `script` as root in the container; it must succeed.
    fn root(&self, script: &str) -> String {
        let said = self.try_root(script);
        assert_eq!(said.status, 0, "{script}\n{}", said.text);
        said.text
    }

    /// Runs `script` as the lab user, with the lab declared and a `systemctl` that answers for a user bus the
    /// container has none of.
    fn user(&self, script: &str) -> Said {
        let home = format!("HOME=/home/{USER}");
        let user = format!("USER={USER}");
        // /usr/local/bin is where the udevadm stand-in is, when one is needed
        let path = format!("PATH=/home/{USER}/stubs:/usr/local/bin:/usr/bin");

        let lab = format!("LPOCO_LAB=/home/{USER}/lab/lab.toml");
        let args = [
            "exec", "-i", "-u", USER, "-e", &home, "-e", &user, "-e", &path, "-e", &lab, "-w",
            "/tmp", &self.name, "sh", "-eu",
        ];
        docker(&args, script)
    }

    fn put(&self, path: &str, mode: &str, content: &str) {
        let script =
            format!("mkdir -p \"$(dirname '{path}')\" && cat > '{path}' && chmod {mode} '{path}'");
        let said = docker(&["exec", "-i", &self.name, "sh", "-euc", &script], content);
        assert_eq!(said.status, 0, "{path}: {}", said.text);
    }

    fn install_what_the_trial_needs(&self) {
        self.root("pacman -Syu --noconfirm --noprogressbar --needed base-devel namcap sudo networkmanager dbus polkit iproute2 nftables procps-ng gawk grep");
    }

    fn build_and_serve_the_public_package(&self) {
        self.root("useradd -m builder && cp -r /src/pkg /home/builder/pkg && cp /src/LICENSE /home/builder/pkg/LICENSE && chown -R builder /home/builder/pkg");
        let built = self.root("cd /home/builder/pkg && su builder -c 'makepkg --noconfirm' && namcap PKGBUILD *.pkg.tar.zst");
        println!("makepkg and namcap:\n{built}");
        assert!(!built.contains(" E: "), "namcap: {built}");
        let out = self.root("mkdir -p /tmp/public && bsdtar -xf /home/builder/pkg/*.pkg.tar.zst -C /tmp/public && cd /tmp/public && find . -type f | sort");
        println!("public package holds:\n{out}");
        for value in LAB_VALUES {
            let found = self.try_root(&format!("grep -rIlF -e '{value}' /tmp/public"));
            assert_eq!(
                found.status, 1,
                "{value} in the public package: {}",
                found.text
            );
        }
        self.root("mkdir -p /var/lib/trial-repo && cp /home/builder/pkg/*.pkg.tar.zst /var/lib/trial-repo/ && repo-add -q /var/lib/trial-repo/grenudi.db.tar.gz /var/lib/trial-repo/*.pkg.tar.zst");
        self.root("printf '\\n[grenudi]\\nSigLevel = Optional TrustAll\\nServer = file:///var/lib/trial-repo\\n' >> /etc/pacman.conf && pacman -Sy --noprogressbar");
    }

    /// The system bus, NetworkManager and udev, so that the reloads the line asks for have someone to answer.
    fn start_the_system_services(&self) {
        self.root("systemctl mask --now dbus.socket dbus.service dbus-broker.service && mkdir -p /run/dbus && dbus-daemon --system --fork && NetworkManager");
        self.root("for i in $(seq 30); do nmcli general status >/dev/null 2>&1 && exit 0; sleep 1; done; exit 1");
        self.start_udev_or_stand_in();
    }

    /// udevd watches devices with fanotify (systemd 263), which an unprivileged container is refused: there the
    /// line's `udevadm control --reload` is answered by a stand-in, and said to be.
    fn start_udev_or_stand_in(&self) {
        let real = self.try_root(
            "/usr/lib/systemd/systemd-udevd --daemon && sleep 3 && udevadm control --reload",
        );
        if real.status == 0 {
            println!("udevd: running, the line's `udevadm control --reload` is its own");
            return;
        }
        println!("udevd: NOT SHOWN, it does not run in this container: {}\n`udevadm control --reload` in the line is answered by a stand-in", real.text.trim());
        self.put(
            "/usr/local/bin/udevadm",
            "0755",
            "#!/bin/sh\n[ \"$*\" = 'control --reload' ] && { echo 'udevadm: a stand-in, no udevd runs here'; exit 0; }\nexec /usr/bin/udevadm \"$@\"\n",
        );
    }

    fn make_the_lab(&self) {
        self.root(&format!(
            "useradd -m {USER} && echo '{USER} ALL=(ALL) NOPASSWD: ALL' > /etc/sudoers.d/trial && chmod 0440 /etc/sudoers.d/trial"
        ));
        let device = format!(
            "[device]\ncodename = \"example-phone\"\n[connection]\nuser = \"u\"\naddresses = [\"192.0.2.1\"]\nshell_port = 23\n[host]\nmodules = [\"cdc_acm\"]\n[[host.gadget]]\nserial = \"{SERIAL}\"\naccess = [\"tty\"]\nnet_name = \"phone0\"\nnet_address = \"192.0.2.2/24\"\nnet_label = \"{LABEL}\"\n"
        );
        let lab = format!("devices = \"/home/{USER}/lab/devs/*/device.toml\"\n");
        self.put(
            &format!("/home/{USER}/lab/devs/example-phone/device.toml"),
            "0644",
            &device,
        );
        self.put(&format!("/home/{USER}/lab/lab.toml"), "0644", &lab);
        self.put(
            &format!("/home/{USER}/stubs/systemctl"),
            "0755",
            "#!/bin/sh\nexit 0\n",
        );
        self.root(&format!("chown -R {USER}: /home/{USER}"));
    }

    /// `prepare now` as the lab user: the root line it prints.
    fn prepare(&self) -> String {
        let said = self.user("/opt/lpoco-host prepare now");
        println!("$ lpoco host prepare now\n{}", said.text);
        assert_eq!(said.status, 1, "a root step is open: {}", said.text);
        assert!(!said.text.contains(SERIAL), "{}", said.text);
        line(&said.text)
    }

    /// The files a host of the release before the packages has in /etc and /usr/local, with the texts captured from
    /// it where its texts were its own (`fixtures/today`), else the declared ones, and files of the admin's beside.
    fn lay_down_what_the_previous_release_wrote(&self) {
        let file = self.root(&format!("ls /home/{USER}/.cache/lpoco-host/package/*"));
        self.root(&format!(
            "mkdir -p /tmp/declared && bsdtar -xf {} -C /tmp/declared",
            file.trim()
        ));
        for (old, new, mode) in [
            (OLD_RULES, RULES, "0644"),
            (OLD_PROFILE, PROFILE, "0600"),
            (OLD_MODULES, MODULES, "0644"),
        ] {
            self.root(&format!(
                "mkdir -p $(dirname {old}) && install -m {mode} /tmp/declared{new} {old}"
            ));
        }
        self.put(
            OLD_UNIT,
            "0644",
            include_str!("fixtures/today/lpoco-share@.service"),
        );
        self.put(
            OLD_HELPER,
            "0755",
            include_str!("fixtures/today/lpoco-share"),
        );
        self.put(
            OLD_POLKIT,
            "0644",
            include_str!("fixtures/today/50-lpoco.rules"),
        );
        self.put(BYSTANDERS[0], "0644", "# the admin's own\n");
        self.put(
            BYSTANDERS[1],
            "0600",
            "[connection]\nid=bystander\ntype=dummy\ninterface-name=bystander0\n",
        );
        self.root("udevadm control --reload && systemctl daemon-reload && nmcli connection reload");
        let shown = self.profiles();
        println!("NetworkManager before:\n{shown}");
        assert!(shown.contains(&listed_as(OLD_PROFILE)), "{shown}");
    }

    /// Every file and link under /etc and /usr, with its mode, size and time.
    fn files(&self) -> BTreeMap<String, String> {
        self.root("find /etc /usr \\( -type f -o -type l \\) -printf '%p|%y %m %s %T@\\n'")
            .lines()
            .filter_map(|l| l.split_once('|'))
            // the loader's cache and the resolver file are rewritten by the system itself
            .filter(|(p, _)| !["/etc/ld.so.cache", "/etc/resolv.conf"].contains(p))
            .map(|(p, a)| (p.to_string(), a.to_string()))
            .collect()
    }

    /// The printed line, exactly, as the lab user at a terminal who answers yes.
    fn run_as_printed(&self, line: &str) {
        self.put("/tmp/step.sh", "0644", &format!("{line}\n"));
        let said = self.user("yes | sh -e /tmp/step.sh");
        println!("$ {line}\n{}", said.text);
        assert_eq!(said.status, 0, "{}", said.text);
    }

    fn installed_version(&self) -> String {
        let said = self.root("pacman -Q lpoco-lab-host-values");
        said.split_whitespace()
            .nth(1)
            .expect("a version")
            .to_string()
    }

    fn say_what_pacman_says(&self) {
        for query in [
            "pacman -Qi lpoco-lab-host lpoco-lab-host-values",
            "pacman -Ql lpoco-lab-host lpoco-lab-host-values",
            "pacman -Qm",
        ] {
            println!("$ {query}\n{}", self.root(query));
        }
        let foreign = self.root("pacman -Qmq");
        assert_eq!(
            foreign.trim(),
            "lpoco-lab-host-values",
            "the public one is the repository's"
        );
        for name in ["lpoco-lab-host", "lpoco-lab-host-values"] {
            let checked = self.root(&format!("pacman -Qkk {name}"));
            println!("$ pacman -Qkk {name}\n{checked}");
            assert!(checked.contains(" 0 altered files"), "{checked}");
        }
        let modes = self.root(&format!("stat -c '%a %U:%G %n' {PROFILE} {RULES} {POLKIT} {MODULES} {HELPER} {UNIT} /home/{USER}/.cache/lpoco-host/package /home/{USER}/.cache/lpoco-host/package/*"));
        println!("modes:\n{modes}");
        for (mode, path) in [
            ("600 root:root", PROFILE),
            ("644 root:root", RULES),
            ("755 root:root", HELPER),
        ] {
            assert!(modes.contains(&format!("{mode} {path}\n")), "{modes}");
        }
        assert!(
            modes.contains(&format!(
                "700 {USER}:{USER} /home/{USER}/.cache/lpoco-host/package\n"
            )) && modes.contains(&format!(
                "600 {USER}:{USER} /home/{USER}/.cache/lpoco-host/package/"
            )),
            "{modes}"
        );
    }

    fn the_old_files_are_gone_and_nothing_else_was_touched(
        &self,
        before: &BTreeMap<String, String>,
    ) {
        let after = self.files();
        let paths = |m: &BTreeMap<String, String>| m.keys().cloned().collect::<BTreeSet<_>>();
        let added: BTreeSet<_> = paths(&after).difference(&paths(before)).cloned().collect();
        let gone: BTreeSet<_> = paths(before).difference(&paths(&after)).cloned().collect();
        let changed: Vec<_> = before
            .iter()
            .filter(|(p, a)| after.get(*p).is_some_and(|b| b != *a))
            .map(|(p, _)| p)
            .collect();
        println!("added: {added:#?}\ngone: {gone:#?}\nchanged: {changed:#?}");
        let want = |v: &[&str]| v.iter().map(|p| p.to_string()).collect::<BTreeSet<_>>();
        assert_eq!(
            added,
            want(&[PROFILE, RULES, POLKIT, MODULES, HELPER, UNIT, LICENSE])
        );
        assert_eq!(gone, want(&OLD));
        assert!(changed.is_empty(), "{changed:?}");
    }

    fn the_installed_files_pass_their_own_checkers(&self) {
        // the group of the rule is looked up: past userdbd, which answers ENOPKG in an unprivileged container
        let udev = self.root(&format!(
            "SYSTEMD_BYPASS_USERDB=1 udevadm verify {RULES} 2>&1"
        ));
        println!("$ udevadm verify\n{udev}");
        let unit = self.try_root("systemd-analyze verify lpoco-share@usb0--eth0.service 2>&1");
        println!("$ systemd-analyze verify ({}):\n{}", unit.status, unit.text);
        assert!(!unit.text.contains("lpoco"), "{}", unit.text);
        let shown = self.profiles();
        println!("NetworkManager after the line:\n{shown}");
        assert!(shown.contains(&listed_as(PROFILE)), "{shown}");

        assert!(!shown.contains(OLD_PROFILE), "{shown}");
    }

    fn profiles(&self) -> String {
        self.root("nmcli -t -f NAME,FILENAME connection show")
    }

    fn check(&self) -> Said {
        let said = self.user("/opt/lpoco-host check");
        println!("$ lpoco host check ({})\n{}", said.status, said.text);
        said
    }

    /// The line has closed the difference: neither `prepare now` nor `check` asks for a root step again.
    fn nothing_is_left_to_do(&self) -> String {
        let prepared = self.user("/opt/lpoco-host prepare now");
        println!("$ lpoco host prepare now\n{}", prepared.text);
        assert!(
            prepared.status == 0 && prepared.text.lines().any(|l| l == "open root steps: 0"),
            "{}",
            prepared.text
        );
        let checked = self.check();
        assert!(
            checked.status == 0 && !checked.text.contains("root: open"),
            "{}",
            checked.text
        );
        checked.text
    }

    fn check_finds_both_as_declared(&self) {
        let said = self.nothing_is_left_to_do();
        let version = self.installed_version();
        for want in [
            format!("package lpoco-lab-host-values: ok, {version} installed as declared"),
            "package lpoco-lab-host: ok, 1-1 installed".to_string(),
        ] {
            assert!(said.lines().any(|l| l == want), "{want}: {said}");
        }
    }

    /// The values package installed with and without its scriptlet: what NetworkManager lists before and after
    /// `nmcli connection reload`.
    fn network_manager_needs_the_reload(&self) {
        let file = self.root(&format!("ls /home/{USER}/.cache/lpoco-host/package/*"));
        let file = file.trim();
        let listed = || self.profiles().contains(PROFILE);
        self.root("pacman -R --noconfirm lpoco-lab-host-values");
        println!("removed with its scriptlet, listed: {}", listed());
        assert!(!listed(), "post_remove reloads");
        self.root(&format!("pacman -U --noconfirm --noscriptlet {file}"));
        println!(
            "installed with --noscriptlet, listed without a reload: {}",
            listed()
        );
        assert!(!listed(), "NetworkManager does not watch the folder");
        self.root("nmcli connection reload");
        println!("after `nmcli connection reload`, listed: {}", listed());
        assert!(listed());
        self.root("pacman -R --noconfirm lpoco-lab-host-values");
        self.root(&format!("pacman -U --noconfirm {file}"));
        println!(
            "installed with its scriptlet, listed with no reload by hand: {}",
            listed()
        );
        assert!(listed(), "post_install reloads");
    }

    fn a_hand_changed_profile_is_found_and_put_back(&self) {
        self.root(&format!("echo '# changed by hand' >> {PROFILE}"));
        let said = self.check().text;
        let want = format!("package lpoco-lab-host-values: FAIL, {PROFILE} (");
        let fail = said
            .lines()
            .find(|l| l.starts_with(&want))
            .unwrap_or_else(|| panic!("{said}"));
        // the line names the command that puts the declared file back
        let again = fail.split('`').nth(1).unwrap_or_else(|| panic!("{fail}"));
        self.run_as_printed(again);
        let checked = self.root("pacman -Qkk lpoco-lab-host-values");
        assert!(checked.contains(" 0 altered files"), "{checked}");
    }

    /// Twice: the second with declaring files that say an older time than the installed version's, as an older
    /// commit checked out would.
    fn a_changed_declaration_is_a_newer_version(&self, first: &str) {
        let mut was = first.to_string();
        let device = format!("/home/{USER}/lab/devs/example-phone/device.toml");
        let older = format!("touch -d @1000000000 /home/{USER}/lab/lab.toml {device}");
        for (from, to, touch) in [
            ("192.0.2.2/24", "192.0.2.3/24", "true"),
            ("192.0.2.3/24", "192.0.2.4/24", older.as_str()),
        ] {
            self.root(&format!("sed -i 's|{from}|{to}|' {device} && {touch}"));
            let step = self.prepare();
            assert!(
                !step.contains("pacman -S"),
                "the public one is there: {step}"
            );
            self.run_as_printed(&step);
            let now = self.installed_version();
            let newer = self.root(&format!("vercmp {now} {was}"));
            println!("vercmp {now} {was}: {}", newer.trim());
            assert_eq!(newer.trim(), "1", "{was} then {now}");
            self.nothing_is_left_to_do();
            was = now;
        }
    }

    fn revoke_takes_the_values_back_and_leaves_the_public_package(
        &self,
        before: &BTreeMap<String, String>,
    ) {
        let said = self.user("/opt/lpoco-host revoke");
        println!("$ lpoco host revoke\n{}", said.text);
        assert_eq!(said.status, 0, "{}", said.text);
        assert!(
            said.text.contains("package lpoco-lab-host stays"),
            "{}",
            said.text
        );
        self.run_as_printed(&line(&said.text));
        assert_eq!(self.try_root("pacman -Q lpoco-lab-host-values").status, 1);
        let checked = self.root("pacman -Qkk lpoco-lab-host");
        println!("$ pacman -Qkk lpoco-lab-host\n{checked}");
        assert!(checked.contains(" 0 altered files"), "{checked}");
        let shown = self.profiles();
        println!("NetworkManager after revoke:\n{shown}");
        assert!(!shown.contains("phone0"), "{shown}");
        let left = self.files();
        let added: Vec<_> = left.keys().filter(|p| !before.contains_key(*p)).collect();
        println!("left after revoke, beyond what was there: {added:?}");
        assert_eq!(added, [HELPER, UNIT, LICENSE].iter().collect::<Vec<_>>());
    }

    fn removing_the_public_package_leaves_nothing(&self, before: &BTreeMap<String, String>) {
        self.root("pacman -R --noconfirm lpoco-lab-host");
        let left = self.files();
        let added: Vec<_> = left.keys().filter(|p| !before.contains_key(*p)).collect();
        let gone: Vec<_> = before.keys().filter(|p| !left.contains_key(*p)).collect();
        println!("after both are removed, added: {added:?}, gone: {gone:?}");
        assert!(added.is_empty(), "{added:?}");
        let mut old = OLD.to_vec();
        old.sort();
        assert_eq!(gone, old.iter().collect::<Vec<_>>());
    }
}

impl Drop for Arch {
    fn drop(&mut self) {
        let _ = docker(&["rm", "-f", &self.name], "");
    }
}

/// The lab's profile as `nmcli -t` lists it from the file: it escapes the colon of the name.
fn listed_as(file: &str) -> String {
    format!("{}:{file}", LABEL.replace(':', "\\:"))
}

/// The one root line in what a verb printed.
fn line(said: &str) -> String {
    let mut lines = said.lines().filter(|l| l.starts_with("    sudo "));
    let line = lines
        .next()
        .unwrap_or_else(|| panic!("no root line: {said}"));
    assert!(lines.next().is_none(), "one line: {said}");
    line.trim().to_string()
}
