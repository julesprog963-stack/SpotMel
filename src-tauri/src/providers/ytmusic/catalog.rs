use super::parsers::{
    collect_objects_by_key, extract_artist_runs, extract_header_thumb, extract_header_title,
    extract_last_thumb, extract_next_continuation, extract_runs_text, parse_card_shelf_track,
    parse_duration_ms, parse_responsive_album, parse_responsive_artist, parse_responsive_playlist,
    parse_responsive_track, parse_two_row_card, parse_yt_web_video,
};
use super::YtMusicClient;
use crate::models::{
    AlbumDetail, AlbumRef, AlbumSummary, ArtistDetail, ArtistSummary, BrowseCard, BrowseSection,
    MetadataProviderId, PlaylistDetail, PlaylistSummary, SearchResult, Track,
};
use serde_json::{json, Value};
use std::collections::HashSet;

const SONGS_PARAMS: &str = "EgWKAQIIAWoMEAMQBBAJEAoQBRAV";

impl YtMusicClient {
    pub async fn get_user_playlists(&self) -> Result<Vec<PlaylistSummary>, String> {
        let data = self
            .post("browse", json!({ "browseId": "FEmusic_library_playlists" }))
            .await?;

        let mut two_row = Vec::new();
        collect_objects_by_key(&data, "musicTwoRowItemRenderer", &mut two_row);

        let mut out = Vec::new();
        let mut seen = HashSet::new();
        for item in two_row {
            let browse_id = item["navigationEndpoint"]["browseEndpoint"]["browseId"]
                .as_str()
                .unwrap_or_default();
            if browse_id.is_empty() {
                continue;
            }
            if !browse_id.starts_with("VL")
                && browse_id != "FEmusic_liked_videos"
                && browse_id != "LM"
            {
                continue;
            }
            let Some(title) = extract_runs_text(&item["title"]) else {
                continue;
            };
            let clean_id = if browse_id == "FEmusic_liked_videos" || browse_id == "VLLM" {
                "LM".to_string()
            } else {
                browse_id.strip_prefix("VL").unwrap_or(browse_id).to_string()
            };
            if !seen.insert(clean_id.clone()) {
                continue;
            }
            let cover = extract_last_thumb(
                &item["thumbnailRenderer"]["musicThumbnailRenderer"]["thumbnail"]["thumbnails"],
            );
            let subtitle = extract_runs_text(&item["subtitle"]);
            out.push(PlaylistSummary {
                id: clean_id,
                provider: MetadataProviderId::Ytmusic,
                name: title,
                description: subtitle,
                owner: Some("YouTube Music".to_string()),
                cover_url: cover,
                track_count: None,
                is_local: false,
            });
        }

        if !seen.contains("LM") {
            out.insert(
                0,
                PlaylistSummary {
                    id: "LM".to_string(),
                    provider: MetadataProviderId::Ytmusic,
                    name: "Me gusta de YouTube Music".to_string(),
                    description: Some(
                        "Playlist independiente sincronizada desde YouTube Music".to_string(),
                    ),
                    owner: Some("YouTube Music".to_string()),
                    cover_url: None,
                    track_count: None,
                    is_local: false,
                },
            );
        }

        Ok(out)
    }

    pub async fn browse_home(&self) -> Result<Vec<BrowseSection>, String> {
        let data = self
            .post("browse", json!({ "browseId": "FEmusic_home" }))
            .await?;
        let mut sections = Vec::new();
        let mut carousels = Vec::new();
        collect_objects_by_key(&data, "musicCarouselShelfRenderer", &mut carousels);

        for shelf in carousels.into_iter().take(10) {
            let title = extract_runs_text(
                &shelf["header"]["musicCarouselShelfBasicHeaderRenderer"]["title"],
            )
            .unwrap_or_else(|| "Recomendado".to_string());
            let mut cards = Vec::new();
            for item in shelf["contents"].as_array().into_iter().flatten() {
                if let Some(r) = item.get("musicTwoRowItemRenderer") {
                    if let Some(card) = parse_two_row_card(r) {
                        cards.push(card);
                    }
                } else if let Some(r) = item.get("musicResponsiveListItemRenderer") {
                    if let Some(track) = parse_responsive_track(r, None) {
                        cards.push(BrowseCard::Track(track));
                    }
                }
            }
            if !cards.is_empty() {
                sections.push(BrowseSection {
                    title,
                    items: cards,
                });
            }
        }
        Ok(sections)
    }

