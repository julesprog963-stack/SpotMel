use super::parsers::{
    first_image, parse_album_summary, parse_gql_browse_card, parse_gql_library_album,
    parse_gql_library_playlist, parse_gql_library_track, parse_playlist_summary, parse_track,
};
use super::{
    SpotifyClient, HASH_ADD_TO_PLAYLIST, HASH_FETCH_LIBRARY_TRACKS, HASH_HOME, HASH_LIBRARY_V3,
    HASH_MUTATE_LIBRARY, HASH_PROFILE_ATTRIBUTES,
};
use crate::db::unix_now;
use crate::models::{
    AlbumSummary, BrowseCard, BrowseSection, MetadataProviderId, PlaylistDetail, PlaylistSummary,
    SpotifyUserProfile, Track,
};
use serde_json::{json, Value};

impl SpotifyClient {
    pub async fn get_profile(&self) -> Result<SpotifyUserProfile, String> {
        let mut id = String::new();
        let mut display_name = String::new();
        let mut image_url: Option<String> = None;

        if let Ok(gql) = self
            .gql_post("profileAttributes", HASH_PROFILE_ATTRIBUTES, json!({}))
            .await
        {
            let prof = &gql["data"]["me"]["profile"];
            if !prof.is_null() {
                if let Some(u) = prof["username"].as_str() {
                    id = u.to_string();
                }
                if let Some(n) = prof["name"].as_str().filter(|s| !s.trim().is_empty()) {
                    display_name = n.to_string();
                }
                image_url = prof["avatar"]["sources"]
                    .as_array()
                    .and_then(|arr| arr.last().or_else(|| arr.first()))
                    .and_then(|o| o["url"].as_str())
                    .map(|s| s.to_string());
            }
        }

        if display_name.is_empty() || image_url.is_none() {
            if let Ok(data) = self.api_get("/me", &[]).await {
                if id.is_empty() {
                    id = data["id"].as_str().unwrap_or_default().to_string();
                }
                if display_name.is_empty() {
                    display_name = data["display_name"]
                        .as_str()
                        .or_else(|| data["id"].as_str())
                        .unwrap_or("Usuario Spotify")
                        .to_string();
                }
                if image_url.is_none() {
                    image_url = first_image(&data["images"]);
                }
            }
        }

        if display_name.is_empty() {
            display_name = "Usuario Spotify".to_string();
        }
        let _ = self.db.set_setting("spotify_user_name", &display_name);
        if self
            .db
            .get_setting("local_user_name")
            .map(|s| s.trim().is_empty())
            .unwrap_or(true)
            && display_name != "Usuario Spotify"
        {
            let _ = self.db.set_setting("local_user_name", &display_name);
            let _ = self
                .db
                .set_setting("local_profile_updated_at", &unix_now().to_string());
        }
        if let Some(ref img) = image_url {
            let _ = self.db.set_setting("spotify_user_image", img);
            if self
                .db
                .get_setting("local_user_avatar")
                .map(|s| s.trim().is_empty())
                .unwrap_or(true)
            {
                let _ = self.db.set_setting("local_user_avatar", img);
                let _ = self
                    .db
                    .set_setting("local_profile_updated_at", &unix_now().to_string());
            }
        }
        Ok(SpotifyUserProfile {
            id,
            display_name,
            image_url,
        })
    }

