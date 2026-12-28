use crate::db::Database;
use crate::models::{AudioMatchCandidate, MetadataProviderId, Track};
use crate::providers::ytmusic::YtMusicClient;
use std::collections::HashSet;
#[cfg(not(any(target_os = "android", target_os = "ios")))]
use std::process::Command;

#[derive(Clone)]
pub struct AudioResolver {
    db: Database,
    ytmusic: YtMusicClient,
}

impl AudioResolver {
    pub fn new(db: Database, ytmusic: YtMusicClient) -> Self {
        Self { db, ytmusic }
    }

    pub async fn resolve_match(&self, track: &Track) -> Result<AudioMatchCandidate, String> {
        if let Some(ref vid) = track.yt_video_id {
            if is_youtube_id(vid) {
                return Ok(AudioMatchCandidate {
                    video_id: vid.clone(),
                    title: track.title.clone(),
                    uploader: track.primary_artist().to_string(),
                    duration_ms: track.duration_ms,
                    thumbnail_url: track.cover_url.clone(),
                    confidence: 1.0,
                    is_topic_channel: false,
                    user_pinned: false,
                });
            }
        }
        if track.provider == MetadataProviderId::Ytmusic && is_youtube_id(&track.id) {
            return Ok(AudioMatchCandidate {
                video_id: track.id.clone(),
                title: track.title.clone(),
                uploader: track.primary_artist().to_string(),
                duration_ms: track.duration_ms,
                thumbnail_url: track.cover_url.clone(),
                confidence: 1.0,
                is_topic_channel: false,
                user_pinned: false,
            });
        }

        if let Some(cached) = self.db.get_track_match(track.provider, &track.id) {
            if cached.user_pinned || cached.confidence >= 0.45 {
                return Ok(cached);
            }
        }

        let candidates = self.search_candidates(track).await?;
        let best = candidates
            .into_iter()
            .next()
            .ok_or_else(|| format!("No se encontró coincidencia en YouTube Music para '{}'", track.title))?;
        if best.confidence >= 0.45 {
            let _ = self.db.save_track_match(track.provider, &track.id, &best);
        }
        Ok(best)
    }

