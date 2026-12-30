mod backup;
mod cache;
mod downloads;
mod library;
mod radio;
mod settings;
mod stats;
#[cfg(test)]
mod tests;

pub use library::LocalLibraryPayload;

use crate::crypto::SecretStore;
use rusqlite::Connection;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

type SpotifyLikedCache = Option<(Arc<Vec<crate::models::Track>>, HashSet<String>)>;

#[derive(Clone)]
pub struct Database {
    conn: Arc<Mutex<Connection>>,
    crypto: Arc<SecretStore>,
    pub default_download_dir: PathBuf,
    spotify_liked_mem: Arc<Mutex<SpotifyLikedCache>>,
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

            CREATE TABLE IF NOT EXISTS liked_tombstones (
                track_key TEXT PRIMARY KEY,
                track_sig TEXT NOT NULL DEFAULT '',
                unliked_at INTEGER NOT NULL
            );

            CREATE TABLE IF NOT EXISTS pending_spotify_sync (
                track_key TEXT PRIMARY KEY,
                track_json TEXT NOT NULL,
                desired_liked INTEGER NOT NULL,
                updated_at INTEGER NOT NULL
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

            CREATE TABLE IF NOT EXISTS radio_matalo_station (
                vibe TEXT PRIMARY KEY,
                payload_json TEXT NOT NULL,
                generated_at INTEGER NOT NULL
            );

            CREATE TABLE IF NOT EXISTS radio_matalo_feedback (
                track_key TEXT PRIMARY KEY,
                action TEXT NOT NULL,
                updated_at INTEGER NOT NULL
            );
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
            spotify_liked_mem: Arc::new(Mutex::new(None)),
        })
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
