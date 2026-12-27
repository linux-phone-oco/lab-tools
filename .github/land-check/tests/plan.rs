//! What a change can break, on this repository's real graph and rules. The expected sets name their sources:
//! `cargo metadata` for who depends on whom, rules.toml's `by` for who reads and runs what.

use land_check::changed::Changed;
use land_check::graph::Graph;
use land_check::plan::{plan, Plan, Scope, Why};
use land_check::rules::Rules;
use std::collections::BTreeSet;
use std::path::PathBuf;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn planned(files: &[&str]) -> Plan {
    let graph = Graph::read(&root()).expect("cargo metadata");
    let rules = Rules::read(&root()).expect("rules.toml");
    let changed = Changed::Files(files.iter().map(|f| f.to_string()).collect());
    plan(&changed, &graph, &rules)
}

fn crates(p: &Plan) -> BTreeSet<&str> {
    match &p.scope {
        Scope::Part(c) => c.keys().map(String::as_str).collect(),
        Scope::Whole(why) => panic!("the whole, because {why}"),
    }
}

fn whole(files: &[&str]) -> String {
    match planned(files).scope {
        Scope::Whole(why) => why,
        Scope::Part(c) => panic!("{files:?} ran only {:?}", c.keys().collect::<Vec<_>>()),
    }
}

fn set(names: &[&'static str]) -> BTreeSet<&'static str> {
    names.iter().copied().collect()
}

#[test]
fn health_alone_runs_health_its_program_s_readers_and_the_virtual_machine_tests() {
    let p = planned(&["health/src/main.rs"]);
    // no member depends on lpoco-health (cargo metadata); lpoco's mcp test and devlab's one_program test build
    // and run the family's programs; osfact/tests/packaged_deb.rs asks that the health files a config names are there;
    // lpoco-bringup's root_qemu runs the program inside a root it boots
    assert_eq!(
        crates(&p),
        set(&[
            "lpoco",
            "lpoco-bringup",
            "lpoco-health",
            "lpoco-lab",
            "osfact"
        ])
    );
    assert!(p.runs("lpoco-bringup", "root_qemu", true), "{p:?}");
    assert!(p.runs("osfact", "packaged_deb", true), "{p:?}");
    assert!(p.runs("lpoco-health", "lpoco-health", false), "{p:?}");
    assert!(p.runs("lpoco-health", "release", true), "{p:?}");
    assert!(p.runs("lpoco", "mcp", true), "{p:?}");
    assert!(p.runs("lpoco-lab", "one_program", true), "{p:?}");
    assert!(!p.runs("lpoco", "install_from_tag", true), "{p:?}");
    assert!(!p.runs("lpoco-lab", "lpoco-lab", false), "{p:?}");
    assert!(p.runs("lpoco-bringup", "handover_qemu", true), "{p:?}");
    assert!(p.runs("lpoco-bringup", "start_qemu", true), "{p:?}");
    assert!(p.runs("lpoco-lease-petter", "handover", true), "{p:?}");
    assert!(!p.runs("lpoco-bringup", "bisect", true), "{p:?}");
    assert!(!p.runs("osfact", "parts", true), "{p:?}");
}

#[test]
fn cargo_lock_runs_the_whole() {
    assert!(whole(&["Cargo.lock", "health/src/main.rs"]).contains("Cargo.lock"));
}

#[test]
fn a_crate_s_manifest_the_makefile_the_workflows_and_the_toolchain_run_the_whole() {
    for f in [
        "Cargo.toml",
        "tone/Cargo.toml",
        "Makefile",
        ".github/workflows/ci.yml",
        ".github/land-check/rules.toml",
        "release-plz.toml",
        "rust-toolchain.toml",
        "tone/rust-toolchain",
    ] {
        assert!(whole(&[f]).contains(f), "{f}");
    }
}

#[test]
fn a_path_the_graph_does_not_know_runs_the_whole() {
    for f in [
        "README.md",
        "parts/README.md",
        "packaging/alpine/APKBUILD",
        "a-new-folder/x.rs",
        "nixpkgs.nix",
    ] {
        assert!(whole(&[f, "health/src/main.rs"]).contains(f), "{f}");
    }
}

#[test]
fn a_file_another_crate_compiles_in_runs_that_crate_too() {
    // devlab/src/suite.rs include_str!s health/suite/lib.sh
    let p = planned(&["health/suite/lib.sh"]);
    let got = crates(&p);
    assert!(got.contains("lpoco-lab"), "{got:?}");
    assert!(got.contains("lpoco-health"), "{got:?}");
    // osfact/tests/composition.rs reads it; only osfact's tests do, so what depends on osfact cannot differ
    assert!(got.contains("osfact"), "{got:?}");
    assert!(!got.contains("lpoco-layer"), "{got:?}");
    assert!(p.runs("lpoco", "marks_names", true), "{p:?}");
}

#[test]
fn a_change_runs_every_crate_that_depends_on_it_however_far() {
    // cargo metadata: osfact <- lpoco-manifest (dependency) <- lpoco-host; osfact <- lpoco-layer, lpoco-bringup,
    // lpoco-lab; lpoco and lpoco-lab run the family's programs
    let p = planned(&["osfact/src/lib.rs"]);
    assert_eq!(
        crates(&p),
        set(&[
            "lpoco",
            "lpoco-bringup",
            "lpoco-health",
            "lpoco-host",
            "lpoco-lab",
            "lpoco-layer",
            "lpoco-manifest",
            "lpoco-promote",
            "osfact",
        ])
    );
    let Scope::Part(tested) = &p.scope else {
        unreachable!()
    };
    assert_eq!(
        tested["osfact"].why,
        Why::Touched("osfact/src/lib.rs".into())
    );
    assert_eq!(tested["lpoco-layer"].why, Why::DependsOn("osfact".into()));
    assert_eq!(tested["lpoco-layer"].only, None);
}

#[test]
fn a_dev_or_build_dependency_counts() {
    // cargo metadata: image-install depends on image-set; osfact depends on image-set; a change there reaches both
    let got = crates(&planned(&["image-set/src/lib.rs"])).len();
    assert!(got > 3, "{got}");
    let graph = Graph::parse(
        br#"{"workspace_root":"/w","packages":[
          {"name":"a","manifest_path":"/w/a/Cargo.toml","dependencies":[]},
          {"name":"b","manifest_path":"/w/b/Cargo.toml","dependencies":[{"name":"a","kind":"dev","path":"/w/a"}]},
          {"name":"c","manifest_path":"/w/c/Cargo.toml","dependencies":[{"name":"a","kind":"build","path":"/w/a"}]},
          {"name":"d","manifest_path":"/w/d/Cargo.toml","dependencies":[{"name":"serde","kind":null}]}]}"#,
    )
    .unwrap();
    let p = plan(
        &Changed::Files(["a/src/lib.rs".to_string()].into()),
        &graph,
        &Rules::parse("whole-names = []").unwrap(),
    );
    assert_eq!(crates(&p), set(&["a", "b", "c"]));
}

