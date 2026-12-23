//! The plans of walleye's declaration (items osfact-pack-writes-the-ram-root-plan,
//! osfact-pack-writes-switch-root-plans, osfact-pack-declares-after): what `image-install plan` makes of [install] for
//! the images of a set, and what it refuses. Each check names its source; the declaration is
//! tests/fixtures/google-walleye/device.toml.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures")
}

fn scratch(name: &str) -> PathBuf {
    std::env::temp_dir().join(format!("image-install-{name}-{}", std::process::id()))
}

fn device() -> PathBuf {
    fixtures().join("google-walleye/device.toml")
}

/// `image-install check --device FILE [--image NAME]`: whether it passed, and what it said.
fn check(device: &Path, image: Option<&str>) -> (bool, String, String) {
    let mut command = Command::new(env!("CARGO_BIN_EXE_image-install"));
    command.args(["check", "--device"]).arg(device);
    if let Some(image) = image {
        command.args(["--image", image]);
    }
    let run = command.output().expect("image-install runs");
    (
        run.status.success(),
        String::from_utf8_lossy(&run.stdout).into_owned(),
        String::from_utf8_lossy(&run.stderr).into_owned(),
    )
}

/// Item osfact-pack-writes-the-ram-root-plan. Where the expected values come from (a check names its source):
/// the plan that boots, pushes and enters is tests/fixtures/plans/walleye-root-in-ram.toml (its own header names its
/// sources: google-walleye-lab's build/initramfs-modem and procedures/steps/src/modem_boot.rs); the declaration's
/// [install.connection], [install.root] and [install.way_back] in tests/fixtures/google-walleye/device.toml carry
/// those same values. The pack made from the declaration must list the same commands, in the same order.
fn commands_of(text: &str) -> Vec<String> {
    let plan = image_install::install::read(text).expect("install::read accepts the plan");
    image_install::install::commands(&plan).expect("commands")
}

fn files_named(boot_sum: &str, root_sum: &str) -> image_install::plan::Images {
    image_install::plan::Images {
        rootfs: ("rootfs.img".into(), "2".repeat(64)),
        boot: ("boot.img".into(), boot_sum.into()),
        root: ("root.tar.gz".into(), root_sum.into()),
    }
}

#[test]
fn the_declaration_makes_the_plan_that_boots_pushes_and_enters_in_order() {
    let declaration = fs::read_to_string(device()).expect("fixture");
    let made = image_install::plan::plan_text(
        &declaration,
        &files_named(&"0".repeat(64), &"1".repeat(64)),
    )
    .expect("the plan");
    let want = fs::read_to_string(fixtures().join("plans/walleye-root-in-ram.toml")).expect("plan");
    assert_eq!(
        commands_of(&made),
        commands_of(&want),
        "the pack's plan lists other commands than the walleye plan of walleye-root-in-ram.toml:\n{made}"
    );
    let plan = image_install::install::read(&made).expect("read");
    let order: Vec<_> = plan.install.step.iter().map(|s| s.action).collect();
    assert_eq!(
        order,
        [
            image_install::install::StepAction::BootFromRam,
            image_install::install::StepAction::Push,
            image_install::install::StepAction::Enter
        ]
    );
    let root = plan
        .install
        .image
        .iter()
        .find(|i| i.name == "root")
        .expect("root image");
    assert_eq!(
        root.sha256,
        "1".repeat(64),
        "the root image's sha256 is the compressed file's"
    );
    assert_eq!(
        root.compression,
        Some(image_install::install::Compression::Gzip)
    );
}

/// The declaration without one table: its lines up to the next table header.
fn without_table(text: &str, header: &str) -> String {
    let mut dropping = false;
    let kept: Vec<&str> = text
        .lines()
        .filter(|l| {
            if l.starts_with('[') {
                dropping = l.trim() == header;
            }
            !dropping
        })
        .collect();
    kept.join("\n")
}

#[test]
fn a_declaration_with_a_connection_and_no_root_is_refused_naming_the_table() {
    let declaration = fs::read_to_string(device()).expect("fixture");
    let declaration = without_table(&declaration, "[install.root]");
    let said = image_install::plan::plan_text(
        &declaration,
        &files_named(&"0".repeat(64), &"1".repeat(64)),
    )
    .expect_err("refused");
    assert!(said.contains("[install.root]"), "{said}");
}

