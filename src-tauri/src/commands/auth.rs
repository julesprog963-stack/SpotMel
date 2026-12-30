use super::library::{collect_all_library_playlists, collect_all_liked_tracks};
use super::{AppServices, SPOTIFY_BOOT_HYDRATED, YTMUSIC_BOOT_HYDRATED};
use crate::db::Database;
use crate::models::{MetadataProviderId, PlaylistDetail, PlaylistSummary, SpotifyUserProfile, Track};
use crate::providers::spotify::SpotifyClient;
use crate::providers::ytmusic::YtMusicClient;
use std::collections::HashSet;
use std::sync::atomic::Ordering;
#[cfg(not(any(target_os = "android", target_os = "ios")))]
use tauri::{Manager, WebviewUrl, WebviewWindowBuilder};
use tauri::{AppHandle, Emitter, State};

#[tauri::command]
pub async fn start_spotify_login(
    app: AppHandle,
    svc: State<'_, AppServices>,
) -> Result<Option<SpotifyUserProfile>, String> {
    #[cfg(target_os = "android")]
    {
        let _ = (app, svc);
        crate::audio::android::open_spotify_login()
            .map_err(|e| format!("No se pudo abrir el inicio de sesión de Spotify: {e}"))?;
        Ok(None)
    }

    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    {
        if let Some(existing) = app.get_webview_window("spotify-login") {
            let _ = existing.close();
            tokio::time::sleep(std::time::Duration::from_millis(180)).await;
        }

        let login_url: url::Url = "https://accounts.spotify.com/"
            .parse()
            .map_err(|e| format!("URL inválida: {e}"))?;

        let win = WebviewWindowBuilder::new(&app, "spotify-login", WebviewUrl::External(login_url))
            .title("Iniciar sesión en Spotify · SpotMel")
            .inner_size(500.0, 740.0)
            .center()
            .build()
            .map_err(|e| format!("No se pudo abrir la ventana de Spotify: {e}"))?;

        let open_spotify_url: url::Url = "https://open.spotify.com/"
            .parse()
            .map_err(|e| format!("URL inválida: {e}"))?;
        let accounts_spotify_url: url::Url = "https://accounts.spotify.com/"
            .parse()
            .map_err(|e| format!("URL inválida: {e}"))?;

        let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(240);
        let mut captured_sp_dc: Option<String> = None;

        while tokio::time::Instant::now() < deadline {
            if app.get_webview_window("spotify-login").is_none() {
                return Err("Inicio de sesión de Spotify cancelado.".to_string());
            }

            let current_url = win.url().map(|u| u.to_string()).unwrap_or_default();
            let logged_in_page = current_url.contains("accounts.spotify.com/")
                && current_url.contains("/status")
                || current_url.starts_with("https://open.spotify.com");

            if logged_in_page {
                for probe_url in [&open_spotify_url, &accounts_spotify_url] {
                    if let Ok(cookies) = win.cookies_for_url(probe_url.clone()) {
                        if let Some(c) = cookies.into_iter().find(|c| c.name() == "sp_dc") {
                            let val = c.value().trim().to_string();
                            if !val.is_empty() {
                                captured_sp_dc = Some(val);
                                break;
                            }
                        }
                    }
                }
                if captured_sp_dc.is_some() {
                    break;
                }
            }

            tokio::time::sleep(std::time::Duration::from_millis(450)).await;
        }

        let _ = win.close();
        let sp_dc = captured_sp_dc.ok_or_else(|| {
            "Tiempo agotado esperando el inicio de sesión de Spotify. Inténtalo de nuevo."
                .to_string()
        })?;
        let profile = svc.spotify.login_with_sp_dc(&sp_dc).await?;
        let _ = svc.db.delete_setting("home_feed_cache:spotify");
        SPOTIFY_BOOT_HYDRATED.store(true, Ordering::SeqCst);
        let _ = app.emit("settings-updated", svc.db.load_app_settings());
        spawn_spotify_hydration(app.clone(), svc.db.clone(), svc.spotify.clone());
        Ok(Some(profile))
    }

    #[cfg(target_os = "ios")]
    {
        let _ = (app, svc);
        Err("Inicio de sesión WebView aún no disponible en iOS.".to_string())
    }
}

