use crate::db::Database;
use crate::models::{LyricLine, LyricsData, Track};
use lofty::prelude::{ItemKey, TaggedFileExt};
use lofty::probe::Probe;
use reqwest::Client;
use serde::Deserialize;
use std::path::Path;

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct LrclibResponse {
    track_name: Option<String>,
    #[allow(dead_code)]
    artist_name: Option<String>,
    synced_lyrics: Option<String>,
    plain_lyrics: Option<String>,
    duration: Option<f64>,
}

pub fn is_generic_artist(artist: &str) -> bool {
    let low = artist.trim().to_ascii_lowercase();
    low.is_empty()
        || matches!(
            low.as_str(),
            "archivo local" | "artista desconocido" | "unknown" | "<unknown>" | "unknown artist"
        )
}

fn parse_raw_lyrics_text(raw: &str, source: &str) -> Option<LyricsData> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let parsed_lines = parse_lrc(trimmed);
    if !parsed_lines.is_empty() {
        return Some(LyricsData {
            synced: true,
            lines: parsed_lines,
            plain: Some(trimmed.to_string()),
            source: source.to_string(),
        });
    }
    let plain_lines: Vec<LyricLine> = trimmed
        .lines()
        .map(|l| LyricLine {
            time_ms: None,
            text: l.to_string(),
        })
        .collect();
    if plain_lines.is_empty() {
        return None;
    }
    Some(LyricsData {
        synced: false,
        lines: plain_lines,
        plain: Some(trimmed.to_string()),
        source: source.to_string(),
    })
}

fn read_local_embedded_or_sidecar_lyrics(local_path: &str) -> Option<LyricsData> {
    if local_path.starts_with("content://")
        || local_path.starts_with("http://")
        || local_path.starts_with("https://")
    {
        return None;
    }
    let path = Path::new(local_path);
    let lrc_path = path.with_extension("lrc");
    if lrc_path.is_file() {
        if let Ok(raw) = std::fs::read_to_string(&lrc_path) {
            if let Some(data) = parse_raw_lyrics_text(&raw, "Archivo .lrc") {
                return Some(data);
            }
        }
    }
    if path.is_file() {
        if let Ok(tagged) = Probe::open(path).and_then(|p| p.read()) {
            if let Some(tag) = tagged.primary_tag().or_else(|| tagged.first_tag()) {
                if let Some(raw) = tag.get_string(&ItemKey::Lyrics) {
                    if let Some(data) = parse_raw_lyrics_text(raw, "Etiqueta local") {
                        return Some(data);
                    }
                }
            }
        }
    }
    None
}

