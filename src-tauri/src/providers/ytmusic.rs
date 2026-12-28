use crate::db::Database;
use crate::models::{
    AlbumDetail, AlbumRef, AlbumSummary, ArtistDetail, ArtistRef, ArtistSummary, BrowseCard,
    BrowseSection, MetadataProviderId, PlaylistDetail, PlaylistSummary, SearchResult, Track,
};
use reqwest::Client;
use serde_json::{json, Value};
use std::collections::HashSet;
use std::time::{SystemTime, UNIX_EPOCH};

const YTM_INNERTUBE: &str = "https://music.youtube.com/youtubei/v1";
const YTM_CLIENT_NAME: &str = "WEB_REMIX";
const YTM_CLIENT_VERSION: &str = "1.20250101.01.00";
const SONGS_PARAMS: &str = "EgWKAQIIAWoMEAMQBBAJEAoQBRAV";

fn sha1_hex(data: &[u8]) -> String {
    let mut msg = data.to_vec();
    let bit_len = (data.len() as u64).wrapping_mul(8);
    msg.push(0x80);
    while (msg.len() % 64) != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_be_bytes());

    let mut h0: u32 = 0x6745_2301;
    let mut h1: u32 = 0xEFCD_AB89;
    let mut h2: u32 = 0x98BA_DCFE;
    let mut h3: u32 = 0x1032_5476;
    let mut h4: u32 = 0xC3D2_E1F0;

    for chunk in msg.chunks_exact(64) {
        let mut w = [0u32; 80];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([
                chunk[i * 4],
                chunk[i * 4 + 1],
                chunk[i * 4 + 2],
                chunk[i * 4 + 3],
            ]);
        }
        for i in 16..80 {
            w[i] = (w[i - 3] ^ w[i - 8] ^ w[i - 14] ^ w[i - 16]).rotate_left(1);
        }

        let (mut a, mut b, mut c, mut d, mut e) = (h0, h1, h2, h3, h4);
        for (i, &wi) in w.iter().enumerate() {
            let (f, k) = match i {
                0..=19 => ((b & c) | ((!b) & d), 0x5A82_7999),
                20..=39 => (b ^ c ^ d, 0x6ED9_EBA1),
                40..=59 => ((b & c) | (b & d) | (c & d), 0x8F1B_BCDC),
                _ => (b ^ c ^ d, 0xCA62_C1D6),
            };
            let temp = a
                .rotate_left(5)
                .wrapping_add(f)
                .wrapping_add(e)
                .wrapping_add(k)
                .wrapping_add(wi);
            e = d;
            d = c;
            c = b.rotate_left(30);
            b = a;
            a = temp;
        }
        h0 = h0.wrapping_add(a);
        h1 = h1.wrapping_add(b);
        h2 = h2.wrapping_add(c);
        h3 = h3.wrapping_add(d);
        h4 = h4.wrapping_add(e);
    }

    format!("{h0:08x}{h1:08x}{h2:08x}{h3:08x}{h4:08x}")
}

pub fn extract_sapisid(raw_cookie: &str) -> Option<String> {
    let mut fallback: Option<String> = None;
    for part in raw_cookie.split(';') {
        let Some((name, val)) = part.trim().split_once('=') else {
            continue;
        };
        let k = name.trim();
        let v = val.trim().trim_matches('"');
        if v.is_empty() {
            continue;
        }
        if k == "SAPISID" || k == "__Secure-3PAPISID" {
            return Some(v.to_string());
        }
        if k == "__Secure-1PAPISID" && fallback.is_none() {
            fallback = Some(v.to_string());
        }
    }
    fallback
}

pub fn build_sapisidhash(sapisid: &str, ts_secs: u64) -> String {
    let input = format!("{ts_secs} {sapisid} https://music.youtube.com");
    format!("SAPISIDHASH {ts_secs}_{}", sha1_hex(input.as_bytes()))
}

#[derive(Clone)]
pub struct YtMusicClient {
    db: Database,
    http: Client,
}

impl YtMusicClient {
    pub fn new(db: Database, http: Client) -> Self {
        Self { db, http }
    }

    async fn post(&self, endpoint: &str, payload: Value) -> Result<Value, String> {
        self.post_with_locale(endpoint, payload, "MX", "es").await
    }

