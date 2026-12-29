//! The proof of item osfact-systemd-part-names-a-timer: a part's one neutral service name is, under systemd, the unit
//! that carries it - the health suite's timer - named by the distribution's `[names.services]`; a root of the .deb's own
//! units then passes verify's question, and the build stops on a unit no preset can switch on. OpenRC keeps the name.
//!
//! Where each expected value comes from (a check names its source):
//! the parts: parts/health/suite.toml, parts/health/awake.toml, parts/health/up.toml, parts/health/day.toml and
//!   parts/console/readable.toml of this repository;
//! the distributions: distributions/debian/distribution.toml and distributions/alpine/distribution.toml;
//! the units: the files packaging/deb/lpoco-health.nfpm.yaml and lpoco-console-scale.nfpm.yaml ship under
//!   /usr/lib/systemd/system, copied from this repository (health/suite, packaging/console-scale);
//! which unit has an `[Install]`: those files - lpoco-health.service has none, lpoco-health.timer is
//!   `WantedBy=timers.target`;
//! a preset line `enable UNIT`: systemd.preset(5); a unit's kind is its name's ending: systemd.unit(5);
//! `is-enabled` says `static` of a unit with no `[Install]` and ends 0, `mask` links the unit's name to /dev/null:
//!   systemctl(1) (seen with systemd 262);
//! a runlevel link RUNLEVEL/NAME -> /etc/init.d/NAME: rc-update(8).

mod common;

use osfact::composition::{self, Composed};
use osfact::distro;
use osfact::initsys::{self, InitSystem};
use osfact::pack::{self, ImageRequest};
use osfact::root_links::File;
use osfact::root_tree::RootTree;
use osfact::verify;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

const PARTS: &[&str] = &["health/suite", "health/awake", "console/readable"];
/// The .deb configs whose units stand in the root.
const DEBS: &[&str] = &["lpoco-health", "lpoco-console-scale"];
const UNIT_FOLDER: &str = "/usr/lib/systemd/system/";
/// The line of the Debian distribution that names the timer.
const NAMES_THE_TIMER: &str = "lpoco-health = \"lpoco-health.timer\"\n";

fn lab_tools() -> PathBuf {
    common::manifest().join("..")
}

/// A folder of this test's own, empty.
fn scratch(test: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("timer-unit-{test}"));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("the test's folder");
    dir
}

fn write(file: &Path, text: &str) {
    fs::create_dir_all(file.parent().expect("a file is in a folder")).expect("its folder");
    fs::write(file, text).unwrap_or_else(|e| panic!("{}: {e}", file.display()));
}

/// The parts composed with DISTRO for a device that is DIR's own: a declaration and nothing proven.
fn composed(dir: &Path, distro: PathBuf, parts: &[&str]) -> Composed {
    let device = dir.join("device.toml");
    write(
        &device,
        "[device]\ncodename = \"lab-phone\"\narch = \"aarch64\"\n",
    );
    composition::of(&ImageRequest {
        device_file: device,
        distro_file: distro,
        commons: Some(lab_tools()),
        with: parts.iter().map(|p| p.to_string()).collect(),
    })
    .expect("composes")
}

fn debian() -> PathBuf {
    common::distribution_file("debian")
}

/// The shipped Debian distribution without its line naming the timer: the neutral name is then taken for the unit.
fn debian_naming_no_timer(dir: &Path) -> PathBuf {
    let shipped = fs::read_to_string(debian()).expect("the distribution");
    let without = shipped.replacen(NAMES_THE_TIMER, "", 1);
    assert_ne!(without, shipped, "the line was found");
    let file = dir.join("distribution/distribution.toml");
    write(&file, &without);
    file
}

/// The files of the composition, as the build places them.
fn files(composed: &Composed) -> Vec<File> {
    composed
        .files
        .iter()
        .map(|f| File {
            path: f.path.clone(),
            content: f.content.clone(),
            mode: u32::from_str_radix(&f.mode, 8).expect("an octal mode"),
        })
        .collect()
}