#[tauri::command]
pub async fn complete_spotify_cookie(
    app: AppHandle,
    svc: State<'_, AppServices>,
    sp_dc: Option<String>,
) -> Result<SpotifyUserProfile, String> {
    let resolved = match sp_dc.filter(|s| !s.trim().is_empty()) {
        Some(v) => v,
        None => {
            #[cfg(target_os = "android")]
            {
                crate::audio::android::take_pending_spotify_cookie()
                    .ok_or_else(|| "No se recibió la cookie de Spotify.".to_string())?
            }
            #[cfg(not(target_os = "android"))]
            {
                return Err("No se recibió la cookie de Spotify.".to_string());
            }
        }
    };
    let profile = svc.spotify.login_with_sp_dc(&resolved).await?;
    let _ = svc.db.delete_setting("home_feed_cache:spotify");
    SPOTIFY_BOOT_HYDRATED.store(true, Ordering::SeqCst);
    let _ = app.emit("settings-updated", svc.db.load_app_settings());
    spawn_spotify_hydration(app, svc.db.clone(), svc.spotify.clone());
    Ok(profile)
}

#[tauri::command]
pub async fn complete_spotify_callback(
    app: AppHandle,
    svc: State<'_, AppServices>,
    code: Option<String>,
) -> Result<SpotifyUserProfile, String> {
    let resolved = match code.filter(|s| !s.trim().is_empty()) {
        Some(v) => v,
        None => {
            #[cfg(target_os = "android")]
            {
                crate::audio::android::take_pending_spotify_oauth_code()
                    .ok_or_else(|| "No se recibió el código OAuth de Spotify.".to_string())?
            }
            #[cfg(not(target_os = "android"))]
            {
                return Err("No se recibió el código OAuth de Spotify.".to_string());
            }
        }
    };
    let profile = svc.spotify.exchange_code(&resolved).await?;
    let _ = svc.db.delete_setting("home_feed_cache:spotify");
    SPOTIFY_BOOT_HYDRATED.store(true, Ordering::SeqCst);
    let _ = app.emit("settings-updated", svc.db.load_app_settings());
    spawn_spotify_hydration(app, svc.db.clone(), svc.spotify.clone());
    Ok(profile)
}

#[tauri::command]
pub fn logout_spotify(app: AppHandle, svc: State<'_, AppServices>) -> Result<(), String> {
    #[cfg(target_os = "android")]
    {
        let _ = crate::audio::android::clear_spotify_cookies();
    }
    svc.spotify.logout()?;
    SPOTIFY_BOOT_HYDRATED.store(false, Ordering::SeqCst);
    let _ = app.emit("likes-updated", ());
    let _ = app.emit("playlists-updated", collect_all_library_playlists(&svc.db));
    Ok(())
}

async fn apply_ytmusic_cookie(
    app: &AppHandle,
    svc: &AppServices,
    raw_cookie: &str,
) -> Result<SpotifyUserProfile, String> {
    let trimmed = raw_cookie.trim();
    let sapisid = crate::providers::ytmusic::extract_sapisid(trimmed).ok_or_else(|| {
        "No se encontró SAPISID ni __Secure-3PAPISID en las cookies de YouTube Music.".to_string()
    })?;
    svc.db.set_setting("ytmusic_cookie", trimmed)?;
    svc.db.set_setting("ytmusic_sapisid", &sapisid)?;

    let (name, avatar) = match svc.ytmusic.verify_session().await {
        Ok(res) => res,
        Err(e) => {
            let _ = svc.db.delete_setting("ytmusic_cookie");
            let _ = svc.db.delete_setting("ytmusic_sapisid");
            return Err(e);
        }
    };

    svc.db.set_setting("ytmusic_user_name", &name)?;
    if let Some(ref img) = avatar {
        let _ = svc.db.set_setting("ytmusic_user_image", img);
    } else {
        let _ = svc.db.delete_setting("ytmusic_user_image");
    }

    let mut initial_pls: Option<Vec<PlaylistSummary>> = None;
    if let Ok(yt_pls) = svc.ytmusic.get_user_playlists().await {
        if !yt_pls.is_empty() {
            if let Ok(raw) = serde_json::to_string(&yt_pls) {
                let _ = svc.db.set_setting("ytmusic_playlists_cache", &raw);
            }
            initial_pls = Some(yt_pls);
        }
    }

    YTMUSIC_BOOT_HYDRATED.store(true, Ordering::SeqCst);
    let _ = app.emit("settings-updated", svc.db.load_app_settings());
    let _ = app.emit("playlists-updated", collect_all_library_playlists(&svc.db));
    spawn_ytmusic_hydration(app.clone(), svc.db.clone(), svc.ytmusic.clone(), initial_pls);
    Ok(SpotifyUserProfile {
        id: "ytmusic".to_string(),
        display_name: name,
        image_url: avatar,
    })
}

