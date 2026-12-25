//! The proof of item osfact-part-unit: an image is one distribution built for one device from parts. The device's parts
//! and the commons' compose with one shared distribution into the profile walleye builds its root from today, and the
//! composing rules refuse what they must, naming both sides.
//!
//! Where each expected value comes from (a check names its source):
//! the profile today: tests/fixtures/walleye-today/osfact-alpine.toml (google-walleye-lab rootfs/osfact-alpine.toml,
//!   captured at its origin/main ff6e148a, 2026-11-30);
//! the parts, the distribution and the rules: osfact/docs/design.md sections 4 (the walleye parts), 6 (the tree) and 7
//!   (the composing rules); the parts and the shared distribution: tests/fixtures/google-walleye/parts, commons/parts
//!   and distributions/alpine/distribution.toml, written from that profile;
//! the init's file shapes: OpenRC's `rc-update add NAME RUNLEVEL` link RUNLEVEL/NAME -> /etc/init.d/NAME and an `-openrc`
//!   subpackage per service (tests/services.rs, tests/fixtures/apk/init-scripts).

mod common;

use osfact::compose;
use osfact::distro::{self, Profile};
use osfact::tree::{self, Roots};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures")
}

fn roots() -> Roots {
    Roots {
        device: Some(fixtures().join("google-walleye")),
        distro: None,
        commons: Some(fixtures().join("commons")),
    }
}

fn alpine() -> PathBuf {
    common::alpine_file()
}

fn shared() -> Profile {
    distro::read(&std::fs::read_to_string(alpine()).unwrap()).unwrap()
}

fn today() -> Profile {
    distro::read(
        &std::fs::read_to_string(fixtures().join("walleye-today/osfact-alpine.toml")).unwrap(),
    )
    .unwrap()
}

fn named(names: &[&str]) -> Vec<String> {
    names.iter().map(|n| n.to_string()).collect()
}

fn set<T: Ord + Clone>(items: &[T]) -> BTreeSet<T> {
    items.iter().cloned().collect()
}

#[test]
fn walleye_parts_and_the_shared_distribution_make_the_profile_walleye_builds_from_today() {
    let loaded = tree::load(&roots()).expect("the trees read");
    let image = compose::image(
        shared(),
        &loaded,
        &named(&["core", "display", "modem", "lab/usb-access"]),
    )
    .expect("composes");
    let (made, today) = (&image.profile, today());
    assert_eq!(set(&made.distro.packages), set(&today.distro.packages));
    let links = |p: &Profile| -> BTreeSet<(String, String)> {
        p.enable
            .iter()
            .map(|e| (e.path.clone(), e.target.clone()))
            .collect()
    };
    assert_eq!(links(made), links(&today));
    let files = |p: &Profile| -> BTreeSet<(String, String, u32)> {
        p.file
            .iter()
            .map(|f| (f.path.clone(), f.content.clone(), f.mode))
            .collect()
    };
    assert_eq!(files(made), files(&today));
    assert_eq!(made.distro.name, today.distro.name);
    assert_eq!(made.distro.release, today.distro.release);
    assert_eq!(made.distro.required_paths, today.distro.required_paths);
    // the shared distribution runs the packages' own scripts: the emulator is one more pin, and there is no hand link list
    assert_eq!(made.pin.len(), today.pin.len() + 1);
    assert!(made.link_list.is_empty());
    // the parts' own needs, in the order composing derives (needs first, then name)
    assert_eq!(
        image.parts,
        named(&[
            "core",
            "display",
            "lab/usb-access",
            "qcom/modem-userland",
            "modem"
        ])
    );
    assert_eq!(
        image.kernel.config,
        named(&[
            "build/walleye.config",
            "build/walleye-display.config",
            "build/walleye-modem.config"
        ])
    );
    assert_eq!(image.health, named(&["modem-seen", "modem-registered"]));
    assert_eq!(image.firmware_from_partitions, named(&["modem", "mba"]));
}

#[test]
fn composed_profile_is_what_the_root_build_reads_back() {
    let loaded = tree::load(&roots()).unwrap();
    let image = compose::image(shared(), &loaded, &named(&["modem"])).unwrap();
    let text = distro::write(&image.profile).expect("written");
    let again = distro::read(&text).expect("read back");
    assert_eq!(
        set(&again.distro.packages),
        set(&image.profile.distro.packages)
    );
    assert_eq!(again.enable.len(), image.profile.enable.len());
}

#[test]
fn an_unproven_part_enters_only_when_named() {
    let loaded = tree::load(&roots()).unwrap();
    let image = compose::image(shared(), &loaded, &[]).expect("composes");
    assert!(image.parts.is_empty(), "{:?}", image.parts);
    assert_eq!(
        set(&image.profile.distro.packages),
        set(&shared().distro.packages)
    );
}

