use super::{unix_now, Database};
use crate::models::{LyricsData, LyricsTranslation};
use rusqlite::{params, OptionalExtension};

impl Database {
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
}
