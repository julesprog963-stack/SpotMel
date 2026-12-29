use super::AppServices;
use crate::models::{ExternalOpenResult, MetadataProviderId, Track};
use tauri::{AppHandle, State};

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct ParsedExternalUrl {
    pub(super) provider: MetadataProviderId,
    pub(super) kind: String,
    pub(super) id: String,
}

fn clean_media_id(raw: &str) -> String {
    raw.split(&['?', '#', '&', '/'][..])
        .next()
        .unwrap_or("")
        .trim()
        .to_string()
}

pub(super) fn parse_external_music_url(raw: &str) -> Option<ParsedExternalUrl> {
    let trimmed = raw.trim();
    if let Some(rest) = trimmed.strip_prefix("spotmel:") {
        if let Ok(parsed) = url::Url::parse(trimmed) {
            let host = parsed.host_str().unwrap_or_default().to_lowercase();
            if host == "open" {
                for (k, v) in parsed.query_pairs() {
                    if k == "uri" || k == "url" {
                        if let Some(inner) = parse_external_music_url(&v) {
                            return Some(inner);
                        }
                    }
                }
            } else if host == "track" {
                let segs: Vec<&str> = parsed.path_segments()?.filter(|s| !s.is_empty()).collect();
                if segs.len() >= 2 {
                    let prov = MetadataProviderId::from_str(segs[0]);
                    let id = clean_media_id(segs[1]);
                    if !id.is_empty() {
                        return Some(ParsedExternalUrl {
                            provider: prov,
                            kind: "track".to_string(),
                            id,
                        });
                    }
                }
            }
        }
        let _ = rest;
        return None;
    }
    if let Some(rest) = trimmed.strip_prefix("spotify:") {
        let mut parts = rest.split(':');
        let kind = parts.next()?.to_lowercase();
        let id = clean_media_id(parts.next()?);
        if matches!(kind.as_str(), "track" | "album" | "playlist" | "artist") && !id.is_empty() {
            return Some(ParsedExternalUrl {
                provider: MetadataProviderId::Spotify,
                kind,
                id,
            });
        }
        return None;
    }

    let parsed = url::Url::parse(trimmed).ok()?;
    let host = parsed.host_str()?.to_lowercase();
    if host == "open.spotify.com" {
        let mut segs: Vec<&str> = parsed.path_segments()?.filter(|s| !s.is_empty()).collect();
        if segs.first().is_some_and(|s| s.starts_with("intl-")) {
            segs.remove(0);
        }
        if segs.len() >= 2 {
            let kind = segs[0].to_lowercase();
            if kind == "search" {
                let raw_q = segs[1];
                let decoded: String = url::form_urlencoded::parse(raw_q.as_bytes())
                    .map(|(k, v)| if v.is_empty() { k.into_owned() } else { format!("{k}={v}") })
                    .collect::<Vec<_>>()
                    .join(" ");
                let query = if decoded.is_empty() {
                    raw_q.replace("%20", " ")
                } else {
                    decoded
                }
                .trim()
                .to_string();
                if !query.is_empty() {
                    return Some(ParsedExternalUrl {
                        provider: MetadataProviderId::Spotify,
                        kind: "search".to_string(),
                        id: query,
                    });
                }
            }
            let id = clean_media_id(segs[1]);
            if matches!(kind.as_str(), "track" | "album" | "playlist" | "artist") && !id.is_empty()
            {
                return Some(ParsedExternalUrl {
                    provider: MetadataProviderId::Spotify,
                    kind,
                    id,
                });
            }
        }
    } else if host == "music.youtube.com" || host == "www.youtube.com" || host == "youtube.com" {
        let path = parsed.path();
        if path == "/watch" {
            for (k, v) in parsed.query_pairs() {
                if k == "v" {
                    let id = clean_media_id(&v);
                    if !id.is_empty() {
                        return Some(ParsedExternalUrl {
                            provider: MetadataProviderId::Ytmusic,
                            kind: "track".to_string(),
                            id,
                        });
                    }
                }
            }
        } else if path == "/playlist" {
            for (k, v) in parsed.query_pairs() {
                if k == "list" {
                    let id = clean_media_id(&v);
                    if !id.is_empty() {
                        return Some(ParsedExternalUrl {
                            provider: MetadataProviderId::Ytmusic,
                            kind: "playlist".to_string(),
                            id,
                        });
                    }
                }
            }
        }
    } else if host == "youtu.be" {
        let id = parsed
            .path_segments()
            .and_then(|mut s| s.next())
            .map(clean_media_id)
            .unwrap_or_default();
        if !id.is_empty() {
            return Some(ParsedExternalUrl {
                provider: MetadataProviderId::Ytmusic,
                kind: "track".to_string(),
                id,
            });
        }
    }
    None
}