/// A root holding the units the .debs ship, where they ship them, the composition's files, and the empty machine id a
/// Debian root is left with (`per_machine`).
fn root_of_the_debs_units(dir: &Path, composed: &Composed) -> PathBuf {
    let root = dir.join("root");
    for deb in DEBS {
        let config = lab_tools().join(format!("packaging/deb/{deb}.nfpm.yaml"));
        let config = fs::read_to_string(&config).expect("the .deb's config");
        let mut source = "";
        for line in config.lines().map(str::trim) {
            if let Some(from) = line.strip_prefix("- src: ") {
                source = from;
            } else if let Some(to) = line.strip_prefix("dst: ") {
                if to.starts_with(UNIT_FOLDER) {
                    let unit = fs::read_to_string(lab_tools().join(source)).expect("the unit");
                    write(&root.join(to.trim_start_matches('/')), &unit);
                }
            }
        }
    }
    for file in files(composed) {
        write(&root.join(&file.path), &file.content);
    }
    write(&root.join("etc/machine-id"), "");
    root
}

fn systemd() -> Box<dyn InitSystem> {
    initsys::for_init("systemd").expect("the init")
}

/// The commands the build runs on its tree, each of which ends 0: what the build's judgement of their words refuses.
fn switch_on_as_the_build_does(root: &Path, composed: &Composed) -> Vec<String> {
    let init = systemd();
    init.switch_on_at_build(root, &files(composed))
        .iter()
        .filter_map(|command| {
            let ran = common::by_this_machines_systemctl(root, command);
            assert!(ran.status.success(), "{command:?}: {ran:?}");
            init.judge_switch_on(command, &String::from_utf8_lossy(&ran.stdout))
                .err()
        })
        .collect()
}

/// The refusals of composing Debian with one part of this text.
fn refused(test: &str, part: &str) -> String {
    let dir = scratch(test);
    let device = dir.join("device.toml");
    write(
        &device,
        "[device]\ncodename = \"lab-phone\"\narch = \"aarch64\"\n",
    );
    write(&dir.join("parts/named.toml"), part);
    composition::of(&ImageRequest {
        device_file: device,
        distro_file: debian(),
        commons: Some(lab_tools()),
        with: vec!["named".to_string()],
    })
    .expect_err("refused")
}

#[test]
fn a_debian_composition_runs_the_health_suite_by_its_timer() {
    let dir = scratch("debian");
    let composed = composed(&dir, debian(), PARTS);
    let preset = composed
        .files
        .iter()
        .find(|f| f.path == initsys::PRESET_FILE)
        .expect("a preset file");
    assert_eq!(
        preset.content,
        "enable lpoco-awake.service\nenable lpoco-console-scale.service\nenable lpoco-health.timer\n"
    );
    let suite = composed
        .parts
        .iter()
        .find(|p| p.name == "health/suite")
        .expect("the part");
    assert_eq!(
        (
            suite.services[0].neutral.as_str(),
            suite.services[0].name.as_str()
        ),
        ("lpoco-health", "lpoco-health.timer")
    );
}

/// The writer of the root's own lease (part health/up) is switched on as its timer, and a lab's build over the
/// .deb's units takes it.
#[test]
fn a_debian_composition_runs_the_lease_writer_by_its_timer() {
    let dir = scratch("up");
    let composed = composed(&dir, debian(), &["health/up"]);
    let preset = composed
        .files
        .iter()
        .find(|f| f.path == initsys::PRESET_FILE)
        .expect("a preset file");
    assert_eq!(preset.content, "enable lpoco-up.timer\n");
    let root = root_of_the_debs_units(&dir, &composed);
    assert_eq!(
        switch_on_as_the_build_does(&root, &composed),
        Vec::<String>::new()
    );
}

/// The sampler of a day the phone holds by itself (part health/day) is switched on as its timer.
#[test]
fn a_debian_composition_samples_a_day_by_its_timer() {
    let dir = scratch("day");
    let composed = composed(&dir, debian(), &["health/day"]);
    let preset = composed
        .files
        .iter()
        .find(|f| f.path == initsys::PRESET_FILE)
        .expect("a preset file");
    assert_eq!(preset.content, "enable lpoco-day.timer\n");
    let root = root_of_the_debs_units(&dir, &composed);
    assert_eq!(
        switch_on_as_the_build_does(&root, &composed),
        Vec::<String>::new()
    );
}

