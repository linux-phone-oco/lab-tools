// SPDX-License-Identifier: MIT OR Apache-2.0
//! The proof of item osfact-composition-as-data (docs decision 2026-12-02-system-relations-are-osfact-s-typed-model,
//! point 2): `osfact compose --format json` prints the resolved composition of a device, a distribution and parts as
//! data, so a test asks osfact what an image holds instead of reading the parts' TOML.
//!
//! Where each expected value comes from (a check names its source):
//! the pinned files tests/fixtures/composition/walleye-{alpine,debian}.json: osfact's own output, captured 2026-12-03
//!   and read against its inputs - tests/fixtures/google-walleye (device.toml and parts/), tests/fixtures/commons/parts,
//!   distributions/alpine and distributions/debian;
//! the Alpine wiring (a link RUNLEVEL/NAME -> /etc/init.d/NAME, an `-openrc` package per service) and the Debian wiring
//!   (a preset line `enable UNIT.service`, the unit ModemManager, the package qrtr-tools): tests/services_by_init.rs,
//!   which names rc-update(8), systemd.preset(5) and design.md section 4;
//! the kernel tag: `[layer.kernel] tag` of tests/fixtures/google-walleye/device.toml;
//! Debian's parts: core, display and modem only. lab/usb-access and nfc are left out because osfact check still says
//!   ok to what Debian cannot build of them (etc/conf.d/dnsmasq, neard in trixie: item
//!   osfact-check-sees-a-distribution-gap); a pinned file never holds a composition known to be wrong.

mod common;

use osfact::composition::{self, Composed};
use osfact::initsys::Wired;
use osfact::pack::ImageRequest;
use std::path::PathBuf;
use std::process::Command;

fn fixtures() -> PathBuf {
    common::manifest().join("tests/fixtures")
}

const ALPINE_PARTS: &str = "core,display,modem,nfc,lab/usb-access";
const DEBIAN_PARTS: &str = "core,display,modem";

/// What `osfact compose --format json` prints for walleye's fixture with a shipped distribution and the parts named.
fn asked(distribution: &str, with: &str) -> String {
    let out = Command::new(env!("CARGO_BIN_EXE_osfact"))
        .args(["compose", "--format", "json", "--with", with])
        .arg("--device")
        .arg(fixtures().join("google-walleye/device.toml"))
        .arg("--distro")
        .arg(common::distribution_file(distribution))
        .arg("--commons")
        .arg(fixtures().join("commons"))
        .output()
        .expect("osfact runs");
    assert!(
        out.status.success(),
        "osfact compose for {distribution} failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).expect("JSON is UTF-8")
}

fn pinned(name: &str) -> String {
    let file = fixtures().join("composition").join(name);
    std::fs::read_to_string(&file).unwrap_or_else(|e| panic!("{}: {e}", file.display()))
}

fn read(text: &str) -> Composed {
    serde_json::from_str(text).expect("the composition reads back into its type")
}

#[test]
fn walleye_with_alpine_is_the_pinned_composition() {
    assert_eq!(asked("alpine", ALPINE_PARTS), pinned("walleye-alpine.json"));
}

#[test]
fn walleye_with_debian_is_the_pinned_composition() {
    assert_eq!(asked("debian", DEBIAN_PARTS), pinned("walleye-debian.json"));
}

#[test]
fn each_composition_validates_against_the_published_schema() {
    let schema_file = common::manifest().join("schema/composition.schema.json");
    let schema: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&schema_file).expect("the schema"))
            .expect("the schema is JSON");
    let validator = jsonschema::validator_for(&schema).expect("the schema is a JSON Schema");
    for (distribution, with) in [("alpine", ALPINE_PARTS), ("debian", DEBIAN_PARTS)] {
        let value: serde_json::Value =
            serde_json::from_str(&asked(distribution, with)).expect("JSON");
        let errors: Vec<String> = validator
            .iter_errors(&value)
            .map(|e| format!("{}: {e}", e.instance_path()))
            .collect();
        assert!(errors.is_empty(), "{distribution}: {errors:?}");
    }
    // the schema does refuse: a composition with a key it does not know is not one
    let mut wrong: serde_json::Value =
        serde_json::from_str(&asked("alpine", ALPINE_PARTS)).expect("JSON");
    wrong["no_such_key"] = serde_json::Value::Bool(true);
    assert!(!validator.is_valid(&wrong));
}

