use crate::models::{
    AlbumRef, AlbumSummary, ArtistRef, ArtistSummary, BrowseCard, MetadataProviderId,
    PlaylistSummary, Track,
};
use serde_json::{json, Value};

pub(super) fn parse_gql_track_data(d: &Value) -> Option<Track> {
    if d.is_null() {
        return None;
    }
    let uri = d["uri"]
        .as_str()
        .or_else(|| d["_uri"].as_str())?;
    let id = uri.rsplit(':').next().filter(|s| !s.is_empty())?.to_string();
    let title = d["name"].as_str()?.to_string();
    let artists: Vec<ArtistRef> = d["artists"]["items"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|a| {
            let aid = a["uri"]
                .as_str()
                .and_then(|u| u.rsplit(':').next())
                .unwrap_or_default()
                .to_string();
            let aname = a["profile"]["name"]
                .as_str()
                .or_else(|| a["name"].as_str())?
                .to_string();
            Some(ArtistRef { id: aid, name: aname })
        })
        .collect();
    let album_obj = &d["albumOfTrack"];
    let cover = first_gql_image(&album_obj["coverArt"]);
    let album = album_obj["name"].as_str().map(|name| AlbumRef {
        id: album_obj["uri"]
            .as_str()
            .and_then(|u| u.rsplit(':').next())
            .unwrap_or_default()
            .to_string(),
        name: name.to_string(),
        cover_url: cover.clone(),
    });
    let duration_ms = d["duration"]["totalMilliseconds"]
        .as_u64()
        .or_else(|| d["trackDuration"]["totalMilliseconds"].as_u64())
        .unwrap_or(0);
    let explicit = d["contentRating"]["label"].as_str() == Some("EXPLICIT");
    Some(Track {
        id: id.clone(),
        provider: MetadataProviderId::Spotify,
        title,
        artists,
        album,
        duration_ms,
        cover_url: cover,
        isrc: None,
        explicit,
        external_uri: Some(format!("https://open.spotify.com/track/{id}")),
        local_path: None,
        local_folder: None,
        yt_video_id: None,
    })
}

pub(super) fn parse_gql_library_track(entry: &Value) -> Option<Track> {
    let track_wrap = &entry["track"];
    if !track_wrap["data"].is_null() {
        let mut d = track_wrap["data"].clone();
        if d["uri"].is_null() {
            if let Some(u) = track_wrap["_uri"].as_str() {
                d["uri"] = json!(u);
            }
        }
        return parse_gql_track_data(&d);
    }
    parse_gql_track_data(track_wrap)
}

pub(super) fn first_gql_image(images: &Value) -> Option<String> {
    if let Some(url) = images["sources"]
        .as_array()
        .and_then(|arr| arr.first())
        .and_then(|o| o["url"].as_str())
    {
        return Some(url.to_string());
    }
    images["items"]
        .as_array()
        .and_then(|arr| arr.first())
        .and_then(|it| it["sources"].as_array())
        .and_then(|s| s.first())
        .and_then(|o| o["url"].as_str())
        .map(|s| s.to_string())
}

pub(super) fn parse_gql_playlist_data(uri: &str, pl: &Value) -> Option<PlaylistSummary> {
    if pl["__typename"].as_str() != Some("Playlist") {
        return None;
    }
    let id = uri.rsplit(':').next().filter(|s| !s.is_empty())?.to_string();
    let name = pl["name"].as_str()?.to_string();
    let description = pl["description"]
        .as_str()
        .filter(|s| !s.is_empty())
        .map(|s| s.to_string());
    let owner = pl["ownerV2"]["data"]["name"]
        .as_str()
        .map(|s| s.to_string());
    let cover_url = first_gql_image(&pl["images"]);
    Some(PlaylistSummary {
        id,
        provider: MetadataProviderId::Spotify,
        name,
        description,
        owner,
        cover_url,
        track_count: None,
        is_local: false,
    })
}

pub(super) fn parse_gql_library_playlist(entry: &Value) -> Option<PlaylistSummary> {
    let item = &entry["item"];
    if item["__typename"].as_str() != Some("PlaylistResponseWrapper") {
        return None;
    }
    let uri = item["_uri"]
        .as_str()
        .or_else(|| item["data"]["uri"].as_str())?;
    parse_gql_playlist_data(uri, &item["data"])
}

