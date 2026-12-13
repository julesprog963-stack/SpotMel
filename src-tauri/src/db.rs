use crate::crypto::{is_sensitive_key, SecretStore};
use crate::models::{
    AlbumRef, AppSettings, ArtistRef, AudioMatchCandidate, DownloadEntry, LyricsData,
    MetadataProviderId, PlaylistDetail, PlaylistSummary, ProfileStats, RankedAlbumStat,
    RankedArtistStat, RankedTrackStat, ShuffleMode, Track,
};
use rusqlite::{params, Connection, OptionalExtension};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

#[derive(Clone)]
pub struct Database {
    conn: Arc<Mutex<Connection>>,
    crypto: Arc<SecretStore>,
    pub default_download_dir: PathBuf,
}

impl Database {
    pub fn open(app_data_dir: &Path, default_download_dir: PathBuf) -> Result<Self, String> {
        std::fs::create_dir_all(app_data_dir).map_err(|e| e.to_string())?;
        std::fs::create_dir_all(&default_download_dir).map_err(|e| e.to_string())?;
        let crypto = Arc::new(SecretStore::open_or_create(app_data_dir)?);
        let db_path = app_data_dir.join("spotmel.db");
        let conn = Connection::open(db_path).map_err(|e| e.to_string())?;
        conn.execute_batch(
            "
            PRAGMA journal_mode = WAL;
            PRAGMA synchronous = NORMAL;
            PRAGMA busy_timeout = 5000;
            PRAGMA cache_size = -8000;

            CREATE TABLE IF NOT EXISTS settings (
                key TEXT PRIMARY KEY,
                value TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS track_matches (
                provider TEXT NOT NULL,
                track_id TEXT NOT NULL,
                youtube_id TEXT NOT NULL,
                title TEXT NOT NULL,
                uploader TEXT NOT NULL,
                duration_ms INTEGER NOT NULL,
                thumbnail_url TEXT,
                confidence REAL NOT NULL,
                user_pinned INTEGER NOT NULL DEFAULT 0,
                updated_at INTEGER NOT NULL,
                PRIMARY KEY (provider, track_id)
            );

            CREATE TABLE IF NOT EXISTS downloads (
                track_key TEXT PRIMARY KEY,
                provider TEXT NOT NULL,
                track_id TEXT NOT NULL,
                title TEXT NOT NULL,
                artist TEXT NOT NULL,
                album TEXT,
                cover_url TEXT,
                duration_ms INTEGER NOT NULL,
                file_path TEXT NOT NULL,
                format TEXT NOT NULL,
                file_size INTEGER NOT NULL,
                status TEXT NOT NULL,
                progress REAL NOT NULL,
                created_at INTEGER NOT NULL
            );

            CREATE TABLE IF NOT EXISTS synced_collections (
                collection_key TEXT PRIMARY KEY,
                synced_at INTEGER NOT NULL
            );

            CREATE TABLE IF NOT EXISTS lyrics_cache (
                cache_key TEXT PRIMARY KEY,
                payload_json TEXT NOT NULL,
                updated_at INTEGER NOT NULL
            );

            CREATE TABLE IF NOT EXISTS queue_state (
                id INTEGER PRIMARY KEY CHECK (id = 1),
                state_json TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS recent_searches (
                query TEXT PRIMARY KEY,
                searched_at INTEGER NOT NULL
            );

            CREATE TABLE IF NOT EXISTS liked_local (
                track_key TEXT PRIMARY KEY,
                track_json TEXT NOT NULL,
                liked_at INTEGER NOT NULL
            );

            CREATE TABLE IF NOT EXISTS local_playlists (
                id TEXT PRIMARY KEY,
                name TEXT NOT NULL,
                description TEXT,
                tracks_json TEXT NOT NULL,
                updated_at INTEGER NOT NULL
            );

            CREATE TABLE IF NOT EXISTS play_history (
                track_key TEXT PRIMARY KEY,
                play_count INTEGER NOT NULL DEFAULT 1,
                last_played_at INTEGER NOT NULL
            );

            CREATE TABLE IF NOT EXISTS local_tracks (
                file_path TEXT PRIMARY KEY,
                track_json TEXT NOT NULL,
                modified_at INTEGER NOT NULL
            );

            CREATE TABLE IF NOT EXISTS play_events (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                track_key TEXT NOT NULL,
                title TEXT NOT NULL,
                artist TEXT NOT NULL,
                album TEXT,
                cover_url TEXT,
                duration_ms INTEGER NOT NULL,
                played_at INTEGER NOT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_play_events_played_at ON play_events(played_at);

            CREATE TABLE IF NOT EXISTS spotmel_usage_events (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                kind TEXT NOT NULL,
                value TEXT NOT NULL,
                used_at INTEGER NOT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_usage_events_kind_time ON spotmel_usage_events(kind, used_at);
            ",
        )
        .map_err(|e| e.to_string())?;

        Ok(Self {
            conn: Arc::new(Mutex::new(conn)),
            crypto,
            default_download_dir,
        })
    }

    pub fn get_setting(&self, key: &str) -> Option<String> {
        let conn = self.conn.lock().ok()?;
        let raw: Option<String> = conn
            .query_row(
                "SELECT value FROM settings WHERE key = ?1",
                params![key],
                |row| row.get(0),
            )
            .optional()
            .ok()
            .flatten();
        let val = raw?;
        if !is_sensitive_key(key) {
            return Some(val);
        }
        let Ok((plain, is_legacy)) = self.crypto.decrypt(&val) else {
            return None;
        };
        if is_legacy && !plain.is_empty() {
            if let Ok(enc) = self.crypto.encrypt(&plain) {
                let _ = conn.execute(
                    "UPDATE settings SET value = ?2 WHERE key = ?1",
                    params![key, enc],
                );
            }
        }
        Some(plain)
    }

    pub fn set_setting(&self, key: &str, value: &str) -> Result<(), String> {
        let stored = if is_sensitive_key(key) && !value.is_empty() {
            self.crypto.encrypt(value)?
        } else {
            value.to_string()
        };
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        conn.execute(
            "INSERT INTO settings (key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![key, stored],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn delete_setting(&self, key: &str) -> Result<(), String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        conn.execute("DELETE FROM settings WHERE key = ?1", params![key])
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn load_app_settings(&self) -> AppSettings {
        let provider = self
            .get_setting("metadata_provider")
            .map(|s| MetadataProviderId::from_str(&s))
            .unwrap_or(MetadataProviderId::Ytmusic);
        let spotify_client_id = self
            .get_setting("spotify_client_id")
            .filter(|s| !s.trim().is_empty())
            .or_else(|| {
                option_env!("SPOTMEL_SPOTIFY_CLIENT_ID")
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty())
            })
            .unwrap_or_default();
        let spotify_logged_in = self
            .get_setting("spotify_sp_dc")
            .map(|t| !t.trim().is_empty())
            .unwrap_or(false)
            || self
                .get_setting("spotify_refresh_token")
                .map(|t| !t.is_empty())
                .unwrap_or(false)
            || self
                .get_setting("spotify_access_token")
                .map(|t| !t.is_empty())
                .unwrap_or(false);
        let spotify_user_name = self.get_setting("spotify_user_name");
        let spotify_user_image = self
            .get_setting("spotify_user_image")
            .filter(|s| !s.trim().is_empty());
        let local_user_name = self
            .get_setting("local_user_name")
            .filter(|s| !s.trim().is_empty());
        let local_user_bio = self
            .get_setting("local_user_bio")
            .filter(|s| !s.trim().is_empty());
        let local_user_avatar = self
            .get_setting("local_user_avatar")
            .filter(|s| !s.trim().is_empty());
        let audio_quality = self
            .get_setting("audio_quality")
            .unwrap_or_else(|| "high".to_string());
        let download_dir = self
            .get_setting("download_dir")
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| self.default_download_dir.to_string_lossy().to_string());
        let local_music_dirs: Vec<String> = self
            .get_setting("local_music_dirs")
            .and_then(|raw| serde_json::from_str(&raw).ok())
            .unwrap_or_default();
        let offline_mode = self
            .get_setting("offline_mode")
            .map(|v| v == "true")
            .unwrap_or(false);
        let auto_download_liked = self
            .get_setting("auto_download_liked")
            .map(|v| v == "true")
            .unwrap_or(true);
        let shuffle_preference = match self.get_setting("shuffle_preference").as_deref() {
            Some("fewer_repeats") => ShuffleMode::FewerRepeats,
            Some("smart_shuffle") => ShuffleMode::SmartShuffle,
            _ => ShuffleMode::Classic,
        };
        let autoplay = self
            .get_setting("autoplay")
            .map(|v| v == "true")
            .unwrap_or(true);
        let gapless = self
            .get_setting("gapless")
            .map(|v| v == "true")
            .unwrap_or(true);
        let crossfade_secs = self
            .get_setting("crossfade_secs")
            .and_then(|v| v.parse::<u8>().ok())
            .unwrap_or(0);
        let normalize_volume = self
            .get_setting("normalize_volume")
            .map(|v| v == "true")
            .unwrap_or(false);
        let minimize_to_tray = self
            .get_setting("minimize_to_tray")
            .map(|v| v == "true")
            .unwrap_or(true);
        let eq_preset = self
            .get_setting("eq_preset")
            .unwrap_or_else(|| "Flat".to_string());
        let eq_bands: Vec<f32> = self
            .get_setting("eq_bands")
            .and_then(|raw| serde_json::from_str(&raw).ok())
            .filter(|b: &Vec<f32>| b.len() == 10)
            .unwrap_or_else(|| vec![0.0; 10]);
        let theme_style = match self.get_setting("theme_style").as_deref() {
            Some("pink") => "pink".to_string(),
            Some("emerald") => "emerald".to_string(),
            Some("amber") => "amber".to_string(),
            Some("violet") => "violet".to_string(),
            Some("silver") => "silver".to_string(),
            Some("crimson") => "crimson".to_string(),
            Some("cyan") => "cyan".to_string(),
            Some("coral") => "coral".to_string(),
            Some("lime") => "lime".to_string(),
            Some("indigo") => "indigo".to_string(),
            Some("rosegold") => "rosegold".to_string(),
            _ => "blue".to_string(),
        };

        AppSettings {
            metadata_provider: provider,
            spotify_client_id,
            spotify_logged_in,
            spotify_user_name,
            spotify_user_image,
            local_user_name,
            local_user_bio,
            local_user_avatar,
            audio_quality,
            download_dir,
            local_music_dirs,
            offline_mode,
            auto_download_liked,
            shuffle_preference,
            autoplay,
            gapless,
            crossfade_secs,
            normalize_volume,
            minimize_to_tray,
            eq_preset,
            eq_bands,
            theme_style,
        }
    }

    pub fn get_track_match(&self, provider: MetadataProviderId, track_id: &str) -> Option<AudioMatchCandidate> {
        let conn = self.conn.lock().ok()?;
        conn.query_row(
            "SELECT youtube_id, title, uploader, duration_ms, thumbnail_url, confidence, user_pinned
             FROM track_matches WHERE provider = ?1 AND track_id = ?2",
            params![provider.as_str(), track_id],
            |row| {
                let uploader: String = row.get(2)?;
                let is_topic = uploader.trim().to_ascii_lowercase().ends_with("- topic");
                let duration_i64: i64 = row.get(3)?;
                let pinned_i64: i64 = row.get(6)?;
                Ok(AudioMatchCandidate {
                    video_id: row.get(0)?,
                    title: row.get(1)?,
                    uploader,
                    duration_ms: duration_i64.max(0) as u64,
                    thumbnail_url: row.get(4)?,
                    confidence: row.get(5)?,
                    is_topic_channel: is_topic,
                    user_pinned: pinned_i64 != 0,
                })
            },
        )
        .optional()
        .ok()
        .flatten()
    }

    pub fn save_track_match(
        &self,
        provider: MetadataProviderId,
        track_id: &str,
        candidate: &AudioMatchCandidate,
    ) -> Result<(), String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        let now = unix_now();
        conn.execute(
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
                provider.as_str(),
                track_id,
                candidate.video_id,
                candidate.title,
                candidate.uploader,
                candidate.duration_ms as i64,
                candidate.thumbnail_url,
                candidate.confidence,
                if candidate.user_pinned { 1 } else { 0 },
                now
            ],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn upsert_download(&self, entry: &DownloadEntry) -> Result<(), String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        conn.execute(
            "INSERT INTO downloads
             (track_key, provider, track_id, title, artist, album, cover_url, duration_ms, file_path, format, file_size, status, progress, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)
             ON CONFLICT(track_key) DO UPDATE SET
               file_path = excluded.file_path,
               format = excluded.format,
               file_size = excluded.file_size,
               status = excluded.status,
               progress = excluded.progress",
            params![
                entry.track_key,
                entry.provider.as_str(),
                entry.track_id,
                entry.title,
                entry.artist,
                entry.album,
                entry.cover_url,
                entry.duration_ms as i64,
                entry.file_path,
                entry.format,
                entry.file_size as i64,
                entry.status,
                entry.progress,
                entry.created_at
            ],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn enqueue_downloads_batch(&self, candidates: &[DownloadEntry]) -> Result<Vec<DownloadEntry>, String> {
        if candidates.is_empty() {
            return Ok(vec![]);
        }
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        let tx = conn.unchecked_transaction().map_err(|e| e.to_string())?;

        let mut completed = std::collections::HashSet::new();
        {
            let mut sel = tx
                .prepare("SELECT track_key, file_path FROM downloads WHERE status = 'completed'")
                .map_err(|e| e.to_string())?;
            let rows = sel
                .query_map([], |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)))
                .map_err(|e| e.to_string())?;
            for r in rows.flatten() {
                if Path::new(&r.1).exists() {
                    completed.insert(r.0);
                }
            }
        }

        let mut accepted = Vec::with_capacity(candidates.len());
        {
            let mut ins = tx
                .prepare_cached(
                    "INSERT INTO downloads
                     (track_key, provider, track_id, title, artist, album, cover_url, duration_ms, file_path, format, file_size, status, progress, created_at)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)
                     ON CONFLICT(track_key) DO UPDATE SET
                       file_path = excluded.file_path,
                       format = excluded.format,
                       file_size = excluded.file_size,
                       status = excluded.status,
                       progress = excluded.progress",
                )
                .map_err(|e| e.to_string())?;

            for entry in candidates {
                if completed.contains(&entry.track_key) {
                    continue;
                }
                ins.execute(params![
                    entry.track_key,
                    entry.provider.as_str(),
                    entry.track_id,
                    entry.title,
                    entry.artist,
                    entry.album,
                    entry.cover_url,
                    entry.duration_ms as i64,
                    entry.file_path,
                    entry.format,
                    entry.file_size as i64,
                    entry.status,
                    entry.progress,
                    entry.created_at
                ])
                .map_err(|e| e.to_string())?;
                accepted.push(entry.clone());
            }
        }
        tx.commit().map_err(|e| e.to_string())?;
        Ok(accepted)
    }

    pub fn list_downloads(&self) -> Vec<DownloadEntry> {
        let Ok(conn) = self.conn.lock() else {
            return vec![];
        };
        let Ok(mut stmt) = conn.prepare(
            "SELECT track_key, provider, track_id, title, artist, album, cover_url, duration_ms, file_path, format, file_size, status, progress, created_at
             FROM downloads ORDER BY created_at DESC",
        ) else {
            return vec![];
        };
        let rows = stmt.query_map([], |row| {
            let prov: String = row.get(1)?;
            let dur: i64 = row.get(7)?;
            let size: i64 = row.get(10)?;
            Ok(DownloadEntry {
                track_key: row.get(0)?,
                provider: MetadataProviderId::from_str(&prov),
                track_id: row.get(2)?,
                title: row.get(3)?,
                artist: row.get(4)?,
                album: row.get(5)?,
                cover_url: row.get(6)?,
                duration_ms: dur.max(0) as u64,
                file_path: row.get(8)?,
                format: row.get(9)?,
                file_size: size.max(0) as u64,
                status: row.get(11)?,
                progress: row.get(12)?,
                created_at: row.get(13)?,
            })
        });
        match rows {
            Ok(iter) => iter.filter_map(|r| r.ok()).collect(),
            Err(_) => vec![],
        }
    }

    pub fn get_completed_download_path(&self, track_key: &str) -> Option<String> {
        let conn = self.conn.lock().ok()?;
        let path: Option<String> = conn
            .query_row(
                "SELECT file_path FROM downloads WHERE track_key = ?1 AND status = 'completed'",
                params![track_key],
                |row| row.get(0),
            )
            .optional()
            .ok()
            .flatten();
        path.filter(|p| Path::new(p).exists())
    }

    pub fn find_completed_download_for_track(
        &self,
        track: &Track,
    ) -> Option<(String, Option<AudioMatchCandidate>)> {
        let match_cand = self.get_track_match(track.provider, &track.id);
        let direct_key = track.key();
        if let Some(path) = self.get_completed_download_path(&direct_key) {
            return Some((path, match_cand));
        }

        let candidate_vid = track
            .yt_video_id
            .clone()
            .or_else(|| {
                if track.provider == MetadataProviderId::Ytmusic {
                    Some(track.id.clone())
                } else {
                    None
                }
            })
            .or_else(|| match_cand.as_ref().map(|m| m.video_id.clone()));

        let conn = self.conn.lock().ok()?;

        if let Some(ref vid) = candidate_vid {
            let yt_key = format!("ytmusic:{vid}");
            if let Some(path) = conn
                .query_row(
                    "SELECT file_path FROM downloads WHERE track_key = ?1 AND status = 'completed'",
                    params![yt_key],
                    |row| row.get::<_, String>(0),
                )
                .optional()
                .ok()
                .flatten()
                .filter(|p| Path::new(p).exists())
            {
                return Some((path, match_cand));
            }

            if let Some(path) = conn
                .query_row(
                    "SELECT d.file_path
                     FROM downloads d
                     JOIN track_matches tm
                       ON d.provider = tm.provider AND d.track_id = tm.track_id
                     WHERE tm.youtube_id = ?1 AND d.status = 'completed'
                     LIMIT 1",
                    params![vid],
                    |row| row.get::<_, String>(0),
                )
                .optional()
                .ok()
                .flatten()
                .filter(|p| Path::new(p).exists())
            {
                return Some((path, match_cand));
            }
        }

        let norm_title = normalize_lookup_text(&track.title);
        let norm_artist = normalize_lookup_text(track.primary_artist());
        if norm_title.is_empty() || norm_artist.is_empty() {
            return None;
        }

        let mut stmt = conn
            .prepare("SELECT title, artist, file_path FROM downloads WHERE status = 'completed'")
            .ok()?;
        let rows = stmt
            .query_map([], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                ))
            })
            .ok()?;