    async fn post_with_locale(
        &self,
        endpoint: &str,
        payload: Value,
        gl: &str,
        hl: &str,
    ) -> Result<Value, String> {
        let mut body = match payload {
            Value::Object(m) => m,
            _ => serde_json::Map::new(),
        };
        body.insert(
            "context".to_string(),
            json!({
                "client": {
                    "clientName": YTM_CLIENT_NAME,
                    "clientVersion": YTM_CLIENT_VERSION,
                    "hl": hl,
                    "gl": gl
                }
            }),
        );

        let mut req = self
            .http
            .post(format!("{YTM_INNERTUBE}/{endpoint}?prettyPrint=false"))
            .header(
                "User-Agent",
                "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36",
            )
            .header("Origin", "https://music.youtube.com")
            .header("Referer", "https://music.youtube.com/");

        if let (Some(cookie), Some(sapisid)) = (
            self.db
                .get_setting("ytmusic_cookie")
                .filter(|s| !s.trim().is_empty()),
            self.db
                .get_setting("ytmusic_sapisid")
                .filter(|s| !s.trim().is_empty()),
        ) {
            let ts = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_secs())
                .unwrap_or(0);
            req = req
                .header("Cookie", cookie)
                .header("Authorization", build_sapisidhash(&sapisid, ts))
                .header("X-Origin", "https://music.youtube.com")
                .header("X-Goog-AuthUser", "0");
        }

        let resp = req
            .json(&Value::Object(body))
            .send()
            .await
            .map_err(|e| format!("Error conectando con YouTube Music: {e}"))?;

