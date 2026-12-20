//! Which family release is the newest: asked of the remote's tags first (`git ls-remote`, which the REST API's rate
//! limit does not count), then of the releases list (GitHub's API, with a token when there is one).

use crate::github::{fetch_with, gh_token, wait_or_kill};
use crate::state::State;
use lpoco_host::follow;
use std::fs;
use std::path::Path;
use std::process::Command as Proc;

pub(super) fn newest_release(st: &State) -> Result<Option<String>, String> {
    let work = format!("{}/.cache/lpoco-host/follow", st.home);
    fs::create_dir_all(&work).map_err(|e| format!("cannot make {work}: {e}"))?;
    if let Some(url) = &st.tags_url {
        match newest_by_git(url) {
            Ok(Some(v)) => return Ok(Some(v)),
            Ok(None) => println!("git ls-remote {url}: no family tag; asking the releases list"),
            Err(e) => println!("git ls-remote {url}: {e}; asking the releases list"),
        }
    }
    let file = Path::new(&work).join("releases.json");
    let _ = fs::remove_file(&file);
    let from_gh = if st.token.is_none() {
        gh_token(&st.releases_url)
    } else {
        None
    };
    let token = st.token.clone().or(from_gh.clone());
    let got = match fetch_with(&st.releases_url, &file, token.as_deref()) {
        // a stale gh login must not lock follow out: ask again as anyone; a token the user gave is never dropped
        Err(e) if from_gh.is_some() && e.contains("(HTTP 401,") => {
            fetch_with(&st.releases_url, &file, None)?
        }
        other => other?,
    };
    if !got {
        return Err(format!("{} has no releases list", st.releases_url));
    }
    let text =
        fs::read_to_string(&file).map_err(|e| format!("cannot read {}: {e}", file.display()))?;
    follow::newest_family_version(&text)
}

/// The newest family release by the remote's tags: `git ls-remote --tags --refs URL 'refs/tags/lpoco-v*'` - git over
/// https, which the REST API's rate limit does not count. Bounded, and never asking for a password.
fn newest_by_git(url: &str) -> Result<Option<String>, String> {
    let mut git = Proc::new("git")
        .args(["ls-remote", "--tags", "--refs", url, "refs/tags/lpoco-v*"])
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GIT_ASKPASS", "true")
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map_err(|e| format!("cannot run git: {e}"))?;
    let Some(mut stdout) = git.stdout.take() else {
        let _ = git.kill();
        let _ = git.wait();
        return Err("no output pipe".into());
    };
    let (sent, received) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        use std::io::Read;
        let mut text = String::new();
        let _ = stdout.read_to_string(&mut text);
        let _ = sent.send(text);
    });
    if !wait_or_kill(&mut git, GIT_TAGS_SECONDS) {
        return Err("it failed or took too long".into());
    }
    let text = received
        .recv_timeout(std::time::Duration::from_secs(1))
        .map_err(|_| "no answer".to_string())?;
    Ok(follow::newest_family_tag(&text))
}

/// How long `git ls-remote` may take.
const GIT_TAGS_SECONDS: u64 = 30;
