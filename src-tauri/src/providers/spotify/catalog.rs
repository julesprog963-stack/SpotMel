use super::parsers::{
    first_gql_image, parse_album_summary, parse_artist_summary, parse_artists,
    parse_gql_album_data, parse_gql_artist_data, parse_gql_playlist_data, parse_gql_track_data,
    parse_playlist_summary, parse_spotify_embed_track_html, parse_track,
};
use super::{
    SpotifyClient, HASH_ARTIST_OVERVIEW, HASH_FETCH_PLAYLIST, HASH_GET_ALBUM, HASH_SEARCH_DESKTOP,
    WEB_PLAYER_UA,
};
use crate::models::{
    AlbumDetail, AlbumRef, AlbumSummary, ArtistDetail, MetadataProviderId, PlaylistDetail,
    PlaylistSummary, SearchResult, Track,
};
use serde_json::{json, Value};

impl SpotifyClient {
    pub async fn get_playlist(&self, id: &str) -> Result<PlaylistDetail, String> {
        let uri = if id.starts_with("spotify:playlist:") {
            id.to_string()
        } else {
            format!("spotify:playlist:{id}")
        };
        if let Ok(first_gql) = self
            .gql_post(
                "fetchPlaylist",
                HASH_FETCH_PLAYLIST,
                json!({
                    "uri": uri,
                    "offset": 0,
                    "limit": 100,
                    "enableWatchFeedEntrypoint": false,
                }),
            )
            .await
        {
            let pl = &first_gql["data"]["playlistV2"];
            if pl["__typename"].as_str() == Some("Playlist") {
                let total = pl["content"]["totalCount"].as_u64().map(|n| n as u32);
                let mut summary = parse_gql_playlist_data(&uri, pl)
                    .unwrap_or_else(|| PlaylistSummary {
                        id: id.to_string(),
                        provider: MetadataProviderId::Spotify,
                        name: pl["name"].as_str().unwrap_or("Playlist").to_string(),
                        description: pl["description"]
                            .as_str()
                            .filter(|s| !s.is_empty())
                            .map(|s| s.to_string()),
                        owner: pl["ownerV2"]["data"]["name"].as_str().map(|s| s.to_string()),
                        cover_url: first_gql_image(&pl["images"]),
                        track_count: total,
                        is_local: false,
                    });
                summary.track_count = total;

                let mut tracks: Vec<Track> = pl["content"]["items"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|it| parse_gql_track_data(&it["itemV2"]["data"]))
                    .collect();

                let mut offset = 100u32;
                let total_u32 = total.unwrap_or(tracks.len() as u32);
                while offset < total_u32 && tracks.len() < 500 {
                    let Ok(page_gql) = self
                        .gql_post(
                            "fetchPlaylist",
                            HASH_FETCH_PLAYLIST,
                            json!({
                                "uri": uri,
                                "offset": offset,
                                "limit": 100,
                                "enableWatchFeedEntrypoint": false,
                            }),
                        )
                        .await
                    else {
                        break;
                    };
                    let Some(items) = page_gql["data"]["playlistV2"]["content"]["items"].as_array()
                    else {
                        break;
                    };
                    if items.is_empty() {
                        break;
                    }
                    tracks.extend(
                        items
                            .iter()
                            .filter_map(|it| parse_gql_track_data(&it["itemV2"]["data"])),
                    );
                    offset += items.len() as u32;
                }

                return Ok(PlaylistDetail { summary, tracks });
            }
        }

        let data = self.api_get(&format!("/playlists/{id}"), &[]).await?;
        let summary = parse_playlist_summary(&data)
            .ok_or_else(|| "Playlist de Spotify inválida".to_string())?;
        let mut tracks: Vec<Track> = data["tracks"]["items"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|it| parse_track(&it["track"]))
            .collect();

        let mut next = data["tracks"]["next"].as_str().map(|s| s.to_string());
        while let Some(next_url) = next {
            if tracks.len() >= 500 {
                break;
            }
            let page = self.api_get(&next_url, &[]).await?;
            tracks.extend(
                page["items"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|it| parse_track(&it["track"])),
            );
            next = page["next"].as_str().map(|s| s.to_string());
        }
        Ok(PlaylistDetail { summary, tracks })
    }

