//! Is there a newer release? The app asks GitHub once at start (in the background, briefly);
//! it only tells, it never updates itself.
//!
//! Environment: `PCBFERRY_NO_UPDATE_CHECK` (set, not empty) turns the app's check off; the
//! app's own setting is kept in `app.json` in [`crate::engine::data_dir`].

use crate::engine::{data_dir, REPO, VERSION};
use std::path::PathBuf;
use std::time::Duration;

const LATEST: &str = "https://api.github.com/repos/MrCloudy2/pcbferry/releases/latest";

/// A release newer than this build
#[derive(Debug, Clone, PartialEq)]
pub struct Release {
    pub version: String,
    /// Its page on GitHub
    pub url: String,
}

/// The latest release, if it is newer than this build
pub fn check() -> Result<Option<Release>, String> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(6)))
        .user_agent(format!("pcbferry/{VERSION}"))
        .build()
        .into();
    let text = agent
        .get(LATEST)
        .header("Accept", "application/vnd.github+json")
        .call()
        .map_err(|e| format!("couldn't ask GitHub for the latest release ({e})"))?
        .body_mut()
        .read_to_string()
        .map_err(|e| e.to_string())?;
    newer_than(&text, VERSION)
}

/// From the API's answer about the latest release: that release, if newer than `current`
fn newer_than(text: &str, current: &str) -> Result<Option<Release>, String> {
    let v: serde_json::Value =
        serde_json::from_str(text).map_err(|e| format!("GitHub's answer: {e}"))?;
    let tag = v["tag_name"].as_str().ok_or("GitHub's answer has no tag")?;
    let version = tag.trim_start_matches('v').to_string();
    let url = v["html_url"]
        .as_str()
        .map(str::to_string)
        .unwrap_or_else(|| format!("{REPO}/releases/tag/{tag}"));
    Ok(is_newer(&version, current).then_some(Release { version, url }))
}

/// `1.10.0` > `1.9.2`; anything after a `-` or `+` is ignored
pub fn is_newer(candidate: &str, current: &str) -> bool {
    fn parts(v: &str) -> Option<Vec<u64>> {
        v.split(['-', '+'])
            .next()?
            .split('.')
            .map(|p| p.parse().ok())
            .collect()
    }
    match (parts(candidate), parts(current)) {
        (Some(a), Some(b)) => a > b,
        _ => false,
    }
}

/// `PCBFERRY_NO_UPDATE_CHECK` is set
pub fn disabled_by_env() -> bool {
    std::env::var_os("PCBFERRY_NO_UPDATE_CHECK").is_some_and(|v| !v.is_empty())
}

fn settings_file() -> PathBuf {
    data_dir().join("app.json")
}

/// The app's "check for updates" setting (on unless turned off)
pub fn enabled_setting() -> bool {
    std::fs::read_to_string(settings_file())
        .ok()
        .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
        .and_then(|v| v["update_check"].as_bool())
        .unwrap_or(true)
}

pub fn save_setting(on: bool) -> Result<(), String> {
    let path = settings_file();
    let mut v = std::fs::read_to_string(&path)
        .ok()
        .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
        .filter(|v| v.is_object())
        .unwrap_or_else(|| serde_json::json!({}));
    v["update_check"] = serde_json::Value::Bool(on);
    std::fs::create_dir_all(data_dir()).map_err(|e| e.to_string())?;
    std::fs::write(&path, format!("{v:#}\n")).map_err(|e| format!("{}: {e}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions() {
        assert!(is_newer("0.4.0", "0.3.0"));
        assert!(is_newer("0.10.0", "0.9.9"));
        assert!(is_newer("1.0", "0.9.9"));
        assert!(!is_newer("0.3.0", "0.3.0"));
        assert!(!is_newer("0.2.0", "0.3.0"));
        assert!(!is_newer("0.3.0-rc1", "0.3.0"));
        assert!(!is_newer("garbage", "0.3.0"));
    }

    #[test]
    fn answer() {
        let a =
            r#"{"tag_name": "v0.4.0", "html_url": "https://github.com/x/y/releases/tag/v0.4.0"}"#;
        assert_eq!(
            newer_than(a, "0.3.0").unwrap(),
            Some(Release {
                version: "0.4.0".into(),
                url: "https://github.com/x/y/releases/tag/v0.4.0".into()
            })
        );
        assert_eq!(newer_than(a, "0.4.0").unwrap(), None);
        assert!(newer_than("{}", "0.3.0").is_err());
    }
}
