use crate::db::Database;
use crate::downloads::{scan_local_audio_dirs, DownloadManager};
use crate::jam::JamCoordinator;
use crate::lyrics::fetch_lyrics;
use crate::models::{
    AlbumDetail, AppSettings, ArtistDetail, AudioMatchCandidate, BrowseCard, BrowseSection,
    DownloadEntry, JamState, LyricsData, MetadataProviderId, PlayerStateSnapshot, PlaylistDetail,
    PlaylistSummary, ProfileStats, SearchResult, ShuffleMode, SpotifyUserProfile, Track,
};
use std::collections::HashSet;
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
    pub resolver: AudioResolver,
    pub downloads: DownloadManager,
    pub jam: JamCoordinator,
    pub player: PlayerCoordinator,
}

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
        let _ = scan_local_audio_dirs(&svc.db, &dirs);
    }
    if let Some(v) = offline_mode {
        svc.db
            .set_setting("offline_mode", if v { "true" } else { "false" })?;
    }
    if let Some(v) = auto_download_liked {
        svc.db
            .set_setting("auto_download_liked", if v { "true" } else { "false" })?;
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
            .set_setting("crossfade_secs", &v.min(6).to_string())?;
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
    svc: State<'_, AppServices>,
    sp_dc: String,
) -> Result<SpotifyUserProfile, String> {
    svc.spotify.login_with_sp_dc(&sp_dc).await
}

#[tauri::command]
pub async fn complete_spotify_callback(
    svc: State<'_, AppServices>,
    code: String,
) -> Result<SpotifyUserProfile, String> {
    svc.spotify.exchange_code(&code).await
}

#[tauri::command]
pub fn logout_spotify(svc: State<'_, AppServices>) -> Result<(), String> {
    #[cfg(target_os = "android")]
    {
        let _ = crate::audio::android::clear_spotify_cookies();
    }
    svc.spotify.logout()
}

