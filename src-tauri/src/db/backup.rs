use super::{unix_now, Database};
use crate::models::Track;
use rusqlite::{params, OptionalExtension};

impl Database {
    pub fn export_cloud_backup(
        &self,
        device_name: &str,
    ) -> Result<crate::models::SpotMelBackupPayload, String> {
        use crate::models::{
            BackupLikedTombstone, BackupLikedTrack, BackupPendingSpotifySync, BackupPlayEvent,
            BackupPlayHistory, BackupPlaylistRecord, BackupProfile, BackupTrackMatch,
            BackupUsageEvent, SpotMelBackupPayload,
        };
        const PORTABLE_KEYS: &[&str] = &[
            "metadata_provider",
            "audio_quality",
            "auto_download_liked",
            "download_only_wifi",
            "shuffle_preference",
            "autoplay",
            "gapless",
            "crossfade_secs",
            "normalize_volume",
            "minimize_to_tray",
            "eq_preset",
            "eq_bands",
            "theme_style",
            "spotify_liked_head_at",
        ];
        const MAX_AVATAR_BYTES: usize = 512 * 1024;

        let now = unix_now();
        let local_user_name = self
            .get_setting("local_user_name")
            .filter(|s| !s.trim().is_empty())
            .or_else(|| {
                self.get_setting("spotify_user_name")
                    .filter(|s| !s.trim().is_empty() && s != "Usuario Spotify")
            })
            .or_else(|| {
                self.get_setting("ytmusic_user_name")
                    .filter(|s| !s.trim().is_empty() && s != "YouTube Music")
            });
        let local_user_bio = self.get_setting("local_user_bio");
        let local_user_avatar = self
            .get_setting("local_user_avatar")
            .filter(|a| !a.trim().is_empty() && a.len() <= MAX_AVATAR_BYTES)
            .or_else(|| {
                self.get_setting("spotify_user_image")
                    .filter(|a| !a.trim().is_empty() && a.len() <= MAX_AVATAR_BYTES)
            })
            .or_else(|| {
                self.get_setting("ytmusic_user_image")
                    .filter(|a| !a.trim().is_empty() && a.len() <= MAX_AVATAR_BYTES)
            });
        let profile_updated_at = self
            .get_setting("local_profile_updated_at")
            .and_then(|s| s.parse::<i64>().ok())
            .unwrap_or(0);

        let cached_spotify_playlist_summaries: Vec<crate::models::PlaylistSummary> = self
            .get_setting("spotify_playlists_cache")
            .and_then(|raw| serde_json::from_str(&raw).ok())
            .unwrap_or_default();
        let cached_ytmusic_playlist_summaries: Vec<crate::models::PlaylistSummary> = self
            .get_setting("ytmusic_playlists_cache")
            .and_then(|raw| serde_json::from_str(&raw).ok())
            .unwrap_or_default();

        let mut safe_settings = std::collections::HashMap::new();
        for key in PORTABLE_KEYS {
            if let Some(val) = self.get_setting(key) {
                safe_settings.insert((*key).to_string(), val);
            }
        }

        let cached_spotify_likes: Vec<Track> = self
            .get_setting("spotify_liked_cache")
            .and_then(|raw| serde_json::from_str(&raw).ok())
            .unwrap_or_default();

        let conn = self.conn.lock().map_err(|e| e.to_string())?;

        let mut liked_tracks = Vec::new();
        let mut seen_likes = std::collections::HashSet::new();
        {
            let mut stmt = conn
                .prepare("SELECT track_key, track_json, liked_at FROM liked_local ORDER BY liked_at DESC")
                .map_err(|e| e.to_string())?;
            let rows = stmt
                .query_map([], |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, i64>(2)?,
                    ))
                })
                .map_err(|e| e.to_string())?;
            for row in rows.flatten() {
                if let Ok(track) = serde_json::from_str::<Track>(&row.1) {
                    if seen_likes.insert(row.0) {
                        liked_tracks.push(BackupLikedTrack {
                            track,
                            liked_at: row.2,
                        });
                    }
                }
            }
        }

        let mut liked_tombstones = Vec::new();
        {
            let min_unliked_at = now.saturating_sub(180 * 86_400);
            let mut stmt = conn
                .prepare(
                    "SELECT track_key, track_sig, unliked_at
                     FROM liked_tombstones
                     WHERE unliked_at >= ?1
                     ORDER BY unliked_at DESC
                     LIMIT 5000",
                )
                .map_err(|e| e.to_string())?;
            let rows = stmt
                .query_map(params![min_unliked_at], |row| {
                    Ok(BackupLikedTombstone {
                        track_key: row.get(0)?,
                        track_sig: row.get(1)?,
                        unliked_at: row.get(2)?,
                    })
                })
                .map_err(|e| e.to_string())?;
            for item in rows.flatten() {
                liked_tombstones.push(item);
            }
        }

        let mut pending_spotify_sync = Vec::new();
        {
            let mut stmt = conn
                .prepare(
                    "SELECT track_json, desired_liked, updated_at
                     FROM pending_spotify_sync
                     ORDER BY updated_at DESC
                     LIMIT 5000",
                )
                .map_err(|e| e.to_string())?;
            let rows = stmt
                .query_map([], |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, i64>(1)?,
                        row.get::<_, i64>(2)?,
                    ))
                })
                .map_err(|e| e.to_string())?;
            for row in rows.flatten() {
                if let Ok(track) = serde_json::from_str::<Track>(&row.0) {
                    pending_spotify_sync.push(BackupPendingSpotifySync {
                        track,
                        desired_liked: row.1 != 0,
                        updated_at: row.2,
                    });
                }
            }
        }

        let mut playlists = Vec::new();
        {
            let mut stmt = conn
                .prepare(
                    "SELECT id, name, description, tracks_json, updated_at
                     FROM local_playlists
                     ORDER BY updated_at DESC",
                )
                .map_err(|e| e.to_string())?;
            let rows = stmt
                .query_map([], |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, Option<String>>(2)?,
                        row.get::<_, String>(3)?,
                        row.get::<_, i64>(4)?,
                    ))
                })
                .map_err(|e| e.to_string())?;
            for row in rows.flatten() {
                let tracks: Vec<Track> = serde_json::from_str(&row.3).unwrap_or_default();
                playlists.push(BackupPlaylistRecord {
                    id: row.0,
                    name: row.1,
                    description: row.2,
                    tracks,
                    updated_at: row.4,
                });
            }
        }

        let mut synced_collections = Vec::new();
        {
            let mut stmt = conn
                .prepare("SELECT collection_key FROM synced_collections ORDER BY collection_key ASC")
                .map_err(|e| e.to_string())?;
            let rows = stmt
                .query_map([], |row| row.get::<_, String>(0))
                .map_err(|e| e.to_string())?;
            for key in rows.flatten() {
                synced_collections.push(key);
            }
        }

        let mut track_matches = Vec::new();
        {
            let mut stmt = conn
                .prepare(
                    "SELECT provider, track_id, youtube_id, title, uploader, duration_ms,
                            thumbnail_url, confidence, user_pinned, updated_at
                     FROM track_matches
                     WHERE user_pinned = 1 OR confidence >= 0.6
                     ORDER BY user_pinned DESC, updated_at DESC
                     LIMIT 5000",
                )
                .map_err(|e| e.to_string())?;
            let rows = stmt
                .query_map([], |row| {
                    let duration_i64: i64 = row.get(5)?;
                    let pinned_i64: i64 = row.get(8)?;
                    Ok(BackupTrackMatch {
                        provider: row.get(0)?,
                        track_id: row.get(1)?,
                        youtube_id: row.get(2)?,
                        title: row.get(3)?,
                        uploader: row.get(4)?,
                        duration_ms: duration_i64.max(0) as u64,
                        thumbnail_url: row.get(6)?,
                        confidence: row.get(7)?,
                        user_pinned: pinned_i64 != 0,
                        updated_at: row.get(9)?,
                    })
                })
                .map_err(|e| e.to_string())?;
            for item in rows.flatten() {
                track_matches.push(item);
            }
        }

        let mut play_history = Vec::new();
        {
            let mut stmt = conn
                .prepare(
                    "SELECT track_key, play_count, last_played_at
                     FROM play_history
                     ORDER BY last_played_at DESC
                     LIMIT 20000",
                )
                .map_err(|e| e.to_string())?;
            let rows = stmt
                .query_map([], |row| {
                    Ok(BackupPlayHistory {
                        track_key: row.get(0)?,
                        play_count: row.get(1)?,
                        last_played_at: row.get(2)?,
                    })
                })
                .map_err(|e| e.to_string())?;
            for item in rows.flatten() {
                play_history.push(item);
            }
        }

        let mut play_events = Vec::new();
        {
            let mut stmt = conn
                .prepare(
                    "SELECT track_key, title, artist, album, cover_url, duration_ms, played_at
                     FROM play_events
                     ORDER BY played_at DESC
                     LIMIT 25000",
                )
                .map_err(|e| e.to_string())?;
            let rows = stmt
                .query_map([], |row| {
                    Ok(BackupPlayEvent {
                        track_key: row.get(0)?,
                        title: row.get(1)?,
                        artist: row.get(2)?,
                        album: row.get(3)?,
                        cover_url: row.get(4)?,
                        duration_ms: row.get(5)?,
                        played_at: row.get(6)?,
                    })
                })
                .map_err(|e| e.to_string())?;
            for item in rows.flatten() {
                play_events.push(item);
            }
        }

        let mut usage_events = Vec::new();
        {
            let mut stmt = conn
                .prepare(
                    "SELECT kind, value, used_at
                     FROM spotmel_usage_events
                     ORDER BY used_at DESC
                     LIMIT 10000",
                )
                .map_err(|e| e.to_string())?;
            let rows = stmt
                .query_map([], |row| {
                    Ok(BackupUsageEvent {
                        kind: row.get(0)?,
                        value: row.get(1)?,
                        used_at: row.get(2)?,
                    })
                })
                .map_err(|e| e.to_string())?;
            for item in rows.flatten() {
                usage_events.push(item);
            }
        }

        let load_cached_playlist_details = |prefix: &str| -> Result<Vec<crate::models::PlaylistDetail>, String> {
            let mut details = Vec::new();
            let mut stmt = conn
                .prepare("SELECT value FROM settings WHERE key LIKE ?1 LIMIT 100")
                .map_err(|e| e.to_string())?;
            let rows = stmt
                .query_map(params![prefix], |row| row.get::<_, String>(0))
                .map_err(|e| e.to_string())?;
            for raw in rows.flatten() {
                if let Ok(detail) = serde_json::from_str::<crate::models::PlaylistDetail>(&raw) {
                    details.push(detail);
                }
            }
            Ok(details)
        };
        let cached_spotify_playlists = load_cached_playlist_details("playlist_detail_cache:spotify:%")?;
        let cached_ytmusic_playlists = load_cached_playlist_details("playlist_detail_cache:ytmusic:%")?;

        Ok(SpotMelBackupPayload {
            schema_version: 1,
            exported_at: now,
            device_name: device_name.trim().to_string(),
            profile: BackupProfile {
                local_user_name,
                local_user_bio,
                local_user_avatar,
                updated_at: profile_updated_at,
            },
            safe_settings,
            liked_tracks,
            liked_tombstones,
            pending_spotify_sync,
            playlists,
            synced_collections,
            track_matches,
            play_history,
            play_events,
            usage_events,
            cached_spotify_playlist_summaries,
            cached_spotify_playlists,
            cached_spotify_likes,
            cached_ytmusic_playlist_summaries,
            cached_ytmusic_playlists,
        })
    }

    pub fn import_cloud_backup(
        &self,
        payload: &crate::models::SpotMelBackupPayload,
    ) -> Result<crate::models::BackupImportSummary, String> {
        use crate::models::BackupImportSummary;
        const PORTABLE_KEYS: &[&str] = &[
            "metadata_provider",
            "audio_quality",
            "auto_download_liked",
            "download_only_wifi",
            "shuffle_preference",
            "autoplay",
            "gapless",
            "crossfade_secs",
            "normalize_volume",
            "minimize_to_tray",
            "eq_preset",
            "eq_bands",
            "theme_style",
            "spotify_liked_head_at",
        ];
        const MAX_AVATAR_BYTES: usize = 512 * 1024;

        if payload.schema_version == 0 || payload.schema_version > 1 {
            return Err(format!(
                "Versión de respaldo no compatible ({}). Actualiza SpotMel para importarlo.",
                payload.schema_version
            ));
        }

        let local_name = self.get_setting("local_user_name").unwrap_or_default();
        let local_bio = self.get_setting("local_user_bio").unwrap_or_default();
        let local_avatar = self.get_setting("local_user_avatar").unwrap_or_default();
        let local_profile_updated = self
            .get_setting("local_profile_updated_at")
            .and_then(|s| s.parse::<i64>().ok())
            .unwrap_or(0);
        let spotify_cached_keys: std::collections::HashSet<String> = self
            .get_setting("spotify_liked_cache")
            .and_then(|raw| serde_json::from_str::<Vec<Track>>(&raw).ok())
            .unwrap_or_default()
            .into_iter()
            .map(|t| t.key())
            .collect();

        let mut conn = self.conn.lock().map_err(|e| e.to_string())?;
        let tx = conn.transaction().map_err(|e| e.to_string())?;

        let mut profile_updated = false;
        let backup_profile_newer = payload.profile.updated_at > local_profile_updated;
        if let Some(ref name) = payload.profile.local_user_name {
            let trimmed = name.trim();
            if !trimmed.is_empty() && (local_name.trim().is_empty() || backup_profile_newer) && local_name != trimmed {
                tx.execute(
                    "INSERT INTO settings (key, value) VALUES ('local_user_name', ?1)
                     ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                    params![trimmed],
                )
                .map_err(|e| e.to_string())?;
                profile_updated = true;
            }
        }
        if let Some(ref bio) = payload.profile.local_user_bio {
            let trimmed = bio.trim();
            if !trimmed.is_empty() && (local_bio.trim().is_empty() || backup_profile_newer) && local_bio != trimmed {
                tx.execute(
                    "INSERT INTO settings (key, value) VALUES ('local_user_bio', ?1)
                     ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                    params![trimmed],
                )
                .map_err(|e| e.to_string())?;
                profile_updated = true;
            }
        }
        if let Some(ref avatar) = payload.profile.local_user_avatar {
            let trimmed = avatar.trim();
            if !trimmed.is_empty()
                && trimmed.len() <= MAX_AVATAR_BYTES
                && (local_avatar.trim().is_empty() || backup_profile_newer)
                && local_avatar != trimmed
            {
                tx.execute(
                    "INSERT INTO settings (key, value) VALUES ('local_user_avatar', ?1)
                     ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                    params![trimmed],
                )
                .map_err(|e| e.to_string())?;
                profile_updated = true;
            }
        }
        if profile_updated && payload.profile.updated_at > local_profile_updated {
            tx.execute(
                "INSERT INTO settings (key, value) VALUES ('local_profile_updated_at', ?1)
                 ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                params![payload.profile.updated_at.to_string()],
            )
            .map_err(|e| e.to_string())?;
        }

        for (k, v) in &payload.safe_settings {
            if PORTABLE_KEYS.contains(&k.as_str())
                && !crate::crypto::is_sensitive_key(k)
                && !v.trim().is_empty()
            {
                tx.execute(
                    "INSERT INTO settings (key, value) VALUES (?1, ?2)
                     ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                    params![k, v],
                )
                .map_err(|e| e.to_string())?;
            }
        }

        let mut local_likes_meta: std::collections::HashMap<String, (String, i64)> =
            std::collections::HashMap::new();
        let mut local_sig_max_liked: std::collections::HashMap<String, i64> =
            std::collections::HashMap::new();
        {
            let mut stmt = tx
                .prepare("SELECT track_key, track_json, liked_at FROM liked_local")
                .map_err(|e| e.to_string())?;
            let rows = stmt
                .query_map([], |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, i64>(2)?,
                    ))
                })
                .map_err(|e| e.to_string())?;
            for (k, raw, ts) in rows.flatten() {
                let sig = serde_json::from_str::<Track>(&raw)
                    .ok()
                    .map(|t| crate::commands::library::track_canonical_signature(&t))
                    .unwrap_or_default();
                if !sig.is_empty() && !sig.starts_with("::") {
                    local_sig_max_liked
                        .entry(sig.clone())
                        .and_modify(|cur| *cur = (*cur).max(ts))
                        .or_insert(ts);
                }
                local_likes_meta.insert(k, (sig, ts));
            }
        }

        let mut tombstones_by_key: std::collections::HashMap<String, (String, i64)> =
            std::collections::HashMap::new();
        let mut tombstone_sig_max: std::collections::HashMap<String, i64> =
            std::collections::HashMap::new();
        {
            let mut stmt = tx
                .prepare("SELECT track_key, track_sig, unliked_at FROM liked_tombstones")
                .map_err(|e| e.to_string())?;
            let rows = stmt
                .query_map([], |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, i64>(2)?,
                    ))
                })
                .map_err(|e| e.to_string())?;
            for (k, sig, ts) in rows.flatten() {
                if !sig.is_empty() && !sig.starts_with("::") {
                    tombstone_sig_max
                        .entry(sig.clone())
                        .and_modify(|cur| *cur = (*cur).max(ts))
                        .or_insert(ts);
                }
                tombstones_by_key.insert(k, (sig, ts));
            }
        }

        let mut sp_cache_rows: Vec<Track> = tx
            .query_row(
                "SELECT value FROM settings WHERE key = 'spotify_liked_cache'",
                [],
                |row| row.get::<_, String>(0),
            )
            .optional()
            .map_err(|e| e.to_string())?
            .and_then(|raw| serde_json::from_str(&raw).ok())
            .unwrap_or_default();
        let mut sp_cache_changed = false;

        let mut effective_tombstones: Vec<(String, String, i64)> = Vec::new();
        for tomb in &payload.liked_tombstones {
            let key = tomb.track_key.trim();
            if key.is_empty() || tomb.unliked_at <= 0 {
                continue;
            }
            let sig = tomb.track_sig.trim();
            let valid_sig = !sig.is_empty() && !sig.starts_with("::");
            let local_liked_ts = local_likes_meta
                .get(key)
                .map(|(_, ts)| *ts)
                .or_else(|| {
                    if valid_sig {
                        local_sig_max_liked.get(sig).copied()
                    } else {
                        None
                    }
                });
            if let Some(like_ts) = local_liked_ts {
                if like_ts > tomb.unliked_at {
                    // Local re-like is newer than incoming tombstone.
                    continue;
                }
            }
            let cur_tomb_ts = tombstones_by_key
                .get(key)
                .map(|(_, ts)| *ts)
                .unwrap_or(0);
            if tomb.unliked_at > cur_tomb_ts {
                tx.execute(
                    "INSERT INTO liked_tombstones (track_key, track_sig, unliked_at)
                     VALUES (?1, ?2, ?3)
                     ON CONFLICT(track_key) DO UPDATE SET
                       track_sig = CASE WHEN excluded.track_sig != '' THEN excluded.track_sig ELSE liked_tombstones.track_sig END,
                       unliked_at = excluded.unliked_at",
                    params![key, sig, tomb.unliked_at],
                )
                .map_err(|e| e.to_string())?;
                tombstones_by_key.insert(key.to_string(), (sig.to_string(), tomb.unliked_at));
                if valid_sig {
                    tombstone_sig_max
                        .entry(sig.to_string())
                        .and_modify(|cur| *cur = (*cur).max(tomb.unliked_at))
                        .or_insert(tomb.unliked_at);
                }
            }
            effective_tombstones.push((key.to_string(), sig.to_string(), tomb.unliked_at));
        }

        // Apply tombstones to local likes and Spotify cache.
        for (tomb_key, tomb_sig, tomb_ts) in &effective_tombstones {
            let valid_sig = !tomb_sig.is_empty() && !tomb_sig.starts_with("::");
            let doomed_keys: Vec<String> = local_likes_meta
                .iter()
                .filter(|(k, (s, liked_ts))| {
                    *liked_ts <= *tomb_ts
                        && (*k == tomb_key || (valid_sig && s == tomb_sig))
                })
                .map(|(k, _)| k.clone())
                .collect();
            for dk in doomed_keys {
                tx.execute("DELETE FROM liked_local WHERE track_key = ?1", params![dk])
                    .map_err(|e| e.to_string())?;
                local_likes_meta.remove(&dk);
            }
            let before_len = sp_cache_rows.len();
            sp_cache_rows.retain(|t| {
                let k = t.key();
                if &k == tomb_key {
                    return false;
                }
                if valid_sig && crate::commands::library::track_canonical_signature(t) == *tomb_sig {
                    return false;
                }
                true
            });
            if sp_cache_rows.len() != before_len {
                sp_cache_changed = true;
            }
        }
        // Rebuild sig max after tombstone deletions.
        local_sig_max_liked.clear();
        for (s, ts) in local_likes_meta.values() {
            if !s.is_empty() && !s.starts_with("::") {
                local_sig_max_liked
                    .entry(s.clone())
                    .and_modify(|cur| *cur = (*cur).max(*ts))
                    .or_insert(*ts);
            }
        }

        let sp_cache_keys_after_tomb: std::collections::HashSet<String> =
            sp_cache_rows.iter().map(|t| t.key()).collect();

        let mut liked_added = 0u32;
        for item in &payload.liked_tracks {
            let key = item.track.key();
            if local_likes_meta.contains_key(&key)
                || (spotify_cached_keys.contains(&key) && sp_cache_keys_after_tomb.contains(&key))
            {
                continue;
            }
            let sig = crate::commands::library::track_canonical_signature(&item.track);
            let valid_sig = !sig.is_empty() && !sig.starts_with("::");
            let liked_at = if item.liked_at > 0 { item.liked_at } else { 1 };
            let tomb_ts = tombstones_by_key
                .get(&key)
                .map(|(_, ts)| *ts)
                .into_iter()
                .chain(
                    valid_sig
                        .then(|| tombstone_sig_max.get(&sig).copied())
                        .flatten(),
                )
                .max()
                .unwrap_or(0);
            if tomb_ts >= liked_at {
                continue;
            }
            if tomb_ts > 0 {
                // Incoming like is newer than existing local tombstone: clear the tombstone.
                if valid_sig {
                    tx.execute(
                        "DELETE FROM liked_tombstones WHERE track_key = ?1 OR track_sig = ?2",
                        params![key, sig],
                    )
                    .map_err(|e| e.to_string())?;
                } else {
                    tx.execute(
                        "DELETE FROM liked_tombstones WHERE track_key = ?1",
                        params![key],
                    )
                    .map_err(|e| e.to_string())?;
                }
                tombstones_by_key.remove(&key);
                if valid_sig {
                    tombstone_sig_max.remove(&sig);
                }
            }
            if let Ok(track_json) = serde_json::to_string(&item.track) {
                tx.execute(
                    "INSERT OR IGNORE INTO liked_local (track_key, track_json, liked_at)
                     VALUES (?1, ?2, ?3)",
                    params![key, track_json, liked_at],
                )
                .map_err(|e| e.to_string())?;
                if valid_sig {
                    local_sig_max_liked
                        .entry(sig.clone())
                        .and_modify(|cur| *cur = (*cur).max(liked_at))
                        .or_insert(liked_at);
                }
                local_likes_meta.insert(key, (sig, liked_at));
                liked_added += 1;
            }
        }

        // Merge pending Spotify sync queue (LWW by updated_at, ignoring entries superseded locally).
        let mut existing_pending: std::collections::HashMap<String, i64> =
            std::collections::HashMap::new();
        {
            let mut stmt = tx
                .prepare("SELECT track_key, updated_at FROM pending_spotify_sync")
                .map_err(|e| e.to_string())?;
            let rows = stmt
                .query_map([], |row| Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?)))
                .map_err(|e| e.to_string())?;
            for (k, ts) in rows.flatten() {
                existing_pending.insert(k, ts);
            }
        }
        for p in &payload.pending_spotify_sync {
            let key = p.track.key();
            let sig = crate::commands::library::track_canonical_signature(&p.track);
            let valid_sig = !sig.is_empty() && !sig.starts_with("::");
            let cur_pending_ts = existing_pending.get(&key).copied().unwrap_or(0);
            if p.updated_at <= cur_pending_ts {
                continue;
            }
            if p.desired_liked {
                let tomb_ts = tombstones_by_key
                    .get(&key)
                    .map(|(_, ts)| *ts)
                    .into_iter()
                    .chain(
                        valid_sig
                            .then(|| tombstone_sig_max.get(&sig).copied())
                            .flatten(),
                    )
                    .max()
                    .unwrap_or(0);
                if tomb_ts >= p.updated_at {
                    continue;
                }
            } else {
                let like_ts = local_likes_meta
                    .get(&key)
                    .map(|(_, ts)| *ts)
                    .or_else(|| {
                        valid_sig
                            .then(|| local_sig_max_liked.get(&sig).copied())
                            .flatten()
                    })
                    .unwrap_or(0);
                if like_ts > p.updated_at {
                    continue;
                }
            }
            if let Ok(track_json) = serde_json::to_string(&p.track) {
                tx.execute(
                    "INSERT INTO pending_spotify_sync (track_key, track_json, desired_liked, updated_at)
                     VALUES (?1, ?2, ?3, ?4)
                     ON CONFLICT(track_key) DO UPDATE SET
                       track_json = excluded.track_json,
                       desired_liked = excluded.desired_liked,
                       updated_at = excluded.updated_at",
                    params![key, track_json, if p.desired_liked { 1 } else { 0 }, p.updated_at],
                )
                .map_err(|e| e.to_string())?;
                existing_pending.insert(key, p.updated_at);
            }
        }

        struct LocalPlRow {
            id: String,
            name_lower: String,
            description: Option<String>,
            tracks: Vec<Track>,
            updated_at: i64,
        }
        let mut existing_playlists: Vec<LocalPlRow> = Vec::new();
        {
            let mut stmt = tx
                .prepare("SELECT id, name, description, tracks_json, updated_at FROM local_playlists")
                .map_err(|e| e.to_string())?;
            let rows = stmt
                .query_map([], |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, Option<String>>(2)?,
                        row.get::<_, String>(3)?,
                        row.get::<_, i64>(4)?,
                    ))
                })
                .map_err(|e| e.to_string())?;
            for r in rows.flatten() {
                existing_playlists.push(LocalPlRow {
                    id: r.0,
                    name_lower: r.1.trim().to_lowercase(),
                    description: r.2,
                    tracks: serde_json::from_str(&r.3).unwrap_or_default(),
                    updated_at: r.4,
                });
            }
        }

        let mut playlists_merged = 0u32;
        for pl in &payload.playlists {
            let target_idx = existing_playlists
                .iter()
                .position(|e| e.id == pl.id)
                .or_else(|| {
                    let needle = pl.name.trim().to_lowercase();
                    existing_playlists.iter().position(|e| e.name_lower == needle)
                });
            if let Some(idx) = target_idx {
                let entry = &mut existing_playlists[idx];
                let mut seen_keys: std::collections::HashSet<String> =
                    entry.tracks.iter().map(|t| t.key()).collect();
                let mut added_any = false;
                for t in &pl.tracks {
                    if seen_keys.insert(t.key()) {
                        entry.tracks.push(t.clone());
                        added_any = true;
                    }
                }
                if entry.description.as_deref().unwrap_or("").trim().is_empty() {
                    if let Some(ref desc) = pl.description {
                        if !desc.trim().is_empty() {
                            entry.description = Some(desc.clone());
                        }
                    }
                }
                if added_any {
                    entry.updated_at = entry.updated_at.max(pl.updated_at);
                    let tracks_json =
                        serde_json::to_string(&entry.tracks).map_err(|e| e.to_string())?;
                    tx.execute(
                        "UPDATE local_playlists SET description = ?1, tracks_json = ?2, updated_at = ?3 WHERE id = ?4",
                        params![entry.description, tracks_json, entry.updated_at, entry.id],
                    )
                    .map_err(|e| e.to_string())?;
                    playlists_merged += 1;
                }
            } else {
                let tracks_json =
                    serde_json::to_string(&pl.tracks).map_err(|e| e.to_string())?;
                tx.execute(
                    "INSERT OR IGNORE INTO local_playlists (id, name, description, tracks_json, updated_at)
                     VALUES (?1, ?2, ?3, ?4, ?5)",
                    params![pl.id, pl.name, pl.description, tracks_json, pl.updated_at],
                )
                .map_err(|e| e.to_string())?;
                existing_playlists.push(LocalPlRow {
                    id: pl.id.clone(),
                    name_lower: pl.name.trim().to_lowercase(),
                    description: pl.description.clone(),
                    tracks: pl.tracks.clone(),
                    updated_at: pl.updated_at,
                });
                playlists_merged += 1;
            }
        }

        let now = unix_now();
        for col_key in &payload.synced_collections {
            if !col_key.trim().is_empty() {
                tx.execute(
                    "INSERT OR IGNORE INTO synced_collections (collection_key, synced_at) VALUES (?1, ?2)",
                    params![col_key, now],
                )
                .map_err(|e| e.to_string())?;
            }
        }

        let mut matches_merged = 0u32;
        for m in &payload.track_matches {
            let existing: Option<(i64, f32, i64)> = tx
                .query_row(
                    "SELECT user_pinned, confidence, updated_at
                     FROM track_matches
                     WHERE provider = ?1 AND track_id = ?2",
                    params![m.provider, m.track_id],
                    |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
                )
                .optional()
                .map_err(|e| e.to_string())?;
            let should_write = match existing {
                None => true,
                Some((pinned, conf, ts)) => {
                    let cur_pinned = pinned != 0;
                    (!cur_pinned && m.user_pinned)
                        || (cur_pinned == m.user_pinned && m.updated_at > ts && m.confidence >= conf)
                }
            };
            if should_write {
                tx.execute(
                    "INSERT INTO track_matches
                     (provider, track_id, youtube_id, title, uploader, duration_ms, thumbnail_url, confidence, user_pinned, updated_at)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)
                     ON CONFLICT(provider, track_id) DO UPDATE SET
                       youtube_id = excluded.youtube_id,
                       title = excluded.title,
                       uploader = excluded.uploader,
                       duration_ms = excluded.duration_ms,
                       thumbnail_url = excluded.thumbnail_url,
                       confidence = excluded.confidence,
                       user_pinned = excluded.user_pinned,
                       updated_at = excluded.updated_at",
                    params![
                        m.provider,
                        m.track_id,
                        m.youtube_id,
                        m.title,
                        m.uploader,
                        m.duration_ms as i64,
                        m.thumbnail_url,
                        m.confidence,
                        if m.user_pinned { 1 } else { 0 },
                        m.updated_at
                    ],
                )
                .map_err(|e| e.to_string())?;
                matches_merged += 1;
            }
        }

        for h in &payload.play_history {
            tx.execute(
                "INSERT INTO play_history (track_key, play_count, last_played_at)
                 VALUES (?1, ?2, ?3)
                 ON CONFLICT(track_key) DO UPDATE SET
                   play_count = MAX(play_history.play_count, excluded.play_count),
                   last_played_at = MAX(play_history.last_played_at, excluded.last_played_at)",
                params![h.track_key, h.play_count.max(1), h.last_played_at],
            )
            .map_err(|e| e.to_string())?;
        }

        let mut seen_play_events = std::collections::HashSet::new();
        {
            let mut stmt = tx
                .prepare("SELECT track_key, played_at FROM play_events")
                .map_err(|e| e.to_string())?;
            let rows = stmt
                .query_map([], |row| Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?)))
                .map_err(|e| e.to_string())?;
            for pair in rows.flatten() {
                seen_play_events.insert(pair);
            }
        }

        let mut events_added = 0u32;
        for ev in &payload.play_events {
            if seen_play_events.insert((ev.track_key.clone(), ev.played_at)) {
                tx.execute(
                    "INSERT INTO play_events (track_key, title, artist, album, cover_url, duration_ms, played_at)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                    params![
                        ev.track_key,
                        ev.title,
                        ev.artist,
                        ev.album,
                        ev.cover_url,
                        ev.duration_ms,
                        ev.played_at
                    ],
                )
                .map_err(|e| e.to_string())?;
                events_added += 1;
            }
        }

        let mut seen_usage = std::collections::HashSet::new();
        {
            let mut stmt = tx
                .prepare("SELECT kind, value, used_at FROM spotmel_usage_events")
                .map_err(|e| e.to_string())?;
            let rows = stmt
                .query_map([], |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, i64>(2)?,
                    ))
                })
                .map_err(|e| e.to_string())?;
            for triple in rows.flatten() {
                seen_usage.insert(triple);
            }
        }
        for u in &payload.usage_events {
            if seen_usage.insert((u.kind.clone(), u.value.clone(), u.used_at)) {
                tx.execute(
                    "INSERT INTO spotmel_usage_events (kind, value, used_at)
                     VALUES (?1, ?2, ?3)",
                    params![u.kind, u.value, u.used_at],
                )
                .map_err(|e| e.to_string())?;
                events_added += 1;
            }
        }

        for (cache_key, incoming) in [
            ("spotify_playlists_cache", &payload.cached_spotify_playlist_summaries),
            ("ytmusic_playlists_cache", &payload.cached_ytmusic_playlist_summaries),
        ] {
            if incoming.is_empty() {
                continue;
            }
            let existing_raw: Option<String> = tx
                .query_row(
                    "SELECT value FROM settings WHERE key = ?1",
                    params![cache_key],
                    |row| row.get(0),
                )
                .optional()
                .map_err(|e| e.to_string())?;
            let mut merged_summaries: Vec<crate::models::PlaylistSummary> = existing_raw
                .and_then(|raw| serde_json::from_str(&raw).ok())
                .unwrap_or_default();
            let mut seen_ids: std::collections::HashSet<String> =
                merged_summaries.iter().map(|p| p.id.clone()).collect();
            let mut changed = false;
            for item in incoming {
                if seen_ids.insert(item.id.clone()) {
                    merged_summaries.push(item.clone());
                    playlists_merged += 1;
                    changed = true;
                }
            }
            if changed {
                if let Ok(raw) = serde_json::to_string(&merged_summaries) {
                    tx.execute(
                        "INSERT INTO settings (key, value) VALUES (?1, ?2)
                         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                        params![cache_key, raw],
                    )
                    .map_err(|e| e.to_string())?;
                }
            }
        }

        for (provider_prefix, details) in [
            ("spotify", &payload.cached_spotify_playlists),
            ("ytmusic", &payload.cached_ytmusic_playlists),
        ] {
            for detail in details {
                if detail.summary.id.trim().is_empty() {
                    continue;
                }
                let cache_key = format!("playlist_detail_cache:{provider_prefix}:{}", detail.summary.id.trim());
                let existing_raw: Option<String> = tx
                    .query_row(
                        "SELECT value FROM settings WHERE key = ?1",
                        params![cache_key],
                        |row| row.get(0),
                    )
                    .optional()
                    .map_err(|e| e.to_string())?;
                let existing_len = existing_raw
                    .and_then(|raw| serde_json::from_str::<crate::models::PlaylistDetail>(&raw).ok())
                    .map(|d| d.tracks.len())
                    .unwrap_or(0);
                if existing_len == 0 || detail.tracks.len() > existing_len {
                    if let Ok(raw) = serde_json::to_string(detail) {
                        tx.execute(
                            "INSERT INTO settings (key, value) VALUES (?1, ?2)
                             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                            params![cache_key, raw],
                        )
                        .map_err(|e| e.to_string())?;
                        if existing_len == 0 {
                            playlists_merged += 1;
                        }
                    }
                }
            }
        }

        if !payload.cached_spotify_likes.is_empty() {
            if sp_cache_rows.is_empty() && !sp_cache_changed {
                let mut incoming_sp = Vec::new();
                for sp_t in &payload.cached_spotify_likes {
                    let k = sp_t.key();
                    let sig = crate::commands::library::track_canonical_signature(sp_t);
                    let valid_sig = !sig.is_empty() && !sig.starts_with("::");
                    let is_tombstoned = tombstones_by_key.contains_key(&k)
                        || (valid_sig && tombstone_sig_max.contains_key(&sig));
                    if !is_tombstoned {
                        incoming_sp.push(sp_t.clone());
                    }
                }
                let added_count = incoming_sp.len() as u32;
                sp_cache_rows = incoming_sp;
                liked_added += added_count;
                sp_cache_changed = true;
            } else {
                let mut seen_sp: std::collections::HashSet<String> =
                    sp_cache_rows.iter().map(|t| t.key()).collect();
                for sp_t in &payload.cached_spotify_likes {
                    let k = sp_t.key();
                    let sig = crate::commands::library::track_canonical_signature(sp_t);
                    let valid_sig = !sig.is_empty() && !sig.starts_with("::");
                    let is_tombstoned = tombstones_by_key.contains_key(&k)
                        || (valid_sig && tombstone_sig_max.contains_key(&sig));
                    if !is_tombstoned && seen_sp.insert(k) {
                        sp_cache_rows.push(sp_t.clone());
                        liked_added += 1;
                        sp_cache_changed = true;
                    }
                }
            }
        }

        if sp_cache_changed {
            if let Ok(raw) = serde_json::to_string(&sp_cache_rows) {
                tx.execute(
                    "INSERT INTO settings (key, value) VALUES ('spotify_liked_cache', ?1)
                     ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                    params![raw],
                )
                .map_err(|e| e.to_string())?;
            }
        }

        tx.commit().map_err(|e| e.to_string())?;
        if sp_cache_changed {
            if let Ok(mut cache) = self.spotify_liked_mem.lock() {
                *cache = None;
            }
        }

        Ok(BackupImportSummary {
            liked_added,
            playlists_merged,
            events_added,
            matches_merged,
            profile_updated,
        })
    }
}
