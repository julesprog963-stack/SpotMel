use crate::db::{unix_now, Database};
use crate::models::{
    AlbumRef, ArtistRef, MetadataProviderId, RadioMataloBucket, RadioMataloCounts,
    RadioMataloItem, RadioMataloStation, RadioMataloVibe, Track,
};
use crate::providers::ytmusic::YtMusicClient;
use crate::resolver::{normalize as normalize_text, strip_edition_suffix};
use futures_util::future::join_all;
use reqwest::Client;
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::time::Duration;

const STATION_TTL_SECS: i64 = 6 * 3600;
const DEEZER_TIMEOUT: Duration = Duration::from_secs(4);
const DEEZER_BASE: &str = "https://api.deezer.com";
const TARGET_TRACKS: usize = 100;
const MIN_UNIFIED_CACHE_TRACKS: usize = 85;
const FORGOTTEN_SECS: i64 = 21 * 86_400;

const DEFAULT_DISCOVERY_ARTISTS: &[&str] = &[
    "Caifanes",
    "Soda Stereo",
    "Daft Punk",
    "Tame Impala",
    "José José",
    "ABBA",
];

#[derive(Debug, Clone, Copy)]
struct BucketQuotas {
    favorite: usize,
    deep_cut: usize,
    new_artist: usize,
    similar: usize,
    max_per_artist: usize,
}

fn quotas_for_vibe(vibe: RadioMataloVibe) -> BucketQuotas {
    match vibe {
        RadioMataloVibe::Mix => BucketQuotas {
            favorite: 28,
            deep_cut: 22,
            new_artist: 28,
            similar: 22,
            max_per_artist: 2,
        },
        RadioMataloVibe::New => BucketQuotas {
            favorite: 12,
            deep_cut: 16,
            new_artist: 48,
            similar: 24,
            max_per_artist: 2,
        },
        RadioMataloVibe::Deep => BucketQuotas {
            favorite: 12,
            deep_cut: 54,
            new_artist: 16,
            similar: 18,
            max_per_artist: 4,
        },
        RadioMataloVibe::Chill => BucketQuotas {
            favorite: 18,
            deep_cut: 20,
            new_artist: 30,
            similar: 32,
            max_per_artist: 2,
        },
    }
}

pub fn count_buckets(items: &[RadioMataloItem]) -> RadioMataloCounts {
    let mut counts = RadioMataloCounts::default();
    for item in items {
        match item.bucket {
            RadioMataloBucket::Favorite => counts.favorite += 1,
            RadioMataloBucket::DeepCut => counts.deep_cut += 1,
            RadioMataloBucket::NewArtist => counts.new_artist += 1,
            RadioMataloBucket::Similar => counts.similar += 1,
        }
    }
    counts
}

fn normalize_artist(raw: &str) -> String {
    normalize_text(raw)
        .split([',', '&', '/'])
        .next()
        .map(str::trim)
        .unwrap_or("")
        .to_string()
}

pub(crate) fn track_signature(title: &str, artist: &str) -> String {
    let core_title = strip_edition_suffix(title);
    format!(
        "{}|{}",
        normalize_text(&core_title),
        normalize_artist(artist)
    )
}

fn is_generic_artist(name: &str) -> bool {
    let n = normalize_text(name);
    n.is_empty()
        || matches!(
            n.as_str(),
            "artista desconocido"
                | "unknown artist"
                | "unknown"
                | "various artists"
                | "varios artistas"
                | "audio"
        )
}

fn is_junk_title(title: &str) -> bool {
    let n = normalize_text(title);
    const BANNED: &[&str] = &[
        "karaoke",
        "8d audio",
        "slowed",
        "nightcore",
        "sped up",
        "1 hour",
        "full album",
        "mixtape",
        "playlist",
        "compilation",
        "tutorial",
        "reaction",
        "podcast",
        "entrevista",
        "audiolibro",
    ];
    n.is_empty() || BANNED.iter().any(|bad| n.contains(bad))
}

fn rotate_pick<T: Clone>(items: &[T], count: usize, seed: usize) -> Vec<T> {
    if items.is_empty() || count == 0 {
        return Vec::new();
    }
    let len = items.len();
    let take = count.min(len);
    let mut out = Vec::with_capacity(take);
    for i in 0..take {
        out.push(items[(seed + i) % len].clone());
    }
    out
}

fn parse_deezer_track(v: &Value) -> Option<Track> {
    let id = v.get("id")?.as_u64()?;
    let title = v.get("title")?.as_str()?.trim();
    if title.is_empty() || is_junk_title(title) {
        return None;
    }
    let artist_name = v
        .get("artist")
        .and_then(|a| a.get("name"))
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim();
    if is_generic_artist(artist_name) {
        return None;
    }
    let artist_id = v
        .get("artist")
        .and_then(|a| a.get("id"))
        .and_then(Value::as_u64)
        .map(|n| format!("dz:{n}"))
        .unwrap_or_default();
    let duration_secs = v.get("duration").and_then(Value::as_u64).unwrap_or(0);
    if duration_secs > 0 && !(45..=720).contains(&duration_secs) {
        return None;
    }
    let album_obj = v.get("album");
    let cover_url = album_obj
        .and_then(|a| a.get("cover_big").or_else(|| a.get("cover_medium")))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| s.starts_with("https://"))
        .map(ToString::to_string);
    let album = album_obj.and_then(|a| {
        let name = a.get("title").and_then(Value::as_str)?.trim();
        if name.is_empty() {
            return None;
        }
        let aid = a
            .get("id")
            .and_then(Value::as_u64)
            .map(|n| format!("dz:{n}"))
            .unwrap_or_default();
        Some(AlbumRef {
            id: aid,
            name: name.to_string(),
            cover_url: cover_url.clone(),
        })
    });
    let external_uri = v
        .get("link")
        .and_then(Value::as_str)
        .filter(|s| s.starts_with("https://www.deezer.com/"))
        .map(ToString::to_string);

    Some(Track {
        id: format!("dz:{id}"),
        provider: MetadataProviderId::Ytmusic,
        title: title.to_string(),
        artists: vec![ArtistRef {
            id: artist_id,
            name: artist_name.to_string(),
        }],
        album,
        duration_ms: duration_secs * 1000,
        cover_url,
        isrc: None,
        explicit: v
            .get("explicit_lyrics")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        external_uri,
        local_path: None,
        local_folder: None,
        yt_video_id: None,
    })
}

