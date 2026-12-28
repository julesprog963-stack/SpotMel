use crate::db::Database;
use crate::lyrics::is_generic_artist;
use crate::models::{AlbumRef, ArtistRef, MetadataProviderId, Track};
use crate::providers::ytmusic::YtMusicClient;
use base64::{engine::general_purpose::STANDARD, Engine as _};
use reqwest::Client;
use serde::Deserialize;
use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;
use tauri::{AppHandle, Emitter};

#[derive(Debug, Deserialize)]
struct ItunesSearchResponse {
    #[serde(default)]
    results: Vec<ItunesTrackItem>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ItunesTrackItem {
    track_name: Option<String>,
    artist_name: Option<String>,
    collection_name: Option<String>,
    artwork_url100: Option<String>,
    track_time_millis: Option<u64>,
}

static ENRICH_IN_PROGRESS: AtomicBool = AtomicBool::new(false);
static SESSION_ATTEMPTED: OnceLock<Mutex<HashSet<String>>> = OnceLock::new();

fn session_attempted() -> &'static Mutex<HashSet<String>> {
    SESSION_ATTEMPTED.get_or_init(|| Mutex::new(HashSet::new()))
}

struct EnrichGuard;

impl Drop for EnrichGuard {
    fn drop(&mut self) {
        ENRICH_IN_PROGRESS.store(false, Ordering::Release);
    }
}

pub fn looks_like_voice_note(title: &str) -> bool {
    let low = title.trim().to_ascii_lowercase();
    if low.is_empty() {
        return true;
    }
    low.starts_with("aud-20")
        || low.starts_with("ptt-20")
        || low.contains("whatsapp")
        || low.starts_with("voice ")
        || low.starts_with("recording")
        || low.starts_with("grabacion")
        || low.starts_with("grabación")
        || low.starts_with("elevenlabs_")
}