#[test]
fn the_modem_service_is_a_runlevel_link_on_alpine_and_a_preset_line_on_debian() {
    let alpine = read(&asked("alpine", ALPINE_PARTS));
    let link = alpine
        .services
        .iter()
        .find(|s| s.name == "modemmanager")
        .expect("alpine runs modemmanager");
    assert_eq!(
        link.wiring,
        Wired::Link {
            path: "etc/runlevels/default/modemmanager".into(),
            target: "/etc/init.d/modemmanager".into(),
        }
    );
    assert!(alpine.packages.contains(&"modemmanager-openrc".to_string()));

    let debian = read(&asked("debian", DEBIAN_PARTS));
    let preset = debian
        .services
        .iter()
        .find(|s| s.name == "ModemManager")
        .expect("debian runs ModemManager");
    assert_eq!(
        preset.wiring,
        Wired::Preset {
            file: "etc/systemd/system-preset/50-osfact.preset".into(),
            line: "enable ModemManager.service".into(),
        }
    );
    assert!(debian.packages.contains(&"qrtr-tools".to_string()));
    assert!(!debian.packages.contains(&"qrtr".to_string()));
}

#[test]
fn a_part_says_what_it_resolved_to_in_the_distributions_names() {
    let debian = read(&asked("debian", DEBIAN_PARTS));
    let userland = debian
        .parts
        .iter()
        .find(|p| p.name == "qcom/modem-userland")
        .expect("modem needs qcom/modem-userland");
    assert_eq!(userland.origin, "commons");
    let qrtr = userland
        .packages
        .iter()
        .find(|p| p.neutral == "qrtr")
        .expect("the part wants qrtr");
    assert_eq!(qrtr.names, ["qrtr-tools"]);
    let modem = debian.parts.iter().find(|p| p.name == "modem").unwrap();
    assert_eq!(modem.services[0].neutral, "modemmanager");
    assert_eq!(modem.services[0].name, "ModemManager");
}

#[test]
fn the_files_carry_their_part_their_mode_as_stat_prints_it_and_the_packs_own_file() {
    let alpine = read(&asked("alpine", ALPINE_PARTS));
    let keys = alpine
        .files
        .iter()
        .find(|f| f.path == "root/.ssh/authorized_keys")
        .expect("lab/usb-access places root's key");
    assert_eq!(keys.mode, "600");
    let lab = alpine
        .parts
        .iter()
        .find(|p| p.name == "lab/usb-access")
        .unwrap();
    assert!(lab.files.contains(&"root/.ssh/authorized_keys".to_string()));
    let composition = alpine
        .files
        .iter()
        .find(|f| f.path == osfact::pack::COMPOSITION_PATH)
        .expect("the file the pack writes is one of the root's files");
    assert!(composition
        .content
        .starts_with("kernel topic/pmic-wdt-wake-in-suspend\n"));
    assert_eq!(
        alpine.kernel_tag.as_deref(),
        Some("topic/pmic-wdt-wake-in-suspend")
    );
}

#[test]
fn the_library_gives_the_answer_the_command_prints() {
    let composed = composition::of(&ImageRequest {
        device_file: fixtures().join("google-walleye/device.toml"),
        distro_file: common::distribution_file("alpine"),
        commons: Some(fixtures().join("commons")),
        with: ALPINE_PARTS.split(',').map(str::to_string).collect(),
    })
    .expect("composes");
    assert_eq!(composition::json(&composed), asked("alpine", ALPINE_PARTS));
}

