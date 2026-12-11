use reqwest::Client;
use serde::{Deserialize, Serialize};
use std::time::Duration;

const GITHUB_LATEST_RELEASE_URL: &str =
    "https://api.github.com/repos/julesprog963-stack/SpotMel/releases/latest";
const GITHUB_WEB_LATEST_URL: &str =
    "https://github.com/julesprog963-stack/SpotMel/releases/latest";
const ALLOWED_RELEASE_PREFIX: &str = "https://github.com/julesprog963-stack/SpotMel/";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateInfo {
    pub current_version: String,
    pub latest_version: String,
    pub has_update: bool,
    pub title: String,
    pub notes: String,
    pub highlights: Vec<String>,
    pub published_at: Option<String>,
    pub release_url: String,
    pub download_url: String,
    pub asset_name: Option<String>,
    pub asset_size_bytes: Option<u64>,
}

#[derive(Debug, Deserialize)]
struct GithubAsset {
    name: String,
    browser_download_url: String,
    size: u64,
}

#[derive(Debug, Deserialize)]
struct GithubRelease {
    tag_name: String,
    name: Option<String>,
    body: Option<String>,
    html_url: String,
    published_at: Option<String>,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    assets: Vec<GithubAsset>,
}

pub fn is_allowed_release_url(url: &str) -> bool {
    let trimmed = url.trim();
    trimmed.starts_with(ALLOWED_RELEASE_PREFIX) && !trimmed.chars().any(|c| c.is_control())
}

fn parse_semver_tuple(raw: &str) -> Option<(u64, u64, u64)> {
    let stripped = raw.trim().trim_start_matches(['v', 'V']);
    let core = stripped.split(['-', '+']).next().unwrap_or(stripped);
    let mut parts = core.split('.');
    let major = parts.next()?.parse::<u64>().ok()?;
    let minor = parts.next().unwrap_or("0").parse::<u64>().ok()?;
    let patch = parts.next().unwrap_or("0").parse::<u64>().ok()?;
    Some((major, minor, patch))
}

pub fn is_newer_version(current: &str, latest: &str) -> bool {
    match (parse_semver_tuple(current), parse_semver_tuple(latest)) {
        (Some(c), Some(l)) => l > c,
        _ => false,
    }
}

fn clean_markdown_line(line: &str) -> String {
    line.replace("**", "")
        .replace("__", "")
        .replace('`', "")
        .trim()
        .to_string()
}

pub fn extract_highlights(body: &str) -> Vec<String> {
    let mut out = Vec::new();
    for raw in body.lines() {
        let t = raw.trim();
        let bullet = t
            .strip_prefix("- ")
            .or_else(|| t.strip_prefix("* "))
            .or_else(|| t.strip_prefix("• "));
        if let Some(rest) = bullet {
            let cleaned = clean_markdown_line(rest);
            if !cleaned.is_empty() && !cleaned.starts_with("Descarga ") {
                out.push(cleaned);
                if out.len() >= 10 {
                    break;
                }
            }
        }
    }
    out
}

fn select_platform_asset(assets: &[GithubAsset]) -> Option<&GithubAsset> {
    #[cfg(target_os = "android")]
    {
        return assets
            .iter()
            .find(|a| a.name.ends_with(".apk") && a.name.contains("arm64"))
            .or_else(|| assets.iter().find(|a| a.name.ends_with(".apk")));
    }
    #[cfg(not(target_os = "android"))]
    {
        assets
            .iter()
            .find(|a| a.name.ends_with(".AppImage") || a.name.ends_with(".deb"))
            .or_else(|| assets.first())
    }
}

fn extract_tag_from_release_url(url: &str) -> Option<String> {
    let (_, after) = url.split_once("/releases/tag/")?;
    let tag = after.split(['?', '#', '/']).next()?.trim();
    if tag.is_empty() {
        None
    } else {
        Some(tag.to_string())
    }
}

async fn check_for_updates_web_fallback(http: &Client, current: &str) -> Result<UpdateInfo, String> {
    let resp = http
        .get(GITHUB_WEB_LATEST_URL)
        .timeout(Duration::from_secs(10))
        .header("User-Agent", format!("SpotMel/{current}"))
        .send()
        .await
        .map_err(|e| format!("No se pudo consultar actualizaciones: {e}"))?;

    if !resp.status().is_success() {
        return Err(format!(
            "GitHub respondió HTTP {} al buscar actualizaciones",
            resp.status().as_u16()
        ));
    }

    let final_url = resp.url().to_string();
    let tag = extract_tag_from_release_url(&final_url)
        .ok_or_else(|| "No se pudo identificar la última versión en GitHub".to_string())?;
    let latest_version = tag.trim().trim_start_matches(['v', 'V']).to_string();
    let has_update = is_newer_version(current, &tag);
    let fallback_url = format!("{ALLOWED_RELEASE_PREFIX}releases/latest");
    let release_url = if is_allowed_release_url(&final_url) {
        final_url
    } else {
        fallback_url
    };

    #[cfg(target_os = "android")]
    let (download_url, asset_name) = {
        let apk_name = format!("SpotMel-v{latest_version}-android-arm64.apk");
        let candidate = format!("{ALLOWED_RELEASE_PREFIX}releases/download/{tag}/{apk_name}");
        if is_allowed_release_url(&candidate) {
            (candidate, Some(apk_name))
        } else {
            (release_url.clone(), None)
        }
    };
    #[cfg(not(target_os = "android"))]
    let (download_url, asset_name): (String, Option<String>) = (release_url.clone(), None);

    Ok(UpdateInfo {
        current_version: current.to_string(),
        latest_version: latest_version.clone(),
        has_update,
        title: format!("SpotMel v{latest_version}"),
        notes: "Nueva versión disponible en GitHub Releases con mejoras y correcciones."
            .to_string(),
        highlights: Vec::new(),
        published_at: None,
        release_url,
        download_url,
        asset_name,
        asset_size_bytes: None,
    })
}