pub fn clean_search_title(raw: &str) -> String {
    let mut s = raw.replace('_', " ");
    let noise_tags = [
        "(official video)",
        "[official video]",
        "(official audio)",
        "[official audio]",
        "(video oficial)",
        "[video oficial]",
        "(audio oficial)",
        "[audio oficial]",
        "(lyric video)",
        "[lyric video]",
        "(lyrics)",
        "[lyrics]",
        "(letra)",
        "[letra]",
        "(hd)",
        "[hd]",
        "(4k)",
        "[4k]",
        "(mv)",
        "[mv]",
    ];
    for tag in noise_tags {
        let lower = s.to_ascii_lowercase();
        if let Some(idx) = lower.find(tag) {
            let end = idx + tag.len();
            s.replace_range(idx..end, " ");
        }
    }
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn tokenize_words(raw: &str) -> HashSet<String> {
    raw.to_ascii_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(|w| w.to_string())
        .collect()
}

pub fn score_candidate(
    local: &Track,
    clean_title: &str,
    has_real_artist: bool,
    cand: &Track,
) -> f32 {
    let local_words = tokenize_words(clean_title);
    let cand_words = tokenize_words(&cand.title);
    if local_words.is_empty() || cand_words.is_empty() {
        return 0.0;
    }
    let inter = local_words.intersection(&cand_words).count() as f32;
    let union = local_words.len().max(cand_words.len()) as f32;
    let mut score = (inter / union) * 0.75;

    if has_real_artist {
        let la = tokenize_words(local.primary_artist());
        let ca = tokenize_words(cand.primary_artist());
        if !la.is_empty() && !ca.is_empty() {
            let a_inter = la.intersection(&ca).count() as f32;
            let a_union = la.len().max(ca.len()) as f32;
            score += (a_inter / a_union) * 0.25;
        }
    } else if inter / (local_words.len() as f32) >= 0.99 {
        score += 0.15;
    }

    if local.duration_ms > 0 && cand.duration_ms > 0 {
        let diff_ms = local.duration_ms.abs_diff(cand.duration_ms);
        if diff_ms <= 15_000 {
            score += 0.25;
        } else if diff_ms > 90_000 {
            score -= 0.4;
        }
    }

    if cand.album.is_some() {
        score += 0.25;
    } else {
        score -= 0.20;
    }

    score
}

async fn search_itunes_official(http: &Client, query: &str) -> Vec<Track> {
    let Ok(Ok(resp)) = tokio::time::timeout(
        Duration::from_secs(8),
        http.get("https://itunes.apple.com/search")
            .query(&[
                ("term", query),
                ("media", "music"),
                ("entity", "song"),
                ("limit", "5"),
            ])
            .send(),
    )
    .await
    else {
        return vec![];
    };

    if !resp.status().is_success() {
        return vec![];
    }

    let Ok(Ok(parsed)) =
        tokio::time::timeout(Duration::from_secs(8), resp.json::<ItunesSearchResponse>()).await
    else {
        return vec![];
    };

    parsed
        .results
        .into_iter()
        .filter_map(|item| {
            let title = item.track_name?.trim().to_string();
            let artist = item.artist_name?.trim().to_string();
            if title.is_empty() || artist.is_empty() {
                return None;
            }
            let cover_url = item
                .artwork_url100
                .map(|u| u.trim().replace("100x100bb", "300x300bb"))
                .filter(|u| !u.is_empty());
            let album = item
                .collection_name
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .map(|name| AlbumRef {
                    id: String::new(),
                    name,
                    cover_url: cover_url.clone(),
                });
            Some(Track {
                id: format!("itunes:{artist}:{title}"),
                provider: MetadataProviderId::Local,
                title,
                artists: vec![ArtistRef {
                    id: String::new(),
                    name: artist,
                }],
                album,
                duration_ms: item.track_time_millis.unwrap_or(0),
                cover_url,
                isrc: None,
                explicit: false,
                external_uri: None,
                local_path: None,
                local_folder: None,
                yt_video_id: None,
            })
        })
        .collect()
}

async fn fetch_cover_as_data_url(http: &Client, url: &str) -> Option<String> {
    let resp = tokio::time::timeout(Duration::from_secs(10), http.get(url).send())
        .await
        .ok()?
        .ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let ct = resp
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .map(|s| s.split(';').next().unwrap_or("").trim().to_string())
        .filter(|s| s.starts_with("image/"))
        .unwrap_or_else(|| "image/jpeg".to_string());
    let bytes = tokio::time::timeout(Duration::from_secs(10), resp.bytes())
        .await
        .ok()?
        .ok()?;
    if bytes.len() < 100 || bytes.len() > 350 * 1024 {
        return None;
    }
    Some(format!("data:{ct};base64,{}", STANDARD.encode(&bytes)))
}

fn track_needs_metadata_enrichment(track: &Track) -> bool {
    let generic_artist = is_generic_artist(track.primary_artist());
    let missing_or_remote_cover = track
        .cover_url
        .as_deref()
        .map(|u| !u.starts_with("data:image/"))
        .unwrap_or(true);
    let album_missing_or_folder = match (&track.album, &track.local_folder) {
        (None, _) => true,
        (Some(al), Some(folder)) => al.name.eq_ignore_ascii_case(folder),
        (Some(al), None) => al.name.trim().is_empty(),
    };
    generic_artist || missing_or_remote_cover || album_missing_or_folder
}

pub fn spawn_local_enrichment(
    app: AppHandle,
    db: Database,
    http: Client,
    ytmusic: YtMusicClient,
) {
    if db.load_app_settings().offline_mode {
        return;
    }
    if ENRICH_IN_PROGRESS
        .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
        .is_err()
    {
        return;
    }

    tauri::async_runtime::spawn(async move {
        let _guard = EnrichGuard;
        let tracks = db.list_local_tracks();

        let candidates: Vec<Track> = if tracks.is_empty() {
            vec![]
        } else {
            let attempted = session_attempted().lock().ok();
            tracks
                .into_iter()
                .filter(|t| {
                    if looks_like_voice_note(&t.title) {
                        return false;
                    }
                    let already_tried = attempted
                        .as_ref()
                        .map(|set| set.contains(&t.key()))
                        .unwrap_or(false);
                    if already_tried {
                        return false;
                    }
                    let needs_meta = track_needs_metadata_enrichment(t);
                    let needs_lyrics = db.get_cached_lyrics(&t.key()).is_none();
                    needs_meta || needs_lyrics
                })
                .take(40)
                .collect()
        };

        let mut updated_count = 0usize;
        let mut pending_patches: Vec<Track> = Vec::new();
        for mut track in candidates {
            if db.load_app_settings().offline_mode {
                break;
            }
            if let Ok(mut set) = session_attempted().lock() {
                set.insert(track.key());
            }

            let mut changed = false;
            if track_needs_metadata_enrichment(&track) {
                let cleaned_title = clean_search_title(&track.title);
                let has_real_artist = !is_generic_artist(track.primary_artist());
                let album_is_folder_or_missing = match (&track.album, &track.local_folder) {
                    (None, _) => true,
                    (Some(al), Some(folder)) => al.name.eq_ignore_ascii_case(folder),
                    (Some(al), None) => al.name.trim().is_empty(),
                };
                let query = if has_real_artist {
                    format!("{} {}", track.primary_artist(), cleaned_title)
                } else {
                    cleaned_title.clone()
                };

                if !query.trim().is_empty() {
                    let pick_best = |candidates: Vec<Track>, use_artist_weight: bool| {
                        candidates
                            .into_iter()
                            .map(|cand| {
                                let sc = score_candidate(&track, &cleaned_title, use_artist_weight, &cand);
                                (sc, cand)
                            })
                            .filter(|(sc, _)| *sc >= 0.60)
                            .max_by(|a, b| a.0.total_cmp(&b.0))
                            .map(|(_, cand)| cand)
                    };

                    let mut is_itunes_match = false;
                    let mut best = pick_best(search_itunes_official(&http, &query).await, has_real_artist);
                    if best.is_some() {
                        is_itunes_match = true;
                    } else if has_real_artist && album_is_folder_or_missing && !cleaned_title.trim().is_empty() {
                        best = pick_best(search_itunes_official(&http, &cleaned_title).await, false);
                        if best.is_some() {
                            is_itunes_match = true;
                        }
                    }
                    if best.is_none() {
                        if let Ok(search_res) = ytmusic.search(&query).await {
                            best = pick_best(search_res.tracks, has_real_artist);
                        }
                    }

                    if let Some(matched) = best {
                        if (is_generic_artist(track.primary_artist())
                            || (album_is_folder_or_missing && is_itunes_match))
                            && !matched.artists.is_empty()
                            && !is_generic_artist(matched.primary_artist())
                        {
                            track.artists = matched.artists;
                            changed = true;
                        }

                        if !cleaned_title.is_empty()
                            && track.title.contains('_')
                            && !matched.title.trim().is_empty()
                        {
                            track.title = matched.title.clone();
                            changed = true;
                        }

                        if track.duration_ms == 0 && matched.duration_ms > 0 {
                            track.duration_ms = matched.duration_ms;
                            changed = true;
                        }

                        let need_offline_cover = track
                            .cover_url
                            .as_deref()
                            .map(|u| !u.starts_with("data:image/"))
                            .unwrap_or(true)
                            || (album_is_folder_or_missing && is_itunes_match);
                        if need_offline_cover {
                            if let Some(ref remote_cover) = matched.cover_url {
                                if let Some(data_url) = fetch_cover_as_data_url(&http, remote_cover).await {
                                    track.cover_url = Some(data_url);
                                    changed = true;
                                }
                            }
                        }

                        if album_is_folder_or_missing {
                            if let Some(mut m_album) = matched.album {
                                // Keep album.cover_url empty when track.cover_url is already set to avoid duplicating base64 art.
                                m_album.cover_url = if track.cover_url.is_some() {
                                    None
                                } else {
                                    m_album.cover_url
                                };
                                track.album = Some(m_album);
                                changed = true;
                            } else if track.album.is_none() {
                                if track.cover_url.is_some() {
                                    track.album = Some(AlbumRef {
                                        id: String::new(),
                                        name: matched.title,
                                        cover_url: None,
                                    });
                                    changed = true;
                                }
                            }
                        }
                    }
                }

                if changed {
                    if db.upsert_local_track(&track).is_ok() {
                        updated_count += 1;
                        pending_patches.push(track.clone());
                        if updated_count == 1 || pending_patches.len() >= 5 {
                            let batch = std::mem::take(&mut pending_patches);
                            let _ = app.emit("local-tracks-patched", batch);
                        }
                    }
                }
            }

            if db.get_cached_lyrics(&track.key()).is_none() {
                let _ = crate::lyrics::fetch_lyrics(&db, &http, &track).await;
            }

            tokio::time::sleep(Duration::from_millis(150)).await;
        }

        if !pending_patches.is_empty() {
            let _ = app.emit("local-tracks-patched", pending_patches);
        }

        // Backfill offline lyrics gently for already-completed downloads (for users upgrading from older versions)
        let dl_candidates: Vec<crate::models::DownloadEntry> = {
            let attempted = session_attempted().lock().ok();
            db.list_downloads()
                .into_iter()
                .filter(|d| {
                    if d.status != "completed" || looks_like_voice_note(&d.title) {
                        return false;
                    }
                    let already_tried = attempted
                        .as_ref()
                        .map(|set| set.contains(&d.track_key))
                        .unwrap_or(false);
                    if already_tried {
                        return false;
                    }
                    db.get_cached_lyrics(&d.track_key).is_none()
                })
                .take(35)
                .collect()
        };

        for d in dl_candidates {
            if db.load_app_settings().offline_mode {
                break;
            }
            if let Ok(mut set) = session_attempted().lock() {
                set.insert(d.track_key.clone());
            }
            let dl_track = Track {
                id: d.track_id,
                provider: d.provider,
                title: d.title,
                artists: vec![ArtistRef {
                    id: String::new(),
                    name: d.artist,
                }],
                album: d.album.map(|name| AlbumRef {
                    id: String::new(),
                    name,
                    cover_url: d.cover_url.clone(),
                }),
                duration_ms: d.duration_ms,
                cover_url: d.cover_url,
                isrc: None,
                explicit: false,
                external_uri: None,
                local_path: Some(d.file_path),
                local_folder: None,
                yt_video_id: None,
            };
            let _ = crate::lyrics::fetch_lyrics(&db, &http, &dl_track).await;
            tokio::time::sleep(Duration::from_millis(200)).await;
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{ArtistRef, MetadataProviderId};

    fn mk_local(title: &str, artist: &str, duration_ms: u64) -> Track {
        Track {
            id: title.to_string(),
            provider: MetadataProviderId::Local,
            title: title.to_string(),
            artists: vec![ArtistRef {
                id: String::new(),
                name: artist.to_string(),
            }],
            album: None,
            duration_ms,
            cover_url: None,
            isrc: None,
            explicit: false,
            external_uri: None,
            local_path: Some(format!("/music/{title}.mp4")),
            local_folder: Some("Musica Offline".to_string()),
            yt_video_id: None,
        }
    }

    #[test]
    fn clean_search_title_strips_noise() {
        assert_eq!(
            clean_search_title("Xoloitzcuintle_Chicloso (Official Video) [HD]"),
            "Xoloitzcuintle Chicloso"
        );
    }

    #[test]
    fn looks_like_voice_note_filters_whatsapp_recordings() {
        assert!(looks_like_voice_note("AUD-20261104-WA0022"));
        assert!(looks_like_voice_note("PTT-20250101-WA0001"));
        assert!(looks_like_voice_note("ElevenLabs_2026-12-11_Roger"));
        assert!(!looks_like_voice_note("Xoloitzcuintle Chicloso"));
    }

    #[test]
    fn score_candidate_prefers_matching_title_and_duration() {
        let local = mk_local("Xoloitzcuintle Chicloso", "Archivo local", 215_000);
        let good = Track {
            id: "yt1".to_string(),
            provider: MetadataProviderId::Ytmusic,
            title: "Xoloitzcuintle Chicloso".to_string(),
            artists: vec![ArtistRef {
                id: "uc1".to_string(),
                name: "Porter".to_string(),
            }],
            album: None,
            duration_ms: 213_000,
            cover_url: Some("https://lh3.googleusercontent.com/cover".to_string()),
            isrc: None,
            explicit: false,
            external_uri: None,
            local_path: None,
            local_folder: None,
            yt_video_id: Some("yt1".to_string()),
        };
        let bad = Track {
            title: "Otra Cancion Diferente".to_string(),
            duration_ms: 400_000,
            ..good.clone()
        };

        let s_good = score_candidate(&local, "Xoloitzcuintle Chicloso", false, &good);
        let s_bad = score_candidate(&local, "Xoloitzcuintle Chicloso", false, &bad);
        assert!(s_good >= 0.55);
        assert!(s_bad < 0.55);
        assert!(s_good > s_bad);
    }

    #[test]
    fn score_candidate_prefers_official_album_release_over_video_reupload() {
        let local = mk_local("Xoloitzcuintle Chicloso", "Archivo local", 300_000);
        let official = Track {
            id: "off1".to_string(),
            provider: MetadataProviderId::Local,
            title: "Xoloitzcuintle Chicloso".to_string(),
            artists: vec![ArtistRef {
                id: String::new(),
                name: "Porter".to_string(),
            }],
            album: Some(AlbumRef {
                id: String::new(),
                name: "Atemahawke".to_string(),
                cover_url: None,
            }),
            duration_ms: 300_000,
            cover_url: None,
            isrc: None,
            explicit: false,
            external_uri: None,
            local_path: None,
            local_folder: None,
            yt_video_id: None,
        };
        let reupload = Track {
            album: None,
            artists: vec![ArtistRef {
                id: "u1".to_string(),
                name: "Random Channel".to_string(),
            }],
            ..official.clone()
        };

        let s_official = score_candidate(&local, "Xoloitzcuintle Chicloso", false, &official);
        let s_reupload = score_candidate(&local, "Xoloitzcuintle Chicloso", false, &reupload);
        assert!(s_official > s_reupload);
        assert!(s_official >= 0.60);
    }
}