#[test]
fn the_plan_is_the_walleye_plan_value_for_value() {
    // Source: plans/walleye-root-in-ram.toml; commands() leaves out waits, checks and ways, so the values are compared.
    let declaration = fs::read_to_string(device()).expect("fixture");
    let made = image_install::plan::plan_text(
        &declaration,
        &files_named(&"0".repeat(64), &"1".repeat(64)),
    )
    .expect("the plan");
    let want = fs::read_to_string(fixtures().join("plans/walleye-root-in-ram.toml")).expect("plan");
    let (made, want): (toml::Value, toml::Value) = (
        toml::from_str(&made).expect("made"),
        toml::from_str(&want).expect("want"),
    );
    assert_eq!(made, want);
}

#[test]
fn a_declaration_without_the_install_tables_makes_the_boot_only_plan() {
    // Source: plans/walleye-ram.toml (boot from RAM, way back fastboot reboot, wait = [boot] back_wait = 240).
    let text = fs::read_to_string(device()).expect("fixture");
    let cut = text
        .find("\n# Proposed (item osfact-pack-writes")
        .expect("the install tables");
    let made = image_install::plan::plan_text(
        &text[..cut],
        &files_named(&"0".repeat(64), &"1".repeat(64)),
    )
    .expect("the plan");
    let plan = image_install::install::read(&made).expect("read");
    assert!(plan.install.connection.is_none());
    assert_eq!(plan.install.step.len(), 1);
    assert_eq!(plan.install.way_back.wait, 240);
    assert_eq!(
        plan.install.way_back.via,
        image_install::install::Transport::Fastboot
    );
}

#[test]
fn a_root_declared_without_a_connection_is_refused_naming_both_tables() {
    let declaration = fs::read_to_string(device()).expect("fixture");
    let declaration = without_table(&declaration, "[install.connection]");
    let said = image_install::plan::plan_text(
        &declaration,
        &files_named(&"0".repeat(64), &"1".repeat(64)),
    )
    .expect_err("refused");
    assert!(
        said.contains("[install.root]") && said.contains("[install.connection]"),
        "{said}"
    );
}

#[test]
fn the_binds_a_declaration_makes_reach_the_enter_step_in_order() {
    let declaration = fs::read_to_string(device()).expect("fixture");
    let check = "check = \"test -e /mm/sbin/init\"";
    assert!(
        declaration.contains(check),
        "the fixture's [install.root] moved"
    );
    let declaration = declaration.replace(
        check,
        &format!("{check}\nbinds = [\"proc\", \"sys\", \"dev\"]"),
    );
    let made = image_install::plan::plan_text(
        &declaration,
        &files_named(&"0".repeat(64), &"1".repeat(64)),
    )
    .expect("the plan");
    let plan = image_install::install::read(&made).expect("read");
    let enter = plan.install.step.last().expect("a step");
    assert_eq!(
        enter.binds,
        [
            image_install::install::Bind::Proc,
            image_install::install::Bind::Sys,
            image_install::install::Bind::Dev
        ]
    );
}

/// Item osfact-pack-writes-switch-root-plans. Where the expected values come from (a check names its source):
/// the plan is tests/fixtures/plans/walleye-switch-root.toml (its header names its sources: decision
/// 2026-11-28-test-image-boots-its-root-by-a-real-init, google-walleye-lab's build/initramfs-modem); after a
/// switch_root the root is / , so the check looks at /sbin/init (the walleye coordinator's ask, google-walleye-lab #1522).
/// The declaration is the chroot fixture with the lines a switch-root needs: how, [install.root_connection], root_command.
fn switch_root_declaration() -> String {
    let text = fs::read_to_string(device()).expect("fixture");
    let root = "command = \"/sbin/init\"";
    let check = "check = \"test -e /mm/sbin/init\"";
    let way = "[install.way_back]";
    for anchor in [root, check, way] {
        assert!(text.contains(anchor), "the fixture's `{anchor}` moved");
    }
    text.replace(root, &format!("how = \"switch-root\"\n{root}"))
        .replace(check, "check = \"test -e /sbin/init\"")
        .replace(
            way,
            &format!(
                "[install.root_connection]\naddress = \"172.16.43.1\"\nport = 22\nuser = \"root\"\nkey = \"/run/osfact/test-image-key\"\nwait = 60\n\n{way}\nroot_command = \"reboot\""
            ),
        )
}