    pub async fn search_candidates(&self, track: &Track) -> Result<Vec<AudioMatchCandidate>, String> {
        let artists_joined = track
            .artists
            .iter()
            .map(|a| a.name.as_str())
            .collect::<Vec<_>>()
            .join(" ");
        let first_artist = track.artists.first().map(|a| a.name.as_str()).unwrap_or("");
        let clean = strip_edition_suffix(&track.title);

        let mut queries = Vec::new();
        if let Some(ref isrc) = track.isrc {
            if !isrc.trim().is_empty() {
                queries.push((isrc.trim().to_string(), true));
            }
        }
        let primary_q = format!("{} {}", track.title, artists_joined).trim().to_string();
        if !primary_q.is_empty() {
            queries.push((primary_q, true));
        }
        if !clean.is_empty() && clean != track.title && !first_artist.is_empty() {
            queries.push((format!("{clean} {first_artist}").trim().to_string(), true));
        }
        let base_title = if !clean.is_empty() { clean.as_str() } else { track.title.as_str() };
        let audio_q = format!("{base_title} {first_artist} audio").trim().to_string();
        let lyrics_q = format!("{base_title} {first_artist} lyrics").trim().to_string();

        let mut seen_ids = HashSet::new();
        let mut scored = Vec::new();
        let mut seen_queries = HashSet::new();

        for (q, _) in queries {
            if q.is_empty() || !seen_queries.insert(q.clone()) {
                continue;
            }
            if let Ok(results) = self.ytmusic.search_songs(&q).await {
                for r in results {
                    if !seen_ids.insert(r.id.clone()) {
                        continue;
                    }
                    let cand = score_candidate(track, &r);
                    scored.push(cand);
                }
            }
            if scored.iter().filter(|c| c.confidence >= 0.65).count() >= 3 {
                break;
            }
        }

        // Also query broader public audio/lyric uploads so non-age-restricted editions are available
        for fallback_q in [audio_q, lyrics_q] {
            if fallback_q.is_empty() || !seen_queries.insert(fallback_q.clone()) {
                continue;
            }
            if scored.len() >= 8 {
                break;
            }
            if let Ok(res) = self.ytmusic.search(&fallback_q).await {
                for r in res.tracks {
                    if !seen_ids.insert(r.id.clone()) {
                        continue;
                    }
                    let mut cand = score_candidate(track, &r);
                    // Slight nudge below primary official match so official still wins unless unusable
                    cand.confidence = (cand.confidence - 0.06).max(0.15);
                    scored.push(cand);
                }
            }
        }

        #[cfg(not(any(target_os = "android", target_os = "ios")))]
        if scored.is_empty() {
            if let Ok(fallback) = search_yt_dlp_desktop(track) {
                scored.extend(fallback);
            }
        }

        scored.sort_by(|a, b| {
            b.confidence
                .partial_cmp(&a.confidence)
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        scored.truncate(10);
        Ok(scored)
    }

    pub fn pin_match(&self, track: &Track, mut candidate: AudioMatchCandidate) -> Result<AudioMatchCandidate, String> {
        candidate.user_pinned = true;
        self.db.save_track_match(track.provider, &track.id, &candidate)?;
        Ok(candidate)
    }

    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    pub async fn extract_stream_url(
        &self,
        video_id: &str,
        quality: &str,
    ) -> Result<(String, String), String> {
        let vid = video_id.to_string();
        let qual = quality.to_string();
        tokio::task::spawn_blocking(move || extract_with_yt_dlp(&vid, &qual))
            .await
            .map_err(|e| e.to_string())?
    }

    #[cfg(target_os = "android")]
    pub async fn extract_stream_url(
        &self,
        video_id: &str,
        quality: &str,
    ) -> Result<(String, String), String> {
        let vid = video_id.to_string();
        let qual = quality.to_string();
        let raw = tokio::task::spawn_blocking(move || crate::audio::android::extract_audio_url(&vid, &qual))
            .await
            .map_err(|e| e.to_string())??;
        if let Some((ext, url)) = raw.split_once('|') {
            if url.starts_with("http") {
                return Ok((url.to_string(), ext.to_string()));
            }
        }
        if raw.starts_with("http") {
            return Ok((raw, "m4a".to_string()));
        }
        Err(raw)
    }

    #[cfg(target_os = "ios")]
    pub async fn extract_stream_url(
        &self,
        video_id: &str,
        _quality: &str,
    ) -> Result<(String, String), String> {
        Ok((format!("ytm://{video_id}"), "opus".to_string()))
    }
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn extract_with_yt_dlp(video_id: &str, quality: &str) -> Result<(String, String), String> {
    let format_expr = match quality {
        "low" => "bestaudio[abr<=70]/bestaudio",
        "normal" => "bestaudio[abr<=135]/bestaudio",
        "very_high" => "bestaudio[acodec=opus]/bestaudio",
        _ => "bestaudio[acodec=opus]/bestaudio[ext=m4a]/bestaudio",
    };

    let url = format!("https://music.youtube.com/watch?v={video_id}");
    let out = Command::new("yt-dlp")
        .args([
            "--no-playlist",
            "--no-warnings",
            "--js-runtimes",
            "node",
            "-f",
            format_expr,
            "--print",
            "%(acodec)s|%(ext)s|%(url)s",
            &url,
        ])
        .output()
        .map_err(|e| format!("No se pudo ejecutar yt-dlp: {e}"))?;

    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        return Err(format!("yt-dlp falló para {video_id}: {err}"));
    }

    let stdout = String::from_utf8_lossy(&out.stdout);
    let line = stdout
        .lines()
        .find(|l| l.contains("http"))
        .ok_or_else(|| "yt-dlp no devolvió URL de stream".to_string())?;
    let mut parts = line.splitn(3, '|');
    let _acodec = parts.next().unwrap_or("opus");
    let ext = parts.next().unwrap_or("webm").trim().to_string();
    let stream_url = parts
        .next()
        .map(|s| s.trim().to_string())
        .filter(|s| s.starts_with("http"))
        .ok_or_else(|| "Formato inesperado en salida de yt-dlp".to_string())?;
    Ok((stream_url, ext))
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn search_yt_dlp_desktop(track: &Track) -> Result<Vec<AudioMatchCandidate>, String> {
    let q = format!("ytsearch5:{} {}", track.title, track.primary_artist());
    let out = Command::new("yt-dlp")
        .args([
            "--flat-playlist",
            "--no-warnings",
            "--print",
            "%(id)s\t%(title)s\t%(uploader)s\t%(duration)s",
            &q,
        ])
        .output()
        .map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).to_string());
    }
    let text = String::from_utf8_lossy(&out.stdout);
    let mut out_list = Vec::new();
    for line in text.lines() {
        let cols: Vec<&str> = line.split('\t').collect();
        if cols.len() < 3 {
            continue;
        }
        let vid = cols[0].trim().to_string();
        if !is_youtube_id(&vid) {
            continue;
        }
        let title = cols[1].trim().to_string();
        let uploader = cols[2].trim().to_string();
        let dur_ms = cols
            .get(3)
            .and_then(|s| s.trim().parse::<f64>().ok())
            .map(|s| (s * 1000.0) as u64)
            .unwrap_or(0);
        let dummy = Track {
            id: vid.clone(),
            provider: MetadataProviderId::Ytmusic,
            title,
            artists: vec![crate::models::ArtistRef {
                id: String::new(),
                name: uploader,
            }],
            album: None,
            duration_ms: dur_ms,
            cover_url: Some(format!("https://i.ytimg.com/vi/{vid}/hqdefault.jpg")),
            isrc: None,
            explicit: false,
            external_uri: None,
            local_path: None,
            local_folder: None,
            yt_video_id: Some(vid),
        };
        out_list.push(score_candidate(track, &dummy));
    }
    Ok(out_list)
}