#[tauri::command]
pub async fn start_ytmusic_login(
    app: AppHandle,
    svc: State<'_, AppServices>,
) -> Result<Option<SpotifyUserProfile>, String> {
    #[cfg(target_os = "android")]
    {
        let _ = (app, svc);
        crate::audio::android::open_ytmusic_login()
            .map_err(|e| format!("No se pudo abrir el inicio de sesión de YouTube Music: {e}"))?;
        Ok(None)
    }

    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    {
        if let Some(existing) = app.get_webview_window("ytmusic-login") {
            let _ = existing.close();
            tokio::time::sleep(std::time::Duration::from_millis(180)).await;
        }

        let login_url: url::Url =
            "https://accounts.google.com/ServiceLogin?continue=https%3A%2F%2Fmusic.youtube.com%2F"
                .parse()
                .map_err(|e| format!("URL inválida: {e}"))?;

        let win = WebviewWindowBuilder::new(&app, "ytmusic-login", WebviewUrl::External(login_url))
            .title("Iniciar sesión en YouTube Music · SpotMel")
            .inner_size(500.0, 740.0)
            .center()
            .build()
            .map_err(|e| format!("No se pudo abrir la ventana de YouTube Music: {e}"))?;

        let ytm_url: url::Url = "https://music.youtube.com/"
            .parse()
            .map_err(|e| format!("URL inválida: {e}"))?;

        let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(240);
        let mut captured_cookie: Option<String> = None;

        while tokio::time::Instant::now() < deadline {
            if app.get_webview_window("ytmusic-login").is_none() {
                return Err("Inicio de sesión con YouTube Music cancelado.".to_string());
            }

            let current_url = win.url().map(|u| u.to_string()).unwrap_or_default();
            if current_url.starts_with("https://music.youtube.com") {
                if let Ok(cookies) = win.cookies_for_url(ytm_url.clone()) {
                    let header = cookies
                        .iter()
                        .map(|c| format!("{}={}", c.name(), c.value()))
                        .collect::<Vec<_>>()
                        .join("; ");
                    if crate::providers::ytmusic::extract_sapisid(&header).is_some() {
                        captured_cookie = Some(header);
                        break;
                    }
                }
            }

            tokio::time::sleep(std::time::Duration::from_millis(450)).await;
        }

        let _ = win.close();
        let raw_cookie = captured_cookie.ok_or_else(|| {
            "Tiempo agotado esperando el inicio de sesión de YouTube Music.".to_string()
        })?;
        let profile = apply_ytmusic_cookie(&app, &svc, &raw_cookie).await?;
        Ok(Some(profile))
    }

    #[cfg(target_os = "ios")]
    {
        let _ = (app, svc);
        Err("Inicio de sesión WebView aún no disponible en iOS.".to_string())
    }
}

#[tauri::command]
pub async fn complete_ytmusic_cookie(
    app: AppHandle,
    svc: State<'_, AppServices>,
    raw_cookie: Option<String>,
) -> Result<SpotifyUserProfile, String> {
    let resolved = match raw_cookie.filter(|s| !s.trim().is_empty()) {
        Some(v) => v,
        None => {
            #[cfg(target_os = "android")]
            {
                crate::audio::android::take_pending_ytmusic_cookie()
                    .ok_or_else(|| "No se recibieron cookies de YouTube Music.".to_string())?
            }
            #[cfg(not(target_os = "android"))]
            {
                return Err("No se recibieron cookies de YouTube Music.".to_string());
            }
        }
    };
    apply_ytmusic_cookie(&app, &svc, &resolved).await
}

