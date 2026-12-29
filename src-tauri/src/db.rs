use crate::crypto::{is_sensitive_key, SecretStore};
use crate::models::{
    AlbumRef, AppSettings, ArtistRef, AudioMatchCandidate, DownloadEntry, LyricsData,
    LyricsTranslation,
    MetadataProviderId, PlaylistDetail, PlaylistSummary, ProfileStats, RankedAlbumStat,
    RankedArtistStat, RankedTrackStat, ShuffleMode, Track,
};
use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

const LOCAL_COVER_PREFIX: &str = "cvr:";

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalLibraryPayload {
    pub tracks: Vec<Track>,
    pub covers: HashMap<String, String>,
}

fn hash_cover_ref(data_url: &str) -> String {
    let digest = Sha256::digest(data_url.as_bytes());
    let mut out = String::with_capacity(LOCAL_COVER_PREFIX.len() + 24);
    out.push_str(LOCAL_COVER_PREFIX);
    for b in &digest[..12] {
        use std::fmt::Write;
        let _ = write!(&mut out, "{b:02x}");
    }
    out
}

fn strip_duplicate_album_cover(track: &mut Track) {
    if track.cover_url.is_some() {
        if let Some(ref mut al) = track.album {
            if al.cover_url.is_some() && al.cover_url == track.cover_url {
                al.cover_url = None;
            }
        }
    }
}

fn store_local_cover_dedup(
    conn: &Connection,
    track: &mut Track,
    inserted_covers: &mut HashSet<String>,
) -> Result<(), String> {
    strip_duplicate_album_cover(track);
    if let Some(ref raw) = track.cover_url {
        if raw.starts_with("data:") {
            let cover_ref = hash_cover_ref(raw);
            if inserted_covers.insert(cover_ref.clone()) {
                let mut stmt = conn
                    .prepare_cached(
                        "INSERT OR IGNORE INTO local_covers (hash, data_url) VALUES (?1, ?2)",
                    )
                    .map_err(|e| e.to_string())?;
                stmt.execute(params![&cover_ref, raw])
                    .map_err(|e| e.to_string())?;
            }
            track.cover_url = Some(cover_ref);
        }
    }
    if let Some(ref mut al) = track.album {
        if let Some(ref raw) = al.cover_url {
            if raw.starts_with("data:") {
                let cover_ref = hash_cover_ref(raw);
                if inserted_covers.insert(cover_ref.clone()) {
                    let mut stmt = conn
                        .prepare_cached(
                            "INSERT OR IGNORE INTO local_covers (hash, data_url) VALUES (?1, ?2)",
                        )
                        .map_err(|e| e.to_string())?;
                    stmt.execute(params![&cover_ref, raw])
                        .map_err(|e| e.to_string())?;
                }
                al.cover_url = Some(cover_ref);
            }
        }
    }
    Ok(())
}

fn load_covers_map(conn: &Connection, refs: &HashSet<String>) -> HashMap<String, String> {
    let mut map = HashMap::new();
    if refs.is_empty() {
        return map;
    }
    if let Ok(mut stmt) = conn.prepare_cached("SELECT data_url FROM local_covers WHERE hash = ?1") {
        for r in refs {
            if let Ok(Some(data_url)) = stmt.query_row(params![r], |row| row.get::<_, String>(0)).optional() {
                map.insert(r.clone(), data_url);
            }
        }
    }
    map
}