pub fn update_yt_dlp_binary() -> Result<String, String> {
    #[cfg(any(target_os = "android", target_os = "ios"))]
    {
        return Err("En Android se usa extractor nativo.".to_string());
    }
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    {
        let out = Command::new("yt-dlp")
            .arg("-U")
            .output()
            .map_err(|e| format!("Error ejecutando yt-dlp -U: {e}"))?;
        let combined = format!(
            "{}\n{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        )
        .trim()
        .to_string();
        if out.status.success() {
            Ok(combined)
        } else {
            Err(combined)
        }
    }
}

fn score_candidate(target: &Track, cand: &Track) -> AudioMatchCandidate {
    let mut confidence = 0.0f32;
    let cand_title_raw = cand.title.to_ascii_lowercase();
    let cand_title = normalize(&cand.title);
    let cand_core = normalize(&strip_edition_suffix(&cand.title));
    let cand_uploader = cand.primary_artist().to_string();
    let is_topic = cand_uploader.trim().to_ascii_lowercase().ends_with("- topic");
    let uploader_norm = normalize(&cand_uploader.replace("- Topic", "").replace("- topic", ""));

    let target_full_norm = normalize(&target.title);
    let target_core = normalize(&strip_edition_suffix(&target.title));
    let target_artists: Vec<String> = target
        .artists
        .iter()
        .map(|a| normalize(&a.name))
        .filter(|s| !s.is_empty())
        .collect();

    let target_tokens: Vec<&str> = target_core.split_whitespace().collect();
    let cand_tokens: HashSet<&str> = cand_core.split_whitespace().collect();
    let cand_full_tokens: HashSet<&str> = cand_title.split_whitespace().collect();

    let title_exact = !target_core.is_empty() && cand_core == target_core;
    let title_contains = !target_core.is_empty()
        && (cand_core.contains(&target_core)
            || cand_title.contains(&target_core)
            || (!target_tokens.is_empty()
                && target_tokens.iter().all(|tok| cand_full_tokens.contains(tok))));

    let token_overlap = if target_tokens.is_empty() {
        0.0f32
    } else {
        let matched = target_tokens
            .iter()
            .filter(|tok| cand_tokens.contains(*tok) || cand_full_tokens.contains(*tok))
            .count();
        matched as f32 / target_tokens.len() as f32
    };

    let uploader_match = !uploader_norm.is_empty()
        && target_artists
            .iter()
            .any(|a| uploader_norm.contains(a) || a.contains(&uploader_norm));
    let artist_in_title = target_artists.iter().any(|a| cand_title.contains(a));
    let album_in_title = target
        .album
        .as_ref()
        .map(|al| normalize(&al.name))
        .filter(|s| !s.is_empty())
        .map(|al| cand_title.contains(&al))
        .unwrap_or(false);

    if title_exact {
        confidence += 0.45;
    } else if title_contains {
        confidence += 0.35;
    } else if token_overlap >= 0.5 {
        confidence += 0.20 * token_overlap;
    } else if !target_tokens.is_empty() {
        // Hard penalty when the core song title does not match (prevents matching
        // e.g. "Getting Better - Remastered 2009" to "Something (Remastered 2009)").
        confidence -= 0.45;
    }

    if uploader_match {
        confidence += 0.30;
    }
    if cand.duration_ms > 0 && target.duration_ms > 0 {
        let diff = cand.duration_ms.abs_diff(target.duration_ms);
        if diff <= 10_000 {
            confidence += 0.20;
        } else if diff <= 30_000 {
            confidence += 0.10;
        }
    }
    if artist_in_title {
        confidence += 0.10;
    }
    if album_in_title {
        confidence += 0.05;
    }
    if is_topic && uploader_match {
        confidence += 0.10;
    }

    // Small tie-breaker bonus when the candidate matches the requested edition/year (only if title matched).
    if title_exact || title_contains {
        let target_edition = target_full_norm
            .strip_prefix(&target_core)
            .unwrap_or("")
            .trim();
        if !target_edition.is_empty() {
            for tok in target_edition.split_whitespace() {
                let is_year = tok.len() == 4 && tok.bytes().all(|b| b.is_ascii_digit());
                let is_qual = matches!(
                    tok,
                    "remaster" | "remastered" | "mix" | "remix" | "mono" | "stereo" | "live" | "acoustic" | "deluxe"
                );
                if (is_year || is_qual) && cand_title_raw.contains(tok) {
                    confidence += 0.05;
                    break;
                }
            }
        }
    }

    // Penalize obvious non-studio variants unless requested in original title
    let orig_lower = target.title.to_ascii_lowercase();
    for penalty_word in ["slowed", "reverb", "nightcore", "8d audio", "karaoke", "instrumental", "live"] {
        if cand_title.contains(penalty_word) && !orig_lower.contains(penalty_word) {
            confidence -= 0.25;
        }
    }

    AudioMatchCandidate {
        video_id: cand.id.clone(),
        title: cand.title.clone(),
        uploader: cand_uploader,
        duration_ms: cand.duration_ms,
        thumbnail_url: cand.cover_url.clone(),
        confidence: confidence.clamp(0.0, 1.0),
        is_topic_channel: is_topic,
        user_pinned: false,
    }
}

pub fn is_youtube_id(s: &str) -> bool {
    s.len() == 11
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

fn normalize(s: &str) -> String {
    s.to_lowercase()
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { ' ' })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn strip_edition_suffix(raw: &str) -> String {
    let base = strip_parens(raw);
    for sep in [" - ", " – ", " — "] {
        if let Some((head, tail)) = base.rsplit_once(sep) {
            let head_t = head.trim();
            if head_t.is_empty() {
                continue;
            }
            let tail_low = tail.trim().to_ascii_lowercase();
            let is_edition = [
                "remaster",
                "remix",
                "mix",
                "mono",
                "stereo",
                "deluxe",
                "bonus track",
                "single version",
                "album version",
                "radio edit",
                "original version",
                "explicit",
                "clean",
                "anniversary",
                "edition",
                "version",
            ]
            .iter()
            .any(|kw| tail_low.contains(kw))
                || tail_low
                    .split_whitespace()
                    .any(|tok| tok.len() == 4 && tok.bytes().all(|b| b.is_ascii_digit()));
            if is_edition {
                return head_t.to_string();
            }
        }
    }
    base
}

fn strip_parens(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut depth = 0usize;
    for ch in raw.chars() {
        match ch {
            '(' | '[' => depth += 1,
            ')' | ']' => depth = depth.saturating_sub(1),
            _ if depth == 0 => out.push(ch),
            _ => {}
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::ArtistRef;

    fn mk_track(id: &str, provider: MetadataProviderId, title: &str, artist: &str, dur_ms: u64) -> Track {
        Track {
            id: id.to_string(),
            provider,
            title: title.to_string(),
            artists: vec![ArtistRef { id: String::new(), name: artist.to_string() }],
            album: None,
            duration_ms: dur_ms,
            cover_url: None,
            isrc: None,
            explicit: false,
            external_uri: None,
            local_path: None,
            local_folder: None,
            yt_video_id: None,
        }
    }

    #[test]
    fn strip_edition_suffix_removes_remaster_and_mix_but_preserves_titles() {
        assert_eq!(strip_edition_suffix("Getting Better - Remastered 2009"), "Getting Better");
        assert_eq!(strip_edition_suffix("Modern Love - 2018 Remaster"), "Modern Love");
        assert_eq!(strip_edition_suffix("Getting Better (2017 Mix)"), "Getting Better");
        assert_eq!(strip_edition_suffix("Spider-Man - Theme"), "Spider-Man - Theme");
    }

    #[test]
    fn rejects_wrong_song_even_when_artist_duration_and_remaster_match() {
        let target = mk_track(
            "3LtOmWpTXLhilL5odoKysR",
            MetadataProviderId::Spotify,
            "Getting Better - Remastered 2009",
            "The Beatles",
            168_120,
        );
        let wrong_song = mk_track(
            "VWO3nEuWo4k",
            MetadataProviderId::Ytmusic,
            "Something (Remastered 2009)",
            "The Beatles",
            183_000,
        );
        let right_2017 = mk_track(
            "-y1NbvOLhZo",
            MetadataProviderId::Ytmusic,
            "Getting Better (2017 Mix)",
            "The Beatles",
            168_000,
        );
        let right_2009 = mk_track(
            "abcdefghijk",
            MetadataProviderId::Ytmusic,
            "Getting Better (Remastered 2009)",
            "The Beatles",
            168_000,
        );

        let s_wrong = score_candidate(&target, &wrong_song);
        let s_2017 = score_candidate(&target, &right_2017);
        let s_2009 = score_candidate(&target, &right_2009);

        assert!(s_wrong.confidence < 0.2, "wrong song got {}", s_wrong.confidence);
        assert!(s_2017.confidence >= 0.85, "right 2017 got {}", s_2017.confidence);
        assert!(s_2009.confidence > s_2017.confidence, "2009 ({}) should beat 2017 ({})", s_2009.confidence, s_2017.confidence);
    }

    #[test]
    fn modern_love_remaster_matches_plain_title_with_high_confidence() {
        let target = mk_track(
            "3gxEZXUjrNbl3TlSrTGbR5",
            MetadataProviderId::Spotify,
            "Modern Love - 2018 Remaster",
            "David Bowie",
            286_000,
        );
        let cand = mk_track(
            "cHzVjGBxOJs",
            MetadataProviderId::Ytmusic,
            "Modern Love",
            "David Bowie",
            286_000,
        );
        let s = score_candidate(&target, &cand);
        assert!(s.confidence >= 0.9, "got {}", s.confidence);
    }
}