pub async fn check_for_updates(http: &Client) -> Result<UpdateInfo, String> {
    let current = env!("CARGO_PKG_VERSION").to_string();
    let api_attempt = http
        .get(GITHUB_LATEST_RELEASE_URL)
        .timeout(Duration::from_secs(10))
        .header("User-Agent", format!("SpotMel/{current}"))
        .header("Accept", "application/vnd.github+json")
        .send()
        .await;

    let resp = match api_attempt {
        Ok(r) if r.status().is_success() => r,
        Ok(r) => {
            if let Ok(fallback) = check_for_updates_web_fallback(http, &current).await {
                return Ok(fallback);
            }
            return Err(format!(
                "GitHub respondió HTTP {} al buscar actualizaciones",
                r.status().as_u16()
            ));
        }
        Err(e) => {
            if let Ok(fallback) = check_for_updates_web_fallback(http, &current).await {
                return Ok(fallback);
            }
            return Err(format!("No se pudo consultar actualizaciones: {e}"));
        }
    };

    let rel: GithubRelease = match resp.json().await {
        Ok(r) => r,
        Err(e) => {
            if let Ok(fallback) = check_for_updates_web_fallback(http, &current).await {
                return Ok(fallback);
            }
            return Err(format!("Respuesta de release inválida: {e}"));
        }
    };

    let latest_version = rel.tag_name.trim().trim_start_matches(['v', 'V']).to_string();
    let has_update = !rel.draft && is_newer_version(&current, &rel.tag_name);

    let fallback_url = format!("{ALLOWED_RELEASE_PREFIX}releases/latest");
    let release_url = if is_allowed_release_url(&rel.html_url) {
        rel.html_url.clone()
    } else {
        fallback_url.clone()
    };

    let selected_asset = select_platform_asset(&rel.assets)
        .filter(|a| is_allowed_release_url(&a.browser_download_url));

    let download_url = selected_asset
        .map(|a| a.browser_download_url.clone())
        .unwrap_or_else(|| release_url.clone());

    let notes = rel.body.unwrap_or_default().trim().to_string();
    let highlights = extract_highlights(&notes);
    let title = rel
        .name
        .filter(|n| !n.trim().is_empty())
        .unwrap_or_else(|| format!("SpotMel v{latest_version}"));
    let _ = rel.prerelease;

    Ok(UpdateInfo {
        current_version: current,
        latest_version,
        has_update,
        title,
        notes,
        highlights,
        published_at: rel.published_at,
        release_url,
        download_url,
        asset_name: selected_asset.map(|a| a.name.clone()),
        asset_size_bytes: selected_asset.map(|a| a.size),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compares_semver_versions_accurately() {
        assert!(is_newer_version("1.0.1", "v1.0.2"));
        assert!(is_newer_version("1.0.1", "1.1.0-alpha"));
        assert!(!is_newer_version("1.0.2", "v1.0.2"));
        assert!(!is_newer_version("1.1.0", "v1.0.9"));
        assert!(!is_newer_version("1.0.1", "invalid"));
    }

    #[test]
    fn extracts_clean_release_highlights() {
        let md = "## SpotMel v1.0.2\n\n### Novedades\n- **Notificaciones de actualización:** revisa nuevas versiones con un toque.\n* Se corrigió el salto de `active_keys` en descargas.\n\nDescarga **SpotMel.apk**";
        let list = extract_highlights(md);
        assert_eq!(list.len(), 2);
        assert_eq!(
            list[0],
            "Notificaciones de actualización: revisa nuevas versiones con un toque."
        );
        assert_eq!(
            list[1],
            "Se corrigió el salto de active_keys en descargas."
        );
    }

    #[test]
    fn extracts_tag_from_web_redirect_url() {
        assert_eq!(
            extract_tag_from_release_url(
                "https://github.com/julesprog963-stack/SpotMel/releases/tag/v1.0.8"
            ),
            Some("v1.0.8".to_string())
        );
        assert_eq!(
            extract_tag_from_release_url(
                "https://github.com/julesprog963-stack/SpotMel/releases/latest"
            ),
            None
        );
    }

    #[test]
    fn validates_allowed_github_release_urls() {
        assert!(is_allowed_release_url(
            "https://github.com/julesprog963-stack/SpotMel/releases/tag/v1.0.2"
        ));
        assert!(is_allowed_release_url(
            "https://github.com/julesprog963-stack/SpotMel/releases/download/v1.0.2/SpotMel-v1.0.2-android-arm64.apk"
        ));
        assert!(!is_allowed_release_url("https://evil.example.com/SpotMel.apk"));
        assert!(!is_allowed_release_url("javascript:alert(1)"));
    }
}
