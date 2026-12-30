use super::auth::{
    append_cached_spotify_playlist, spawn_spotify_hydration, spawn_ytmusic_hydration,
    upsert_cached_spotify_playlist,
};
use super::{AppServices, SPOTIFY_BOOT_HYDRATED, YTMUSIC_BOOT_HYDRATED};
use crate::db::Database;
use crate::models::{
    AlbumDetail, ArtistDetail, BrowseCard, BrowseSection, MetadataProviderId, PlaylistDetail,
    PlaylistSummary, SearchResult, Track,
};
use crate::providers::spotify::SpotifyClient;
use crate::providers::ytmusic::YtMusicClient;
use crate::state::auto_download_if_needed;
use std::collections::HashSet;
use std::sync::atomic::Ordering;
use tauri::{AppHandle, Emitter, State};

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

pub(crate) fn track_canonical_signature(t: &Track) -> String {
    let title = normalize_sig_text(&t.title);
    let artist = normalize_sig_text(t.primary_artist());
    format!("{title}::{artist}")
}

pub(super) fn collect_all_library_playlists(db: &Database) -> Vec<PlaylistSummary> {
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

pub(super) fn collect_all_liked_tracks(db: &Database) -> Vec<Track> {
    let local_likes = db.list_local_likes_with_ts();
    let cached = db.cached_spotify_liked_tracks();
    let stored_head_at: i64 = db
        .get_setting("spotify_liked_head_at")
        .and_then(|s| s.parse::<i64>().ok())
        .unwrap_or(0);

    let mut cached_keys: HashSet<String> = HashSet::with_capacity(cached.len());
    let mut cached_sigs: HashSet<String> = HashSet::with_capacity(cached.len());
    for t in cached.iter() {
        cached_keys.insert(t.key());
        cached_sigs.insert(track_canonical_signature(t));
    }

    // On Drive-restored installs without a Spotify login, `spotify_liked_head_at` can be missing
    // even though the Spotify head track itself is present in `liked_local` with its original
    // `liked_at` timestamp. Derive the baseline from that track so newly liked songs sit at the top,
    // while legacy v1.0.18 upgrades (without the head track in `liked_local`) keep Spotify first.
    let spotify_head_at: i64 = if stored_head_at > 0 {
        stored_head_at
    } else if let Some(head) = cached.first() {
        let head_key = head.key();
        let head_sig = track_canonical_signature(head);
        local_likes
            .iter()
            .find(|(t, _)| t.key() == head_key || track_canonical_signature(t) == head_sig)
            .map(|(_, ts)| *ts)
            .unwrap_or(0)
    } else {
        0
    };

    let mut all = Vec::with_capacity(local_likes.len() + cached.len());
    let mut seen_keys: HashSet<String> = HashSet::new();
    let mut seen_sigs: HashSet<String> = HashSet::new();
    let mut older_local: Vec<Track> = Vec::new();

    // Only place local-only likes liked *after* the latest Spotify like ahead of Spotify's list;
    // older local-only likes sit below so newly liked Spotify tracks always appear at the top.
    // On upgrades from v1.0.18 where spotify_liked_cache exists but neither spotify_liked_head_at
    // nor the head track timestamp exist, keep Spotify's cached list first until the next sync.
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

    for t in cached.iter() {
        let k = t.key();
        let sig = track_canonical_signature(t);
        if seen_keys.insert(k) {
            seen_sigs.insert(sig);
            all.push(t.clone());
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
    let mut fell_back_from_spotify = false;
    if !offline && provider == MetadataProviderId::Spotify {
        if db.load_app_settings().spotify_logged_in {
            if let Ok(sp_sections) = spotify.get_browse_home().await {
                if !sp_sections.is_empty() {
                    return Ok(sp_sections);
                }
            }
        }
        // When Spotify is logged out (e.g. Drive-only install) or browse home fails,
        // fall through to SpotMel's local + YouTube Music feed instead of leaving Home blank.
        fell_back_from_spotify = true;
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

        if provider == MetadataProviderId::Ytmusic || fell_back_from_spotify {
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
    svc.providers.search(provider, &query).await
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
            let providers = svc.providers.clone();
            let app_bg = app.clone();
            tokio::spawn(async move {
                if let Ok(sp) = providers
                    .get_user_playlists(MetadataProviderId::Spotify)
                    .await
                {
                    if !sp.is_empty() {
                        if let Ok(raw) = serde_json::to_string(&sp) {
                            let _ = db.set_setting("spotify_playlists_cache", &raw);
                        }
                        let _ = app_bg.emit("playlists-updated", collect_all_library_playlists(&db));
                    }
                }
            });
        } else if let Ok(sp) = svc
            .providers
            .get_user_playlists(MetadataProviderId::Spotify)
            .await
        {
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
            let providers = svc.providers.clone();
            let app_bg = app.clone();
            tokio::spawn(async move {
                if let Ok(yt_pls) = providers
                    .get_user_playlists(MetadataProviderId::Ytmusic)
                    .await
                {
                    if !yt_pls.is_empty() {
                        if let Ok(raw) = serde_json::to_string(&yt_pls) {
                            let _ = db.set_setting("ytmusic_playlists_cache", &raw);
                        }
                        let _ = app_bg.emit("playlists-updated", collect_all_library_playlists(&db));
                    }
                }
            });
        } else if let Ok(yt_pls) = svc
            .providers
            .get_user_playlists(MetadataProviderId::Ytmusic)
            .await
        {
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
        return svc.providers.get_playlist(provider, &id).await;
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
        let providers = svc.providers.clone();
        let id_bg = id.clone();
        let cache_key_bg = cache_key.clone();
        tokio::spawn(async move {
            if let Ok(detail) = providers.get_playlist(provider, &id_bg).await {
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

    match svc.providers.get_playlist(provider, &id).await {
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

pub(crate) fn filter_out_pending_spotify_unlikes(db: &Database, tracks: Vec<Track>) -> Vec<Track> {
    let (unlike_keys, unlike_sigs) = db.pending_spotify_unlike_keys_and_sigs();
    if unlike_keys.is_empty() && unlike_sigs.is_empty() {
        return tracks;
    }
    tracks
        .into_iter()
        .filter(|t| {
            let k = t.key();
            if unlike_keys.contains(&k) {
                return false;
            }
            let sig = track_canonical_signature(t);
            !(!sig.starts_with("::") && unlike_sigs.contains(&sig))
        })
        .collect()
}

pub(super) async fn flush_pending_spotify_sync(
    app: &AppHandle,
    db: &Database,
    spotify: &SpotifyClient,
) -> usize {
    let _guard = super::PENDING_SPOTIFY_SYNC_LOCK.lock().await;
    let settings = db.load_app_settings();
    if !settings.spotify_logged_in || settings.offline_mode {
        return 0;
    }
    let pending = db.list_pending_spotify_sync();
    if pending.is_empty() {
        return 0;
    }

    let cached_arc = db.cached_spotify_liked_tracks();
    let mut cache_vec: Option<Vec<Track>> = None;
    let mut applied = 0usize;

    for (track, desired_liked, _updated_at) in pending {
        let key = track.key();
        let sig = track_canonical_signature(&track);
        let valid_sig = !sig.is_empty() && !sig.starts_with("::");

        if desired_liked && track.provider == MetadataProviderId::Local {
            let _ = db.remove_pending_spotify_sync(&key);
            continue;
        }

        let resolved = if track.provider == MetadataProviderId::Spotify {
            Ok(Some(track.clone()))
        } else if !desired_liked {
            let from_cache = cache_vec
                .as_deref()
                .unwrap_or(cached_arc.as_slice())
                .iter()
                .find(|t| t.key() == key || (valid_sig && track_canonical_signature(t) == sig))
                .cloned();
            if let Some(sp) = from_cache {
                Ok(Some(sp))
            } else if track.provider == MetadataProviderId::Local {
                Ok(None)
            } else {
                spotify.resolve_track_for_library_checked(&track).await
            }
        } else {
            spotify.resolve_track_for_library_checked(&track).await
        };

        let sp_track = match resolved {
            Ok(Some(t)) => t,
            Ok(None) => {
                // Track genuinely not found on Spotify catalog: keep local state and stop retrying.
                let _ = db.remove_pending_spotify_sync(&key);
                continue;
            }
            Err(e) => {
                eprintln!("[spotify_pending_sync] resolve failed for {key}: {e}");
                break;
            }
        };

        if let Err(e) = spotify.set_track_liked(&sp_track.id, desired_liked).await {
            eprintln!("[spotify_pending_sync] mutate failed for {key}: {e}");
            break;
        }

        let sp_key = sp_track.key();
        let sp_sig = track_canonical_signature(&sp_track);
        let valid_sp_sig = !sp_sig.is_empty() && !sp_sig.starts_with("::");
        let _ = db.remove_pending_spotify_sync(&key);
        if sp_key != key {
            let _ = db.remove_pending_spotify_sync(&sp_key);
        }

        let list = cache_vec.get_or_insert_with(|| cached_arc.as_ref().clone());
        if desired_liked {
            list.retain(|t| {
                t.key() != sp_key && (!valid_sp_sig || track_canonical_signature(t) != sp_sig)
            });
            list.insert(0, sp_track);
            let _ = db.set_setting("spotify_liked_head_at", &crate::db::unix_now().to_string());
        } else {
            list.retain(|t| {
                t.key() != key
                    && t.key() != sp_key
                    && (!valid_sp_sig || track_canonical_signature(t) != sp_sig)
                    && (!valid_sig || track_canonical_signature(t) != sig)
            });
        }
        applied += 1;
    }

    if let Some(updated_cache) = cache_vec {
        if let Ok(raw) = serde_json::to_string(&updated_cache) {
            let _ = db.set_setting("spotify_liked_cache", &raw);
        }
        let merged = collect_all_liked_tracks(db);
        let _ = app.emit("liked-tracks-updated", merged);
        let _ = app.emit("likes-updated", ());
    }
    applied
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
        let cached = svc.db.cached_spotify_liked_tracks();

        if !cached.is_empty() {
            let cached_len = cached.len();
            // Refresh silently in background without blocking startup
            let db = svc.db.clone();
            let spotify = svc.spotify.clone();
            tokio::spawn(async move {
                let _ = flush_pending_spotify_sync(&app, &db, &spotify).await;
                if let Ok(sp_raw) = spotify.get_all_liked_tracks().await {
                    let sp = filter_out_pending_spotify_unlikes(&db, sp_raw);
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

        let _ = flush_pending_spotify_sync(&app, &svc.db, &svc.spotify).await;
        if let Ok(sp_raw) = svc.spotify.get_all_liked_tracks().await {
            let sp = filter_out_pending_spotify_unlikes(&svc.db, sp_raw);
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
    let local_likes_ts = svc.db.list_local_likes_with_ts();
    let matching_local: Vec<Track> = local_likes_ts
        .iter()
        .map(|(t, _)| t)
        .filter(|t| t.key() == key || (!sig.starts_with("::") && track_canonical_signature(t) == sig))
        .cloned()
        .collect();
    let in_local = !matching_local.is_empty();
    let cached_arc = svc.db.cached_spotify_liked_tracks();
    let matched_sp_track = cached_arc
        .iter()
        .find(|t| t.key() == key || (!sig.starts_with("::") && track_canonical_signature(t) == sig))
        .cloned();
    let in_spotify_cache = matched_sp_track.is_some();
    let was_liked = in_local || in_spotify_cache;
    let liked_now = !was_liked;

    let now = crate::db::unix_now();
    if liked_now && !in_local {
        let _ = svc.db.toggle_local_like(&track)?;
        let _ = svc.db.clear_like_tombstone(&key, &sig);
        // Ensure a missing `spotify_liked_head_at` (e.g. after Google Drive restore without Spotify login)
        // never buries a brand-new local like at the bottom below the cached Spotify list.
        if !cached_arc.is_empty()
            && svc
                .db
                .get_setting("spotify_liked_head_at")
                .and_then(|s| s.parse::<i64>().ok())
                .unwrap_or(0)
                == 0
        {
            let head_ts = cached_arc
                .first()
                .and_then(|head| {
                    let hk = head.key();
                    let hsig = track_canonical_signature(head);
                    local_likes_ts
                        .iter()
                        .find(|(t, _)| t.key() == hk || track_canonical_signature(t) == hsig)
                        .map(|(_, ts)| *ts)
                })
                .unwrap_or_else(|| now.saturating_sub(1));
            let _ = svc
                .db
                .set_setting("spotify_liked_head_at", &head_ts.to_string());
        }
    } else if liked_now {
        let _ = svc.db.clear_like_tombstone(&key, &sig);
    } else if !liked_now {
        for lt in &matching_local {
            if svc.db.is_local_liked(&lt.key()) {
                let _ = svc.db.toggle_local_like(lt)?;
            }
            let _ = svc.db.remove_pending_spotify_sync(&lt.key());
        }
        let _ = svc
            .db
            .remove_local_likes_by_signature(&track.title, track.primary_artist());
        let _ = svc.db.record_like_tombstone(&key, &sig, now);
    }

    // Only clone & re-serialize `spotify_liked_cache` when we actually need to mutate it.
    let mut cached_mut: Option<Vec<Track>> = None;
    if !liked_now && in_spotify_cache {
        let mut next = cached_arc.as_ref().clone();
        next.retain(|t| t.key() != key && track_canonical_signature(t) != sig);
        if let Ok(raw) = serde_json::to_string(&next) {
            let _ = svc.db.set_setting("spotify_liked_cache", &raw);
        }
        cached_mut = Some(next);
    }

    if settings.spotify_logged_in && !settings.offline_mode {
        let remote_res: Result<Option<Track>, String> = if track.provider == MetadataProviderId::Spotify {
            Ok(Some(track.clone()))
        } else if let Some(sp) = matched_sp_track {
            Ok(Some(sp))
        } else {
            svc.spotify.resolve_track_for_library_checked(&track).await
        };

        match remote_res {
            Ok(Some(mut sp_track)) => {
                if sp_track.yt_video_id.is_none() && track.yt_video_id.is_some() {
                    sp_track.yt_video_id = track.yt_video_id.clone();
                }
                let sp_key = sp_track.key();
                if let Err(e) = svc.spotify.set_track_liked(&sp_track.id, liked_now).await {
                    eprintln!("Spotify sync like failed: {e}");
                    let _ = svc
                        .db
                        .upsert_pending_spotify_sync(&sp_track, liked_now, now);
                    if sp_key != key {
                        let _ = svc.db.remove_pending_spotify_sync(&key);
                    }
                    let _ = app.emit(
                        "spotify-sync-warning",
                        format!("Guardado localmente, pero Spotify no sincronizó el Me gusta: {e}"),
                    );
                } else {
                    let _ = svc.db.remove_pending_spotify_sync(&key);
                    if sp_key != key {
                        let _ = svc.db.remove_pending_spotify_sync(&sp_key);
                    }
                }
                let sp_sig = track_canonical_signature(&sp_track);
                let mut next = cached_mut.unwrap_or_else(|| cached_arc.as_ref().clone());
                if liked_now {
                    next.retain(|t| t.key() != sp_key && track_canonical_signature(t) != sp_sig);
                    next.insert(0, sp_track);
                    let _ = svc
                        .db
                        .set_setting("spotify_liked_head_at", &now.to_string());
                } else {
                    next.retain(|t| {
                        t.key() != key
                            && t.key() != sp_key
                            && track_canonical_signature(t) != sp_sig
                    });
                }
                if let Ok(raw) = serde_json::to_string(&next) {
                    let _ = svc.db.set_setting("spotify_liked_cache", &raw);
                }
            }
            Ok(None) => {
                let _ = svc.db.remove_pending_spotify_sync(&key);
            }
            Err(_) => {
                if track.provider != MetadataProviderId::Local {
                    let _ = svc.db.upsert_pending_spotify_sync(&track, liked_now, now);
                }
            }
        }
    } else if track.provider != MetadataProviderId::Local {
        // Queue for Spotify sync when restored on another device (or after logging back in).
        let _ = svc.db.upsert_pending_spotify_sync(&track, liked_now, now);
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
    svc.providers.get_album(provider, &id).await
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
        if let Ok(detail) = svc.providers.get_artist(provider, &trimmed).await {
            return Ok(detail);
        }
    }

    if provider == MetadataProviderId::Ytmusic && trimmed.starts_with("UC") {
        return svc.providers.get_artist(provider, &trimmed).await;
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
    svc.providers
        .get_artist(MetadataProviderId::Ytmusic, &query)
        .await
}