#[test]
fn the_fixtures_and_changelogs_another_crate_reads_run_it() {
    // lpoco/tests/release_family.rs reads every member's CHANGELOG.md and host/src/family.rs
    assert!(planned(&["tone/CHANGELOG.md"]).runs("lpoco", "release_family", true));
    assert!(planned(&["host/src/family.rs"]).runs("lpoco", "release_family", true));
    // bringup/tests/handover_qemu.rs builds lpoco-lease-petter and boots it
    assert!(crates(&planned(&["lease-petter/src/main.rs"])).contains("lpoco-bringup"));
}

#[test]
fn a_change_that_is_not_known_runs_the_whole() {
    let graph = Graph::read(&root()).expect("cargo metadata");
    let rules = Rules::read(&root()).expect("rules.toml");
    let p = plan(
        &Changed::Unknown("origin's default branch is not known here".into()),
        &graph,
        &rules,
    );
    assert_eq!(
        p.scope,
        Scope::Whole("origin's default branch is not known here".into())
    );
}

#[test]
fn the_statement_names_the_crates_and_why() {
    let said = planned(&["health/src/main.rs"]).statement();
    let members = Graph::read(&root()).expect("cargo metadata").members.len();
    let counted = format!("every test of 1 of {members} crates and the named tests of 4 more");
    assert!(said.contains(&counted), "{said}");
    assert!(
        said.contains("lpoco-health (touched health/src/main.rs)"),
        "{said}"
    );
    assert!(
        said.contains("lpoco-lab only one_program (runs lpoco-health's program)"),
        "{said}"
    );
    assert!(said.contains("handover_qemu"), "{said}");
    let said = planned(&["Cargo.lock"]).statement();
    assert!(
        said.contains("whole workspace") && said.contains("Cargo.lock"),
        "{said}"
    );
}

