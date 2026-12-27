//! The proof of item osfact-layer-packing-seam, its last left part (a test of moved code lives with the code): osfact's own
//! tests of `materialize`, `kernel_package` (and its module-tree link check) and `bootimg_script`, which until now were
//! tested only through lpoco-layer. They start from a device declaration's text (osfact's fixture), not from an lpoco type.
//!
//! Where each expected value comes from (a check names its source):
//! the paths, the refusals and their words: layer/tests/pack.rs at origin/main adce21c (the tests named in each test's
//!   comment), which pinned this code before it moved (lab-tools #647-#652);
//! the boot script's header words and its dtb search: layer/tests/bootimg.rs at the same commit (`the_script_appends_the_dtb...`,
//!   `a_cmdline_a_shell_would_run_is_refused_in_the_script`), with the values of the fixture's `[boot]`
//!   (tests/fixtures/google-walleye/device.toml);
//! the refusals of values (a release word, a dtb word, os_version, no dtb, no os words, materialize's own refusals): the checks
//!   themselves, nfpm.rs `kernel_package`, `word()` and `materialize` (their messages are what is asserted);
//! the yaml of a kernel package (`arch: arm64`, a `type: tree` entry without a mode line): layer/tests/pack.rs
//!   `the_kernel_package_lays_out...` and `the_modules_tree_keeps_its_own_file_modes...`;
//! the kernel-install layout `/usr/lib/modules/RELEASE/{vmlinuz,dtb/..}`: kernel-install(8), as the doc comment of
//!   `nfpm::kernel_package` says.

mod common;

use osfact::boot::Boot;
use osfact::layer::Layer;
use osfact::nfpm::{self, Item, PackageSpec, Source};
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;

const DECLARATION: &str = include_str!("fixtures/google-walleye/device.toml");

fn layer() -> Layer {
    let t: toml::Table = DECLARATION.parse().unwrap();
    t["layer"].clone().try_into().unwrap()
}

fn boot() -> Boot {
    Boot::from_declaration(DECLARATION).expect("the fixture's [boot] is read")
}

/// The fixture's [boot] without the two keys the script cannot honour (the fixture declares both).
fn script_boot() -> Boot {
    let mut b = boot();
    b.avb_footer = false;
    b.kernel_compression = None;
    b
}

/// A fresh folder of this test's own.
fn dir(tag: &str) -> PathBuf {
    let d = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("nfpm-{tag}"));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    d
}

fn item(source: Source, dst: &str) -> Item {
    Item {
        source,
        dst: dst.into(),
        mode: 0o644,
        config: false,
    }
}

fn spec(items: Vec<Item>) -> PackageSpec {
    PackageSpec {
        name: "x-config".into(),
        arch: None,
        description: "x".into(),
        depends: vec![],
        items,
        post_install: None,
    }
}

// ---- materialize

#[test]
fn materialize_checks_tree_files_writes_text_and_keeps_links_and_folders() {
    let d = dir("mat");
    fs::create_dir_all(d.join("conf/sub")).unwrap();
    fs::write(d.join("conf/a.conf"), "a").unwrap();
    let stage = d.join("stage");
    let p = spec(vec![
        item(Source::Tree("conf/a.conf".into()), "/etc/a.conf"),
        item(Source::Text("hello\n".into()), "/etc/t/hello"),
        item(Source::Link("/usr/bin/real".into()), "/usr/bin/alias"),
        item(Source::Dir("conf/sub".into()), "/usr/share/sub"),
    ]);
    let es = nfpm::materialize(&p, &d, &stage).unwrap();
    assert_eq!(es.len(), 4);
    assert_eq!(es[0].src, d.join("conf/a.conf"));
    assert!(!es[0].tree && !es[0].link);
    // text is written under the stage, in the package's own folder, at the path it will have
    assert_eq!(es[1].src, stage.join("x-config/etc/t/hello"));
    assert_eq!(fs::read_to_string(&es[1].src).unwrap(), "hello\n");
    // a link's src is its target and nothing is written
    assert!(es[2].link && es[2].src == Path::new("/usr/bin/real"));
    // a folder is a tree
    assert!(es[3].tree && es[3].src == d.join("conf/sub"));
}

