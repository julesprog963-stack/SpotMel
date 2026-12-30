use super::{unix_now, unix_now_ms, Database};
use crate::models::{MetadataProviderId, PlaylistDetail, PlaylistSummary, Track};
use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};

pub(super) const LOCAL_COVER_PREFIX: &str = "cvr:";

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


impl Database {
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
    /// Keeps all non-Spotify local/YTMusic likes, recently liked tracks within the
    /// grace window, and any track still queued in `pending_spotify_sync` (`desired_liked = 1`).
    pub fn prune_stale_local_spotify_likes(
        &self,
        active_spotify_ids: &std::collections::HashSet<String>,
        max_liked_at: i64,
    ) -> usize {
        let Ok(conn) = self.conn.lock() else {
            return 0;
        };
        let pending_like_keys: HashSet<String> = match conn.prepare(
            "SELECT track_key FROM pending_spotify_sync WHERE desired_liked = 1",
        ) {
            Ok(mut stmt) => match stmt.query_map([], |row| row.get::<_, String>(0)) {
                Ok(iter) => iter.filter_map(|r| r.ok()).collect(),
                Err(_) => HashSet::new(),
            },
            Err(_) => HashSet::new(),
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
            if liked_at > max_liked_at || pending_like_keys.contains(&key) {
                continue;
            }
            let id = key.strip_prefix("spotify:").unwrap_or("");
            if !id.is_empty()
                && !active_spotify_ids.contains(id)
                && conn
                    .execute("DELETE FROM liked_local WHERE track_key = ?1", params![key])
                    .is_ok()
            {
                removed += 1;
            }
        }
        removed
    }

    pub fn record_like_tombstone(
        &self,
        track_key: &str,
        track_sig: &str,
        unliked_at: i64,
    ) -> Result<(), String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        conn.execute(
            "INSERT INTO liked_tombstones (track_key, track_sig, unliked_at)
             VALUES (?1, ?2, ?3)
             ON CONFLICT(track_key) DO UPDATE SET
               track_sig = CASE WHEN excluded.track_sig != '' THEN excluded.track_sig ELSE liked_tombstones.track_sig END,
               unliked_at = excluded.unliked_at",
            params![track_key, track_sig, unliked_at],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn clear_like_tombstone(&self, track_key: &str, track_sig: &str) -> Result<(), String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        if !track_sig.is_empty() && !track_sig.starts_with("::") {
            conn.execute(
                "DELETE FROM liked_tombstones WHERE track_key = ?1 OR track_sig = ?2",
                params![track_key, track_sig],
            )
            .map_err(|e| e.to_string())?;
        } else {
            conn.execute(
                "DELETE FROM liked_tombstones WHERE track_key = ?1",
                params![track_key],
            )
            .map_err(|e| e.to_string())?;
        }
        Ok(())
    }

    pub fn upsert_pending_spotify_sync(
        &self,
        track: &Track,
        desired_liked: bool,
        updated_at: i64,
    ) -> Result<(), String> {
        let key = track.key();
        let track_json = serde_json::to_string(track).map_err(|e| e.to_string())?;
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        conn.execute(
            "INSERT INTO pending_spotify_sync (track_key, track_json, desired_liked, updated_at)
             VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT(track_key) DO UPDATE SET
               track_json = excluded.track_json,
               desired_liked = excluded.desired_liked,
               updated_at = excluded.updated_at",
            params![key, track_json, if desired_liked { 1 } else { 0 }, updated_at],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn remove_pending_spotify_sync(&self, track_key: &str) -> Result<(), String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        conn.execute(
            "DELETE FROM pending_spotify_sync WHERE track_key = ?1",
            params![track_key],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn has_pending_spotify_sync(&self) -> bool {
        let Ok(conn) = self.conn.lock() else {
            return false;
        };
        conn.query_row("SELECT 1 FROM pending_spotify_sync LIMIT 1", [], |_| Ok(true))
            .optional()
            .ok()
            .flatten()
            .unwrap_or(false)
    }

    pub fn list_pending_spotify_sync(&self) -> Vec<(Track, bool, i64)> {
        let Ok(conn) = self.conn.lock() else {
            return vec![];
        };
        let Ok(mut stmt) = conn.prepare(
            "SELECT track_json, desired_liked, updated_at
             FROM pending_spotify_sync
             ORDER BY updated_at ASC",
        ) else {
            return vec![];
        };
        let rows = match stmt.query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, i64>(1)?,
                row.get::<_, i64>(2)?,
            ))
        }) {
            Ok(iter) => iter
                .filter_map(|r| r.ok())
                .filter_map(|(raw, liked_i64, ts)| {
                    serde_json::from_str::<Track>(&raw)
                        .ok()
                        .map(|t| (t, liked_i64 != 0, ts))
                })
                .collect(),
            Err(_) => vec![],
        };
        rows
    }

    pub fn pending_spotify_unlike_keys_and_sigs(&self) -> (HashSet<String>, HashSet<String>) {
        let mut keys = HashSet::new();
        let mut sigs = HashSet::new();
        for (track, desired_liked, _) in self.list_pending_spotify_sync() {
            if !desired_liked {
                keys.insert(track.key());
                let sig = crate::commands::library::track_canonical_signature(&track);
                if !sig.starts_with("::") {
                    sigs.insert(sig);
                }
            }
        }
        (keys, sigs)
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
                    && conn
                        .execute("DELETE FROM liked_local WHERE track_key = ?1", params![key])
                        .is_ok()
                {
                    removed += 1;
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
}