    pub async fn get_album(&self, id: &str) -> Result<AlbumDetail, String> {
        let uri = if id.starts_with("spotify:album:") {
            id.to_string()
        } else {
            format!("spotify:album:{id}")
        };
        if let Ok(gql) = self
            .gql_post(
                "getAlbum",
                HASH_GET_ALBUM,
                json!({
                    "uri": uri,
                    "locale": "",
                    "offset": 0,
                    "limit": 100,
                }),
            )
            .await
        {
            let al = &gql["data"]["albumUnion"];
            if al["__typename"].as_str() == Some("Album") {
                if let Some(summary) = parse_gql_album_data(al) {
                    let cover = summary.cover_url.clone();
                    let album_ref = Some(AlbumRef {
                        id: summary.id.clone(),
                        name: summary.title.clone(),
                        cover_url: cover.clone(),
                    });
                    let track_items = al["tracksV2"]["items"]
                        .as_array()
                        .or_else(|| al["tracks"]["items"].as_array());
                    let tracks: Vec<Track> = track_items
                        .into_iter()
                        .flatten()
                        .filter_map(|entry| {
                            let t = &entry["track"];
                            let mut parsed = parse_gql_track_data(t)?;
                            if parsed.cover_url.is_none() {
                                parsed.cover_url = cover.clone();
                            }
                            if parsed.album.is_none() {
                                parsed.album = album_ref.clone();
                            }
                            Some(parsed)
                        })
                        .collect();
                    return Ok(AlbumDetail { summary, tracks });
                }
            }
        }

        let data = self.api_get(&format!("/albums/{id}"), &[]).await?;
        let summary =
            parse_album_summary(&data).ok_or_else(|| "Álbum inválido".to_string())?;
        let cover = summary.cover_url.clone();
        let album_ref = Some(AlbumRef {
            id: summary.id.clone(),
            name: summary.title.clone(),
            cover_url: cover.clone(),
        });
        let tracks = data["tracks"]["items"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|t| {
                let id = t["id"].as_str()?.to_string();
                let title = t["name"].as_str()?.to_string();
                let artists = parse_artists(&t["artists"]);
                let duration_ms = t["duration_ms"].as_u64().unwrap_or(0);
                Some(Track {
                    id: id.clone(),
                    provider: MetadataProviderId::Spotify,
                    title,
                    artists,
                    album: album_ref.clone(),
                    duration_ms,
                    cover_url: cover.clone(),
                    isrc: None,
                    explicit: t["explicit"].as_bool().unwrap_or(false),
                    external_uri: t["external_urls"]["spotify"].as_str().map(|s| s.to_string()),
                    local_path: None,
                    local_folder: None,
                    yt_video_id: None,
                })
            })
            .collect();
        Ok(AlbumDetail { summary, tracks })
    }

    pub async fn get_track(&self, id: &str) -> Result<Track, String> {
        let clean_id = id
            .strip_prefix("spotify:track:")
            .unwrap_or(id)
            .split('?')
            .next()
            .unwrap_or("")
            .trim();
        if clean_id.is_empty() {
            return Err("ID de canción de Spotify inválido.".to_string());
        }

        if let Ok(data) = self.api_get(&format!("/tracks/{clean_id}"), &[]).await {
            if let Some(mut track) = parse_track(&data) {
                if track.external_uri.is_none() {
                    track.external_uri = Some(format!("https://open.spotify.com/track/{clean_id}"));
                }
                return Ok(track);
            }
        }

        let embed_url = format!("https://open.spotify.com/embed/track/{clean_id}");
        if let Ok(resp) = self
            .http
            .get(&embed_url)
            .header("User-Agent", WEB_PLAYER_UA)
            .send()
            .await
        {
            if resp.status().is_success() {
                if let Ok(html) = resp.text().await {
                    if let Some(track) = parse_spotify_embed_track_html(clean_id, &html) {
                        return Ok(track);
                    }
                }
            }
        }

        let oembed_url = format!(
            "https://open.spotify.com/oembed?url=https://open.spotify.com/track/{clean_id}"
        );
        if let Ok(resp) = self
            .http
            .get(&oembed_url)
            .header("User-Agent", WEB_PLAYER_UA)
            .send()
            .await
        {
            if let Ok(json) = resp.json::<Value>().await {
                if let Some(title) = json["title"].as_str().filter(|s| !s.trim().is_empty()) {
                    return Ok(Track {
                        id: clean_id.to_string(),
                        provider: MetadataProviderId::Spotify,
                        title: title.trim().to_string(),
                        artists: vec![],
                        album: None,
                        duration_ms: 0,
                        cover_url: json["thumbnail_url"].as_str().map(|s| s.to_string()),
                        isrc: None,
                        explicit: false,
                        external_uri: Some(format!("https://open.spotify.com/track/{clean_id}")),
                        local_path: None,
                        local_folder: None,
                        yt_video_id: None,
                    });
                }
            }
        }

        Err("No se pudo obtener la información de esta canción de Spotify.".to_string())
    }

