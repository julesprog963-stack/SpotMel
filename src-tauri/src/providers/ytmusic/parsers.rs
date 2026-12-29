use crate::models::{
    AlbumRef, AlbumSummary, ArtistRef, ArtistSummary, BrowseCard, MetadataProviderId,
    PlaylistSummary, Track,
};
use serde_json::Value;

pub(super) fn collect_objects_by_key<'a>(
    val: &'a Value,
    target_key: &str,
    out: &mut Vec<&'a Value>,
) {
    match val {
        Value::Object(map) => {
            if let Some(found) = map.get(target_key) {
                out.push(found);
            }
            for v in map.values() {
                collect_objects_by_key(v, target_key, out);
            }
        }
        Value::Array(arr) => {
            for item in arr {
                collect_objects_by_key(item, target_key, out);
            }
        }
        _ => {}
    }
}

pub(super) fn extract_runs_text(val: &Value) -> Option<String> {
    if let Some(s) = val["simpleText"].as_str() {
        return Some(s.to_string());
    }
    let runs = val["runs"].as_array()?;
    let combined: String = runs
        .iter()
        .filter_map(|r| r["text"].as_str())
        .collect::<Vec<_>>()
        .join("");
    if combined.trim().is_empty() {
        None
    } else {
        Some(combined.trim().to_string())
    }
}

pub(super) fn extract_last_thumb(thumbs: &Value) -> Option<String> {
    thumbs
        .as_array()
        .and_then(|arr| arr.last())
        .and_then(|t| t["url"].as_str())
        .map(|s| s.to_string())
}

pub(super) fn extract_header_title(data: &Value) -> Option<String> {
    for key in [
        "musicResponsiveHeaderRenderer",
        "musicDetailHeaderRenderer",
        "musicImmersiveHeaderRenderer",
        "musicVisualHeaderRenderer",
    ] {
        let mut found = Vec::new();
        collect_objects_by_key(data, key, &mut found);
        if let Some(h) = found.first() {
            if let Some(t) = extract_runs_text(&h["title"]) {
                return Some(t);
            }
        }
    }
    None
}

pub(super) fn extract_header_thumb(data: &Value) -> Option<String> {
    for key in [
        "musicResponsiveHeaderRenderer",
        "musicDetailHeaderRenderer",
        "musicImmersiveHeaderRenderer",
        "musicVisualHeaderRenderer",
    ] {
        let mut found = Vec::new();
        collect_objects_by_key(data, key, &mut found);
        if let Some(h) = found.first() {
            if let Some(url) = extract_last_thumb(
                &h["thumbnail"]["musicThumbnailRenderer"]["thumbnail"]["thumbnails"],
            )
            .or_else(|| {
                extract_last_thumb(
                    &h["foregroundThumbnail"]["musicThumbnailRenderer"]["thumbnail"]["thumbnails"],
                )
            }) {
                return Some(url);
            }
        }
    }
    None
}

fn extract_col_runs(item: &Value, idx: usize) -> Vec<(String, Option<String>)> {
    item["flexColumns"]
        .as_array()
        .and_then(|cols| cols.get(idx))
        .and_then(|c| c["musicResponsiveListItemFlexColumnRenderer"]["text"]["runs"].as_array())
        .into_iter()
        .flatten()
        .filter_map(|r| {
            let text = r["text"].as_str()?.to_string();
            let browse_id = r["navigationEndpoint"]["browseEndpoint"]["browseId"]
                .as_str()
                .map(|s| s.to_string());
            Some((text, browse_id))
        })
        .collect()
}

pub(super) fn extract_artist_runs(val: &Value) -> Vec<ArtistRef> {
    let mut out = Vec::new();
    for run in val["runs"].as_array().into_iter().flatten() {
        let text = run["text"].as_str().unwrap_or("").trim();
        if text.is_empty() || text == "•" || text == "," || text == "&" {
            continue;
        }
        let bid = run["navigationEndpoint"]["browseEndpoint"]["browseId"]
            .as_str()
            .unwrap_or_default();
        if bid.starts_with("UC") || out.is_empty() {
            if parse_duration_ms(text).is_some()
                || text.contains("vistas")
                || text.contains("views")
            {
                continue;
            }
            out.push(ArtistRef {
                id: bid.to_string(),
                name: text.to_string(),
            });
            if bid.is_empty() && out.len() == 1 {
                break;
            }
        }
    }
    out
}

