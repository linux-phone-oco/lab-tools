//! A tool installed by the steps its plan names (`prepare` and `follow` both do it): a command run, a release asset
//! or an archive's member put in place only after its sha256 matches, a stamp, a copy. What is fetched, and how, is
//! github.rs.

use crate::github::fetch;
use crate::host_files::replace_file;
use crate::state::State;
use lpoco_host::{ArchiveHash, Step, ToolPlan};
use std::fs;
use std::path::Path;
use std::process::Command as Proc;

/// Installs each tool that is off its pin, by the steps its plan names. Every one is tried; the error names each that
/// failed.
pub(crate) fn install_tools(st: &State, tools: Vec<ToolPlan>) -> Result<(), String> {
    let failed: Vec<String> = tools
        .into_iter()
        .filter(|t| !t.ok())
        .filter_map(|t| {
            let e = install_tool(st, &t).err()?;
            Some(format!("tool {}: {}", t.name, e.why))
        })
        .collect();
    if failed.is_empty() {
        Ok(())
    } else {
        Err(failed.join("; "))
    }
}

/// Installs one tool by the steps its plan names.
pub(crate) fn install_tool(st: &State, t: &ToolPlan) -> Result<(), ReleaseError> {
    println!("tool {}: pinned {}", t.name, t.pinned);
    for s in &t.steps {
        match s {
            Step::Run(a) => {
                if a.first().is_some_and(|x| x == "git") && a.get(1).is_some_and(|x| x == "clone") {
                    // a clone into a folder left by an earlier run: start it again
                    let _ = fs::remove_dir_all(a.last().unwrap());
                }
                let status = Proc::new(&a[0])
                    .args(&a[1..])
                    .status()
                    .map_err(|e| format!("cannot run {}: {e}", a[0]))?;
                if !status.success() {
                    return Err(format!("{} failed ({status})", s.show()).into());
                }
            }
            Step::Release {
                url,
                sha_url,
                to,
                also,
                fallback,
            } => install_release(st, url, sha_url, to, also, fallback)?,
            Step::ReleaseArchive {
                url,
                hash,
                member,
                to,
            } => install_release_archive(st, url, hash, member, to)?,
            Step::Stamp { to, rev } => {
                if let Some(d) = Path::new(to).parent() {
                    fs::create_dir_all(d)
                        .map_err(|e| format!("cannot make {}: {e}", d.display()))?;
                }
                replace_file(to, format!("{rev}\n").as_bytes(), 0o644)
                    .map_err(|e| format!("cannot write {to}: {e}"))?;
            }
            Step::Copy { from, to } => {
                if let Some(d) = Path::new(to).parent() {
                    fs::create_dir_all(d)
                        .map_err(|e| format!("cannot make {}: {e}", d.display()))?;
                }
                let bytes = fs::read(from).map_err(|e| format!("cannot read {from}: {e}"))?;
                replace_file(to, &bytes, 0o755)
                    .map_err(|e| format!("cannot copy {from} to {to}: {e}"))?;
            }
        }
    }
    Ok(())
}

/// Why a release was not installed, and whether its asset was not there (and the build from its tag, when one is
/// declared, failed too: cargo cannot tell a missing tag from another failed build, so both count). A hash that does
/// not match and an outage are never that.
pub(crate) struct ReleaseError {
    pub(crate) gone: bool,
    pub(crate) why: String,
}

impl From<String> for ReleaseError {
    fn from(why: String) -> Self {
        ReleaseError { gone: false, why }
    }
}

fn install_release(
    st: &State,
    url: &str,
    sha_url: &str,
    to: &str,
    also: &[String],
    fallback: &[String],
) -> Result<(), ReleaseError> {
    let mut gone = false;
    fetch_and_install_release(st, url, sha_url, to, also, fallback, &mut gone)
        .map_err(|why| ReleaseError { gone, why })
}

/// Installs a program from its release asset after the hash matches (`to`, and `also` under the old names). A
/// release without the asset or its hash runs `fallback` (cargo); a hash that does not match, or one that cannot be
/// read, installs nothing and fails, and never falls back: the next run asks again.
fn fetch_and_install_release(
    st: &State,
    url: &str,
    sha_url: &str,
    to: &str,
    also: &[String],
    fallback: &[String],
    gone: &mut bool,
) -> Result<(), String> {
    let work = format!("{}/.cache/lpoco-host/asset-{}", st.home, std::process::id());
    let _ = fs::remove_dir_all(&work);
    fs::create_dir_all(&work).map_err(|e| format!("cannot make {work}: {e}"))?;
    let (file, sum) = (
        Path::new(&work).join("asset"),
        Path::new(&work).join("sha256"),
    );
    let got = fetch(url, &file);
    let result = if got.as_ref().is_ok_and(|g| *g) {
        match fetch(sha_url, &sum) {
            Ok(true) => {}
            Ok(false) => {
                return finish(
                    &work,
                    Err(format!("{url} has no .sha256 beside it: not installed")),
                )
            }
            Err(e) => return finish(&work, Err(e)),
        }
        let bytes = fs::read(&file).map_err(|e| format!("cannot read {url}: {e}"));
        let named = fs::read_to_string(&sum)
            .ok()
            .and_then(|t| named_hash(&t))
            .ok_or_else(|| format!("{sha_url} names no sha256"));
        match (bytes, named) {
            (Ok(bytes), Ok(named)) => {
                let have = hex_sha256(&bytes);
                if have != named {
                    Err(format!(
                        "{to}: sha256 of {url} is {have}, the release says {named}: not installed"
                    ))
                } else {
                    also.iter()
                        .map(String::as_str)
                        .chain(std::iter::once(to))
                        .try_for_each(|dst| {
                            if let Some(d) = Path::new(dst).parent() {
                                fs::create_dir_all(d)
                                    .map_err(|e| format!("cannot make {}: {e}", d.display()))?;
                            }
                            replace_file(dst, &bytes, 0o755)
                                .map_err(|e| format!("cannot write {dst}: {e}"))
                        })
                }
            }
            (Err(e), _) | (_, Err(e)) => Err(e),
        }
    } else if let Err(e) = got {
        Err(e)
    } else if fallback.is_empty() {
        *gone = true;
        Err(format!("no release asset at {url}: not installed"))
    } else {
        *gone = true;
        println!("no release asset at {url}: building with cargo");
        let status = Proc::new(&fallback[0])
            .args(&fallback[1..])
            .status()
            .map_err(|e| format!("cannot run {}: {e}", fallback[0]));
        status.and_then(|s| {
            s.success()
                .then_some(())
                .ok_or_else(|| format!("{} failed ({s})", fallback.join(" ")))
        })
    };
    finish(&work, result)
}

