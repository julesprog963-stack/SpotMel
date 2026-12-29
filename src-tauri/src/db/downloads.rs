use super::{is_path_inside_dir, normalize_lookup_text, unix_now, Database};
use crate::models::{AudioMatchCandidate, DownloadEntry, MetadataProviderId, Track};
use rusqlite::{params, OptionalExtension};
use std::path::{Path, PathBuf};

impl Database {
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
}
