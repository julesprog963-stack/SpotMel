use crate::db::Database;
#[cfg(not(target_os = "android"))]
use crate::downloads::scan_local_audio_dirs;
use crate::downloads::DownloadManager;
use crate::jam::JamCoordinator;
use crate::lyrics::{fetch_lyrics, translate_lyrics_lines};
use crate::models::{
    AlbumDetail, AppSettings, ArtistDetail, AudioMatchCandidate, BrowseCard, BrowseSection,
    DownloadEntry, ExternalOpenResult, JamState, LyricsData, LyricsTranslation, MetadataProviderId,
    PlayerStateSnapshot, PlaylistDetail, PlaylistSummary, ProfileStats, SearchResult, ShuffleMode,
    SpotifyUserProfile, Track,
};
use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, Ordering};
use crate::providers::spotify::SpotifyClient;
use crate::providers::ytmusic::YtMusicClient;
use crate::resolver::{update_yt_dlp_binary, AudioResolver};
use crate::state::{auto_download_if_needed, PlayerCoordinator};
use reqwest::Client;
#[cfg(not(any(target_os = "android", target_os = "ios")))]
use tauri::{Manager, WebviewUrl, WebviewWindowBuilder};
use tauri::{AppHandle, Emitter, State};

pub struct AppServices {
    pub db: Database,
    pub http: Client,
    pub spotify: SpotifyClient,
    pub ytmusic: YtMusicClient,
    pub google_drive: crate::providers::google_drive::GoogleDriveClient,
    pub resolver: AudioResolver,
    pub downloads: DownloadManager,
    pub jam: JamCoordinator,
    pub player: PlayerCoordinator,
}

static SPOTIFY_BOOT_HYDRATED: AtomicBool = AtomicBool::new(false);
static YTMUSIC_BOOT_HYDRATED: AtomicBool = AtomicBool::new(false);

#[tauri::command]
pub fn get_settings(svc: State<'_, AppServices>) -> AppSettings {
    svc.db.load_app_settings()
}

#[tauri::command]
pub fn update_local_profile(
    svc: State<'_, AppServices>,
    name: Option<String>,
    bio: Option<String>,
    avatar_data_url: Option<String>,
    clear_avatar: Option<bool>,
) -> Result<AppSettings, String> {
    if let Some(raw_name) = name {
        let trimmed: String = raw_name.trim().chars().take(40).collect();
        if trimmed.is_empty() {
            svc.db.delete_setting("local_user_name")?;
        } else {
            svc.db.set_setting("local_user_name", &trimmed)?;
        }
    }
    if let Some(raw_bio) = bio {
        let trimmed: String = raw_bio.trim().chars().take(140).collect();
        if trimmed.is_empty() {
            svc.db.delete_setting("local_user_bio")?;
        } else {
            svc.db.set_setting("local_user_bio", &trimmed)?;
        }
    }
    if clear_avatar == Some(true) {
        svc.db.delete_setting("local_user_avatar")?;
    } else if let Some(avatar) = avatar_data_url {
        let trimmed = avatar.trim();
        if trimmed.is_empty() {
            svc.db.delete_setting("local_user_avatar")?;
        } else if !trimmed.starts_with("data:image/") || trimmed.len() > 350_000 {
            return Err("Imagen de perfil inválida o demasiado grande.".to_string());
        } else {
            svc.db.set_setting("local_user_avatar", trimmed)?;
        }
    }
    Ok(svc.db.load_app_settings())
}

#[tauri::command]
pub fn get_profile_stats(svc: State<'_, AppServices>, range: String) -> ProfileStats {
    svc.db.compute_profile_stats(&range)
}

#[tauri::command]
pub fn record_usage_event(svc: State<'_, AppServices>, kind: String, value: String) {
    #[cfg(target_os = "android")]
    if kind == "mp3_skin" {
        crate::audio::android::set_widget_skin(&value).ok();
    }
    svc.db.record_usage_event(&kind, &value);
}