    pub async fn get_browse_home(&self) -> Result<Vec<BrowseSection>, String> {
        let missing_avatar = self
            .db
            .get_setting("spotify_user_image")
            .filter(|s| !s.trim().is_empty())
            .is_none();
        let missing_name = self
            .db
            .get_setting("spotify_user_name")
            .filter(|s| !s.trim().is_empty() && s.trim() != "SpotMel")
            .is_none();
        if missing_avatar || missing_name {
            let _ = self.get_profile().await;
        }
        let mut sections = Vec::new();

        if let Ok(playlists) = self.get_user_playlists().await {
            if !playlists.is_empty() {
                sections.push(BrowseSection {
                    title: "Tus playlists".to_string(),
                    items: playlists.into_iter().take(12).map(BrowseCard::Playlist).collect(),
                });
            }
        }

        if let Ok(gql_home) = self
            .gql_post(
                "home",
                HASH_HOME,
                json!({
                    "timeZone": "America/Mexico_City",
                    "sp_t": "",
                    "facet": "",
                    "sectionItemsLimit": 15,
                }),
            )
            .await
        {
            if let Some(gql_sections) = gql_home["data"]["home"]["sectionContainer"]["sections"]["items"].as_array() {
                for sec in gql_sections {
                    if sec["data"]["__typename"].as_str() != Some("HomeGenericSectionData") {
                        continue;
                    }
                    let title = sec["data"]["title"]["transformedLabel"]
                        .as_str()
                        .unwrap_or_default()
                        .trim()
                        .to_string();
                    if title.is_empty() {
                        continue;
                    }
                    let items: Vec<BrowseCard> = sec["sectionItems"]["items"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter_map(parse_gql_browse_card)
                        .collect();
                    if !items.is_empty() {
                        sections.push(BrowseSection { title, items });
                    }
                }
            }
        }

        if let Ok(albums) = self.get_saved_albums().await {
            if !albums.is_empty() {
                sections.push(BrowseSection {
                    title: "Álbumes guardados".to_string(),
                    items: albums.into_iter().take(12).map(BrowseCard::Album).collect(),
                });
            }
        }

        if sections.is_empty() {
            if let Ok(recent) = self
                .api_get("/me/player/recently-played", &[("limit", "12")])
                .await
            {
                let mut seen = std::collections::HashSet::new();
                let items: Vec<BrowseCard> = recent["items"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|it| parse_track(&it["track"]))
                    .filter(|t| seen.insert(t.id.clone()))
                    .map(BrowseCard::Track)
                    .collect();
                if !items.is_empty() {
                    sections.push(BrowseSection {
                        title: "Escuchado recientemente".to_string(),
                        items,
                    });
                }
            }
        }

        Ok(sections)
    }

    pub async fn get_liked_tracks(&self, limit: u32, offset: u32) -> Result<Vec<Track>, String> {
        if let Ok(gql) = self
            .gql_post(
                "fetchLibraryTracks",
                HASH_FETCH_LIBRARY_TRACKS,
                json!({
                    "offset": offset,
                    "limit": limit,
                }),
            )
            .await
        {
            if let Some(items) = gql["data"]["me"]["library"]["tracks"]["items"].as_array() {
                let inline: Vec<Track> = items
                    .iter()
                    .filter_map(parse_gql_library_track)
                    .collect();
                if !inline.is_empty() || items.is_empty() {
                    return Ok(inline);
                }
                let ids: Vec<String> = items
                    .iter()
                    .filter(|it| it["__typename"].as_str() == Some("UserLibraryTrackResponse"))
                    .filter_map(|it| {
                        it["track"]["_uri"]
                            .as_str()
                            .or_else(|| it["track"]["uri"].as_str())
                            .and_then(|u| u.rsplit(':').next())
                            .filter(|id| !id.is_empty())
                            .map(|id| id.to_string())
                    })
                    .take(50)
                    .collect();
                if !ids.is_empty() {
                    let fetched = self.fetch_tracks_by_ids(&ids).await?;
                    if !fetched.is_empty() {
                        return Ok(fetched);
                    }
                }
            }
        }

        let data = self
            .api_get(
                "/me/tracks",
                &[
                    ("limit", &limit.min(50).to_string()),
                    ("offset", &offset.to_string()),
                ],
            )
            .await?;
        Ok(data["items"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|it| parse_track(&it["track"]))
            .collect())
    }

    pub async fn get_recently_played(&self, limit: u32) -> Result<Vec<(Track, i64)>, String> {
        let limit_str = limit.clamp(1, 50).to_string();
        let data = self
            .api_get("/me/player/recently-played", &[("limit", &limit_str)])
            .await?;
        let out = data["items"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|it| {
                let track = parse_track(&it["track"])?;
                let played_at = it["played_at"]
                    .as_str()
                    .and_then(crate::db::parse_iso8601_utc_secs)?;
                Some((track, played_at))
            })
            .collect();
        Ok(out)
    }

    pub async fn get_all_liked_tracks(&self) -> Result<Vec<Track>, String> {
        let mut gql_tracks = Vec::new();
        let mut gql_seen = std::collections::HashSet::new();
        let mut offset = 0u32;
        let page_size = 50u32;
        let mut gql_total: u32 = 0;
        let mut gql_complete = false;

        for _ in 0..120 {
            let mut gql_opt: Option<Value> = None;
            for attempt in 0..3 {
                match self
                    .gql_post(
                        "fetchLibraryTracks",
                        HASH_FETCH_LIBRARY_TRACKS,
                        json!({
                            "offset": offset,
                            "limit": page_size,
                        }),
                    )
                    .await
                {
                    Ok(v) => {
                        gql_opt = Some(v);
                        break;
                    }
                    Err(_) if attempt < 2 => {
                        tokio::time::sleep(std::time::Duration::from_millis(300 * (attempt as u64 + 1))).await;
                    }
                    Err(_) => break,
                }
            }
            let Some(gql) = gql_opt else {
                break;
            };
            let Some(items) = gql["data"]["me"]["library"]["tracks"]["items"].as_array() else {
                break;
            };
            let raw_len = items.len() as u32;
            if raw_len == 0 {
                gql_complete = true;
                break;
            }
            let total = gql["data"]["me"]["library"]["tracks"]["totalCount"]
                .as_u64()
                .unwrap_or(0) as u32;
            if total > 0 {
                gql_total = total;
            }

            let mut parsed_slots: Vec<Option<Track>> = Vec::with_capacity(items.len());
            let mut missing_ids: Vec<(usize, String)> = Vec::new();
            for (idx, item) in items.iter().enumerate() {
                if let Some(track) = parse_gql_library_track(item) {
                    parsed_slots.push(Some(track));
                } else {
                    let tid = item["track"]["_uri"]
                        .as_str()
                        .or_else(|| item["track"]["uri"].as_str())
                        .or_else(|| item["track"]["data"]["uri"].as_str())
                        .and_then(|u| u.rsplit(':').next())
                        .filter(|id| !id.is_empty())
                        .map(|id| id.to_string());
                    if let Some(id) = tid {
                        missing_ids.push((idx, id));
                    }
                    parsed_slots.push(None);
                }
            }

            if !missing_ids.is_empty() {
                let ids_only: Vec<String> = missing_ids.iter().map(|(_, id)| id.clone()).collect();
                if let Ok(fetched) = self.fetch_tracks_by_ids(&ids_only).await {
                    let by_id: std::collections::HashMap<String, Track> =
                        fetched.into_iter().map(|t| (t.id.clone(), t)).collect();
                    for (slot_idx, id) in missing_ids {
                        if let Some(tr) = by_id.get(&id) {
                            parsed_slots[slot_idx] = Some(tr.clone());
                        }
                    }
                }
            }

            for t in parsed_slots.into_iter().flatten() {
                if gql_seen.insert(t.id.clone()) {
                    gql_tracks.push(t);
                }
            }

            offset += raw_len;
            if gql_total > 0 && offset >= gql_total {
                gql_complete = true;
                break;
            }
            if gql_total == 0 && raw_len < page_size {
                gql_complete = true;
                break;
            }
        }

        if gql_complete
            && !gql_tracks.is_empty()
            && (gql_total == 0 || gql_tracks.len() + 10 >= gql_total as usize)
        {
            return Ok(gql_tracks);
        }

        // REST API fallback (more authoritative & consistent when GQL omits or truncates)
        let mut rest_all = Vec::new();
        let mut rest_seen = std::collections::HashSet::new();
        let mut rest_offset = 0u32;
        let mut rest_total: u32 = 0;
        let mut rest_complete = false;
        for _ in 0..120 {
            let mut data_opt: Option<Value> = None;
            for attempt in 0..3 {
                match self
                    .api_get(
                        "/me/tracks",
                        &[
                            ("limit", "50"),
                            ("offset", &rest_offset.to_string()),
                        ],
                    )
                    .await
                {
                    Ok(d) => {
                        data_opt = Some(d);
                        break;
                    }
                    Err(_) if attempt < 2 => {
                        tokio::time::sleep(std::time::Duration::from_millis(350 * (attempt as u64 + 1))).await;
                    }
                    Err(_) => break,
                }
            }
            let Some(data) = data_opt else {
                break;
            };
            if let Some(t) = data["total"].as_u64() {
                rest_total = t as u32;
            }
            let items = data["items"].as_array();
            let raw_len = items.map(|a| a.len() as u32).unwrap_or(0);
            if raw_len == 0 {
                rest_complete = true;
                break;
            }
            if let Some(arr) = items {
                for it in arr {
                    if let Some(track) = parse_track(&it["track"]) {
                        if rest_seen.insert(track.id.clone()) {
                            rest_all.push(track);
                        }
                    }
                }
            }
            rest_offset += raw_len;
            if (rest_total > 0 && rest_offset >= rest_total) || raw_len < 50 {
                rest_complete = true;
                break;
            }
        }

        let expected_total = rest_total.max(gql_total);
        let best = if rest_all.len() > gql_tracks.len() {
            rest_all
        } else {
            gql_tracks
        };

        if !gql_complete
            && !rest_complete
            && expected_total > 0
            && best.len() + 20 < expected_total as usize
        {
            return Err(format!(
                "Sincronización incompleta de Me gusta ({}/{}). Se conserva la caché actual.",
                best.len(),
                expected_total
            ));
        }

        if !best.is_empty() || gql_complete || rest_complete {
            return Ok(best);
        }

        self.get_liked_tracks(50, 0).await
    }

    pub async fn set_track_liked(&self, track_id: &str, liked: bool) -> Result<(), String> {
        let clean_id = track_id
            .trim()
            .strip_prefix("spotify:track:")
            .unwrap_or(track_id.trim());
        if clean_id.is_empty() {
            return Err("ID de canción Spotify vacío".to_string());
        }

        let op = if liked {
            "addToLibrary"
        } else {
            "removeFromLibrary"
        };
        let uri = format!("spotify:track:{clean_id}");

        let gql_res = self
            .gql_post(op, HASH_MUTATE_LIBRARY, json!({ "uris": [uri] }))
            .await;
        let gql_ok = match &gql_res {
            Ok(val) => {
                let has_errs = val["errors"]
                    .as_array()
                    .map(|a| !a.is_empty())
                    .unwrap_or(false);
                let has_op_data = !val["data"][op].is_null()
                    || val["data"]
                        .as_object()
                        .map(|m| !m.is_empty())
                        .unwrap_or(false);
                !has_errs && has_op_data
            }
            Err(_) => false,
        };
        if gql_ok {
            return Ok(());
        }

        let method = if liked {
            reqwest::Method::PUT
        } else {
            reqwest::Method::DELETE
        };
        let path_with_query = format!("/me/tracks?ids={clean_id}");
        if self
            .api_json(method, &path_with_query, json!({ "ids": [clean_id] }))
            .await
            .is_ok()
        {
            return Ok(());
        }

        Err(gql_res
            .err()
            .unwrap_or_else(|| "Spotify rechazó actualizar tus Me gusta".to_string()))
    }

    pub async fn resolve_track_for_library(&self, track: &Track) -> Option<Track> {
        if track.provider == MetadataProviderId::Spotify {
            return Some(track.clone());
        }
        let q = format!("{} {}", track.title, track.primary_artist());
        let res = self.search(&q).await.ok()?;
        let target_title = track.title.trim().to_lowercase();
        res.tracks
            .iter()
            .find(|t| t.title.trim().to_lowercase() == target_title)
            .cloned()
            .or_else(|| res.tracks.into_iter().next())
    }

    /// Strict resolver for background Drive -> Spotify sync. Distinguishes transient
    /// network/auth errors (`Err`) from genuine catalog misses (`Ok(None)`) and requires
    /// normalized title + artist agreement so background sync never likes the wrong song.
    pub async fn resolve_track_for_library_checked(
        &self,
        track: &Track,
    ) -> Result<Option<Track>, String> {
        if track.provider == MetadataProviderId::Spotify {
            return Ok(Some(track.clone()));
        }
        let artist = track.primary_artist().trim();
        let title = track.title.trim();
        if title.is_empty() {
            return Ok(None);
        }
        let q = if artist.is_empty() {
            title.to_string()
        } else {
            format!("{title} {artist}")
        };
        let res = self.search(&q).await?;
        let norm_title = |raw: &str| -> String {
            let mut base = String::with_capacity(raw.len());
            let mut depth = 0usize;
            for ch in raw.chars() {
                match ch {
                    '(' | '[' => {
                        depth += 1;
                        base.push(' ');
                    }
                    ')' | ']' => {
                        depth = depth.saturating_sub(1);
                        base.push(' ');
                    }
                    _ if depth == 0 => base.push(ch),
                    _ => {}
                }
            }
            crate::commands::library::strip_accents_lower(&base)
                .chars()
                .map(|c| if c.is_alphanumeric() { c } else { ' ' })
                .collect::<String>()
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ")
        };
        let norm_artist = |raw: &str| -> String {
            crate::commands::library::strip_accents_lower(raw)
                .chars()
                .map(|c| if c.is_alphanumeric() { c } else { ' ' })
                .collect::<String>()
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ")
        };
        let want_title = norm_title(title);
        let want_artist = norm_artist(artist);
        if want_title.is_empty() {
            return Ok(None);
        }
        let matched = res.tracks.into_iter().find(|cand| {
            let got_title = norm_title(&cand.title);
            let title_ok = got_title == want_title
                || (!want_title.is_empty()
                    && (got_title.starts_with(&want_title) || want_title.starts_with(&got_title))
                    && got_title.len().abs_diff(want_title.len()) <= 6);
            if !title_ok {
                return false;
            }
            if want_artist.is_empty() {
                return true;
            }
            let got_artist = norm_artist(cand.primary_artist());
            got_artist == want_artist
                || got_artist.contains(&want_artist)
                || want_artist.contains(&got_artist)
        });
        Ok(matched)
    }

    pub async fn get_user_playlists(&self) -> Result<Vec<PlaylistSummary>, String> {
        if let Ok(gql) = self
            .gql_post(
                "libraryV3",
                HASH_LIBRARY_V3,
                json!({
                    "filters": ["Playlists"],
                    "order": null,
                    "textFilter": "",
                    "features": ["LIKED_SONGS", "YOUR_EPISODES_V2", "PRERELEASES", "EVENTS"],
                    "limit": 200,
                    "offset": 0,
                    "flatten": false,
                    "expandedFolders": [],
                    "folderUri": null,
                    "includeFoldersWhenFlattening": true,
                }),
            )
            .await
        {
            if let Some(items) = gql["data"]["me"]["libraryV3"]["items"].as_array() {
                let parsed: Vec<PlaylistSummary> = items
                    .iter()
                    .filter_map(parse_gql_library_playlist)
                    .collect();
                if !parsed.is_empty() {
                    return Ok(parsed);
                }
            }
        }

        let data = self.api_get("/me/playlists", &[("limit", "50")]).await?;
        Ok(data["items"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(parse_playlist_summary)
            .collect())
    }

    pub async fn get_saved_albums(&self) -> Result<Vec<AlbumSummary>, String> {
        if let Ok(gql) = self
            .gql_post(
                "libraryV3",
                HASH_LIBRARY_V3,
                json!({
                    "filters": ["Albums"],
                    "order": null,
                    "textFilter": "",
                    "features": ["LIKED_SONGS", "YOUR_EPISODES_V2", "PRERELEASES", "EVENTS"],
                    "limit": 100,
                    "offset": 0,
                    "flatten": false,
                    "expandedFolders": [],
                    "folderUri": null,
                    "includeFoldersWhenFlattening": true,
                }),
            )
            .await
        {
            if let Some(items) = gql["data"]["me"]["libraryV3"]["items"].as_array() {
                let parsed: Vec<AlbumSummary> = items
                    .iter()
                    .filter_map(parse_gql_library_album)
                    .collect();
                if !parsed.is_empty() {
                    return Ok(parsed);
                }
            }
        }

        let data = self.api_get("/me/albums", &[("limit", "50")]).await?;
        Ok(data["items"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|it| parse_album_summary(&it["album"]))
            .collect())
    }

    pub async fn create_playlist(
        &self,
        name: &str,
        track_ids: Vec<String>,
    ) -> Result<PlaylistDetail, String> {
        let me = self.get_profile().await?;
        let mut pid = String::new();
        let mut last_err: Option<String> = None;

        // Primary path for Web Player cookie sessions: spclient playlist/v2 avoids Web API v1 429s
        let has_sp_dc = self
            .db
            .get_setting("spotify_sp_dc")
            .filter(|s| !s.trim().is_empty())
            .is_some();
        if has_sp_dc {
            let create_payload = json!({
                "ops": [
                    {
                        "kind": "UPDATE_LIST_ATTRIBUTES",
                        "updateListAttributes": {
                            "newAttributes": {
                                "values": {
                                    "name": name,
                                    "description": "Creada desde SpotMel"
                                }
                            }
                        }
                    }
                ]
            });
            match self
                .spclient_post_json("/playlist/v2/playlist", create_payload)
                .await
            {
                Ok(res) => {
                    if let Some(uri) = res["uri"].as_str().filter(|u| !u.is_empty()) {
                        let created_id = uri.rsplit(':').next().unwrap_or(uri).to_string();
                        if !me.id.trim().is_empty() {
                            let rootlist_payload = json!({
                                "deltas": [
                                    {
                                        "ops": [
                                            {
                                                "kind": "ADD",
                                                "add": {
                                                    "items": [
                                                        {
                                                            "uri": uri,
                                                            "attributes": {
                                                                "timestamp": crate::db::unix_now_ms().to_string()
                                                            }
                                                        }
                                                    ],
                                                    "addFirst": true
                                                }
                                            }
                                        ],
                                        "info": { "source": { "client": "WEBPLAYER" } }
                                    }
                                ]
                            });
                            let rootlist_path = format!(
                                "/playlist/v2/user/{}/rootlist/changes",
                                url::form_urlencoded::byte_serialize(me.id.as_bytes())
                                    .collect::<String>()
                            );
                            if let Err(e) = self.spclient_post_json(&rootlist_path, rootlist_payload).await {
                                eprintln!("SpotMel warning pushing playlist to rootlist: {e}");
                            }
                        }
                        pid = created_id;
                    }
                }
                Err(e) => {
                    last_err = Some(e);
                }
            }
        }

        // Secondary path (OAuth PKCE or fallback): Web API v1 /me/playlists -> /users/{id}/playlists
        if pid.is_empty() {
            let body = json!({
                "name": name,
                "public": false,
                "description": "Creada desde SpotMel"
            });
            let created = match self.api_json(reqwest::Method::POST, "/me/playlists", body.clone()).await {
                Ok(v) => v,
                Err(e1) => {
                    if !me.id.trim().is_empty() {
                        self.api_json(
                            reqwest::Method::POST,
                            &format!("/users/{}/playlists", me.id),
                            body,
                        )
                        .await
                        .map_err(|e2| last_err.clone().unwrap_or_else(|| format!("{e1} | {e2}")))?
                    } else {
                        return Err(last_err.unwrap_or(e1));
                    }
                }
            };
            pid = created["id"]
                .as_str()
                .ok_or_else(|| "No se recibió id de playlist".to_string())?
                .to_string();
        }

        let added_count = track_ids.len() as u32;
        if !track_ids.is_empty() {
            self.add_tracks_to_playlist(&pid, track_ids).await?;
        }

        let detail = match self.get_playlist(&pid).await {
            Ok(d) => d,
            Err(_) => PlaylistDetail {
                summary: PlaylistSummary {
                    id: pid.clone(),
                    provider: MetadataProviderId::Spotify,
                    name: name.to_string(),
                    description: Some("Creada desde SpotMel".to_string()),
                    owner: Some(me.display_name.clone()),
                    cover_url: None,
                    track_count: Some(added_count),
                    is_local: false,
                },
                tracks: vec![],
            },
        };

        // Keep cached Spotify playlist list warm so Biblioteca reflects it right away
        let mut cached: Vec<PlaylistSummary> = self
            .db
            .get_setting("spotify_playlists_cache")
            .and_then(|raw| serde_json::from_str(&raw).ok())
            .unwrap_or_default();
        cached.retain(|p| p.id != detail.summary.id);
        cached.insert(0, detail.summary.clone());
        if let Ok(raw) = serde_json::to_string(&cached) {
            let _ = self.db.set_setting("spotify_playlists_cache", &raw);
        }

        Ok(detail)
    }

    pub async fn add_tracks_to_playlist(
        &self,
        playlist_id: &str,
        track_ids: Vec<String>,
    ) -> Result<(), String> {
        let uris: Vec<String> = track_ids
            .into_iter()
            .filter(|id| !id.trim().is_empty())
            .map(|id| {
                if id.starts_with("spotify:track:") {
                    id
                } else {
                    format!("spotify:track:{id}")
                }
            })
            .collect();
        if uris.is_empty() {
            return Ok(());
        }

        let clean_pid = playlist_id
            .strip_prefix("spotify:playlist:")
            .unwrap_or(playlist_id);
        let playlist_uri = format!("spotify:playlist:{clean_pid}");

        for chunk in uris.chunks(100) {
            let gql_res = self
                .gql_post(
                    "addToPlaylist",
                    HASH_ADD_TO_PLAYLIST,
                    json!({
                        "playlistItemUris": chunk,
                        "playlistUri": playlist_uri,
                        "newPosition": {
                            "moveType": "BOTTOM_OF_PLAYLIST",
                            "fromUid": serde_json::Value::Null,
                        }
                    }),
                )
                .await;
            let gql_ok = gql_res
                .as_ref()
                .map(|v| {
                    v["data"]["addItemsToPlaylist"]["__typename"].as_str()
                        == Some("AddItemsToPlaylistPayload")
                })
                .unwrap_or(false);
            if gql_ok {
                continue;
            }

            // Fallback: spclient playlist changes (ADD) if Web Player cookie is present
            let has_sp_dc = self
                .db
                .get_setting("spotify_sp_dc")
                .filter(|s| !s.trim().is_empty())
                .is_some();
            if has_sp_dc {
                let items: Vec<Value> = chunk
                    .iter()
                    .map(|u| {
                        json!({
                            "uri": u,
                            "attributes": { "timestamp": crate::db::unix_now_ms().to_string() }
                        })
                    })
                    .collect();
                let sp_res = self
                    .spclient_post_json(
                        &format!("/playlist/v2/playlist/{clean_pid}/changes"),
                        json!({
                            "deltas": [{
                                "ops": [{
                                    "kind": "ADD",
                                    "add": { "items": items, "addLast": true }
                                }],
                                "info": { "source": { "client": "WEBPLAYER" } }
                            }],
                            "wantSyncResult": true
                        }),
                    )
                    .await;
                if sp_res.is_ok() {
                    continue;
                }
            }

            // Final fallback: Web API v1 /items -> /tracks
            let payload = json!({ "uris": chunk });
            if self
                .api_json(
                    reqwest::Method::POST,
                    &format!("/playlists/{clean_pid}/items"),
                    payload.clone(),
                )
                .await
                .is_err()
            {
                self.api_json(
                    reqwest::Method::POST,
                    &format!("/playlists/{clean_pid}/tracks"),
                    payload,
                )
                .await
                .map_err(|e| gql_res.err().unwrap_or(e))?;
            }
        }
        Ok(())
    }
}
