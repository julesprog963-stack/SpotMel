use super::{parse_civil_day, unix_now, Database};
use crate::models::{
    AlbumRef, ArtistRef, MetadataProviderId, ProfileStats, RankedAlbumStat, RankedArtistStat,
    RankedTrackStat, Track,
};
use rusqlite::{params, OptionalExtension};
use std::collections::{HashMap, HashSet};

impl Database {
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
