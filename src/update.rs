//! Is there a newer release of Shinsa? Asks GitHub at most once a day (when
//! Settings → General allows it), with nothing but Shinsa's name and version.
//! Nothing is downloaded or installed: the page links to the release.

use crate::creds;
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

const LATEST: &str = "https://api.github.com/repos/cbriat/shinsa/releases/latest";
/// Shinsa's source code and releases.
pub const REPO: &str = "https://github.com/cbriat/shinsa";
/// Where people can support Shinsa's development with a donation.
pub const DONATE: &str = "https://ko-fi.com/cbriat";

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct State {
    /// Day of the last question to GitHub (yyyy-mm-dd).
    checked: String,
    latest: String,
    url: String,
    /// A version you said "not now" to.
    dismissed: String,
}

fn path() -> std::path::PathBuf {
    creds::config_dir().join("update-check.json")
}

fn load() -> State {
    std::fs::read(path()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

fn save(s: &State) -> Result<()> {
    std::fs::create_dir_all(creds::config_dir())?;
    std::fs::write(path(), serde_json::to_vec(s)?)?;
    Ok(())
}

/// "v0.7.0" or "0.7.0" → [0, 7, 0].
fn parts(v: &str) -> Vec<u64> {
    v.trim().trim_start_matches('v').split(['.', '-']).take(3).map(|x| x.parse().unwrap_or(0)).collect()
}

/// Whether release `tag` is newer than `current`.
pub fn newer(current: &str, tag: &str) -> bool {
    !tag.trim().is_empty() && parts(tag) > parts(current)
}

/// The latest release's tag and page.
fn ask_github() -> Result<(String, String)> {
    if cfg!(test) || std::env::var_os("SHINSA_NO_UPDATE_CHECK").is_some() {
        anyhow::bail!("not asked (test run)");
    }
    let client = reqwest::blocking::Client::builder()
        .user_agent(format!("Shinsa/{}", env!("CARGO_PKG_VERSION")))
        .timeout(std::time::Duration::from_secs(6))
        .build()?;
    let v: Value = serde_json::from_str(&client.get(LATEST).header("Accept", "application/vnd.github+json").send()?.error_for_status()?.text()?)?;
    let tag = v.get("tag_name").and_then(Value::as_str).context("no release tag in GitHub's answer")?.to_string();
    let url = v.get("html_url").and_then(Value::as_str).unwrap_or("https://github.com/cbriat/shinsa/releases").to_string();
    Ok((tag, url))
}

/// What the page shows: this version, the latest known release, and
/// whether to offer it. `force`: ask now even if asked today (Check now).
pub fn status(force: bool) -> Value {
    let current = env!("CARGO_PKG_VERSION");
    let on = creds::load_config().checks_updates();
    let mut s = load();
    let today = chrono::Local::now().format("%Y-%m-%d").to_string();
    let mut error = None;
    if (on || force) && (force || s.checked != today) {
        match ask_github() {
            Ok((tag, url)) => {
                s.latest = tag;
                s.url = url;
                s.checked = today;
                let _ = save(&s);
            }
            Err(e) => error = Some(format!("{e:#}")),
        }
    }
    let newer = newer(current, &s.latest);
    json!({"current": current, "latest": s.latest, "url": s.url, "newer": newer, "offer": on && newer && s.dismissed != s.latest,
           "checked": s.checked, "on": on, "error": error})
}

/// "Not now" for this release: not offered again until a newer one.
pub fn dismiss(tag: &str) -> Result<()> {
    let mut s = load();
    s.dismissed = tag.to_string();
    save(&s)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions() {
        assert!(newer("0.6.0", "v0.7.0") && newer("0.6.0", "0.6.1") && newer("0.9.9", "v1.0.0"));
        assert!(!newer("0.6.0", "v0.6.0") && !newer("0.7.0", "v0.6.5") && !newer("0.6.0", ""));
        assert!(ask_github().is_err(), "tests never ask GitHub");
    }
}