#[tauri::command]
pub fn logout_ytmusic(app: AppHandle, svc: State<'_, AppServices>) -> Result<(), String> {
    #[cfg(target_os = "android")]
    {
        let _ = crate::audio::android::clear_ytmusic_cookies();
    }
    let _ = svc.db.delete_setting("ytmusic_cookie");
    let _ = svc.db.delete_setting("ytmusic_sapisid");
    let _ = svc.db.delete_setting("ytmusic_user_name");
    let _ = svc.db.delete_setting("ytmusic_user_image");
    // Intentionally preserve ytmusic_playlists_cache and playlist_detail_cache:ytmusic:* locally
    // after sign-out so synced playlists remain browsable and backed up, matching Spotify.
    YTMUSIC_BOOT_HYDRATED.store(false, Ordering::SeqCst);
    let _ = app.emit("settings-updated", svc.db.load_app_settings());
    let _ = app.emit("playlists-updated", collect_all_library_playlists(&svc.db));
    Ok(())
}

pub(super) fn seed_local_profile_from_provider(
    db: &Database,
    name_key: &str,
    default_name: &str,
    avatar_key: &str,
) -> bool {
    let mut updated = false;
    if let Some(name) = db
        .get_setting(name_key)
        .filter(|s| !s.trim().is_empty() && s != default_name)
    {
        if db
            .get_setting("local_user_name")
            .map(|s| s.trim().is_empty())
            .unwrap_or(true)
        {
            let _ = db.set_setting("local_user_name", &name);
            let _ = db.set_setting("local_profile_updated_at", &crate::db::unix_now().to_string());
            updated = true;
        }
    }
    if let Some(avatar) = db.get_setting(avatar_key).filter(|s| !s.trim().is_empty()) {
        if db
            .get_setting("local_user_avatar")
            .map(|s| s.trim().is_empty())
            .unwrap_or(true)
        {
            let _ = db.set_setting("local_user_avatar", &avatar);
            let _ = db.set_setting("local_profile_updated_at", &crate::db::unix_now().to_string());
            updated = true;
        }
    }
    updated
}

pub(super) fn spawn_spotify_hydration(app: AppHandle, db: Database, spotify: SpotifyClient) {
    tokio::spawn(async move {
        let mut hydrated_any = false;

        if let Ok(_profile) = spotify.get_profile().await {
            let _ = app.emit("settings-updated", db.load_app_settings());
            hydrated_any = true;
        }

        // Ensure profile name & avatar remain permanently saved locally even after sign-out
        if seed_local_profile_from_provider(
            &db,
            "spotify_user_name",
            "Usuario Spotify",
            "spotify_user_image",
        ) {
            hydrated_any = true;
        }

        let _ = super::library::flush_pending_spotify_sync(&app, &db, &spotify).await;
        if let Ok(sp_likes_raw) = spotify.get_all_liked_tracks().await {
            let sp_likes = super::library::filter_out_pending_spotify_unlikes(&db, sp_likes_raw);
            if !sp_likes.is_empty() {
                let sp_ids: HashSet<String> = sp_likes.iter().map(|t| t.id.clone()).collect();
                let _ = db.prune_stale_local_spotify_likes(&sp_ids, crate::db::unix_now() - 90);
                if let Ok(raw) = serde_json::to_string(&sp_likes) {
                    let _ = db.set_setting("spotify_liked_cache", &raw);
                    let _ = app.emit("liked-tracks-updated", collect_all_liked_tracks(&db));
                    let _ = app.emit("likes-updated", ());
                    hydrated_any = true;
                }
            }
        }

        if let Ok(sp_playlists) = spotify.get_user_playlists().await {
            if !sp_playlists.is_empty() {
                if let Ok(raw) = serde_json::to_string(&sp_playlists) {
                    let _ = db.set_setting("spotify_playlists_cache", &raw);
                }
                let _ = app.emit("playlists-updated", collect_all_library_playlists(&db));
                hydrated_any = true;

                for pl in sp_playlists.iter().take(50) {
                    let cache_key = format!("playlist_detail_cache:spotify:{}", pl.id);
                    let cached_len = db
                        .get_setting(&cache_key)
                        .and_then(|raw| serde_json::from_str::<PlaylistDetail>(&raw).ok())
                        .map(|d| d.tracks.len() as u32)
                        .unwrap_or(0);
                    let expected = pl.track_count.unwrap_or(0);
                    if cached_len == 0 || (expected > 0 && cached_len != expected) {
                        if let Ok(detail) = spotify.get_playlist(&pl.id).await {
                            if !detail.tracks.is_empty() {
                                if let Ok(raw) = serde_json::to_string(&detail) {
                                    let _ = db.set_setting(&cache_key, &raw);
                                }
                            }
                        }
                        tokio::time::sleep(std::time::Duration::from_millis(90)).await;
                    }
                }
            }
        }

        if let Ok(recent) = spotify.get_recently_played(50).await {
            if !recent.is_empty() {
                if let Ok(added) = db.import_external_play_events(&recent) {
                    if added > 0 {
                        hydrated_any = true;
                    }
                }
            }
        }

        if db.load_app_settings().metadata_provider == MetadataProviderId::Spotify {
            if let Ok(sections) = spotify.get_browse_home().await {
                if !sections.is_empty() {
                    if let Ok(raw) = serde_json::to_string(&sections) {
                        let _ = db.set_setting("home_feed_cache:spotify", &raw);
                    }
                    let _ = app.emit("home-updated", sections);
                }
            }
        }

        if hydrated_any {
            let _ = app.emit("settings-updated", db.load_app_settings());
            let _ = app.emit("spotify-hydrated", ());
        }
    });
}

