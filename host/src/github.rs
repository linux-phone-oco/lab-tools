//! The host's one HTTP client: what it asks of a release server or GitHub's API (curl, never an argument that holds a
//! token), the token it may send and where from (`GITHUB_TOKEN`, else `gh auth token`), and the bound on a child
//! that may wait for a person. A release's own install lives in release_install.rs.

use std::path::Path;
use std::process::Command as Proc;

/// Fetches `url` with curl into `to_file`: Ok(true) when it came, Ok(false) when the release has no such file
/// (HTTP 404 or 410, or a `file://` that is not there), Err for any other failure (an outage, a timeout, no curl).
pub(crate) fn fetch(url: &str, to_file: &Path) -> Result<bool, String> {
    fetch_with(url, to_file, None)
}

/// `fetch`, and a `token` sent as a bearer header to GitHub's API only (never to another host, never on the command
/// line: curl reads it as a config from its stdin).
pub(crate) fn fetch_with(url: &str, to_file: &Path, token: Option<&str>) -> Result<bool, String> {
    let token = token.filter(|_| is_github_api(url));
    let mut curl = Proc::new("curl");
    curl.args([
        "--fail",
        "--silent",
        "--show-error",
        "--location",
        "--proto",
        "=https,file",
        "--connect-timeout",
        "20",
        "--max-time",
        "300",
        "--write-out",
        "%{http_code}",
        url,
        "--output",
    ])
    .arg(to_file);
    let o = run_curl(&mut curl, url, token)?;
    let code = String::from_utf8_lossy(&o.stdout);
    if o.status.success() {
        Ok(true)
    } else if matches!(code.trim(), "404" | "410") || o.status.code() == Some(37) {
        Ok(false)
    } else {
        Err(format!(
            "cannot fetch {url} (HTTP {}, {}): not installed, not built",
            code.trim(),
            o.status
        ))
    }
}

/// The token as GitHub writes it (letters, digits, `_` and `-`), trimmed; blank is none; anything else is refused
/// (it goes into a curl config line), without repeating it.
pub(crate) fn token_of(raw: Option<String>) -> Result<Option<String>, String> {
    let Some(raw) = raw.map(|t| t.trim().to_string()).filter(|t| !t.is_empty()) else {
        return Ok(None);
    };
    if raw
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
    {
        Ok(Some(raw))
    } else {
        Err("GITHUB_TOKEN holds a character a GitHub token does not (only letters, digits, _ and -)".into())
    }
}

/// Whether `url` is GitHub's API: the only host a token is ever sent to.
fn is_github_api(url: &str) -> bool {
    url.starts_with("https://api.github.com/")
}

/// The token `gh` is logged in with, for a GitHub API url when no GITHUB_TOKEN is given: the service and the user then ask
/// the API as the same account without a token file. None when `gh` is not there, not logged in, or prints what is not a token.
pub(crate) fn gh_token(url: &str) -> Option<String> {
    if !is_github_api(url) {
        return None;
    }
    let mut gh = Proc::new("gh")
        .args(["auth", "token", "--hostname", "github.com", "--no-refresh"])
        .env("GH_PROMPT_DISABLED", "1")
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .spawn()
        .ok()?;
    let Some(mut stdout) = gh.stdout.take() else {
        let _ = gh.kill();
        let _ = gh.wait();
        return None;
    };
    // the reader is not joined: a helper gh started may hold the pipe open after gh is gone
    let (sent, received) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        use std::io::Read;
        let mut text = String::new();
        let _ = stdout.read_to_string(&mut text);
        let _ = sent.send(text);
    });
    if !wait_or_kill(&mut gh, GH_TOKEN_SECONDS) {
        return None;
    }
    let out = received
        .recv_timeout(std::time::Duration::from_secs(1))
        .ok()?;
    token_of(Some(out)).ok().flatten()
}

/// How long `gh auth token` may take: it reads a local file, a keyring or a credential helper that can wait for a person.
const GH_TOKEN_SECONDS: u64 = 10;

/// Waits for the child up to `seconds`; true when it ended with success, false when it failed or was killed for taking longer.
pub(crate) fn wait_or_kill(child: &mut std::process::Child, seconds: u64) -> bool {
    let until = std::time::Instant::now() + std::time::Duration::from_secs(seconds);
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return status.success(),
            Ok(None) if std::time::Instant::now() < until => {
                std::thread::sleep(std::time::Duration::from_millis(50))
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return false;
            }
        }
    }
}

/// Runs curl; a token goes to it as a config on its stdin (`header = "Authorization: Bearer ..."`), never as an argument.
fn run_curl(
    curl: &mut Proc,
    url: &str,
    token: Option<&str>,
) -> Result<std::process::Output, String> {
    use std::io::Write;
    let cannot = |e: std::io::Error| format!("cannot run curl for {url}: {e}");
    let Some(token) = token else {
        return curl.output().map_err(cannot);
    };
    let mut child = curl
        .args(["--proto-redir", "=https", "--config", "-"])
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .map_err(cannot)?;
    let mut stdin = child.stdin.take().ok_or("curl has no stdin")?;
    writeln!(stdin, "header = \"Authorization: Bearer {token}\"")
        .map_err(|e| format!("cannot give curl the token: {e}"))?;
    let wrote = writeln!(stdin, "header = \"Authorization: Bearer {token}\"");
    drop(stdin);
    let out = child.wait_with_output().map_err(cannot)?;
    wrote.map_err(|e| format!("cannot give curl the token: {e}"))?;
    Ok(out)
}