    pub async fn get_artist(&self, id: &str) -> Result<ArtistDetail, String> {
        let uri = if id.starts_with("spotify:artist:") {
            id.to_string()
        } else {
            format!("spotify:artist:{id}")
        };
        if let Ok(gql) = self
            .gql_post(
                "queryArtistOverview",
                HASH_ARTIST_OVERVIEW,
                json!({
                    "uri": uri,
                    "locale": "",
                    "includePrerelease": false,
                }),
            )
            .await
        {
            let ar = &gql["data"]["artistUnion"];
            if ar["__typename"].as_str() == Some("Artist") {
                if let Some(mut summary) = parse_gql_artist_data(ar) {
                    if let Some(listeners) = ar["stats"]["monthlyListeners"].as_u64() {
                        summary.subtitle = Some(format!("{listeners} oyentes mensuales"));
                    }
                    let top_tracks: Vec<Track> = ar["discography"]["topTracks"]["items"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter_map(|it| parse_gql_track_data(&it["track"]))
                        .collect();
                    let albums: Vec<AlbumSummary> = ar["discography"]["albums"]["items"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .flat_map(|it| {
                            it["releases"]["items"]
                                .as_array()
                                .into_iter()
                                .flatten()
                        })
                        .filter_map(|rel| {
                            let mut d = rel.clone();
                            if d["__typename"].is_null() {
                                d["__typename"] = json!("Album");
                            }
                            parse_gql_album_data(&d)
                        })
                        .collect();
                    return Ok(ArtistDetail {
                        summary,
                        top_tracks,
                        albums,
                    });
                }
            }
        }

        let artist_json = self.api_get(&format!("/artists/{id}"), &[]).await?;
        let summary = parse_artist_summary(&artist_json)
            .ok_or_else(|| "Artista inválido".to_string())?;
        let top = self
            .api_get(&format!("/artists/{id}/top-tracks"), &[("market", "from_token")])
            .await
            .ok()
            .map(|d| {
                d["tracks"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(parse_track)
                    .collect()
            })
            .unwrap_or_default();
        let albums = self
            .api_get(
                &format!("/artists/{id}/albums"),
                &[("include_groups", "album,single"), ("limit", "20")],
            )
            .await
            .ok()
            .map(|d| {
                d["items"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(parse_album_summary)
                    .collect()
            })
            .unwrap_or_default();

        Ok(ArtistDetail {
            summary,
            top_tracks: top,
            albums,
        })
    }

    pub async fn search(&self, query: &str) -> Result<SearchResult, String> {
        if let Ok(gql) = self
            .gql_post(
                "searchDesktop",
                HASH_SEARCH_DESKTOP,
                json!({
                    "searchTerm": query,
                    "offset": 0,
                    "limit": 15,
                    "numberOfTopResults": 5,
                    "includeAudiobooks": false,
                    "includeArtistHasConcertsField": false,
                    "includePreReleases": false,
                    "includeLocalConcertsField": false,
                    "includeAuthors": false,
                }),
            )
            .await
        {
            let sv2 = &gql["data"]["searchV2"];
            if !sv2.is_null() {
                let mut tracks: Vec<Track> = sv2["tracksV2"]["items"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|it| parse_gql_track_data(&it["item"]["data"]))
                    .collect();
                if tracks.is_empty() {
                    let track_ids: Vec<String> = sv2["tracksV2"]["items"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter_map(|it| {
                            let d = &it["item"]["data"];
                            if d["__typename"].as_str() != Some("Track") {
                                return None;
                            }
                            d["uri"]
                                .as_str()
                                .and_then(|u| u.rsplit(':').next())
                                .map(|s| s.to_string())
                        })
                        .collect();
                    if !track_ids.is_empty() {
                        tracks = self
                            .fetch_tracks_by_ids(&track_ids)
                            .await
                            .unwrap_or_default();
                    }
                }
                let albums = sv2["albumsV2"]["items"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|it| parse_gql_album_data(&it["data"]))
                    .collect();
                let artists = sv2["artists"]["items"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|it| parse_gql_artist_data(&it["data"]))
                    .collect();
                let playlists = sv2["playlists"]["items"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|it| parse_gql_playlist_data(it["data"]["uri"].as_str().unwrap_or_default(), &it["data"]))
                    .collect();

                return Ok(SearchResult {
                    provider: MetadataProviderId::Spotify,
                    tracks,
                    albums,
                    artists,
                    playlists,
                });
            }
        }

        let data = self
            .api_get(
                "/search",
                &[
                    ("q", query),
                    ("type", "track,album,artist,playlist"),
                    ("limit", "15"),
                ],
            )
            .await?;

        Ok(SearchResult {
            provider: MetadataProviderId::Spotify,
            tracks: data["tracks"]["items"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(parse_track)
                .collect(),
            albums: data["albums"]["items"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(parse_album_summary)
                .collect(),
            artists: data["artists"]["items"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(parse_artist_summary)
                .collect(),
            playlists: data["playlists"]["items"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(parse_playlist_summary)
                .collect(),
        })
    }
}
