//! lpoco-layer: the device layer packed (run as `lpoco layer ...`). See cli.rs for the invocation surface.

mod cli;

use argenv_resolve::{InputResolveExt, OnProblems};
use cli::Contract;
use lpoco_layer::{
    add_boot_trigger, boot_image_package, check, export_tree, kernel_package, left_out,
    materialize, nfpm_yaml, packages, post_install, refuse_overlaps, source_date_epoch, stale,
    Format,
};
use lpoco_manifest::Manifest;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

const VERSION: &str = env!("CARGO_PKG_VERSION");

fn main() {
    let r = Contract::parse_and_lint(OnProblems::FailOnError);
    if Contract::HELP.get_from(&r).unwrap_or(false) {
        print!("{}", cli::usage("lpoco-layer", "A phone's device layer, declared once in device.toml [layer], packed into packages (run as lpoco layer). Command: pack --format apk|deb|rpm|archlinux writes an nfpm config per package and has nfpm pack it."));
        return;
    }
    if Contract::VERSION.get_from(&r).unwrap_or(false) {
        println!("lpoco-layer {VERSION}");
        return;
    }
    if let Err(e) = pack(&r) {
        eprintln!("lpoco-layer: {e}");
        std::process::exit(2);
    }
}

fn pack(r: &argenv_resolve::Resolution) -> Result<(), String> {
    let command = Contract::COMMAND
        .get_from(r)
        .ok_or("no command: say `pack` or `export` (see --help)")?;
    if command == cli::Command::Export {
        return export(r);
    }
    let format = Contract::FORMAT
        .get_from(r)
        .and_then(|f| Format::parse(&f))
        .ok_or("--format is needed: apk, deb, rpm or archlinux")?;
    let manifest = PathBuf::from(
        Contract::MANIFEST
            .get_from(r)
            .unwrap_or_else(|| "device.toml".into()),
    );
    let out = PathBuf::from(Contract::OUT.get_from(r).unwrap_or_else(|| ".".into()));
    let version = Contract::PKG_VERSION
        .get_from(r)
        .unwrap_or_else(|| "0.1.0".into());
    let nfpm = Contract::NFPM.get_from(r).unwrap_or_else(|| "nfpm".into());

    let text = fs::read_to_string(&manifest).map_err(|e| format!("{}: {e}", manifest.display()))?;
    let m = Manifest::parse(&text).map_err(|e| format!("{}: {e}", manifest.display()))?;
    let layer = m
        .layer
        .as_ref()
        .ok_or_else(|| format!("{} declares no [layer]", manifest.display()))?;
    let dir = manifest
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."))
        .to_path_buf();
    let dir = std::path::absolute(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let out = std::path::absolute(&out).map_err(|e| format!("{}: {e}", out.display()))?;
    check(layer, format).map_err(|e| format!("{}: {e}", manifest.display()))?;
    let mut pkgs = packages(layer, format);
    if let Some(b) = &m.boot {
        add_boot_trigger(&mut pkgs, layer, b, format)
            .map_err(|e| format!("{}: {e}", manifest.display()))?;
    }
    let stage = out.join("stage");
    let kernel_build = Contract::KERNEL_BUILD
        .get_from(r)
        .map(|b| std::path::absolute(&b).map_err(|e| format!("{b}: {e}")))
        .transpose()?;
    if let Some(b) = &kernel_build {
        pkgs.push(kernel_package(layer, b).map_err(|e| format!("{}: {e}", manifest.display()))?);
    }
    if let Some(ramdisk) = Contract::RAMDISK.get_from(r) {
        let b = kernel_build
            .as_ref()
            .ok_or("--ramdisk needs --kernel-build: the boot image is made of that kernel")?;
        let boot = m.boot.as_ref().ok_or_else(|| {
            format!(
                "--ramdisk is given but {} has no [boot]",
                manifest.display()
            )
        })?;
        pkgs.push(
            boot_image_package(layer, boot, b, Path::new(&ramdisk), &stage)
                .map_err(|e| format!("{}: {e}", manifest.display()))?,
        );
    }
    refuse_overlaps(&pkgs).map_err(|e| format!("{}: {e}", manifest.display()))?;
    for note in left_out(layer, m.boot.as_ref(), &pkgs) {
        eprintln!("lpoco-layer: {note}");
    }
    if pkgs.is_empty() {
        return Err("the layer holds no file to pack".into());
    }
    fs::create_dir_all(&out).map_err(|e| format!("{}: {e}", out.display()))?;
    let epoch = source_date_epoch(Contract::SOURCE_DATE_EPOCH.get_from(r), &dir)?;
    if epoch.is_none() {
        eprintln!("lpoco-layer: not reproducible: no SOURCE_DATE_EPOCH and no commit time of the layer could be read, so nfpm stamps the time now");
    }
    let target_of =
        |p: &lpoco_layer::Package| out.join(format.file_name_for(&p.name, &version, p.arch));
    let written: Vec<PathBuf> = pkgs.iter().map(target_of).collect();
    for old in stale(layer, format, &version, &out, kernel_build.is_some())
        .into_iter()
        .filter(|old| !written.contains(old))
    {
        fs::remove_file(&old).map_err(|e| format!("{}: {e}", old.display()))?;
        eprintln!("lpoco-layer: removed the stale {}", old.display());
    }
    for p in &pkgs {
        let entries = materialize(p, &dir, &stage)?;
        let conf = out.join(format!("{}.nfpm.yaml", p.name));
        let script = post_install(p, &stage)?;
        fs::write(
            &conf,
            nfpm_yaml(p, format, &version, &entries, script.as_deref())?,
        )
        .map_err(|e| format!("{}: {e}", conf.display()))?;
        let target = target_of(p);
        let mut run = Command::new(&nfpm);
        run.args([
            "package",
            "--packager",
            &format.table().packager,
            "--config",
        ])
        .arg(&conf)
        .arg("--target")
        .arg(&target);
        match &epoch {
            Some(e) => run.env("SOURCE_DATE_EPOCH", e),
            None => run.env_remove("SOURCE_DATE_EPOCH"),
        };
        let status = run
            .status()
            .map_err(|e| format!("{nfpm}: {e} (the config is written: {})", conf.display()))?;
        if !status.success() {
            return Err(format!("{nfpm} failed on {}", conf.display()));
        }
        println!("{}", target.display());
    }
    Ok(())
}

/// `export`: the layer's source tarball with its Makefile, `NAME-VERSION.tar.gz` in --out, the same bytes every time
/// (sorted names, root owner, the time of SOURCE_DATE_EPOCH or the layer's last commit).
fn export(r: &argenv_resolve::Resolution) -> Result<(), String> {
    let manifest = PathBuf::from(
        Contract::MANIFEST
            .get_from(r)
            .unwrap_or_else(|| "device.toml".into()),
    );
    let out = PathBuf::from(Contract::OUT.get_from(r).unwrap_or_else(|| ".".into()));
    let version = Contract::PKG_VERSION
        .get_from(r)
        .unwrap_or_else(|| "0.1.0".into());
    let text = fs::read_to_string(&manifest).map_err(|e| format!("{}: {e}", manifest.display()))?;
    let m = Manifest::parse(&text).map_err(|e| format!("{}: {e}", manifest.display()))?;
    let layer = m
        .layer
        .as_ref()
        .ok_or_else(|| format!("{} declares no [layer]", manifest.display()))?;
    let dir = manifest
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."))
        .to_path_buf();
    let dir = std::path::absolute(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let out = std::path::absolute(&out).map_err(|e| format!("{}: {e}", out.display()))?;
    let epoch = source_date_epoch(Contract::SOURCE_DATE_EPOCH.get_from(r), &dir)?;
    let stem = format!("{}-{version}", layer.name);
    let work = out.join(".export");
    let _ = fs::remove_dir_all(&work);
    let root = work.join(&stem);
    fs::create_dir_all(&root).map_err(|e| format!("{}: {e}", root.display()))?;
    export_tree(layer, &dir, &root).map_err(|e| format!("{}: {e}", manifest.display()))?;
    let tarball = out.join(format!("{stem}.tar.gz"));
    let mut tar = Command::new("tar");
    tar.args([
        "--sort=name",
        "--owner=0",
        "--group=0",
        "--numeric-owner",
        "--use-compress-program=gzip -n",
        "-cf",
    ])
    .arg(&tarball)
    .arg("-C")
    .arg(&work)
    .arg(&stem);
    if let Some(e) = &epoch {
        tar.arg(format!("--mtime=@{e}"));
    } else {
        eprintln!("lpoco-layer: not reproducible: no SOURCE_DATE_EPOCH and no commit time of the layer could be read");
    }
    let status = tar.status().map_err(|e| format!("tar: {e}"))?;
    let _ = fs::remove_dir_all(&work);
    if !status.success() {
        return Err(format!("tar failed ({status})"));
    }
    println!("{}", tarball.display());
    Ok(())
}