#[test]
fn materialize_refuses_a_tree_file_or_folder_the_layers_tree_lacks_and_names_it() {
    let d = dir("mat-missing");
    let stage = d.join("stage");
    let e = nfpm::materialize(
        &spec(vec![item(Source::Tree("ucm/HiFi.conf".into()), "/etc/x")]),
        &d,
        &stage,
    )
    .unwrap_err();
    assert!(
        e.contains("ucm/HiFi.conf") && e.contains("not a file"),
        "{e}"
    );
    let e = nfpm::materialize(
        &spec(vec![item(Source::Dir("modules".into()), "/usr/lib/m")]),
        &d,
        &stage,
    )
    .unwrap_err();
    assert!(e.contains("modules") && e.contains("not a folder"), "{e}");
}

#[test]
fn materialize_refuses_a_path_written_twice_in_one_package() {
    // layer/tests/pack.rs a_path_two_files_of_one_package_both_write_is_refused: nfpm would take one, silently
    let d = dir("mat-twice");
    let p = spec(vec![
        item(Source::Text("a".into()), "/etc/x"),
        item(Source::Text("b".into()), "/etc/x"),
    ]);
    let e = nfpm::materialize(&p, &d, &d.join("stage")).unwrap_err();
    assert!(e.contains("/etc/x") && e.contains("twice"), "{e}");
}

// ---- kernel_package

/// A finished kernel build as the doc comment of `kernel_package` names it: Image, kernel.release, dtbs/, modules/.
fn kernel_build(tag: &str, release: &str) -> PathBuf {
    let b = dir(tag).join("kbuild");
    fs::create_dir_all(b.join("dtbs/qcom")).unwrap();
    fs::create_dir_all(b.join("modules/kernel")).unwrap();
    fs::write(b.join("Image"), "image").unwrap();
    fs::write(b.join("kernel.release"), format!("{release}\n")).unwrap();
    fs::write(b.join("dtbs/qcom/msm8998-google-walleye.dtb"), "dtb").unwrap();
    fs::write(b.join("modules/modules.order"), "").unwrap();
    b
}

#[test]
fn the_kernel_package_lays_out_what_kernel_install_reads_and_is_arm64() {
    let b = kernel_build("k-layout", "7.3.0-walleye");
    let p = nfpm::kernel_package(&layer(), &b).unwrap();
    assert_eq!(p.name, "linux-google-walleye");
    assert_eq!(p.arch, Some("arm64"));
    let mut dst: Vec<(&str, bool)> = p
        .items
        .iter()
        .map(|i| (i.dst.as_str(), matches!(i.source, Source::Dir(_))))
        .collect();
    dst.sort();
    assert_eq!(
        dst,
        [
            ("/usr/lib/modules/7.3.0-walleye", true),
            (
                "/usr/lib/modules/7.3.0-walleye/dtb/qcom/msm8998-google-walleye.dtb",
                false
            ),
            ("/usr/lib/modules/7.3.0-walleye/vmlinuz", false),
        ]
    );
    // it packs: every item is on disk
    let es = nfpm::materialize(&p, &b, &b.join("stage")).unwrap();
    assert_eq!(es.len(), 3);
    let tree = p
        .items
        .iter()
        .find(|i| matches!(i.source, Source::Dir(_)))
        .unwrap();
    assert_eq!(tree.mode, 0o755);
    let text = fs::read_to_string(common::distribution_file("debian")).unwrap();
    let table = osfact::distro::read(&text).unwrap().package.unwrap();
    let y = nfpm::nfpm_yaml(&p, &table, None, "0.1.0", &es, None).unwrap();
    assert!(y.contains("arch: arm64\n"), "{y}");
    let entries: Vec<&str> = y.split("\n- src:").skip(1).collect();
    assert_eq!(entries.len(), 3, "{y}");
    for e in entries {
        let is_tree = e.contains("dst: \"/usr/lib/modules/7.3.0-walleye\"\n");
        assert_eq!(is_tree, e.contains("type: tree"), "{e}");
        assert_eq!(is_tree, !e.contains("mode:"), "{e}");
    }
}