#[test]
fn every_rule_names_what_is_there() {
    let graph = Graph::read(&root()).expect("cargo metadata");
    let rules = Rules::read(&root()).expect("rules.toml");
    rules.check(&root(), &graph).unwrap();
    let gone = Rules::parse(
        "whole-names = []\n[[reads]]\npath = \"health/gone/\"\nreaders = [\"lpoco-nobody\", \"lpoco:gone_test\"]\nby = \"x\"\n\
         [[always]]\npackage = \"lpoco-bringup\"\ntargets = [\"renamed_qemu\"]\nwhy = \"x\"\n",
    )
    .unwrap();
    let e = gone.check(&root(), &graph).unwrap_err();
    for wrong in [
        "health/gone/",
        "lpoco-nobody",
        "lpoco gone_test",
        "lpoco-bringup renamed_qemu",
    ] {
        assert!(e.contains(wrong), "{wrong}: {e}");
    }
}

#[test]
fn this_tree_has_no_undeclared_read() {
    let graph = Graph::read(&root()).expect("cargo metadata");
    let rules = Rules::read(&root()).expect("rules.toml");
    let found = land_check::scan::undeclared(&root(), &graph, &rules).expect("the scan");
    assert!(
        found.is_empty(),
        "declare in rules.toml (or not-a-read): {found:#?}"
    );
}

#[test]
fn a_read_no_rule_declares_is_seen_and_one_a_rule_names_is_not() {
    let graph = Graph::read(&root()).expect("cargo metadata");
    let none = Rules::parse("whole-names = []").unwrap();
    let found = land_check::scan::undeclared(&root(), &graph, &none).expect("the scan");
    // lpoco/tests/marks_names.rs reads health/suite/lpoco-health.service; devlab's code compiles in health/suite
    assert!(
        found
            .iter()
            .any(|u| u.package == "lpoco" && u.path == "health/suite/lpoco-health.service"),
        "{found:#?}"
    );
    assert!(found.iter().any(|u| u.package == "lpoco-lab"), "{found:#?}");
    // a rule for the tests of a crate does not cover its code
    let tests_only = Rules::parse(
        "whole-names = []\n[[reads]]\npath = \"health/suite/\"\nreaders = [\"lpoco-lab:tests\"]\nby = \"x\"\n",
    )
    .unwrap();
    let found = land_check::scan::undeclared(&root(), &graph, &tests_only).expect("the scan");
    assert!(
        found
            .iter()
            .any(|u| u.package == "lpoco-lab" && u.file == "devlab/src/suite.rs"),
        "{found:#?}"
    );
}

#[test]
fn the_release_s_install_runs_elsewhere_unless_the_install_path_changed() {
    // lpoco/tests/install_from_tag.rs installs from the released tags: a change in hand cannot break them
    for change in [
        &["health/src/main.rs"][..],
        &["lpoco/src/main.rs"],
        &["Cargo.lock"],
    ] {
        let p = planned(change);
        assert!(!p.runs("lpoco", "install_from_tag", true), "{change:?}");
        assert!(
            p.statement()
                .contains("not run here: lpoco install_from_tag (runs after each release"),
            "{}",
            p.statement()
        );
    }
    for change in [
        "lpoco/tests/install_from_tag.rs",
        "bringup/tests/fixtures/device.toml",
        "release-plz.toml",
        "bringup/Cargo.toml",
    ] {
        let p = planned(&[change]);
        assert!(p.runs("lpoco", "install_from_tag", true), "{change}");
        assert!(!p.statement().contains("not run here"), "{change}");
    }
    // when the change is not known, nothing is left out
    let graph = Graph::read(&root()).expect("cargo metadata");
    let rules = Rules::read(&root()).expect("rules.toml");
    let p = plan(&Changed::Unknown("x".into()), &graph, &rules);
    assert!(p.runs("lpoco", "install_from_tag", true));
}