fn made_from(declaration: &str) -> Result<String, String> {
    image_install::plan::plan_text(declaration, &files_named(&"0".repeat(64), &"1".repeat(64)))
}

#[test]
fn a_switch_root_declaration_packs_into_the_switch_root_plan_checked_at_sbin_init() {
    let made = made_from(&switch_root_declaration()).expect("the plan");
    let plan = image_install::install::read(&made).expect("read");
    let enter = plan.install.step.last().expect("a step");
    assert_eq!(enter.how, Some(image_install::install::Enter::SwitchRoot));
    assert_eq!(enter.check.as_deref(), Some("test -e /sbin/init"));
    let want = fs::read_to_string(fixtures().join("plans/walleye-switch-root.toml")).expect("plan");
    let (made, want): (toml::Value, toml::Value) = (
        toml::from_str(&made).expect("made"),
        toml::from_str(&want).expect("want"),
    );
    // the fixture plan's check is the lab's other proof (/etc/alpine-release): every other value is the same
    let drop_check = |mut v: toml::Value| {
        v["install"]["step"][2]
            .as_table_mut()
            .expect("enter")
            .remove("check");
        v
    };
    assert_eq!(drop_check(made), drop_check(want));
}

#[test]
fn the_switch_root_plan_runs_on_the_stand_in() {
    let made = made_from(&switch_root_declaration()).expect("the plan");
    let plan = image_install::install::read(&made).expect("read");
    let said = image_install::install::commands(&plan).expect("commands");
    assert!(
        said.iter().any(|l| l.contains("switch_root")),
        "no switch_root in {said:?}"
    );
}

#[test]
fn a_chroot_declaration_still_packs_as_before() {
    let made = made_from(&fs::read_to_string(device()).expect("fixture")).expect("the plan");
    let plan = image_install::install::read(&made).expect("read");
    let enter = plan.install.step.last().expect("a step");
    assert_eq!(enter.how, Some(image_install::install::Enter::Chroot));
    assert!(plan.install.root_connection.is_none());
    assert!(plan.install.way_back.root_command.is_none());
}

#[test]
fn a_switch_root_declaration_without_root_connection_is_refused_naming_it() {
    let declaration = without_table(&switch_root_declaration(), "[install.root_connection]");
    let said = made_from(&declaration).expect_err("refused");
    assert!(said.contains("[install.root_connection]"), "{said}");
}

#[test]
fn a_switch_root_check_that_looks_under_the_old_root_is_refused_naming_the_path() {
    let declaration =
        switch_root_declaration().replace("test -e /sbin/init", "test -e /mm/sbin/init");
    let said = made_from(&declaration).expect_err("refused");
    assert!(
        said.contains("/mm/sbin/init") && said.contains("/sbin/init"),
        "{said}"
    );
}

#[test]
fn a_switch_root_check_naming_the_old_root_is_refused_in_each_spelling_and_other_paths_pass() {
    // The refused forms: the old root with and without a trailing path, in quotes; the kept: a path that only contains it.
    for refused in [
        "test -d /mm",
        "ls '/mm/sbin'",
        "test -e /mm/sbin/init",
        "true && test -e /mm/x",
        "(test -e /mm/x)",
        "true;test -e /mm/x",
        "true||ls /mm",
    ] {
        let d = switch_root_declaration().replace("test -e /sbin/init", refused);
        let said = made_from(&d).expect_err(refused);
        assert!(said.contains("/mm"), "{refused}: {said}");
    }
    for kept in ["test -e /var/mm/x", "test -e /mmc/x"] {
        let d = switch_root_declaration().replace("test -e /sbin/init", kept);
        made_from(&d).unwrap_or_else(|e| panic!("{kept} was refused: {e}"));
    }
}

