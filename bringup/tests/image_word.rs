//! The image's own word on its command line (`lpoco.image=`, osfact::android_bootimg): `image pack` and `image swap`
//! put it there, so a swapped image never carries its control's value, and `image bisect` does not count the value
//! as a change of the command line. `lpoco-health mark-when-well` tells the running image from another by it.

use osfact::android_bootimg::{image_word, read, v0_id, IMAGE_WORD};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

fn fixture(name: &str) -> String {
    format!("{}/tests/fixtures/{name}", env!("CARGO_MANIFEST_DIR"))
}

fn scratch(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("image-word-{name}"));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn bringup(args: &[&str]) -> String {
    let out = Command::new(env!("CARGO_BIN_EXE_lpoco-bringup"))
        .args(args)
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&out.stdout).into_owned();
    assert!(
        out.status.success(),
        "{args:?}: {said}{}",
        String::from_utf8_lossy(&out.stderr)
    );
    said
}

fn s(p: &Path) -> &str {
    p.to_str().unwrap()
}

/// The control: packed from the fixtures with a command line that asks for the word.
fn control(dir: &Path) -> PathBuf {
    let device = dir.join("device.toml");
    let declared = fs::read_to_string(fixture("device.toml")).unwrap();
    let worded = declared.replace(
        "console=ttyGS0,115200",
        "console=ttyGS0,115200 lpoco.image=auto",
    );
    assert_ne!(worded, declared, "the fixture's command line has changed");
    fs::write(&device, worded).unwrap();
    let image = dir.join("control.img");
    bringup(&[
        "image",
        "pack",
        "--device",
        s(&device),
        "--kernel",
        &fixture("kernel"),
        "--dtb",
        &fixture("appended.dtb"),
        "--ramdisk",
        &fixture("ramdisk"),
        "--out",
        s(&image),
    ]);
    image
}

/// The word's value in the image's header, after asserting that it is the image's own.
fn own_word(image: &Path) -> String {
    let bytes = fs::read(image).unwrap();
    let read = read(&bytes).unwrap();
    let cmdline = &read.header.cmdline[..];
    let end = cmdline.iter().position(|&c| c == 0).unwrap();
    let cmdline = std::str::from_utf8(&cmdline[..end]).unwrap();
    let word = cmdline
        .split(' ')
        .find_map(|w| w.strip_prefix(IMAGE_WORD))
        .unwrap_or_else(|| panic!("no word in {cmdline}"));
    let id = v0_id(read.kernel, read.ramdisk, read.second);
    assert_eq!(word, image_word(&id, cmdline), "{cmdline}");
    word.to_string()
}

#[test]
fn a_swapped_image_carries_its_own_word() {
    let dir = scratch("swap");
    let control = control(&dir);
    fs::write(dir.join("ramdisk2"), [0x5Au8; 5000]).unwrap();
    let swapped = dir.join("swapped.img");
    bringup(&[
        "image",
        "swap",
        s(&control),
        "--ramdisk",
        s(&dir.join("ramdisk2")),
        "--out",
        s(&swapped),
    ]);
    assert_ne!(own_word(&swapped), own_word(&control));

    let relined = dir.join("relined.img");
    bringup(&[
        "image",
        "swap",
        s(&control),
        "--cmdline",
        "rootwait lpoco.image=auto",
        "--out",
        s(&relined),
    ]);
    assert_ne!(own_word(&relined), own_word(&control));
}

#[test]
fn a_series_does_not_count_the_word_as_a_change_of_the_command_line() {
    let dir = scratch("bisect");
    control(&dir);
    fs::write(dir.join("ramdisk2"), [0x5Au8; 5000]).unwrap();
    let series = dir.join("series.toml");
    fs::write(
        &series,
        "control = \"control.img\"\n[[image]]\nname = \"s1\"\nramdisk = \"ramdisk2\"\nfooter = false\n",
    )
    .unwrap();
    let said = bringup(&["image", "bisect", s(&series), "--out", s(&dir.join("out"))]);
    assert!(said.contains("1 images: 1 ok, 0 failed"), "{said}");
}