#[test]
fn a_folder_joined_in_a_source_that_climbs_out_of_its_crate_is_seen() {
    let graph = Graph::read(&root()).expect("cargo metadata");
    let tone = graph.member("lpoco-tone").unwrap();
    let climbing =
        r#"Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("tone").join("README.md")"#;
    let found = land_check::scan::named_paths(climbing, &[tone]);
    assert_eq!(found, [("tone".to_string(), "lpoco-tone".to_string())]);
    // a scratch folder of the same name, also in a file that climbs elsewhere, names no crate
    let scratch = format!("{climbing}; tmp(\"x\").join(\"tone\")")
        .replace(".join(\"..\").join(\"tone\")", "");
    assert!(
        land_check::scan::named_paths(&scratch, &[tone]).is_empty(),
        "{scratch}"
    );
}

#[test]
fn a_crate_read_counts_also_after_a_test_only_read_had_the_crate_in() {
    // two rules on two files, the test-only one met first: what depends on the reader must still follow
    let graph = Graph::read(&root()).expect("cargo metadata");
    let rules = Rules::parse(
        "whole-names = []\n[[reads]]\npath = \"attended/README.md\"\nreaders = [\"osfact:tests\"]\nby = \"x\"\n\
         [[reads]]\npath = \"tone/README.md\"\nreaders = [\"osfact\"]\nby = \"x\"\n",
    )
    .unwrap();
    let files = ["attended/README.md", "tone/README.md"].map(str::to_string);
    let p = plan(&Changed::Files(files.into()), &graph, &rules);
    assert!(crates(&p).contains("lpoco-layer"), "{p:?}");
}

#[test]
fn a_family_s_new_program_needs_no_listing() {
    let rules = Rules::read(&root()).expect("rules.toml");
    assert!(rules.runs.iter().any(|r| r.names("lpoco-something-new")));
}

#[test]
fn a_crate_of_its_own_runs_itself_and_a_new_family_program_also_what_lists_it() {
    // cargo metadata: nothing depends on lpoco-root-finder or text-tidy; lpoco-root-finder is one of the family's
    // programs, which lpoco's mcp test and devlab's one_program test build and list; text-tidy is not
    let p = planned(&["root-finder/src/verdict.rs"]);
    assert_eq!(
        crates(&p),
        set(&["lpoco", "lpoco-lab", "lpoco-root-finder"])
    );
    assert!(p.runs("lpoco", "mcp", true), "{p:?}");
    assert!(p.runs("lpoco-lab", "one_program", true), "{p:?}");
    assert!(p.runs("lpoco-root-finder", "program", true), "{p:?}");
    assert!(!p.runs("lpoco", "release_family", true), "{p:?}");
    let p = planned(&["text-tidy/src/lib.rs"]);
    assert_eq!(crates(&p), set(&["text-tidy"]));
    assert!(p.runs("text-tidy", "tidy", true), "{p:?}");
    // lpoco/tests/release_family.rs reads every member's changelog
    for log in ["root-finder/CHANGELOG.md", "text-tidy/CHANGELOG.md"] {
        assert!(
            planned(&[log]).runs("lpoco", "release_family", true),
            "{log}"
        );
    }
}

#[test]
fn every_file_a_package_config_ships_runs_the_tests_that_read_it() {
    // osfact/tests/packaged_deb.rs and systemd_timer_unit.rs read what each packaging/deb/*.nfpm.yaml names
    let mut shipped = Vec::new();
    for entry in std::fs::read_dir(root().join("packaging/deb")).unwrap() {
        let text = std::fs::read_to_string(entry.unwrap().path()).unwrap_or_default();
        shipped.extend(
            text.lines()
                .filter_map(|l| l.trim().strip_prefix("- src: "))
                .filter(|s| root().join(s).is_file())
                .map(str::to_string),
        );
    }
    assert!(shipped.len() > 3, "{shipped:?}");
    for file in shipped {
        let p = planned(&[&file]);
        for target in ["packaged_deb", "systemd_timer_unit"] {
            assert!(p.runs("osfact", target, true), "{file} {target}: {p:?}");
        }
    }
}

#[test]
fn an_undeclared_read_makes_it_the_whole() {
    let p = planned(&["health/src/main.rs"]).or_whole(Some("x names y".into()));
    assert_eq!(p.scope, Scope::Whole("x names y".into()));
}