pub async fn fetch_lyrics(db: &Database, client: &Client, track: &Track) -> Result<LyricsData, String> {
    let cache_key = track.key();
    if let Some(cached) = db.get_cached_lyrics(&cache_key) {
        return Ok(cached);
    }

    if let Some(ref lp) = track.local_path {
        if let Some(local_lyrics) = read_local_embedded_or_sidecar_lyrics(lp) {
            db.save_cached_lyrics(&cache_key, &local_lyrics);
            return Ok(local_lyrics);
        }
    }

    if db.load_app_settings().offline_mode {
        return Ok(LyricsData {
            synced: false,
            lines: vec![],
            plain: None,
            source: "Offline".to_string(),
        });
    }

    let artist = track.primary_artist();
    let title = clean_title(&track.title);
    let album = track.album.as_ref().map(|a| a.name.as_str()).unwrap_or("");
    let duration_secs = (track.duration_ms / 1000).max(1);

    if !is_generic_artist(artist) {
        let res = client
            .get("https://lrclib.net/api/get")
            .header("User-Agent", "SpotMel/0.1.0 (https://github.com/spotmel)")
            .query(&[
                ("track_name", title.as_str()),
                ("artist_name", artist),
                ("album_name", album),
                ("duration", &duration_secs.to_string()),
            ])
            .send()
            .await;

        if let Ok(resp) = res {
            if resp.status().is_success() {
                if let Ok(body) = resp.json::<LrclibResponse>().await {
                    if let Some(parsed) = convert_lrclib(body) {
                        db.save_cached_lyrics(&cache_key, &parsed);
                        return Ok(parsed);
                    }
                }
            }
        }

        let search_resp = client
            .get("https://lrclib.net/api/search")
            .header("User-Agent", "SpotMel/0.1.0 (https://github.com/spotmel)")
            .query(&[("track_name", title.as_str()), ("artist_name", artist)])
            .send()
            .await;

        if let Ok(resp) = search_resp {
            if resp.status().is_success() {
                let list = resp.json::<Vec<LrclibResponse>>().await.unwrap_or_default();
                if let Some(first) = pick_best_lrclib_match(list, &title, track.duration_ms) {
                    db.save_cached_lyrics(&cache_key, &first);
                    return Ok(first);
                }
            }
        }
    }

    if is_generic_artist(artist) {
        let fallback_resp = client
            .get("https://lrclib.net/api/search")
            .header("User-Agent", "SpotMel/0.1.0 (https://github.com/spotmel)")
            .query(&[("q", title.as_str())])
            .send()
            .await
            .map_err(|e| format!("Error consultando LRCLIB: {e}"))?;

        if fallback_resp.status().is_success() {
            let list = fallback_resp
                .json::<Vec<LrclibResponse>>()
                .await
                .unwrap_or_default();
            if let Some(first) = pick_best_lrclib_match(list, &title, track.duration_ms) {
                db.save_cached_lyrics(&cache_key, &first);
                return Ok(first);
            }
        }
    }

    Ok(LyricsData {
        synced: false,
        lines: vec![],
        plain: None,
        source: "LRCLIB".to_string(),
    })
}

fn title_matches_expected(cand_title: Option<&str>, expected_title: &str) -> bool {
    let Some(raw) = cand_title.map(str::trim).filter(|s| !s.is_empty()) else {
        return true;
    };
    let expected_words: std::collections::HashSet<String> = expected_title
        .to_ascii_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(|w| w.to_string())
        .collect();
    if expected_words.is_empty() {
        return true;
    }
    let cand_words: std::collections::HashSet<String> = raw
        .to_ascii_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(|w| w.to_string())
        .collect();
    let matched = expected_words.intersection(&cand_words).count();
    (matched as f32 / expected_words.len() as f32) >= 0.5
}

fn pick_best_lrclib_match(
    list: Vec<LrclibResponse>,
    expected_title: &str,
    duration_ms: u64,
) -> Option<LyricsData> {
    let target_secs = (duration_ms as f64) / 1000.0;
    let mut best: Option<(i64, LyricsData)> = None;
    for item in list {
        if !title_matches_expected(item.track_name.as_deref(), expected_title) {
            continue;
        }
        let dur = item.duration;
        let Some(data) = convert_lrclib(item) else {
            continue;
        };
        if duration_ms > 0 {
            if let Some(item_dur) = dur {
                let diff = (item_dur - target_secs).abs();
                if diff > 20.0 {
                    continue;
                }
                let score = (if data.synced { 1000 } else { 100 }) - (diff as i64 * 10);
                if best.as_ref().map(|(s, _)| score > *s).unwrap_or(true) {
                    best = Some((score, data));
                }
                continue;
            }
        }
        let score = if data.synced { 500 } else { 50 };
        if best.as_ref().map(|(s, _)| score > *s).unwrap_or(true) {
            best = Some((score, data));
        }
    }
    best.map(|(_, data)| data)
}

fn convert_lrclib(body: LrclibResponse) -> Option<LyricsData> {
    if let Some(synced) = body.synced_lyrics.filter(|s| !s.trim().is_empty()) {
        let lines = parse_lrc(&synced);
        if !lines.is_empty() {
            return Some(LyricsData {
                synced: true,
                lines,
                plain: body.plain_lyrics,
                source: "LRCLIB".to_string(),
            });
        }
    }
    if let Some(plain) = body.plain_lyrics.filter(|s| !s.trim().is_empty()) {
        let lines = plain
            .lines()
            .map(|l| LyricLine {
                time_ms: None,
                text: l.to_string(),
            })
            .collect();
        return Some(LyricsData {
            synced: false,
            lines,
            plain: Some(plain),
            source: "LRCLIB".to_string(),
        });
    }
    None
}