/// A root that marks its own slot (part boot/mark-when-well) brings the writer of its lease with it, each switched on
/// as its timer, and keeps qbootctl's own service, which marks at every boot, off.
#[test]
fn a_debian_composition_marks_the_slot_by_its_timer_and_never_at_boot() {
    let dir = scratch("mark");
    let composed = composed(&dir, debian(), &["boot/mark-when-well"]);
    let preset = composed
        .files
        .iter()
        .find(|f| f.path == initsys::PRESET_FILE)
        .expect("a preset file");
    assert_eq!(
        preset.content,
        "enable lpoco-mark.timer\nenable lpoco-up.timer\n"
    );
    assert_eq!(composed.services_off, ["qbootctl"]);
    let root = root_of_the_debs_units(&dir, &composed);
    assert_eq!(
        switch_on_as_the_build_does(&root, &composed),
        Vec::<String>::new()
    );
}

#[test]
fn an_openrc_composition_still_runs_the_health_suite_by_its_script() {
    let dir = scratch("alpine");
    let composed = composed(&dir, common::alpine_file(), PARTS);
    let names: Vec<&str> = composed.services.iter().map(|s| s.name.as_str()).collect();
    assert!(names.contains(&"lpoco-health"), "{names:?}");
    assert!(
        composed.services.iter().any(|s| s.wiring
            == initsys::Wired::Link {
                path: "etc/runlevels/default/lpoco-health".into(),
                target: "/etc/init.d/lpoco-health".into(),
            }),
        "{:?}",
        composed.services
    );
}

#[test]
fn a_root_of_the_debs_units_passes_verify_for_every_composed_service() {
    let dir = scratch("verify");
    let composed = composed(&dir, debian(), PARTS);
    let root = root_of_the_debs_units(&dir, &composed);
    assert_eq!(
        switch_on_as_the_build_does(&root, &composed),
        Vec::<String>::new(),
        "enabled units pass the build"
    );
    let tree = RootTree::open(&root).expect("a root");
    let services: Vec<String> = verify::root(&composed, &tree)
        .expect("asked")
        .iter()
        .filter(|l| l.test == verify::TEST_SERVICE)
        .map(|l| format!("{:?} {} {}", l.outcome, l.component, l.detail))
        .collect();
    // each unit's own `WantedBy=` names the folder its link is in (health/suite, packaging/console-scale)
    let said = |unit: &str, name: &str, wanted_by: &str| {
        format!(
            "Pass {name} 'enable {unit}' in {}, unit usr/lib/systemd/system/{unit}, started by etc/systemd/system/{wanted_by}.wants/{unit}",
            initsys::PRESET_FILE
        )
    };
    assert_eq!(
        services,
        [
            said(
                "lpoco-console-scale.service",
                "lpoco-console-scale",
                "multi-user.target"
            ),
            said("lpoco-awake.service", "lpoco-awake", "multi-user.target"),
            said("lpoco-health.timer", "lpoco-health.timer", "timers.target"),
        ]
    );
}

#[test]
fn the_build_stops_on_a_service_whose_unit_has_no_install_section() {
    let dir = scratch("static");
    let composed = composed(&dir, debian_naming_no_timer(&dir), PARTS);
    let root = root_of_the_debs_units(&dir, &composed);
    // systemctl's own commands end 0 over it: the word it prints is what stops the build
    let refused = switch_on_as_the_build_does(&root, &composed);
    assert_eq!(refused.len(), 1, "only that unit: {refused:?}");
    for want in [
        "lpoco-health.service says 'static'",
        "[Install]",
        "[names.services]",
    ] {
        assert!(refused[0].contains(want), "{want}: {refused:?}");
    }
}

/// `x` and `x.service` would be two names of one unit, and a service switched on by one and kept off by the other
/// would pass composing's check of the two.
#[test]
fn a_service_named_with_its_service_ending_is_refused_at_compose() {
    for (test, key) in [("suffix-on", "services"), ("suffix-off", "services_off")] {
        let said = refused(
            test,
            &format!("for = \"a test's\"\n{key} = [\"dnsmasq.service\"]\n"),
        );
        assert!(
            said.contains("named") && said.contains("'dnsmasq', not 'dnsmasq.service'"),
            "{key}: {said}"
        );
    }
}

