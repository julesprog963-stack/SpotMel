use super::{unix_now, Database};
use crate::models::RadioMataloStation;
use rusqlite::{params, OptionalExtension};
use std::collections::HashSet;

const DISMISSED_TTL_SECS: i64 = 90 * 86_400;

impl Database {
    pub fn load_radio_station(&self, vibe: &str) -> Option<RadioMataloStation> {
        let conn = self.conn.lock().ok()?;
        let row: Option<(String, i64)> = conn
            .query_row(
                "SELECT payload_json, generated_at FROM radio_matalo_station WHERE vibe = ?1",
                params![vibe],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()
            .ok()?;
        let (json, generated_at) = row?;
        let mut station: RadioMataloStation = serde_json::from_str(&json).ok()?;
        station.generated_at = generated_at;
        let now = unix_now();
        station.updated_ago_secs = (now - generated_at).max(0);
        Some(station)
    }

    pub fn save_radio_station(&self, station: &RadioMataloStation) {
        let Ok(json) = serde_json::to_string(station) else {
            return;
        };
        if let Ok(conn) = self.conn.lock() {
            let _ = conn.execute(
                "INSERT INTO radio_matalo_station (vibe, payload_json, generated_at)
                 VALUES (?1, ?2, ?3)
                 ON CONFLICT(vibe) DO UPDATE SET
                   payload_json = excluded.payload_json,
                   generated_at = excluded.generated_at",
                params![station.vibe.as_str(), json, station.generated_at],
            );
        }
    }

    pub fn set_radio_feedback(&self, track_key: &str, action: &str) -> Result<(), String> {
        if !matches!(action, "dismissed" | "liked" | "heard" | "skipped") {
            return Err("Acción de feedback inválida".to_string());
        }
        let cleaned = track_key.trim();
        if cleaned.is_empty() || cleaned.len() > 240 {
            return Err("track_key inválido".to_string());
        }
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        conn.execute(
            "INSERT INTO radio_matalo_feedback (track_key, action, updated_at)
             VALUES (?1, ?2, ?3)
             ON CONFLICT(track_key) DO UPDATE SET
               action = excluded.action,
               updated_at = excluded.updated_at",
            params![cleaned, action, unix_now()],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn remove_track_from_cached_radio_stations(&self, track_key: &str) {
        let Ok(conn) = self.conn.lock() else {
            return;
        };
        let rows: Vec<(String, String, i64)> = conn
            .prepare("SELECT vibe, payload_json, generated_at FROM radio_matalo_station")
            .and_then(|mut stmt| {
                stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
                    .map(|iter| iter.filter_map(|x| x.ok()).collect())
            })
            .unwrap_or_default();

        for (vibe, json, generated_at) in rows {
            let Ok(mut station) = serde_json::from_str::<RadioMataloStation>(&json) else {
                continue;
            };
            let before = station.items.len();
            station.items.retain(|it| it.track.key() != track_key);
            if station.items.len() == before {
                continue;
            }
            station.counts = crate::discovery::count_buckets(&station.items);
            if let Ok(updated) = serde_json::to_string(&station) {
                let _ = conn.execute(
                    "UPDATE radio_matalo_station SET payload_json = ?1, generated_at = ?2 WHERE vibe = ?3",
                    params![updated, generated_at, vibe],
                );
            }
        }
    }

    pub fn list_radio_dismissed_keys(&self) -> HashSet<String> {
        let cutoff = unix_now() - DISMISSED_TTL_SECS;
        let mut out = HashSet::new();
        let Ok(conn) = self.conn.lock() else {
            return out;
        };
        if let Ok(mut stmt) = conn.prepare(
            "SELECT track_key FROM radio_matalo_feedback
             WHERE action IN ('dismissed', 'skipped') AND updated_at >= ?1
             ORDER BY updated_at DESC
             LIMIT 600",
        ) {
            if let Ok(rows) = stmt.query_map(params![cutoff], |r| r.get::<_, String>(0)) {
                for key in rows.flatten() {
                    out.insert(key);
                }
            }
        }
        out
    }

    pub fn list_play_event_signatures(&self, limit: usize) -> Vec<(String, String)> {
        let Ok(conn) = self.conn.lock() else {
            return vec![];
        };
        let Ok(mut stmt) = conn.prepare(
            "SELECT title, artist FROM play_events
             GROUP BY title, artist
             ORDER BY MAX(played_at) DESC
             LIMIT ?1",
        ) else {
            return vec![];
        };
        stmt.query_map(params![limit.max(1) as i64], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
        })
        .map(|iter| iter.filter_map(|x| x.ok()).collect())
        .unwrap_or_default()
    }
}