fn clean_title(raw: &str) -> String {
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

fn parse_lrc(lrc: &str) -> Vec<LyricLine> {
    let mut lines = Vec::new();
    for raw_line in lrc.lines() {
        let trimmed = raw_line.trim();
        if !trimmed.starts_with('[') {
            continue;
        }
        let Some(end_bracket) = trimmed.find(']') else {
            continue;
        };
        let tag = &trimmed[1..end_bracket];
        let Some(time_ms) = parse_lrc_timestamp(tag) else {
            continue;
        };
        let text = trimmed[end_bracket + 1..].trim().to_string();
        lines.push(LyricLine {
            time_ms: Some(time_ms),
            text,
        });
    }
    lines.sort_by_key(|l| l.time_ms.unwrap_or(0));
    lines
}

fn parse_lrc_timestamp(tag: &str) -> Option<u64> {
    let (min_str, sec_part) = tag.split_once(':')?;
    let mins: u64 = min_str.trim().parse().ok()?;
    let (sec_str, frac_str) = match sec_part.split_once('.') {
        Some((s, f)) => (s, f),
        None => (sec_part, "0"),
    };
    let secs: u64 = sec_str.trim().parse().ok()?;
    let frac: u64 = frac_str.trim().parse().ok()?;
    let frac_ms = match frac_str.trim().len() {
        0 => 0,
        1 => frac * 100,
        2 => frac * 10,
        _ => frac.min(999),
    };
    Some(mins * 60_000 + secs * 1_000 + frac_ms)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{ArtistRef, MetadataProviderId};

    #[test]
    fn is_generic_artist_recognizes_local_placeholders() {
        assert!(is_generic_artist("Archivo local"));
        assert!(is_generic_artist("artista desconocido"));
        assert!(is_generic_artist("  "));
        assert!(!is_generic_artist("Porter"));
    }

    #[tokio::test]
    async fn reads_sidecar_lrc_file_offline_and_caches_it() {
        let base = std::env::temp_dir().join(format!(
            "spotmel_lrc_test_{}_{}",
            std::process::id(),
            crate::db::unix_now()
        ));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&base).unwrap();
        let mp3_path = base.join("Xoloitzcuintle.mp3");
        let lrc_path = base.join("Xoloitzcuintle.lrc");
        std::fs::write(&mp3_path, b"dummy").unwrap();
        std::fs::write(
            &lrc_path,
            "[00:01.50] Primera línea\n[00:05.00] Segunda línea\n",
        )
        .unwrap();

        let db = Database::open(&base.join("db"), base.join("dl")).expect("open db");
        db.set_setting("offline_mode", "true").unwrap();

        let track = Track {
            id: mp3_path.to_string_lossy().to_string(),
            provider: MetadataProviderId::Local,
            title: "Xoloitzcuintle".to_string(),
            artists: vec![ArtistRef {
                id: String::new(),
                name: "Archivo local".to_string(),
            }],
            album: None,
            duration_ms: 180_000,
            cover_url: None,
            isrc: None,
            explicit: false,
            external_uri: None,
            local_path: Some(mp3_path.to_string_lossy().to_string()),
            local_folder: None,
            yt_video_id: None,
        };

        let client = Client::new();
        let res = fetch_lyrics(&db, &client, &track).await.expect("fetch offline");
        assert!(res.synced);
        assert_eq!(res.source, "Archivo .lrc");
        assert_eq!(res.lines.len(), 2);
        assert_eq!(res.lines[0].time_ms, Some(1500));
        assert!(db.get_cached_lyrics(&track.key()).is_some());

        let _ = std::fs::remove_dir_all(&base);
    }
}
