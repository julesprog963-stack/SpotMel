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

        if let Some((cached, retry_done)) = self.db.get_track_match_with_retry_flag(track.provider, &track.id) {
            if cached.user_pinned {
                return Ok(cached);
            }
            if cached.confidence >= 0.45 && cached_match_still_valid(track, &cached) {
                if should_retry_duration_mismatch(track, &cached, retry_done) {
                    let retry_best = self
                        .search_candidates(track)
                        .await
                        .ok()
                        .and_then(|cands| cands.into_iter().next());
                    let winner = pick_duration_retry_winner(track, &cached, retry_best.as_ref());
                    let _ = self
                        .db
                        .save_track_match_with_retry_flag(track.provider, &track.id, &winner, true);
                    return Ok(winner);
                }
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
        let artist_title_q = format!("{first_artist} {base_title}").trim().to_string();
        if !first_artist.is_empty() && !artist_title_q.is_empty() {
            queries.push((artist_title_q.clone(), true));
        }
        if !clean.is_empty() && clean != track.title && !first_artist.is_empty() {
            queries.push((format!("{clean} {first_artist}").trim().to_string(), true));
        }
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
            // Only early-exit when we already have a near-exact studio match
            if scored.iter().any(|c| c.confidence >= 0.90) && scored.len() >= 3 {
                break;
            }
        }

        // YT Music's MX/es songs index can hide official studio tracks for certain
        // query orders/international releases (e.g. ABBA - Dancing Queen). Fall back
        // to accent-folded US/en when no strong studio match was found yet.
        if !scored.iter().any(|c| c.confidence >= 0.85) {
            let intl_raw = if !artist_title_q.is_empty() {
                artist_title_q
            } else {
                format!("{base_title} {first_artist}").trim().to_string()
            };
            let intl_q = strip_diacritics(&intl_raw);
            if !intl_q.is_empty() {
                if let Ok(results) = self.ytmusic.search_songs_with_locale(&intl_q, "US", "en").await {
                    for r in results {
                        if !seen_ids.insert(r.id.clone()) {
                            continue;
                        }
                        scored.push(score_candidate(track, &r));
                    }
                }
            }
        }

        // Also query broader public audio/lyric uploads so non-age-restricted editions are available
        for fallback_q in [audio_q, lyrics_q] {
            if fallback_q.is_empty() || !seen_queries.insert(fallback_q.clone()) {
                continue;
            }
            if scored.iter().filter(|c| c.confidence >= 0.75).count() >= 3 {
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

        // Last-resort YouTube WEB fallback when WEB_REMIX did not produce any strong match
        if !scored.iter().any(|c| c.confidence >= 0.75) {
            let web_q = format!("{first_artist} {base_title}").trim().to_string();
            if !web_q.is_empty() {
                if let Ok(results) = self.ytmusic.search_youtube_web(&web_q).await {
                    for r in results.into_iter().take(12) {
                        if !seen_ids.insert(r.id.clone()) {
                            continue;
                        }
                        let mut cand = score_candidate(track, &r);
                        // Slightly below YT Music studio audio so official album tracks always win
                        cand.confidence = (cand.confidence - 0.08).max(0.15);
                        scored.push(cand);
                    }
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

fn has_large_duration_mismatch(target: &Track, cand: &AudioMatchCandidate) -> bool {
    target.duration_ms > 0
        && cand.duration_ms > 0
        && cand.duration_ms.abs_diff(target.duration_ms) > 60_000
}

fn should_retry_duration_mismatch(
    target: &Track,
    cached: &AudioMatchCandidate,
    retry_done: bool,
) -> bool {
    !retry_done && !cached.user_pinned && has_large_duration_mismatch(target, cached)
}

fn pick_duration_retry_winner(
    target: &Track,
    cached: &AudioMatchCandidate,
    retry_best: Option<&AudioMatchCandidate>,
) -> AudioMatchCandidate {
    let Some(best) = retry_best else {
        return cached.clone();
    };
    if best.confidence < 0.45 {
        return cached.clone();
    }
    let old_diff = if target.duration_ms > 0 && cached.duration_ms > 0 {
        cached.duration_ms.abs_diff(target.duration_ms)
    } else {
        u64::MAX
    };
    let new_diff = if target.duration_ms > 0 && best.duration_ms > 0 {
        best.duration_ms.abs_diff(target.duration_ms)
    } else {
        u64::MAX
    };
    let strictly_closer_duration = new_diff.saturating_add(10_000) < old_diff;
    let strictly_higher_conf = best.confidence > cached.confidence + 0.05;
    if strictly_closer_duration || strictly_higher_conf {
        best.clone()
    } else {
        cached.clone()
    }
}

fn cached_match_still_valid(target: &Track, cached: &AudioMatchCandidate) -> bool {
    let dummy = Track {
        id: cached.video_id.clone(),
        provider: MetadataProviderId::Ytmusic,
        title: cached.title.clone(),
        artists: vec![crate::models::ArtistRef {
            id: String::new(),
            name: cached.uploader.clone(),
        }],
        album: None,
        duration_ms: cached.duration_ms,
        cover_url: cached.thumbnail_url.clone(),
        isrc: None,
        explicit: false,
        external_uri: None,
        local_path: None,
        local_folder: None,
        yt_video_id: Some(cached.video_id.clone()),
    };
    score_candidate(target, &dummy).confidence >= 0.45
}

fn score_candidate(target: &Track, cand: &Track) -> AudioMatchCandidate {
    let mut confidence = 0.0f32;
    let cand_title_raw = cand.title.to_ascii_lowercase();
    let cand_title = normalize(&cand.title);
    let cand_core = normalize(&strip_edition_suffix(&cand.title));
    let cand_uploader = cand.primary_artist().to_string();
    let is_topic = cand_uploader.trim().to_ascii_lowercase().ends_with("- topic");
    let cand_artists_norm: Vec<String> = cand
        .artists
        .iter()
        .map(|a| normalize(&a.name.replace("- Topic", "").replace("- topic", "")))
        .filter(|s| !s.is_empty())
        .collect();
    let cand_artists_joined = cand_artists_norm.join(" ");
    let cand_album_norm = cand
        .album
        .as_ref()
        .map(|al| normalize(&al.name))
        .unwrap_or_default();

    let target_full_norm = normalize(&target.title);
    let target_core = normalize(&strip_edition_suffix(&target.title));
    let target_artists: Vec<String> = target
        .artists
        .iter()
        .map(|a| normalize(&a.name))
        .filter(|s| !s.is_empty())
        .collect();
    let target_album_norm = target
        .album
        .as_ref()
        .map(|al| normalize(&al.name))
        .unwrap_or_default();
    let target_context_norm = format!(
        "{target_full_norm} {} {target_album_norm}",
        target_artists.join(" ")
    );

    let target_tokens: Vec<&str> = target_core.split_whitespace().collect();
    let cand_tokens: HashSet<&str> = cand_core.split_whitespace().collect();
    let cand_full_tokens: HashSet<&str> = cand_title.split_whitespace().collect();

    let title_exact = !target_core.is_empty() && cand_core == target_core;
    let title_contains = !target_core.is_empty()
        && (contains_phrase(&cand_core, &target_core)
            || contains_phrase(&cand_title, &target_core)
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

    let is_tribute_credit = [
        "made famous by",
        "originally performed by",
        "in the style of",
        "tribute to",
        "karaoke",
        "backing track",
    ]
    .iter()
    .any(|phrase| {
        (contains_phrase(&cand_artists_joined, phrase)
            || contains_phrase(&cand_album_norm, phrase)
            || contains_phrase(&cand_title, phrase))
            && !contains_phrase(&target_context_norm, phrase)
    });

    let exact_uploader_match = !cand_artists_norm.is_empty()
        && target_artists.iter().any(|t| {
            cand_artists_norm.iter().any(|c| {
                c == t
                    || strip_leading_the(c) == strip_leading_the(t)
                    || vevo_matches(c, t)
            })
        });
    let uploader_match = !is_tribute_credit
        && (exact_uploader_match
            || (!cand_artists_norm.is_empty()
                && target_artists
                    .iter()
                    .any(|t| cand_artists_norm.iter().any(|c| contains_phrase(c, t)))));
    let artist_in_title = !is_tribute_credit
        && target_artists.iter().any(|a| contains_phrase(&cand_title, a));
    let album_in_title = !target_album_norm.is_empty()
        && contains_phrase(&cand_title, &target_album_norm);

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
    } else if !target_artists.is_empty() && !artist_in_title {
        // Prevent random cover artists singing the same title from hitting 0.45.
        confidence -= 0.30;
    }
    if is_tribute_credit {
        confidence -= 0.35;
    } else if !exact_uploader_match && !cand_album_norm.is_empty() {
        let cover_album = [
            "tribute",
            "karaoke",
            "cover",
            "covers",
            "lounge",
            "workout",
            "lullaby",
            "music box",
            "8 bit",
            "performs",
            "plays",
            "sings",
        ]
        .iter()
        .any(|kw| {
            contains_phrase(&cand_album_norm, kw) && !contains_phrase(&target_context_norm, kw)
        });
        if cover_album {
            confidence -= 0.35;
        }
    }

    if cand.duration_ms > 0 && target.duration_ms > 0 {
        let diff = cand.duration_ms.abs_diff(target.duration_ms);
        if diff <= 10_000 {
            confidence += 0.20;
        } else if diff <= 30_000 {
            confidence += 0.10;
        } else if diff > 120_000 {
            confidence -= 0.40;
        } else if diff > 60_000 {
            confidence -= 0.20;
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
                let is_year = is_four_digit_year(tok);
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
    for penalty_word in [
        "slowed",
        "reverb",
        "nightcore",
        "8d audio",
        "karaoke",
        "instrumental",
        "live",
        "en vivo",
        "ao vivo",
        "in concert",
        "remix",
        "remixed",
        "mashup",
        "extended",
        "club mix",
        "club extended",
        "club remix",
        "club edit",
        "club version",
        "workout",
        "tribute",
        "cover",
        "covers",
        "acoustic",
        "acústico",
        "acustico",
        "saxophone",
        "piano version",
        "lullaby",
        "music box",
        "8 bit",
        "sped up",
        "speed up",
        "orchestra",
        "symphony",
        "string quartet",
        "bpm",
    ] {
        if contains_phrase(&cand_title, penalty_word)
            && !contains_phrase(&target_full_norm, penalty_word)
        {
            confidence -= 0.30;
        }
    }
    if has_unrequested_mix(&cand_title, &target_full_norm, uploader_match) {
        confidence -= 0.30;
    }
    // Gentle nudge so official studio audio edges out music/lyric videos on ties.
    for video_tag in ["official music video", "music video", "video oficial", "lyric video"] {
        if contains_phrase(&cand_title, video_tag)
            && !contains_phrase(&target_full_norm, video_tag)
        {
            confidence -= 0.03;
            break;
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

fn contains_phrase(haystack: &str, needle: &str) -> bool {
    if haystack.is_empty() || needle.is_empty() {
        return false;
    }
    let h: Vec<&str> = haystack.split_whitespace().collect();
    let n: Vec<&str> = needle.split_whitespace().collect();
    if n.len() > h.len() {
        return false;
    }
    h.windows(n.len()).any(|w| w == n.as_slice())
}

fn strip_leading_the(s: &str) -> &str {
    s.strip_prefix("the ").unwrap_or(s)
}

fn vevo_matches(cand_norm: &str, target_norm: &str) -> bool {
    if let Some(prefix) = cand_norm.strip_suffix("vevo") {
        let p = prefix.replace(' ', "");
        let t = target_norm.replace(' ', "");
        return !p.is_empty() && p == t;
    }
    false
}

fn is_four_digit_year(tok: &str) -> bool {
    tok.len() == 4
        && tok.bytes().all(|b| b.is_ascii_digit())
        && tok.parse::<u16>().map(|y| (1900..=2099).contains(&y)).unwrap_or(false)
}

fn has_unrequested_mix(cand_title_norm: &str, target_full_norm: &str, uploader_match: bool) -> bool {
    if contains_phrase(target_full_norm, "mix") {
        return false;
    }
    let mut prev = "";
    for tok in cand_title_norm.split_whitespace() {
        if tok == "mix" {
            // Allow official artist year mixes like "(2017 Mix)" or "(2022 Mix)".
            if !(uploader_match && is_four_digit_year(prev)) {
                return true;
            }
        }
        prev = tok;
    }
    false
}

pub fn is_youtube_id(s: &str) -> bool {
    s.len() == 11
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

fn strip_diacritics(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            'á' | 'à' | 'ä' | 'â' | 'ã' | 'å' => 'a',
            'Á' | 'À' | 'Ä' | 'Â' | 'Ã' | 'Å' => 'A',
            'é' | 'è' | 'ë' | 'ê' => 'e',
            'É' | 'È' | 'Ë' | 'Ê' => 'E',
            'í' | 'ì' | 'ï' | 'î' => 'i',
            'Í' | 'Ì' | 'Ï' | 'Î' => 'I',
            'ó' | 'ò' | 'ö' | 'ô' | 'õ' => 'o',
            'Ó' | 'Ò' | 'Ö' | 'Ô' | 'Õ' => 'O',
            'ú' | 'ù' | 'ü' | 'û' => 'u',
            'Ú' | 'Ù' | 'Ü' | 'Û' => 'U',
            'ñ' => 'n',
            'Ñ' => 'N',
            'ç' => 'c',
            'Ç' => 'C',
            'ý' | 'ÿ' => 'y',
            'Ý' => 'Y',
            other => other,
        })
        .collect()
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

    #[test]
    fn dancing_queen_rejects_abbacadabra_remix_and_covers_and_picks_abba() {
        let target = mk_track(
            "0GjEhVFGZW8afUYGChu3Rr",
            MetadataProviderId::Spotify,
            "Dancing Queen",
            "ABBA",
            230_400,
        );
        let almighty_mix = mk_track(
            "Ty7XLWI0ihI",
            MetadataProviderId::Ytmusic,
            "Dancing Queen (Almighty Mix)",
            "Abbacadabra",
            413_000,
        );
        let mut erato_cover = mk_track(
            "L_E_yJqPMKU",
            MetadataProviderId::Ytmusic,
            "Dancing Queen",
            "Erato",
            195_000,
        );
        erato_cover.album = Some(crate::models::AlbumRef {
            id: "MPREb_test".to_string(),
            name: "Covers".to_string(),
            cover_url: None,
        });
        let abbamania_tribute = Track {
            id: "sZJzwFlaqXQ".to_string(),
            provider: MetadataProviderId::Ytmusic,
            title: "Dancing queen".to_string(),
            artists: vec![
                ArtistRef { id: String::new(), name: "Abbamania".to_string() },
                ArtistRef { id: String::new(), name: "Made famous by Abba".to_string() },
            ],
            album: None,
            duration_ms: 201_000,
            cover_url: None,
            isrc: None,
            explicit: false,
            external_uri: None,
            local_path: None,
            local_folder: None,
            yt_video_id: None,
        };
        let official_audio = mk_track(
            "YkLLcIKhJ64",
            MetadataProviderId::Ytmusic,
            "Dancing Queen",
            "ABBA",
            231_000,
        );
        let official_mv = mk_track(
            "xFrGuyw1V8s",
            MetadataProviderId::Ytmusic,
            "ABBA - Dancing Queen (Official Music Video)",
            "AbbaVEVO",
            233_000,
        );

        let s_almighty = score_candidate(&target, &almighty_mix);
        let s_erato = score_candidate(&target, &erato_cover);
        let s_tribute = score_candidate(&target, &abbamania_tribute);
        let s_official = score_candidate(&target, &official_audio);
        let s_mv = score_candidate(&target, &official_mv);

        assert!(s_almighty.confidence < 0.2, "almighty got {}", s_almighty.confidence);
        assert!(s_erato.confidence < 0.2, "erato got {}", s_erato.confidence);
        assert!(s_tribute.confidence < 0.2, "tribute got {}", s_tribute.confidence);
        assert!(s_official.confidence >= 0.9, "official got {}", s_official.confidence);
        assert!(
            s_official.confidence > s_mv.confidence,
            "studio audio ({}) should beat mv ({})",
            s_official.confidence,
            s_mv.confidence
        );
        assert!(!cached_match_still_valid(&target, &s_almighty));
        assert!(cached_match_still_valid(&target, &s_official));
    }

    #[test]
    fn contains_phrase_prevents_substring_false_positives() {
        assert!(!contains_phrase("abbacadabra", "abba"));
        assert!(!contains_phrase("abbamania", "abba"));
        assert!(contains_phrase("abba topic", "abba"));
        assert!(!contains_phrase("alive", "live"));
        assert!(!contains_phrase("undercover", "cover"));
        assert!(vevo_matches("abbavevo", "abba"));
        assert!(!vevo_matches("abbacadabra", "abba"));
        assert!(!has_unrequested_mix("getting better 2017 mix", "getting better remastered 2009", true));
        assert!(has_unrequested_mix("dancing queen almighty mix", "dancing queen", true));
        assert!(has_unrequested_mix("dancing queen 2024 mix", "dancing queen", false));
    }

    #[test]
    fn cached_valid_tracks_stay_valid() {
        let cran = mk_track(
            "2Qdnk7tbc4onLOIPd1eSNE",
            MetadataProviderId::Spotify,
            "When You're Gone",
            "The Cranberries",
            232_200,
        );
        let cran_cached = AudioMatchCandidate {
            video_id: "xkbVRGxsd8E".to_string(),
            title: "When You're Gone".to_string(),
            uploader: "The Cranberries".to_string(),
            duration_ms: 297_000,
            thumbnail_url: None,
            confidence: 0.65,
            is_topic_channel: false,
            user_pinned: false,
        };
        assert!(cached_match_still_valid(&cran, &cran_cached));

        let perales = mk_track(
            "7aSxNjoVoAwNL7HDAKwGtC",
            MetadataProviderId::Spotify,
            "¿Y Cómo Es Él?",
            "José Luis Perales",
            248_000,
        );
        let perales_cached = AudioMatchCandidate {
            video_id: "f9sGyvLfQk4".to_string(),
            title: "¿Y Cómo Es Él?".to_string(),
            uploader: "José Luis Perales".to_string(),
            duration_ms: 248_000,
            thumbnail_url: None,
            confidence: 0.95,
            is_topic_channel: false,
            user_pinned: false,
        };
        assert!(cached_match_still_valid(&perales, &perales_cached));
    }

    #[test]
    fn strip_diacritics_folds_spanish_accents() {
        assert_eq!(strip_diacritics("José José Almohada"), "Jose Jose Almohada");
        assert_eq!(strip_diacritics("¿Y Cómo Es Él? Niño"), "¿Y Como Es El? Nino");
    }

    #[test]
    fn almohada_rejects_gian_marco_and_picks_jose_jose() {
        let target = mk_track(
            "69cgiu9Ifd9Sh0FMWZsASJ",
            MetadataProviderId::Spotify,
            "Almohada",
            "José José",
            211_866,
        );
        let gian_marco = mk_track(
            "9C1S-GZi2_Y",
            MetadataProviderId::Ytmusic,
            "Almohada",
            "Gian Marco",
            231_000,
        );
        let jose_jose = mk_track(
            "i_91p6iBY_4",
            MetadataProviderId::Ytmusic,
            "Almohada",
            "José José",
            212_000,
        );
        let s_cover = score_candidate(&target, &gian_marco);
        let s_orig = score_candidate(&target, &jose_jose);
        assert!(s_cover.confidence < 0.45, "cover got {}", s_cover.confidence);
        assert!(!cached_match_still_valid(&target, &s_cover));
        assert!(s_orig.confidence >= 0.9, "orig got {}", s_orig.confidence);
    }

    #[test]
    fn duration_mismatch_retry_runs_once_and_prefers_closer_duration() {
        let target = mk_track(
            "when_youre_gone",
            MetadataProviderId::Spotify,
            "When You're Gone",
            "The Cranberries",
            232_000,
        );
        let stale = AudioMatchCandidate {
            video_id: "xkbVRGxsd8E".to_string(),
            title: "When You're Gone".to_string(),
            uploader: "The Cranberries - Topic".to_string(),
            duration_ms: 297_000,
            thumbnail_url: None,
            confidence: 0.55,
            is_topic_channel: true,
            user_pinned: false,
        };
        assert!(should_retry_duration_mismatch(&target, &stale, false));
        assert!(!should_retry_duration_mismatch(&target, &stale, true));
        let mut pinned = stale.clone();
        pinned.user_pinned = true;
        assert!(!should_retry_duration_mismatch(&target, &pinned, false));

        let closer = AudioMatchCandidate {
            video_id: "exact123456".to_string(),
            duration_ms: 233_000,
            confidence: 0.72,
            ..stale.clone()
        };
        assert_eq!(
            pick_duration_retry_winner(&target, &stale, Some(&closer)).video_id,
            "exact123456"
        );
        // Low-confidence replacement must not replace the existing valid cached match.
        let low_conf = AudioMatchCandidate {
            video_id: "bad99999999".to_string(),
            duration_ms: 232_000,
            confidence: 0.30,
            ..stale.clone()
        };
        assert_eq!(
            pick_duration_retry_winner(&target, &stale, Some(&low_conf)).video_id,
            "xkbVRGxsd8E"
        );
        assert_eq!(
            pick_duration_retry_winner(&target, &stale, None).video_id,
            "xkbVRGxsd8E"
        );
    }
}