/// Installs `member` of a release's archive (tar.gz or tar.xz, read by its own format) at `to` after the archive's
/// hash, from the release's checksums file or the sha256 lab.toml pins, matches; nothing is installed when the
/// archive, the file, its line, the hash or the member is missing or wrong.
fn install_release_archive(
    st: &State,
    url: &str,
    hash: &ArchiveHash,
    member: &str,
    to: &str,
) -> Result<(), String> {
    let work = format!("{}/.cache/lpoco-host/asset-{}", st.home, std::process::id());
    let _ = fs::remove_dir_all(&work);
    fs::create_dir_all(&work).map_err(|e| format!("cannot make {work}: {e}"))?;
    let (file, sums) = (
        Path::new(&work).join("archive"),
        Path::new(&work).join("checksums"),
    );
    let name = url.rsplit('/').next().unwrap_or(url);
    let result = (|| {
        if !fetch(url, &file)? {
            return Err(format!("no release asset at {url}: not installed"));
        }
        let (named, said_by) = match hash {
            ArchiveHash::SumsFile(sums_url) => {
                if !fetch(sums_url, &sums)? {
                    return Err(format!(
                        "{sums_url} is not in the release: {name} not installed"
                    ));
                }
                let text = fs::read_to_string(&sums)
                    .map_err(|e| format!("cannot read {sums_url}: {e}"))?;
                let named = hash_for(&text, name).ok_or_else(|| {
                    format!("{sums_url} has no sha256 line for {name}: not installed")
                })?;
                (named, "the release says")
            }
            ArchiveHash::Pinned(sha) => (sha.to_ascii_lowercase(), "lab.toml pins"),
        };
        let bytes = fs::read(&file).map_err(|e| format!("cannot read {url}: {e}"))?;
        let have = hex_sha256(&bytes);
        if have != named {
            return Err(format!(
                "{to}: sha256 of {url} is {have}, {said_by} {named}: not installed"
            ));
        }
        let out = Proc::new("tar")
            .args(["-xf"])
            .arg(&file)
            .arg("-C")
            .arg(&work)
            .arg("--")
            .arg(member)
            .output()
            .map_err(|e| format!("cannot run tar: {e}"))?;
        let got = Path::new(&work).join(member);
        if !out.status.success()
            || !fs::symlink_metadata(&got).is_ok_and(|m| m.file_type().is_file())
        {
            return Err(format!(
                "{name} could not be read for {member} (a .tar.xz needs xz on the PATH; the archive names its files as given, no ./): not installed ({})",
                String::from_utf8_lossy(&out.stderr).trim()
            ));
        }
        let bytes = fs::read(&got).map_err(|e| format!("cannot read {member}: {e}"))?;
        if let Some(d) = Path::new(to).parent() {
            fs::create_dir_all(d).map_err(|e| format!("cannot make {}: {e}", d.display()))?;
        }
        replace_file(to, &bytes, 0o755).map_err(|e| format!("cannot write {to}: {e}"))
    })();
    finish(&work, result)
}

fn finish(work: &str, result: Result<(), String>) -> Result<(), String> {
    let _ = fs::remove_dir_all(work);
    result
}

/// The hash a release's checksums file (`HASH  NAME` lines) gives for exactly `name`: a neighbour that only starts
/// with the name (`NAME.sbom.json`) is not it.
fn hash_for(checksums: &str, name: &str) -> Option<String> {
    // the first line naming the archive decides: a broken hash there is not skipped for a later line
    let line = checksums.lines().find(|l| {
        l.split_once(char::is_whitespace)
            .is_some_and(|(_, f)| f.trim_start().trim_start_matches('*') == name)
    })?;
    named_hash(line.split_once(char::is_whitespace)?.0)
}

/// The hash a `.sha256` file names: its first word, as `sha256sum` writes it.
fn named_hash(text: &str) -> Option<String> {
    let word = text.split_whitespace().next()?.to_ascii_lowercase();
    (word.len() == 64 && word.bytes().all(|b| b.is_ascii_hexdigit())).then_some(word)
}

fn hex_sha256(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}
