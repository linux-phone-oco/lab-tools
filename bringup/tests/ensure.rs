//! image-recipe-ensure-z21: `lpoco-bringup image ensure NAME` gives an image by its declared sha256 - from Nix's
//! store, else from the file:// cache, else built from its recipe in Nix's sandbox as a fixed-output derivation
//! (decision 2026-11-23-image-recipes-on-nix-fixed-output-paths). The recipe here is the shape of z21's: a control
//! image (an [images] name, by sha256) with inputs swapped, each named by sha256. Where nix or avbtool is
//! absent the test says "not measured". The expected sha256 is what `image swap` makes of the same inputs, the
//! way z21's declared sha256 was measured (research image-recipes-how-it-stands, measurement 1).

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const ID: std::ops::Range<usize> = 576..608; // the header's id field
const PART: &str = "131072";

fn fixture(name: &str) -> String {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name)
        .to_str()
        .unwrap()
        .to_string()
}

fn tmp(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!(
        "lpoco-bringup-ensure-{}-{name}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    d
}

fn have(tool: &str, arg: &str) -> bool {
    Command::new(tool)
        .arg(arg)
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

fn bringup(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_lpoco-bringup"))
        .args(args)
        .output()
        .unwrap()
}

fn s(p: &Path) -> &str {
    p.to_str().unwrap()
}

fn text(b: &[u8]) -> String {
    String::from_utf8_lossy(b).into_owned()
}

fn sha256(path: &Path) -> String {
    let o = Command::new("sha256sum").arg(path).output().unwrap();
    text(&o.stdout)
        .split_whitespace()
        .next()
        .unwrap()
        .to_string()
}

/// The path Nix keys a file of this sha256 and name to (nix-store's own computation).
fn fixed_path(sha: &str, name: &str) -> String {
    let o = Command::new("nix-store")
        .args(["--print-fixed-path", "sha256", sha, name])
        .output()
        .unwrap();
    assert!(o.status.success(), "{}", text(&o.stderr));
    text(&o.stdout).trim().to_string()
}

/// Take `path` out of the store. A path Nix keeps says why here, where it was asked - not steps later, as a
/// build found "in the store" (seen 2026-12-20 in one of two checks run together).
fn forget(path: &str) {
    let o = Command::new("nix-store")
        .args(["--delete", path])
        .output()
        .expect("nix-store runs");
    assert!(
        !Path::new(path).exists(),
        "{path} is still in the store after nix-store --delete: {}{}",
        text(&o.stdout),
        text(&o.stderr)
    );
}

/// The control: a packed image, its id set to a stock-like value, then an AVB hash footer (as tests/swap.rs).
fn control(dir: &Path) -> PathBuf {
    let device = dir.join("small.toml");
    let t = fs::read_to_string(fixture("device.toml"))
        .unwrap()
        .replace("0x2000000", "0x20000");
    fs::write(&device, t).unwrap();
    let img = dir.join("control.img");
    let o = bringup(&[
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
        s(&img),
    ]);
    assert!(o.status.success(), "pack: {}", text(&o.stderr));
    let mut b = fs::read(&img).unwrap();
    b[ID].fill(0xAA);
    // this process's own, and this call's: the store paths Nix keys these tests' images to (by their sha256) are
    // then no other run's and no other test's, so two checkouts checked together never forget or find each
    // other's (seen 2026-12-14: a second run's `forget` then found the first run's build "in the store"), and
    // one test's `forget` of its control never takes another's from under its build (seen 2026-12-20: "control.img
    // is required, but there is no substituter"; backlog rust-script-cache-owned)
    static CALLS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let call = CALLS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    b[ID][..4].copy_from_slice(&std::process::id().to_le_bytes());
    b[ID][4..8].copy_from_slice(&call.to_le_bytes());
    fs::write(&img, b).unwrap();
    let o = Command::new("avbtool")
        .args([
            "add_hash_footer",
            "--image",
            s(&img),
            "--partition_size",
            PART,
            "--partition_name",
            "boot",
            "--algorithm",
            "NONE",
            "--salt",
            "aabbccdd",
            "--prop",
            "com.example:one",
        ])
        .output()
        .unwrap();
    assert!(o.status.success(), "avbtool: {}", text(&o.stderr));
    img
}

/// A recipe's new ramdisk in the seed, this process's own as the control is (its id in the first bytes): Nix keys
/// it to a store path by its sha256, and one fixed file was every run's path - of two checks run together one
/// could not forget it, alive under the other's image, and found its build "in the store" (seen 2026-12-20).
fn new_ramdisk(seed: &Path, fill: u8) {
    let mut bytes = vec![fill; 5000];
    bytes[..4].copy_from_slice(&std::process::id().to_le_bytes());
    fs::write(seed.join("ramdisk.new"), bytes).unwrap();
}

/// A manifest with the control, and `out` made of it with a new ramdisk (named by sha256) and command line.
fn manifest(dir: &Path, control_sha: &str, ramdisk_sha: &str, out_sha: &str) -> PathBuf {
    let t = format!(
        "[images.control]\npath = \"control.img\"\nsha256 = \"{control_sha}\"\n\n\
         [images.out]\npath = \"out.img\"\nsha256 = \"{out_sha}\"\n\n\
         [images.out.recipe]\ncontrol = \"control\"\nramdisk = \"{ramdisk_sha}\"\ncmdline = \"console=ttyMSM0 ensure=1\"\n"
    );
    let base = fs::read_to_string(fixture("device.toml")).unwrap();
    let p = dir.join("device.toml");
    fs::write(&p, format!("{base}\n{t}")).unwrap();
    p
}

fn ensure(device: &Path, cache: &Path, seed: &Path, name: &str) -> Output {
    // the family's own source is what the sandbox builds lpoco-bringup from
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    bringup(&[
        "image",
        "ensure",
        name,
        "--device",
        s(device),
        "--cache",
        s(cache),
        "--seed",
        s(seed),
        "--source",
        s(&source),
    ])
}

#[test]
fn an_image_is_served_by_its_sha256_from_the_store_or_the_cache_else_built_from_its_recipe_and_checked(
) {
    // the sandbox runs no avbtool: the footer is lpoco-bringup's own; avbtool only makes the control here
    if !have("nix-store", "--version") || !have("avbtool", "--help") {
        eprintln!("not measured: no nix, or no avbtool (it makes the control)");
        return;
    }
    let dir = tmp("z");
    let seed = dir.join("seed");
    let cache = dir.join("cache");
    fs::create_dir_all(&seed).unwrap();
    let ctl = control(&dir);
    fs::rename(&ctl, seed.join("control.img")).unwrap();
    new_ramdisk(&seed, 0x5A);
    let (control_sha, ramdisk_sha) = (
        sha256(&seed.join("control.img")),
        sha256(&seed.join("ramdisk.new")),
    );

    // the expectation: what `image swap` makes of the same inputs
    let want = dir.join("want.img");
    let o = bringup(&[
        "image",
        "swap",
        s(&seed.join("control.img")),
        "--ramdisk",
        s(&seed.join("ramdisk.new")),
        "--cmdline",
        "console=ttyMSM0 ensure=1",
        "--out",
        s(&want),
    ]);
    assert!(o.status.success(), "swap: {}", text(&o.stderr));
    let out_sha = sha256(&want);
    let device = manifest(&dir, &control_sha, &ramdisk_sha, &out_sha);
    let out_path = fixed_path(&out_sha, "out.img");
    for p in [
        &out_path,
        &fixed_path(&control_sha, "control.img"),
        &fixed_path(&ramdisk_sha, &format!("ramdisk-{}", &ramdisk_sha[..12])),
    ] {
        forget(p);
    }

    // 1. nowhere: built from the recipe; Nix itself holds it to the declared sha256
    let o = ensure(&device, &cache, &seed, "out");
    assert!(
        o.status.success(),
        "ensure (build): {}{}",
        text(&o.stdout),
        text(&o.stderr)
    );
    let said = text(&o.stderr);
    assert_eq!(
        text(&o.stdout).trim(),
        out_path,
        "stdout is the store path alone"
    );
    assert!(said.contains("built"), "{said}");
    assert!(said.contains("built from its recipe"), "{said}");
    assert_eq!(
        sha256(Path::new(&out_path)),
        out_sha,
        "the built image is not the declared one"
    );

    // 2. in the store: nothing runs
    let o = ensure(&device, &cache, &seed, "out");
    assert!(
        text(&o.stderr).contains("in the store"),
        "{}{}",
        text(&o.stderr),
        text(&o.stderr)
    );
    assert!(!text(&o.stdout).contains("built"));

    // 3. gone from the store, in the cache: served from it, the builder not run
    forget(&out_path);
    let o = ensure(&device, &cache, &seed, "out");
    assert!(
        o.status.success(),
        "ensure (cache): {}{}",
        text(&o.stderr),
        text(&o.stderr)
    );
    let said = text(&o.stderr);
    assert!(
        said.contains("from the cache") && !said.contains("built"),
        "{said}"
    );
    assert_eq!(sha256(Path::new(&out_path)), out_sha);

    // 4. a declared sha256 the recipe does not give: refused by Nix, nothing in the store
    let wrong = "0".repeat(64);
    let device = manifest(&dir, &control_sha, &ramdisk_sha, &wrong);
    let o = ensure(&device, &cache, &seed, "out");
    assert!(
        !o.status.success(),
        "a recipe that does not give the declared sha256 passed"
    );
    assert!(
        !valid(&fixed_path(&wrong, "out.img")),
        "a refused build is in the store"
    );
    // Nix leaves the refused file at the path, not registered: a second ensure must not take it for the image
    let o = ensure(&device, &cache, &seed, "out");
    assert!(
        !o.status.success() && !text(&o.stderr).contains("out: in the store"),
        "{}",
        text(&o.stderr)
    );
}

fn valid(path: &str) -> bool {
    Command::new("nix-store")
        .args(["--check-validity", path])
        .output()
        .unwrap()
        .status
        .success()
}

/// image-ensure-in-attended: `image ensure NAME --dry-run` says where the image would come from - the store, the
/// cache, the seed or its recipe's build - and changes nothing (a procedure's dry run asks it before a boot).
#[test]
fn a_dry_run_says_where_the_image_would_come_from_and_puts_nothing_in_the_store() {
    if !have("nix-store", "--version") {
        eprintln!("not measured: no nix");
        return;
    }
    let dir = tmp("plan");
    let (seed, cache) = (dir.join("seed"), dir.join("cache"));
    fs::create_dir_all(&seed).unwrap();
    // a file of its own bytes: this run's, so no earlier run's store path is taken for it
    let body = format!(
        "plan {} {:?}",
        std::process::id(),
        std::time::SystemTime::now()
    );
    fs::write(seed.join("plain.img"), &body).unwrap();
    let sha = sha256(&seed.join("plain.img"));
    let built = "7".repeat(64);
    let t = format!(
        "{}\n[images.plain]\npath = \"plain.img\"\nsha256 = \"{sha}\"\n\n\
         [images.built]\npath = \"built.img\"\nsha256 = \"{built}\"\n\n\
         [images.built.recipe]\ncontrol = \"plain\"\ncmdline = \"x\"\n",
        fs::read_to_string(fixture("device.toml")).unwrap()
    );
    let device = dir.join("device.toml");
    fs::write(&device, t).unwrap();
    let path = fixed_path(&sha, "plain.img");
    forget(&path);
    let plan = |name: &str, extra: &[&str]| {
        let mut a = vec!["image", "ensure", name, "--dry-run", "--device", s(&device)];
        a.extend_from_slice(extra);
        bringup(&a)
    };

    // the seed holds it: said, and not taken into the store
    let o = plan("plain", &["--seed", s(&seed)]);
    assert!(o.status.success(), "{}", text(&o.stderr));
    assert!(
        text(&o.stdout).contains("from the seed"),
        "{}",
        text(&o.stdout)
    );
    assert!(!valid(&path), "a dry run put the image in the store");

    // really ensured once: in the store and the cache; then gone from the store
    let o = ensure(&device, &cache, &seed, "plain");
    assert!(o.status.success(), "{}", text(&o.stderr));
    forget(&path);

    // the cache alone holds it: said, and not copied back
    let o = plan("plain", &["--cache", s(&cache)]);
    assert!(o.status.success(), "{}", text(&o.stderr));
    assert!(
        text(&o.stdout).contains("from the cache"),
        "{}",
        text(&o.stdout)
    );
    assert!(!valid(&path), "a dry run copied from the cache");

    // in the store: said
    let o = ensure(&device, &cache, &seed, "plain");
    assert!(o.status.success(), "{}", text(&o.stderr));
    assert!(text(&plan("plain", &[]).stdout).contains("in the store"));

    // nowhere, with a recipe: it would be built; without one: refused
    let o = plan("built", &[]);
    assert!(o.status.success(), "{}", text(&o.stderr));
    assert!(
        text(&o.stdout).contains("built from its recipe"),
        "{}",
        text(&o.stdout)
    );
    forget(&path);
    let o = plan("plain", &[]);
    assert!(
        !o.status.success(),
        "an image nothing holds and no recipe makes passed"
    );
    assert!(text(&o.stderr).contains("no recipe"), "{}", text(&o.stderr));
}

/// A flag called dry-run never writes: the verbs that write refuse it.
#[test]
fn dry_run_is_refused_by_every_verb_but_ensure() {
    let o = bringup(&[
        "image",
        "swap",
        "x.img",
        "--out",
        "/nonexistent/o.img",
        "--dry-run",
    ]);
    assert_eq!(o.status.code(), Some(2), "{}", text(&o.stderr));
    assert!(
        text(&o.stderr).contains("--dry-run is for image ensure"),
        "{}",
        text(&o.stderr)
    );
}

/// image-ensure-rebuild (decision 2026-11-24-a-recipe-sha-is-proved-by-a-rebuild): a declared sha256 that is in the
/// store but is not what its recipe makes passes plain ensure (it serves by sha) and fails `--rebuild`, which
/// builds the recipe ignoring store, cache and seed and names the image and both sha256s; the right sha256 passes.
#[test]
fn a_rebuild_fails_a_declared_sha256_the_recipe_does_not_make_though_plain_ensure_passes_it() {
    if !have("nix-store", "--version") || !have("avbtool", "--help") {
        eprintln!("not measured: no nix, or no avbtool (it makes the control)");
        return;
    }
    let dir = tmp("rebuild");
    let (seed, cache) = (dir.join("seed"), dir.join("cache"));
    fs::create_dir_all(&seed).unwrap();
    fs::rename(control(&dir), seed.join("control.img")).unwrap();
    new_ramdisk(&seed, 0x5B);
    // a file that is in the seed, so plain ensure serves it, and is not what the recipe makes
    let body = format!("not the recipe's {}", std::process::id());
    fs::write(seed.join("other.img"), body).unwrap();
    let (control_sha, ramdisk_sha, other_sha) = (
        sha256(&seed.join("control.img")),
        sha256(&seed.join("ramdisk.new")),
        sha256(&seed.join("other.img")),
    );
    let want = dir.join("want.img");
    let o = bringup(&[
        "image",
        "swap",
        s(&seed.join("control.img")),
        "--ramdisk",
        s(&seed.join("ramdisk.new")),
        "--cmdline",
        "console=ttyMSM0 ensure=1",
        "--out",
        s(&want),
    ]);
    assert!(o.status.success(), "swap: {}", text(&o.stderr));
    let made_sha = sha256(&want);
    let with_rebuild = |device: &Path| {
        let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        bringup(&[
            "image",
            "ensure",
            "out",
            "--rebuild",
            "--device",
            s(device),
            "--cache",
            s(&cache),
            "--seed",
            s(&seed),
            "--source",
            s(&source),
        ])
    };

    // declared: the other file's sha256 (held by the seed, not made by the recipe)
    let device = manifest(&dir, &control_sha, &ramdisk_sha, &other_sha);
    for sha in [&other_sha, &made_sha] {
        forget(&fixed_path(sha, "out.img"));
    }
    let o = ensure(&device, &cache, &seed, "out");
    assert!(
        o.status.success(),
        "plain ensure serves a sha256 the seed holds: {}",
        text(&o.stderr)
    );
    let o = with_rebuild(&device);
    let said = text(&o.stderr);
    assert!(
        !o.status.success(),
        "--rebuild passed a sha256 its recipe does not make: {said}"
    );
    for want in ["out", other_sha.as_str(), made_sha.as_str()] {
        assert!(said.contains(want), "{want} is not named: {said}");
    }

    // declared: what the recipe makes - held in the store or not, the rebuild proves it
    let device = manifest(&dir, &control_sha, &ramdisk_sha, &made_sha);
    let o = with_rebuild(&device);
    assert!(
        o.status.success(),
        "--rebuild of the right sha256: {}{}",
        text(&o.stdout),
        text(&o.stderr)
    );
    assert!(
        text(&o.stderr).contains("rebuilt from its recipe, equal to its declared sha256"),
        "{}",
        text(&o.stderr)
    );
}

/// `--rebuild` is for an image with a recipe, and is not a dry run.
#[test]
fn rebuild_is_refused_with_dry_run_and_by_every_verb_but_ensure() {
    let o = bringup(&["image", "ensure", "x", "--rebuild", "--dry-run"]);
    assert_eq!(o.status.code(), Some(2), "{}", text(&o.stderr));
    assert!(
        text(&o.stderr).contains("--rebuild builds; --dry-run changes nothing"),
        "{}",
        text(&o.stderr)
    );
    let o = bringup(&[
        "image",
        "swap",
        "x.img",
        "--out",
        "/nonexistent/o.img",
        "--rebuild",
    ]);
    assert_eq!(o.status.code(), Some(2), "{}", text(&o.stderr));
    assert!(
        text(&o.stderr).contains("--rebuild is for image ensure"),
        "{}",
        text(&o.stderr)
    );
}

/// A kernel build name given to `--rebuild` is refused in its own words (`--rebuild` itself runs the builder again with `--check`).
#[test]
fn a_rebuild_names_a_kernel_build_as_not_its_kind() {
    let dir = tmp("rebuild-kernel");
    let t = format!(
        "{}\n[kernel_builds.k]\ntag = \"int/x\"\nrev = \"{}\"\nepoch = 1\nsha256 = \"{}\"\ndefconfig = \"d\"\ntargets = [\"Image\"]\noutput = \"o\"\nconfigs = []\npatches = []\n",
        fs::read_to_string(fixture("device.toml")).unwrap(),
        "a".repeat(40),
        "b".repeat(64)
    );
    let device = dir.join("device.toml");
    fs::write(&device, t).unwrap();
    let o = bringup(&["image", "ensure", "k", "--rebuild", "--device", s(&device)]);
    assert!(!o.status.success());
    assert!(
        text(&o.stderr).contains("is a kernel build"),
        "{}",
        text(&o.stderr)
    );
}

/// image-rebuild-proves-inputs: `--rebuild` also rebuilds each input that has its own recipe (the same class of
/// hole one level down: an input whose declared sha256 came from a script passes plain ensure), and names an input
/// with no recipe - a seed, hand-built - as not proved, rather than failing on it. The chain is base (a seed) ->
/// mid (recipe over base) -> out (recipe over mid); the expected sha256s are what `image swap` makes of each step.
#[test]
fn a_rebuild_proves_an_input_that_has_a_recipe_and_names_a_seed_input_as_not_proved() {
    if !have("nix-store", "--version") || !have("avbtool", "--help") {
        eprintln!("not measured: no nix, or no avbtool (it makes the control)");
        return;
    }
    let dir = tmp("rebuild-inputs");
    let (seed, cache) = (dir.join("seed"), dir.join("cache"));
    fs::create_dir_all(&seed).unwrap();
    fs::rename(control(&dir), seed.join("base.img")).unwrap();
    new_ramdisk(&seed, 0x5B);
    let swap = |from: &Path, to: &Path, cmdline: &str, ramdisk: Option<&Path>| {
        let mut args = vec![
            "image",
            "swap",
            s(from),
            "--cmdline",
            cmdline,
            "--out",
            s(to),
        ];
        if let Some(r) = ramdisk {
            args.extend(["--ramdisk", s(r)]);
        }
        let o = bringup(&args);
        assert!(o.status.success(), "swap: {}", text(&o.stderr));
    };
    let (mid, out) = (dir.join("mid.img"), dir.join("out.img"));
    swap(
        &seed.join("base.img"),
        &mid,
        "console=ttyMSM0 mid=1",
        Some(&seed.join("ramdisk.new")),
    );
    swap(&mid, &out, "console=ttyMSM0 out=1", None);
    let (base_sha, ramdisk_sha, mid_sha, out_sha) = (
        sha256(&seed.join("base.img")),
        sha256(&seed.join("ramdisk.new")),
        sha256(&mid),
        sha256(&out),
    );
    // a file the seed holds that mid's recipe does not make: plain ensure would serve it as mid
    fs::write(
        seed.join("other.img"),
        format!("not mid's {}", std::process::id()),
    )
    .unwrap();
    let other_sha = sha256(&seed.join("other.img"));
    let write = |declared_mid: &str| {
        let base = fs::read_to_string(fixture("device.toml")).unwrap();
        let t = format!(
            "{base}\n[images.base]\npath = \"base.img\"\nsha256 = \"{base_sha}\"\n\n\
             [images.mid]\npath = \"mid.img\"\nsha256 = \"{declared_mid}\"\n\n\
             [images.mid.recipe]\ncontrol = \"base\"\nramdisk = \"{ramdisk_sha}\"\ncmdline = \"console=ttyMSM0 mid=1\"\n\n\
             [images.out]\npath = \"out.img\"\nsha256 = \"{out_sha}\"\n\n\
             [images.out.recipe]\ncontrol = \"mid\"\ncmdline = \"console=ttyMSM0 out=1\"\n"
        );
        let p = dir.join("device.toml");
        fs::write(&p, t).unwrap();
        p
    };
    let rebuild = |device: &Path| {
        let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        bringup(&[
            "image",
            "ensure",
            "out",
            "--rebuild",
            "--device",
            s(device),
            "--cache",
            s(&cache),
            "--seed",
            s(&seed),
            "--source",
            s(&source),
        ])
    };

    // every sha256 right: out is proved, mid is rebuilt on the way, base (a seed) is named as not proved
    let o = rebuild(&write(&mid_sha));
    let said = text(&o.stderr);
    assert!(o.status.success(), "--rebuild of a right chain: {said}");
    assert!(
        said.contains("mid: rebuilt from its recipe"),
        "mid was not proved: {said}"
    );
    assert!(
        said.contains("base: not proved")
            && said.contains("mid ramdisk: not proved")
            && said.contains("no recipe"),
        "the seed input is not named as not proved: {said}"
    );

    // mid declares a sha256 its recipe does not make (the seed holds that file): the rebuild fails at mid
    let o = rebuild(&write(&other_sha));
    let said = text(&o.stderr);
    assert!(
        !o.status.success(),
        "--rebuild passed an input its recipe does not make: {said}"
    );
    for want in [
        "mid",
        "its recipe makes sha256",
        other_sha.as_str(),
        mid_sha.as_str(),
    ] {
        assert!(said.contains(want), "{want} is not named: {said}");
    }
}

/// A recipe whose part is the image's own sha256 leads back to itself: `--rebuild` says so and stops, where
/// proving each input first would otherwise never end (review of image-rebuild-proves-inputs).
#[test]
fn a_rebuild_whose_input_leads_back_to_the_image_stops_and_says_so() {
    let dir = tmp("rebuild-cycle");
    let sha = "ab".repeat(32);
    let base = fs::read_to_string(fixture("device.toml")).unwrap();
    let device = dir.join("device.toml");
    fs::write(
        &device,
        format!(
            "{base}\n[images.base]\npath = \"base.img\"\nsha256 = \"{}\"\n\n\
             [images.loop]\npath = \"loop.img\"\nsha256 = \"{sha}\"\n\n\
             [images.loop.recipe]\ncontrol = \"base\"\nramdisk = \"{sha}\"\n",
            "cd".repeat(32)
        ),
    )
    .unwrap();
    let o = bringup(&[
        "image",
        "ensure",
        "loop",
        "--rebuild",
        "--device",
        s(&device),
    ]);
    let said = text(&o.stderr);
    assert!(!o.status.success(), "a cycle was not refused: {said}");
    assert!(
        said.contains("loop: its inputs lead back to loop itself"),
        "{said}"
    );
}