#[test]
fn a_kernel_build_that_cannot_be_packed_right_is_refused_and_says_why() {
    let l = layer();
    let b = kernel_build("k-dtb", "7.3.0");
    fs::remove_file(b.join("dtbs/qcom/msm8998-google-walleye.dtb")).unwrap();
    let e = nfpm::kernel_package(&l, &b).unwrap_err();
    assert!(e.contains("msm8998-google-walleye.dtb"), "{e}");
    let b = kernel_build("k-image", "7.3.0");
    fs::remove_file(b.join("Image")).unwrap();
    assert!(nfpm::kernel_package(&l, &b).unwrap_err().contains("Image"));
    // a release that would escape /usr/lib/modules or break a path
    for bad in ["../x", "a b", "", "a/b", ".hidden"] {
        let b = kernel_build("k-release", bad);
        let e = nfpm::kernel_package(&l, &b).unwrap_err();
        assert!(e.contains("release"), "{bad:?}: {e}");
    }
    // a layer with no [layer.kernel] has nothing to put the build under
    let mut none = l.clone();
    none.kernel = None;
    let b = kernel_build("k-nokernel", "7.3.0");
    assert!(nfpm::kernel_package(&none, &b)
        .unwrap_err()
        .contains("[layer.kernel]"));
}

#[test]
fn the_modules_tree_is_optional_and_may_not_hold_the_kernels_own_file_names() {
    let l = layer();
    let b = kernel_build("k-modules", "7.3.0");
    fs::remove_dir_all(b.join("modules")).unwrap();
    let p = nfpm::kernel_package(&l, &b).unwrap();
    assert!(p.items.iter().all(|i| !matches!(i.source, Source::Dir(_))));
    for clash in ["vmlinuz", "dtb"] {
        fs::create_dir_all(b.join("modules")).unwrap();
        fs::write(b.join("modules").join(clash), "x").unwrap();
        let e = nfpm::kernel_package(&l, &b).unwrap_err();
        assert!(e.contains("overwrite") && e.contains(clash), "{clash}: {e}");
        fs::remove_dir_all(b.join("modules")).unwrap();
    }
}

#[test]
fn a_modules_symlink_that_leaves_the_tree_is_refused_and_one_inside_is_kept() {
    // layer/tests/pack.rs a_modules_symlink_that_leaves_the_tree_is_refused_and_one_inside_is_kept
    let l = layer();
    let b = kernel_build("k-links", "7.3.0");
    fs::create_dir_all(b.join("modules/kernel/a")).unwrap();
    fs::write(b.join("modules/kernel/a/x.ko"), "x").unwrap();
    std::os::unix::fs::symlink("kernel/a/x.ko", b.join("modules/x.ko")).unwrap();
    let r = nfpm::kernel_package(&l, &b);
    assert!(r.is_ok(), "{:?}", r.err());
    // `build` and `source` point at the build machine's tree: they would dangle on the phone
    std::os::unix::fs::symlink("/home/lab/linux", b.join("modules/build")).unwrap();
    let e = nfpm::kernel_package(&l, &b).unwrap_err();
    assert!(e.contains("modules/build") && e.contains("outside"), "{e}");
    fs::remove_file(b.join("modules/build")).unwrap();
    std::os::unix::fs::symlink("../../../linux", b.join("modules/source")).unwrap();
    let e = nfpm::kernel_package(&l, &b).unwrap_err();
    assert!(e.contains("modules/source"), "{e}");
}