fn collect_all_liked_tracks(db: &Database) -> Vec<Track> {
    let mut all = db.list_local_likes();
    let cached: Vec<Track> = db
        .get_setting("spotify_liked_cache")
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default();
    let mut seen: HashSet<String> = all.iter().map(|t| t.key()).collect();
    for t in cached {
        if seen.insert(t.key()) {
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
            let q = query.to_lowercase();
            let tracks = svc
                .db
                .list_local_tracks()
                .into_iter()
                .filter(|t| {
                    t.title.to_lowercase().contains(&q)
                        || t.artists_display().to_lowercase().contains(&q)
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
    let mut all = svc.db.list_local_playlists();
    let settings = svc.db.load_app_settings();
    if provider == MetadataProviderId::Spotify && settings.spotify_logged_in {
        let cached: Vec<PlaylistSummary> = svc
            .db
            .get_setting("spotify_playlists_cache")
            .and_then(|raw| serde_json::from_str(&raw).ok())
            .unwrap_or_default();

        if settings.offline_mode {
            all.extend(cached);
            return Ok(all);
        }

        if !cached.is_empty() {
            all.extend(cached);
            let db = svc.db.clone();
            let spotify = svc.spotify.clone();
            tokio::spawn(async move {
                if let Ok(sp) = spotify.get_user_playlists().await {
                    if !sp.is_empty() {
                        if let Ok(raw) = serde_json::to_string(&sp) {
                            let _ = db.set_setting("spotify_playlists_cache", &raw);
                        }
                        let mut merged = db.list_local_playlists();
                        merged.extend(sp);
                        let _ = app.emit("playlists-updated", merged);
                    }
                }
            });
            return Ok(all);
        }

        if let Ok(sp) = svc.spotify.get_user_playlists().await {
            if !sp.is_empty() {
                if let Ok(raw) = serde_json::to_string(&sp) {
                    let _ = svc.db.set_setting("spotify_playlists_cache", &raw);
                }
                all.extend(sp);
                return Ok(all);
            }
        }
    }
    Ok(all)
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
    svc: State<'_, AppServices>,
    name: String,
    tracks: Vec<Track>,
    use_spotify: bool,
) -> Result<PlaylistDetail, String> {
    let settings = svc.db.load_app_settings();
    if use_spotify && settings.spotify_logged_in {
        let mut ids = Vec::with_capacity(tracks.len());
        for t in tracks {
            if t.provider == MetadataProviderId::Spotify {
                ids.push(t.id);
            } else if let Some(resolved) = svc.spotify.resolve_track_for_library(&t).await {
                ids.push(resolved.id);
            }
        }
        svc.spotify.create_playlist(&name, ids).await
    } else {
        svc.db.create_local_playlist(&name, tracks)
    }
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
            svc.db
                .add_tracks_to_local_playlist(&playlist_id, tracks.clone())?;
        }
        MetadataProviderId::Spotify => {
            let ids = tracks.iter().map(|t| t.id.clone()).collect();
            svc.spotify.add_tracks_to_playlist(&playlist_id, ids).await?;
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
pub fn delete_local_playlist(svc: State<'_, AppServices>, id: String) -> Result<(), String> {
    svc.db.delete_local_playlist(&id)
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
                    // Guard against partial 50-track truncation overwriting a full library
                    if !sp.is_empty() && (sp.len() >= cached_len || sp.len() > 60 || cached_len <= 60) {
                        if let Ok(raw) = serde_json::to_string(&sp) {
                            let _ = db.set_setting("spotify_liked_cache", &raw);
                        }
                        let merged = collect_all_liked_tracks(&db);
                        let _ = app.emit("liked-tracks-updated", merged);
                    }
                }
            });
            return Ok(merged_local);
        }

        if let Ok(sp) = svc.spotify.get_all_liked_tracks().await {
            if !sp.is_empty() {
                if let Ok(raw) = serde_json::to_string(&sp) {
                    let _ = svc.db.set_setting("spotify_liked_cache", &raw);
                }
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
    let settings = svc.db.load_app_settings();
    let key = track.key();
    let in_local = svc.db.is_local_liked(&key);
    let mut cached: Vec<Track> = svc
        .db
        .get_setting("spotify_liked_cache")
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default();
    let in_spotify_cache = cached.iter().any(|t| t.key() == key);
    let was_liked = in_local || in_spotify_cache;
    let liked_now = !was_liked;

    if liked_now && !in_local {
        let _ = svc.db.toggle_local_like(&track)?;
    } else if !liked_now && in_local {
        let _ = svc.db.toggle_local_like(&track)?;
    }

    // Always keep spotify_liked_cache consistent on unlike even when signed out or offline
    if !liked_now && in_spotify_cache {
        cached.retain(|t| t.key() != key);
        if let Ok(raw) = serde_json::to_string(&cached) {
            let _ = svc.db.set_setting("spotify_liked_cache", &raw);
        }
    }

    if settings.spotify_logged_in && !settings.offline_mode {
        let remote_track = if track.provider == MetadataProviderId::Spotify {
            Some(track.clone())
        } else {
            svc.spotify.resolve_track_for_library(&track).await
        };

        if let Some(sp_track) = remote_track {
            if let Err(e) = svc.spotify.set_track_liked(&sp_track.id, liked_now).await {
                eprintln!("Spotify sync like failed: {e}");
                let _ = app.emit(
                    "spotify-sync-warning",
                    format!("Guardado localmente, pero Spotify no sincronizó el Me gusta: {e}"),
                );
            }
            let sp_key = sp_track.key();
            if liked_now {
                if !cached.iter().any(|t| t.key() == sp_key) {
                    cached.insert(0, sp_track);
                }
            } else {
                cached.retain(|t| t.key() != key && t.key() != sp_key);
            }
            if let Ok(raw) = serde_json::to_string(&cached) {
                let _ = svc.db.set_setting("spotify_liked_cache", &raw);
            }
        }
    }
    if liked_now {
        auto_download_if_needed(&app, &svc.db, &svc.downloads, Some("liked"), track);
    }
    let _ = app.emit("likes-updated", ());
    Ok(liked_now)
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
    match provider {
        MetadataProviderId::Spotify => svc.spotify.get_artist(&id).await,
        MetadataProviderId::Ytmusic => svc.ytmusic.get_artist(&id).await,
        MetadataProviderId::Local => Err("Artista local no soportado por ID".to_string()),
    }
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

#[tauri::command]
pub fn scan_local_files(svc: State<'_, AppServices>) -> Result<Vec<Track>, String> {
    let settings = svc.db.load_app_settings();
    scan_local_audio_dirs(&svc.db, &settings.local_music_dirs)
}

#[tauri::command]
pub fn list_local_files(svc: State<'_, AppServices>) -> Vec<Track> {
    svc.db.list_local_tracks()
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