pub(super) fn parse_duration_ms(text: &str) -> Option<u64> {
    let parts: Vec<&str> = text.trim().split(':').collect();
    if parts.len() < 2 || parts.len() > 3 {
        return None;
    }
    let nums: Option<Vec<u64>> = parts.iter().map(|p| p.trim().parse::<u64>().ok()).collect();
    let nums = nums?;
    let secs = match nums.as_slice() {
        [m, s] => m * 60 + s,
        [h, m, s] => h * 3600 + m * 60 + s,
        _ => return None,
    };
    Some(secs * 1000)
}

pub(super) fn parse_yt_web_video(item: &Value) -> Option<Track> {
    let video_id = item["videoId"]
        .as_str()
        .filter(|s| s.len() == 11)?
        .to_string();
    let title = extract_runs_text(&item["title"])?;
    let owner_run = item["ownerText"]["runs"]
        .as_array()
        .and_then(|arr| arr.first());
    let owner_name = extract_runs_text(&item["ownerText"]).unwrap_or_default();
    let owner_id = owner_run
        .and_then(|r| r["navigationEndpoint"]["browseEndpoint"]["browseId"].as_str())
        .unwrap_or_default()
        .to_string();
    let artists = if owner_name.is_empty() {
        Vec::new()
    } else {
        vec![ArtistRef {
            id: owner_id,
            name: owner_name,
        }]
    };
    let duration_ms = item["lengthText"]["simpleText"]
        .as_str()
        .and_then(parse_duration_ms)
        .unwrap_or(0);
    let cover_url = extract_last_thumb(&item["thumbnail"]["thumbnails"])
        .or_else(|| Some(format!("https://i.ytimg.com/vi/{video_id}/hqdefault.jpg")));
    Some(Track {
        id: video_id.clone(),
        provider: MetadataProviderId::Ytmusic,
        title,
        artists,
        album: None,
        duration_ms,
        cover_url,
        isrc: None,
        explicit: false,
        external_uri: Some(format!("https://music.youtube.com/watch?v={video_id}")),
        local_path: None,
        local_folder: None,
        yt_video_id: Some(video_id),
    })
}

pub(super) fn parse_card_shelf_track(card: &Value) -> Option<Track> {
    let video_id = card["onTap"]["watchEndpoint"]["videoId"]
        .as_str()
        .or_else(|| {
            card["title"]["runs"]
                .as_array()
                .and_then(|arr| arr.first())
                .and_then(|r| r["navigationEndpoint"]["watchEndpoint"]["videoId"].as_str())
        })?
        .to_string();
    let title = extract_runs_text(&card["title"])?;
    let mut artists = Vec::new();
    let mut album = None;
    let mut duration_ms = 0u64;

    for run in card["subtitle"]["runs"].as_array().into_iter().flatten() {
        let trimmed = run["text"].as_str().unwrap_or("").trim();
        if trimmed.is_empty() || trimmed == "•" || trimmed == "," || trimmed == "&" {
            continue;
        }
        if let Some(ms) = parse_duration_ms(trimmed) {
            duration_ms = ms;
            continue;
        }
        let bid = run["navigationEndpoint"]["browseEndpoint"]["browseId"]
            .as_str()
            .unwrap_or_default();
        if bid.starts_with("UC") {
            artists.push(ArtistRef {
                id: bid.to_string(),
                name: trimmed.to_string(),
            });
        } else if bid.starts_with("MPREb_") && album.is_none() {
            album = Some(AlbumRef {
                id: bid.to_string(),
                name: trimmed.to_string(),
                cover_url: None,
            });
        }
    }

    let cover_url = extract_last_thumb(
        &card["thumbnail"]["musicThumbnailRenderer"]["thumbnail"]["thumbnails"],
    );

    Some(Track {
        id: video_id.clone(),
        provider: MetadataProviderId::Ytmusic,
        title,
        artists,
        album,
        duration_ms,
        cover_url,
        isrc: None,
        explicit: false,
        external_uri: Some(format!("https://music.youtube.com/watch?v={video_id}")),
        local_path: None,
        local_folder: None,
        yt_video_id: Some(video_id),
    })
}