#[test]
fn a_link_that_climbs_out_through_another_link_or_a_linked_modules_folder_is_refused() {
    // layer/tests/pack.rs a_link_that_climbs_out_through_another_link_or_a_linked_modules_folder_is_refused
    let l = layer();
    let b = kernel_build("k-climb", "7.3.0");
    fs::create_dir_all(b.join("modules/kernel/a/b")).unwrap();
    std::os::unix::fs::symlink("../..", b.join("modules/kernel/a/b/l1")).unwrap();
    std::os::unix::fs::symlink("kernel/a/b/l1/../..", b.join("modules/x")).unwrap();
    assert!(nfpm::kernel_package(&l, &b)
        .unwrap_err()
        .contains("modules/x"));
    fs::remove_file(b.join("modules/x")).unwrap();
    fs::remove_file(b.join("modules/kernel/a/b/l1")).unwrap();
    assert!(nfpm::kernel_package(&l, &b).is_ok());
    let real = b.join("elsewhere");
    fs::rename(b.join("modules"), &real).unwrap();
    std::os::unix::fs::symlink(&real, b.join("modules")).unwrap();
    assert!(nfpm::kernel_package(&l, &b)
        .unwrap_err()
        .contains("is a link"));
}

// ---- bootimg_script

/// mkbootimg packs the parts as it is given them: it neither compresses the kernel nor writes an AVB footer
/// (both are android_bootimg's, pack and compress_kernel), so a script for such a [boot] would write a wrong image.
#[test]
fn a_boot_table_the_script_cannot_honour_is_refused_naming_the_key() {
    let mut b = script_boot();
    b.avb_footer = true;
    let e = nfpm::bootimg_script(&layer(), &b).unwrap_err();
    assert!(e.contains("avb_footer"), "{e}");
    let mut b = script_boot();
    b.kernel_compression = Some("gzip".into());
    let e = nfpm::bootimg_script(&layer(), &b).unwrap_err();
    assert!(e.contains("kernel_compression"), "{e}");
}

#[test]
fn the_script_holds_the_declarations_header_words_and_first_dtb() {
    let s = nfpm::bootimg_script(&layer(), &script_boot()).unwrap();
    for want in [
        "--base 0x00000000 --kernel_offset 0x00008000 --ramdisk_offset 0x01000000 --second_offset 0x00000000 --tags_offset 0x00000100 --pagesize 4096 --header_version 0",
        "--os_version 15.0.0 --os_patch_level 2026-11",
        "dtb=qcom/msm8998-google-walleye.dtb",
        "google-walleye: no device tree for $kver",
    ] {
        assert!(s.contains(want), "{want:?} missing from:\n{s}");
    }
    // no os words in [boot]: none in the script
    let mut b = script_boot();
    b.os_version = None;
    b.os_patch_level = None;
    let s = nfpm::bootimg_script(&layer(), &b).unwrap();
    assert!(
        !s.contains("--os_version") && !s.contains("--os_patch_level"),
        "{s}"
    );
}

#[test]
fn a_value_a_shell_would_run_or_mangle_is_refused_in_the_script() {
    // layer/tests/bootimg.rs a_cmdline_a_shell_would_run_is_refused_in_the_script
    for bad in ["a'b", "a$(id)", "a`id`", "a\\b", "a\nb"] {
        let mut b = script_boot();
        b.cmdline = bad.into();
        let e = nfpm::bootimg_script(&layer(), &b).unwrap_err();
        assert!(e.contains("cmdline"), "{bad:?}: {e}");
    }
    for bad in ["../x.dtb", "-x.dtb", "a b.dtb", ""] {
        let mut l = layer();
        l.kernel.as_mut().unwrap().dtbs = vec![bad.into()];
        let e = nfpm::bootimg_script(&l, &script_boot()).unwrap_err();
        assert!(e.contains("dtb"), "{bad:?}: {e}");
    }
    let mut b = script_boot();
    b.os_version = Some("1 2".into());
    assert!(nfpm::bootimg_script(&layer(), &b)
        .unwrap_err()
        .contains("os_version"));
    // no dtb declared: nothing to append
    let mut l = layer();
    l.kernel.as_mut().unwrap().dtbs.clear();
    assert!(nfpm::bootimg_script(&l, &script_boot())
        .unwrap_err()
        .contains("dtb"));
}