        if !resp.status().is_success() {
            let status = resp.status();
            let txt = resp.text().await.unwrap_or_default();
            return Err(format!("YouTube Music ({status}): {txt}"));
        }
        resp.json::<Value>().await.map_err(|e| e.to_string())
    }

    pub async fn verify_session(&self) -> Result<(String, Option<String>), String> {
        if let Ok(menu) = self.post("account/account_menu", json!({})).await {
            let mut headers = Vec::new();
            collect_objects_by_key(&menu, "activeAccountHeaderRenderer", &mut headers);
            if let Some(hdr) = headers.first() {
                let name = extract_runs_text(&hdr["accountName"])
                    .unwrap_or_else(|| "YouTube Music".to_string());
                let avatar = extract_last_thumb(&hdr["accountPhoto"]["thumbnails"]);
                return Ok((name, avatar));
            }
        }

        let lib = self
            .post("browse", json!({ "browseId": "FEmusic_library_playlists" }))
            .await
            .map_err(|_| "Cookies de YouTube Music inválidas o expiradas.".to_string())?;
        let mut grid_items = Vec::new();
        collect_objects_by_key(&lib, "musicTwoRowItemRenderer", &mut grid_items);
        let mut shelves = Vec::new();
        collect_objects_by_key(&lib, "gridRenderer", &mut shelves);
        if !grid_items.is_empty() || !shelves.is_empty() {
            return Ok(("YouTube Music".to_string(), None));
        }
        Err("Cookies de YouTube Music inválidas o expiradas.".to_string())
    }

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
            if !browse_id.starts_with("VL") && browse_id != "FEmusic_liked_videos" && browse_id != "LM" {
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
                    description: Some("Playlist independiente sincronizada desde YouTube Music".to_string()),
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
            let title = extract_runs_text(&shelf["header"]["musicCarouselShelfBasicHeaderRenderer"]["title"])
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
                sections.push(BrowseSection { title, items: cards });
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
            let browse_id = nav["browseEndpoint"]["browseId"].as_str().unwrap_or_default();
            let page_type = nav["browseEndpoint"]["browseEndpointContextSupportedConfigs"]
                ["browseEndpointContextMusicConfig"]["pageType"]
                .as_str()
                .unwrap_or_default();

            if item["overlay"].is_object() || nav["watchEndpoint"]["videoId"].is_string() {
                if let Some(track) = parse_responsive_track(&item, None) {
                    if !tracks.iter().any(|existing| existing.id == track.id) {
                        tracks.push(track);
                    }
                }
            } else if page_type == "MUSIC_PAGE_TYPE_ALBUM" || browse_id.starts_with("MPREb_") {
                if let Some(album) = parse_responsive_album(&item, browse_id) {
                    albums.push(album);
                }
            } else if page_type == "MUSIC_PAGE_TYPE_ARTIST" || browse_id.starts_with("UC") {
                if let Some(artist) = parse_responsive_artist(&item, browse_id) {
                    artists.push(artist);
                }
            } else if page_type == "MUSIC_PAGE_TYPE_PLAYLIST" || browse_id.starts_with("VL") {
                if let Some(pl) = parse_responsive_playlist(&item, browse_id) {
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
        let browse_id = if clean_raw == "LM" || clean_raw == "VLLM" || clean_raw == "FEmusic_liked_videos" {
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
            return Err(format!("No se encontró el artista «{needle}» en YouTube Music."));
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

fn collect_objects_by_key<'a>(val: &'a Value, target_key: &str, out: &mut Vec<&'a Value>) {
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

fn extract_runs_text(val: &Value) -> Option<String> {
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

fn extract_last_thumb(thumbs: &Value) -> Option<String> {
    thumbs
        .as_array()
        .and_then(|arr| arr.last())
        .and_then(|t| t["url"].as_str())
        .map(|s| s.to_string())
}

fn extract_header_title(data: &Value) -> Option<String> {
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

fn extract_header_thumb(data: &Value) -> Option<String> {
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

fn extract_artist_runs(val: &Value) -> Vec<ArtistRef> {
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
            if parse_duration_ms(text).is_some() || text.contains("vistas") || text.contains("views") {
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

fn parse_duration_ms(text: &str) -> Option<u64> {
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

fn parse_yt_web_video(item: &Value) -> Option<Track> {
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

fn parse_card_shelf_track(card: &Value) -> Option<Track> {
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

fn parse_responsive_track(item: &Value, default_album: Option<&AlbumRef>) -> Option<Track> {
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
            .any(|b| b["musicInlineBadgeRenderer"]["icon"]["iconType"].as_str() == Some("MUSIC_EXPLICIT_BADGE")),
        external_uri: Some(format!("https://music.youtube.com/watch?v={video_id}")),
        local_path: None,
        local_folder: None,
        yt_video_id: Some(video_id),
    })
}

fn parse_responsive_album(item: &Value, browse_id: &str) -> Option<AlbumSummary> {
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

fn parse_responsive_artist(item: &Value, browse_id: &str) -> Option<ArtistSummary> {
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

fn parse_responsive_playlist(item: &Value, browse_id: &str) -> Option<PlaylistSummary> {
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

fn parse_two_row_card(item: &Value) -> Option<BrowseCard> {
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

fn extract_next_continuation(data: &Value) -> Option<String> {
    let mut conts = Vec::new();
    collect_objects_by_key(data, "nextContinuationData", &mut conts);
    for c in conts {
        if let Some(tok) = c["continuation"].as_str().filter(|s| !s.is_empty()) {
            return Some(tok.to_string());
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sha1_matches_rfc3174_test_vector() {
        assert_eq!(
            sha1_hex(b"abc"),
            "a9993e364706816aba3e25717850c26c9cd0d89d"
        );
    }

    #[test]
    fn extract_sapisid_finds_secure_or_plain_cookie() {
        let header = "PREF=f4=4000000; __Secure-1PAPISID=fallback123; SAPISID=abc_123/xyz; SID=999";
        assert_eq!(extract_sapisid(header).as_deref(), Some("abc_123/xyz"));
        assert_eq!(
            extract_sapisid("__Secure-3PAPISID=sec3p; OTHER=1").as_deref(),
            Some("sec3p")
        );
        assert_eq!(
            extract_sapisid("__Secure-1PAPISID=sec1p; OTHER=1").as_deref(),
            Some("sec1p")
        );
        assert!(extract_sapisid("SID=only_sid").is_none());
    }

    #[test]
    fn build_sapisidhash_formats_expected_header() {
        let hdr = build_sapisidhash("test_sid", 1_700_000_000);
        let expected = format!(
            "SAPISIDHASH 1700000000_{}",
            sha1_hex(b"1700000000 test_sid https://music.youtube.com")
        );
        assert_eq!(hdr, expected);
    }

    #[test]
    fn parse_yt_web_video_extracts_id_title_owner_duration_and_thumb() {
        let sample = json!({
            "videoId": "xFrGuyw1V8s",
            "title": { "runs": [{ "text": "ABBA - Dancing Queen (Official Music Video)" }] },
            "ownerText": {
                "runs": [{
                    "text": "ABBA",
                    "navigationEndpoint": { "browseEndpoint": { "browseId": "UCuubAXN9AYgtcmSrD0frggQ" } }
                }]
            },
            "lengthText": { "simpleText": "3:53" },
            "thumbnail": { "thumbnails": [{ "url": "https://i.ytimg.com/vi/xFrGuyw1V8s/hqdefault.jpg" }] }
        });
        let track = parse_yt_web_video(&sample).expect("parse videoRenderer");
        assert_eq!(track.id, "xFrGuyw1V8s");
        assert_eq!(track.title, "ABBA - Dancing Queen (Official Music Video)");
        assert_eq!(track.artists.len(), 1);
        assert_eq!(track.artists[0].name, "ABBA");
        assert_eq!(track.duration_ms, 233_000);
        assert_eq!(track.cover_url.as_deref(), Some("https://i.ytimg.com/vi/xFrGuyw1V8s/hqdefault.jpg"));
    }
}