#[test]
fn a_proven_device_part_enters_by_itself_but_a_lab_part_never_does() {
    let mut loaded = tree::load(&roots()).unwrap();
    for l in loaded.iter_mut().filter(|l| l.name.as_str() != "nfc") {
        l.part.proven = Some("a-run".into());
    }
    let image = compose::image(shared(), &loaded, &[]).expect("composes");
    assert!(image.parts.contains(&"modem".to_string()));
    assert!(
        !image.parts.contains(&"lab/usb-access".to_string()),
        "{:?}",
        image.parts
    );
}

#[test]
fn a_part_that_wants_a_name_the_distribution_has_no_package_for_is_refused_naming_both() {
    // the shared distribution takes our repository now, so neard is no longer the name it lacks; the refusal is the same
    // rule, held by a distribution that lists neard as unpackaged (as the shared one did before item
    // osfact-distribution-uses-our-repository)
    let mut profile = shared();
    profile.distro.unpackaged = named(&["neard"]);
    let loaded = tree::load(&roots()).unwrap();
    let e = compose::image(profile, &loaded, &named(&["nfc"]))
        .unwrap_err()
        .join("\n");
    for word in ["nfc", "neard", "alpine"] {
        assert!(e.contains(word), "{word}: {e}");
    }
}

#[test]
fn the_nfc_part_composes_with_the_shared_distribution_which_takes_our_repository_for_neard() {
    // sources: the repository and its key as the fixture profile holds them (tests/fixtures/distros/alpine.toml, from
    // packaging/alpine/linux-phone-oco-lab-tools-20261117.rsa.pub, the file the front page serves); neard and
    // neard-openrc as the published packages are named (tests/fixtures/apk/init-scripts); the service link as in
    // tests/own_repository.rs
    let loaded = tree::load(&roots()).unwrap();
    let image = compose::image(shared(), &loaded, &named(&["nfc"])).expect("nfc composes");
    let packages = set(&image.profile.distro.packages);
    for name in ["neard", "neard-openrc"] {
        assert!(packages.contains(name), "{name}: {packages:?}");
    }
    assert!(image
        .profile
        .enable
        .iter()
        .any(|e| e.path == "etc/runlevels/default/neard" && e.target == "/etc/init.d/neard"));
    let ours = distro::read(include_str!("fixtures/distros/alpine.toml")).unwrap();
    assert_eq!(image.profile.repository.len(), 1);
    assert_eq!(image.profile.repository[0].url, ours.repository[0].url);
    assert_eq!(
        image.profile.repository[0].key_name,
        ours.repository[0].key_name
    );
    assert_eq!(image.profile.repository[0].key, ours.repository[0].key);
    // the key's source is the file the front page serves, not the fixture's copy
    assert_eq!(
        image.profile.repository[0].key,
        include_str!("../../packaging/alpine/linux-phone-oco-lab-tools-20261117.rsa.pub")
    );
    assert!(shared().distro.unpackaged.is_empty());
}

fn two_parts(a: &str, b: &str) -> Vec<tree::Loaded> {
    vec![
        tree::Loaded::from_text("device", "parts/one.toml", "one", a).unwrap(),
        tree::Loaded::from_text("device", "parts/two.toml", "two", b).unwrap(),
    ]
}

#[test]
fn two_parts_setting_one_file_differently_are_refused_naming_both() {
    let a = "for = \"a\"\n[[file]]\npath = \"etc/motd\"\ncontent = \"one\"\n";
    let b = "for = \"b\"\n[[file]]\npath = \"etc/motd\"\ncontent = \"two\"\n";
    let e = compose::image(shared(), &two_parts(a, b), &named(&["one", "two"]))
        .unwrap_err()
        .join("\n");
    for word in ["etc/motd", "one", "two"] {
        assert!(e.contains(word), "{word}: {e}");
    }
}

#[test]
fn two_parts_placing_the_same_file_byte_for_byte_agree() {
    let a = "for = \"a\"\n[[file]]\npath = \"etc/motd\"\ncontent = \"same\"\n";
    let image = compose::image(shared(), &two_parts(a, a), &named(&["one", "two"])).unwrap();
    assert_eq!(
        image
            .profile
            .file
            .iter()
            .filter(|f| f.path == "etc/motd")
            .count(),
        1
    );
}

#[test]
fn a_part_naming_an_unknown_part_is_refused_naming_both() {
    let a = "for = \"a\"\nneeds = [\"nowhere/ghost\"]\n";
    let e = compose::image(shared(), &two_parts(a, "for = \"b\"\n"), &named(&["one"]))
        .unwrap_err()
        .join("\n");
    for word in ["one", "nowhere/ghost"] {
        assert!(e.contains(word), "{word}: {e}");
    }
}