pub(super) fn spawn_ytmusic_hydration(
    app: AppHandle,
    db: Database,
    ytmusic: YtMusicClient,
    initial_playlists: Option<Vec<PlaylistSummary>>,
) {
    tokio::spawn(async move {
        let mut hydrated_any = seed_local_profile_from_provider(
            &db,
            "ytmusic_user_name",
            "YouTube Music",
            "ytmusic_user_image",
        );

        let yt_playlists = match initial_playlists {
            Some(list) if !list.is_empty() => list,
            _ => match ytmusic.get_user_playlists().await {
                Ok(list) if !list.is_empty() => {
                    if let Ok(raw) = serde_json::to_string(&list) {
                        let _ = db.set_setting("ytmusic_playlists_cache", &raw);
                    }
                    let _ = app.emit("playlists-updated", collect_all_library_playlists(&db));
                    hydrated_any = true;
                    list
                }
                _ => Vec::new(),
            },
        };

        // Pre-cache up to 50 YT Music playlist tracklists locally; keep LM independent of Liked Songs.
        for pl in yt_playlists.iter().take(50) {
            let cache_key = format!("playlist_detail_cache:ytmusic:{}", pl.id);
            let cached_len = db
                .get_setting(&cache_key)
                .and_then(|raw| serde_json::from_str::<PlaylistDetail>(&raw).ok())
                .map(|d| d.tracks.len() as u32)
                .unwrap_or(0);
            let expected = pl.track_count.unwrap_or(0);
            if cached_len == 0 || (expected > 0 && cached_len != expected) || pl.id == "LM" {
                if let Ok(detail) = ytmusic.get_playlist(&pl.id).await {
                    if !detail.tracks.is_empty() {
                        if let Ok(raw) = serde_json::to_string(&detail) {
                            let _ = db.set_setting(&cache_key, &raw);
                            hydrated_any = true;
                        }
                    }
                }
                tokio::time::sleep(std::time::Duration::from_millis(120)).await;
            }
        }

        if hydrated_any {
            let _ = app.emit("settings-updated", db.load_app_settings());
        }
    });
}

pub(super) fn upsert_cached_spotify_playlist(db: &Database, detail: &PlaylistDetail) {
    let mut list: Vec<PlaylistSummary> = db
        .get_setting("spotify_playlists_cache")
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default();
    if let Some(pos) = list.iter().position(|p| p.id == detail.summary.id) {
        list[pos] = detail.summary.clone();
    } else {
        list.insert(0, detail.summary.clone());
    }
    if let Ok(raw) = serde_json::to_string(&list) {
        let _ = db.set_setting("spotify_playlists_cache", &raw);
    }
    let detail_key = format!("playlist_detail_cache:spotify:{}", detail.summary.id);
    if let Ok(raw) = serde_json::to_string(detail) {
        let _ = db.set_setting(&detail_key, &raw);
    }
}

pub(super) fn append_cached_spotify_playlist(
    db: &Database,
    playlist_id: &str,
    added: &[Track],
) -> Option<PlaylistDetail> {
    if added.is_empty() {
        return None;
    }
    let detail_key = format!("playlist_detail_cache:spotify:{playlist_id}");
    let mut detail = db
        .get_setting(&detail_key)
        .and_then(|raw| serde_json::from_str::<PlaylistDetail>(&raw).ok())?;
    for t in added {
        detail.tracks.push(t.clone());
    }
    detail.summary.track_count = Some(detail.tracks.len() as u32);
    upsert_cached_spotify_playlist(db, &detail);
    Some(detail)
}