#[tauri::command]
pub fn take_pending_external_url() -> Option<String> {
    #[cfg(target_os = "android")]
    {
        crate::audio::android::take_pending_external_url()
    }
    #[cfg(not(target_os = "android"))]
    {
        None
    }
}

#[tauri::command]
pub async fn open_external_url(
    svc: State<'_, AppServices>,
    url: String,
) -> Result<ExternalOpenResult, String> {
    let mut resolved_url = url.trim().to_string();
    if let Ok(parsed) = url::Url::parse(&resolved_url) {
        if let Some(host) = parsed.host_str().map(|h| h.to_lowercase()) {
            if host == "spotify.link" || host == "spoti.fi" {
                if let Ok(resp) = svc.http.get(&resolved_url).send().await {
                    resolved_url = resp.url().to_string();
                }
            }
        }
    }

    let parsed = parse_external_music_url(&resolved_url)
        .ok_or_else(|| "Enlace musical no compatible con SpotMel.".to_string())?;

    match (parsed.provider, parsed.kind.as_str()) {
        (MetadataProviderId::Spotify, "track") => {
            let track = svc.spotify.get_track(&parsed.id).await?;
            let subtitle = Some(track.artists_display());
            let title = Some(track.title.clone());
            let snap = svc
                .player
                .play_context(
                    vec![track.clone()],
                    0,
                    Some("Enlace compartido".to_string()),
                    track.external_uri.clone(),
                    None,
                )
                .await?;
            Ok(ExternalOpenResult {
                kind: "track".to_string(),
                provider: MetadataProviderId::Spotify,
                id: parsed.id,
                title,
                subtitle,
                player_state: Some(snap),
            })
        }
        (MetadataProviderId::Ytmusic, "track") => {
            let vid = parsed.id.clone();
            let found = svc.ytmusic.search(&vid).await.ok().and_then(|res| {
                res.tracks
                    .into_iter()
                    .find(|t| t.yt_video_id.as_deref() == Some(vid.as_str()) || t.id == vid)
            });
            let track = found.unwrap_or_else(|| Track {
                id: vid.clone(),
                provider: MetadataProviderId::Ytmusic,
                title: "Canción compartida".to_string(),
                artists: vec![],
                album: None,
                duration_ms: 0,
                cover_url: Some(format!("https://i.ytimg.com/vi/{vid}/hqdefault.jpg")),
                isrc: None,
                explicit: false,
                external_uri: Some(format!("https://music.youtube.com/watch?v={vid}")),
                local_path: None,
                local_folder: None,
                yt_video_id: Some(vid.clone()),
            });
            let subtitle = Some(track.artists_display());
            let title = Some(track.title.clone());
            let snap = svc
                .player
                .play_context(
                    vec![track.clone()],
                    0,
                    Some("Enlace compartido".to_string()),
                    track.external_uri.clone(),
                    None,
                )
                .await?;
            Ok(ExternalOpenResult {
                kind: "track".to_string(),
                provider: MetadataProviderId::Ytmusic,
                id: parsed.id,
                title,
                subtitle,
                player_state: Some(snap),
            })
        }
        (provider, kind) => Ok(ExternalOpenResult {
            kind: kind.to_string(),
            provider,
            id: parsed.id,
            title: None,
            subtitle: None,
            player_state: None,
        }),
    }
}

