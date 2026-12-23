//! `image_install::install_tables::check`: image-install alone reads and checks [install] of a device.toml, and
//! [device] as it needs it (decision 2026-11-28-osfact-s-tables-in-device-toml-are-read-and, amended by
//! 2026-12-23-osfact-makes-images-image-install-installs-them). The text is a copy of osfact's walleye fixture; the
//! tables that are osfact's or the lab's are not read.

use image_install::install_tables::check;

const FIXTURE: &str = include_str!("fixtures/google-walleye/device.toml");

#[test]
fn the_fixture_declaration_passes() {
    check(FIXTURE).unwrap();
}

#[test]
fn a_misspelled_key_of_each_table_it_reads_is_refused_naming_it() {
    for (from, to) in [
        ("shell_port", "shell_prot"),
        ("size_mib", "size_mb"),
        ("back_on", "back_no"),
        ("serial_env", "serial_var"),
        ("[install.way_back]", "[install.wayback]"),
    ] {
        assert!(FIXTURE.contains(from), "the fixture has no {from}");
        let e = check(&FIXTURE.replace(from, to)).unwrap_err();
        assert!(e.contains(to), "the refusal names {to}: {e}");
    }
}

#[test]
fn a_table_that_is_osfacts_or_the_labs_is_not_read() {
    check(&format!("{FIXTURE}\n[lab_only]\nanything = 1\n")).unwrap();
    let misspelled = FIXTURE.replace("pagesize", "pagesise");
    assert_ne!(misspelled, FIXTURE);
    check(&misspelled).unwrap();
}
