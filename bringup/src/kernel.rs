//! The kernel of a phone from its named list of topics (decisions 2026-11-23-structure-kernel-topics-and-integration
//! and 2026-11-23-structure-git-flows-run-on-rhizoid): the record checks lab-tools owns run first, then
//! `rhizoid assemble` merges the list into an int/ tag; once an image names that tag it is pushed and rhizoid's
//! worktree ended. The merging, rerere and tagging are rhizoid's, never done here.

use std::collections::BTreeMap;
use std::path::Path;
use std::process::Command;

/// The tags a carried item's state gives, from `tad q carried --format csv` (id first, tag fifth).
pub fn carried(csv: &str) -> BTreeMap<String, String> {
    csv.lines()
        .skip(1)
        .filter_map(|l| {
            let mut f = l.splitn(6, ',');
            let (id, tag) = (f.next()?, f.nth(3)?);
            Some((id.to_string(), tag.to_string()))
        })
        .collect()
}

/// The upstream item a topic branch carries: `topic/ITEM` or `backport/ITEM/BASE`.
pub fn item_of(branch: &str) -> Option<&str> {
    let mut p = branch.split('/');
    match (p.next()?, p.next()?) {
        ("topic", item) | ("backport", item) if !item.is_empty() => Some(item),
        _ => None,
    }
}

/// What a carried commit's subject says: `TAG(item): ...`.
fn tagged(subject: &str) -> Option<(&str, &str)> {
    let (tag, rest) = subject.split_once('(')?;
    let (item, after) = rest.split_once(')')?;
    let known = ["UPSTREAM", "BACKPORT", "FROMGIT", "FROMLIST", "OURS"].contains(&tag);
    (known && after.starts_with(':')).then_some((tag, item))
}

/// The refusals for one commit subject against the tags the base's items give.
pub fn judge(hash: &str, subject: &str, carried: &BTreeMap<String, String>) -> Option<String> {
    let Some((tag, item)) = tagged(subject) else {
        return Some(format!("{hash}: no tag: {subject}"));
    };
    let Some(want) = carried.get(item) else {
        return Some(format!(
            "{hash}: {tag}({item}) names an item no base of --records carries (tad q carried): {subject}"
        ));
    };
    let backport_ok = tag == "BACKPORT" && matches!(want.as_str(), "UPSTREAM" | "FROMGIT");
    (tag != want && !backport_ok)
        .then(|| format!("{hash}: {tag}({item}) but the item says {want}: {subject}"))
}

/// The branches of one list, with the base: from the lists file in rhizoid's format.
pub fn entries(lists_text: &str, list: &str) -> Result<(String, Vec<String>), String> {
    let t: toml::Table = lists_text
        .parse()
        .map_err(|e| format!("the lists file is not TOML: {e}"))?;
    let l = t
        .get("lists")
        .and_then(|l| l.get(list))
        .ok_or_else(|| format!("the lists file has no list {list:?}"))?;
    let base = l
        .get("base")
        .and_then(|b| b.as_str())
        .ok_or_else(|| format!("list {list:?} has no base"))?;
    let branches = l
        .get("entries")
        .and_then(|e| e.as_array())
        .into_iter()
        .flatten()
        .filter_map(|e| e.get("branch")?.as_str().map(String::from))
        .collect();
    Ok((base.to_string(), branches))
}

pub(crate) fn run(program: &str, dir: &Path, args: &[&str]) -> Result<String, String> {
    let o = Command::new(program)
        .current_dir(dir)
        .args(args)
        .output()
        .map_err(|e| format!("cannot run {program}: {e}"))?;
    if !o.status.success() {
        return Err(format!(
            "{program} {}: {}",
            args.join(" "),
            String::from_utf8_lossy(&o.stderr).trim()
        ));
    }
    // tags and commits are named on to the next command: a changed name would be another one
    String::from_utf8(o.stdout).map_err(|_| {
        format!(
            "{program} {}: its output is not text (UTF-8)",
            args.join(" ")
        )
    })
}