/// The service a distribution has make its first-boot files is a name of the same kind: with the ending, its drop-in
/// would be `NAME.service.service.d`, which no unit reads.
#[test]
fn the_first_boot_service_named_with_its_service_ending_is_refused_at_compose() {
    let dir = scratch("suffix-first-boot");
    let shipped = fs::read_to_string(debian()).expect("the distribution");
    let with = shipped.replacen(
        "made_at_first_boot_by = \"sshd-keygen\"",
        "made_at_first_boot_by = \"sshd-keygen.service\"",
        1,
    );
    assert_ne!(with, shipped, "the line was found");
    let distro = dir.join("distribution.toml");
    write(&distro, &with);
    let device = dir.join("device.toml");
    write(
        &device,
        "[device]\ncodename = \"lab-phone\"\narch = \"aarch64\"\n",
    );
    let said = composition::of(&ImageRequest {
        device_file: device,
        distro_file: distro,
        commons: None,
        with: Vec::new(),
    })
    .expect_err("refused");
    assert!(
        said.contains("'sshd-keygen', not 'sshd-keygen.service'"),
        "{said}"
    );
}

/// A socket or a path is the unit its name says; a dot alone ends no unit's name.
#[test]
fn only_the_ending_of_a_unit_that_starts_a_service_is_kept() {
    let dir = scratch("endings");
    write(
        &dir.join("parts/named.toml"),
        "for = \"a test's\"\nservices = [\"a.socket\", \"b.path\", \"org.example\"]\n",
    );
    let composed = composed(&dir, debian(), &["named"]);
    let preset = composed
        .files
        .iter()
        .find(|f| f.path == initsys::PRESET_FILE)
        .expect("a preset file");
    assert_eq!(
        preset.content,
        "enable a.socket\nenable b.path\nenable org.example.service\n"
    );
}

#[test]
fn a_timer_a_part_keeps_off_is_masked_as_the_timer() {
    let dir = scratch("kept-off");
    write(
        &dir.join("parts/quiet.toml"),
        "for = \"no health run after a boot\"\nservices_off = [\"lpoco-health\"]\n",
    );
    let composed = composed(&dir, debian(), &["quiet"]);
    assert_eq!(composed.services_off, ["lpoco-health.timer"]);
    let root = root_of_the_debs_units(&dir, &composed);
    let tree = RootTree::open(&root).expect("a root");
    assert_eq!(
        systemd().keep_off(&tree, "lpoco-health.timer"),
        Ok("etc/systemd/system/lpoco-health.timer -> /dev/null".to_string())
    );
    assert!(systemd().kept_off(&tree, "lpoco-health.timer").is_ok());
}

/// `pack` and `rootfs` judge the words after switching the tree's units on, before the tar the image is made of.
#[test]
fn the_root_build_judges_what_is_enabled_says_before_it_writes_an_image() {
    let dir = scratch("dry");
    let device = dir.join("device.toml");
    write(
        &device,
        "[device]\ncodename = \"lab-phone\"\narch = \"aarch64\"\n",
    );
    // the composed distribution, as pack hands it to the root build (a dry run of `--device` lists the uncomposed one)
    let image = pack::compose_image(&ImageRequest {
        device_file: device,
        distro_file: debian(),
        commons: Some(lab_tools()),
        with: vec!["health/suite".to_string()],
    })
    .expect("composes");
    let distro_file = dir.join("composed.toml");
    write(
        &distro_file,
        &distro::write(&image.profile).expect("written"),
    );
    let run = Command::new(env!("CARGO_BIN_EXE_osfact"))
        .args(["rootfs", "now", "--dry-run", "--distro"])
        .arg(&distro_file)
        .args(["--arch", std::env::consts::ARCH, "--out"])
        .arg(dir.join("out"))
        .output()
        .expect("osfact runs");
    let said = String::from_utf8_lossy(&run.stdout);
    assert!(
        run.status.success(),
        "{said}{}",
        String::from_utf8_lossy(&run.stderr)
    );
    let at = |word: &str| {
        said.find(word)
            .unwrap_or_else(|| panic!("the dry run lacks `{word}`:\n{said}"))
    };
    let judged = at("check: every unit the image wires is said to be enabled");
    assert!(at("is-enabled lpoco-health.timer") < judged);
    assert!(judged < at("check: the root has etc/os-release"));
}
