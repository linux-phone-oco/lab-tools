//! lpoco-hang-shutdown: lpoco_hang_shutdown.ko built for one kernel, checked against it, its sha256 said.

mod cli;

use argenv_resolve::{InputResolveExt, OnProblems};
use cli::Contract;
use lpoco_hang_shutdown as module;
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

struct Asked {
    linux: PathBuf,
    source: String,
    config: PathBuf,
    system_map: PathBuf,
    vermagic: String,
    out: PathBuf,
    jobs: u32,
}

fn main() {
    let r = Contract::parse_and_lint(OnProblems::FailOnError);
    if Contract::HELP.get_from(&r).unwrap_or(false) {
        print!("{}", cli::usage());
        return;
    }
    let need = |v: Option<String>, what: &str| v.ok_or_else(|| format!("--{what} is needed"));
    let asked = (|| {
        Ok::<_, String>(Asked {
            linux: need(Contract::LINUX.get_from(&r), "linux")?.into(),
            source: need(Contract::SOURCE.get_from(&r), "source")?,
            config: need(Contract::CONFIG.get_from(&r), "config")?.into(),
            system_map: need(Contract::SYSTEM_MAP.get_from(&r), "system-map")?.into(),
            vermagic: need(Contract::VERMAGIC.get_from(&r), "vermagic")?,
            out: need(Contract::OUT.get_from(&r), "out")?.into(),
            jobs: Contract::JOBS
                .get_from(&r)
                .map_or(Ok(2), |n| n.parse().map_err(|_| format!("--jobs {n:?}")))?,
        })
    })();
    if let Err(why) = asked.and_then(|asked| build(&asked)) {
        eprintln!("lpoco-hang-shutdown: {why}");
        std::process::exit(2);
    }
}

fn build(asked: &Asked) -> Result<(), String> {
    let out = std::path::absolute(&asked.out).map_err(|e| format!("--out: {e}"))?;
    let (src, o, dir) = (out.join("src"), out.join("o"), out.join("mod"));
    // nothing of an earlier source or its generated headers may reach this build
    emptied(&[&src, &o])?;
    source_taken(asked, &src)?;
    configured(asked, &src, &o)?;
    compiled(asked, &src, &o, &dir)?;
    let ko = dir.join(format!("{}.ko", module::NAME));
    vermagic_is_the_kernels(&ko, &asked.vermagic)?;
    every_symbol_exported(&ko, &asked.system_map)?;
    run(Command::new("llvm-strip").arg("--strip-debug").arg(&ko))?;
    let bytes = std::fs::read(&ko).map_err(|e| format!("{}: {e}", ko.display()))?;
    let sum: String = Sha256::digest(&bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    println!("{sum}  {}", ko.display());
    Ok(())
}

fn emptied(folders: &[&Path]) -> Result<(), String> {
    for at in folders {
        match std::fs::remove_dir_all(at) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                return Err(format!("{}: {e}", at.display()));
            }
            _ => {}
        }
    }
    Ok(())
}

/// The kernel's source at `--source`, without touching the clone's branch.
fn source_taken(asked: &Asked, src: &Path) -> Result<(), String> {
    folder(src)?;
    let mut archive = Command::new("git")
        .arg("-C")
        .arg(&asked.linux)
        .args(["archive", &asked.source])
        .stdout(Stdio::piped())
        .spawn()
        .map_err(|e| format!("git: {e}"))?;
    let piped = archive.stdout.take().ok_or("git archive gave no output")?;
    run(Command::new("tar")
        .arg("-x")
        .arg("-C")
        .arg(src)
        .stdin(piped))?;
    let done = archive.wait().map_err(|e| format!("git archive: {e}"))?;
    done.success()
        .then_some(())
        .ok_or_else(|| format!("git archive {} ended {done}", asked.source))
}

fn configured(asked: &Asked, src: &Path, o: &Path) -> Result<(), String> {
    folder(o)?;
    std::fs::copy(&asked.config, o.join(".config"))
        .map_err(|e| format!("{}: {e}", asked.config.display()))?;
    make(asked, src, o, &["olddefconfig"])?;
    make(asked, src, o, &["modules_prepare"])
}

fn compiled(asked: &Asked, src: &Path, o: &Path, dir: &Path) -> Result<(), String> {
    folder(dir)?;
    for (name, text) in [
        (format!("{}.c", module::NAME), module::SOURCE),
        ("Kbuild".into(), module::KBUILD),
    ] {
        std::fs::write(dir.join(&name), text).map_err(|e| format!("{name}: {e}"))?;
    }
    // no Module.symvers without a whole kernel build: modpost only warns, and every symbol is checked afterwards
    let m = format!("M={}", dir.display());
    make(asked, src, o, &[&m, "KBUILD_MODPOST_WARN=1", "modules"])
}

fn make(asked: &Asked, src: &Path, o: &Path, what: &[&str]) -> Result<(), String> {
    run(Command::new("make")
        .arg("-C")
        .arg(src)
        .args(["ARCH=arm64", "LLVM=1"])
        .arg(format!("O={}", o.display()))
        .arg(format!("-j{}", asked.jobs))
        .args(what)
        .stdout(Stdio::null()))
}

fn vermagic_is_the_kernels(ko: &Path, wanted: &str) -> Result<(), String> {
    let said = output(Command::new("modinfo").args(["-F", "vermagic"]).arg(ko))?;
    (said.trim() == wanted.trim()).then_some(()).ok_or_else(|| {
        format!(
            "the module's vermagic is {:?}, the kernel's is {wanted:?}",
            said.trim()
        )
    })
}

fn every_symbol_exported(ko: &Path, system_map: &Path) -> Result<(), String> {
    let nm = output(Command::new("llvm-nm").arg("-u").arg(ko))?;
    let map = std::fs::read_to_string(system_map)
        .map_err(|e| format!("{}: {e}", system_map.display()))?;
    let asked = module::asked(&nm);
    if asked.is_empty() {
        return Err("the module asks no symbol of the kernel: nm's answer was not read".into());
    }
    let missing = module::not_exported(&asked, &map);
    missing
        .is_empty()
        .then_some(())
        .ok_or_else(|| format!("this kernel does not export {}", missing.join(", ")))
}

fn folder(path: &Path) -> Result<(), String> {
    std::fs::create_dir_all(path).map_err(|e| format!("{}: {e}", path.display()))
}

fn run(command: &mut Command) -> Result<(), String> {
    let done = command.status().map_err(|e| format!("{command:?}: {e}"))?;
    done.success()
        .then_some(())
        .ok_or_else(|| format!("{command:?} ended {done}"))
}

fn output(command: &mut Command) -> Result<String, String> {
    let done = command.output().map_err(|e| format!("{command:?}: {e}"))?;
    if !done.status.success() {
        return Err(format!("{command:?} ended {}", done.status));
    }
    Ok(String::from_utf8_lossy(&done.stdout).into_owned())
}