pub(super) fn parse_gql_album_data(al: &Value) -> Option<AlbumSummary> {
    if al["__typename"].as_str() != Some("Album") {
        return None;
    }
    let uri = al["uri"].as_str()?;
    let id = uri.rsplit(':').next().filter(|s| !s.is_empty())?.to_string();
    let title = al["name"].as_str()?.to_string();
    let artists: Vec<ArtistRef> = al["artists"]["items"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|a| {
            let aid = a["uri"]
                .as_str()
                .and_then(|u| u.rsplit(':').next())
                .unwrap_or_default()
                .to_string();
            let aname = a["profile"]["name"].as_str()?.to_string();
            Some(ArtistRef { id: aid, name: aname })
        })
        .collect();
    let cover_url = first_gql_image(&al["coverArt"]);
    let release_date = al["date"]["year"]
        .as_i64()
        .map(|y| y.to_string())
        .or_else(|| al["date"]["isoString"].as_str().map(|s| s.to_string()));
    Some(AlbumSummary {
        id,
        provider: MetadataProviderId::Spotify,
        title,
        artists,
        cover_url,
        release_date,
    })
}

pub(super) fn parse_gql_library_album(entry: &Value) -> Option<AlbumSummary> {
    let item = &entry["item"];
    if item["__typename"].as_str() != Some("AlbumResponseWrapper") {
        return None;
    }
    parse_gql_album_data(&item["data"])
}

pub(super) fn parse_gql_artist_data(ar: &Value) -> Option<ArtistSummary> {
    if ar["__typename"].as_str() != Some("Artist") {
        return None;
    }
    let uri = ar["uri"].as_str()?;
    let id = uri.rsplit(':').next().filter(|s| !s.is_empty())?.to_string();
    let name = ar["profile"]["name"].as_str()?.to_string();
    let cover_url = first_gql_image(&ar["visuals"]["avatarImage"]);
    Some(ArtistSummary {
        id,
        provider: MetadataProviderId::Spotify,
        name,
        cover_url,
        subtitle: Some("Artista".to_string()),
    })
}

pub(super) fn parse_gql_browse_card(item: &Value) -> Option<BrowseCard> {
    let uri = item["uri"].as_str().unwrap_or_default();
    let wrapper = item["content"]["__typename"].as_str().unwrap_or_default();
    let data = &item["content"]["data"];
    match wrapper {
        "PlaylistResponseWrapper" => parse_gql_playlist_data(uri, data).map(BrowseCard::Playlist),
        "AlbumResponseWrapper" => {
            let mut d = data.clone();
            if d["uri"].is_null() && !uri.is_empty() {
                d["uri"] = json!(uri);
            }
            parse_gql_album_data(&d).map(BrowseCard::Album)
        }
        "ArtistResponseWrapper" => {
            let mut d = data.clone();
            if d["uri"].is_null() && !uri.is_empty() {
                d["uri"] = json!(uri);
            }
            parse_gql_artist_data(&d).map(BrowseCard::Artist)
        }
        _ => None,
    }
}

pub(super) fn first_image(images: &Value) -> Option<String> {
    images
        .as_array()
        .and_then(|arr| arr.first())
        .and_then(|obj| obj["url"].as_str())
        .map(|s| s.to_string())
}

pub(super) fn parse_artists(val: &Value) -> Vec<ArtistRef> {
    val.as_array()
        .into_iter()
        .flatten()
        .filter_map(|a| {
            Some(ArtistRef {
                id: a["id"].as_str().unwrap_or_default().to_string(),
                name: a["name"].as_str()?.to_string(),
            })
        })
        .collect()
}

pub(super) fn parse_track(val: &Value) -> Option<Track> {
    if val.is_null() || val["type"].as_str() == Some("episode") {
        return None;
    }
    let id = val["id"].as_str()?.to_string();
    let title = val["name"].as_str()?.to_string();
    let cover = first_image(&val["album"]["images"]);
    let album = val["album"]["name"].as_str().map(|name| AlbumRef {
        id: val["album"]["id"].as_str().unwrap_or_default().to_string(),
        name: name.to_string(),
        cover_url: cover.clone(),
    });
    Some(Track {
        id,
        provider: MetadataProviderId::Spotify,
        title,
        artists: parse_artists(&val["artists"]),
        album,
        duration_ms: val["duration_ms"].as_u64().unwrap_or(0),
        cover_url: cover,
        isrc: val["external_ids"]["isrc"].as_str().map(|s| s.to_string()),
        explicit: val["explicit"].as_bool().unwrap_or(false),
        external_uri: val["external_urls"]["spotify"].as_str().map(|s| s.to_string()),
        local_path: None,
        local_folder: None,
        yt_video_id: None,
    })
}