#[test]
fn a_switch_root_declaration_without_root_command_is_refused_naming_it() {
    let d = switch_root_declaration().replace("root_command = \"reboot\"\n", "");
    let said = made_from(&d).expect_err("refused");
    assert!(said.contains("root_command"), "{said}");
}

#[test]
fn a_chroot_declaration_with_switch_root_keys_is_refused_naming_how() {
    let d = switch_root_declaration().replace("how = \"switch-root\"\n", "");
    let said = made_from(&d).expect_err("refused");
    assert!(
        said.contains("how") && said.contains("switch-root"),
        "{said}"
    );
}

/// Item osfact-pack-declares-after. Where the expected values come from: osfact's own plan field `after`
/// (src/install.rs `After`, kebab-case `stay` | `way-back`, read since osfact 0.9.0, lab-tools #570) and the ask of the
/// walleye coordinator (google-walleye-lab #1533): device.toml's `[install] after = "way-back"` packs into a plan
/// with `after = "way-back"`. The declaration is the walleye fixture with the key added under `[install]`.
fn with_after(value: &str) -> String {
    let text = fs::read_to_string(device()).expect("fixture");
    let anchor = "[install.connection]";
    assert!(text.contains(anchor), "the fixture's `{anchor}` moved");
    text.replace(
        anchor,
        &format!("[install]\nafter = \"{value}\"\n\n{anchor}"),
    )
}

#[test]
fn a_declared_after_way_back_packs_into_a_plan_that_runs_the_way_back_after_a_good_run() {
    let made = made_from(&with_after("way-back")).expect("the plan");
    let plan = image_install::install::read(&made).expect("read");
    assert_eq!(plan.install.after, image_install::install::After::WayBack);
    let value: toml::Value = toml::from_str(&made).expect("toml");
    assert_eq!(value["install"]["after"].as_str(), Some("way-back"));
}

#[test]
fn a_declared_after_stay_and_no_after_both_pack_as_stay() {
    for text in [
        with_after("stay"),
        fs::read_to_string(device()).expect("fixture"),
    ] {
        let made = made_from(&text).expect("the plan");
        let plan = image_install::install::read(&made).expect("read");
        assert_eq!(plan.install.after, image_install::install::After::Stay);
    }
}

#[test]
fn an_unknown_after_is_refused_naming_the_field() {
    let said = made_from(&with_after("forever")).expect_err("refused");
    assert!(
        said.contains("forever") && said.contains("stay") && said.contains("way-back"),
        "{said}"
    );
}

#[test]
fn a_declared_after_way_back_on_a_boot_only_declaration_is_refused_naming_after_and_the_shell() {
    let text = without_table(&with_after("way-back"), "[install.connection]");
    let text = without_table(&text, "[install.root]");
    let text = without_table(&text, "[install.way_back]");
    let said = made_from(&text).expect_err("refused");
    assert!(
        said.contains("after = way-back") && said.contains("via shell"),
        "{said}"
    );
}

#[test]
fn a_boot_only_declaration_with_a_back_on_makes_a_fastboot_way_back_that_is_confirmed() {
    // Source: the fixture's own [install.way_back] back_on (the known good is Android, which answers adb); the boot-only
    // declaration is the fixture cut before its install tables, with a way_back table that names only back_on.
    let text = fs::read_to_string(device()).expect("fixture");
    let cut = text
        .find("\n# Proposed (item osfact-pack-writes")
        .expect("the install tables");
    let declaration = format!(
        "{}\n[install.way_back]\nback_on = [\"adb\", \"-s\", \"{{serial}}\", \"get-state\"]\n",
        &text[..cut]
    );
    let made = image_install::plan::plan_text(
        &declaration,
        &files_named(&"0".repeat(64), &"1".repeat(64)),
    )
    .expect("the plan");
    let plan = image_install::install::read(&made).expect("read");
    assert!(plan.install.connection.is_none());
    assert_eq!(
        plan.install.way_back.via,
        image_install::install::Transport::Fastboot
    );
    assert_eq!(
        plan.install.way_back.back_on,
        Some(
            ["adb", "-s", "{serial}", "get-state"]
                .map(String::from)
                .to_vec()
        )
    );
}

