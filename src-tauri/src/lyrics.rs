use crate::db::Database;
use crate::models::{LyricLine, LyricsData, LyricsTranslation, Track};
use lofty::prelude::{ItemKey, TaggedFileExt};
use lofty::probe::Probe;
use reqwest::Client;
use serde::Deserialize;
use std::collections::{HashMap, HashSet};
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

const MAX_LRC_BYTES: u64 = 512 * 1024;

fn is_allowed_local_audio_path(path: &Path, allowed_roots: &[std::path::PathBuf]) -> bool {
    let Ok(meta) = std::fs::symlink_metadata(path) else {
        return false;
    };
    if meta.file_type().is_symlink() || !meta.file_type().is_file() {
        return false;
    }
    let Ok(canon_path) = std::fs::canonicalize(path) else {
        return false;
    };
    allowed_roots.iter().any(|root| {
        std::fs::canonicalize(root)
            .map(|r| canon_path.starts_with(&r) && canon_path != r)
            .unwrap_or(false)
    })
}

fn read_bounded_utf8_file(path: &Path, max_bytes: u64) -> Option<String> {
    use std::io::Read;
    let meta = std::fs::symlink_metadata(path).ok()?;
    if meta.file_type().is_symlink() || !meta.file_type().is_file() || meta.len() > max_bytes {
        return None;
    }
    let file = std::fs::File::open(path).ok()?;
    let mut buf = String::new();
    file.take(max_bytes + 1).read_to_string(&mut buf).ok()?;
    if buf.len() as u64 > max_bytes {
        return None;
    }
    Some(buf)
}