/// The commits a branch carries over the base, as (hash, subject): the local branch, else origin's.
fn commits(repo: &Path, base: &str, branch: &str) -> Result<Vec<(String, String)>, String> {
    let tip = if run(
        "git",
        repo,
        &[
            "rev-parse",
            "--verify",
            "-q",
            &format!("refs/heads/{branch}"),
        ],
    )
    .is_ok()
    {
        branch.to_string()
    } else {
        format!("origin/{branch}")
    };
    let out = run(
        "git",
        repo,
        &["log", "--format=%h%x09%s", &format!("{base}..{tip}")],
    )
    .map_err(|e| format!("{branch}: {e}"))?;
    Ok(out
        .lines()
        .filter_map(|l| l.split_once('\t'))
        .map(|(h, s)| (h.to_string(), s.to_string()))
        .collect())
}

/// A frozen list's branch: `archive/NAME`, the series as an image was built on it. Its name carries no item (the
/// pinned commit is part of it), so its commits' subjects name the items.
fn is_frozen(branch: &str) -> bool {
    branch
        .strip_prefix("archive/")
        .is_some_and(|name| !name.is_empty())
}

/// Why a branch's name alone cannot go to rhizoid: a kind a list does not take, or an item with no row.
fn refused_by_name(branch: &str, carried: &BTreeMap<String, String>) -> Option<String> {
    if is_frozen(branch) {
        return None;
    }
    let Some(item) = item_of(branch) else {
        return Some(format!(
            "{branch}: not a topic/ITEM, backport/ITEM/BASE or archive/NAME branch"
        ));
    };
    (!carried.contains_key(item)).then(|| {
        format!("{branch}: no upstream-item row for {item} (tad q carried), so no topic or backport of it")
    })
}

/// Every refusal of the record checks over one list: a branch of no upstream-item row, a commit with no
/// tag or the wrong one. Empty when the list may go to rhizoid.
pub fn check(
    lists_text: &str,
    list: &str,
    repo: &Path,
    carried: &BTreeMap<String, String>,
) -> Result<Vec<String>, String> {
    let (base, branches) = entries(lists_text, list)?;
    let mut refused = Vec::new();
    for branch in &branches {
        if let Some(r) = refused_by_name(branch, carried) {
            refused.push(r);
            continue;
        }
        let found = commits(repo, &base, branch)?;
        if found.is_empty() && is_frozen(branch) {
            refused.push(format!(
                "{branch}: no commits over {base}, so nothing says what it carries"
            ));
        }
        for (h, s) in found {
            if let Some(r) = judge(&h, &s, carried) {
                refused.push(format!("{branch}: {r}"));
            }
        }
    }
    Ok(refused)
}

/// The carried items of every base `records` names (a PATH-like list, `DOCS:LAB`), each from its own
/// `tad q carried`: a row lives in the base where its work was done (decision
/// 2026-12-03-a-carried-topic-s-upstream-item-row-lives-where), so an item two bases carry is an error naming both.
/// A base's path holds no `:`.
pub fn carried_from(tad: &str, records: &str) -> Result<BTreeMap<String, String>, String> {
    let bases: Vec<&str> = records.split(':').filter(|b| !b.is_empty()).collect();
    if bases.is_empty() {
        return Err("--records names no base".into());
    }
    let mut tags = BTreeMap::new();
    let mut home: BTreeMap<String, &str> = BTreeMap::new();
    let mut seen = std::collections::BTreeSet::new();
    for base in bases {
        let place = std::fs::canonicalize(base).map_err(|e| format!("base {base}: {e}"))?;
        if !seen.insert(place) {
            return Err(format!("--records names base {base} twice"));
        }
        let csv = run(tad, Path::new(base), &["q", "carried", "--format", "csv"])
            .map_err(|e| format!("base {base}: {e}"))?;
        for (item, tag) in carried(&csv) {
            if let Some(first) = home.insert(item.clone(), base) {
                return Err(format!(
                    "upstream item {item} has a row in two bases, {first} and {base}: it lives in one (tad q carried)"
                ));
            }
            tags.insert(item, tag);
        }
    }
    Ok(tags)
}