pub(super) fn parse_responsive_track(
    item: &Value,
    default_album: Option<&AlbumRef>,
) -> Option<Track> {
    let video_id = item["playlistItemData"]["videoId"]
        .as_str()
        .or_else(|| {
            item["overlay"]["musicItemThumbnailOverlayRenderer"]["content"]
                ["musicPlayButtonRenderer"]["playNavigationEndpoint"]["watchEndpoint"]["videoId"]
                .as_str()
        })
        .or_else(|| item["navigationEndpoint"]["watchEndpoint"]["videoId"].as_str())?
        .to_string();

    let col0 = extract_col_runs(item, 0);
    let title = col0.first().map(|(t, _)| t.clone())?;

    let col1 = extract_col_runs(item, 1);
    let mut artists = Vec::new();
    let mut album = default_album.cloned();
    let mut duration_ms = 0u64;

    for (text, bid) in col1 {
        let trimmed = text.trim();
        if trimmed.is_empty() || trimmed == "•" || trimmed == "," || trimmed == "&" {
            continue;
        }
        if let Some(ms) = parse_duration_ms(trimmed) {
            duration_ms = ms;
            continue;
        }
        if let Some(ref b) = bid {
            if b.starts_with("UC") {
                artists.push(ArtistRef {
                    id: b.clone(),
                    name: trimmed.to_string(),
                });
            } else if b.starts_with("MPREb_") && album.is_none() {
                album = Some(AlbumRef {
                    id: b.clone(),
                    name: trimmed.to_string(),
                    cover_url: None,
                });
            }
        } else if artists.is_empty()
            && !matches!(trimmed.to_lowercase().as_str(), "canción" | "song" | "video")
        {
            artists.push(ArtistRef {
                id: String::new(),
                name: trimmed.to_string(),
            });
        }
    }

    if duration_ms == 0 {
        if let Some(fixed_text) = item["fixedColumns"]
            .as_array()
            .and_then(|arr| arr.first())
            .and_then(|c| {
                extract_runs_text(&c["musicResponsiveListItemFixedColumnRenderer"]["text"])
            })
        {
            duration_ms = parse_duration_ms(&fixed_text).unwrap_or(0);
        }
    }

    let cover_url = extract_last_thumb(
        &item["thumbnail"]["musicThumbnailRenderer"]["thumbnail"]["thumbnails"],
    )
    .or_else(|| album.as_ref().and_then(|a| a.cover_url.clone()));

    Some(Track {
        id: video_id.clone(),
        provider: MetadataProviderId::Ytmusic,
        title,
        artists,
        album,
        duration_ms,
        cover_url,
        isrc: None,
        explicit: item["badges"]
            .as_array()
            .into_iter()
            .flatten()
            .any(|b| {
                b["musicInlineBadgeRenderer"]["icon"]["iconType"].as_str()
                    == Some("MUSIC_EXPLICIT_BADGE")
            }),
        external_uri: Some(format!("https://music.youtube.com/watch?v={video_id}")),
        local_path: None,
        local_folder: None,
        yt_video_id: Some(video_id),
    })
}

pub(super) fn parse_responsive_album(item: &Value, browse_id: &str) -> Option<AlbumSummary> {
    let col0 = extract_col_runs(item, 0);
    let title = col0.first().map(|(t, _)| t.clone())?;
    let col1 = extract_col_runs(item, 1);
    let artists = col1
        .into_iter()
        .filter_map(|(t, b)| {
            if b.as_deref().unwrap_or("").starts_with("UC") {
                Some(ArtistRef {
                    id: b.unwrap_or_default(),
                    name: t,
                })
            } else {
                None
            }
        })
        .collect();
    Some(AlbumSummary {
        id: browse_id.to_string(),
        provider: MetadataProviderId::Ytmusic,
        title,
        artists,
        cover_url: extract_last_thumb(
            &item["thumbnail"]["musicThumbnailRenderer"]["thumbnail"]["thumbnails"],
        ),
        release_date: None,
    })
}