fn read_local_embedded_or_sidecar_lyrics(
    db: &Database,
    local_path: &str,
) -> Option<LyricsData> {
    if local_path.starts_with("content://")
        || local_path.starts_with("http://")
        || local_path.starts_with("https://")
    {
        return None;
    }
    let settings = db.load_app_settings();
    let mut allowed_roots: Vec<std::path::PathBuf> = Vec::new();
    if !settings.download_dir.trim().is_empty() {
        allowed_roots.push(std::path::PathBuf::from(&settings.download_dir));
    }
    for d in &settings.local_music_dirs {
        if !d.trim().is_empty() {
            allowed_roots.push(std::path::PathBuf::from(d));
        }
    }
    let path = Path::new(local_path);
    if !is_allowed_local_audio_path(path, &allowed_roots) {
        return None;
    }
    let lrc_path = path.with_extension("lrc");
    if is_allowed_local_audio_path(&lrc_path, &allowed_roots) {
        if let Some(raw) = read_bounded_utf8_file(&lrc_path, MAX_LRC_BYTES) {
            if let Some(data) = parse_raw_lyrics_text(&raw, "Archivo .lrc") {
                return Some(data);
            }
        }
    }
    if let Ok(tagged) = Probe::open(path).and_then(|p| p.read()) {
        if let Some(tag) = tagged.primary_tag().or_else(|| tagged.first_tag()) {
            if let Some(raw) = tag.get_string(&ItemKey::Lyrics) {
                if let Some(data) = parse_raw_lyrics_text(raw, "Etiqueta local") {
                    return Some(data);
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
        if let Some(local_lyrics) = read_local_embedded_or_sidecar_lyrics(db, lp) {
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
    let artist_no_acc = strip_accents_lower(artist);
    let title_no_acc = strip_accents_lower(&title);
    let album = track.album.as_ref().map(|a| a.name.as_str()).unwrap_or("");
    let duration_secs = (track.duration_ms / 1000).max(1);
    let ua = "SpotMel/1.0 (https://spotmel.me)";

    if !is_generic_artist(artist) {
        let res = client
            .get("https://lrclib.net/api/get")
            .header("User-Agent", ua)
            .timeout(std::time::Duration::from_secs(7))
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

        // Try structured search with exact artist, then accent-stripped artist if different
        let mut artist_queries = vec![artist.to_string()];
        if !artist_no_acc.is_empty() && artist_no_acc != artist.to_lowercase() {
            artist_queries.push(artist_no_acc.clone());
        }
        for aq in artist_queries {
            let search_resp = client
                .get("https://lrclib.net/api/search")
                .header("User-Agent", ua)
                .timeout(std::time::Duration::from_secs(7))
                .query(&[("track_name", title.as_str()), ("artist_name", aq.as_str())])
                .send()
                .await;

            if let Ok(resp) = search_resp {
                if resp.status().is_success() {
                    let list = resp.json::<Vec<LrclibResponse>>().await.unwrap_or_default();
                    if let Some(first) = pick_best_lrclib_match(list, &title, Some(artist), track.duration_ms) {
                        db.save_cached_lyrics(&cache_key, &first);
                        return Ok(first);
                    }
                }
            }
        }

        // Broad query fallback for ALL artists (handles album/duration mismatches & accents)
        let q = format!("{title_no_acc} {artist_no_acc}");
        if let Ok(resp) = client
            .get("https://lrclib.net/api/search")
            .header("User-Agent", ua)
            .timeout(std::time::Duration::from_secs(7))
            .query(&[("q", q.trim())])
            .send()
            .await
        {
            if resp.status().is_success() {
                let list = resp.json::<Vec<LrclibResponse>>().await.unwrap_or_default();
                if let Some(first) = pick_best_lrclib_match(list, &title, Some(artist), track.duration_ms) {
                    db.save_cached_lyrics(&cache_key, &first);
                    return Ok(first);
                }
            }
        }

        // Secondary plain-lyrics provider fallback: api.lyrics.ovh
        if let Some(ovh) = fetch_lyrics_ovh(client, artist, &title).await {
            db.save_cached_lyrics(&cache_key, &ovh);
            return Ok(ovh);
        }
    } else {
        let fallback_resp = client
            .get("https://lrclib.net/api/search")
            .header("User-Agent", ua)
            .timeout(std::time::Duration::from_secs(7))
            .query(&[("q", title.as_str())])
            .send()
            .await
            .map_err(|e| format!("Error consultando LRCLIB: {e}"))?;

        if fallback_resp.status().is_success() {
            let list = fallback_resp
                .json::<Vec<LrclibResponse>>()
                .await
                .unwrap_or_default();
            if let Some(first) = pick_best_lrclib_match(list, &title, None, track.duration_ms) {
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

async fn fetch_lyrics_ovh(client: &Client, artist: &str, title: &str) -> Option<LyricsData> {
    #[derive(Deserialize)]
    struct OvhResp {
        lyrics: Option<String>,
    }
    let clean_a = url_path_segment(artist);
    let clean_t = url_path_segment(title);
    if clean_a.is_empty() || clean_t.is_empty() {
        return None;
    }
    let url = format!("https://api.lyrics.ovh/v1/{clean_a}/{clean_t}");
    let resp = client
        .get(&url)
        .header("User-Agent", "SpotMel/1.0 (https://spotmel.me)")
        .timeout(std::time::Duration::from_secs(6))
        .send()
        .await
        .ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let body = resp.json::<OvhResp>().await.ok()?;
    let raw = body.lyrics?;
    parse_raw_lyrics_text(&raw, "lyrics.ovh")
}

fn url_path_segment(raw: &str) -> String {
    url::form_urlencoded::byte_serialize(raw.trim().as_bytes())
        .collect::<String>()
        .replace('+', "%20")
}

fn strip_accents_lower(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for ch in raw.chars() {
        match ch {
            'á' | 'à' | 'ä' | 'â' | 'ã' | 'Á' | 'À' | 'Ä' | 'Â' | 'Ã' => out.push('a'),
            'é' | 'è' | 'ë' | 'ê' | 'É' | 'È' | 'Ë' | 'Ê' => out.push('e'),
            'í' | 'ì' | 'ï' | 'î' | 'Í' | 'Ì' | 'Ï' | 'Î' => out.push('i'),
            'ó' | 'ò' | 'ö' | 'ô' | 'õ' | 'Ó' | 'Ò' | 'Ö' | 'Ô' | 'Õ' => out.push('o'),
            'ú' | 'ù' | 'ü' | 'û' | 'Ú' | 'Ù' | 'Ü' | 'Û' => out.push('u'),
            'ñ' | 'Ñ' => out.push('n'),
            'ç' | 'Ç' => out.push('c'),
            c => {
                for lc in c.to_lowercase() {
                    out.push(lc);
                }
            }
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn title_matches_expected(cand_title: Option<&str>, expected_title: &str) -> bool {
    let Some(raw) = cand_title.map(str::trim).filter(|s| !s.is_empty()) else {
        return true;
    };
    let exp_norm = strip_accents_lower(expected_title);
    let cand_norm = strip_accents_lower(raw);
    let expected_words: std::collections::HashSet<&str> = exp_norm
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect();
    if expected_words.is_empty() {
        return true;
    }
    let cand_words: std::collections::HashSet<&str> = cand_norm
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect();
    let matched = expected_words.intersection(&cand_words).count();
    (matched as f32 / expected_words.len() as f32) >= 0.5
}

fn artist_matches_expected(cand_artist: Option<&str>, expected_artist: &str) -> bool {
    let Some(raw) = cand_artist.map(str::trim).filter(|s| !s.is_empty()) else {
        return false;
    };
    let exp_norm = strip_accents_lower(expected_artist);
    let cand_norm = strip_accents_lower(raw);
    if exp_norm.is_empty() {
        return true;
    }
    if cand_norm.contains(&exp_norm) || exp_norm.contains(&cand_norm) {
        return true;
    }
    let exp_words: std::collections::HashSet<&str> = exp_norm
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| w.len() >= 2)
        .collect();
    let cand_words: std::collections::HashSet<&str> = cand_norm
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| w.len() >= 2)
        .collect();
    !exp_words.is_empty() && exp_words.intersection(&cand_words).count() > 0
}

fn pick_best_lrclib_match(
    list: Vec<LrclibResponse>,
    expected_title: &str,
    expected_artist: Option<&str>,
    duration_ms: u64,
) -> Option<LyricsData> {
    let target_secs = (duration_ms as f64) / 1000.0;
    let mut best: Option<(i64, LyricsData)> = None;
    for item in list {
        if !title_matches_expected(item.track_name.as_deref(), expected_title) {
            continue;
        }
        let artist_ok = expected_artist
            .map(|ea| artist_matches_expected(item.artist_name.as_deref(), ea))
            .unwrap_or(true);
        if expected_artist.is_some() && !artist_ok {
            continue;
        }
        let dur = item.duration;
        let Some(data) = convert_lrclib(item) else {
            continue;
        };
        if duration_ms > 0 {
            if let Some(item_dur) = dur {
                let diff = (item_dur - target_secs).abs();
                if diff > 60.0 {
                    continue;
                }
                let base = if data.synced { 1000 } else { 200 };
                let penalty = if diff <= 20.0 {
                    diff as i64 * 10
                } else {
                    200 + ((diff - 20.0) as i64 * 8)
                };
                let score = base - penalty;
                if best.as_ref().map(|(s, _)| score > *s).unwrap_or(true) {
                    best = Some((score, data));
                }
                continue;
            }
        }
        let score = if data.synced { 500 } else { 100 };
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

const MYMEMORY_MAX_BYTES: usize = 420;

fn normalize_lang_base(raw: &str) -> String {
    let base = raw
        .trim()
        .to_ascii_lowercase()
        .split(['-', '_'])
        .next()
        .unwrap_or("es")
        .to_string();
    if base.len() == 2 && base.bytes().all(|b| b.is_ascii_lowercase()) {
        base
    } else {
        "es".to_string()
    }
}

fn is_translatable_line(raw: &str) -> bool {
    raw.chars().any(|c| c.is_alphanumeric())
}

#[cfg(any(target_os = "android", test))]
fn unique_translatable_lines(lines: &[String]) -> Vec<String> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for raw in lines {
        let trimmed = raw.trim();
        if !is_translatable_line(trimmed) {
            continue;
        }
        if seen.insert(trimmed.to_string()) {
            out.push(trimmed.to_string());
        }
    }
    out
}

#[cfg(any(target_os = "android", test))]
fn parse_on_device_translation_json(
    raw: &str,
    unique_lines: &[String],
    original_lines: &[String],
    target_base: &str,
) -> Option<LyricsTranslation> {
    let val: serde_json::Value = serde_json::from_str(raw).ok()?;
    if !val.get("ok").and_then(|v| v.as_bool()).unwrap_or(false) {
        return None;
    }
    let detected_lang = val
        .get("detectedLang")
        .and_then(|v| v.as_str())
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| !s.is_empty());
    let same_language = val
        .get("sameLanguage")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    if same_language {
        return Some(LyricsTranslation {
            target_lang: target_base.to_string(),
            detected_lang,
            same_language: true,
            lines: vec![None; original_lines.len()],
            source: "ML Kit".to_string(),
        });
    }
    let arr = val.get("lines").and_then(|v| v.as_array())?;
    if arr.len() != unique_lines.len() {
        return None;
    }
    let mut dict: HashMap<String, String> = HashMap::new();
    for (src, dst_val) in unique_lines.iter().zip(arr.iter()) {
        if let Some(dst) = dst_val.as_str().map(str::trim) {
            if !dst.is_empty() && !dst.eq_ignore_ascii_case(src) {
                dict.insert(src.clone(), dst.to_string());
            }
        }
    }
    if dict.is_empty() {
        return Some(LyricsTranslation {
            target_lang: target_base.to_string(),
            detected_lang,
            same_language: true,
            lines: vec![None; original_lines.len()],
            source: "ML Kit".to_string(),
        });
    }
    let mapped: Vec<Option<String>> = original_lines
        .iter()
        .map(|l| dict.get(l.trim()).cloned())
        .collect();
    Some(LyricsTranslation {
        target_lang: target_base.to_string(),
        detected_lang,
        same_language: false,
        lines: mapped,
        source: "ML Kit".to_string(),
    })
}

fn chunk_unique_lines(lines: &[String], max_bytes: usize) -> Vec<Vec<String>> {
    let mut seen = HashSet::new();
    let mut chunks: Vec<Vec<String>> = Vec::new();
    let mut cur: Vec<String> = Vec::new();
    let mut cur_bytes = 0usize;

    for raw in lines {
        let trimmed = raw.trim();
        if !is_translatable_line(trimmed) {
            continue;
        }
        if trimmed.len() > max_bytes {
            continue;
        }
        if !seen.insert(trimmed.to_string()) {
            continue;
        }
        let needed = if cur.is_empty() {
            trimmed.len()
        } else {
            1 + trimmed.len()
        };
        if !cur.is_empty() && cur_bytes + needed > max_bytes {
            chunks.push(std::mem::take(&mut cur));
            cur_bytes = 0;
        }
        if !cur.is_empty() {
            cur_bytes += 1;
        }
        cur_bytes += trimmed.len();
        cur.push(trimmed.to_string());
    }
    if !cur.is_empty() {
        chunks.push(cur);
    }
    chunks
}

enum MyMemoryChunkOutcome {
    Translated {
        detected_lang: Option<String>,
        lines: Vec<String>,
    },
    SameLanguage {
        detected_lang: Option<String>,
    },
    QuotaExceeded,
    Error(String),
}

fn parse_mymemory_response(val: &serde_json::Value, target_base: &str) -> MyMemoryChunkOutcome {
    let quota_finished = val
        .get("quotaFinished")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    if quota_finished {
        return MyMemoryChunkOutcome::QuotaExceeded;
    }

    let status_code = val
        .get("responseStatus")
        .and_then(|v| v.as_u64().or_else(|| v.as_str().and_then(|s| s.parse::<u64>().ok())))
        .unwrap_or(0);

    let data = val.get("responseData");
    let translated_text = data
        .and_then(|d| d.get("translatedText"))
        .and_then(|v| v.as_str())
        .unwrap_or("");
    let details = val
        .get("responseDetails")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    let detected = data
        .and_then(|d| d.get("detectedLanguage"))
        .and_then(|v| v.as_str())
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| !s.is_empty());

    let distinct_msg = translated_text.to_ascii_uppercase().contains("DISTINCT LANGUAGES")
        || details.to_ascii_uppercase().contains("DISTINCT LANGUAGES");
    if distinct_msg {
        return MyMemoryChunkOutcome::SameLanguage {
            detected_lang: Some(target_base.to_string()),
        };
    }
    if status_code == 429 || translated_text.to_ascii_uppercase().contains("MYMEMORY WARNING") {
        return MyMemoryChunkOutcome::QuotaExceeded;
    }
    if status_code != 200 {
        let msg = if !details.is_empty() {
            details.to_string()
        } else {
            format!("HTTP {status_code}")
        };
        return MyMemoryChunkOutcome::Error(msg);
    }

    if let Some(ref det) = detected {
        let det_base = det.split(['-', '_']).next().unwrap_or(det.as_str());
        if det_base == target_base {
            return MyMemoryChunkOutcome::SameLanguage {
                detected_lang: detected,
            };
        }
    }

    let lines = translated_text
        .split('\n')
        .map(|s| s.trim().to_string())
        .collect::<Vec<_>>();
    MyMemoryChunkOutcome::Translated {
        detected_lang: detected,
        lines,
    }
}

pub async fn translate_lyrics_lines(
    db: &Database,
    client: &Client,
    track: &Track,
    target_lang: &str,
    lines: &[String],
) -> Result<LyricsTranslation, String> {
    let target_base = normalize_lang_base(target_lang);
    let cache_key = track.key();

    if let Some(cached) = db.get_cached_lyrics_translation(&cache_key, &target_base) {
        if cached.lines.len() == lines.len() {
            return Ok(cached);
        }
    }

    if lines.is_empty() {
        return Ok(LyricsTranslation {
            target_lang: target_base,
            detected_lang: None,
            same_language: true,
            lines: vec![],
            source: "MyMemory".to_string(),
        });
    }

    #[cfg(target_os = "android")]
    {
        let unique_lines = unique_translatable_lines(lines);
        if !unique_lines.is_empty() {
            if let Ok(lines_json) = serde_json::to_string(&unique_lines) {
                let lang = target_base.clone();
                if let Ok(Ok(raw_json)) = tokio::task::spawn_blocking(move || {
                    crate::audio::android::translate_lyrics_on_device(&lines_json, &lang)
                })
                .await
                {
                    if let Some(result) = parse_on_device_translation_json(
                        &raw_json,
                        &unique_lines,
                        lines,
                        &target_base,
                    ) {
                        db.save_cached_lyrics_translation(&cache_key, &target_base, &result);
                        return Ok(result);
                    }
                }
            }
        }
    }

    if db.load_app_settings().offline_mode {
        return Err("OFFLINE".to_string());
    }

    let chunks = chunk_unique_lines(lines, MYMEMORY_MAX_BYTES);
    if chunks.is_empty() {
        return Ok(LyricsTranslation {
            target_lang: target_base,
            detected_lang: None,
            same_language: true,
            lines: vec![None; lines.len()],
            source: "MyMemory".to_string(),
        });
    }

    let langpair = format!("autodetect|{target_base}");
    let ua = "SpotMel/1.0 (https://spotmel.me)";
    let mut dict: HashMap<String, String> = HashMap::new();
    let mut detected_lang: Option<String> = None;

    for (chunk_idx, chunk) in chunks.iter().enumerate() {
        if chunk_idx > 0 {
            // Brief pacing pause prevents MyMemory burst-throttling consecutive chunks
            tokio::time::sleep(std::time::Duration::from_millis(160)).await;
        }
        let joined = chunk.join("\n");
        let mut attempt = 0u8;
        let outcome = loop {
            let resp = client
                .get("https://api.mymemory.translated.net/get")
                .header("User-Agent", ua)
                .timeout(std::time::Duration::from_secs(8))
                .query(&[
                    ("q", joined.as_str()),
                    ("langpair", langpair.as_str()),
                    ("de", "contact@spotmel.me"),
                ])
                .send()
                .await
                .map_err(|e| format!("NETWORK:{e}"))?;

            if resp.status().as_u16() == 429 {
                if attempt < 2 {
                    let delay_ms = if attempt == 0 { 900 } else { 1800 };
                    attempt += 1;
                    tokio::time::sleep(std::time::Duration::from_millis(delay_ms)).await;
                    continue;
                }
                break MyMemoryChunkOutcome::QuotaExceeded;
            }
            if !resp.status().is_success() {
                return Err(format!("HTTP:{}", resp.status().as_u16()));
            }

            let val = resp
                .json::<serde_json::Value>()
                .await
                .map_err(|e| format!("PARSE:{e}"))?;

            let parsed = parse_mymemory_response(&val, &target_base);
            if matches!(parsed, MyMemoryChunkOutcome::QuotaExceeded) && attempt < 2 {
                let delay_ms = if attempt == 0 { 900 } else { 1800 };
                attempt += 1;
                tokio::time::sleep(std::time::Duration::from_millis(delay_ms)).await;
                continue;
            }
            break parsed;
        };

        match outcome {
            MyMemoryChunkOutcome::SameLanguage { detected_lang: det } => {
                // Only treat the entire song as same-language if no prior chunk translated foreign text
                if dict.is_empty() {
                    let result = LyricsTranslation {
                        target_lang: target_base.clone(),
                        detected_lang: det,
                        same_language: true,
                        lines: vec![None; lines.len()],
                        source: "MyMemory".to_string(),
                    };
                    db.save_cached_lyrics_translation(&cache_key, &target_base, &result);
                    return Ok(result);
                }
            }
            MyMemoryChunkOutcome::QuotaExceeded => {
                return Err("QUOTA".to_string());
            }
            MyMemoryChunkOutcome::Error(msg) => {
                return Err(format!("PROVIDER:{msg}"));
            }
            MyMemoryChunkOutcome::Translated {
                detected_lang: det,
                lines: translated,
            } => {
                if detected_lang.is_none() {
                    detected_lang = det;
                }
                let aligned: Vec<String> = if translated.len() == chunk.len() {
                    translated
                } else {
                    let filtered: Vec<String> =
                        translated.into_iter().filter(|s| !s.is_empty()).collect();
                    if filtered.len() == chunk.len() {
                        filtered
                    } else {
                        vec![]
                    }
                };
                if aligned.len() == chunk.len() {
                    for (src, dst) in chunk.iter().zip(aligned.into_iter()) {
                        if !dst.is_empty() && !dst.eq_ignore_ascii_case(src) {
                            dict.insert(src.clone(), dst);
                        }
                    }
                }
            }
        }
    }

    if dict.is_empty() {
        let result = LyricsTranslation {
            target_lang: target_base.clone(),
            detected_lang,
            same_language: true,
            lines: vec![None; lines.len()],
            source: "MyMemory".to_string(),
        };
        db.save_cached_lyrics_translation(&cache_key, &target_base, &result);
        return Ok(result);
    }

    let mapped: Vec<Option<String>> = lines
        .iter()
        .map(|l| dict.get(l.trim()).cloned())
        .collect();

    let result = LyricsTranslation {
        target_lang: target_base.clone(),
        detected_lang,
        same_language: false,
        lines: mapped,
        source: "MyMemory".to_string(),
    };
    db.save_cached_lyrics_translation(&cache_key, &target_base, &result);
    Ok(result)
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
        let dl_dir = base.join("dl");
        std::fs::create_dir_all(&dl_dir).unwrap();
        let mp3_path = dl_dir.join("Xoloitzcuintle.mp3");
        let lrc_path = dl_dir.join("Xoloitzcuintle.lrc");
        std::fs::write(&mp3_path, b"dummy").unwrap();
        std::fs::write(
            &lrc_path,
            "[00:01.50] Primera línea\n[00:05.00] Segunda línea\n",
        )
        .unwrap();

        let db = Database::open(&base.join("db"), dl_dir).expect("open db");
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

    #[test]
    fn matches_accented_artist_and_allows_reasonable_duration_diff() {
        assert!(artist_matches_expected(Some("Zoé"), "Zoe"));
        assert!(artist_matches_expected(Some("Zoe"), "Zoé"));
        assert!(!artist_matches_expected(Some("Porter"), "Zoé"));

        let list = vec![
            LrclibResponse {
                track_name: Some("Vinyl".to_string()),
                artist_name: Some("Other Artist".to_string()),
                synced_lyrics: Some("[00:01.00] wrong".to_string()),
                plain_lyrics: None,
                duration: Some(280.0),
            },
            LrclibResponse {
                track_name: Some("Vinyl".to_string()),
                artist_name: Some("Zoé".to_string()),
                synced_lyrics: Some("[00:02.00] Hoy desperté".to_string()),
                plain_lyrics: None,
                duration: Some(280.0),
            },
        ];
        // Even with 32s diff (e.g., music video intro/outro), exact artist+title match succeeds
        let picked = pick_best_lrclib_match(list, "Vinyl", Some("Zoe"), 248_000).expect("should match Vinyl");
        assert!(picked.synced);
        assert_eq!(picked.lines[0].text, "Hoy desperté");
    }

    #[test]
    fn chunk_unique_lines_deduplicates_and_respects_utf8_byte_limit() {
        let lines = vec![
            "".to_string(),
            "♪".to_string(),
            "Can anybody find me".to_string(),
            "Can anybody find me".to_string(),
            "Somebody to love?".to_string(),
            "夢ならばどれほどよかったでしょう".to_string(),
        ];
        let chunks = chunk_unique_lines(&lines, 60);
        let flattened: Vec<&str> = chunks.iter().flat_map(|c| c.iter().map(String::as_str)).collect();
        assert_eq!(flattened.len(), 3);
        assert_eq!(flattened[0], "Can anybody find me");
        assert_eq!(flattened[1], "Somebody to love?");
        assert_eq!(flattened[2], "夢ならばどれほどよかったでしょう");
        for chunk in &chunks {
            assert!(chunk.join("\n").len() <= 60);
        }
    }

    #[test]
    fn parse_mymemory_response_handles_ok_same_lang_and_quota() {
        let ok_val = serde_json::json!({
            "responseStatus": 200,
            "quotaFinished": false,
            "responseData": {
                "translatedText": "Hola\nMundo",
                "detectedLanguage": "en"
            }
        });
        match parse_mymemory_response(&ok_val, "es") {
            MyMemoryChunkOutcome::Translated { detected_lang, lines } => {
                assert_eq!(detected_lang.as_deref(), Some("en"));
                assert_eq!(lines, vec!["Hola", "Mundo"]);
            }
            _ => panic!("expected Translated"),
        }

        let same_val = serde_json::json!({
            "responseStatus": "403",
            "responseDetails": "PLEASE SELECT TWO DISTINCT LANGUAGES",
            "responseData": {
                "translatedText": "PLEASE SELECT TWO DISTINCT LANGUAGES"
            }
        });
        assert!(matches!(
            parse_mymemory_response(&same_val, "es"),
            MyMemoryChunkOutcome::SameLanguage { .. }
        ));

        let same_det = serde_json::json!({
            "responseStatus": 200,
            "quotaFinished": false,
            "responseData": {
                "translatedText": "Hola",
                "detectedLanguage": "es-MX"
            }
        });
        assert!(matches!(
            parse_mymemory_response(&same_det, "es"),
            MyMemoryChunkOutcome::SameLanguage { .. }
        ));

        let quota = serde_json::json!({
            "responseStatus": 200,
            "quotaFinished": true,
            "responseData": { "translatedText": "" }
        });
        assert!(matches!(
            parse_mymemory_response(&quota, "es"),
            MyMemoryChunkOutcome::QuotaExceeded
        ));
    }

    #[test]
    fn parse_on_device_translation_json_maps_duplicates_and_same_language() {
        let orig = vec![
            "There's a starman".to_string(),
            "♪".to_string(),
            "Waiting in the sky".to_string(),
            "There's a starman".to_string(),
        ];
        let unique = unique_translatable_lines(&orig);
        assert_eq!(unique, vec!["There's a starman", "Waiting in the sky"]);

        let ok_json = serde_json::json!({
            "ok": true,
            "detectedLang": "en",
            "sameLanguage": false,
            "lines": ["Hay un hombre estrella", "Esperando en el cielo"]
        })
        .to_string();
        let parsed =
            parse_on_device_translation_json(&ok_json, &unique, &orig, "es").expect("should parse");
        assert!(!parsed.same_language);
        assert_eq!(parsed.source, "ML Kit");
        assert_eq!(parsed.detected_lang.as_deref(), Some("en"));
        assert_eq!(
            parsed.lines,
            vec![
                Some("Hay un hombre estrella".to_string()),
                None,
                Some("Esperando en el cielo".to_string()),
                Some("Hay un hombre estrella".to_string()),
            ]
        );

        let same_json = serde_json::json!({
            "ok": true,
            "detectedLang": "es",
            "sameLanguage": true,
            "lines": []
        })
        .to_string();
        let same =
            parse_on_device_translation_json(&same_json, &unique, &orig, "es").expect("same lang");
        assert!(same.same_language);
        assert_eq!(same.lines, vec![None, None, None, None]);
    }

    #[test]
    fn rejects_lrc_files_outside_allowed_music_roots() {
        let base = std::env::temp_dir().join(format!("spotmel_lrc_sec_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let dl_dir = base.join("dl");
        let outside = base.join("outside");
        std::fs::create_dir_all(&dl_dir).unwrap();
        std::fs::create_dir_all(&outside).unwrap();
        let secret_lrc = outside.join("song.lrc");
        std::fs::write(&secret_lrc, "[00:01.00] secret").unwrap();
        let mp3 = outside.join("song.mp3");
        std::fs::write(&mp3, b"dummy").unwrap();

        let db = Database::open(&base.join("db"), dl_dir).unwrap();
        assert!(read_local_embedded_or_sidecar_lyrics(&db, &mp3.to_string_lossy()).is_none());
        let _ = std::fs::remove_dir_all(&base);
    }
}