    pub async fn search(&self, query: &str) -> Result<SearchResult, String> {
        let data = self.post("search", json!({ "query": query })).await?;
        let mut tracks = Vec::new();
        let mut albums = Vec::new();
        let mut artists = Vec::new();
        let mut playlists = Vec::new();

        let mut list_items = Vec::new();
        collect_objects_by_key(&data, "musicResponsiveListItemRenderer", &mut list_items);

        let mut card_shelves = Vec::new();
        collect_objects_by_key(&data, "musicCardShelfRenderer", &mut card_shelves);
        for card in card_shelves {
            if let Some(track) = parse_card_shelf_track(card) {
                if !tracks.iter().any(|existing: &Track| existing.id == track.id) {
                    tracks.push(track);
                }
            }
        }

        for item in list_items {
            let nav = &item["navigationEndpoint"];
            let browse_id = nav["browseEndpoint"]["browseId"]
                .as_str()
                .unwrap_or_default();
            let page_type = nav["browseEndpoint"]["browseEndpointContextSupportedConfigs"]
                ["browseEndpointContextMusicConfig"]["pageType"]
                .as_str()
                .unwrap_or_default();

            if item["overlay"].is_object() || nav["watchEndpoint"]["videoId"].is_string() {
                if let Some(track) = parse_responsive_track(item, None) {
                    if !tracks.iter().any(|existing| existing.id == track.id) {
                        tracks.push(track);
                    }
                }
            } else if page_type == "MUSIC_PAGE_TYPE_ALBUM" || browse_id.starts_with("MPREb_") {
                if let Some(album) = parse_responsive_album(item, browse_id) {
                    albums.push(album);
                }
            } else if page_type == "MUSIC_PAGE_TYPE_ARTIST" || browse_id.starts_with("UC") {
                if let Some(artist) = parse_responsive_artist(item, browse_id) {
                    artists.push(artist);
                }
            } else if page_type == "MUSIC_PAGE_TYPE_PLAYLIST" || browse_id.starts_with("VL") {
                if let Some(pl) = parse_responsive_playlist(item, browse_id) {
                    playlists.push(pl);
                }
            }
        }

        // Also run songs-filtered search if top search didn't yield enough tracks
        if tracks.len() < 5 {
            if let Ok(song_list) = self.search_songs(query).await {
                for t in song_list {
                    if !tracks.iter().any(|existing| existing.id == t.id) {
                        tracks.push(t);
                    }
                }
            }
        }

        Ok(SearchResult {
            provider: MetadataProviderId::Ytmusic,
            tracks,
            albums,
            artists,
            playlists,
        })
    }

    pub async fn search_songs(&self, query: &str) -> Result<Vec<Track>, String> {
        self.search_songs_with_locale(query, "MX", "es").await
    }

    pub async fn search_songs_with_locale(
        &self,
        query: &str,
        gl: &str,
        hl: &str,
    ) -> Result<Vec<Track>, String> {
        let data = self
            .post_with_locale(
                "search",
                json!({
                    "query": query,
                    "params": SONGS_PARAMS
                }),
                gl,
                hl,
            )
            .await?;
        let mut items = Vec::new();
        collect_objects_by_key(&data, "musicResponsiveListItemRenderer", &mut items);
        Ok(items
            .iter()
            .filter_map(|r| parse_responsive_track(r, None))
            .collect())
    }

    /// Fallback search against regular YouTube WEB innertube (no user cookies)
    /// when YouTube Music WEB_REMIX fails to surface a matching studio track.
    pub async fn search_youtube_web(&self, query: &str) -> Result<Vec<Track>, String> {
        let body = json!({
            "query": query,
            "context": {
                "client": {
                    "clientName": "WEB",
                    "clientVersion": "2.20250101.00.00",
                    "hl": "es",
                    "gl": "MX"
                }
            }
        });
        let resp = self
            .http
            .post("https://www.youtube.com/youtubei/v1/search?prettyPrint=false")
            .header(
                "User-Agent",
                "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36",
            )
            .header("Origin", "https://www.youtube.com")
            .header("Referer", "https://www.youtube.com/")
            .json(&body)
            .send()
            .await
            .map_err(|e| format!("Error conectando con YouTube Web: {e}"))?;
        if !resp.status().is_success() {
            return Err(format!("YouTube Web ({})", resp.status()));
        }
        let data = resp.json::<Value>().await.map_err(|e| e.to_string())?;
        let mut items = Vec::new();
        collect_objects_by_key(&data, "videoRenderer", &mut items);
        Ok(items.iter().filter_map(|v| parse_yt_web_video(v)).collect())
    }