#[test]
fn a_part_that_is_not_there_is_refused_when_it_is_named() {
    let e = compose::image(
        shared(),
        &two_parts("for = \"a\"\n", "for = \"b\"\n"),
        &named(&["three"]),
    )
    .unwrap_err()
    .join("\n");
    assert!(e.contains("three"), "{e}");
}

#[test]
fn a_cycle_of_needs_is_refused_naming_the_loop() {
    let a = "for = \"a\"\nneeds = [\"two\"]\n";
    let b = "for = \"b\"\nneeds = [\"one\"]\n";
    let e = compose::image(shared(), &two_parts(a, b), &named(&["one"]))
        .unwrap_err()
        .join("\n");
    assert!(
        e.contains("one") && e.contains("two") && e.contains("loop"),
        "{e}"
    );
}

#[test]
fn a_part_that_sets_a_service_the_distribution_runs_at_another_level_is_refused_naming_both() {
    let a = "for = \"a\"\nservices = [\"networking\"]\n";
    let e = compose::image(shared(), &two_parts(a, "for = \"b\"\n"), &named(&["one"]))
        .unwrap_err()
        .join("\n");
    for word in ["networking", "one", "alpine"] {
        assert!(e.contains(word), "{word}: {e}");
    }
}

#[test]
fn a_part_name_found_in_two_trees_is_refused_naming_both_files() {
    let scratch = std::env::temp_dir().join(format!("osfact-shadow-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&scratch);
    std::fs::create_dir_all(scratch.join("parts/qcom")).unwrap();
    std::fs::write(
        scratch.join("parts/qcom/modem-userland.toml"),
        "for = \"mine\"\n",
    )
    .unwrap();
    let both = Roots {
        device: Some(scratch.clone()),
        distro: None,
        commons: Some(fixtures().join("commons")),
    };
    let e = tree::load(&both).unwrap_err().join("\n");
    assert!(e.contains("qcom/modem-userland"), "{e}");
    assert!(e.matches("modem-userland.toml").count() >= 2, "{e}");
}

#[test]
fn a_file_in_parts_that_is_not_a_part_and_a_part_without_for_are_reported() {
    let scratch = std::env::temp_dir().join(format!("osfact-stray-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&scratch);
    std::fs::create_dir_all(scratch.join("parts")).unwrap();
    std::fs::write(scratch.join("parts/notes.txt"), "x").unwrap();
    std::fs::write(scratch.join("parts/empty.toml"), "packages = [\"x\"]\n").unwrap();
    let r = Roots {
        device: Some(scratch),
        distro: None,
        commons: None,
    };
    let e = tree::load(&r).unwrap_err().join("\n");
    assert!(e.contains("notes.txt"), "{e}");
    assert!(e.contains("empty.toml") && e.contains("for"), "{e}");
}

fn osfact(args: &[&str]) -> std::process::Output {
    std::process::Command::new(env!("CARGO_BIN_EXE_osfact"))
        .args(args)
        .output()
        .expect("osfact runs")
}

fn said(o: &std::process::Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr)
    )
}

#[test]
fn check_reads_the_parts_beside_the_device_and_in_the_commons_and_composes_each_with_the_distribution(
) {
    let device = fixtures().join("google-walleye/device.toml");
    let distro = alpine();
    let commons = fixtures().join("commons");
    let args = |d: &Path| -> Vec<String> {
        vec![
            "check".into(),
            "--device".into(),
            device.display().to_string(),
            "--distro".into(),
            distro.display().to_string(),
            "--commons".into(),
            commons.display().to_string(),
            "--built".into(),
            d.display().to_string(),
        ]
    };
    let built = fixtures().join("boot");
    let a = args(&built);
    let a: Vec<&str> = a.iter().map(String::as_str).collect();
    let o = osfact(&a);
    let text = said(&o);
    // nfc wants neard, which the shared distribution takes from our repository: the parts compose ("ok: the parts"); what
    // check then goes on to the boot fixture, which is not this item's
    assert!(text.contains("ok: the parts"), "{text}");
    assert!(
        !text.contains("unpackaged") && !text.contains("neither maps it"),
        "{text}"
    );
}

#[test]
fn init_writes_a_tree_with_schema_lines_and_refuses_to_write_over_one() {
    let scratch = std::env::temp_dir().join(format!("osfact-init-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&scratch);
    let out = scratch.display().to_string();
    let o = osfact(&["init", "now", "--device", "acme-one", "--out", &out]);
    assert!(o.status.success(), "{}", said(&o));
    let core = std::fs::read_to_string(scratch.join("parts/core.toml")).unwrap();
    assert!(core.starts_with("#:schema "), "{core}");
    assert!(
        core.contains("part.schema.json") && core.contains("acme-one"),
        "{core}"
    );
    let device = std::fs::read_to_string(scratch.join("device.toml")).unwrap();
    assert!(device.contains("codename = \"acme-one\""), "{device}");
    // what it wrote is a part osfact reads: `for` is there to fill
    assert!(osfact::part::read(&core).is_ok());
    let again = osfact(&["init", "now", "--device", "acme-one", "--out", &out]);
    assert!(!again.status.success());
    assert!(said(&again).contains("exists"), "{}", said(&again));
    let dist = scratch.join("dist").display().to_string();
    let o = osfact(&[
        "init",
        "now",
        "--distribution",
        "cachy-like",
        "--out",
        &dist,
    ]);
    assert!(o.status.success(), "{}", said(&o));
    assert!(scratch.join("dist/distribution.toml").is_file());
}

#[test]
fn pack_dry_run_lists_the_parts_it_composes_and_what_they_ask_of_the_kernel() {
    let scratch = std::env::temp_dir().join(format!("osfact-dry-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&scratch);
    // modem, with what only it needs, is the one change this pack brings up
    let proven = std::env::temp_dir().join(format!("osfact-dry-device-{}", std::process::id()));
    let (device, distro, commons) = (
        common::walleye_with_proven(&proven, &["core"]),
        alpine(),
        fixtures().join("commons"),
    );
    let built = fixtures().join("boot");
    let o = osfact(&[
        "pack",
        "now",
        "--device",
        device.to_str().unwrap(),
        "--distro",
        distro.to_str().unwrap(),
        "--commons",
        commons.to_str().unwrap(),
        "--built",
        built.to_str().unwrap(),
        "--with",
        "core,modem",
        "--out",
        scratch.to_str().unwrap(),
        "--dry-run",
    ]);
    let text = said(&o);
    assert!(
        text.contains("parts: core, qcom/modem-userland, modem"),
        "{text}"
    );
    assert!(text.contains("build/walleye-modem.config"), "{text}");
    assert!(text.contains("modem-registered"), "{text}");
    assert!(!scratch.exists(), "a dry run writes nothing: {text}");
    let _ = std::fs::remove_dir_all(&proven);
}

#[test]
fn a_new_distribution_tree_passes_check_and_one_folder_named_twice_is_not_two_trees() {
    let scratch = std::env::temp_dir().join(format!("osfact-same-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&scratch);
    let out = scratch.display().to_string();
    let o = osfact(&["init", "now", "--distribution", "foo", "--out", &out]);
    assert!(o.status.success(), "{}", said(&o));
    let r = Roots {
        device: Some(scratch.clone()),
        distro: Some(scratch.clone()),
        commons: None,
    };
    tree::load(&r).expect("the same folder twice is one tree, and init's tree has no stray file");
}

#[test]
fn a_service_that_is_a_path_out_of_the_root_is_refused_at_compose() {
    // a [[file]] path out of the root is refused earlier, when the part is read (tests/file_paths.rs)
    let a = "for = \"a\"\nservices = [\"../../etc/x\"]\n";
    let e = compose::image(shared(), &two_parts(a, "for = \"b\"\n"), &named(&["one"]))
        .unwrap_err()
        .join("\n");
    assert!(e.contains("../../etc/x") && e.contains("one"), "{e}");
}

/// Source: lab-tools' own parts/ holds README.md beside its parts (item osfact-commons-readme-refused: osfact 0.16.0
/// refused it as "a file in parts/ is a part and nothing else").
#[test]
fn a_parts_folders_readme_is_its_map_and_not_refused() {
    let lab_tools = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    assert!(lab_tools.join("parts/README.md").is_file());
    let r = Roots {
        device: None,
        distro: None,
        commons: Some(lab_tools),
    };
    let loaded = tree::load(&r).expect("lab-tools' parts/ with its README.md reads");
    assert!(loaded
        .iter()
        .any(|l| l.name.as_str() == "qcom/modem-userland"));
}

#[test]
fn only_a_folders_readme_md_is_passed_over_in_parts() {
    let scratch = std::env::temp_dir().join(format!("osfact-readme-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&scratch);
    std::fs::create_dir_all(scratch.join("parts/sub")).unwrap();
    std::fs::write(scratch.join("parts/README.md"), "map").unwrap();
    std::fs::write(scratch.join("parts/sub/README.md"), "map").unwrap();
    std::fs::write(scratch.join("parts/readme.md"), "x").unwrap();
    let r = Roots {
        device: Some(scratch),
        distro: None,
        commons: None,
    };
    let e = tree::load(&r).unwrap_err().join("\n");
    assert!(e.contains("parts/readme.md"), "{e}");
    assert!(!e.contains("README.md:"), "{e}");
}