pub(super) fn parse_responsive_artist(item: &Value, browse_id: &str) -> Option<ArtistSummary> {
    let col0 = extract_col_runs(item, 0);
    let name = col0.first().map(|(t, _)| t.clone())?;
    Some(ArtistSummary {
        id: browse_id.to_string(),
        provider: MetadataProviderId::Ytmusic,
        name,
        cover_url: extract_last_thumb(
            &item["thumbnail"]["musicThumbnailRenderer"]["thumbnail"]["thumbnails"],
        ),
        subtitle: Some("Artista en YouTube Music".to_string()),
    })
}

pub(super) fn parse_responsive_playlist(item: &Value, browse_id: &str) -> Option<PlaylistSummary> {
    let col0 = extract_col_runs(item, 0);
    let name = col0.first().map(|(t, _)| t.clone())?;
    Some(PlaylistSummary {
        id: browse_id.to_string(),
        provider: MetadataProviderId::Ytmusic,
        name,
        description: None,
        owner: Some("YouTube Music".to_string()),
        cover_url: extract_last_thumb(
            &item["thumbnail"]["musicThumbnailRenderer"]["thumbnail"]["thumbnails"],
        ),
        track_count: None,
        is_local: false,
    })
}

pub(super) fn parse_two_row_card(item: &Value) -> Option<BrowseCard> {
    let title = extract_runs_text(&item["title"])?;
    let subtitle = extract_runs_text(&item["subtitle"]);
    let cover = extract_last_thumb(
        &item["thumbnailRenderer"]["musicThumbnailRenderer"]["thumbnail"]["thumbnails"],
    );
    let nav = &item["navigationEndpoint"];

    if let Some(vid) = nav["watchEndpoint"]["videoId"].as_str() {
        return Some(BrowseCard::Track(Track {
            id: vid.to_string(),
            provider: MetadataProviderId::Ytmusic,
            title,
            artists: subtitle
                .map(|s| {
                    vec![ArtistRef {
                        id: String::new(),
                        name: s,
                    }]
                })
                .unwrap_or_default(),
            album: None,
            duration_ms: 0,
            cover_url: cover,
            isrc: None,
            explicit: false,
            external_uri: Some(format!("https://music.youtube.com/watch?v={vid}")),
            local_path: None,
            local_folder: None,
            yt_video_id: Some(vid.to_string()),
        }));
    }

    let browse_id = nav["browseEndpoint"]["browseId"].as_str()?;
    let page_type = nav["browseEndpoint"]["browseEndpointContextSupportedConfigs"]
        ["browseEndpointContextMusicConfig"]["pageType"]
        .as_str()
        .unwrap_or_default();

    if page_type == "MUSIC_PAGE_TYPE_ALBUM" || browse_id.starts_with("MPREb_") {
        Some(BrowseCard::Album(AlbumSummary {
            id: browse_id.to_string(),
            provider: MetadataProviderId::Ytmusic,
            title,
            artists: subtitle
                .map(|s| {
                    vec![ArtistRef {
                        id: String::new(),
                        name: s,
                    }]
                })
                .unwrap_or_default(),
            cover_url: cover,
            release_date: None,
        }))
    } else if page_type == "MUSIC_PAGE_TYPE_ARTIST" || browse_id.starts_with("UC") {
        Some(BrowseCard::Artist(ArtistSummary {
            id: browse_id.to_string(),
            provider: MetadataProviderId::Ytmusic,
            name: title,
            cover_url: cover,
            subtitle,
        }))
    } else {
        Some(BrowseCard::Playlist(PlaylistSummary {
            id: browse_id.to_string(),
            provider: MetadataProviderId::Ytmusic,
            name: title,
            description: subtitle,
            owner: Some("YouTube Music".to_string()),
            cover_url: cover,
            track_count: None,
            is_local: false,
        }))
    }
}

pub(super) fn extract_next_continuation(data: &Value) -> Option<String> {
    let mut conts = Vec::new();
    collect_objects_by_key(data, "nextContinuationData", &mut conts);
    for c in conts {
        if let Some(tok) = c["continuation"].as_str().filter(|s| !s.is_empty()) {
            return Some(tok.to_string());
        }
    }
    None
}