#[test]
fn a_refused_composition_prints_no_data_and_names_the_refusal() {
    let out = Command::new(env!("CARGO_BIN_EXE_osfact"))
        .args(["compose", "--format", "json", "--with", "no-such-part"])
        .arg("--device")
        .arg(fixtures().join("google-walleye/device.toml"))
        .arg("--distro")
        .arg(common::alpine_file())
        .output()
        .expect("osfact runs");
    assert!(!out.status.success());
    assert!(out.stdout.is_empty(), "a refusal prints no half answer");
    let said = String::from_utf8_lossy(&out.stderr);
    assert!(
        said.contains("part no-such-part is named but is in no parts tree"),
        "{said}"
    );
}

#[test]
fn compose_without_a_format_is_refused_naming_the_flag() {
    let out = Command::new(env!("CARGO_BIN_EXE_osfact"))
        .arg("compose")
        .arg("--device")
        .arg(fixtures().join("google-walleye/device.toml"))
        .arg("--distro")
        .arg(common::alpine_file())
        .output()
        .expect("osfact runs");
    assert!(!out.status.success());
    let said = String::from_utf8_lossy(&out.stderr);
    assert!(said.contains("--format json"), "{said}");
}

/// A device folder of its own: walleye's declaration, changed by `edit`, with `extra` added, and one part `core`.
fn device_of_its_own(name: &str, edit: impl Fn(&str) -> String, extra: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("osfact-as-data-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("parts")).expect("parts");
    let walleye = std::fs::read_to_string(fixtures().join("google-walleye/device.toml")).unwrap();
    std::fs::write(
        dir.join("device.toml"),
        format!("{}{extra}", edit(&walleye)),
    )
    .expect("device.toml");
    std::fs::write(
        dir.join("parts/core.toml"),
        "for = \"core, a part of the test\"\nproven = \"run-3\"\n",
    )
    .expect("part");
    dir.join("device.toml")
}

fn composed(device: PathBuf) -> Composed {
    composition::of(&ImageRequest {
        device_file: device,
        distro_file: common::alpine_file(),
        commons: Some(fixtures().join("commons")),
        with: Vec::new(),
    })
    .expect("composes")
}

/// The run of each part is the one composing settled: the part's own `proven`, or the one the device's declaration
/// gives a commons part (the `[[composition]]` table of tests/device_proven_composition.rs), and none for a part with no run.
#[test]
fn each_part_carries_the_run_that_proved_it() {
    let device = device_of_its_own(
        "runs",
        str::to_string,
        "\n[[composition]]\ndistribution = \"alpine\"\n\n[[composition.part]]\nname = \"qcom/modem-userland\"\nrun = \"26\"\n",
    );
    let runs: Vec<(String, Option<String>)> = composed(device)
        .parts
        .into_iter()
        .map(|p| (p.name, p.proven))
        .collect();
    assert_eq!(
        runs,
        [
            ("core".to_string(), Some("run-3".to_string())),
            ("qcom/modem-userland".to_string(), Some("26".to_string())),
        ]
    );
}

/// Without `[layer.kernel] tag` the pack writes no composition file (pack::add_composition), and the data says so.
#[test]
fn a_declaration_that_names_no_kernel_has_no_tag_and_no_composition_file() {
    let no_kernel = |text: &str| {
        let from = text
            .find("[layer.kernel]")
            .expect("the fixture has the table");
        let to = text.find("[layer.boot]").expect("and the next one");
        format!("{}{}", &text[..from], &text[to..])
    };
    let composed = composed(device_of_its_own("no-kernel", no_kernel, ""));
    assert_eq!(composed.kernel_tag, None);
    assert!(composed
        .files
        .iter()
        .all(|f| f.path != osfact::pack::COMPOSITION_PATH));
}