    pub async fn get_playlist(&self, raw_id: &str) -> Result<PlaylistDetail, String> {
        let clean_raw = raw_id.trim();
        let browse_id =
            if clean_raw == "LM" || clean_raw == "VLLM" || clean_raw == "FEmusic_liked_videos" {
                "VLLM".to_string()
            } else if clean_raw.starts_with("VL") {
                clean_raw.to_string()
            } else {
                format!("VL{clean_raw}")
            };
        let mut data = self
            .post("browse", json!({ "browseId": browse_id }))
            .await?;

        let fallback_title = if clean_raw == "LM" || clean_raw == "VLLM" {
            "Me gusta de YouTube Music"
        } else {
            "Playlist YouTube Music"
        };
        let title = extract_header_title(&data).unwrap_or_else(|| fallback_title.to_string());
        let cover = extract_header_thumb(&data);

        let mut tracks = Vec::new();
        let mut seen_ids = HashSet::new();
        for _page in 0..10 {
            let mut list_items = Vec::new();
            collect_objects_by_key(&data, "musicResponsiveListItemRenderer", &mut list_items);
            for item in list_items {
                if let Some(track) = parse_responsive_track(item, None) {
                    if seen_ids.insert(track.id.clone()) {
                        tracks.push(track);
                    }
                }
            }
            let Some(next_token) = extract_next_continuation(&data) else {
                break;
            };
            let Ok(next_data) = self
                .post("browse", json!({ "continuation": next_token }))
                .await
            else {
                break;
            };
            data = next_data;
        }

        Ok(PlaylistDetail {
            summary: PlaylistSummary {
                id: clean_raw.to_string(),
                provider: MetadataProviderId::Ytmusic,
                name: title,
                description: None,
                owner: Some("YouTube Music".to_string()),
                cover_url: cover.or_else(|| tracks.first().and_then(|t| t.cover_url.clone())),
                track_count: Some(tracks.len() as u32),
                is_local: false,
            },
            tracks,
        })
    }

    pub async fn get_album(&self, browse_id: &str) -> Result<AlbumDetail, String> {
        let data = self
            .post("browse", json!({ "browseId": browse_id }))
            .await?;
        let title = extract_header_title(&data).unwrap_or_else(|| "Álbum".to_string());
        let cover = extract_header_thumb(&data);

        let album_ref = AlbumRef {
            id: browse_id.to_string(),
            name: title.clone(),
            cover_url: cover.clone(),
        };

        let mut list_items = Vec::new();
        collect_objects_by_key(&data, "musicResponsiveListItemRenderer", &mut list_items);
        let tracks: Vec<Track> = list_items
            .iter()
            .filter_map(|r| parse_responsive_track(r, Some(&album_ref)))
            .collect();

        let artists = tracks
            .first()
            .map(|t| t.artists.clone())
            .unwrap_or_default();

        Ok(AlbumDetail {
            summary: AlbumSummary {
                id: browse_id.to_string(),
                provider: MetadataProviderId::Ytmusic,
                title,
                artists,
                cover_url: cover,
                release_date: None,
            },
            tracks,
        })
    }

