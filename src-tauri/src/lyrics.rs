use crate::db::Database;
use crate::models::{LyricLine, LyricsData, Track};
use reqwest::Client;
use serde::Deserialize;

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct LrclibResponse {
    synced_lyrics: Option<String>,
    plain_lyrics: Option<String>,
}

pub async fn fetch_lyrics(db: &Database, client: &Client, track: &Track) -> Result<LyricsData, String> {
    let cache_key = track.key();
    if let Some(cached) = db.get_cached_lyrics(&cache_key) {
        return Ok(cached);
    }

    let artist = track.primary_artist();
    let title = clean_title(&track.title);
    let album = track.album.as_ref().map(|a| a.name.as_str()).unwrap_or("");
    let duration_secs = (track.duration_ms / 1000).max(1);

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
        .await
        .map_err(|e| format!("Error consultando LRCLIB: {e}"))?;

    if search_resp.status().is_success() {
        let list = search_resp
            .json::<Vec<LrclibResponse>>()
            .await
            .unwrap_or_default();
        if let Some(first) = list.into_iter().find_map(convert_lrclib) {
            db.save_cached_lyrics(&cache_key, &first);
            return Ok(first);
        }
    }

    Ok(LyricsData {
        synced: false,
        lines: vec![],
        plain: None,
        source: "LRCLIB".to_string(),
    })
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
