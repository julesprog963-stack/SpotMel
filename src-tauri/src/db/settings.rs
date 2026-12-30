use super::{unix_now, Database};
use crate::crypto::is_sensitive_key;
use crate::models::{AppSettings, AudioMatchCandidate, MetadataProviderId, ShuffleMode};
use rusqlite::{params, OptionalExtension};

impl Database {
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
        drop(conn);
        if key == "spotify_liked_cache" {
            if let Ok(mut cache) = self.spotify_liked_mem.lock() {
                *cache = None;
            }
        }
        Ok(())
    }

    pub fn delete_setting(&self, key: &str) -> Result<(), String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        conn.execute("DELETE FROM settings WHERE key = ?1", params![key])
            .map_err(|e| e.to_string())?;
        drop(conn);
        if key == "spotify_liked_cache" {
            if let Ok(mut cache) = self.spotify_liked_mem.lock() {
                *cache = None;
            }
        }
        Ok(())
    }

    /// Returns the parsed `spotify_liked_cache` list backed by an in-memory cache so
    /// frequent operations (`toggle_like`, `emit_state`, home feed) never re-parse ~400 KB JSON.
    pub fn cached_spotify_liked_tracks(&self) -> std::sync::Arc<Vec<crate::models::Track>> {
        if let Ok(guard) = self.spotify_liked_mem.lock() {
            if let Some((ref list, _)) = *guard {
                return std::sync::Arc::clone(list);
            }
        }
        let parsed: Vec<crate::models::Track> = self
            .get_setting("spotify_liked_cache")
            .and_then(|raw| serde_json::from_str(&raw).ok())
            .unwrap_or_default();
        let keys: std::collections::HashSet<String> = parsed.iter().map(|t| t.key()).collect();
        let arc = std::sync::Arc::new(parsed);
        if let Ok(mut guard) = self.spotify_liked_mem.lock() {
            *guard = Some((std::sync::Arc::clone(&arc), keys));
        }
        arc
    }

    /// O(1) membership check against the cached Spotify liked-track keys.
    #[cfg(any(target_os = "android", test))]
    pub fn is_in_spotify_liked_cache(&self, track_key: &str) -> bool {
        if let Ok(guard) = self.spotify_liked_mem.lock() {
            if let Some((_, ref keys)) = *guard {
                return keys.contains(track_key);
            }
        }
        let _ = self.cached_spotify_liked_tracks();
        self.spotify_liked_mem
            .lock()
            .ok()
            .and_then(|guard| guard.as_ref().map(|(_, keys)| keys.contains(track_key)))
            .unwrap_or(false)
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
}