async fn deezer_get_json(http: &Client, url: &str) -> Option<Value> {
    let resp = http
        .get(url)
        .timeout(DEEZER_TIMEOUT)
        .header("Accept", "application/json")
        .send()
        .await
        .ok()?;
    if !resp.status().is_success() {
        return None;
    }
    resp.json::<Value>().await.ok()
}

async fn deezer_search_artist(http: &Client, base_url: &str, name: &str) -> Option<(u64, String)> {
    let query = url::form_urlencoded::byte_serialize(name.as_bytes()).collect::<String>();
    let url = format!("{base_url}/search/artist?q={query}&limit=5");
    let json = deezer_get_json(http, &url).await?;
    let target = normalize_artist(name);
    let data = json.get("data")?.as_array()?;
    let mut best: Option<(u64, String)> = None;
    for entry in data {
        let Some(id) = entry.get("id").and_then(Value::as_u64) else {
            continue;
        };
        let Some(found_name) = entry.get("name").and_then(Value::as_str) else {
            continue;
        };
        let norm_found = normalize_artist(found_name);
        if norm_found == target {
            return Some((id, found_name.to_string()));
        }
        if best.is_none() && (norm_found.contains(&target) || target.contains(&norm_found)) {
            best = Some((id, found_name.to_string()));
        }
    }
    best
}

async fn deezer_artist_top(
    http: &Client,
    base_url: &str,
    artist_id: u64,
    limit: usize,
) -> Vec<Track> {
    let url = format!("{base_url}/artist/{artist_id}/top?limit={limit}");
    let Some(json) = deezer_get_json(http, &url).await else {
        return Vec::new();
    };
    json.get("data")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(parse_deezer_track)
        .collect()
}

async fn deezer_related_artists(
    http: &Client,
    base_url: &str,
    artist_id: u64,
    limit: usize,
) -> Vec<(u64, String)> {
    let url = format!("{base_url}/artist/{artist_id}/related?limit={limit}");
    let Some(json) = deezer_get_json(http, &url).await else {
        return Vec::new();
    };
    json.get("data")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|v| {
            let id = v.get("id")?.as_u64()?;
            let name = v.get("name")?.as_str()?.trim();
            if is_generic_artist(name) {
                None
            } else {
                Some((id, name.to_string()))
            }
        })
        .collect()
}

struct BucketPools {
    favorites: Vec<RadioMataloItem>,
    deep_cuts: Vec<RadioMataloItem>,
    new_artists: Vec<RadioMataloItem>,
    similar: Vec<RadioMataloItem>,
}