        for row in rows.flatten() {
            let (dl_title, dl_artist, path) = row;
            if !Path::new(&path).exists() {
                continue;
            }
            if normalize_lookup_text(&dl_title) == norm_title {
                let norm_dl_artist = normalize_lookup_text(&dl_artist);
                if norm_dl_artist == norm_artist
                    || norm_dl_artist.contains(&norm_artist)
                    || norm_artist.contains(&norm_dl_artist)
                {
                    return Some((path, match_cand));
                }
            }
        }

        None
    }

    pub fn delete_download(&self, track_key: &str) -> Result<(), String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        let path: Option<String> = conn
            .query_row(
                "SELECT file_path FROM downloads WHERE track_key = ?1",
                params![track_key],
                |row| row.get(0),
            )
            .optional()
            .map_err(|e| e.to_string())?;
        if let Some(p) = path {
            let _ = std::fs::remove_file(&p);
            let _ = std::fs::remove_file(format!("{p}.part"));
        }
        conn.execute("DELETE FROM downloads WHERE track_key = ?1", params![track_key])
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn is_collection_synced(&self, collection_key: &str) -> bool {
        let Ok(conn) = self.conn.lock() else {
            return false;
        };
        conn.query_row(
            "SELECT 1 FROM synced_collections WHERE collection_key = ?1",
            params![collection_key],
            |_| Ok(true),
        )
        .optional()
        .ok()
        .flatten()
        .unwrap_or(false)
    }

    pub fn set_collection_synced(&self, collection_key: &str, synced: bool) -> Result<(), String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        if synced {
            conn.execute(
                "INSERT INTO synced_collections (collection_key, synced_at) VALUES (?1, ?2)
                 ON CONFLICT(collection_key) DO UPDATE SET synced_at = excluded.synced_at",
                params![collection_key, unix_now()],
            )
            .map_err(|e| e.to_string())?;
        } else {
            conn.execute(
                "DELETE FROM synced_collections WHERE collection_key = ?1",
                params![collection_key],
            )
            .map_err(|e| e.to_string())?;
        }
        Ok(())
    }

    pub fn list_synced_collections(&self) -> Vec<String> {
        let Ok(conn) = self.conn.lock() else {
            return vec![];
        };
        let Ok(mut stmt) = conn.prepare("SELECT collection_key FROM synced_collections") else {
            return vec![];
        };
        let out = match stmt.query_map([], |row| row.get(0)) {
            Ok(iter) => iter.filter_map(|r| r.ok()).collect(),
            Err(_) => vec![],
        };
        out
    }

    pub fn record_play(&self, track_key: &str) {
        if let Ok(conn) = self.conn.lock() {
            let _ = conn.execute(
                "INSERT INTO play_history (track_key, play_count, last_played_at)
                 VALUES (?1, 1, ?2)
                 ON CONFLICT(track_key) DO UPDATE SET
                   play_count = play_history.play_count + 1,
                   last_played_at = excluded.last_played_at",
                params![track_key, unix_now()],
            );
        }
    }

    pub fn record_play_event(&self, track: &Track) {
        let key = track.key();
        let artist = track.primary_artist().to_string();
        let album = track.album.as_ref().map(|a| a.name.clone());
        let cover = track
            .cover_url
            .clone()
            .or_else(|| track.album.as_ref().and_then(|a| a.cover_url.clone()));
        if let Ok(conn) = self.conn.lock() {
            let _ = conn.execute(
                "INSERT INTO play_events (track_key, title, artist, album, cover_url, duration_ms, played_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                params![
                    key,
                    track.title,
                    artist,
                    album,
                    cover,
                    track.duration_ms.min(i64::MAX as u64) as i64,
                    unix_now()
                ],
            );
        }
    }

    pub fn record_usage_event(&self, kind: &str, value: &str) {
        if !matches!(kind, "mp3_skin" | "scene" | "theme") {
            return;
        }
        let cleaned: String = value.trim().chars().take(120).collect();
        if cleaned.is_empty() {
            return;
        }
        if let Ok(conn) = self.conn.lock() {
            let _ = conn.execute(
                "INSERT INTO spotmel_usage_events (kind, value, used_at) VALUES (?1, ?2, ?3)",
                params![kind, cleaned, unix_now()],
            );
        }
    }

    pub fn compute_profile_stats(&self, range: &str) -> ProfileStats {
        enum RangeFilter {
            Cutoff(i64),
            Month(String),
            Year(String),
        }

        let now = unix_now();
        let (normalized_range, filter, target_year_override): (String, RangeFilter, Option<String>) =
            if let Some(m) = range.strip_prefix("month:") {
                let parts: Vec<&str> = m.split('-').collect();
                let valid = parts.len() == 2
                    && parts[0].len() == 4
                    && parts[0].chars().all(|c| c.is_ascii_digit())
                    && parts[1].len() == 2
                    && matches!(parts[1].parse::<u32>(), Ok(1..=12));
                if valid {
                    (
                        format!("month:{m}"),
                        RangeFilter::Month(m.to_string()),
                        Some(parts[0].to_string()),
                    )
                } else {
                    ("all".to_string(), RangeFilter::Cutoff(0), None)
                }
            } else if let Some(y) = range.strip_prefix("year:") {
                if y.len() == 4 && y.chars().all(|c| c.is_ascii_digit()) {
                    (
                        format!("year:{y}"),
                        RangeFilter::Year(y.to_string()),
                        Some(y.to_string()),
                    )
                } else {
                    ("all".to_string(), RangeFilter::Cutoff(0), None)
                }
            } else if range == "7d" {
                ("7d".to_string(), RangeFilter::Cutoff(now - 7 * 86_400), None)
            } else if range == "30d" {
                ("30d".to_string(), RangeFilter::Cutoff(now - 30 * 86_400), None)
            } else {
                ("all".to_string(), RangeFilter::Cutoff(0), None)
            };

        let known = self.list_known_tracks_map();
        let mut total_plays: u32 = 0;
        let mut total_ms: u64 = 0;
        let mut track_counts: HashMap<String, u32> = HashMap::new();
        let mut track_meta: HashMap<String, Track> = HashMap::new();
        let mut artist_counts: HashMap<String, (u32, Option<String>)> = HashMap::new();
        let mut album_counts: HashMap<(String, String), (u32, Option<String>)> = HashMap::new();
        let mut hour_buckets = [0u32; 24];
        let mut day_set: HashSet<i64> = HashSet::new();
        let mut event_counts_by_key: HashMap<String, u32> = HashMap::new();
        let mut monthly_plays = vec![0u32; 12];
        let mut available_months: Vec<String> = Vec::new();
        let mut top_mp3_skin: Option<String> = None;
        let mut top_mp3_skin_count: u32 = 0;
        let mut top_backdrop: Option<String> = None;
        let mut top_backdrop_count: u32 = 0;
        let mut top_theme: Option<String> = None;

        if let Ok(conn) = self.conn.lock() {
            let (where_sql, bind_param_str, bind_cutoff): (&str, Option<String>, i64) = match &filter {
                RangeFilter::Cutoff(c) => ("played_at >= ?1", None, *c),
                RangeFilter::Month(ym) => (
                    "strftime('%Y-%m', played_at, 'unixepoch', 'localtime') = ?1",
                    Some(ym.clone()),
                    0,
                ),
                RangeFilter::Year(y) => (
                    "strftime('%Y', played_at, 'unixepoch', 'localtime') = ?1",
                    Some(y.clone()),
                    0,
                ),
            };

            let sql = format!(
                "SELECT track_key, title, artist, album, cover_url, duration_ms,
                        strftime('%Y-%m-%d', played_at, 'unixepoch', 'localtime') AS local_day,
                        CAST(strftime('%H', played_at, 'unixepoch', 'localtime') AS INTEGER) AS local_hour
                 FROM play_events
                 WHERE {where_sql}
                 ORDER BY played_at DESC"
            );

            if let Ok(mut stmt) = conn.prepare(&sql) {
                let mut process_row =
                    |key: String,
                     title: String,
                     artist: String,
                     album: Option<String>,
                     cover: Option<String>,
                     dur_ms: i64,
                     day_opt: Option<String>,
                     hour_opt: Option<i64>| {
                        let dur = dur_ms.max(0) as u64;
                        total_plays = total_plays.saturating_add(1);
                        total_ms = total_ms.saturating_add(if dur > 0 { dur } else { 180_000 });
                        *event_counts_by_key.entry(key.clone()).or_insert(0) += 1;
                        *track_counts.entry(key.clone()).or_insert(0) += 1;

                        let resolved_track = track_meta
                            .entry(key.clone())
                            .or_insert_with(|| {
                                if let Some(k_track) = known.get(&key) {
                                    return k_track.clone();
                                }
                                let (prov, raw_id) = key
                                    .split_once(':')
                                    .unwrap_or(("ytmusic", key.as_str()));
                                Track {
                                    id: raw_id.to_string(),
                                    provider: MetadataProviderId::from_str(prov),
                                    title: title.clone(),
                                    artists: vec![ArtistRef {
                                        id: String::new(),
                                        name: artist.clone(),
                                    }],
                                    album: album.as_ref().map(|a| AlbumRef {
                                        id: String::new(),
                                        name: a.clone(),
                                        cover_url: cover.clone(),
                                    }),
                                    duration_ms: dur,
                                    cover_url: cover.clone(),
                                    isrc: None,
                                    explicit: false,
                                    external_uri: None,
                                    local_path: None,
                                    yt_video_id: (prov == "ytmusic")
                                        .then(|| raw_id.to_string()),
                                }
                            })
                            .clone();

                        let art_name = resolved_track.primary_artist().to_string();
                        if !art_name.trim().is_empty() && art_name != "Artista desconocido" {
                            let entry = artist_counts
                                .entry(art_name)
                                .or_insert((0, resolved_track.cover_url.clone()));
                            entry.0 = entry.0.saturating_add(1);
                            if entry.1.is_none() {
                                entry.1 = resolved_track.cover_url.clone();
                            }
                        }

                        if let Some(alb_name) = resolved_track
                            .album
                            .as_ref()
                            .map(|a| a.name.clone())
                            .or(album)
                            .filter(|s| !s.trim().is_empty())
                        {
                            let alb_cover = resolved_track
                                .album
                                .as_ref()
                                .and_then(|a| a.cover_url.clone())
                                .or_else(|| resolved_track.cover_url.clone());
                            let entry = album_counts
                                .entry((alb_name, resolved_track.primary_artist().to_string()))
                                .or_insert((0, alb_cover.clone()));
                            entry.0 = entry.0.saturating_add(1);
                            if entry.1.is_none() {
                                entry.1 = alb_cover;
                            }
                        }

                        if let Some(h) = hour_opt {
                            if (0..24).contains(&h) {
                                hour_buckets[h as usize] = hour_buckets[h as usize].saturating_add(1);
                            }
                        }
                        if let Some(day_str) = day_opt.and_then(|s| parse_civil_day(&s)) {
                            day_set.insert(day_str);
                        }
                    };

                if let Some(ref param_s) = bind_param_str {
                    if let Ok(rows) = stmt.query_map(params![param_s], |row| {
                        Ok((
                            row.get::<_, String>(0)?,
                            row.get::<_, String>(1)?,
                            row.get::<_, String>(2)?,
                            row.get::<_, Option<String>>(3)?,
                            row.get::<_, Option<String>>(4)?,
                            row.get::<_, i64>(5)?,
                            row.get::<_, Option<String>>(6)?,
                            row.get::<_, Option<i64>>(7)?,
                        ))
                    }) {
                        for row in rows.flatten() {
                            process_row(row.0, row.1, row.2, row.3, row.4, row.5, row.6, row.7);
                        }
                    }
                } else if let Ok(rows) = stmt.query_map(params![bind_cutoff], |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, String>(2)?,
                        row.get::<_, Option<String>>(3)?,
                        row.get::<_, Option<String>>(4)?,
                        row.get::<_, i64>(5)?,
                        row.get::<_, Option<String>>(6)?,
                        row.get::<_, Option<i64>>(7)?,
                    ))
                }) {
                    for row in rows.flatten() {
                        process_row(row.0, row.1, row.2, row.3, row.4, row.5, row.6, row.7);
                    }
                }
            }

            let target_year = target_year_override.unwrap_or_else(|| {
                conn.query_row("SELECT strftime('%Y', 'now', 'localtime')", [], |r| {
                    r.get::<_, String>(0)
                })
                .unwrap_or_else(|_| "2026".to_string())
            });

            if let Ok(mut stmt_m) = conn.prepare(
                "SELECT CAST(strftime('%m', played_at, 'unixepoch', 'localtime') AS INTEGER) AS mo, COUNT(*)
                 FROM play_events
                 WHERE strftime('%Y', played_at, 'unixepoch', 'localtime') = ?1
                 GROUP BY mo",
            ) {
                if let Ok(rows) = stmt_m.query_map(params![&target_year], |r| {
                    Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?))
                }) {
                    for (mo, cnt) in rows.flatten() {
                        if (1..=12).contains(&mo) {
                            monthly_plays[(mo - 1) as usize] = cnt.max(0) as u32;
                        }
                    }
                }
            }

            if let Ok(mut stmt_avail) = conn.prepare(
                "SELECT DISTINCT strftime('%Y-%m', played_at, 'unixepoch', 'localtime') AS ym
                 FROM play_events
                 WHERE ym IS NOT NULL
                 ORDER BY ym DESC
                 LIMIT 24",
            ) {
                if let Ok(rows) = stmt_avail.query_map([], |r| r.get::<_, String>(0)) {
                    available_months.extend(rows.flatten());
                }
            }
            if let Ok(cur_ym) =
                conn.query_row("SELECT strftime('%Y-%m', 'now', 'localtime')", [], |r| {
                    r.get::<_, String>(0)
                })
            {
                if !available_months.contains(&cur_ym) {
                    available_months.insert(0, cur_ym);
                }
            }

            let usage_where = match &filter {
                RangeFilter::Cutoff(_) => "used_at >= ?2",
                RangeFilter::Month(_) => "strftime('%Y-%m', used_at, 'unixepoch', 'localtime') = ?2",
                RangeFilter::Year(_) => "strftime('%Y', used_at, 'unixepoch', 'localtime') = ?2",
            };
            let usage_sql = format!(
                "SELECT value, COUNT(*) AS cnt
                 FROM spotmel_usage_events
                 WHERE kind = ?1 AND {usage_where}
                 GROUP BY value
                 ORDER BY cnt DESC, MAX(used_at) DESC
                 LIMIT 1"
            );
            let mut query_top_usage = |kind_key: &str| -> (Option<String>, u32) {
                let Ok(mut st_u) = conn.prepare(&usage_sql) else {
                    return (None, 0);
                };
                let res = if let Some(ref ps) = bind_param_str {
                    st_u.query_row(params![kind_key, ps], |r| {
                        Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?))
                    })
                    .optional()
                } else {
                    st_u.query_row(params![kind_key, bind_cutoff], |r| {
                        Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?))
                    })
                    .optional()
                };
                match res {
                    Ok(Some((v, c))) => (Some(v), c.max(0) as u32),
                    _ => (None, 0),
                }
            };

            let (s_val, s_cnt) = query_top_usage("mp3_skin");
            top_mp3_skin = s_val;
            top_mp3_skin_count = s_cnt;
            let (b_val, b_cnt) = query_top_usage("scene");
            top_backdrop = b_val;
            top_backdrop_count = b_cnt;
            let (t_val, _) = query_top_usage("theme");
            top_theme = t_val;
        }

        // Merge pre-telemetry legacy plays from play_history when viewing All Time
        if normalized_range == "all" {
            for (key, hist_count, last_ts) in self.list_top_played_keys(100) {
                let recorded = event_counts_by_key.get(&key).copied().unwrap_or(0);
                let hist_u32 = hist_count.max(0) as u32;
                if hist_u32 > recorded {
                    let extra = hist_u32 - recorded;
                    total_plays = total_plays.saturating_add(extra);
                    if let Some(k_track) = known.get(&key) {
                        let dur = if k_track.duration_ms > 0 {
                            k_track.duration_ms
                        } else {
                            195_000
                        };
                        total_ms = total_ms.saturating_add(dur * (extra as u64));
                        *track_counts.entry(key.clone()).or_insert(0) += extra;
                        track_meta.entry(key.clone()).or_insert_with(|| k_track.clone());
                        let art_name = k_track.primary_artist().to_string();
                        if !art_name.trim().is_empty() && art_name != "Artista desconocido" {
                            let entry = artist_counts
                                .entry(art_name)
                                .or_insert((0, k_track.cover_url.clone()));
                            entry.0 = entry.0.saturating_add(extra);
                        }
                        if let Some(ref alb) = k_track.album {
                            if !alb.name.trim().is_empty() {
                                let alb_cover = alb
                                    .cover_url
                                    .clone()
                                    .or_else(|| k_track.cover_url.clone());
                                let entry = album_counts
                                    .entry((alb.name.clone(), k_track.primary_artist().to_string()))
                                    .or_insert((0, alb_cover));
                                entry.0 = entry.0.saturating_add(extra);
                            }
                        }
                    } else {
                        total_ms = total_ms.saturating_add(195_000 * (extra as u64));
                    }
                    if last_ts > 0 {
                        day_set.insert(last_ts / 86_400);
                    }
                }
            }
        }

        let mut top_tracks: Vec<RankedTrackStat> = track_counts
            .into_iter()
            .filter_map(|(k, count)| {
                track_meta.get(&k).map(|t| RankedTrackStat {
                    track: t.clone(),
                    play_count: count,
                })
            })
            .collect();
        top_tracks.sort_by(|a, b| b.play_count.cmp(&a.play_count));
        top_tracks.truncate(8);

        let unique_artists = artist_counts.len() as u32;
        let mut top_artists: Vec<RankedArtistStat> = artist_counts
            .into_iter()
            .map(|(name, (play_count, cover_url))| RankedArtistStat {
                name,
                play_count,
                cover_url,
            })
            .collect();
        top_artists.sort_by(|a, b| b.play_count.cmp(&a.play_count));
        top_artists.truncate(6);

        let mut top_albums: Vec<RankedAlbumStat> = album_counts
            .into_iter()
            .map(|((name, artist), (play_count, cover_url))| RankedAlbumStat {
                name,
                artist,
                cover_url,
                play_count,
            })
            .collect();
        top_albums.sort_by(|a, b| b.play_count.cmp(&a.play_count));
        top_albums.truncate(6);

        let mut liked_keys: HashSet<String> = self
            .list_local_likes()
            .into_iter()
            .map(|t| t.key())
            .collect();
        if let Some(cached) = self
            .get_setting("spotify_liked_cache")
            .and_then(|raw| serde_json::from_str::<Vec<Track>>(&raw).ok())
        {
            for t in cached {
                liked_keys.insert(t.key());
            }
        }

        let downloaded_count = self
            .list_downloads()
            .into_iter()
            .filter(|d| d.status == "completed")
            .count() as u32;

        let peak_hour = hour_buckets
            .iter()
            .enumerate()
            .max_by_key(|(_, &c)| c)
            .filter(|(_, &c)| c > 0)
            .map(|(h, _)| h as u8)
            .unwrap_or(20);

        let mut days: Vec<i64> = day_set.into_iter().collect();
        days.sort_unstable();
        let active_days = days.len() as u32;
        let mut best_streak = 0u32;
        let mut cur_streak = 0u32;
        let mut prev_day: Option<i64> = None;
        for d in days {
            if prev_day.map(|p| d == p + 1).unwrap_or(false) {
                cur_streak += 1;
            } else {
                cur_streak = 1;
            }
            best_streak = best_streak.max(cur_streak);
            prev_day = Some(d);
        }

        let unique_tracks = track_meta.len() as u32;
        let total_minutes = (total_ms / 60_000) as u32;
        let vibe_code = if total_plays == 0 {
            "chill"
        } else if peak_hour >= 22 || peak_hour < 5 {
            "night_owl"
        } else if (5..11).contains(&peak_hour) {
            "early_bird"
        } else if unique_artists >= 12 && total_plays >= 20 {
            "explorer"
        } else if total_plays >= 30 || total_minutes >= 90 {
            "nonstop"
        } else {
            "chill"
        }
        .to_string();

        ProfileStats {
            range: normalized_range.to_string(),
            total_plays,
            total_minutes,
            unique_tracks,
            unique_artists,
            liked_count: liked_keys.len() as u32,
            downloaded_count,
            peak_hour,
            active_days,
            streak_days: best_streak,
            vibe_code,
            top_tracks,
            top_artists,
            top_albums,
            top_mp3_skin,
            top_mp3_skin_count,
            top_backdrop,
            top_backdrop_count,
            top_theme,
            monthly_plays,
            available_months,
        }
    }

    pub fn get_play_recency_map(&self) -> HashMap<String, i64> {
        let mut map = HashMap::new();
        let Ok(conn) = self.conn.lock() else {
            return map;
        };
        let Ok(mut stmt) = conn.prepare("SELECT track_key, last_played_at FROM play_history") else {
            return map;
        };
        if let Ok(rows) = stmt.query_map([], |row| Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?))) {
            for row in rows.flatten() {
                map.insert(row.0, row.1);
            }
        }
        map
    }

    pub fn list_top_played_keys(&self, limit: usize) -> Vec<(String, i64, i64)> {
        let Ok(conn) = self.conn.lock() else {
            return vec![];
        };
        let Ok(mut stmt) = conn.prepare(
            "SELECT track_key, play_count, last_played_at
             FROM play_history
             ORDER BY play_count DESC, last_played_at DESC
             LIMIT ?1",
        ) else {
            return vec![];
        };
        let out = match stmt.query_map(params![limit.max(1) as i64], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, i64>(1)?,
                row.get::<_, i64>(2)?,
            ))
        }) {
            Ok(iter) => iter.filter_map(|r| r.ok()).collect(),
            Err(_) => vec![],
        };
        out
    }

    pub fn list_known_tracks_map(&self) -> HashMap<String, Track> {
        let mut map = HashMap::new();

        for t in self.list_local_tracks() {
            map.insert(t.key(), t);
        }

        for d in self.list_downloads() {
            if d.status == "completed" {
                let exists = std::path::Path::new(&d.file_path).exists();
                let key = d.track_key.clone();
                map.entry(key).or_insert_with(|| Track {
                    id: d.track_id.clone(),
                    provider: d.provider,
                    title: d.title.clone(),
                    artists: vec![ArtistRef {
                        id: String::new(),
                        name: d.artist.clone(),
                    }],
                    album: d.album.as_ref().map(|name| AlbumRef {
                        id: String::new(),
                        name: name.clone(),
                        cover_url: d.cover_url.clone(),
                    }),
                    duration_ms: d.duration_ms,
                    cover_url: d.cover_url.clone(),
                    isrc: None,
                    explicit: false,
                    external_uri: None,
                    local_path: if exists { Some(d.file_path.clone()) } else { None },
                    yt_video_id: (d.provider == MetadataProviderId::Ytmusic).then(|| d.track_id.clone()),
                });
            }
        }

        if let Some(cached) = self
            .get_setting("spotify_liked_cache")
            .and_then(|raw| serde_json::from_str::<Vec<Track>>(&raw).ok())
        {
            for t in cached {
                map.insert(t.key(), t);
            }
        }

        for t in self.list_local_likes() {
            map.insert(t.key(), t);
        }

        map
    }

    pub fn get_cached_lyrics(&self, cache_key: &str) -> Option<LyricsData> {
        let conn = self.conn.lock().ok()?;
        let raw: Option<String> = conn
            .query_row(
                "SELECT payload_json FROM lyrics_cache WHERE cache_key = ?1",
                params![cache_key],
                |row| row.get(0),
            )
            .optional()
            .ok()
            .flatten();
        raw.and_then(|s| serde_json::from_str(&s).ok())
    }

    pub fn save_cached_lyrics(&self, cache_key: &str, data: &LyricsData) {
        if let Ok(json) = serde_json::to_string(data) {
            if let Ok(conn) = self.conn.lock() {
                let _ = conn.execute(
                    "INSERT INTO lyrics_cache (cache_key, payload_json, updated_at)
                     VALUES (?1, ?2, ?3)
                     ON CONFLICT(cache_key) DO UPDATE SET
                       payload_json = excluded.payload_json,
                       updated_at = excluded.updated_at",
                    params![cache_key, json, unix_now()],
                );
            }
        }
    }

    pub fn save_queue_state(&self, state_json: &str) {
        if let Ok(conn) = self.conn.lock() {
            let _ = conn.execute(
                "INSERT INTO queue_state (id, state_json) VALUES (1, ?1)
                 ON CONFLICT(id) DO UPDATE SET state_json = excluded.state_json",
                params![state_json],
            );
        }
    }

    pub fn load_queue_state(&self) -> Option<String> {
        let conn = self.conn.lock().ok()?;
        conn.query_row("SELECT state_json FROM queue_state WHERE id = 1", [], |row| {
            row.get(0)
        })
        .optional()
        .ok()
        .flatten()
    }

    pub fn add_recent_search(&self, query: &str) {
        let trimmed = query.trim();
        if trimmed.is_empty() {
            return;
        }
        if let Ok(conn) = self.conn.lock() {
            let _ = conn.execute(
                "INSERT INTO recent_searches (query, searched_at) VALUES (?1, ?2)
                 ON CONFLICT(query) DO UPDATE SET searched_at = excluded.searched_at",
                params![trimmed, unix_now()],
            );
        }
    }

    pub fn list_recent_searches(&self) -> Vec<String> {
        let Ok(conn) = self.conn.lock() else {
            return vec![];
        };
        let Ok(mut stmt) = conn.prepare(
            "SELECT query FROM recent_searches ORDER BY searched_at DESC LIMIT 12",
        ) else {
            return vec![];
        };
        let out = match stmt.query_map([], |row| row.get(0)) {
            Ok(iter) => iter.filter_map(|r| r.ok()).collect(),
            Err(_) => vec![],
        };
        out
    }

    pub fn clear_recent_searches(&self) {
        if let Ok(conn) = self.conn.lock() {
            let _ = conn.execute("DELETE FROM recent_searches", []);
        }
    }

    pub fn toggle_local_like(&self, track: &Track) -> Result<bool, String> {
        let key = track.key();
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        let exists: bool = conn
            .query_row(
                "SELECT 1 FROM liked_local WHERE track_key = ?1",
                params![key],
                |_| Ok(true),
            )
            .optional()
            .map_err(|e| e.to_string())?
            .unwrap_or(false);
        if exists {
            conn.execute("DELETE FROM liked_local WHERE track_key = ?1", params![key])
                .map_err(|e| e.to_string())?;
            Ok(false)
        } else {
            let json = serde_json::to_string(track).map_err(|e| e.to_string())?;
            conn.execute(
                "INSERT INTO liked_local (track_key, track_json, liked_at) VALUES (?1, ?2, ?3)",
                params![key, json, unix_now()],
            )
            .map_err(|e| e.to_string())?;
            Ok(true)
        }
    }

    pub fn list_local_likes(&self) -> Vec<Track> {
        let Ok(conn) = self.conn.lock() else {
            return vec![];
        };
        let Ok(mut stmt) =
            conn.prepare("SELECT track_json FROM liked_local ORDER BY liked_at DESC")
        else {
            return vec![];
        };
        let out = match stmt.query_map([], |row| row.get::<_, String>(0)) {
            Ok(iter) => iter
                .filter_map(|r| r.ok())
                .filter_map(|raw| serde_json::from_str::<Track>(&raw).ok())
                .collect(),
            Err(_) => vec![],
        };
        out
    }

    pub fn is_local_liked(&self, track_key: &str) -> bool {
        let Ok(conn) = self.conn.lock() else {
            return false;
        };
        conn.query_row(
            "SELECT 1 FROM liked_local WHERE track_key = ?1",
            params![track_key],
            |_| Ok(true),
        )
        .optional()
        .ok()
        .flatten()
        .unwrap_or(false)
    }

    pub fn create_local_playlist(
        &self,
        name: &str,
        initial_tracks: Vec<Track>,
    ) -> Result<PlaylistDetail, String> {
        let id = format!("local_{}", unix_now_ms());
        let cover_url = initial_tracks.first().and_then(|t| t.cover_url.clone());
        let tracks_json = serde_json::to_string(&initial_tracks).map_err(|e| e.to_string())?;
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        conn.execute(
            "INSERT INTO local_playlists (id, name, description, tracks_json, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![id, name, "Playlist local de SpotMel", tracks_json, unix_now()],
        )
        .map_err(|e| e.to_string())?;
        Ok(PlaylistDetail {
            summary: PlaylistSummary {
                id,
                provider: MetadataProviderId::Local,
                name: name.to_string(),
                description: Some("Playlist local de SpotMel".to_string()),
                owner: Some("Tú".to_string()),
                cover_url,
                track_count: Some(initial_tracks.len() as u32),
                is_local: true,
            },
            tracks: initial_tracks,
        })
    }

    pub fn list_local_playlists(&self) -> Vec<PlaylistSummary> {
        let Ok(conn) = self.conn.lock() else {
            return vec![];
        };
        let Ok(mut stmt) = conn.prepare(
            "SELECT id, name, description, tracks_json FROM local_playlists ORDER BY updated_at DESC",
        ) else {
            return vec![];
        };
        let rows = stmt.query_map([], |row| {
            let id: String = row.get(0)?;
            let name: String = row.get(1)?;
            let description: Option<String> = row.get(2)?;
            let tracks_raw: String = row.get(3)?;
            let tracks: Vec<Track> = serde_json::from_str(&tracks_raw).unwrap_or_default();
            Ok(PlaylistSummary {
                id,
                provider: MetadataProviderId::Local,
                name,
                description,
                owner: Some("Tú".to_string()),
                cover_url: tracks.first().and_then(|t| t.cover_url.clone()),
                track_count: Some(tracks.len() as u32),
                is_local: true,
            })
        });
        match rows {
            Ok(iter) => iter.filter_map(|r| r.ok()).collect(),
            Err(_) => vec![],
        }
    }

    pub fn get_local_playlist(&self, id: &str) -> Result<PlaylistDetail, String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        conn.query_row(
            "SELECT name, description, tracks_json FROM local_playlists WHERE id = ?1",
            params![id],
            |row| {
                let name: String = row.get(0)?;
                let description: Option<String> = row.get(1)?;
                let tracks_raw: String = row.get(2)?;
                let tracks: Vec<Track> = serde_json::from_str(&tracks_raw).unwrap_or_default();
                Ok(PlaylistDetail {
                    summary: PlaylistSummary {
                        id: id.to_string(),
                        provider: MetadataProviderId::Local,
                        name,
                        description,
                        owner: Some("Tú".to_string()),
                        cover_url: tracks.first().and_then(|t| t.cover_url.clone()),
                        track_count: Some(tracks.len() as u32),
                        is_local: true,
                    },
                    tracks,
                })
            },
        )
        .map_err(|e| format!("Playlist local no encontrada: {e}"))
    }

    pub fn add_tracks_to_local_playlist(
        &self,
        id: &str,
        new_tracks: Vec<Track>,
    ) -> Result<PlaylistDetail, String> {
        let mut detail = self.get_local_playlist(id)?;
        for t in new_tracks {
            if !detail.tracks.iter().any(|existing| existing.key() == t.key()) {
                detail.tracks.push(t);
            }
        }
        let tracks_json = serde_json::to_string(&detail.tracks).map_err(|e| e.to_string())?;
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        conn.execute(
            "UPDATE local_playlists SET tracks_json = ?1, updated_at = ?2 WHERE id = ?3",
            params![tracks_json, unix_now(), id],
        )
        .map_err(|e| e.to_string())?;
        detail.summary.track_count = Some(detail.tracks.len() as u32);
        detail.summary.cover_url = detail.tracks.first().and_then(|t| t.cover_url.clone());
        Ok(detail)
    }

    pub fn delete_local_playlist(&self, id: &str) -> Result<(), String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        conn.execute("DELETE FROM local_playlists WHERE id = ?1", params![id])
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn replace_local_tracks(&self, tracks: &[Track]) -> Result<(), String> {
        let mut conn = self.conn.lock().map_err(|e| e.to_string())?;
        let tx = conn.transaction().map_err(|e| e.to_string())?;
        tx.execute("DELETE FROM local_tracks", [])
            .map_err(|e| e.to_string())?;
        let now = unix_now();
        for t in tracks {
            if let Some(ref path) = t.local_path {
                let json = serde_json::to_string(t).map_err(|e| e.to_string())?;
                tx.execute(
                    "INSERT INTO local_tracks (file_path, track_json, modified_at) VALUES (?1, ?2, ?3)",
                    params![path, json, now],
                )
                .map_err(|e| e.to_string())?;
            }
        }
        tx.commit().map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn list_local_tracks(&self) -> Vec<Track> {
        let Ok(conn) = self.conn.lock() else {
            return vec![];
        };
        let Ok(mut stmt) =
            conn.prepare("SELECT track_json FROM local_tracks ORDER BY file_path ASC")
        else {
            return vec![];
        };
        let out = match stmt.query_map([], |row| row.get::<_, String>(0)) {
            Ok(iter) => iter
                .filter_map(|r| r.ok())
                .filter_map(|raw| serde_json::from_str::<Track>(&raw).ok())
                .collect(),
            Err(_) => vec![],
        };
        out
    }
}