#[tauri::command]
pub async fn update_settings(
    svc: State<'_, AppServices>,
    metadata_provider: Option<MetadataProviderId>,
    spotify_client_id: Option<String>,
    audio_quality: Option<String>,
    download_dir: Option<String>,
    local_music_dirs: Option<Vec<String>>,
    offline_mode: Option<bool>,
    auto_download_liked: Option<bool>,
    download_only_wifi: Option<bool>,
    shuffle_preference: Option<ShuffleMode>,
    autoplay: Option<bool>,
    gapless: Option<bool>,
    crossfade_secs: Option<u8>,
    normalize_volume: Option<bool>,
    minimize_to_tray: Option<bool>,
    eq_preset: Option<String>,
    eq_bands: Option<Vec<f32>>,
    theme_style: Option<String>,
) -> Result<AppSettings, String> {
    if let Some(p) = metadata_provider {
        svc.db.set_setting("metadata_provider", p.as_str())?;
    }
    if let Some(cid) = spotify_client_id {
        svc.db.set_setting("spotify_client_id", cid.trim())?;
    }
    if let Some(q) = audio_quality {
        svc.db.set_setting("audio_quality", &q)?;
    }
    if let Some(d) = download_dir {
        svc.db.set_setting("download_dir", &d)?;
    }
    if let Some(dirs) = local_music_dirs {
        let json = serde_json::to_string(&dirs).map_err(|e| e.to_string())?;
        svc.db.set_setting("local_music_dirs", &json)?;
        let db_bg = svc.db.clone();
        let dirs_bg = dirs.clone();
        let _ = tokio::task::spawn_blocking(move || scan_local_tracks_platform(&db_bg, &dirs_bg))
            .await;
    }
    if let Some(v) = offline_mode {
        svc.db
            .set_setting("offline_mode", if v { "true" } else { "false" })?;
    }
    if let Some(v) = auto_download_liked {
        svc.db
            .set_setting("auto_download_liked", if v { "true" } else { "false" })?;
    }
    if let Some(v) = download_only_wifi {
        svc.db
            .set_setting("download_only_wifi", if v { "true" } else { "false" })?;
    }
    if let Some(s) = shuffle_preference {
        let str_val = match s {
            ShuffleMode::FewerRepeats => "fewer_repeats",
            ShuffleMode::SmartShuffle => "smart_shuffle",
            _ => "classic",
        };
        svc.db.set_setting("shuffle_preference", str_val)?;
    }
    if let Some(v) = autoplay {
        svc.db
            .set_setting("autoplay", if v { "true" } else { "false" })?;
    }
    if let Some(v) = gapless {
        svc.db
            .set_setting("gapless", if v { "true" } else { "false" })?;
    }
    if let Some(v) = crossfade_secs {
        svc.db
            .set_setting("crossfade_secs", &v.min(12).to_string())?;
    }
    if let Some(v) = normalize_volume {
        svc.db
            .set_setting("normalize_volume", if v { "true" } else { "false" })?;
    }
    if let Some(v) = minimize_to_tray {
        svc.db
            .set_setting("minimize_to_tray", if v { "true" } else { "false" })?;
    }
    if let Some(preset) = eq_preset {
        svc.db.set_setting("eq_preset", &preset)?;
    }
    if let Some(bands) = eq_bands {
        if bands.len() == 10 {
            let json = serde_json::to_string(&bands).map_err(|e| e.to_string())?;
            svc.db.set_setting("eq_bands", &json)?;
        }
    }
    if let Some(style) = theme_style {
        let normalized = match style.as_str() {
            "pink" | "emerald" | "amber" | "violet" | "silver" | "crimson" | "cyan" | "coral"
            | "lime" | "indigo" | "rosegold" => style.as_str(),
            _ => "blue",
        };
        svc.db.set_setting("theme_style", normalized)?;
    }

    svc.player.apply_audio_settings().await;
    Ok(svc.db.load_app_settings())
}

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
    sp_dc: String,
) -> Result<SpotifyUserProfile, String> {
    let profile = svc.spotify.login_with_sp_dc(&sp_dc).await?;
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
    code: String,
) -> Result<SpotifyUserProfile, String> {
    let profile = svc.spotify.exchange_code(&code).await?;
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
    raw_cookie: String,
) -> Result<SpotifyUserProfile, String> {
    apply_ytmusic_cookie(&app, &svc, &raw_cookie).await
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

fn seed_local_profile_from_provider(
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

fn spawn_spotify_hydration(app: AppHandle, db: Database, spotify: SpotifyClient) {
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

        if let Ok(sp_likes) = spotify.get_all_liked_tracks().await {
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

fn spawn_ytmusic_hydration(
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

fn upsert_cached_spotify_playlist(db: &Database, detail: &PlaylistDetail) {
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

fn append_cached_spotify_playlist(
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

pub fn strip_accents_lower(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for ch in raw.chars() {
        match ch {
            'á' | 'à' | 'ä' | 'â' | 'ã' | 'Á' | 'À' | 'Ä' | 'Â' | 'Ã' => out.push('a'),
            'é' | 'è' | 'ë' | 'ê' | 'É' | 'È' | 'Ë' | 'Ê' => out.push('e'),
            'í' | 'ì' | 'ï' | 'î' | 'Í' | 'Ì' | 'Ï' | 'Î' => out.push('i'),
            'ó' | 'ò' | 'ö' | 'ô' | 'õ' | 'Ó' | 'Ò' | 'Ö' | 'Ô' | 'Õ' => out.push('o'),
            'ú' | 'ù' | 'ü' | 'û' | 'Ú' | 'Ù' | 'Ü' | 'Û' => out.push('u'),
            'ñ' | 'Ñ' => out.push('n'),
            'ç' | 'Ç' => out.push('c'),
            c => {
                for lc in c.to_lowercase() {
                    out.push(lc);
                }
            }
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn is_pure_upload_noise_token(token: &str) -> bool {
    matches!(
        token,
        "official"
            | "oficial"
            | "video"
            | "audio"
            | "music"
            | "musica"
            | "lyrics"
            | "lyric"
            | "letra"
            | "visualizer"
            | "hd"
            | "hq"
            | "4k"
            | "mv"
    )
}

fn normalize_sig_text(raw: &str) -> String {
    let mut main_part = String::with_capacity(raw.len());
    let mut paren_parts: Vec<String> = Vec::new();
    let mut current_paren = String::new();
    let mut paren_depth = 0usize;

    for ch in raw.chars() {
        match ch {
            '(' | '[' => {
                if paren_depth == 0 {
                    main_part.push(' ');
                    current_paren.clear();
                } else {
                    current_paren.push(' ');
                }
                paren_depth += 1;
            }
            ')' | ']' => {
                paren_depth = paren_depth.saturating_sub(1);
                if paren_depth == 0 && !current_paren.trim().is_empty() {
                    paren_parts.push(current_paren.clone());
                    current_paren.clear();
                } else if paren_depth > 0 {
                    current_paren.push(' ');
                }
            }
            _ if paren_depth > 0 => current_paren.push(ch),
            _ => main_part.push(ch),
        }
    }
    if !current_paren.trim().is_empty() {
        paren_parts.push(current_paren);
    }

    let sanitize = |s: &str| -> String {
        strip_accents_lower(s)
            .chars()
            .map(|c| if c.is_alphanumeric() { c } else { ' ' })
            .collect::<String>()
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
    };

    let mut tokens: Vec<String> = sanitize(&main_part)
        .split_whitespace()
        .map(|s| s.to_string())
        .collect();

    // Keep version/edition qualifiers inside (...) or [...] (e.g. MTV Unplugged, Live, Remix, Demo)
    // while stripping pure upload noise (e.g. Official Video, Audio Oficial, Lyrics, HD, 4K).
    for part in paren_parts {
        let kept: Vec<String> = sanitize(&part)
            .split_whitespace()
            .filter(|tok| !is_pure_upload_noise_token(tok))
            .map(|s| s.to_string())
            .collect();
        if !kept.is_empty() {
            tokens.extend(kept);
        }
    }

    tokens.join(" ")
}

fn track_canonical_signature(t: &Track) -> String {
    let title = normalize_sig_text(&t.title);
    let artist = normalize_sig_text(t.primary_artist());
    format!("{title}::{artist}")
}

fn collect_all_library_playlists(db: &Database) -> Vec<PlaylistSummary> {
    let mut all = db.list_local_playlists();
    let mut seen_ids: HashSet<(String, String)> = all
        .iter()
        .map(|p| (p.provider.as_str().to_string(), p.id.clone()))
        .collect();
    for cache_key in ["spotify_playlists_cache", "ytmusic_playlists_cache"] {
        let cached: Vec<PlaylistSummary> = db
            .get_setting(cache_key)
            .and_then(|raw| serde_json::from_str(&raw).ok())
            .unwrap_or_default();
        for p in cached {
            if seen_ids.insert((p.provider.as_str().to_string(), p.id.clone())) {
                all.push(p);
            }
        }
    }
    all
}

fn collect_all_liked_tracks(db: &Database) -> Vec<Track> {
    let local_likes = db.list_local_likes_with_ts();
    let cached: Vec<Track> = db
        .get_setting("spotify_liked_cache")
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default();
    let spotify_head_at: i64 = db
        .get_setting("spotify_liked_head_at")
        .and_then(|s| s.parse::<i64>().ok())
        .unwrap_or(0);

    let mut cached_keys: HashSet<String> = HashSet::with_capacity(cached.len());
    let mut cached_sigs: HashSet<String> = HashSet::with_capacity(cached.len());
    for t in &cached {
        cached_keys.insert(t.key());
        cached_sigs.insert(track_canonical_signature(t));
    }

    let mut all = Vec::with_capacity(local_likes.len() + cached.len());
    let mut seen_keys: HashSet<String> = HashSet::new();
    let mut seen_sigs: HashSet<String> = HashSet::new();
    let mut older_local: Vec<Track> = Vec::new();

    // Only place local-only likes liked *after* the latest Spotify like ahead of Spotify's list;
    // older local-only likes sit below so newly liked Spotify tracks always appear at the top.
    // On upgrades from v1.0.18 where spotify_liked_cache exists but spotify_liked_head_at is
    // still 0, keep Spotify's cached list first until the next sync writes the baseline timestamp.
    let treat_all_local_as_older = !cached.is_empty() && spotify_head_at == 0;
    for (t, liked_at) in local_likes {
        let k = t.key();
        let sig = track_canonical_signature(&t);
        if cached_keys.contains(&k) || (t.provider != MetadataProviderId::Local && cached_sigs.contains(&sig)) {
            continue;
        }
        if treat_all_local_as_older || (spotify_head_at > 0 && liked_at <= spotify_head_at) {
            older_local.push(t);
            continue;
        }
        if seen_keys.insert(k) {
            seen_sigs.insert(sig);
            all.push(t);
        }
    }

    for t in cached {
        let k = t.key();
        let sig = track_canonical_signature(&t);
        if seen_keys.insert(k) {
            seen_sigs.insert(sig);
            all.push(t);
        }
    }

    for t in older_local {
        let k = t.key();
        let sig = track_canonical_signature(&t);
        if seen_keys.insert(k) {
            seen_sigs.insert(sig);
            all.push(t);
        }
    }
    all
}

async fn build_spotmel_home_feed(
    db: &Database,
    ytmusic: &YtMusicClient,
    spotify: &SpotifyClient,
    provider: MetadataProviderId,
    offline: bool,
) -> Result<Vec<BrowseSection>, String> {
    if !offline && provider == MetadataProviderId::Spotify {
        return spotify.get_browse_home().await;
    }

    let mut sections: Vec<BrowseSection> = Vec::new();
    let known = db.list_known_tracks_map();
    let top_played = db.list_top_played_keys(30);
    let liked = collect_all_liked_tracks(db);

    let mut rotation_tracks: Vec<Track> = Vec::new();
    let mut seen_keys: HashSet<String> = HashSet::new();
    for (key, _count, _ts) in &top_played {
        if let Some(t) = known.get(key) {
            if seen_keys.insert(t.key()) {
                rotation_tracks.push(t.clone());
            }
        }
        if rotation_tracks.len() >= 12 {
            break;
        }
    }
    if !rotation_tracks.is_empty() {
        sections.push(BrowseSection {
            title: "Tu rotación frecuente".to_string(),
            items: rotation_tracks.iter().cloned().map(BrowseCard::Track).collect(),
        });
    }

    if !offline {
        // Pick up to 2 distinct taste seeds across top-played + liked songs
        let mut seed_candidates: Vec<Track> = Vec::new();
        let mut seen_artists: HashSet<String> = HashSet::new();
        for t in rotation_tracks.iter().chain(liked.iter()) {
            let artist_norm = t.primary_artist().trim().to_lowercase();
            if seen_artists.insert(artist_norm) {
                seed_candidates.push(t.clone());
            }
            if seed_candidates.len() >= 2 {
                break;
            }
        }

        for seed in seed_candidates {
            let mut vid = seed
                .yt_video_id
                .clone()
                .or_else(|| (seed.provider == MetadataProviderId::Ytmusic).then(|| seed.id.clone()));
            if vid.is_none() {
                if let Ok(found) = ytmusic
                    .search_songs(&format!("{} {}", seed.title, seed.primary_artist()))
                    .await
                {
                    vid = found.into_iter().next().and_then(|t| t.yt_video_id.or(Some(t.id)));
                }
            }

            let mut recs = if let Some(ref v) = vid {
                ytmusic.get_up_next_radio(v).await.unwrap_or_default()
            } else {
                vec![]
            };
            if recs.is_empty() {
                recs = ytmusic
                    .search_songs(seed.primary_artist())
                    .await
                    .unwrap_or_default();
            }

            let seed_key = seed.key();
            let filtered: Vec<BrowseCard> = recs
                .into_iter()
                .filter(|r| r.key() != seed_key)
                .take(12)
                .map(BrowseCard::Track)
                .collect();
            if !filtered.is_empty() {
                sections.push(BrowseSection {
                    title: format!("Mix SpotMel · Inspirado en {}", seed.title),
                    items: filtered,
                });
            }
        }

        if provider == MetadataProviderId::Ytmusic {
            if let Ok(base) = ytmusic.browse_home().await {
                for sec in base {
                    if !sections
                        .iter()
                        .any(|s| s.title.eq_ignore_ascii_case(&sec.title))
                    {
                        sections.push(sec);
                    }
                }
            }
            // Public discovery fallback for clean unauthenticated installs when browse_home() returns empty.
            if sections.is_empty() {
                const FALLBACK_SECTIONS: &[(&str, &str)] = &[
                    ("Éxitos populares", "top hits global"),
                    ("Pop latino y urbano", "pop latino éxitos"),
                    ("Rock clásico", "classic rock hits"),
                ];
                let mut fallback_seen: HashSet<String> = HashSet::new();
                for (title, query) in FALLBACK_SECTIONS {
                    if let Ok(tracks) = ytmusic.search_songs(query).await {
                        let items: Vec<BrowseCard> = tracks
                            .into_iter()
                            .filter(|t| fallback_seen.insert(t.key()))
                            .take(12)
                            .map(BrowseCard::Track)
                            .collect();
                        if !items.is_empty() {
                            sections.push(BrowseSection {
                                title: (*title).to_string(),
                                items,
                            });
                        }
                    }
                }
            }
        }
    }

    if !liked.is_empty() {
        let mut favs: Vec<Track> = liked
            .into_iter()
            .filter(|t| !seen_keys.contains(&t.key()))
            .collect();
        if favs.len() > 1 {
            // Gentle time-window rotation so offline/local Favorites feel fresh on relaunch
            let bucket = (crate::db::unix_now() / 3600).max(0) as usize;
            let shift = bucket % favs.len();
            favs.rotate_left(shift);
        }
        let cards: Vec<BrowseCard> = favs.into_iter().take(12).map(BrowseCard::Track).collect();
        if !cards.is_empty() {
            sections.push(BrowseSection {
                title: "Favoritos para volver a escuchar".to_string(),
                items: cards,
            });
        }
    }

    Ok(sections)
}

#[tauri::command]
pub async fn get_home_feed(
    app: AppHandle,
    svc: State<'_, AppServices>,
    provider: MetadataProviderId,
) -> Result<Vec<BrowseSection>, String> {
    let settings = svc.db.load_app_settings();
    let cache_key = format!("home_feed_cache:{}", provider.as_str());
    let cached: Vec<BrowseSection> = svc
        .db
        .get_setting(&cache_key)
        .and_then(|raw| serde_json::from_str::<Vec<BrowseSection>>(&raw).ok())
        .unwrap_or_default();

    if settings.offline_mode {
        let mut offline_sections =
            build_spotmel_home_feed(&svc.db, &svc.ytmusic, &svc.spotify, provider, true)
                .await
                .unwrap_or_default();
        for sec in cached {
            if !offline_sections
                .iter()
                .any(|s| s.title.eq_ignore_ascii_case(&sec.title))
            {
                offline_sections.push(sec);
            }
        }
        return Ok(offline_sections);
    }

    if settings.spotify_logged_in && !SPOTIFY_BOOT_HYDRATED.swap(true, Ordering::SeqCst) {
        spawn_spotify_hydration(app.clone(), svc.db.clone(), svc.spotify.clone());
    }
    if settings.ytmusic_logged_in && !YTMUSIC_BOOT_HYDRATED.swap(true, Ordering::SeqCst) {
        spawn_ytmusic_hydration(app.clone(), svc.db.clone(), svc.ytmusic.clone(), None);
    }

    // Local-first: if cached sections exist, return instantly and revalidate in background
    if !cached.is_empty() {
        let db = svc.db.clone();
        let spotify = svc.spotify.clone();
        let ytmusic = svc.ytmusic.clone();
        let cache_key_bg = cache_key.clone();
        tokio::spawn(async move {
            if let Ok(sections) =
                build_spotmel_home_feed(&db, &ytmusic, &spotify, provider, false).await
            {
                if !sections.is_empty() {
                    if let Ok(raw) = serde_json::to_string(&sections) {
                        let _ = db.set_setting(&cache_key_bg, &raw);
                    }
                    let _ = app.emit("home-updated", sections);
                }
            }
        });
        return Ok(cached);
    }

    let res =
        build_spotmel_home_feed(&svc.db, &svc.ytmusic, &svc.spotify, provider, false).await;
    match res {
        Ok(sections) if !sections.is_empty() => {
            if let Ok(raw) = serde_json::to_string(&sections) {
                let _ = svc.db.set_setting(&cache_key, &raw);
            }
            Ok(sections)
        }
        _ => Ok(cached),
    }
}

#[tauri::command]
pub async fn search_music(
    svc: State<'_, AppServices>,
    provider: MetadataProviderId,
    query: String,
) -> Result<SearchResult, String> {
    svc.db.add_recent_search(&query);
    match provider {
        MetadataProviderId::Spotify => svc.spotify.search(&query).await,
        MetadataProviderId::Ytmusic => svc.ytmusic.search(&query).await,
        MetadataProviderId::Local => {
            let q = strip_accents_lower(&query);
            let tracks = svc
                .db
                .list_local_tracks()
                .into_iter()
                .filter(|t| {
                    strip_accents_lower(&t.title).contains(&q)
                        || strip_accents_lower(&t.artists_display()).contains(&q)
                        || t.album
                            .as_ref()
                            .map(|a| strip_accents_lower(&a.name).contains(&q))
                            .unwrap_or(false)
                })
                .collect();
            Ok(SearchResult {
                provider: MetadataProviderId::Local,
                tracks,
                albums: vec![],
                artists: vec![],
                playlists: vec![],
            })
        }
    }
}

#[tauri::command]
pub fn list_recent_searches(svc: State<'_, AppServices>) -> Vec<String> {
    svc.db.list_recent_searches()
}

#[tauri::command]
pub fn clear_recent_searches(svc: State<'_, AppServices>) {
    svc.db.clear_recent_searches();
}

#[tauri::command]
pub async fn get_library_playlists(
    app: AppHandle,
    svc: State<'_, AppServices>,
    provider: MetadataProviderId,
) -> Result<Vec<PlaylistSummary>, String> {
    let _ = provider;
    let settings = svc.db.load_app_settings();
    if settings.offline_mode {
        return Ok(collect_all_library_playlists(&svc.db));
    }

    if settings.spotify_logged_in {
        let cached: Vec<PlaylistSummary> = svc
            .db
            .get_setting("spotify_playlists_cache")
            .and_then(|raw| serde_json::from_str(&raw).ok())
            .unwrap_or_default();

        if !cached.is_empty() {
            let db = svc.db.clone();
            let spotify = svc.spotify.clone();
            let app_bg = app.clone();
            tokio::spawn(async move {
                if let Ok(sp) = spotify.get_user_playlists().await {
                    if !sp.is_empty() {
                        if let Ok(raw) = serde_json::to_string(&sp) {
                            let _ = db.set_setting("spotify_playlists_cache", &raw);
                        }
                        let _ = app_bg.emit("playlists-updated", collect_all_library_playlists(&db));
                    }
                }
            });
        } else if let Ok(sp) = svc.spotify.get_user_playlists().await {
            if !sp.is_empty() {
                if let Ok(raw) = serde_json::to_string(&sp) {
                    let _ = svc.db.set_setting("spotify_playlists_cache", &raw);
                }
            }
        }
    }

    if settings.ytmusic_logged_in {
        let cached_yt: Vec<PlaylistSummary> = svc
            .db
            .get_setting("ytmusic_playlists_cache")
            .and_then(|raw| serde_json::from_str(&raw).ok())
            .unwrap_or_default();

        if !cached_yt.is_empty() {
            let db = svc.db.clone();
            let ytm = svc.ytmusic.clone();
            let app_bg = app.clone();
            tokio::spawn(async move {
                if let Ok(yt_pls) = ytm.get_user_playlists().await {
                    if !yt_pls.is_empty() {
                        if let Ok(raw) = serde_json::to_string(&yt_pls) {
                            let _ = db.set_setting("ytmusic_playlists_cache", &raw);
                        }
                        let _ = app_bg.emit("playlists-updated", collect_all_library_playlists(&db));
                    }
                }
            });
        } else if let Ok(yt_pls) = svc.ytmusic.get_user_playlists().await {
            if !yt_pls.is_empty() {
                if let Ok(raw) = serde_json::to_string(&yt_pls) {
                    let _ = svc.db.set_setting("ytmusic_playlists_cache", &raw);
                }
            }
        }
    }

    Ok(collect_all_library_playlists(&svc.db))
}

#[tauri::command]
pub async fn get_playlist_detail(
    app: AppHandle,
    svc: State<'_, AppServices>,
    provider: MetadataProviderId,
    id: String,
) -> Result<PlaylistDetail, String> {
    if provider == MetadataProviderId::Local {
        return svc.db.get_local_playlist(&id);
    }
    let cache_key = format!("playlist_detail_cache:{}:{id}", provider.as_str());
    let settings = svc.db.load_app_settings();
    let cached = svc
        .db
        .get_setting(&cache_key)
        .and_then(|raw| serde_json::from_str::<PlaylistDetail>(&raw).ok());

    if settings.offline_mode {
        return cached
            .ok_or_else(|| "Esta playlist aún no se ha guardado para modo sin conexión.".to_string());
    }

    if provider == MetadataProviderId::Spotify && !settings.spotify_logged_in {
        return cached.ok_or_else(|| {
            "Esta playlist aún no se ha guardado en caché local; inicia sesión en Spotify para sincronizarla."
                .to_string()
        });
    }
    if provider == MetadataProviderId::Ytmusic && !settings.ytmusic_logged_in && id == "LM" {
        return cached.ok_or_else(|| {
            "Esta playlist aún no se ha guardado en caché local; inicia sesión en YouTube Music para sincronizarla."
                .to_string()
        });
    }

    if let Some(hit) = cached {
        let db = svc.db.clone();
        let spotify = svc.spotify.clone();
        let ytmusic = svc.ytmusic.clone();
        let id_bg = id.clone();
        let cache_key_bg = cache_key.clone();
        tokio::spawn(async move {
            let fetched = match provider {
                MetadataProviderId::Spotify => spotify.get_playlist(&id_bg).await,
                MetadataProviderId::Ytmusic => ytmusic.get_playlist(&id_bg).await,
                MetadataProviderId::Local => return,
            };
            if let Ok(detail) = fetched {
                if !detail.tracks.is_empty() {
                    if let Ok(raw) = serde_json::to_string(&detail) {
                        let _ = db.set_setting(&cache_key_bg, &raw);
                    }
                    let _ = app.emit("playlist-updated", detail);
                }
            }
        });
        return Ok(hit);
    }

    let fetched = match provider {
        MetadataProviderId::Spotify => svc.spotify.get_playlist(&id).await,
        MetadataProviderId::Ytmusic => svc.ytmusic.get_playlist(&id).await,
        MetadataProviderId::Local => unreachable!(),
    };
    match fetched {
        Ok(detail) => {
            if let Ok(raw) = serde_json::to_string(&detail) {
                let _ = svc.db.set_setting(&cache_key, &raw);
            }
            Ok(detail)
        }
        Err(err) => Err(err),
    }
}

#[tauri::command]
pub async fn create_playlist(
    app: AppHandle,
    svc: State<'_, AppServices>,
    name: String,
    tracks: Vec<Track>,
    use_spotify: bool,
) -> Result<PlaylistDetail, String> {
    let settings = svc.db.load_app_settings();
    let detail = if use_spotify && settings.spotify_logged_in {
        let mut ids = Vec::with_capacity(tracks.len());
        for t in tracks {
            if t.provider == MetadataProviderId::Spotify {
                ids.push(t.id);
            } else if let Some(resolved) = svc.spotify.resolve_track_for_library(&t).await {
                ids.push(resolved.id);
            }
        }
        let created = svc.spotify.create_playlist(&name, ids).await?;
        upsert_cached_spotify_playlist(&svc.db, &created);
        created
    } else {
        svc.db.create_local_playlist(&name, tracks)?
    };
    let _ = app.emit("playlist-updated", &detail);
    let _ = app.emit("playlists-updated", collect_all_library_playlists(&svc.db));
    Ok(detail)
}

#[tauri::command]
pub async fn add_tracks_to_playlist(
    app: AppHandle,
    svc: State<'_, AppServices>,
    provider: MetadataProviderId,
    playlist_id: String,
    tracks: Vec<Track>,
) -> Result<(), String> {
    match provider {
        MetadataProviderId::Local => {
            let detail = svc
                .db
                .add_tracks_to_local_playlist(&playlist_id, tracks.clone())?;
            let _ = app.emit("playlist-updated", &detail);
            let _ = app.emit("playlists-updated", collect_all_library_playlists(&svc.db));
        }
        MetadataProviderId::Spotify => {
            let mut ids = Vec::with_capacity(tracks.len());
            let mut resolved_tracks = Vec::with_capacity(tracks.len());
            for t in &tracks {
                if t.provider == MetadataProviderId::Spotify {
                    ids.push(t.id.clone());
                    resolved_tracks.push(t.clone());
                } else if let Some(mut sp_t) = svc.spotify.resolve_track_for_library(t).await {
                    if sp_t.yt_video_id.is_none() {
                        sp_t.yt_video_id = t.yt_video_id.clone();
                    }
                    ids.push(sp_t.id.clone());
                    resolved_tracks.push(sp_t);
                }
            }
            if ids.is_empty() {
                return Err("No se encontraron equivalentes en Spotify para agregar.".to_string());
            }
            svc.spotify.add_tracks_to_playlist(&playlist_id, ids).await?;
            if let Some(detail) =
                append_cached_spotify_playlist(&svc.db, &playlist_id, &resolved_tracks)
            {
                let _ = app.emit("playlist-updated", &detail);
            }
            let _ = app.emit("playlists-updated", collect_all_library_playlists(&svc.db));
        }
        MetadataProviderId::Ytmusic => {
            return Err("Las playlists de YouTube Music son de solo lectura; crea o usa una playlist local.".to_string());
        }
    }
    let col_key = format!("playlist:{}:{}", provider.as_str(), playlist_id);
    for t in tracks {
        auto_download_if_needed(&app, &svc.db, &svc.downloads, Some(&col_key), t);
    }
    Ok(())
}

#[tauri::command]
pub fn delete_local_playlist(
    app: AppHandle,
    svc: State<'_, AppServices>,
    id: String,
) -> Result<(), String> {
    svc.db.delete_local_playlist(&id)?;
    let _ = app.emit("playlists-updated", collect_all_library_playlists(&svc.db));
    Ok(())
}

#[tauri::command]
pub async fn get_liked_songs(
    app: AppHandle,
    svc: State<'_, AppServices>,
    provider: MetadataProviderId,
) -> Result<Vec<Track>, String> {
    let settings = svc.db.load_app_settings();
    // Always preserve both local likes and synced likes even after Sign Out or Offline switch
    let merged_local = collect_all_liked_tracks(&svc.db);

    if provider == MetadataProviderId::Spotify && settings.spotify_logged_in && !settings.offline_mode {
        let cached: Vec<Track> = svc
            .db
            .get_setting("spotify_liked_cache")
            .and_then(|raw| serde_json::from_str(&raw).ok())
            .unwrap_or_default();

        if !cached.is_empty() {
            let cached_len = cached.len();
            // Refresh silently in background without blocking startup
            let db = svc.db.clone();
            let spotify = svc.spotify.clone();
            tokio::spawn(async move {
                if let Ok(sp) = spotify.get_all_liked_tracks().await {
                    // Reject freak near-empty anomalies while allowing real unlikes & full syncs
                    if !sp.is_empty() && !(cached_len > 100 && sp.len() < 15) {
                        let prev_head = cached.first().map(|t| t.id.clone());
                        let new_head = sp.first().map(|t| t.id.clone());
                        let sp_ids: HashSet<String> = sp.iter().map(|t| t.id.clone()).collect();
                        let _ = db.prune_stale_local_spotify_likes(&sp_ids, crate::db::unix_now() - 90);
                        if let Ok(raw) = serde_json::to_string(&sp) {
                            let _ = db.set_setting("spotify_liked_cache", &raw);
                        }
                        let missing_head_at = db.get_setting("spotify_liked_head_at").is_none();
                        if new_head != prev_head || missing_head_at {
                            let _ = db.set_setting("spotify_liked_head_at", &crate::db::unix_now().to_string());
                        }
                        let merged = collect_all_liked_tracks(&db);
                        let _ = app.emit("liked-tracks-updated", merged);
                        let _ = app.emit("likes-updated", ());
                    }
                }
            });
            return Ok(merged_local);
        }

        if let Ok(sp) = svc.spotify.get_all_liked_tracks().await {
            if !sp.is_empty() {
                let sp_ids: HashSet<String> = sp.iter().map(|t| t.id.clone()).collect();
                let _ = svc
                    .db
                    .prune_stale_local_spotify_likes(&sp_ids, crate::db::unix_now() - 90);
                if let Ok(raw) = serde_json::to_string(&sp) {
                    let _ = svc.db.set_setting("spotify_liked_cache", &raw);
                }
                let _ = svc
                    .db
                    .set_setting("spotify_liked_head_at", &crate::db::unix_now().to_string());
                return Ok(collect_all_liked_tracks(&svc.db));
            }
        }
    }
    Ok(merged_local)
}

#[tauri::command]
pub async fn toggle_like_track(
    app: AppHandle,
    svc: State<'_, AppServices>,
    track: Track,
) -> Result<bool, String> {
    toggle_like_track_inner(&app, &svc, track).await
}

pub(crate) async fn toggle_like_track_inner(
    app: &AppHandle,
    svc: &AppServices,
    track: Track,
) -> Result<bool, String> {
    let settings = svc.db.load_app_settings();
    let key = track.key();
    let sig = track_canonical_signature(&track);
    let local_likes = svc.db.list_local_likes();
    let matching_local: Vec<Track> = local_likes
        .into_iter()
        .filter(|t| t.key() == key || (!sig.starts_with("::") && track_canonical_signature(t) == sig))
        .collect();
    let in_local = !matching_local.is_empty();
    let mut cached: Vec<Track> = svc
        .db
        .get_setting("spotify_liked_cache")
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default();
    let matched_sp_track = cached
        .iter()
        .find(|t| t.key() == key || (!sig.starts_with("::") && track_canonical_signature(t) == sig))
        .cloned();
    let in_spotify_cache = matched_sp_track.is_some();
    let was_liked = in_local || in_spotify_cache;
    let liked_now = !was_liked;

    if liked_now && !in_local {
        let _ = svc.db.toggle_local_like(&track)?;
    } else if !liked_now {
        for lt in &matching_local {
            if svc.db.is_local_liked(&lt.key()) {
                let _ = svc.db.toggle_local_like(lt)?;
            }
        }
        let _ = svc
            .db
            .remove_local_likes_by_signature(&track.title, track.primary_artist());
    }

    // Always keep spotify_liked_cache consistent on unlike even when signed out or offline
    if !liked_now && in_spotify_cache {
        cached.retain(|t| t.key() != key && track_canonical_signature(t) != sig);
        if let Ok(raw) = serde_json::to_string(&cached) {
            let _ = svc.db.set_setting("spotify_liked_cache", &raw);
        }
    }

    if settings.spotify_logged_in && !settings.offline_mode {
        let remote_track = if track.provider == MetadataProviderId::Spotify {
            Some(track.clone())
        } else if let Some(sp) = matched_sp_track {
            Some(sp)
        } else {
            svc.spotify.resolve_track_for_library(&track).await
        };

        if let Some(mut sp_track) = remote_track {
            if sp_track.yt_video_id.is_none() && track.yt_video_id.is_some() {
                sp_track.yt_video_id = track.yt_video_id.clone();
            }
            if let Err(e) = svc.spotify.set_track_liked(&sp_track.id, liked_now).await {
                eprintln!("Spotify sync like failed: {e}");
                let _ = app.emit(
                    "spotify-sync-warning",
                    format!("Guardado localmente, pero Spotify no sincronizó el Me gusta: {e}"),
                );
            }
            let sp_key = sp_track.key();
            let sig = track_canonical_signature(&sp_track);
            if liked_now {
                cached.retain(|t| t.key() != sp_key && track_canonical_signature(t) != sig);
                cached.insert(0, sp_track);
                let _ = svc
                    .db
                    .set_setting("spotify_liked_head_at", &crate::db::unix_now().to_string());
            } else {
                cached.retain(|t| {
                    t.key() != key
                        && t.key() != sp_key
                        && track_canonical_signature(t) != sig
                });
            }
            if let Ok(raw) = serde_json::to_string(&cached) {
                let _ = svc.db.set_setting("spotify_liked_cache", &raw);
            }
        }
    }
    if liked_now {
        auto_download_if_needed(app, &svc.db, &svc.downloads, Some("liked"), track);
    }
    let _ = app.emit("likes-updated", ());
    Ok(liked_now)
}

#[tauri::command]
pub async fn add_tracks_to_liked(
    app: AppHandle,
    svc: State<'_, AppServices>,
    tracks: Vec<Track>,
) -> Result<u32, String> {
    let existing = collect_all_liked_tracks(&svc.db);
    let mut existing_keys: HashSet<String> = existing.iter().map(|t| t.key()).collect();
    let mut existing_sigs: HashSet<String> = existing.iter().map(track_canonical_signature).collect();
    let mut added = 0u32;

    for track in tracks {
        let key = track.key();
        let sig = track_canonical_signature(&track);
        if existing_keys.contains(&key) || existing_sigs.contains(&sig) {
            continue;
        }
        if !svc.db.is_local_liked(&key) {
            let _ = svc.db.toggle_local_like(&track)?;
        }
        existing_keys.insert(key);
        existing_sigs.insert(sig);
        added += 1;
    }

    if added > 0 {
        let merged = collect_all_liked_tracks(&svc.db);
        let _ = app.emit("liked-tracks-updated", merged);
    }
    Ok(added)
}

#[tauri::command]
pub fn check_local_likes(svc: State<'_, AppServices>, track_keys: Vec<String>) -> Vec<bool> {
    track_keys
        .iter()
        .map(|k| svc.db.is_local_liked(k))
        .collect()
}

#[tauri::command]
pub async fn get_album_detail(
    svc: State<'_, AppServices>,
    provider: MetadataProviderId,
    id: String,
) -> Result<AlbumDetail, String> {
    match provider {
        MetadataProviderId::Spotify => svc.spotify.get_album(&id).await,
        MetadataProviderId::Ytmusic => svc.ytmusic.get_album(&id).await,
        MetadataProviderId::Local => Err("Álbum local no soportado por ID".to_string()),
    }
}

#[tauri::command]
pub async fn get_artist_detail(
    svc: State<'_, AppServices>,
    provider: MetadataProviderId,
    id: String,
) -> Result<ArtistDetail, String> {
    let trimmed = id.trim().to_string();
    if trimmed.is_empty() {
        return Err("Artista no especificado".to_string());
    }
    let settings = svc.db.load_app_settings();

    if provider == MetadataProviderId::Spotify && settings.spotify_logged_in && !settings.offline_mode {
        if let Ok(detail) = svc.spotify.get_artist(&trimmed).await {
            return Ok(detail);
        }
    }

    if provider == MetadataProviderId::Ytmusic && trimmed.starts_with("UC") {
        return svc.ytmusic.get_artist(&trimmed).await;
    }

    // Resolve artist name locally (from cached/liked/history tracks) or via public Spotify embed HTML
    let mut artist_query: Option<String> = svc
        .db
        .list_known_tracks_map()
        .into_values()
        .find_map(|tr| {
            tr.artists
                .into_iter()
                .find(|a| a.id == trimmed || a.name.eq_ignore_ascii_case(&trimmed))
                .map(|a| a.name)
        });

    if artist_query.is_none() && provider == MetadataProviderId::Spotify {
        let clean_id = trimmed.strip_prefix("spotify:artist:").unwrap_or(&trimmed);
        let embed_url = format!("https://open.spotify.com/embed/artist/{clean_id}");
        if let Ok(resp) = svc
            .http
            .get(&embed_url)
            .header(
                "User-Agent",
                "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36",
            )
            .send()
            .await
        {
            if let Ok(html) = resp.text().await {
                if let Some(start) = html.find("<title>") {
                    if let Some(end) = html[start + 7..].find("</title>") {
                        let raw_title = html[start + 7..start + 7 + end].trim();
                        let cleaned = raw_title
                            .split(" | ")
                            .next()
                            .unwrap_or(raw_title)
                            .split(" - ")
                            .next()
                            .unwrap_or(raw_title)
                            .trim();
                        if !cleaned.is_empty() && !cleaned.eq_ignore_ascii_case("Spotify") {
                            artist_query = Some(cleaned.to_string());
                        }
                    }
                }
            }
        }
    }

    let query = artist_query.unwrap_or(trimmed);
    svc.ytmusic.get_artist(&query).await
}

#[tauri::command]
pub async fn get_player_state(svc: State<'_, AppServices>) -> Result<PlayerStateSnapshot, String> {
    Ok(svc.player.snapshot().await)
}

#[tauri::command]
pub async fn play_context(
    svc: State<'_, AppServices>,
    tracks: Vec<Track>,
    start_index: usize,
    context_label: Option<String>,
    context_uri: Option<String>,
    force_shuffle: Option<ShuffleMode>,
) -> Result<PlayerStateSnapshot, String> {
    svc.player
        .play_context(tracks, start_index, context_label, context_uri, force_shuffle)
        .await
}

#[tauri::command]
pub async fn add_to_queue(
    svc: State<'_, AppServices>,
    tracks: Vec<Track>,
) -> Result<PlayerStateSnapshot, String> {
    Ok(svc.player.add_to_queue(tracks, None).await)
}

#[tauri::command]
pub async fn play_next(
    svc: State<'_, AppServices>,
    tracks: Vec<Track>,
) -> Result<PlayerStateSnapshot, String> {
    Ok(svc.player.play_next(tracks, None).await)
}

#[tauri::command]
pub async fn insert_into_queue(
    svc: State<'_, AppServices>,
    tracks: Vec<Track>,
    target_uid: Option<String>,
    after: bool,
) -> Result<PlayerStateSnapshot, String> {
    Ok(svc.player.insert_into_queue(tracks, target_uid, after).await)
}

#[tauri::command]
pub async fn reorder_queue(
    svc: State<'_, AppServices>,
    from_uid: String,
    target_uid: String,
    after: bool,
) -> Result<PlayerStateSnapshot, String> {
    Ok(svc.player.reorder_queue(&from_uid, &target_uid, after).await)
}

#[tauri::command]
pub async fn remove_from_queue(
    svc: State<'_, AppServices>,
    uid: String,
) -> Result<PlayerStateSnapshot, String> {
    Ok(svc.player.remove_from_queue(&uid).await)
}

#[tauri::command]
pub async fn undo_remove_recommendation(
    svc: State<'_, AppServices>,
) -> Result<PlayerStateSnapshot, String> {
    Ok(svc.player.undo_remove_recommendation().await)
}

#[tauri::command]
pub async fn clear_next_in_queue(
    svc: State<'_, AppServices>,
) -> Result<PlayerStateSnapshot, String> {
    Ok(svc.player.clear_next_in_queue().await)
}

#[tauri::command]
pub async fn jump_to_queue_item(
    svc: State<'_, AppServices>,
    uid: String,
) -> Result<PlayerStateSnapshot, String> {
    svc.player.jump_to_queue_item(&uid).await
}

#[tauri::command]
pub async fn toggle_play_pause(svc: State<'_, AppServices>) -> Result<PlayerStateSnapshot, String> {
    svc.player.toggle_play_pause().await
}

#[tauri::command]
pub async fn next_track(svc: State<'_, AppServices>) -> Result<PlayerStateSnapshot, String> {
    svc.player.next().await
}

#[tauri::command]
pub async fn previous_track(svc: State<'_, AppServices>) -> Result<PlayerStateSnapshot, String> {
    svc.player.previous().await
}

#[tauri::command]
pub async fn seek_track(
    svc: State<'_, AppServices>,
    position_ms: u64,
) -> Result<PlayerStateSnapshot, String> {
    svc.player.seek(position_ms).await
}

#[tauri::command]
pub async fn set_volume_fast(svc: State<'_, AppServices>, volume: u8) -> Result<u8, String> {
    svc.player.set_volume_fast(volume).await
}

#[tauri::command]
pub async fn save_playback_position(svc: State<'_, AppServices>) -> Result<(), String> {
    svc.player.save_playback_position().await;
    Ok(())
}

#[tauri::command]
pub async fn set_volume(
    svc: State<'_, AppServices>,
    volume: u8,
) -> Result<PlayerStateSnapshot, String> {
    svc.player.set_volume(volume).await
}

#[tauri::command]
pub async fn toggle_mute(svc: State<'_, AppServices>) -> Result<PlayerStateSnapshot, String> {
    svc.player.toggle_mute().await
}

#[tauri::command]
pub async fn cycle_shuffle(svc: State<'_, AppServices>) -> Result<PlayerStateSnapshot, String> {
    Ok(svc.player.cycle_shuffle().await)
}

#[tauri::command]
pub async fn set_shuffle_mode(
    svc: State<'_, AppServices>,
    mode: ShuffleMode,
) -> Result<PlayerStateSnapshot, String> {
    Ok(svc.player.set_shuffle_mode(mode).await)
}

#[tauri::command]
pub async fn cycle_repeat(svc: State<'_, AppServices>) -> Result<PlayerStateSnapshot, String> {
    Ok(svc.player.cycle_repeat().await)
}

#[tauri::command]
pub async fn set_sleep_timer(
    svc: State<'_, AppServices>,
    minutes: Option<u64>,
    after_current: bool,
) -> Result<(), String> {
    svc.player.set_sleep_timer(minutes, after_current).await;
    Ok(())
}

#[tauri::command]
pub async fn search_audio_alternatives(
    svc: State<'_, AppServices>,
    track: Track,
) -> Result<Vec<AudioMatchCandidate>, String> {
    svc.resolver.search_candidates(&track).await
}

#[tauri::command]
pub async fn pin_audio_source(
    svc: State<'_, AppServices>,
    track: Track,
    candidate: AudioMatchCandidate,
) -> Result<PlayerStateSnapshot, String> {
    let _ = svc.resolver.pin_match(&track, candidate)?;
    svc.player.reload_current_with_pinned(track).await
}

#[tauri::command]
pub async fn get_lyrics(
    svc: State<'_, AppServices>,
    track: Track,
) -> Result<LyricsData, String> {
    fetch_lyrics(&svc.db, &svc.http, &track).await
}

#[tauri::command]
pub async fn translate_lyrics(
    svc: State<'_, AppServices>,
    track: Track,
    target_lang: String,
    lines: Vec<String>,
) -> Result<LyricsTranslation, String> {
    translate_lyrics_lines(&svc.db, &svc.http, &track, &target_lang, &lines).await
}

#[tauri::command]
pub async fn download_tracks(
    app: AppHandle,
    svc: State<'_, AppServices>,
    tracks: Vec<Track>,
) -> Result<(), String> {
    svc.downloads.enqueue_many(app, tracks).await;
    Ok(())
}

#[tauri::command]
pub fn list_downloads(svc: State<'_, AppServices>) -> Vec<DownloadEntry> {
    svc.db.list_downloads()
}

#[tauri::command]
pub fn delete_download(svc: State<'_, AppServices>, track_key: String) -> Result<(), String> {
    svc.db.delete_download(&track_key)
}

#[tauri::command]
pub async fn toggle_collection_sync(
    app: AppHandle,
    svc: State<'_, AppServices>,
    collection_key: String,
    synced: bool,
    tracks: Vec<Track>,
) -> Result<Vec<String>, String> {
    svc.db.set_collection_synced(&collection_key, synced)?;
    if synced && !tracks.is_empty() {
        svc.downloads.enqueue_many(app, tracks).await;
    }
    Ok(svc.db.list_synced_collections())
}

#[tauri::command]
pub fn list_synced_collections(svc: State<'_, AppServices>) -> Vec<String> {
    svc.db.list_synced_collections()
}

fn scan_local_tracks_platform(db: &Database, dirs: &[String]) -> Result<Vec<Track>, String> {
    #[cfg(target_os = "android")]
    {
        let has_perm = crate::audio::android::has_local_audio_permission().unwrap_or(false);
        let has_saf = dirs.iter().any(|d| d.starts_with("content://"));
        if !has_perm && !has_saf {
            return Err(
                "Permiso de audio requerido en Android para escanear tu música local.".to_string(),
            );
        }
        let tracks = crate::audio::android::scan_android_local_audio(dirs)?;
        db.replace_local_tracks(&tracks)?;
        Ok(db.list_local_tracks())
    }
    #[cfg(not(target_os = "android"))]
    {
        scan_local_audio_dirs(db, dirs)?;
        Ok(db.list_local_tracks())
    }
}

#[tauri::command]
pub async fn request_local_audio_permission() -> Result<bool, String> {
    #[cfg(target_os = "android")]
    {
        crate::audio::android::request_local_audio_permission().await
    }
    #[cfg(not(target_os = "android"))]
    {
        Ok(true)
    }
}

#[tauri::command]
pub async fn pick_local_music_dir(app: AppHandle) -> Result<Option<String>, String> {
    #[cfg(target_os = "android")]
    {
        let _ = app;
        crate::audio::android::pick_local_music_folder().await
    }
    #[cfg(not(target_os = "android"))]
    {
        use tauri_plugin_dialog::DialogExt;
        let (tx, rx) = tokio::sync::oneshot::channel();
        app.dialog().file().pick_folder(move |folder| {
            let path = folder.and_then(|fp| fp.into_path().ok()).map(|p| p.to_string_lossy().to_string());
            let _ = tx.send(path);
        });
        rx.await.map_err(|e| e.to_string())
    }
}

#[tauri::command]
pub async fn scan_local_files(
    app: AppHandle,
    svc: State<'_, AppServices>,
) -> Result<crate::db::LocalLibraryPayload, String> {
    #[cfg(target_os = "android")]
    {
        let settings = svc.db.load_app_settings();
        let has_saf = settings.local_music_dirs.iter().any(|d| d.starts_with("content://"));
        if !has_saf && !crate::audio::android::has_local_audio_permission().unwrap_or(false) {
            let granted = crate::audio::android::request_local_audio_permission().await?;
            if !granted {
                return Err("Permiso de audio denegado. Concédelo para escanear tus archivos FLAC/MP3/Opus.".to_string());
            }
        }
    }
    let settings = svc.db.load_app_settings();
    let db = svc.db.clone();
    let db_for_payload = svc.db.clone();
    let dirs = settings.local_music_dirs;
    let payload = tokio::task::spawn_blocking(move || {
        scan_local_tracks_platform(&db, &dirs)?;
        Ok::<_, String>(db_for_payload.list_local_library_payload())
    })
    .await
    .map_err(|e| e.to_string())??;
    crate::local_enrich::spawn_local_enrichment(
        app,
        svc.db.clone(),
        svc.http.clone(),
        svc.ytmusic.clone(),
    );
    Ok(payload)
}

#[tauri::command]
pub fn list_local_files(svc: State<'_, AppServices>) -> crate::db::LocalLibraryPayload {
    svc.db.list_local_library_payload()
}

#[tauri::command]
pub async fn update_yt_dlp() -> Result<String, String> {
    tokio::task::spawn_blocking(update_yt_dlp_binary)
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn start_jam_host(
    svc: State<'_, AppServices>,
    display_name: Option<String>,
) -> Result<JamState, String> {
    let st = svc.jam.start_host(display_name).await?;
    let snap = svc.player.snapshot().await;
    if let Some(code) = st.room_code.clone() {
        svc.jam
            .broadcast_host_state(crate::jam::JamSyncPayload {
                room_code: code,
                participants: st.participants.clone(),
                current_track: snap.current_track,
                playing: matches!(snap.status, crate::models::PlaybackStatus::Playing),
                position_ms: snap.position_ms,
                server_time_ms: crate::db::unix_now_ms(),
                next_in_queue: snap.next_in_queue,
                session_token: None,
            })
            .await;
    }
    Ok(st)
}

#[tauri::command]
pub async fn join_jam_room(
    svc: State<'_, AppServices>,
    server_url: String,
    room_code: String,
    display_name: Option<String>,
) -> Result<JamState, String> {
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
    let res = svc
        .jam
        .join_room(&server_url, &room_code, display_name, tx)
        .await?;
    let player = svc.player.clone();
    tauri::async_runtime::spawn(async move {
        while let Some(payload) = rx.recv().await {
            player.apply_guest_jam_sync(payload).await;
        }
    });
    Ok(res)
}

#[tauri::command]
pub async fn kick_jam_participant(
    svc: State<'_, AppServices>,
    participant_id: String,
) -> Result<JamState, String> {
    svc.jam.kick_participant(&participant_id).await
}

#[tauri::command]
pub async fn leave_jam(svc: State<'_, AppServices>) -> Result<JamState, String> {
    Ok(svc.jam.leave().await)
}

#[tauri::command]
pub async fn check_app_update(
    svc: State<'_, AppServices>,
) -> Result<crate::updater::UpdateInfo, String> {
    crate::updater::check_for_updates(&svc.http).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{ArtistRef, DownloadEntry};

    #[test]
    fn canonical_signature_matches_across_providers_and_diacritics() {
        let sp = Track {
            id: "sp_aire".to_string(),
            provider: MetadataProviderId::Spotify,
            title: "Aire soy".to_string(),
            artists: vec![ArtistRef {
                id: "a1".to_string(),
                name: "Miguel Bosé".to_string(),
            }],
            album: None,
            duration_ms: 210_000,
            cover_url: None,
            isrc: None,
            explicit: false,
            external_uri: None,
            local_path: None,
            local_folder: None,
            yt_video_id: None,
        };
        let yt = Track {
            id: "yt_aire".to_string(),
            provider: MetadataProviderId::Ytmusic,
            title: "Aire soy (Official Audio)".to_string(),
            artists: vec![ArtistRef {
                id: String::new(),
                name: "Miguel Bose".to_string(),
            }],
            album: None,
            duration_ms: 210_000,
            cover_url: None,
            isrc: None,
            explicit: false,
            external_uri: None,
            local_path: None,
            local_folder: None,
            yt_video_id: Some("yt_aire".to_string()),
        };
        assert_eq!(track_canonical_signature(&sp), "aire soy::miguel bose");
        assert_eq!(
            track_canonical_signature(&sp),
            track_canonical_signature(&yt)
        );
    }

    #[test]
    fn sign_out_preserves_liked_songs_downloads_and_preferences() {
        let base = std::env::temp_dir().join(format!(
            "spotmel_cmd_test_{}_{}",
            std::process::id(),
            crate::db::unix_now_ms()
        ));
        let _ = std::fs::remove_dir_all(&base);
        let dl_dir = base.join("downloads");
        let db = Database::open(&base, dl_dir).expect("open db");

        db.set_setting("spotify_sp_dc", "spdc_secret").unwrap();
        db.set_setting("spotify_access_token", "tok_secret").unwrap();
        db.set_setting("metadata_provider", "spotify").unwrap();
        db.set_setting("theme_style", "cyber").unwrap();
        db.set_setting("mp3_skin", "gameboy").unwrap();

        let sp_track = Track {
            id: "sp123".to_string(),
            provider: MetadataProviderId::Spotify,
            title: "Brillas".to_string(),
            artists: vec![ArtistRef {
                id: "a1".to_string(),
                name: "León Larregui".to_string(),
            }],
            album: None,
            duration_ms: 210_000,
            cover_url: None,
            isrc: None,
            explicit: false,
            external_uri: None,
            local_path: None,
            local_folder: None,
            yt_video_id: None,
        };
        let local_track = Track {
            id: "yt999".to_string(),
            provider: MetadataProviderId::Ytmusic,
            title: "Labios Rotos".to_string(),
            artists: vec![ArtistRef {
                id: "a2".to_string(),
                name: "Zoé".to_string(),
            }],
            album: None,
            duration_ms: 240_000,
            cover_url: None,
            isrc: None,
            explicit: false,
            external_uri: None,
            local_path: None,
            local_folder: None,
            yt_video_id: Some("yt999".to_string()),
        };

        db.set_setting(
            "spotify_liked_cache",
            &serde_json::to_string(&vec![sp_track.clone()]).unwrap(),
        )
        .unwrap();
        assert!(db.toggle_local_like(&local_track).unwrap());
        db.upsert_download(&DownloadEntry {
            track_key: sp_track.key(),
            provider: MetadataProviderId::Spotify,
            track_id: sp_track.id.clone(),
            title: sp_track.title.clone(),
            artist: "León Larregui".to_string(),
            album: None,
            cover_url: None,
            duration_ms: sp_track.duration_ms,
            file_path: "/tmp/brillas.m4a".to_string(),
            format: "m4a".to_string(),
            file_size: 1024,
            status: "completed".to_string(),
            progress: 1.0,
            created_at: 1,
        })
        .unwrap();

        let sp = SpotifyClient::new(db.clone(), reqwest::Client::new());
        sp.logout().unwrap();

        let settings = db.load_app_settings();
        assert!(!settings.spotify_logged_in);
        assert_eq!(settings.metadata_provider, MetadataProviderId::Ytmusic);
        assert_eq!(db.get_setting("theme_style").as_deref(), Some("cyber"));
        assert_eq!(db.get_setting("mp3_skin").as_deref(), Some("gameboy"));
        assert_eq!(db.list_downloads().len(), 1);

        let liked = collect_all_liked_tracks(&db);
        assert_eq!(liked.len(), 2);
        assert!(liked.iter().any(|t| t.id == "sp123"));
        assert!(liked.iter().any(|t| t.id == "yt999"));

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn canonical_signature_preserves_version_qualifiers_and_strips_upload_noise() {
        let mk = |id: &str, title: &str, artist: &str| Track {
            id: id.to_string(),
            provider: MetadataProviderId::Spotify,
            title: title.to_string(),
            artists: vec![ArtistRef {
                id: String::new(),
                name: artist.to_string(),
            }],
            album: None,
            duration_ms: 200_000,
            cover_url: None,
            isrc: None,
            explicit: false,
            external_uri: None,
            local_path: None,
            local_folder: None,
            yt_video_id: None,
        };
        let studio = mk("1", "Vía Láctea", "Zoé");
        let official_audio = mk("2", "Vía Láctea (Official Audio)", "Zoe");
        let unplugged = mk("3", "Vía Láctea (MTV Unplugged)", "Zoé");
        let live = mk("4", "Vía Láctea (Live 281111)", "Zoé");
        assert_eq!(
            track_canonical_signature(&studio),
            track_canonical_signature(&official_audio)
        );
        assert_ne!(
            track_canonical_signature(&studio),
            track_canonical_signature(&unplugged)
        );
        assert_ne!(
            track_canonical_signature(&studio),
            track_canonical_signature(&live)
        );
        assert!(strip_accents_lower("Rincón Yucateco").contains("rincon"));
    }

    #[test]
    fn newer_spotify_like_sits_above_older_local_only_like() {
        let base = std::env::temp_dir().join(format!(
            "spotmel_like_order_{}_{}",
            std::process::id(),
            crate::db::unix_now()
        ));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&base).unwrap();
        let db = Database::open(&base.join("db"), base.join("dl")).expect("open db");

        let old_local = Track {
            id: "local_mv".to_string(),
            provider: MetadataProviderId::Local,
            title: "La Media Vuelta".to_string(),
            artists: vec![ArtistRef {
                id: String::new(),
                name: "Ballroom Orchestra".to_string(),
            }],
            album: None,
            duration_ms: 180_000,
            cover_url: None,
            isrc: None,
            explicit: false,
            external_uri: None,
            local_path: None,
            local_folder: None,
            yt_video_id: None,
        };
        let new_sp = Track {
            id: "sp_ry".to_string(),
            provider: MetadataProviderId::Spotify,
            title: "Rincón Yucateco".to_string(),
            artists: vec![ArtistRef {
                id: String::new(),
                name: "Porter".to_string(),
            }],
            album: None,
            duration_ms: 210_000,
            cover_url: None,
            isrc: None,
            explicit: false,
            external_uri: None,
            local_path: None,
            local_folder: None,
            yt_video_id: None,
        };

        db.toggle_local_like(&old_local).unwrap();
        let head_ts = crate::db::unix_now() + 10;
        db.set_setting("spotify_liked_head_at", &head_ts.to_string()).unwrap();
        db.set_setting(
            "spotify_liked_cache",
            &serde_json::to_string(&vec![new_sp]).unwrap(),
        )
        .unwrap();

        let liked = collect_all_liked_tracks(&db);
        assert_eq!(liked[0].id, "sp_ry");
        assert_eq!(liked[1].id, "local_mv");

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn upgrade_with_missing_spotify_head_at_keeps_spotify_list_first() {
        let base = std::env::temp_dir().join(format!(
            "spotmel_liked_upgrade_{}_{}",
            std::process::id(),
            crate::db::unix_now_ms()
        ));
        let _ = std::fs::remove_dir_all(&base);
        let db = Database::open(&base.join("db"), base.join("dl")).unwrap();
        let old_local = Track {
            id: "local_old".to_string(),
            provider: MetadataProviderId::Local,
            title: "Local Old".to_string(),
            artists: vec![ArtistRef { id: String::new(), name: "A".to_string() }],
            album: None,
            duration_ms: 180_000,
            cover_url: None,
            isrc: None,
            explicit: false,
            external_uri: None,
            local_path: Some("/music/old.mp3".to_string()),
            local_folder: None,
            yt_video_id: None,
        };
        let sp_top = Track {
            id: "sp_top".to_string(),
            provider: MetadataProviderId::Spotify,
            title: "Spotify Top".to_string(),
            artists: vec![ArtistRef { id: String::new(), name: "B".to_string() }],
            album: None,
            duration_ms: 200_000,
            cover_url: None,
            isrc: None,
            explicit: false,
            external_uri: None,
            local_path: None,
            local_folder: None,
            yt_video_id: None,
        };
        db.toggle_local_like(&old_local).unwrap();
        db.set_setting(
            "spotify_liked_cache",
            &serde_json::to_string(&vec![sp_top]).unwrap(),
        )
        .unwrap();

        let liked = collect_all_liked_tracks(&db);
        assert_eq!(liked[0].id, "sp_top");
        assert_eq!(liked[1].id, "local_old");

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn parses_shared_spotify_and_ytmusic_urls() {
        assert_eq!(
            parse_external_music_url(
                "https://open.spotify.com/track/4tcLxWZs2YYmggQRWGsYTZ?si=bB6pk_FRQMass9b6QJKDbg&utm_source=whatsapp&sci=spotify%3Acard-config%3AXom3cpI5bCfwtncWP6cft"
            ),
            Some(ParsedExternalUrl {
                provider: MetadataProviderId::Spotify,
                kind: "track".to_string(),
                id: "4tcLxWZs2YYmggQRWGsYTZ".to_string(),
            })
        );
        assert_eq!(
            parse_external_music_url("https://open.spotify.com/intl-es/album/12345AbCdE?si=abc"),
            Some(ParsedExternalUrl {
                provider: MetadataProviderId::Spotify,
                kind: "album".to_string(),
                id: "12345AbCdE".to_string(),
            })
        );
        assert_eq!(
            parse_external_music_url("spotify:playlist:37i9dQZF1DXcBWIGoYBM5M"),
            Some(ParsedExternalUrl {
                provider: MetadataProviderId::Spotify,
                kind: "playlist".to_string(),
                id: "37i9dQZF1DXcBWIGoYBM5M".to_string(),
            })
        );
        assert_eq!(
            parse_external_music_url("https://music.youtube.com/watch?v=dQw4w9WgXcQ&si=xyz"),
            Some(ParsedExternalUrl {
                provider: MetadataProviderId::Ytmusic,
                kind: "track".to_string(),
                id: "dQw4w9WgXcQ".to_string(),
            })
        );
        assert_eq!(
            parse_external_music_url("https://open.spotify.com/search/Porter%20Garage"),
            Some(ParsedExternalUrl {
                provider: MetadataProviderId::Spotify,
                kind: "search".to_string(),
                id: "Porter Garage".to_string(),
            })
        );
        assert_eq!(
            parse_external_music_url("spotmel://track/spotify/4tcLxWZs2YYmggQRWGsYTZ"),
            Some(ParsedExternalUrl {
                provider: MetadataProviderId::Spotify,
                kind: "track".to_string(),
                id: "4tcLxWZs2YYmggQRWGsYTZ".to_string(),
            })
        );
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct ParsedExternalUrl {
    provider: MetadataProviderId,
    kind: String,
    id: String,
}

fn clean_media_id(raw: &str) -> String {
    raw.split(&['?', '#', '&', '/'][..])
        .next()
        .unwrap_or("")
        .trim()
        .to_string()
}

fn parse_external_music_url(raw: &str) -> Option<ParsedExternalUrl> {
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

fn is_valid_spotify_id(raw: &str) -> bool {
    let s = raw.trim();
    !s.is_empty() && s.len() <= 64 && s.bytes().all(|b| b.is_ascii_alphanumeric())
}

fn validate_open_spotify_url(raw: &str) -> Option<String> {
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

fn backup_device_label() -> String {
    #[cfg(target_os = "android")]
    {
        "Android".to_string()
    }
    #[cfg(not(target_os = "android"))]
    {
        std::fs::read_to_string("/etc/hostname")
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| std::env::consts::OS.to_string())
    }
}

#[tauri::command]
pub async fn get_google_sync_status(
    svc: State<'_, AppServices>,
    check_remote: bool,
) -> Result<crate::models::GoogleSyncStatus, String> {
    Ok(svc.google_drive.get_status(check_remote).await)
}

#[tauri::command]
pub async fn start_google_login(
    app: AppHandle,
    svc: State<'_, AppServices>,
) -> Result<Option<crate::models::GoogleSyncStatus>, String> {
    #[cfg(target_os = "android")]
    {
        let _ = (app, svc);
        crate::audio::android::start_google_auth(false)?;
        Ok(None)
    }

    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    {
        use tauri_plugin_opener::OpenerExt;
        let (auth_url, verifier, state) = svc.google_drive.start_desktop_oauth()?;
        let gd = svc.google_drive.clone();
        let wait_handle = tokio::spawn(async move { gd.wait_for_desktop_callback(&state).await });
        tokio::task::yield_now().await;

        if let Err(e) = app.opener().open_url(&auth_url, None::<&str>) {
            wait_handle.abort();
            return Err(format!("No se pudo abrir el navegador para Google: {e}"));
        }

        let code = wait_handle
            .await
            .map_err(|e| format!("Tarea OAuth de Google interrumpida: {e}"))??;
        let status = svc
            .google_drive
            .exchange_desktop_code(&code, &verifier)
            .await?;
        let _ = app.emit("google-sync-updated", &status);
        Ok(Some(status))
    }

    #[cfg(target_os = "ios")]
    {
        let _ = (app, svc);
        Err("Google Drive aún no está disponible en iOS.".to_string())
    }
}

#[tauri::command]
pub async fn complete_google_token(
    app: AppHandle,
    svc: State<'_, AppServices>,
    access_token: String,
) -> Result<crate::models::GoogleSyncStatus, String> {
    let status = svc
        .google_drive
        .complete_android_access_token(&access_token)
        .await?;
    let _ = app.emit("google-sync-updated", &status);
    Ok(status)
}

#[tauri::command]
pub fn logout_google(app: AppHandle, svc: State<'_, AppServices>) -> Result<(), String> {
    svc.google_drive.logout()?;
    let status = svc.google_drive.read_cached_status();
    let _ = app.emit("google-sync-updated", &status);
    Ok(())
}

#[tauri::command]
pub async fn backup_to_google_drive(
    app: AppHandle,
    svc: State<'_, AppServices>,
) -> Result<crate::models::GoogleSyncStatus, String> {
    let payload = svc.db.export_cloud_backup(&backup_device_label())?;
    let status = svc.google_drive.upload_backup(&payload).await?;
    let _ = app.emit("google-sync-updated", &status);
    Ok(status)
}

#[tauri::command]
pub async fn restore_from_google_drive(
    app: AppHandle,
    svc: State<'_, AppServices>,
) -> Result<crate::models::BackupImportSummary, String> {
    let (payload, _modified) = svc.google_drive.download_backup().await?;
    let summary = svc.db.import_cloud_backup(&payload)?;
    let _ = svc
        .db
        .set_setting("google_last_sync_at", &crate::db::unix_now().to_string());
    let status = svc.google_drive.read_cached_status();
    let _ = app.emit("likes-updated", ());
    let _ = app.emit("cloud-backup-restored", &summary);
    let _ = app.emit("google-sync-updated", &status);
    Ok(summary)
}

#[cfg(test)]
mod security_tests {
    use super::*;

    #[test]
    fn validate_open_spotify_url_blocks_spoofed_schemes_and_hosts() {
        assert!(validate_open_spotify_url("https://open.spotify.com/track/4uLU6hMCjMI75M1A2tKUQC").is_some());
        assert!(validate_open_spotify_url("http://open.spotify.com/track/abc").is_none());
        assert!(validate_open_spotify_url("file:///etc/passwd?open.spotify.com/").is_none());
        assert!(validate_open_spotify_url("https://evil.example/?u=open.spotify.com/track/1").is_none());
        assert!(validate_open_spotify_url("https://user@open.spotify.com/track/1").is_none());
        assert!(validate_open_spotify_url("https://open.spotify.com:8443/track/1").is_none());
        assert!(is_valid_spotify_id("4uLU6hMCjMI75M1A2tKUQC"));
        assert!(!is_valid_spotify_id("../evil?x=1"));
    }
}