#[tauri::command]
pub fn share_track_native(
    title: String,
    text: String,
    png_base64: Option<String>,
) -> Result<bool, String> {
    #[cfg(target_os = "android")]
    {
        if let Some(b64) = png_base64.filter(|s| !s.trim().is_empty()) {
            crate::audio::android::share_image_base64(&title, &text, &b64)
        } else {
            crate::audio::android::share_text(&title, &text)
        }
    }
    #[cfg(not(target_os = "android"))]
    {
        let _ = (title, text, png_base64);
        Ok(false)
    }
}

pub(super) fn is_valid_spotify_id(raw: &str) -> bool {
    let s = raw.trim();
    !s.is_empty() && s.len() <= 64 && s.bytes().all(|b| b.is_ascii_alphanumeric())
}

pub(super) fn validate_open_spotify_url(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.len() > 512 || trimmed.chars().any(|c| c.is_control()) {
        return None;
    }
    let parsed = url::Url::parse(trimmed).ok()?;
    if parsed.scheme() != "https" {
        return None;
    }
    if parsed.host_str() != Some("open.spotify.com") {
        return None;
    }
    if parsed.port().is_some() || !parsed.username().is_empty() || parsed.password().is_some() {
        return None;
    }
    Some(parsed.to_string())
}

async fn resolve_spotify_url_for_track(svc: &AppServices, track: &Track) -> String {
    if track.provider == MetadataProviderId::Spotify && is_valid_spotify_id(&track.id) {
        return format!("https://open.spotify.com/track/{}", track.id.trim());
    }
    if let Some(ref ext) = track.external_uri {
        if let Some(valid) = validate_open_spotify_url(ext) {
            return valid;
        }
    }
    let query = format!("{} {}", track.title, track.primary_artist())
        .trim()
        .to_string();
    if !query.is_empty() {
        if let Ok(res) = svc.spotify.search(&query).await {
            if let Some(found) = res.tracks.first() {
                if is_valid_spotify_id(&found.id) {
                    return format!("https://open.spotify.com/track/{}", found.id.trim());
                }
            }
        }
    }
    let encoded: String = url::form_urlencoded::byte_serialize(query.as_bytes()).collect();
    format!("https://open.spotify.com/search/{encoded}")
}

#[tauri::command]
pub async fn resolve_spotify_share_url(
    svc: State<'_, AppServices>,
    track: Track,
) -> Result<String, String> {
    Ok(resolve_spotify_url_for_track(&svc, &track).await)
}

#[tauri::command]
pub async fn open_track_in_spotify(
    app: AppHandle,
    svc: State<'_, AppServices>,
    track: Track,
) -> Result<String, String> {
    let url = resolve_spotify_url_for_track(&svc, &track).await;
    #[cfg(target_os = "android")]
    {
        let _ = app;
        crate::audio::android::open_in_spotify(&url)?;
        Ok(url)
    }
    #[cfg(not(target_os = "android"))]
    {
        use tauri_plugin_opener::OpenerExt;
        app.opener()
            .open_url(&url, None::<&str>)
            .map_err(|e| format!("No se pudo abrir Spotify: {e}"))?;
        Ok(url)
    }
}

#[tauri::command]
pub fn are_spotify_links_enabled() -> Result<bool, String> {
    #[cfg(target_os = "android")]
    {
        crate::audio::android::are_spotify_links_enabled()
    }
    #[cfg(not(target_os = "android"))]
    {
        Ok(true)
    }
}

#[tauri::command]
pub fn open_android_link_settings() -> Result<bool, String> {
    #[cfg(target_os = "android")]
    {
        crate::audio::android::open_default_link_settings()
    }
    #[cfg(not(target_os = "android"))]
    {
        Ok(false)
    }
}

#[tauri::command]
pub async fn open_release_url(app: AppHandle, url: String) -> Result<(), String> {
    if !crate::updater::is_allowed_release_url(&url) {
        return Err("URL de actualización no permitida.".to_string());
    }
    #[cfg(target_os = "android")]
    {
        let _ = app;
        crate::audio::android::open_external_url(&url)
    }
    #[cfg(not(target_os = "android"))]
    {
        use tauri_plugin_opener::OpenerExt;
        app.opener()
            .open_url(&url, None::<&str>)
            .map_err(|e| format!("No se pudo abrir el enlace de actualización: {e}"))
    }
}