    pub async fn get_artist(&self, browse_id_or_name: &str) -> Result<ArtistDetail, String> {
        let needle = browse_id_or_name.trim();
        if needle.is_empty() {
            return Err("Artista vacío".to_string());
        }

        if needle.starts_with("UC") {
            if let Ok(data) = self.post("browse", json!({ "browseId": needle })).await {
                let name = extract_header_title(&data).unwrap_or_else(|| "Artista".to_string());
                let cover = extract_header_thumb(&data);

                let mut list_items = Vec::new();
                collect_objects_by_key(&data, "musicResponsiveListItemRenderer", &mut list_items);
                let top_tracks: Vec<Track> = list_items
                    .iter()
                    .filter_map(|r| parse_responsive_track(r, None))
                    .take(15)
                    .collect();

                let mut cards = Vec::new();
                collect_objects_by_key(&data, "musicTwoRowItemRenderer", &mut cards);
                let albums: Vec<AlbumSummary> = cards
                    .iter()
                    .filter_map(|r| match parse_two_row_card(r) {
                        Some(BrowseCard::Album(a)) => Some(a),
                        _ => None,
                    })
                    .collect();

                if !top_tracks.is_empty() || !albums.is_empty() {
                    return Ok(ArtistDetail {
                        summary: ArtistSummary {
                            id: needle.to_string(),
                            provider: MetadataProviderId::Ytmusic,
                            name,
                            cover_url: cover,
                            subtitle: Some("YouTube Music".to_string()),
                        },
                        top_tracks,
                        albums,
                    });
                }
            }
        }

        // Resolve by name / fallback search (works for artists without UC browseId or Spotify IDs)
        let search_res = self.search(needle).await?;
        let needle_lower = needle.to_lowercase();
        let matched_artist = search_res
            .artists
            .iter()
            .find(|a| a.name.trim().eq_ignore_ascii_case(needle))
            .or_else(|| {
                search_res
                    .artists
                    .iter()
                    .find(|a| a.name.to_lowercase().contains(&needle_lower))
            })
            .or_else(|| search_res.artists.first())
            .cloned();

        if let Some(ref ar) = matched_artist {
            if ar.id.starts_with("UC") && ar.id != needle {
                if let Ok(mut detail) = Box::pin(self.get_artist(&ar.id)).await {
                    if detail.summary.cover_url.is_none() {
                        detail.summary.cover_url = ar.cover_url.clone();
                    }
                    if detail.summary.name == "Artista" && !ar.name.trim().is_empty() {
                        detail.summary.name = ar.name.clone();
                    }
                    return Ok(detail);
                }
            }
        }

        let mut top_tracks = search_res.tracks;
        if top_tracks.is_empty() {
            if let Ok(songs) = self.search_songs(needle).await {
                top_tracks = songs;
            }
        }
        if top_tracks.is_empty() && search_res.albums.is_empty() && matched_artist.is_none() {
            return Err(format!(
                "No se encontró el artista «{needle}» en YouTube Music."
            ));
        }

        let summary = match matched_artist {
            Some(mut ar) => {
                if ar.cover_url.is_none() {
                    ar.cover_url = top_tracks.first().and_then(|t| t.cover_url.clone());
                }
                if ar.subtitle.is_none() {
                    ar.subtitle = Some("YouTube Music".to_string());
                }
                ar
            }
            None => ArtistSummary {
                id: needle.to_string(),
                provider: MetadataProviderId::Ytmusic,
                name: needle.to_string(),
                cover_url: top_tracks.first().and_then(|t| t.cover_url.clone()),
                subtitle: Some("YouTube Music".to_string()),
            },
        };

        Ok(ArtistDetail {
            summary,
            top_tracks: top_tracks.into_iter().take(15).collect(),
            albums: search_res.albums,
        })
    }

    pub async fn get_up_next_radio(&self, video_id: &str) -> Result<Vec<Track>, String> {
        let playlist_id = format!("RDAMVM{video_id}");
        let data = self
            .post(
                "next",
                json!({
                    "videoId": video_id,
                    "playlistId": playlist_id,
                    "isAudioOnly": true
                }),
            )
            .await?;

        let mut panel_items = Vec::new();
        collect_objects_by_key(&data, "playlistPanelVideoRenderer", &mut panel_items);
        let mut tracks = Vec::new();
        for item in panel_items {
            let vid = item["videoId"].as_str().unwrap_or_default();
            if vid.is_empty() || vid == video_id {
                continue;
            }
            let title = extract_runs_text(&item["title"]).unwrap_or_default();
            if title.is_empty() {
                continue;
            }
            let artists = extract_artist_runs(&item["longBylineText"]);
            let duration_ms = extract_runs_text(&item["lengthText"])
                .and_then(|s| parse_duration_ms(&s))
                .unwrap_or(0);
            let cover = extract_last_thumb(&item["thumbnail"]["thumbnails"]);
            tracks.push(Track {
                id: vid.to_string(),
                provider: MetadataProviderId::Ytmusic,
                title,
                artists,
                album: None,
                duration_ms,
                cover_url: cover,
                isrc: None,
                explicit: false,
                external_uri: Some(format!("https://music.youtube.com/watch?v={vid}")),
                local_path: None,
                local_folder: None,
                yt_video_id: Some(vid.to_string()),
            });
        }
        Ok(tracks)
    }
}