pub(super) fn parse_playlist_summary(val: &Value) -> Option<PlaylistSummary> {
    if val.is_null() {
        return None;
    }
    Some(PlaylistSummary {
        id: val["id"].as_str()?.to_string(),
        provider: MetadataProviderId::Spotify,
        name: val["name"].as_str()?.to_string(),
        description: val["description"]
            .as_str()
            .filter(|s| !s.is_empty())
            .map(|s| s.to_string()),
        owner: val["owner"]["display_name"]
            .as_str()
            .map(|s| s.to_string()),
        cover_url: first_image(&val["images"]),
        track_count: val["tracks"]["total"].as_u64().map(|n| n as u32),
        is_local: false,
    })
}

pub(super) fn parse_album_summary(val: &Value) -> Option<AlbumSummary> {
    if val.is_null() {
        return None;
    }
    Some(AlbumSummary {
        id: val["id"].as_str()?.to_string(),
        provider: MetadataProviderId::Spotify,
        title: val["name"].as_str()?.to_string(),
        artists: parse_artists(&val["artists"]),
        cover_url: first_image(&val["images"]),
        release_date: val["release_date"].as_str().map(|s| s.to_string()),
    })
}

pub(super) fn parse_artist_summary(val: &Value) -> Option<ArtistSummary> {
    if val.is_null() {
        return None;
    }
    let followers = val["followers"]["total"].as_u64();
    Some(ArtistSummary {
        id: val["id"].as_str()?.to_string(),
        provider: MetadataProviderId::Spotify,
        name: val["name"].as_str()?.to_string(),
        cover_url: first_image(&val["images"]),
        subtitle: followers.map(|n| format!("{n} seguidores")),
    })
}

pub(super) fn parse_spotify_embed_track_html(clean_id: &str, html: &str) -> Option<Track> {
    let marker_idx = html.find("id=\"__NEXT_DATA__\"")?;
    let after_marker = &html[marker_idx..];
    let gt_idx = after_marker.find('>')?;
    let json_start = &after_marker[gt_idx + 1..];
    let end_idx = json_start.find("</script>")?;
    let raw_json = json_start[..end_idx].trim();
    let root: Value = serde_json::from_str(raw_json).ok()?;
    let entity = &root["props"]["pageProps"]["state"]["data"]["entity"];
    if entity.is_null() {
        return None;
    }
    let title = entity["name"]
        .as_str()
        .or_else(|| entity["title"].as_str())?
        .trim()
        .to_string();
    if title.is_empty() {
        return None;
    }
    let artists: Vec<ArtistRef> = entity["artists"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|a| {
            let name = a["name"].as_str()?.trim().to_string();
            if name.is_empty() {
                return None;
            }
            let id = a["uri"]
                .as_str()
                .and_then(|u| u.rsplit(':').next())
                .unwrap_or_default()
                .to_string();
            Some(ArtistRef { id, name })
        })
        .collect();

    let cover_url = entity["visualIdentity"]["image"]
        .as_array()
        .or_else(|| entity["coverArt"]["sources"].as_array())
        .and_then(|arr| {
            arr.iter()
                .filter_map(|item| {
                    let url = item["url"].as_str()?.to_string();
                    let w = item["maxWidth"]
                        .as_u64()
                        .or_else(|| item["width"].as_u64())
                        .unwrap_or(0);
                    Some((w, url))
                })
                .max_by_key(|(w, _)| *w)
                .map(|(_, url)| url)
        });

    let duration_ms = entity["duration"].as_u64().unwrap_or(0);
    Some(Track {
        id: clean_id.to_string(),
        provider: MetadataProviderId::Spotify,
        title,
        artists,
        album: None,
        duration_ms,
        cover_url,
        isrc: None,
        explicit: entity["isExplicit"].as_bool().unwrap_or(false),
        external_uri: Some(format!("https://open.spotify.com/track/{clean_id}")),
        local_path: None,
        local_folder: None,
        yt_video_id: None,
    })
}
