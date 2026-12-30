use serde::Deserialize;

use crate::app_info::{APP_VERSION, LATEST_RELEASE_API, RELEASES_URL, WHATS_NEW_RAW_URL};

#[derive(Debug, Clone)]
pub enum UpdateStatus {
    Idle,
    Checking,
    UpToDate,
    UpdateAvailable {
        latest_version: String,
        release_url: String,
        release_name: String,
        notes_markdown: Option<String>,
    },
    NotPublishedYet,
    Error(String),
}

#[derive(Debug, Deserialize)]
struct GithubRelease {
    tag_name: String,
    html_url: String,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    body: Option<String>,
}

/// Parse a semver-like version string (`"v1.2.3"` or `"1.2.3-beta"`) into `(major, minor, patch)`.
pub fn parse_semver(raw: &str) -> Option<(u32, u32, u32)> {
    let clean = raw.trim().trim_start_matches(['v', 'V']);
    let core = clean.split('-').next().unwrap_or(clean);
    let mut parts = core.split('.');
    let major = parts.next()?.parse::<u32>().ok()?;
    let minor = parts.next().unwrap_or("0").parse::<u32>().ok()?;
    let patch = parts.next().unwrap_or("0").parse::<u32>().ok()?;
    Some((major, minor, patch))
}

/// Returns true if `latest` is strictly newer than `current`.
pub fn is_newer_version(latest: &str, current: &str) -> bool {
    match (parse_semver(latest), parse_semver(current)) {
        (Some(l), Some(c)) => l > c,
        _ => false,
    }
}

/// Best-effort fetch of `WHATS_NEW.md` from GitHub raw content so update dialogs show rich notes.
fn fetch_whats_new_markdown(agent: &ureq::Agent) -> Option<String> {
    let resp = agent
        .get(WHATS_NEW_RAW_URL)
        .set("User-Agent", &format!("SkyPath/{APP_VERSION}"))
        .call()
        .ok()?;
    let text = resp.into_string().ok()?;
    let trimmed = text.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}

/// Query GitHub's latest release API synchronously (call from a background thread).
pub fn check_github_release() -> UpdateStatus {
    let agent = ureq::AgentBuilder::new()
        .timeout(std::time::Duration::from_secs(8))
        .build();

    let resp = agent
        .get(LATEST_RELEASE_API)
        .set("User-Agent", &format!("SkyPath/{APP_VERSION}"))
        .set("Accept", "application/vnd.github+json")
        .call();

    match resp {
        Ok(r) => match r.into_string() {
            Ok(body) => match serde_json::from_str::<GithubRelease>(&body) {
                Ok(rel) => {
                    let latest = rel.tag_name.trim().trim_start_matches(['v', 'V']).to_string();
                    if is_newer_version(&latest, APP_VERSION) {
                        let release_url = if rel.html_url.is_empty() {
                            RELEASES_URL.to_string()
                        } else {
                            rel.html_url
                        };
                        let release_name = rel
                            .name
                            .filter(|n| !n.trim().is_empty())
                            .unwrap_or_else(|| format!("v{latest}"));

                        // Prefer the unified WHATS_NEW.md from GitHub, falling back to the release body
                        let notes_markdown = fetch_whats_new_markdown(&agent).or_else(|| {
                            rel.body
                                .map(|b| b.trim().to_string())
                                .filter(|b| !b.is_empty())
                        });

                        UpdateStatus::UpdateAvailable {
                            latest_version: latest,
                            release_url,
                            release_name,
                            notes_markdown,
                        }
                    } else {
                        UpdateStatus::UpToDate
                    }
                }
                Err(e) => UpdateStatus::Error(format!("Unexpected GitHub response: {e}")),
            },
            Err(e) => UpdateStatus::Error(format!("Failed to read response: {e}")),
        },
        Err(ureq::Error::Status(404, _)) => UpdateStatus::NotPublishedYet,
        Err(e) => UpdateStatus::Error(format!("Update check failed: {e}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_semver_comparison() {
        assert!(is_newer_version("v0.2.0", "0.1.0"));
        assert!(is_newer_version("1.0.0", "0.9.9"));
        assert!(is_newer_version("0.1.1", "0.1.0"));
        assert!(!is_newer_version("v0.1.0", "0.1.0"));
        assert!(!is_newer_version("0.0.9", "0.1.0"));
    }
}
