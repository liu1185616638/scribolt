//! GitHub Releases auto-update checker and Windows installer downloader.

use serde::Deserialize;
use std::fs::{self, File};
use std::io;
use std::path::PathBuf;
use std::time::Duration;

/// GitHub repository hosting Scribolt releases (`owner/repo`).
pub const GITHUB_REPO: &str = "liu1185616638/scribolt";
pub const GITHUB_REPO_URL: &str = "https://github.com/liu1185616638/scribolt";
pub const GITHUB_RELEASES_URL: &str = "https://github.com/liu1185616638/scribolt/releases";
pub const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");

/// Downloadable release asset attached to a GitHub Release.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReleaseAsset {
    pub name: String,
    pub download_url: String,
    pub size: u64,
}

/// Parsed metadata for the latest GitHub Release.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReleaseInfo {
    pub version: String,
    pub tag_name: String,
    pub name: String,
    pub body: String,
    pub html_url: String,
    pub published_at: String,
    pub installer_asset: Option<ReleaseAsset>,
}

/// Outcome of querying GitHub Releases for a newer version.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UpdateCheckResult {
    UpdateAvailable(ReleaseInfo),
    UpToDate {
        current_version: String,
        latest_version: String,
    },
    NoReleasesYet,
}

#[derive(Debug, Deserialize)]
struct GitHubReleaseDto {
    tag_name: String,
    #[serde(default)]
    name: String,
    #[serde(default)]
    body: String,
    #[serde(default)]
    html_url: String,
    #[serde(default)]
    published_at: String,
    #[serde(default)]
    assets: Vec<GitHubAssetDto>,
}

#[derive(Debug, Deserialize)]
struct GitHubAssetDto {
    name: String,
    browser_download_url: String,
    #[serde(default)]
    size: u64,
}

/// Parse a semantic version string (`v0.2.1`, `0.2.1-beta.1`, `1.0`) into `(major, minor, patch)`.
#[must_use]
pub fn parse_semver(raw: &str) -> Option<(u64, u64, u64)> {
    let trimmed = raw.trim().trim_start_matches(['v', 'V']);
    let core = trimmed.split(['-', '+']).next()?;
    let mut parts = core.split('.');
    let major = parts.next()?.parse::<u64>().ok()?;
    let minor = parts
        .next()
        .map(|s| s.parse::<u64>().ok())
        .unwrap_or(Some(0))?;
    let patch = parts
        .next()
        .map(|s| s.parse::<u64>().ok())
        .unwrap_or(Some(0))?;
    Some((major, minor, patch))
}

/// Return `true` if `latest` is strictly newer than `current`.
#[must_use]
pub fn is_newer_version(latest: &str, current: &str) -> bool {
    match (parse_semver(latest), parse_semver(current)) {
        (Some(l), Some(c)) => l > c,
        _ => false,
    }
}

/// Choose the most appropriate Windows installer asset from a release's asset list.
#[must_use]
pub fn pick_windows_installer(assets: &[ReleaseAsset]) -> Option<ReleaseAsset> {
    assets
        .iter()
        .find(|a| {
            let lower = a.name.to_ascii_lowercase();
            lower.ends_with(".exe") && lower.contains("setup")
        })
        .or_else(|| {
            assets
                .iter()
                .find(|a| a.name.to_ascii_lowercase().ends_with(".exe"))
        })
        .or_else(|| {
            assets
                .iter()
                .find(|a| a.name.to_ascii_lowercase().ends_with(".msi"))
        })
        .cloned()
}

fn parse_release_payload(body: &str, current_version: &str) -> anyhow::Result<UpdateCheckResult> {
    let dto: GitHubReleaseDto = serde_json::from_str(body)?;
    let latest_version = dto.tag_name.trim().trim_start_matches(['v', 'V']).to_string();
    if !is_newer_version(&dto.tag_name, current_version) {
        return Ok(UpdateCheckResult::UpToDate {
            current_version: current_version.to_string(),
            latest_version,
        });
    }
    let assets: Vec<ReleaseAsset> = dto
        .assets
        .into_iter()
        .map(|a| ReleaseAsset {
            name: a.name,
            download_url: a.browser_download_url,
            size: a.size,
        })
        .collect();
    let installer_asset = pick_windows_installer(&assets);
    let html_url = if dto.html_url.trim().is_empty() {
        GITHUB_RELEASES_URL.to_string()
    } else {
        dto.html_url
    };
    let name = if dto.name.trim().is_empty() {
        format!("v{latest_version}")
    } else {
        dto.name
    };
    Ok(UpdateCheckResult::UpdateAvailable(ReleaseInfo {
        version: latest_version,
        tag_name: dto.tag_name,
        name,
        body: dto.body,
        html_url,
        published_at: dto.published_at,
        installer_asset,
    }))
}

fn build_http_agent(recv_timeout_secs: u64) -> ureq::Agent {
    let cfg = ureq::Agent::config_builder()
        .timeout_connect(Some(Duration::from_secs(12)))
        .timeout_recv_response(Some(Duration::from_secs(recv_timeout_secs)))
        .http_status_as_error(false)
        .build();
    cfg.into()
}