fn collect_cover_refs(tracks: &[Track]) -> HashSet<String> {
    let mut refs = HashSet::new();
    for t in tracks {
        if let Some(ref c) = t.cover_url {
            if c.starts_with(LOCAL_COVER_PREFIX) {
                refs.insert(c.clone());
            }
        }
        if let Some(ref al) = t.album {
            if let Some(ref c) = al.cover_url {
                if c.starts_with(LOCAL_COVER_PREFIX) {
                    refs.insert(c.clone());
                }
            }
        }
    }
    refs
}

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
                duration_retry_done INTEGER NOT NULL DEFAULT 0,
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
                modified_at INTEGER NOT NULL,
                file_sig TEXT NOT NULL DEFAULT ''
            );

            CREATE TABLE IF NOT EXISTS local_covers (
                hash TEXT PRIMARY KEY,
                data_url TEXT NOT NULL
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

        // Idempotent migration for existing installs without local_tracks.file_sig
        let has_file_sig = conn
            .prepare("PRAGMA table_info(local_tracks)")
            .and_then(|mut stmt| {
                let mut found = false;
                let mut rows = stmt.query([])?;
                while let Some(row) = rows.next()? {
                    if row.get::<_, String>(1).ok().as_deref() == Some("file_sig") {
                        found = true;
                        break;
                    }
                }
                Ok(found)
            })
            .unwrap_or(false);
        if !has_file_sig {
            conn.execute(
                "ALTER TABLE local_tracks ADD COLUMN file_sig TEXT NOT NULL DEFAULT ''",
                [],
            )
            .map_err(|e| e.to_string())?;
        }

        let has_duration_retry = conn
            .prepare("PRAGMA table_info(track_matches)")
            .and_then(|mut stmt| {
                let mut found = false;
                let mut rows = stmt.query([])?;
                while let Some(row) = rows.next()? {
                    if row.get::<_, String>(1).ok().as_deref() == Some("duration_retry_done") {
                        found = true;
                        break;
                    }
                }
                Ok(found)
            })
            .unwrap_or(false);
        if !has_duration_retry {
            conn.execute(
                "ALTER TABLE track_matches ADD COLUMN duration_retry_done INTEGER NOT NULL DEFAULT 0",
                [],
            )
            .map_err(|e| e.to_string())?;
        }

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
        let ytmusic_logged_in = self
            .get_setting("ytmusic_cookie")
            .map(|c| !c.trim().is_empty())
            .unwrap_or(false)
            && self
                .get_setting("ytmusic_sapisid")
                .map(|s| !s.trim().is_empty())
                .unwrap_or(false);
        let ytmusic_user_name = self
            .get_setting("ytmusic_user_name")
            .filter(|s| !s.trim().is_empty());
        let ytmusic_user_image = self
            .get_setting("ytmusic_user_image")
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
        let download_only_wifi = self
            .get_setting("download_only_wifi")
            .map(|v| v == "true")
            .unwrap_or(false);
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
            ytmusic_logged_in,
            ytmusic_user_name,
            ytmusic_user_image,
            local_user_name,
            local_user_bio,
            local_user_avatar,
            audio_quality,
            download_dir,
            local_music_dirs,
            offline_mode,
            auto_download_liked,
            download_only_wifi,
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
        self.get_track_match_with_retry_flag(provider, track_id)
            .map(|(candidate, _)| candidate)
    }

    pub fn get_track_match_with_retry_flag(
        &self,
        provider: MetadataProviderId,
        track_id: &str,
    ) -> Option<(AudioMatchCandidate, bool)> {
        let conn = self.conn.lock().ok()?;
        conn.query_row(
            "SELECT youtube_id, title, uploader, duration_ms, thumbnail_url, confidence, user_pinned, duration_retry_done
             FROM track_matches WHERE provider = ?1 AND track_id = ?2",
            params![provider.as_str(), track_id],
            |row| {
                let uploader: String = row.get(2)?;
                let is_topic = uploader.trim().to_ascii_lowercase().ends_with("- topic");
                let duration_i64: i64 = row.get(3)?;
                let pinned_i64: i64 = row.get(6)?;
                let retry_done_i64: i64 = row.get(7).unwrap_or(0);
                Ok((
                    AudioMatchCandidate {
                        video_id: row.get(0)?,
                        title: row.get(1)?,
                        uploader,
                        duration_ms: duration_i64.max(0) as u64,
                        thumbnail_url: row.get(4)?,
                        confidence: row.get(5)?,
                        is_topic_channel: is_topic,
                        user_pinned: pinned_i64 != 0,
                    },
                    retry_done_i64 != 0,
                ))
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
        self.save_track_match_with_retry_flag(provider, track_id, candidate, false)
    }

    pub fn save_track_match_with_retry_flag(
        &self,
        provider: MetadataProviderId,
        track_id: &str,
        candidate: &AudioMatchCandidate,
        duration_retry_done: bool,
    ) -> Result<(), String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        let now = unix_now();
        conn.execute(
            "INSERT INTO track_matches
             (provider, track_id, youtube_id, title, uploader, duration_ms, thumbnail_url, confidence, user_pinned, duration_retry_done, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)
             ON CONFLICT(provider, track_id) DO UPDATE SET
               youtube_id = excluded.youtube_id,
               title = excluded.title,
               uploader = excluded.uploader,
               duration_ms = excluded.duration_ms,
               thumbnail_url = excluded.thumbnail_url,
               confidence = excluded.confidence,
               user_pinned = excluded.user_pinned,
               duration_retry_done = excluded.duration_retry_done,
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
                if duration_retry_done { 1 } else { 0 },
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
        let download_dir = self
            .get_setting("download_dir")
            .filter(|s| !s.trim().is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| self.default_download_dir.clone());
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
            let candidate = Path::new(&p);
            if is_path_inside_dir(candidate, &download_dir) {
                let _ = std::fs::remove_file(candidate);
                let _ = std::fs::remove_file(format!("{p}.part"));
            }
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
        fn normalize_stat_token(raw: &str) -> String {
            raw.trim()
                .to_lowercase()
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ")
        }

        fn canonical_track_group_key(title: &str, artist: &str, fallback_key: &str) -> String {
            let t = normalize_stat_token(title);
            let a = normalize_stat_token(artist);
            if !t.is_empty() && !a.is_empty() && a != "artista desconocido" {
                format!("sig:{t}|{a}")
            } else {
                fallback_key.to_string()
            }
        }

        fn track_meta_score(track: &Track) -> u8 {
            let mut score = 0u8;
            if track.cover_url.as_ref().is_some_and(|u| !u.is_empty()) {
                score += 4;
            }
            if track.album.as_ref().is_some_and(|a| !a.name.trim().is_empty()) {
                score += 2;
            }
            if track.provider == MetadataProviderId::Spotify || track.local_path.is_some() {
                score += 1;
            }
            score
        }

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
        let mut track_last_played: HashMap<String, i64> = HashMap::new();
        let mut artist_counts: HashMap<String, (u32, Option<String>)> = HashMap::new();
        let mut artist_last_played: HashMap<String, i64> = HashMap::new();
        let mut album_counts: HashMap<(String, String), (u32, Option<String>)> = HashMap::new();
        let mut album_last_played: HashMap<(String, String), i64> = HashMap::new();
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
                "SELECT track_key, title, artist, album, cover_url, duration_ms, played_at,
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
                     played_at: i64,
                     day_opt: Option<String>,
                     hour_opt: Option<i64>| {
                        let dur = dur_ms.max(0) as u64;
                        total_plays = total_plays.saturating_add(1);
                        total_ms = total_ms.saturating_add(if dur > 0 { dur } else { 180_000 });
                        *event_counts_by_key.entry(key.clone()).or_insert(0) += 1;

                        let resolved_track = if let Some(k_track) = known.get(&key) {
                            k_track.clone()
                        } else {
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
                                local_folder: None,
                                yt_video_id: (prov == "ytmusic")
                                    .then(|| raw_id.to_string()),
                            }
                        };

                        let group_key = canonical_track_group_key(
                            &resolved_track.title,
                            resolved_track.primary_artist(),
                            &key,
                        );
                        *track_counts.entry(group_key.clone()).or_insert(0) += 1;
                        track_last_played
                            .entry(group_key.clone())
                            .and_modify(|ts| *ts = (*ts).max(played_at))
                            .or_insert(played_at);
                        match track_meta.get(&group_key) {
                            Some(existing)
                                if track_meta_score(existing) >= track_meta_score(&resolved_track) => {}
                            _ => {
                                track_meta.insert(group_key, resolved_track.clone());
                            }
                        }

                        let art_name = resolved_track.primary_artist().to_string();
                        if !art_name.trim().is_empty() && art_name != "Artista desconocido" {
                            let entry = artist_counts
                                .entry(art_name.clone())
                                .or_insert((0, resolved_track.cover_url.clone()));
                            entry.0 = entry.0.saturating_add(1);
                            if entry.1.is_none() {
                                entry.1 = resolved_track.cover_url.clone();
                            }
                            artist_last_played
                                .entry(art_name)
                                .and_modify(|ts| *ts = (*ts).max(played_at))
                                .or_insert(played_at);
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
                            let alb_key = (alb_name, resolved_track.primary_artist().to_string());
                            let entry = album_counts
                                .entry(alb_key.clone())
                                .or_insert((0, alb_cover.clone()));
                            entry.0 = entry.0.saturating_add(1);
                            if entry.1.is_none() {
                                entry.1 = alb_cover;
                            }
                            album_last_played
                                .entry(alb_key)
                                .and_modify(|ts| *ts = (*ts).max(played_at))
                                .or_insert(played_at);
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
                            row.get::<_, i64>(6)?,
                            row.get::<_, Option<String>>(7)?,
                            row.get::<_, Option<i64>>(8)?,
                        ))
                    }) {
                        for row in rows.flatten() {
                            process_row(row.0, row.1, row.2, row.3, row.4, row.5, row.6, row.7, row.8);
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
                        row.get::<_, i64>(6)?,
                        row.get::<_, Option<String>>(7)?,
                        row.get::<_, Option<i64>>(8)?,
                    ))
                }) {
                    for row in rows.flatten() {
                        process_row(row.0, row.1, row.2, row.3, row.4, row.5, row.6, row.7, row.8);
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
            let query_top_usage = |kind_key: &str| -> (Option<String>, u32) {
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
                        let g_key = canonical_track_group_key(
                            &k_track.title,
                            k_track.primary_artist(),
                            &key,
                        );
                        *track_counts.entry(g_key.clone()).or_insert(0) += extra;
                        track_last_played
                            .entry(g_key.clone())
                            .and_modify(|ts| *ts = (*ts).max(last_ts))
                            .or_insert(last_ts);
                        match track_meta.get(&g_key) {
                            Some(existing)
                                if track_meta_score(existing) >= track_meta_score(k_track) => {}
                            _ => {
                                track_meta.insert(g_key, k_track.clone());
                            }
                        }
                        let art_name = k_track.primary_artist().to_string();
                        if !art_name.trim().is_empty() && art_name != "Artista desconocido" {
                            let entry = artist_counts
                                .entry(art_name.clone())
                                .or_insert((0, k_track.cover_url.clone()));
                            entry.0 = entry.0.saturating_add(extra);
                            artist_last_played
                                .entry(art_name)
                                .and_modify(|ts| *ts = (*ts).max(last_ts))
                                .or_insert(last_ts);
                        }
                        if let Some(ref alb) = k_track.album {
                            if !alb.name.trim().is_empty() {
                                let alb_cover = alb
                                    .cover_url
                                    .clone()
                                    .or_else(|| k_track.cover_url.clone());
                                let alb_key = (alb.name.clone(), k_track.primary_artist().to_string());
                                let entry = album_counts
                                    .entry(alb_key.clone())
                                    .or_insert((0, alb_cover));
                                entry.0 = entry.0.saturating_add(extra);
                                album_last_played
                                    .entry(alb_key)
                                    .and_modify(|ts| *ts = (*ts).max(last_ts))
                                    .or_insert(last_ts);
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

        let mut top_tracks_ranked: Vec<(i64, RankedTrackStat)> = track_counts
            .into_iter()
            .filter_map(|(k, count)| {
                let last_ts = track_last_played.get(&k).copied().unwrap_or(0);
                track_meta.get(&k).map(|t| {
                    (
                        last_ts,
                        RankedTrackStat {
                            track: t.clone(),
                            play_count: count,
                        },
                    )
                })
            })
            .collect();
        top_tracks_ranked.sort_by(|(ts_a, a), (ts_b, b)| {
            b.play_count
                .cmp(&a.play_count)
                .then_with(|| ts_b.cmp(ts_a))
                .then_with(|| a.track.title.to_lowercase().cmp(&b.track.title.to_lowercase()))
        });
        let mut top_tracks: Vec<RankedTrackStat> = top_tracks_ranked
            .into_iter()
            .map(|(_, stat)| stat)
            .collect();
        top_tracks.truncate(8);

        let unique_artists = artist_counts.len() as u32;
        let mut top_artists_ranked: Vec<(i64, RankedArtistStat)> = artist_counts
            .into_iter()
            .map(|(name, (play_count, cover_url))| {
                let last_ts = artist_last_played.get(&name).copied().unwrap_or(0);
                (
                    last_ts,
                    RankedArtistStat {
                        name,
                        play_count,
                        cover_url,
                    },
                )
            })
            .collect();
        top_artists_ranked.sort_by(|(ts_a, a), (ts_b, b)| {
            b.play_count
                .cmp(&a.play_count)
                .then_with(|| ts_b.cmp(ts_a))
                .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
        });
        let mut top_artists: Vec<RankedArtistStat> = top_artists_ranked
            .into_iter()
            .map(|(_, stat)| stat)
            .collect();
        top_artists.truncate(6);

        let mut top_albums_ranked: Vec<(i64, RankedAlbumStat)> = album_counts
            .into_iter()
            .map(|((name, artist), (play_count, cover_url))| {
                let last_ts = album_last_played
                    .get(&(name.clone(), artist.clone()))
                    .copied()
                    .unwrap_or(0);
                (
                    last_ts,
                    RankedAlbumStat {
                        name,
                        artist,
                        cover_url,
                        play_count,
                    },
                )
            })
            .collect();
        top_albums_ranked.sort_by(|(ts_a, a), (ts_b, b)| {
            b.play_count
                .cmp(&a.play_count)
                .then_with(|| ts_b.cmp(ts_a))
                .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
        });
        let mut top_albums: Vec<RankedAlbumStat> = top_albums_ranked
            .into_iter()
            .map(|(_, stat)| stat)
            .collect();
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
                    local_folder: None,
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

    pub fn get_cached_lyrics_translation(
        &self,
        cache_key: &str,
        target_lang: &str,
    ) -> Option<LyricsTranslation> {
        let key = format!("tr::{target_lang}::{cache_key}");
        let conn = self.conn.lock().ok()?;
        let raw: Option<String> = conn
            .query_row(
                "SELECT payload_json FROM lyrics_cache WHERE cache_key = ?1",
                params![key],
                |row| row.get(0),
            )
            .optional()
            .ok()
            .flatten();
        raw.and_then(|s| serde_json::from_str(&s).ok())
    }

    pub fn save_cached_lyrics_translation(
        &self,
        cache_key: &str,
        target_lang: &str,
        data: &LyricsTranslation,
    ) {
        let key = format!("tr::{target_lang}::{cache_key}");
        if let Ok(json) = serde_json::to_string(data) {
            if let Ok(conn) = self.conn.lock() {
                let _ = conn.execute(
                    "INSERT INTO lyrics_cache (cache_key, payload_json, updated_at)
                     VALUES (?1, ?2, ?3)
                     ON CONFLICT(cache_key) DO UPDATE SET
                       payload_json = excluded.payload_json,
                       updated_at = excluded.updated_at",
                    params![key, json, unix_now()],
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
        self.list_local_likes_with_ts()
            .into_iter()
            .map(|(t, _)| t)
            .collect()
    }

    pub fn list_local_likes_with_ts(&self) -> Vec<(Track, i64)> {
        let Ok(conn) = self.conn.lock() else {
            return vec![];
        };
        let Ok(mut stmt) =
            conn.prepare("SELECT track_json, liked_at FROM liked_local ORDER BY liked_at DESC")
        else {
            return vec![];
        };
        let out = match stmt.query_map([], |row| Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?))) {
            Ok(iter) => iter
                .filter_map(|r| r.ok())
                .filter_map(|(raw, ts)| serde_json::from_str::<Track>(&raw).ok().map(|t| (t, ts)))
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

    /// Removes stale Spotify rows from `liked_local` once a complete verified
    /// Spotify liked-tracks refresh confirms they were unliked on Spotify.
    /// Keeps all non-Spotify local/YTMusic likes and recently liked tracks within the grace window.
    pub fn prune_stale_local_spotify_likes(
        &self,
        active_spotify_ids: &std::collections::HashSet<String>,
        max_liked_at: i64,
    ) -> usize {
        let Ok(conn) = self.conn.lock() else {
            return 0;
        };
        let rows: Vec<(String, i64)> = match conn.prepare(
            "SELECT track_key, liked_at FROM liked_local WHERE track_key LIKE 'spotify:%'",
        ) {
            Ok(mut stmt) => match stmt.query_map([], |row| Ok((row.get(0)?, row.get(1)?))) {
                Ok(iter) => iter.filter_map(|r| r.ok()).collect(),
                Err(_) => vec![],
            },
            Err(_) => vec![],
        };
        let mut removed = 0usize;
        for (key, liked_at) in rows {
            if liked_at > max_liked_at {
                continue;
            }
            let id = key.strip_prefix("spotify:").unwrap_or("");
            if !id.is_empty() && !active_spotify_ids.contains(id) {
                if conn
                    .execute("DELETE FROM liked_local WHERE track_key = ?1", params![key])
                    .is_ok()
                {
                    removed += 1;
                }
            }
        }
        removed
    }

    pub fn remove_local_likes_by_signature(&self, title: &str, primary_artist: &str) -> usize {
        let target_title = title.trim().to_lowercase();
        let target_artist = primary_artist.trim().to_lowercase();
        if target_title.is_empty() {
            return 0;
        }
        let Ok(conn) = self.conn.lock() else {
            return 0;
        };
        let rows: Vec<(String, String)> = match conn.prepare("SELECT track_key, track_json FROM liked_local") {
            Ok(mut stmt) => match stmt.query_map([], |row| Ok((row.get(0)?, row.get(1)?))) {
                Ok(iter) => iter.filter_map(|r| r.ok()).collect(),
                Err(_) => vec![],
            },
            Err(_) => vec![],
        };
        let mut removed = 0usize;
        for (key, raw) in rows {
            if let Ok(tr) = serde_json::from_str::<Track>(&raw) {
                if tr.title.trim().to_lowercase() == target_title
                    && tr.primary_artist().trim().to_lowercase() == target_artist
                {
                    if conn
                        .execute("DELETE FROM liked_local WHERE track_key = ?1", params![key])
                        .is_ok()
                    {
                        removed += 1;
                    }
                }
            }
        }
        removed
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

    pub fn upsert_local_track(&self, track: &Track) -> Result<(), String> {
        let Some(ref path) = track.local_path else {
            return Ok(());
        };
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        let now = unix_now();
        let mut stored = track.clone();
        let mut inserted_covers = HashSet::new();
        store_local_cover_dedup(&conn, &mut stored, &mut inserted_covers)?;
        let json = serde_json::to_string(&stored).map_err(|e| e.to_string())?;
        conn.execute(
            "INSERT INTO local_tracks (file_path, track_json, modified_at) VALUES (?1, ?2, ?3)
             ON CONFLICT(file_path) DO UPDATE SET track_json = excluded.track_json, modified_at = excluded.modified_at",
            params![path, json, now],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    #[cfg(not(target_os = "android"))]
    pub fn list_local_track_cache(&self) -> HashMap<String, (String, Track)> {
        let Ok(conn) = self.conn.lock() else {
            return HashMap::new();
        };
        let Ok(mut stmt) =
            conn.prepare("SELECT file_path, file_sig, track_json FROM local_tracks")
        else {
            return HashMap::new();
        };
        let mut map = HashMap::new();
        if let Ok(rows) = stmt.query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
            ))
        }) {
            for row in rows.flatten() {
                if !row.1.is_empty() {
                    if let Ok(parsed) = serde_json::from_str::<Track>(&row.2) {
                        map.insert(row.0, (row.1, parsed));
                    }
                }
            }
        }
        map
    }

    #[cfg(any(target_os = "android", test))]
    pub fn replace_local_tracks(&self, tracks: &[Track]) -> Result<(), String> {
        let items: Vec<(Track, String)> = tracks.iter().map(|t| (t.clone(), String::new())).collect();
        self.replace_local_tracks_with_sigs(&items)
    }

    pub fn replace_local_tracks_with_sigs(
        &self,
        items: &[(Track, String)],
    ) -> Result<(), String> {
        let mut conn = self.conn.lock().map_err(|e| e.to_string())?;
        let mut existing_by_path: HashMap<String, (String, String, Track)> = HashMap::new();
        {
            if let Ok(mut stmt) =
                conn.prepare("SELECT file_path, track_json, file_sig FROM local_tracks")
            {
                if let Ok(rows) = stmt.query_map([], |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, String>(2)?,
                    ))
                }) {
                    for row in rows.flatten() {
                        if let Ok(parsed) = serde_json::from_str::<Track>(&row.1) {
                            existing_by_path.insert(row.0, (row.1, row.2, parsed));
                        }
                    }
                }
            }
        }

        let tx = conn.transaction().map_err(|e| e.to_string())?;
        let now = unix_now();
        let mut kept_paths: HashSet<String> = HashSet::with_capacity(items.len());
        let mut inserted_covers: HashSet<String> = HashSet::new();
        let mut deleted_any = false;

        {
            let mut upsert_stmt = tx
                .prepare_cached(
                    "INSERT INTO local_tracks (file_path, track_json, modified_at, file_sig)
                     VALUES (?1, ?2, ?3, ?4)
                     ON CONFLICT(file_path) DO UPDATE SET
                       track_json = excluded.track_json,
                       modified_at = excluded.modified_at,
                       file_sig = excluded.file_sig",
                )
                .map_err(|e| e.to_string())?;

            for (t, sig) in items {
                let Some(ref path) = t.local_path else {
                    continue;
                };
                kept_paths.insert(path.clone());
                let mut merged = t.clone();
                strip_duplicate_album_cover(&mut merged);

                let mut prev_sig = "";
                let mut prev_json = "";
                if let Some((pj, ps, prev)) = existing_by_path.get(path) {
                    prev_json = pj.as_str();
                    prev_sig = ps.as_str();
                    if crate::lyrics::is_generic_artist(merged.primary_artist())
                        && !prev.artists.is_empty()
                        && !crate::lyrics::is_generic_artist(prev.primary_artist())
                    {
                        merged.artists = prev.artists.clone();
                    }
                    let prev_is_offline_art = prev
                        .cover_url
                        .as_deref()
                        .map(|u| u.starts_with("data:") || u.starts_with(LOCAL_COVER_PREFIX))
                        .unwrap_or(false);
                    if (merged.cover_url.is_none() || prev_is_offline_art)
                        && prev.cover_url.is_some()
                    {
                        merged.cover_url = prev.cover_url.clone();
                    }
                    let merged_album_is_folder = merged
                        .album
                        .as_ref()
                        .zip(merged.local_folder.as_deref())
                        .map(|(al, folder)| al.name.eq_ignore_ascii_case(folder))
                        .unwrap_or(false);
                    if (merged.album.is_none() || merged_album_is_folder) && prev.album.is_some() {
                        let mut al = prev.album.clone().unwrap();
                        al.cover_url = None;
                        merged.album = Some(al);
                    }
                    if merged.duration_ms == 0 && prev.duration_ms > 0 {
                        merged.duration_ms = prev.duration_ms;
                    }
                    if merged.title == *path && !prev.title.is_empty() {
                        merged.title = prev.title.clone();
                    }
                }

                store_local_cover_dedup(&tx, &mut merged, &mut inserted_covers)?;
                let effective_sig = if sig.is_empty() { prev_sig } else { sig.as_str() };
                let json = serde_json::to_string(&merged).map_err(|e| e.to_string())?;
                if json != prev_json || effective_sig != prev_sig {
                    upsert_stmt
                        .execute(params![path, json, now, effective_sig])
                        .map_err(|e| e.to_string())?;
                }
            }
        }

        {
            let mut del_stmt = tx
                .prepare_cached("DELETE FROM local_tracks WHERE file_path = ?1")
                .map_err(|e| e.to_string())?;
            for old_path in existing_by_path.keys() {
                if !kept_paths.contains(old_path) {
                    del_stmt.execute(params![old_path]).map_err(|e| e.to_string())?;
                    deleted_any = true;
                }
            }
        }

        if deleted_any {
            let mut still_used = HashSet::new();
            if let Ok(mut stmt) = tx.prepare("SELECT track_json FROM local_tracks") {
                if let Ok(rows) = stmt.query_map([], |row| row.get::<_, String>(0)) {
                    for raw in rows.flatten() {
                        if let Ok(t) = serde_json::from_str::<Track>(&raw) {
                            if let Some(ref c) = t.cover_url {
                                if c.starts_with(LOCAL_COVER_PREFIX) {
                                    still_used.insert(c.clone());
                                }
                            }
                        }
                    }
                }
            }
            let all_hashes: Vec<String> = tx
                .prepare("SELECT hash FROM local_covers")
                .and_then(|mut s| {
                    let rows = s.query_map([], |r| r.get::<_, String>(0))?;
                    Ok(rows.flatten().collect())
                })
                .unwrap_or_default();
            let mut del_cover = tx
                .prepare_cached("DELETE FROM local_covers WHERE hash = ?1")
                .map_err(|e| e.to_string())?;
            for h in all_hashes {
                if !still_used.contains(&h) {
                    let _ = del_cover.execute(params![h]);
                }
            }
        }

        tx.commit().map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn list_local_library_payload(&self) -> LocalLibraryPayload {
        let Ok(conn) = self.conn.lock() else {
            return LocalLibraryPayload {
                tracks: vec![],
                covers: HashMap::new(),
            };
        };
        let Ok(mut stmt) =
            conn.prepare("SELECT track_json FROM local_tracks ORDER BY file_path ASC")
        else {
            return LocalLibraryPayload {
                tracks: vec![],
                covers: HashMap::new(),
            };
        };
        let mut tracks: Vec<Track> = match stmt.query_map([], |row| row.get::<_, String>(0)) {
            Ok(iter) => iter
                .filter_map(|r| r.ok())
                .filter_map(|raw| serde_json::from_str::<Track>(&raw).ok())
                .collect(),
            Err(_) => vec![],
        };
        let refs = collect_cover_refs(&tracks);
        let mut covers = load_covers_map(&conn, &refs);
        // Also deduplicate any legacy inline data: covers from pre-v1.0.20 installs on the fly
        for t in &mut tracks {
            strip_duplicate_album_cover(t);
            if let Some(ref c) = t.cover_url {
                if c.starts_with("data:") {
                    let r = hash_cover_ref(c);
                    covers.entry(r.clone()).or_insert_with(|| c.clone());
                    t.cover_url = Some(r);
                }
            }
        }
        LocalLibraryPayload { tracks, covers }
    }

    pub fn list_local_tracks(&self) -> Vec<Track> {
        let mut payload = self.list_local_library_payload();
        for t in &mut payload.tracks {
            if let Some(ref c) = t.cover_url {
                if let Some(data_url) = payload.covers.get(c) {
                    t.cover_url = Some(data_url.clone());
                }
            }
            if let Some(ref mut al) = t.album {
                if let Some(ref c) = al.cover_url {
                    if let Some(data_url) = payload.covers.get(c) {
                        al.cover_url = Some(data_url.clone());
                    }
                }
            }
        }
        payload.tracks
    }

    pub fn export_cloud_backup(
        &self,
        device_name: &str,
    ) -> Result<crate::models::SpotMelBackupPayload, String> {
        use crate::models::{
            BackupLikedTrack, BackupPlayEvent, BackupPlayHistory, BackupPlaylistRecord,
            BackupProfile, BackupTrackMatch, BackupUsageEvent, SpotMelBackupPayload,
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

        let mut existing_liked = std::collections::HashSet::new();
        {
            let mut stmt = tx
                .prepare("SELECT track_key FROM liked_local")
                .map_err(|e| e.to_string())?;
            let rows = stmt
                .query_map([], |row| row.get::<_, String>(0))
                .map_err(|e| e.to_string())?;
            for k in rows.flatten() {
                existing_liked.insert(k);
            }
        }

        let mut liked_added = 0u32;
        for item in &payload.liked_tracks {
            let key = item.track.key();
            if existing_liked.contains(&key) || spotify_cached_keys.contains(&key) {
                continue;
            }
            if let Ok(track_json) = serde_json::to_string(&item.track) {
                let liked_at = if item.liked_at > 0 { item.liked_at } else { 1 };
                tx.execute(
                    "INSERT OR IGNORE INTO liked_local (track_key, track_json, liked_at)
                     VALUES (?1, ?2, ?3)",
                    params![key, track_json, liked_at],
                )
                .map_err(|e| e.to_string())?;
                existing_liked.insert(key);
                liked_added += 1;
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
            let existing_raw: Option<String> = tx
                .query_row(
                    "SELECT value FROM settings WHERE key = 'spotify_liked_cache'",
                    [],
                    |row| row.get(0),
                )
                .optional()
                .map_err(|e| e.to_string())?;
            let mut merged_sp_likes: Vec<Track> = existing_raw
                .and_then(|raw| serde_json::from_str(&raw).ok())
                .unwrap_or_default();
            if merged_sp_likes.is_empty() {
                merged_sp_likes = payload.cached_spotify_likes.clone();
                if let Ok(raw) = serde_json::to_string(&merged_sp_likes) {
                    tx.execute(
                        "INSERT INTO settings (key, value) VALUES ('spotify_liked_cache', ?1)
                         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                        params![raw],
                    )
                    .map_err(|e| e.to_string())?;
                    liked_added += merged_sp_likes.len() as u32;
                }
            } else {
                let mut seen_sp: std::collections::HashSet<String> =
                    merged_sp_likes.iter().map(|t| t.key()).collect();
                let mut changed = false;
                for sp_t in &payload.cached_spotify_likes {
                    if seen_sp.insert(sp_t.key()) {
                        merged_sp_likes.push(sp_t.clone());
                        liked_added += 1;
                        changed = true;
                    }
                }
                if changed {
                    if let Ok(raw) = serde_json::to_string(&merged_sp_likes) {
                        tx.execute(
                            "INSERT INTO settings (key, value) VALUES ('spotify_liked_cache', ?1)
                             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                            params![raw],
                        )
                        .map_err(|e| e.to_string())?;
                    }
                }
            }
        }

        tx.commit().map_err(|e| e.to_string())?;

        Ok(BackupImportSummary {
            liked_added,
            playlists_merged,
            events_added,
            matches_merged,
            profile_updated,
        })
    }

    pub fn import_external_play_events(&self, items: &[(Track, i64)]) -> Result<u32, String> {
        if items.is_empty() {
            return Ok(0);
        }
        let mut conn = self.conn.lock().map_err(|e| e.to_string())?;
        let tx = conn.transaction().map_err(|e| e.to_string())?;

        let mut seen = std::collections::HashSet::new();
        {
            let mut stmt = tx
                .prepare("SELECT track_key, played_at FROM play_events")
                .map_err(|e| e.to_string())?;
            let rows = stmt
                .query_map([], |row| Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?)))
                .map_err(|e| e.to_string())?;
            for pair in rows.flatten() {
                seen.insert(pair);
            }
        }

        let mut added = 0u32;
        for (track, played_at) in items {
            let key = track.key();
            if *played_at <= 0 || !seen.insert((key.clone(), *played_at)) {
                continue;
            }
            let artist = track.primary_artist().to_string();
            let album = track.album.as_ref().map(|a| a.name.clone());
            tx.execute(
                "INSERT INTO play_events (track_key, title, artist, album, cover_url, duration_ms, played_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                params![
                    key,
                    track.title,
                    artist,
                    album,
                    track.cover_url,
                    track.duration_ms as i64,
                    played_at
                ],
            )
            .map_err(|e| e.to_string())?;
            tx.execute(
                "INSERT INTO play_history (track_key, play_count, last_played_at)
                 VALUES (?1, 1, ?2)
                 ON CONFLICT(track_key) DO UPDATE SET
                   play_count = play_history.play_count + 1,
                   last_played_at = MAX(play_history.last_played_at, excluded.last_played_at)",
                params![key, played_at],
            )
            .map_err(|e| e.to_string())?;
            added += 1;
        }

        tx.commit().map_err(|e| e.to_string())?;
        Ok(added)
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

pub fn parse_iso8601_utc_secs(raw: &str) -> Option<i64> {
    let trimmed = raw.trim();
    if trimmed.len() < 19 {
        return None;
    }
    let days = parse_civil_day(&trimmed[..10])?;
    let time_part = trimmed.get(11..19)?;
    let hh: i64 = time_part.get(0..2)?.parse().ok()?;
    let mm: i64 = time_part.get(3..5)?.parse().ok()?;
    let ss: i64 = time_part.get(6..8)?.parse().ok()?;
    if hh >= 24 || mm >= 60 || ss >= 60 {
        return None;
    }
    Some(days * 86_400 + hh * 3600 + mm * 60 + ss)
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

fn is_path_inside_dir(path: &Path, dir: &Path) -> bool {
    let Ok(canon_dir) = std::fs::canonicalize(dir) else {
        return false;
    };
    let Ok(meta) = std::fs::symlink_metadata(path) else {
        return false;
    };
    if meta.file_type().is_symlink() {
        return false;
    }
    let Ok(canon_path) = std::fs::canonicalize(path) else {
        return false;
    };
    canon_path.starts_with(&canon_dir) && canon_path != canon_dir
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
            local_folder: None,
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

    #[test]
    fn deduplicates_cross_provider_tracks_and_breaks_ties_by_recency() {
        let base = std::env::temp_dir().join(format!(
            "spotmel_stats_dedup_test_{}_{}",
            std::process::id(),
            unix_now_ms()
        ));
        let _ = std::fs::remove_dir_all(&base);
        let db = Database::open(&base, base.join("dl")).expect("open db");

        let t_sp = Track {
            id: "sp123".to_string(),
            provider: MetadataProviderId::Spotify,
            title: "Garage".to_string(),
            artists: vec![ArtistRef {
                id: "ar_p".to_string(),
                name: "Porter".to_string(),
            }],
            album: Some(AlbumRef {
                id: "al_p".to_string(),
                name: "Atemahawke".to_string(),
                cover_url: Some("https://example.com/p.jpg".to_string()),
            }),
            duration_ms: 200_000,
            cover_url: Some("https://example.com/p.jpg".to_string()),
            isrc: None,
            explicit: false,
            external_uri: None,
            local_path: None,
            local_folder: None,
            yt_video_id: None,
        };
        let t_yt = Track {
            id: "yt999".to_string(),
            provider: MetadataProviderId::Ytmusic,
            title: "  garage ".to_string(),
            artists: vec![ArtistRef {
                id: String::new(),
                name: "porter".to_string(),
            }],
            album: None,
            duration_ms: 200_000,
            cover_url: None,
            isrc: None,
            explicit: false,
            external_uri: None,
            local_path: None,
            local_folder: None,
            yt_video_id: Some("yt999".to_string()),
        };
        let t_tie_newer = Track {
            id: "sp456".to_string(),
            provider: MetadataProviderId::Spotify,
            title: "Xoloitzcuintle".to_string(),
            artists: vec![ArtistRef {
                id: "ar_p".to_string(),
                name: "Porter".to_string(),
            }],
            album: None,
            duration_ms: 210_000,
            cover_url: Some("https://example.com/x.jpg".to_string()),
            isrc: None,
            explicit: false,
            external_uri: None,
            local_path: None,
            local_folder: None,
            yt_video_id: None,
        };

        // Insert deterministic timestamps directly into play_events
        {
            let now = unix_now();
            let conn = db.conn.lock().unwrap();
            conn.execute(
                "INSERT INTO play_events (track_key, title, artist, album, cover_url, duration_ms, played_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                params![t_sp.key(), t_sp.title, "Porter", "Atemahawke", t_sp.cover_url, 200_000i64, now - 200],
            ).unwrap();
            conn.execute(
                "INSERT INTO play_events (track_key, title, artist, album, cover_url, duration_ms, played_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                params![t_yt.key(), t_yt.title, "porter", Option::<String>::None, Option::<String>::None, 200_000i64, now - 100],
            ).unwrap();
            // Two plays for Xoloitzcuintle with a MORE RECENT timestamp than Garage's merged plays
            conn.execute(
                "INSERT INTO play_events (track_key, title, artist, album, cover_url, duration_ms, played_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                params![t_tie_newer.key(), t_tie_newer.title, "Porter", Option::<String>::None, t_tie_newer.cover_url, 210_000i64, now - 50],
            ).unwrap();
            conn.execute(
                "INSERT INTO play_events (track_key, title, artist, album, cover_url, duration_ms, played_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                params![t_tie_newer.key(), t_tie_newer.title, "Porter", Option::<String>::None, t_tie_newer.cover_url, 210_000i64, now - 10],
            ).unwrap();
        }

        let stats = db.compute_profile_stats("7d");
        assert_eq!(stats.total_plays, 4);
        // Garage (Spotify + YT Music) merged into 1 entry with play_count = 2
        assert_eq!(stats.unique_tracks, 2);
        assert_eq!(stats.top_tracks.len(), 2);
        assert_eq!(stats.top_tracks[0].play_count, 2);
        assert_eq!(stats.top_tracks[1].play_count, 2);
        // Deterministic recency tie-breaker puts Xoloitzcuintle first
        assert_eq!(stats.top_tracks[0].track.title, "Xoloitzcuintle");
        assert_eq!(stats.top_tracks[1].track.title, "Garage");
        assert!(stats.top_tracks[1].track.cover_url.is_some());

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn exports_and_merges_cloud_backup_idempotently() {
        let base = std::env::temp_dir().join(format!(
            "spotmel_backup_test_{}_{}",
            std::process::id(),
            unix_now_ms()
        ));
        let _ = std::fs::remove_dir_all(&base);
        let db1 = Database::open(&base.join("p1"), base.join("dl1")).expect("open db1");
        let db2 = Database::open(&base.join("p2"), base.join("dl2")).expect("open db2");

        db1.set_setting("spotify_sp_dc", "top_secret_cookie").unwrap();
        db1.set_setting("spotify_access_token", "top_secret_token").unwrap();
        db1.set_setting("ytmusic_cookie", "SAPISID=yt_secret; SID=abc").unwrap();
        db1.set_setting("ytmusic_sapisid", "yt_secret").unwrap();
        db1.set_setting("google_refresh_token", "top_secret_google").unwrap();
        db1.set_setting("local_user_name", "Jules").unwrap();
        db1.set_setting("local_user_bio", "Rock & pixel art").unwrap();
        db1.set_setting("theme_style", "cyber").unwrap();
        db1.set_setting("download_dir", "/storage/emulated/0/Music").unwrap();

        let t1 = Track {
            id: "sp1".to_string(),
            provider: MetadataProviderId::Spotify,
            title: "De Música Ligera".to_string(),
            artists: vec![ArtistRef {
                id: "ar1".to_string(),
                name: "Soda Stereo".to_string(),
            }],
            album: Some(AlbumRef {
                id: "al1".to_string(),
                name: "Canción Animal".to_string(),
                cover_url: Some("https://example.com/ca.jpg".to_string()),
            }),
            duration_ms: 210_000,
            cover_url: Some("https://example.com/ca.jpg".to_string()),
            isrc: None,
            explicit: false,
            external_uri: None,
            local_path: None,
            local_folder: None,
            yt_video_id: None,
        };
        let t2 = Track {
            id: "yt2".to_string(),
            provider: MetadataProviderId::Ytmusic,
            title: "Noko".to_string(),
            artists: vec![ArtistRef {
                id: "ar2".to_string(),
                name: "Molotov".to_string(),
            }],
            album: None,
            duration_ms: 205_000,
            cover_url: None,
            isrc: None,
            explicit: false,
            external_uri: None,
            local_path: None,
            local_folder: None,
            yt_video_id: Some("yt2".to_string()),
        };

        db1.toggle_local_like(&t1).unwrap();
        let sp_cache = serde_json::to_string(&vec![t2.clone()]).unwrap();
        db1.set_setting("spotify_liked_cache", &sp_cache).unwrap();
        db1.create_local_playlist("Roadtrip", vec![t1.clone(), t2.clone()])
            .unwrap();
        let sp_pl_summary = crate::models::PlaylistSummary {
            id: "sp_pl_1".to_string(),
            provider: MetadataProviderId::Spotify,
            name: "Spotify Mix".to_string(),
            description: Some("Sync mix".to_string()),
            cover_url: None,
            owner: Some("Jules".to_string()),
            track_count: Some(1),
            is_local: false,
        };
        let sp_pl_detail = crate::models::PlaylistDetail {
            summary: sp_pl_summary.clone(),
            tracks: vec![t1.clone()],
        };
        db1.set_setting(
            "spotify_playlists_cache",
            &serde_json::to_string(&vec![sp_pl_summary]).unwrap(),
        )
        .unwrap();
        db1.set_setting(
            "playlist_detail_cache:spotify:sp_pl_1",
            &serde_json::to_string(&sp_pl_detail).unwrap(),
        )
        .unwrap();
        let yt_pl_summary = crate::models::PlaylistSummary {
            id: "yt_pl_1".to_string(),
            provider: MetadataProviderId::Ytmusic,
            name: "YouTube Mix".to_string(),
            description: Some("YT sync mix".to_string()),
            cover_url: None,
            owner: Some("Jules".to_string()),
            track_count: Some(1),
            is_local: false,
        };
        let yt_pl_detail = crate::models::PlaylistDetail {
            summary: yt_pl_summary.clone(),
            tracks: vec![t2.clone()],
        };
        db1.set_setting(
            "ytmusic_playlists_cache",
            &serde_json::to_string(&vec![yt_pl_summary]).unwrap(),
        )
        .unwrap();
        db1.set_setting(
            "playlist_detail_cache:ytmusic:yt_pl_1",
            &serde_json::to_string(&yt_pl_detail).unwrap(),
        )
        .unwrap();
        let ext_ts = parse_iso8601_utc_secs("2026-12-14T10:15:30Z").unwrap();
        assert_eq!(db1.import_external_play_events(&[(t2.clone(), ext_ts)]).unwrap(), 1);
        assert_eq!(db1.import_external_play_events(&[(t2.clone(), ext_ts)]).unwrap(), 0);
        db1.record_play(&t1.key());
        db1.record_play_event(&t1);
        db1.record_usage_event("mp3_skin", "gameboy");
        db1.save_track_match(
            MetadataProviderId::Spotify,
            "sp1",
            &AudioMatchCandidate {
                video_id: "vid123".to_string(),
                title: "De Musica Ligera".to_string(),
                uploader: "Soda Stereo - Topic".to_string(),
                duration_ms: 210_000,
                thumbnail_url: None,
                confidence: 0.99,
                is_topic_channel: true,
                user_pinned: true,
            },
        )
        .unwrap();

        let payload = db1.export_cloud_backup("Galaxy S22").expect("export");
        assert!(!payload.safe_settings.contains_key("spotify_sp_dc"));
        assert!(!payload.safe_settings.contains_key("spotify_access_token"));
        assert!(!payload.safe_settings.contains_key("ytmusic_cookie"));
        assert!(!payload.safe_settings.contains_key("ytmusic_sapisid"));
        assert!(!payload.safe_settings.contains_key("google_refresh_token"));
        assert!(!payload.safe_settings.contains_key("download_dir"));
        assert_eq!(
            payload.safe_settings.get("theme_style").map(String::as_str),
            Some("cyber")
        );
        assert_eq!(payload.liked_tracks.len(), 1);
        assert_eq!(payload.cached_spotify_likes.len(), 1);
        assert_eq!(payload.cached_ytmusic_playlist_summaries.len(), 1);
        assert_eq!(payload.cached_ytmusic_playlists.len(), 1);
        assert_eq!(payload.playlists.len(), 1);

        let t3 = Track {
            id: "yt3".to_string(),
            provider: MetadataProviderId::Ytmusic,
            title: "Atemahawke".to_string(),
            artists: vec![ArtistRef {
                id: "ar3".to_string(),
                name: "Porter".to_string(),
            }],
            album: None,
            duration_ms: 190_000,
            cover_url: None,
            isrc: None,
            explicit: false,
            external_uri: None,
            local_path: None,
            local_folder: None,
            yt_video_id: Some("yt3".to_string()),
        };
        db2.create_local_playlist("Roadtrip", vec![t3.clone()])
            .unwrap();

        let summary = db2.import_cloud_backup(&payload).expect("first import");
        assert_eq!(summary.liked_added, 2);
        assert_eq!(summary.playlists_merged, 5);
        assert_eq!(summary.events_added, 3);
        assert_eq!(summary.matches_merged, 1);
        assert!(summary.profile_updated);
        assert_eq!(db2.get_setting("local_user_name").as_deref(), Some("Jules"));
        assert_eq!(db2.get_setting("theme_style").as_deref(), Some("cyber"));
        assert_eq!(db2.list_local_likes().len(), 1);
        let restored_sp_likes: Vec<Track> = db2
            .get_setting("spotify_liked_cache")
            .and_then(|raw| serde_json::from_str(&raw).ok())
            .unwrap_or_default();
        assert_eq!(restored_sp_likes.len(), 1);
        assert_eq!(restored_sp_likes[0].id, "yt2");
        let cached_pls: Vec<crate::models::PlaylistSummary> = db2
            .get_setting("spotify_playlists_cache")
            .and_then(|raw| serde_json::from_str(&raw).ok())
            .unwrap_or_default();
        assert_eq!(cached_pls.len(), 1);
        assert_eq!(cached_pls[0].id, "sp_pl_1");
        assert!(db2.get_setting("playlist_detail_cache:spotify:sp_pl_1").is_some());
        let cached_yt_pls: Vec<crate::models::PlaylistSummary> = db2
            .get_setting("ytmusic_playlists_cache")
            .and_then(|raw| serde_json::from_str(&raw).ok())
            .unwrap_or_default();
        assert_eq!(cached_yt_pls.len(), 1);
        assert_eq!(cached_yt_pls[0].id, "yt_pl_1");
        assert!(db2.get_setting("playlist_detail_cache:ytmusic:yt_pl_1").is_some());
        let merged_pls = db2.list_local_playlists();
        assert_eq!(merged_pls.len(), 1);
        assert_eq!(merged_pls[0].track_count, Some(3));
        let stats = db2.compute_profile_stats("all");
        assert_eq!(stats.total_plays, 2);
        assert_eq!(stats.top_mp3_skin.as_deref(), Some("gameboy"));

        let summary2 = db2.import_cloud_backup(&payload).expect("second import");
        assert_eq!(summary2.liked_added, 0);
        assert_eq!(summary2.playlists_merged, 0);
        assert_eq!(summary2.events_added, 0);
        assert_eq!(summary2.matches_merged, 0);
        assert!(!summary2.profile_updated);

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn replace_local_tracks_preserves_enriched_metadata() {
        let base = std::env::temp_dir().join(format!(
            "spotmel_local_preserve_test_{}_{}",
            std::process::id(),
            unix_now_ms()
        ));
        let _ = std::fs::remove_dir_all(&base);
        let db = Database::open(&base, base.join("dl")).expect("open db");

        let path = "content://com.android.externalstorage.documents/tree/primary%3ADownload%2FMusica%20Offline/document/song.mp4".to_string();
        let enriched = Track {
            id: path.clone(),
            provider: MetadataProviderId::Local,
            title: "Xoloitzcuintle Chicloso".to_string(),
            artists: vec![ArtistRef {
                id: String::new(),
                name: "Porter".to_string(),
            }],
            album: Some(AlbumRef {
                id: "al1".to_string(),
                name: "Moctezuma".to_string(),
                cover_url: Some("data:image/jpeg;base64,ZmFrZQ==".to_string()),
            }),
            duration_ms: 215_000,
            cover_url: Some("data:image/jpeg;base64,ZmFrZQ==".to_string()),
            isrc: None,
            explicit: false,
            external_uri: None,
            local_path: Some(path.clone()),
            local_folder: Some("Musica Offline".to_string()),
            yt_video_id: None,
        };
        db.upsert_local_track(&enriched).unwrap();

        let bare_rescan = Track {
            id: path.clone(),
            provider: MetadataProviderId::Local,
            title: "Xoloitzcuintle Chicloso".to_string(),
            artists: vec![ArtistRef {
                id: String::new(),
                name: "Archivo local".to_string(),
            }],
            album: Some(AlbumRef {
                id: "Musica Offline".to_string(),
                name: "Musica Offline".to_string(),
                cover_url: None,
            }),
            duration_ms: 0,
            cover_url: None,
            isrc: None,
            explicit: false,
            external_uri: None,
            local_path: Some(path),
            local_folder: Some("Musica Offline".to_string()),
            yt_video_id: None,
        };
        db.replace_local_tracks(&[bare_rescan]).unwrap();

        let listed = db.list_local_tracks();
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].primary_artist(), "Porter");
        assert_eq!(listed[0].album.as_ref().map(|a| a.name.as_str()), Some("Moctezuma"));
        assert_eq!(listed[0].cover_url.as_deref(), Some("data:image/jpeg;base64,ZmFrZQ=="));
        assert_eq!(listed[0].duration_ms, 215_000);

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn local_covers_deduplicate_hydrate_and_prune_orphans() {
        let base = std::env::temp_dir().join(format!(
            "spotmel_local_cover_dedup_{}_{}",
            std::process::id(),
            unix_now()
        ));
        let _ = std::fs::remove_dir_all(&base);
        let db = Database::open(&base.join("db"), base.join("dl")).expect("open db");

        let cover_a = format!("data:image/jpeg;base64,{}", "A".repeat(256));
        let cover_b = format!("data:image/jpeg;base64,{}", "B".repeat(256));
        let mk = |path: &str, title: &str, cover: &str| Track {
            id: path.to_string(),
            provider: MetadataProviderId::Local,
            title: title.to_string(),
            artists: vec![ArtistRef { id: String::new(), name: "Artist".to_string() }],
            album: Some(AlbumRef {
                id: "Album".to_string(),
                name: "Album".to_string(),
                cover_url: Some(cover.to_string()),
            }),
            duration_ms: 180_000,
            cover_url: Some(cover.to_string()),
            isrc: None,
            explicit: false,
            external_uri: None,
            local_path: Some(path.to_string()),
            local_folder: Some("Album".to_string()),
            yt_video_id: None,
        };

        db.replace_local_tracks_with_sigs(&[
            (mk("/m/1.flac", "T1", &cover_a), "10:1".to_string()),
            (mk("/m/2.flac", "T2", &cover_a), "10:2".to_string()),
            (mk("/m/3.flac", "T3", &cover_b), "10:3".to_string()),
        ])
        .unwrap();

        let payload = db.list_local_library_payload();
        assert_eq!(payload.tracks.len(), 3);
        assert_eq!(payload.covers.len(), 2);
        assert!(payload.tracks[0].cover_url.as_deref().unwrap().starts_with(LOCAL_COVER_PREFIX));
        assert_eq!(payload.tracks[0].cover_url, payload.tracks[1].cover_url);
        assert_ne!(payload.tracks[0].cover_url, payload.tracks[2].cover_url);
        assert!(payload.tracks[0].album.as_ref().unwrap().cover_url.is_none());

        let hydrated = db.list_local_tracks();
        assert_eq!(hydrated[0].cover_url.as_deref(), Some(cover_a.as_str()));
        assert_eq!(hydrated[2].cover_url.as_deref(), Some(cover_b.as_str()));

        db.replace_local_tracks_with_sigs(&[
            (mk("/m/1.flac", "T1", &cover_a), "10:1".to_string()),
            (mk("/m/2.flac", "T2", &cover_a), "10:2".to_string()),
        ])
        .unwrap();
        let payload_after = db.list_local_library_payload();
        assert_eq!(payload_after.tracks.len(), 2);
        assert_eq!(payload_after.covers.len(), 1);

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn delete_download_never_removes_files_outside_download_dir() {
        let base = std::env::temp_dir().join(format!("spotmel_dl_safe_{}", unix_now()));
        let app_dir = base.join("app");
        let dl_dir = base.join("downloads");
        let outside_dir = base.join("outside");
        std::fs::create_dir_all(&dl_dir).unwrap();
        std::fs::create_dir_all(&outside_dir).unwrap();
        let outside_file = outside_dir.join("precious.mp3");
        std::fs::write(&outside_file, b"keep-me").unwrap();
        let inside_file = dl_dir.join("track.m4a");
        std::fs::write(&inside_file, b"delete-me").unwrap();

        let db = Database::open(&app_dir, dl_dir.clone()).unwrap();
        let make_entry = |key: &str, path: &Path| crate::models::DownloadEntry {
            track_key: key.to_string(),
            provider: MetadataProviderId::Spotify,
            track_id: key.to_string(),
            title: "T".to_string(),
            artist: "A".to_string(),
            album: None,
            cover_url: None,
            duration_ms: 180_000,
            file_path: path.to_string_lossy().to_string(),
            format: "m4a".to_string(),
            file_size: 7,
            status: "completed".to_string(),
            progress: 1.0,
            created_at: unix_now(),
        };
        db.upsert_download(&make_entry("ext:1", &outside_file)).unwrap();
        db.upsert_download(&make_entry("int:1", &inside_file)).unwrap();

        db.delete_download("ext:1").unwrap();
        assert!(outside_file.exists(), "outside file must never be deleted");
        db.delete_download("int:1").unwrap();
        assert!(!inside_file.exists(), "inside download file should be deleted");

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn track_match_persists_duration_retry_flag() {
        let base = std::env::temp_dir().join(format!(
            "spotmel_match_retry_test_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let app_dir = base.join("app");
        let dl_dir = base.join("dl");
        std::fs::create_dir_all(&app_dir).unwrap();
        std::fs::create_dir_all(&dl_dir).unwrap();

        let db = Database::open(&app_dir, dl_dir).unwrap();
        let cand = AudioMatchCandidate {
            video_id: "xkbVRGxsd8E".to_string(),
            title: "When You're Gone".to_string(),
            uploader: "The Cranberries".to_string(),
            duration_ms: 297_000,
            thumbnail_url: None,
            confidence: 0.55,
            is_topic_channel: false,
            user_pinned: false,
        };
        db.save_track_match(MetadataProviderId::Spotify, "t1", &cand).unwrap();
        let (_, retry_before) = db
            .get_track_match_with_retry_flag(MetadataProviderId::Spotify, "t1")
            .expect("cached match");
        assert!(!retry_before);

        db.save_track_match_with_retry_flag(MetadataProviderId::Spotify, "t1", &cand, true)
            .unwrap();
        let (_, retry_after) = db
            .get_track_match_with_retry_flag(MetadataProviderId::Spotify, "t1")
            .expect("cached match after retry");
        assert!(retry_after);

        let _ = std::fs::remove_dir_all(&base);
    }
}