/// `rhizoid assemble LIST`: its report as it printed it, and its exit code (1 is a conflict or a difference, whose
/// report names the entries; any other failure is an error). `reproduces` is a commit whose tree the tag must equal.
pub fn assemble(
    rhizoid: &str,
    list: &str,
    lists: &Path,
    repo: &Path,
    reproduces: Option<&str>,
) -> Result<(i32, String), String> {
    let mut args = vec![
        "assemble".to_string(),
        list.to_string(),
        "--lists".to_string(),
        lists.to_string_lossy().into_owned(),
        "--repo".to_string(),
        repo.to_string_lossy().into_owned(),
        "--json".to_string(),
    ];
    if let Some(commit) = reproduces {
        args.extend(["--reproduces".to_string(), commit.to_string()]);
    }
    let o = Command::new(rhizoid)
        .current_dir(repo)
        .args(&args)
        .output()
        .map_err(|e| format!("cannot run {rhizoid}: {e}"))?;
    // the report names the tag and the commits that get pinned
    let said = String::from_utf8(o.stdout)
        .map_err(|_| format!("{rhizoid} assemble {list}: its report is not text (UTF-8)"))?;
    match o.status.code() {
        Some(c @ (0 | 1)) => Ok((c, said)),
        _ => Err(format!(
            "{rhizoid} assemble {list}: {}",
            String::from_utf8_lossy(&o.stderr).trim()
        )),
    }
}

/// What rhizoid's JSON report says of `--reproduces` (its `Reproduces`): the commit, whether the trees are equal,
/// and the paths that differ.
#[derive(serde::Deserialize)]
struct Comparison {
    commit: String,
    equal: bool,
    #[serde(default)]
    paths: Vec<String>,
}

#[derive(serde::Deserialize)]
struct Report {
    reproduces: Option<Comparison>,
}

/// The verdict of `--reproduces` in rhizoid's JSON report: `reproduces COMMIT: equal`, or `differs in` and each
/// path that differs. None when the report holds no comparison; an error when it is not rhizoid's report.
pub fn verdict(report: &str) -> Result<Option<String>, String> {
    let r: Report = serde_json::from_str(report)
        .map_err(|e| format!("rhizoid's report is not JSON it can be read from: {e}"))?;
    Ok(r.reproduces.map(|c| {
        if c.equal {
            return format!("reproduces {}: equal", c.commit);
        }
        let paths: String = c.paths.iter().map(|p| format!("\n  {p}")).collect();
        format!("reproduces {}: differs in{paths}", c.commit)
    }))
}

/// The int/ tags the images of a device.toml name.
pub fn image_tags(device_text: &str) -> Result<Vec<String>, String> {
    let m = lpoco_manifest::Manifest::parse(device_text)?;
    Ok(m.images
        .iter()
        .flat_map(|i| i.named.values())
        .filter_map(|i| i.kernel_tag.clone())
        .collect())
}

/// Push the tag an image names, then end rhizoid's worktree for it (its image is built, its recipe pushed).
/// Ok(false): no image names it, and nothing was done.
pub fn publish(
    rhizoid: &str,
    tag: &str,
    repo: &Path,
    image_tags: &[String],
) -> Result<bool, String> {
    if !image_tags.iter().any(|t| t == tag) {
        return Ok(false);
    }
    run(
        "git",
        repo,
        &["push", "origin", &format!("refs/tags/{tag}")],
    )?;
    let repo_arg = repo.to_string_lossy();
    run(
        rhizoid,
        repo,
        &["assemble", "--done", tag, "--repo", &repo_arg, "--force"],
    )?;
    Ok(true)
}