/// Query GitHub's Latest Release API for `GITHUB_REPO`.
pub fn check_latest_release() -> anyhow::Result<UpdateCheckResult> {
    let url = format!("https://api.github.com/repos/{GITHUB_REPO}/releases/latest");
    let agent = build_http_agent(20);
    let response = agent
        .get(&url)
        .header("User-Agent", &format!("Scribolt/{CURRENT_VERSION}"))
        .header("Accept", "application/vnd.github+json")
        .header("X-GitHub-Api-Version", "2022-11-28")
        .call()?;

    let status = response.status();
    if status == 404 {
        return Ok(UpdateCheckResult::NoReleasesYet);
    }
    let text = response.into_body().read_to_string()?;
    if !status.is_success() {
        anyhow::bail!("GitHub API HTTP {status}");
    }
    parse_release_payload(&text, CURRENT_VERSION)
}

/// Download a release installer asset into `%TEMP%\Scribolt-Updates\` without launching it yet.
/// Reuses an already-downloaded file when its exact byte size matches the release asset.
pub fn download_installer(asset: &ReleaseAsset) -> anyhow::Result<PathBuf> {
    let safe_name: String = asset
        .name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_') {
                c
            } else {
                '_'
            }
        })
        .collect();
    let file_name = if safe_name.is_empty() {
        "Scribolt-Setup.exe".to_string()
    } else {
        safe_name
    };

    let updates_dir = std::env::temp_dir().join("Scribolt-Updates");
    fs::create_dir_all(&updates_dir)?;
    let dest = updates_dir.join(&file_name);

    // Reuse cached installer if already completely downloaded
    if asset.size > 0 {
        if let Ok(meta) = fs::metadata(&dest) {
            if meta.is_file() && meta.len() == asset.size {
                return Ok(dest);
            }
        }
    }

    let tmp = updates_dir.join(format!("{file_name}.part"));

    let agent = build_http_agent(300);
    let response = agent
        .get(&asset.download_url)
        .header("User-Agent", &format!("Scribolt/{CURRENT_VERSION}"))
        .header("Accept", "application/octet-stream")
        .call()?;

    let status = response.status();
    if !status.is_success() {
        anyhow::bail!("HTTP {status}");
    }

    let mut reader = response.into_body().into_reader();
    let mut out = File::create(&tmp)?;
    io::copy(&mut reader, &mut out)?;
    drop(out);

    if dest.exists() {
        let _ = fs::remove_file(&dest);
    }
    fs::rename(&tmp, &dest)?;

    Ok(dest)
}

/// Launch a downloaded Inno Setup installer in silent-upgrade mode:
/// reuses all previous install settings (directory, shortcuts, registry tasks),
/// closes any lingering process cleanly, shows only a compact progress bar,
/// and automatically relaunches Scribolt once finished.
pub fn launch_silent_upgrade(installer_path: &std::path::Path) -> anyhow::Result<()> {
    #[cfg(target_os = "windows")]
    {
        std::process::Command::new(installer_path)
            .args([
                "/SILENT",
                "/CLOSEAPPLICATIONS",
                "/NORESTART",
                "/SP-",
                "/relaunch=1",
            ])
            .spawn()?;
    }
    #[cfg(not(target_os = "windows"))]
    {
        open::that(installer_path)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compares_semver_versions_correctly() {
        assert_eq!(parse_semver("v0.2.0"), Some((0, 2, 0)));
        assert_eq!(parse_semver("1.4.2-rc.1"), Some((1, 4, 2)));
        assert!(is_newer_version("v0.2.0", "0.1.0"));
        assert!(is_newer_version("1.0.0", "0.9.9"));
        assert!(!is_newer_version("v0.1.0", "0.1.0"));
        assert!(!is_newer_version("v0.0.9", "0.1.0"));
    }

    #[test]
    fn picks_windows_setup_exe_from_release_assets() {
        let assets = vec![
            ReleaseAsset {
                name: "scribolt-linux.tar.gz".into(),
                download_url: "https://example.com/linux.tar.gz".into(),
                size: 100,
            },
            ReleaseAsset {
                name: "Scribolt-Setup-0.2.0.exe".into(),
                download_url: "https://example.com/setup.exe".into(),
                size: 200,
            },
        ];
        let picked = pick_windows_installer(&assets).unwrap();
        assert_eq!(picked.name, "Scribolt-Setup-0.2.0.exe");
    }

    #[test]
    fn parses_github_release_payload() {
        let json = r#"{
            "tag_name": "v0.2.0",
            "name": "闪墨 v0.2.0",
            "body": "- 新增 GitHub 自动更新",
            "html_url": "https://github.com/liu1185616638/scribolt/releases/tag/v0.2.0",
            "published_at": "2026-12-02T04:00:00Z",
            "assets": [
                {
                    "name": "Scribolt-Setup-0.2.0.exe",
                    "browser_download_url": "https://github.com/liu1185616638/scribolt/releases/download/v0.2.0/Scribolt-Setup-0.2.0.exe",
                    "size": 12500000
                }
            ]
        }"#;
        let res = parse_release_payload(json, "0.1.0").unwrap();
        match res {
            UpdateCheckResult::UpdateAvailable(info) => {
                assert_eq!(info.version, "0.2.0");
                assert!(info.installer_asset.is_some());
            }
            other => panic!("expected UpdateAvailable, got {other:?}"),
        }

        let same = parse_release_payload(json, "0.2.0").unwrap();
        assert!(matches!(same, UpdateCheckResult::UpToDate { .. }));
    }
}