#[test]
fn a_boot_only_way_back_that_names_a_command_is_refused_naming_it() {
    let text = fs::read_to_string(device()).expect("fixture");
    let cut = text
        .find("\n# Proposed (item osfact-pack-writes")
        .expect("the install tables");
    let declaration = format!(
        "{}\n[install.way_back]\ncommand = \"sync\"\nback_on = [\"true\"]\n",
        &text[..cut]
    );
    let said = image_install::plan::plan_text(
        &declaration,
        &files_named(&"0".repeat(64), &"1".repeat(64)),
    )
    .expect_err("refused");
    assert!(
        said.contains("command") && said.contains("[install.connection]"),
        "{said}"
    );
}

#[test]
fn a_boot_only_way_back_without_back_on_is_refused_naming_it() {
    let text = fs::read_to_string(device()).expect("fixture");
    let cut = text
        .find("\n# Proposed (item osfact-pack-writes")
        .expect("the install tables");
    let declaration = format!("{}\n[install.way_back]\n", &text[..cut]);
    let said = image_install::plan::plan_text(
        &declaration,
        &files_named(&"0".repeat(64), &"1".repeat(64)),
    )
    .expect_err("refused");
    assert!(said.contains("back_on"), "{said}");
}

#[test]
fn a_way_back_with_a_connection_and_no_command_is_refused_naming_it() {
    let declaration = fs::read_to_string(device()).expect("fixture");
    let line = declaration
        .lines()
        .find(|l| l.starts_with("command = \"sync"))
        .expect("the way back's command");
    let said = image_install::plan::plan_text(
        &declaration.replace(line, ""),
        &files_named(&"0".repeat(64), &"1".repeat(64)),
    )
    .expect_err("refused");
    assert!(said.contains("command"), "{said}");
}

/// Item install-lease-and-hard-limit-per-image, at the command: the lease is the image's
/// (`[install.lease.IMAGE]`), and `--image` says which image is meant. The values are google-walleye-lab's
/// (device.toml at 1e2871e1: [images.proven-4-lease]'s lease; [images.proven-4] reads none).
#[test]
fn check_says_the_lease_of_the_image_it_is_told_and_none_for_another() {
    let dir = scratch("check-image-lease");
    fs::create_dir_all(&dir).expect("dir");
    let file = dir.join("device.toml");
    let lease = "\n[install.lease.proven-4-lease]\npath = \"/run/walleye/lease\"\nreach = 90\nperiod = 30\nhard_limit = 900\n";
    let text = fs::read_to_string(device()).expect("fixture") + lease;
    fs::write(&file, &text).expect("write");
    let (ok, out, err) = check(&file, Some("proven-4-lease"));
    assert!(ok, "{out}{err}");
    assert!(
        out.contains("lease for image proven-4-lease: /run/walleye/lease every 30 s, 90 s ahead, never past 900 s"),
        "{out}"
    );
    let (ok, out, err) = check(&file, Some("proven-4"));
    assert!(ok, "{out}{err}");
    assert!(
        out.contains("lease for image proven-4: none (declared for proven-4-lease)"),
        "{out}"
    );
    // and no plan is made of an image that is not named where the device declares a lease
    let said = made_from(&text).expect_err("a plan of no named image");
    assert!(
        said.contains("--image") && said.contains("proven-4-lease"),
        "{said}"
    );
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn check_refuses_a_declaration_without_back_wait_naming_file_and_key() {
    let dir = scratch("check-noback");
    fs::create_dir_all(&dir).expect("dir");
    let file = dir.join("device.toml");
    let text: String = fs::read_to_string(device())
        .expect("fixture")
        .lines()
        .filter(|l| !l.starts_with("back_wait"))
        .map(|l| format!("{l}\n"))
        .collect();
    fs::write(&file, text).expect("write");
    let (ok, out, err) = check(&file, None);
    assert!(!ok, "{out}");
    assert!(
        err.contains("device.toml") && err.contains("back_wait"),
        "{err}"
    );
    let _ = fs::remove_dir_all(&dir);
}
