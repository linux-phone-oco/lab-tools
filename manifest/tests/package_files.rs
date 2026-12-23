//! `[package_files]`: the packages that are files of the lab (docs decision
//! 2026-12-23-a-package-file-of-the-lab-is-said-in-device-toml). osfact alone reads it; the manifest keeps it unread.

use lpoco_manifest::Manifest;

#[test]
fn a_manifest_with_package_files_is_read_and_osfact_reads_the_table() {
    let text = format!(
        "[device]\ncodename = \"p\"\narch = \"aarch64\"\n[connection]\nuser = \"u\"\naddresses = [\"a\"]\n\
         [package_files]\ndir = \"packages\"\n[package_files.debian.firmware-p]\nfile = \"firmware-p_1_all.deb\"\n\
         sha256 = \"{}\"\n",
        "0".repeat(64)
    );
    Manifest::parse(&text).expect("the manifest reads");
    osfact::declaration::check(&text).expect("osfact reads its table");
}