fn assemble_station(
    vibe: RadioMataloVibe,
    pools_in: BucketPools,
    dismissed: &HashSet<String>,
    now: i64,
    offline: bool,
) -> RadioMataloStation {
    let BucketPools {
        favorites,
        deep_cuts,
        new_artists,
        similar,
    } = pools_in;
    let q = quotas_for_vibe(vibe);
    let mut seen_sigs = HashSet::new();
    let mut seen_keys = HashSet::new();
    let mut artist_counts: HashMap<String, usize> = HashMap::new();

    let take_bucket = |pool: Vec<RadioMataloItem>,
                       quota: usize,
                       seen_sigs: &mut HashSet<String>,
                       seen_keys: &mut HashSet<String>,
                       artist_counts: &mut HashMap<String, usize>|
     -> (Vec<RadioMataloItem>, Vec<RadioMataloItem>) {
        let mut out = Vec::new();
        let mut leftover = Vec::new();
        for item in pool {
            let key = item.track.key();
            if dismissed.contains(&key) || seen_keys.contains(&key) {
                continue;
            }
            if is_junk_title(&item.track.title) {
                continue;
            }
            let sig = track_signature(&item.track.title, item.track.primary_artist());
            if seen_sigs.contains(&sig) {
                continue;
            }
            if out.len() >= quota {
                leftover.push(item);
                continue;
            }
            let norm_artist = normalize_artist(item.track.primary_artist());
            let used = artist_counts.get(&norm_artist).copied().unwrap_or(0);
            if !norm_artist.is_empty() && used >= q.max_per_artist {
                continue;
            }
            seen_keys.insert(key);
            seen_sigs.insert(sig);
            if !norm_artist.is_empty() {
                *artist_counts.entry(norm_artist).or_insert(0) += 1;
            }
            out.push(item);
        }
        (out, leftover)
    };

    let (mut b_fav, left_fav) = take_bucket(
        favorites,
        q.favorite,
        &mut seen_sigs,
        &mut seen_keys,
        &mut artist_counts,
    );
    let (mut b_deep, left_deep) = take_bucket(
        deep_cuts,
        q.deep_cut,
        &mut seen_sigs,
        &mut seen_keys,
        &mut artist_counts,
    );
    let (mut b_new, left_new) = take_bucket(
        new_artists,
        q.new_artist,
        &mut seen_sigs,
        &mut seen_keys,
        &mut artist_counts,
    );
    let (mut b_sim, left_sim) = take_bucket(
        similar,
        q.similar,
        &mut seen_sigs,
        &mut seen_keys,
        &mut artist_counts,
    );

    // Spillover pass: if any bucket fell short, refill from surplus candidates
    // while strictly honoring dedup, junk exclusion, and `max_per_artist`.
    let mut total_selected = b_fav.len() + b_deep.len() + b_new.len() + b_sim.len();
    for (leftover, target) in [
        (left_new, &mut b_new),
        (left_sim, &mut b_sim),
        (left_deep, &mut b_deep),
        (left_fav, &mut b_fav),
    ] {
        for item in leftover {
            if total_selected >= TARGET_TRACKS {
                break;
            }
            let key = item.track.key();
            if dismissed.contains(&key) || seen_keys.contains(&key) || is_junk_title(&item.track.title) {
                continue;
            }
            let sig = track_signature(&item.track.title, item.track.primary_artist());
            if seen_sigs.contains(&sig) {
                continue;
            }
            let norm_artist = normalize_artist(item.track.primary_artist());
            let used = artist_counts.get(&norm_artist).copied().unwrap_or(0);
            if !norm_artist.is_empty() && used >= q.max_per_artist {
                continue;
            }
            seen_keys.insert(key);
            seen_sigs.insert(sig);
            if !norm_artist.is_empty() {
                *artist_counts.entry(norm_artist).or_insert(0) += 1;
            }
            target.push(item);
            total_selected += 1;
        }
    }

    // Interleave across buckets like a DJ (avoid clustering same bucket or same artist back-to-back)
    let mut pools: [std::collections::VecDeque<RadioMataloItem>; 4] = [
        b_fav.into(),
        b_new.into(),
        b_deep.into(),
        b_sim.into(),
    ];
    let order = match vibe {
        RadioMataloVibe::Mix => [0, 1, 2, 0, 3, 1, 2, 3, 0, 1],
        RadioMataloVibe::New => [1, 3, 1, 0, 1, 2, 1, 0, 1, 3],
        RadioMataloVibe::Deep => [2, 2, 0, 2, 3, 1, 2, 0, 2, 1],
        RadioMataloVibe::Chill => [3, 0, 1, 3, 2, 1, 3, 0, 2, 1],
    };

    let mut items = Vec::with_capacity(TARGET_TRACKS);
    let mut last_artist = String::new();
    let mut step = 0usize;
    while items.len() < TARGET_TRACKS && pools.iter().any(|p| !p.is_empty()) {
        let preferred_idx = order[step % order.len()];
        step += 1;

        let mut picked: Option<RadioMataloItem> = None;
        for offset in 0..4 {
            let idx = (preferred_idx + offset) % 4;
            let pool = &mut pools[idx];
            if let Some(pos) = pool
                .iter()
                .position(|c| normalize_artist(c.track.primary_artist()) != last_artist)
            {
                picked = pool.remove(pos);
                break;
            }
        }
        if picked.is_none() {
            for pool in &mut pools {
                if let Some(item) = pool.pop_front() {
                    picked = Some(item);
                    break;
                }
            }
        }
        if let Some(item) = picked {
            last_artist = normalize_artist(item.track.primary_artist());
            items.push(item);
        }
    }

    let counts = count_buckets(&items);
    RadioMataloStation {
        vibe,
        generated_at: now,
        updated_ago_secs: 0,
        items,
        counts,
        offline,
        stale: false,
    }
}

pub async fn get_or_build_station(
    db: &Database,
    http: &Client,
    ytmusic: &YtMusicClient,
    vibe: RadioMataloVibe,
    force_refresh: bool,
) -> Result<RadioMataloStation, String> {
    let now = unix_now();
    let offline = db.load_app_settings().offline_mode;

    if !force_refresh {
        if let Some(mut cached) = db.load_radio_station(vibe.as_str()) {
            let age = (now - cached.generated_at).max(0);
            cached.updated_ago_secs = age;
            cached.offline = offline;
            cached.stale = age >= STATION_TTL_SECS
                || (vibe == RadioMataloVibe::Mix
                    && cached.items.len() < MIN_UNIFIED_CACHE_TRACKS
                    && age >= 300);
            if !cached.items.is_empty() && (offline || !cached.stale) {
                return Ok(cached);
            }
            if offline {
                return Ok(cached);
            }
        }
    }

    let station = build_station(db, http, ytmusic, vibe, offline, DEEZER_BASE).await;
    if !station.items.is_empty() {
        db.save_radio_station(&station);
        return Ok(station);
    }

    if let Some(mut cached) = db.load_radio_station(vibe.as_str()) {
        cached.updated_ago_secs = (now - cached.generated_at).max(0);
        cached.offline = offline;
        cached.stale = true;
        return Ok(cached);
    }

    Ok(station)
}