pub fn unix_now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

pub fn unix_now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn parse_civil_day(date_str: &str) -> Option<i64> {
    let mut parts = date_str.split('-');
    let y: i64 = parts.next()?.parse().ok()?;
    let m: i64 = parts.next()?.parse().ok()?;
    let d: i64 = parts.next()?.parse().ok()?;
    // Howard Hinnant civil-from-days inverse algorithm
    let y_adj = y - if m <= 2 { 1 } else { 0 };
    let era = y_adj.div_euclid(400);
    let yoe = y_adj - era * 400;
    let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    Some(era * 146_097 + doe - 719_468)
}

fn normalize_lookup_text(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut prev_space = true;
    for ch in input.trim().chars().flat_map(|c| c.to_lowercase()) {
        if ch.is_alphanumeric() {
            out.push(ch);
            prev_space = false;
        } else if !prev_space {
            out.push(' ');
            prev_space = true;
        }
    }
    out.trim().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encrypts_sensitive_settings_and_migrates_legacy_plaintext() {
        let base = std::env::temp_dir().join(format!(
            "spotmel_db_test_{}_{}",
            std::process::id(),
            unix_now_ms()
        ));
        let _ = std::fs::remove_dir_all(&base);
        let dl_dir = base.join("downloads");
        let db = Database::open(&base, dl_dir).expect("open db");

        db.set_setting("spotify_sp_dc", "secret_cookie_abc")
            .expect("save secret");
        db.set_setting("accent_theme", "blue")
            .expect("save public setting");

        // Verify SQLite stores ciphertext, not plaintext, for sensitive keys
        let raw_secret: String = {
            let conn = db.conn.lock().unwrap();
            conn.query_row(
                "SELECT value FROM settings WHERE key = 'spotify_sp_dc'",
                [],
                |r| r.get(0),
            )
            .unwrap()
        };
        assert!(raw_secret.starts_with("enc:v1:"));
        assert!(!raw_secret.contains("secret_cookie_abc"));
        assert_eq!(db.get_setting("spotify_sp_dc").as_deref(), Some("secret_cookie_abc"));
        assert_eq!(db.get_setting("accent_theme").as_deref(), Some("blue"));

        // Simulate legacy plaintext row and verify transparent migration on read
        {
            let conn = db.conn.lock().unwrap();
            conn.execute(
                "UPDATE settings SET value = 'legacy_plain_token' WHERE key = 'spotify_sp_dc'",
                [],
            )
            .unwrap();
        }
        assert_eq!(db.get_setting("spotify_sp_dc").as_deref(), Some("legacy_plain_token"));
        let migrated_raw: String = {
            let conn = db.conn.lock().unwrap();
            conn.query_row(
                "SELECT value FROM settings WHERE key = 'spotify_sp_dc'",
                [],
                |r| r.get(0),
            )
            .unwrap()
        };
        assert!(migrated_raw.starts_with("enc:v1:"));

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn records_play_events_and_computes_wrapped_stats() {
        let base = std::env::temp_dir().join(format!(
            "spotmel_stats_test_{}_{}",
            std::process::id(),
            unix_now_ms()
        ));
        let _ = std::fs::remove_dir_all(&base);
        let db = Database::open(&base, base.join("dl")).expect("open db");

        let t1 = Track {
            id: "v1".to_string(),
            provider: MetadataProviderId::Ytmusic,
            title: "De Música Ligera".to_string(),
            artists: vec![ArtistRef {
                id: "ar1".to_string(),
                name: "Soda Stereo".to_string(),
            }],
            album: Some(AlbumRef {
                id: "al1".to_string(),
                name: "Canción Animal".to_string(),
                cover_url: Some("https://example.com/c.jpg".to_string()),
            }),
            duration_ms: 210_000,
            cover_url: Some("https://example.com/c.jpg".to_string()),
            isrc: None,
            explicit: false,
            external_uri: None,
            local_path: None,
            yt_video_id: Some("v1".to_string()),
        };

        db.record_play(&t1.key());
        db.record_play_event(&t1);
        db.record_play(&t1.key());
        db.record_play_event(&t1);

        let stats_7d = db.compute_profile_stats("7d");
        assert_eq!(stats_7d.total_plays, 2);
        assert_eq!(stats_7d.total_minutes, 7);
        assert_eq!(stats_7d.top_tracks.len(), 1);
        assert_eq!(stats_7d.top_tracks[0].play_count, 2);
        assert_eq!(stats_7d.top_artists[0].name, "Soda Stereo");
        assert_eq!(stats_7d.top_albums[0].name, "Canción Animal");
        assert_eq!(stats_7d.active_days, 1);
        assert_eq!(stats_7d.monthly_plays.len(), 12);

        db.record_usage_event("mp3_skin", "atomic");
        db.record_usage_event("mp3_skin", "atomic");
        db.record_usage_event("mp3_skin", "gameboy");
        db.record_usage_event("scene", "rain");
        db.record_usage_event("theme", "pink");

        let cur_ym = stats_7d.available_months.first().expect("current month").clone();
        let cur_year = &cur_ym[0..4];
        let stats_month = db.compute_profile_stats(&format!("month:{cur_ym}"));
        assert_eq!(stats_month.total_plays, 2);
        assert_eq!(stats_month.top_mp3_skin.as_deref(), Some("atomic"));
        assert_eq!(stats_month.top_mp3_skin_count, 2);
        assert_eq!(stats_month.top_backdrop.as_deref(), Some("rain"));
        assert_eq!(stats_month.top_theme.as_deref(), Some("pink"));

        let stats_year = db.compute_profile_stats(&format!("year:{cur_year}"));
        assert_eq!(stats_year.total_plays, 2);
        assert_eq!(stats_year.monthly_plays.iter().sum::<u32>(), 2);

        let _ = std::fs::remove_dir_all(&base);
    }
}
