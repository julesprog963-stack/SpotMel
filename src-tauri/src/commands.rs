use crate::db::Database;
use crate::downloads::{scan_local_audio_dirs, DownloadManager};
use crate::jam::JamCoordinator;
use crate::lyrics::fetch_lyrics;
use crate::models::{
    AlbumDetail, AppSettings, ArtistDetail, AudioMatchCandidate, BrowseSection, DownloadEntry,
    JamState, LyricsData, MetadataProviderId, PlayerStateSnapshot, PlaylistDetail,
    PlaylistSummary, SearchResult, ShuffleMode, SpotifyUserProfile, Track,
};
use crate::providers::spotify::SpotifyClient;
use crate::providers::ytmusic::YtMusicClient;
use crate::resolver::{update_yt_dlp_binary, AudioResolver};
use crate::state::{auto_download_if_needed, PlayerCoordinator};
use reqwest::Client;
use tauri::{AppHandle, Emitter, State};
use tauri_plugin_opener::OpenerExt;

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
        let normalized = if style == "pink" { "pink" } else { "blue" };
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
    let (auth_url, _verifier, state) = svc.spotify.build_pkce_session()?;

    #[cfg(target_os = "android")]
    {
        let _ = state;
        if crate::audio::android::open_external_url(&auth_url).is_err() {
            app.opener()
                .open_url(&auth_url, None::<&str>)
                .map_err(|e| format!("No se pudo abrir el navegador para Spotify: {e}"))?;
        }
        Ok(None)
    }

    #[cfg(not(target_os = "android"))]
    {
        app.opener()
            .open_url(&auth_url, None::<&str>)
            .map_err(|e| format!("No se pudo abrir el navegador para Spotify: {e}"))?;
        let code = svc.spotify.wait_for_desktop_callback(&state).await?;
        let profile = svc.spotify.exchange_code(&code).await?;
        Ok(Some(profile))
    }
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
    svc.spotify.logout()
}

#[tauri::command]
pub async fn get_home_feed(
    svc: State<'_, AppServices>,
    provider: MetadataProviderId,
) -> Result<Vec<BrowseSection>, String> {
    let settings = svc.db.load_app_settings();
    if settings.offline_mode {
        return Ok(vec![]);
    }
    match provider {
        MetadataProviderId::Spotify => svc.spotify.get_browse_home().await,
        MetadataProviderId::Ytmusic => svc.ytmusic.browse_home().await,
        MetadataProviderId::Local => Ok(vec![]),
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
    svc: State<'_, AppServices>,
    provider: MetadataProviderId,
) -> Result<Vec<PlaylistSummary>, String> {
    let mut all = svc.db.list_local_playlists();
    let settings = svc.db.load_app_settings();
    if provider == MetadataProviderId::Spotify && settings.spotify_logged_in && !settings.offline_mode
    {
        if let Ok(sp) = svc.spotify.get_user_playlists().await {
            all.extend(sp);
        }
    }
    Ok(all)
}

#[tauri::command]
pub async fn get_playlist_detail(
    svc: State<'_, AppServices>,
    provider: MetadataProviderId,
    id: String,
) -> Result<PlaylistDetail, String> {
    match provider {
        MetadataProviderId::Local => svc.db.get_local_playlist(&id),
        MetadataProviderId::Spotify => svc.spotify.get_playlist(&id).await,
        MetadataProviderId::Ytmusic => svc.ytmusic.get_playlist(&id).await,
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
    if use_spotify && settings.spotify_logged_in && tracks.iter().all(|t| t.provider == MetadataProviderId::Spotify) {
        let ids = tracks.into_iter().map(|t| t.id).collect();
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
    svc: State<'_, AppServices>,
    provider: MetadataProviderId,
) -> Result<Vec<Track>, String> {
    let settings = svc.db.load_app_settings();
    let mut local = svc.db.list_local_likes();
    if provider == MetadataProviderId::Spotify && settings.spotify_logged_in {
        if !settings.offline_mode {
            if let Ok(sp) = svc.spotify.get_all_liked_tracks().await {
                if let Ok(raw) = serde_json::to_string(&sp) {
                    let _ = svc.db.set_setting("spotify_liked_cache", &raw);
                }
                for t in sp {
                    if !local.iter().any(|l| l.key() == t.key()) {
                        local.push(t);
                    }
                }
                return Ok(local);
            }
        }
        if let Some(cached_raw) = svc.db.get_setting("spotify_liked_cache") {
            if let Ok(cached) = serde_json::from_str::<Vec<Track>>(&cached_raw) {
                for t in cached {
                    if !local.iter().any(|l| l.key() == t.key()) {
                        local.push(t);
                    }
                }
            }
        }
    }
    Ok(local)
}

#[tauri::command]
pub async fn toggle_like_track(
    app: AppHandle,
    svc: State<'_, AppServices>,
    track: Track,
) -> Result<bool, String> {
    let liked_now = svc.db.toggle_local_like(&track)?;
    let settings = svc.db.load_app_settings();
    if track.provider == MetadataProviderId::Spotify && settings.spotify_logged_in && !settings.offline_mode {
        let _ = svc.spotify.set_track_liked(&track.id, liked_now).await;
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