/// A stand-in mkbootimg: writes its arguments, one per line, then the kernel file it was given, into --output.
fn stand_in(d: &Path) -> PathBuf {
    let bin = d.join("bin");
    fs::create_dir_all(&bin).unwrap();
    let mk = bin.join("mkbootimg");
    fs::write(
        &mk,
        "#!/bin/sh\nout=\nk=\nprev=\nfor a in \"$@\"; do [ \"$prev\" = --output ] && out=$a; [ \"$prev\" = --kernel ] && k=$a; prev=$a; done\n[ -n \"$out\" ] || exit 9\nprintf '%s\\n' \"$@\" > \"$out\"\nprintf 'KERNEL=' >> \"$out\"; cat \"$k\" >> \"$out\"\n",
    )
    .unwrap();
    fs::set_permissions(&mk, fs::Permissions::from_mode(0o755)).unwrap();
    bin
}

static ONE_AT_A_TIME: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn run_script(tag: &str, dtb_at: Option<&str>) -> (PathBuf, std::process::Output) {
    // two runs at once could exec a file while the other thread still holds it open for writing (ETXTBSY)
    let _one = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    let d = dir(tag);
    let script = d.join("script");
    fs::write(
        &script,
        nfpm::bootimg_script(&layer(), &script_boot()).unwrap(),
    )
    .unwrap();
    fs::set_permissions(&script, fs::Permissions::from_mode(0o755)).unwrap();
    fs::write(d.join("Image.gz"), "KERNEL").unwrap();
    fs::write(d.join("initrd"), "RAMDISK").unwrap();
    let root = d.join("root");
    if let Some(at) = dtb_at {
        let p = root.join(at).join("qcom");
        fs::create_dir_all(&p).unwrap();
        fs::write(p.join("msm8998-google-walleye.dtb"), "DTB").unwrap();
    }
    let bin = stand_in(&d);
    let o = Command::new("sh")
        .arg(&script)
        .args(["7.3.0-walleye", "--kernel"])
        .arg(d.join("Image.gz"))
        .arg("--initrd")
        .arg(d.join("initrd"))
        .arg("--out")
        .arg(d.join("boot.img"))
        .env(
            "PATH",
            format!("{}:{}", bin.display(), std::env::var("PATH").unwrap()),
        )
        .env("OSFACT_DTB_ROOT", &root)
        .output()
        .unwrap();
    (d, o)
}

#[test]
fn the_script_appends_the_dtb_to_the_kernel_and_packs_with_the_declarations_header() {
    let (d, o) = run_script("run-ok", Some("usr/lib/modules/7.3.0-walleye/dtb"));
    assert_eq!(
        o.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&o.stderr)
    );
    let img = fs::read_to_string(d.join("boot.img")).unwrap();
    for want in [
        "--kernel_offset\n0x00008000\n",
        "--ramdisk_offset\n0x01000000\n",
        "--pagesize\n4096\n",
        "--os_version\n15.0.0\n",
        "--cmdline\nclk_ignore_unused ignore_loglevel panic=5 androidboot.hardware=walleye androidboot.console=ttyMSM0 androidboot.dtbo_idx=3\n",
        "KERNEL=KERNELDTB",
    ] {
        assert!(img.contains(want), "{want:?} missing from:\n{img}");
    }
}

#[test]
fn the_script_names_the_places_it_looked_when_the_dtb_is_not_there_and_leaves_no_image() {
    let (d, o) = run_script("run-nodtb", None);
    assert_ne!(o.status.code(), Some(0));
    let err = String::from_utf8_lossy(&o.stderr);
    assert!(err.contains("msm8998-google-walleye.dtb"), "{err}");
    assert!(err.contains("usr/lib/modules/7.3.0-walleye/dtb"), "{err}");
    assert!(!d.join("boot.img").exists());
}