pub async fn build_station(
    db: &Database,
    http: &Client,
    ytmusic: &YtMusicClient,
    vibe: RadioMataloVibe,
    offline: bool,
    deezer_base: &str,
) -> RadioMataloStation {
    let now = unix_now();
    let seed_tick = (now / 17).unsigned_abs() as usize;
    let dismissed = db.list_radio_dismissed_keys();
    let known_map = db.list_known_tracks_map();
    let recency = db.get_play_recency_map();
    let top_keys = db.list_top_played_keys(60);

    // Build signatures of everything the user already knows (played / liked / local)
    let mut known_sigs: HashSet<String> = HashSet::new();
    let mut artist_scores: HashMap<String, (String, i64)> = HashMap::new();

    for (key, count, _last) in &top_keys {
        if let Some(t) = known_map.get(key) {
            known_sigs.insert(track_signature(&t.title, t.primary_artist()));
            let artist = t.primary_artist().trim();
            if !is_generic_artist(artist) {
                let norm = normalize_artist(artist);
                let entry = artist_scores
                    .entry(norm)
                    .or_insert_with(|| (artist.to_string(), 0));
                entry.1 += (*count).max(1) * 2;
            }
        }
    }
    for (title, artist) in db.list_play_event_signatures(250) {
        known_sigs.insert(track_signature(&title, &artist));
        if !is_generic_artist(&artist) {
            let norm = normalize_artist(&artist);
            let entry = artist_scores
                .entry(norm)
                .or_insert_with(|| (artist.clone(), 0));
            entry.1 += 1;
        }
    }
    for t in known_map.values() {
        known_sigs.insert(track_signature(&t.title, t.primary_artist()));
        let artist = t.primary_artist().trim();
        if !is_generic_artist(artist) {
            let norm = normalize_artist(artist);
            let entry = artist_scores
                .entry(norm)
                .or_insert_with(|| (artist.to_string(), 0));
            entry.1 += 1;
        }
    }

    let mut ranked_artists: Vec<(String, i64)> = artist_scores.into_values().collect();
    ranked_artists.sort_by_key(|a| std::cmp::Reverse(a.1));
    let known_artist_norms: HashSet<String> = ranked_artists
        .iter()
        .map(|(name, _)| normalize_artist(name))
        .collect();

    // Favorites bucket: prioritize forgotten played (>21 days) and unplayed liked/known tracks,
    // then fill with least-recently played anchors so own tracks feel nostalgic rather than repetitive.
    let mut fav_candidates: Vec<RadioMataloItem> = Vec::new();
    let mut forgotten: Vec<Track> = Vec::new();
    let mut unplayed_liked: Vec<Track> = Vec::new();
    let mut anchors: Vec<(Track, i64)> = Vec::new();
    for t in known_map.values() {
        if dismissed.contains(&t.key()) || is_junk_title(&t.title) {
            continue;
        }
        let played_at = recency.get(&t.key()).copied().unwrap_or(0);
        if played_at > 0 && now - played_at >= FORGOTTEN_SECS {
            forgotten.push(t.clone());
        } else if played_at == 0 {
            unplayed_liked.push(t.clone());
        } else {
            anchors.push((t.clone(), played_at));
        }
    }
    anchors.sort_by_key(|(_, ts)| *ts);

    let forgotten_pick = rotate_pick(&forgotten, 28, seed_tick);
    for t in forgotten_pick {
        let days = ((now - recency.get(&t.key()).copied().unwrap_or(now)).max(86_400)) / 86_400;
        fav_candidates.push(RadioMataloItem {
            track: t,
            bucket: RadioMataloBucket::Favorite,
            reason_code: "forgotten".to_string(),
            reason_arg: Some(days.to_string()),
        });
    }
    let unplayed_pick = rotate_pick(&unplayed_liked, 28, seed_tick + 3);
    for t in unplayed_pick {
        fav_candidates.push(RadioMataloItem {
            track: t,
            bucket: RadioMataloBucket::Favorite,
            reason_code: "fav".to_string(),
            reason_arg: None,
        });
    }
    let anchor_tracks: Vec<Track> = anchors.into_iter().map(|(t, _)| t).collect();
    let anchor_pick = rotate_pick(&anchor_tracks, 24, seed_tick / 2 + 1);
    for t in anchor_pick {
        fav_candidates.push(RadioMataloItem {
            track: t,
            bucket: RadioMataloBucket::Favorite,
            reason_code: "fav".to_string(),
            reason_arg: None,
        });
    }

    if offline {
        return assemble_station(
            vibe,
            BucketPools {
                favorites: fav_candidates,
                deep_cuts: Vec::new(),
                new_artists: Vec::new(),
                similar: Vec::new(),
            },
            &dismissed,
            now,
            true,
        );
    }

    // Seed artists for Deezer discovery (fallback to curated multi-genre seeds on fresh installs)
    let top_artist_names: Vec<String> = if ranked_artists.is_empty() {
        DEFAULT_DISCOVERY_ARTISTS
            .iter()
            .map(|s| s.to_string())
            .collect()
    } else {
        ranked_artists
            .iter()
            .take(20)
            .map(|(n, _)| n.clone())
            .collect()
    };
    let seed_artists = rotate_pick(&top_artist_names, 8, seed_tick);

    // Seed tracks for YouTube Music multi-seed radio
    let mut yt_seeds: Vec<Track> = Vec::new();
    for (key, _, _) in &top_keys {
        if let Some(t) = known_map.get(key) {
            if !is_generic_artist(t.primary_artist()) {
                yt_seeds.push(t.clone());
            }
        }
        if yt_seeds.len() >= 16 {
            break;
        }
    }
    if yt_seeds.len() < 6 {
        for t in known_map.values() {
            if !is_generic_artist(t.primary_artist()) {
                yt_seeds.push(t.clone());
            }
            if yt_seeds.len() >= 16 {
                break;
            }
        }
    }
    let chosen_yt_seeds = rotate_pick(&yt_seeds, 4, seed_tick);

    // Run Deezer artist lookups + YouTube Music radio/mood queries in parallel
    let deezer_future = async {
        let lookup_futs = seed_artists
            .iter()
            .map(|name| deezer_search_artist(http, deezer_base, name));
        let found = join_all(lookup_futs).await;
        let resolved: Vec<(u64, String)> = found.into_iter().flatten().collect();

        let top_futs = resolved
            .iter()
            .map(|(id, name)| async move { (name.clone(), deezer_artist_top(http, deezer_base, *id, 25).await) });
        let rel_futs = resolved
            .iter()
            .map(|(id, name)| async move { (name.clone(), deezer_related_artists(http, deezer_base, *id, 10).await) });
        let (tops, rels) = tokio::join!(join_all(top_futs), join_all(rel_futs));

        let mut deep_items = Vec::new();
        for (artist_name, tracks) in tops {
            for t in rotate_pick(&tracks, 20, seed_tick) {
                let sig = track_signature(&t.title, t.primary_artist());
                if !known_sigs.contains(&sig) {
                    deep_items.push(RadioMataloItem {
                        track: t,
                        bucket: RadioMataloBucket::DeepCut,
                        reason_code: "deep_cut".to_string(),
                        reason_arg: Some(artist_name.clone()),
                    });
                }
            }
        }

        // Collect truly new related artists (not already in user's top artists)
        let mut seen_rel_ids = HashSet::new();
        let mut new_rel_artists: Vec<(u64, String, String)> = Vec::new();
        for (seed_name, rel_list) in rels {
            for (rel_id, rel_name) in rel_list {
                let norm = normalize_artist(&rel_name);
                if known_artist_norms.contains(&norm) || !seen_rel_ids.insert(rel_id) {
                    continue;
                }
                new_rel_artists.push((rel_id, rel_name, seed_name.clone()));
            }
        }
        let picked_rel = rotate_pick(&new_rel_artists, 18, seed_tick);
        let rel_top_futs = picked_rel.into_iter().map(|(id, rel_name, seed_name)| async move {
            (
                rel_name,
                seed_name,
                deezer_artist_top(http, deezer_base, id, 10).await,
            )
        });
        let rel_tops = join_all(rel_top_futs).await;

        let mut new_items = Vec::new();
        for (rel_name, seed_name, tracks) in rel_tops {
            for t in rotate_pick(&tracks, 5, seed_tick) {
                let sig = track_signature(&t.title, t.primary_artist());
                if !known_sigs.contains(&sig) {
                    new_items.push(RadioMataloItem {
                        track: t,
                        bucket: RadioMataloBucket::NewArtist,
                        reason_code: "new_artist".to_string(),
                        reason_arg: Some(if seed_name.is_empty() {
                            rel_name.clone()
                        } else {
                            seed_name.clone()
                        }),
                    });
                }
            }
        }

        (deep_items, new_items)
    };

    let yt_future = async {
        let mut sim_items = Vec::new();
        let mut extra_deep = Vec::new();

        let seed_futs = chosen_yt_seeds.iter().map(|seed| async move {
            let vid = match &seed.yt_video_id {
                Some(v) if v.len() == 11 => Some(v.clone()),
                _ if seed.provider == MetadataProviderId::Ytmusic && seed.id.len() == 11 => {
                    Some(seed.id.clone())
                }
                _ => {
                    let q = format!("{} {}", seed.primary_artist(), seed.title);
                    ytmusic
                        .search_songs(&q)
                        .await
                        .ok()
                        .and_then(|v| v.into_iter().next())
                        .map(|t| t.id)
                }
            };
            let Some(video_id) = vid else {
                return (seed.title.clone(), Vec::new());
            };
            let radio = ytmusic
                .get_up_next_radio(&video_id)
                .await
                .unwrap_or_default();
            (seed.title.clone(), radio)
        });

        let mood_query = match vibe {
            RadioMataloVibe::Chill => Some(format!(
                "{} chill acoustic night",
                seed_artists.first().map(String::as_str).unwrap_or("indie")
            )),
            RadioMataloVibe::New => Some(format!(
                "{} indie alternative",
                seed_artists.first().map(String::as_str).unwrap_or("rock en español")
            )),
            RadioMataloVibe::Deep => None,
            RadioMataloVibe::Mix => {
                if chosen_yt_seeds.is_empty() {
                    Some("indie rock classics discover".to_string())
                } else {
                    None
                }
            }
        };

        let mood_fut = async {
            if let Some(q) = mood_query {
                ytmusic.search_songs(&q).await.unwrap_or_default()
            } else {
                Vec::new()
            }
        };

        let (radios, mood_tracks) = tokio::join!(join_all(seed_futs), mood_fut);

        for (seed_title, tracks) in radios {
            for t in tracks {
                let sig = track_signature(&t.title, t.primary_artist());
                if known_sigs.contains(&sig) {
                    continue;
                }
                let norm_artist = normalize_artist(t.primary_artist());
                if known_artist_norms.contains(&norm_artist) {
                    extra_deep.push(RadioMataloItem {
                        track: t,
                        bucket: RadioMataloBucket::DeepCut,
                        reason_code: "deep_cut".to_string(),
                        reason_arg: Some(seed_title.clone()),
                    });
                } else {
                    sim_items.push(RadioMataloItem {
                        track: t,
                        bucket: RadioMataloBucket::Similar,
                        reason_code: "similar_to".to_string(),
                        reason_arg: Some(seed_title.clone()),
                    });
                }
            }
        }

        for t in mood_tracks {
            let sig = track_signature(&t.title, t.primary_artist());
            if !known_sigs.contains(&sig) {
                sim_items.push(RadioMataloItem {
                    track: t,
                    bucket: RadioMataloBucket::Similar,
                    reason_code: "mood".to_string(),
                    reason_arg: Some(vibe.as_str().to_string()),
                });
            }
        }

        (extra_deep, sim_items)
    };

    let ((mut deep_cuts, new_artists), (extra_deep, similar)) =
        tokio::join!(deezer_future, yt_future);
    deep_cuts.extend(extra_deep);

    assemble_station(
        vibe,
        BucketPools {
            favorites: fav_candidates,
            deep_cuts,
            new_artists,
            similar,
        },
        &dismissed,
        now,
        false,
    )
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn rank_and_interleave_recs(
    seed_artist: &str,
    new_artist_pool: Vec<Track>,
    similar_pool: Vec<Track>,
    deep_cut_pool: Vec<Track>,
    dismissed: &HashSet<String>,
    excluded_keys: &HashSet<String>,
    excluded_sigs: &HashSet<String>,
    recency: &HashMap<String, i64>,
    now: i64,
    limit: usize,
) -> Vec<Track> {
    if limit == 0 {
        return Vec::new();
    }
    let mut seen_keys = excluded_keys.clone();
    let mut seen_sigs = excluded_sigs.clone();
    let mut artist_counts: HashMap<String, usize> = HashMap::new();
    let seed_norm = normalize_artist(seed_artist);

    let filter_pool = |pool: Vec<Track>,
                       seen_keys: &mut HashSet<String>,
                       seen_sigs: &mut HashSet<String>,
                       artist_counts: &mut HashMap<String, usize>|
     -> std::collections::VecDeque<Track> {
        let mut filtered: Vec<Track> = Vec::new();
        for t in pool {
            let key = t.key();
            if dismissed.contains(&key) || is_junk_title(&t.title) {
                continue;
            }
            if is_generic_artist(t.primary_artist()) {
                continue;
            }
            let sig = track_signature(&t.title, t.primary_artist());
            if seen_sigs.contains(&sig) || seen_keys.contains(&key) {
                continue;
            }
            let norm_artist = normalize_artist(t.primary_artist());
            let used = artist_counts.get(&norm_artist).copied().unwrap_or(0);
            if !norm_artist.is_empty() && used >= 1 {
                continue;
            }
            seen_keys.insert(key);
            seen_sigs.insert(sig);
            if !norm_artist.is_empty() {
                *artist_counts.entry(norm_artist).or_insert(0) += 1;
            }
            filtered.push(t);
        }
        // Prefer tracks not played in the last 6 hours so Recs stays fresh.
        filtered.sort_by_key(|t| {
            let played_at = recency.get(&t.key()).copied().unwrap_or(0);
            i64::from(played_at > 0 && now - played_at < 21_600)
        });
        filtered.into()
    };

    let mut pools: [std::collections::VecDeque<Track>; 3] = [
        filter_pool(new_artist_pool, &mut seen_keys, &mut seen_sigs, &mut artist_counts),
        filter_pool(similar_pool, &mut seen_keys, &mut seen_sigs, &mut artist_counts),
        filter_pool(deep_cut_pool, &mut seen_keys, &mut seen_sigs, &mut artist_counts),
    ];
    let order = [0usize, 1, 2, 0, 1];
    let mut out = Vec::with_capacity(limit);
    let mut last_artist = seed_norm;
    let mut step = 0usize;

    while out.len() < limit && pools.iter().any(|p| !p.is_empty()) {
        let pref = order[step % order.len()];
        step += 1;
        let mut picked: Option<Track> = None;
        for offset in 0..3 {
            let idx = (pref + offset) % 3;
            let pool = &mut pools[idx];
            if let Some(pos) = pool
                .iter()
                .position(|c| normalize_artist(c.primary_artist()) != last_artist)
            {
                picked = pool.remove(pos);
                break;
            }
        }
        if picked.is_none() {
            for pool in &mut pools {
                if let Some(item) = pool.pop_front() {
                    picked = Some(item);
                    break;
                }
            }
        }
        if let Some(track) = picked {
            last_artist = normalize_artist(track.primary_artist());
            out.push(track);
        }
    }
    out
}

/// Discovers fresh, diverse Recs (SmartShuffle) for a seed track by reusing
/// Radio Mátalo's Deezer related-artist + YT Music radio + SQLite filtering engine.
#[allow(clippy::too_many_arguments)]
pub async fn discover_recs_for_seed(
    db: &Database,
    http: &Client,
    ytmusic: &YtMusicClient,
    seed_track: &Track,
    seed_video_id: Option<&str>,
    excluded_keys: &HashSet<String>,
    excluded_sigs: &HashSet<String>,
    limit: usize,
) -> Vec<Track> {
    let now = unix_now();
    let seed_tick = (now / 13).unsigned_abs() as usize;
    let dismissed = db.list_radio_dismissed_keys();
    let recency = db.get_play_recency_map();
    let seed_artist = seed_track.primary_artist().trim().to_string();

    let top_known_artists: HashSet<String> = {
        let known = db.list_known_tracks_map();
        db.list_top_played_keys(30)
            .into_iter()
            .filter_map(|(k, _, _)| known.get(&k).map(|t| normalize_artist(t.primary_artist())))
            .filter(|n| !n.is_empty())
            .collect()
    };

    let deezer_fut = async {
        if is_generic_artist(&seed_artist) {
            return (Vec::new(), Vec::new());
        }
        let Some((artist_id, _)) = deezer_search_artist(http, DEEZER_BASE, &seed_artist).await
        else {
            return (Vec::new(), Vec::new());
        };
        let (seed_tops, rel_artists) = tokio::join!(
            deezer_artist_top(http, DEEZER_BASE, artist_id, 20),
            deezer_related_artists(http, DEEZER_BASE, artist_id, 10)
        );
        let deep_pool = rotate_pick(&seed_tops, 10, seed_tick);

        // Favor related artists not already dominating the user's rotation.
        let mut unseen_rel: Vec<(u64, String)> = Vec::new();
        let mut fallback_rel: Vec<(u64, String)> = Vec::new();
        for (id, name) in rel_artists {
            let norm = normalize_artist(&name);
            if top_known_artists.contains(&norm) {
                fallback_rel.push((id, name));
            } else {
                unseen_rel.push((id, name));
            }
        }
        unseen_rel.extend(fallback_rel);
        let picked_rel = rotate_pick(&unseen_rel, 6, seed_tick);
        let rel_futs = picked_rel
            .into_iter()
            .map(|(id, _)| deezer_artist_top(http, DEEZER_BASE, id, 5));
        let rel_lists = join_all(rel_futs).await;
        let mut new_pool = Vec::new();
        for list in rel_lists {
            new_pool.extend(rotate_pick(&list, 2, seed_tick));
        }
        (new_pool, deep_pool)
    };

    let yt_fut = async {
        let mut yt_tracks: Vec<Track> = Vec::new();
        if let Some(vid) = seed_video_id {
            if let Ok(radio) = ytmusic.get_up_next_radio(vid).await {
                yt_tracks.extend(radio);
            }
        }
        if yt_tracks.len() < 4 {
            let q = format!("{} {}", seed_artist, seed_track.title);
            if let Ok(found) = ytmusic.search_songs(&q).await {
                yt_tracks.extend(found);
            }
        }
        let mut sim_pool = Vec::new();
        let mut deep_pool = Vec::new();
        let seed_norm = normalize_artist(&seed_artist);
        for t in yt_tracks {
            let norm = normalize_artist(t.primary_artist());
            if norm == seed_norm || top_known_artists.contains(&norm) {
                deep_pool.push(t);
            } else {
                sim_pool.push(t);
            }
        }
        (sim_pool, deep_pool)
    };

    let ((dz_new, dz_deep), (yt_sim, yt_deep)) = tokio::join!(deezer_fut, yt_fut);
    let mut deep_combined = dz_deep;
    deep_combined.extend(yt_deep);

    rank_and_interleave_recs(
        &seed_artist,
        dz_new,
        yt_sim,
        deep_combined,
        &dismissed,
        excluded_keys,
        excluded_sigs,
        &recency,
        now,
        limit,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{RadioMataloBucket, RadioMataloItem};
    use std::io::{Read, Write};
    use std::net::TcpListener;

    fn make_track(id: &str, title: &str, artist: &str) -> Track {
        Track {
            id: id.to_string(),
            provider: MetadataProviderId::Ytmusic,
            title: title.to_string(),
            artists: vec![ArtistRef {
                id: String::new(),
                name: artist.to_string(),
            }],
            album: None,
            duration_ms: 200_000,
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
    fn assemble_station_balances_buckets_deduplicates_dismissed_and_spaces_artists() {
        let mk = |id: &str, title: &str, artist: &str, bucket: RadioMataloBucket| RadioMataloItem {
            track: make_track(id, title, artist),
            bucket,
            reason_code: "test".to_string(),
            reason_arg: None,
        };
        let favs = vec![
            mk("1", "Oye Mi Amor", "Maná", RadioMataloBucket::Favorite),
            mk("2", "Dancing Queen", "ABBA", RadioMataloBucket::Favorite),
            mk("3", "Dismissed Song", "X", RadioMataloBucket::Favorite),
        ];
        let deeps = vec![
            mk("4", "Song A", "Maná", RadioMataloBucket::DeepCut),
            mk("5", "Song B", "Maná", RadioMataloBucket::DeepCut), // exceeds max_per_artist=2
            mk("6", "Karaoke Version", "Other", RadioMataloBucket::DeepCut), // junk
            mk("7", "Hidden Gem", "Soda Stereo", RadioMataloBucket::DeepCut),
        ];
        let news = vec![
            mk("8", "Fresh One", "Bandalos Chinos", RadioMataloBucket::NewArtist),
            mk("9", "Fresh Two", "Porter", RadioMataloBucket::NewArtist),
            mk("10", "Oye Mi Amor (Remastered 2020)", "Maná", RadioMataloBucket::NewArtist), // dup sig
        ];
        let sims = vec![
            mk("11", "Similar Vibe", "Zoé", RadioMataloBucket::Similar),
        ];
        let mut dismissed = HashSet::new();
        dismissed.insert("ytmusic:3".to_string());

        let station = assemble_station(
            RadioMataloVibe::Mix,
            BucketPools {
                favorites: favs,
                deep_cuts: deeps,
                new_artists: news,
                similar: sims,
            },
            &dismissed,
            1_000,
            false,
        );

        let keys: HashSet<String> = station.items.iter().map(|i| i.track.key()).collect();
        assert!(!keys.contains("ytmusic:3"), "dismissed must be excluded");
        assert!(!keys.contains("ytmusic:6"), "junk title must be excluded");
        assert!(!keys.contains("ytmusic:10"), "remaster duplicate must be excluded");
        assert!(!keys.contains("ytmusic:5"), "artist cap must limit Maná to 2");
        assert_eq!(station.counts.favorite, 2);
        assert_eq!(station.counts.deep_cut, 2);
        assert_eq!(station.counts.new_artist, 2);
        assert_eq!(station.counts.similar, 1);
    }

    #[test]
    fn parse_deezer_track_skips_invalid_durations_and_keeps_https_covers() {
        let valid = serde_json::json!({
            "id": 12345,
            "title": "De Música Ligera",
            "duration": 212,
            "explicit_lyrics": false,
            "link": "https://www.deezer.com/track/12345",
            "artist": { "id": 99, "name": "Soda Stereo" },
            "album": {
                "id": 55,
                "title": "Canción Animal",
                "cover_big": "https://e-cdns-images.dzcdn.net/images/cover/abc/500x500.jpg"
            }
        });
        let track = parse_deezer_track(&valid).expect("valid track");
        assert_eq!(track.id, "dz:12345");
        assert_eq!(track.duration_ms, 212_000);
        assert!(track.yt_video_id.is_none());
        assert!(track.cover_url.as_deref().unwrap().starts_with("https://"));

        let short = serde_json::json!({
            "id": 999,
            "title": "Intro",
            "duration": 15,
            "artist": { "id": 1, "name": "Band" }
        });
        assert!(parse_deezer_track(&short).is_none());
    }

    #[tokio::test]
    async fn deezer_artist_discovery_roundtrip_via_local_mock_server() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let handle = std::thread::spawn(move || {
            for _ in 0..3 {
                if let Ok((mut stream, _)) = listener.accept() {
                    let mut buf = [0u8; 1024];
                    let n = stream.read(&mut buf).unwrap_or(0);
                    let req = String::from_utf8_lossy(&buf[..n]);
                    let body = if req.contains("/search/artist") {
                        r#"{"data":[{"id":42,"name":"Caifanes"}]}"#
                    } else if req.contains("/related") {
                        r#"{"data":[{"id":77,"name":"Fobia"}]}"#
                    } else {
                        r#"{"data":[{"id":888,"title":"El Microbito","duration":210,"artist":{"id":77,"name":"Fobia"},"album":{"id":10,"title":"Fobia","cover_big":"https://e-cdns-images.dzcdn.net/a.jpg"}}]}"#
                    };
                    let resp = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                        body.len(),
                        body
                    );
                    let _ = stream.write_all(resp.as_bytes());
                }
            }
        });

        let http = Client::builder().no_proxy().build().unwrap();
        let base = format!("http://{addr}");
        let found = deezer_search_artist(&http, &base, "Caifanes").await;
        assert_eq!(found, Some((42, "Caifanes".to_string())));
        let rel = deezer_related_artists(&http, &base, 42, 5).await;
        assert_eq!(rel, vec![(77, "Fobia".to_string())]);
        let top = deezer_artist_top(&http, &base, 77, 5).await;
        assert_eq!(top.len(), 1);
        assert_eq!(top[0].title, "El Microbito");
        let _ = handle.join();
    }

    #[test]
    fn rank_and_interleave_recs_filters_junk_dups_dismissed_and_spaces_artists() {
        let new_pool = vec![
            make_track("n1", "Fresh Hit", "Bandalos Chinos"),
            make_track("n2", "Fresh Karaoke", "Some Artist"), // junk
            make_track("n3", "Fresh Two", "Porter"),
        ];
        let sim_pool = vec![
            make_track("s1", "Oye Mi Amor (Remastered 2020)", "Maná"), // excluded sig
            make_track("s2", "Similar Song", "Zoé"),
            make_track("s3", "Dismissed Song", "Excluded"), // dismissed
        ];
        let deep_pool = vec![
            make_track("d1", "Seed Cut", "Maná"), // same as seed artist; pushed after alternatives
            make_track("d2", "Other Deep", "Soda Stereo"),
        ];
        let mut dismissed = HashSet::new();
        dismissed.insert("ytmusic:s3".to_string());
        let mut excluded_keys = HashSet::new();
        excluded_keys.insert("ytmusic:seed".to_string());
        let mut excluded_sigs = HashSet::new();
        excluded_sigs.insert(track_signature("Oye Mi Amor", "Maná"));

        let out = rank_and_interleave_recs(
            "Maná",
            new_pool,
            sim_pool,
            deep_pool,
            &dismissed,
            &excluded_keys,
            &excluded_sigs,
            &HashMap::new(),
            10_000,
            6,
        );
        let ids: Vec<&str> = out.iter().map(|t| t.id.as_str()).collect();
        assert!(!ids.contains(&"n2"), "junk must be skipped");
        assert!(!ids.contains(&"s1"), "remaster dup must be skipped");
        assert!(!ids.contains(&"s3"), "dismissed must be skipped");
        assert_ne!(out[0].primary_artist(), "Maná", "avoid immediate seed artist");
        assert!(ids.contains(&"n1") && ids.contains(&"s2") && ids.contains(&"d2"));
        assert_eq!(out.len(), 5);
    }
}
