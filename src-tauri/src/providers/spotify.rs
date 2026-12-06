use crate::db::{unix_now, Database};
use crate::models::{
    AlbumDetail, AlbumRef, AlbumSummary, ArtistDetail, ArtistRef, ArtistSummary, BrowseCard,
    BrowseSection, MetadataProviderId, PlaylistDetail, PlaylistSummary, SearchResult,
    SpotifyUserProfile, Track,
};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};
use reqwest::{Client, StatusCode};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
#[cfg(not(any(target_os = "android", target_os = "ios")))]
use std::collections::HashMap;
#[cfg(not(any(target_os = "android", target_os = "ios")))]
use tokio::io::{AsyncReadExt, AsyncWriteExt};
#[cfg(not(any(target_os = "android", target_os = "ios")))]
use tokio::net::TcpListener;
use url::Url;

const SPOTIFY_API: &str = "https://api.spotify.com/v1";
const SPOTIFY_AUTH_URL: &str = "https://accounts.spotify.com/authorize";
const SPOTIFY_TOKEN_URL: &str = "https://accounts.spotify.com/api/token";
#[cfg(not(any(target_os = "android", target_os = "ios")))]
const DESKTOP_REDIRECT_URI: &str = "http://127.0.0.1:43891/callback";

#[derive(Clone)]
pub struct SpotifyClient {
    db: Database,
    http: Client,
}

impl SpotifyClient {
    pub fn new(db: Database, http: Client) -> Self {
        Self { db, http }
    }

    pub fn redirect_uri() -> &'static str {
        #[cfg(any(target_os = "android", target_os = "ios"))]
        {
            "spotmel://callback"
        }
        #[cfg(not(any(target_os = "android", target_os = "ios")))]
        {
            DESKTOP_REDIRECT_URI
        }
    }

    pub fn resolve_client_id(&self) -> Result<String, String> {
        let from_db = self
            .db
            .get_setting("spotify_client_id")
            .unwrap_or_default()
            .trim()
            .to_string();
        if !from_db.is_empty() {
            return Ok(from_db);
        }
        if let Some(env_id) = option_env!("SPOTMEL_SPOTIFY_CLIENT_ID") {
            let trimmed = env_id.trim();
            if !trimmed.is_empty() {
                return Ok(trimmed.to_string());
            }
        }
        Err("Configura tu Spotify Client ID en Configuración -> Spotify OAuth.".to_string())
    }

    pub fn build_pkce_session(&self) -> Result<(String, String, String), String> {
        let client_id = self.resolve_client_id()?;

        let mut raw_verifier = [0u8; 48];
        getrandom::getrandom(&mut raw_verifier).map_err(|e| e.to_string())?;
        let verifier = URL_SAFE_NO_PAD.encode(raw_verifier);

        let mut raw_state = [0u8; 16];
        getrandom::getrandom(&mut raw_state).map_err(|e| e.to_string())?;
        let state = URL_SAFE_NO_PAD.encode(raw_state);

        let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()));

        self.db.set_setting("spotify_pkce_verifier", &verifier)?;
        self.db.set_setting("spotify_pkce_state", &state)?;

        let mut url = Url::parse(SPOTIFY_AUTH_URL).map_err(|e| e.to_string())?;
        url.query_pairs_mut()
            .append_pair("client_id", &client_id)
            .append_pair("response_type", "code")
            .append_pair("redirect_uri", Self::redirect_uri())
            .append_pair("code_challenge_method", "S256")
            .append_pair("code_challenge", &challenge)
            .append_pair("state", &state)
            .append_pair(
                "scope",
                "user-read-private user-library-read user-library-modify playlist-read-private playlist-read-collaborative playlist-modify-public playlist-modify-private user-read-recently-played",
            );

        Ok((url.to_string(), verifier, state))
    }

    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    pub async fn wait_for_desktop_callback(&self, expected_state: &str) -> Result<String, String> {
        let listener = TcpListener::bind("127.0.0.1:43891")
            .await
            .map_err(|e| format!("No se pudo abrir el puerto local 43891 para OAuth: {e}"))?;

        let accept_fut = async {
            loop {
                let (mut socket, _) = listener.accept().await.map_err(|e| e.to_string())?;
                let mut buf = [0u8; 4096];
                let n = socket.read(&mut buf).await.map_err(|e| e.to_string())?;
                let req = String::from_utf8_lossy(&buf[..n]);
                let first_line = req.lines().next().unwrap_or("");
                let path = first_line.split_whitespace().nth(1).unwrap_or("/");

                if !path.starts_with("/callback") {
                    let _ = socket
                        .write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\n\r\n")
                        .await;
                    continue;
                }

                let full_url = Url::parse(&format!("http://127.0.0.1:43891{path}"))
                    .map_err(|e| e.to_string())?;
                let params: HashMap<String, String> = full_url.query_pairs().into_owned().collect();

                if let Some(err) = params.get("error") {
                    let body = format!(
                        "<html><body style='font-family:sans-serif;background:#0b0f12;color:#eef4f7;padding:40px'><h2>Error de Spotify: {err}</h2><p>Puedes cerrar esta pestaña.</p></body></html>"
                    );
                    let resp = format!(
                        "HTTP/1.1 400 Bad Request\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                        body.len()
                    );
                    let _ = socket.write_all(resp.as_bytes()).await;
                    return Err(format!("Spotify rechazó el login: {err}"));
                }

                let state = params.get("state").cloned().unwrap_or_default();
                if state != expected_state {
                    return Err("El parámetro state de OAuth no coincide.".to_string());
                }
                let code = params
                    .get("code")
                    .cloned()
                    .ok_or_else(|| "Spotify no devolvió el código de autorización.".to_string())?;

                let body = "<html><body style='font-family:sans-serif;background:#0b0f12;color:#1ed760;padding:40px'><h2>¡Conectado con SpotMel!</h2><p style='color:#eef4f7'>Ya puedes cerrar esta ventana y volver a la app.</p><script>setTimeout(()=>window.close(),1200)</script></body></html>";
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = socket.write_all(resp.as_bytes()).await;
                return Ok(code);
            }
        };

        tokio::time::timeout(std::time::Duration::from_secs(180), accept_fut)
            .await
            .map_err(|_| "Tiempo agotado esperando confirmación de Spotify (3 min).".to_string())?
    }

    pub async fn exchange_code(&self, code: &str) -> Result<SpotifyUserProfile, String> {
        let client_id = self.resolve_client_id()?;
        let verifier = self
            .db
            .get_setting("spotify_pkce_verifier")
            .ok_or_else(|| "Sesión PKCE expirada; vuelve a iniciar login.".to_string())?;

        let resp = self
            .http
            .post(SPOTIFY_TOKEN_URL)
            .form(&[
                ("client_id", client_id.as_str()),
                ("grant_type", "authorization_code"),
                ("code", code),
                ("redirect_uri", Self::redirect_uri()),
                ("code_verifier", verifier.as_str()),
            ])
            .send()
            .await
            .map_err(|e| format!("Error conectando con Spotify OAuth: {e}"))?;

        if !resp.status().is_success() {
            let txt = resp.text().await.unwrap_or_default();
            return Err(format!("Error intercambiando token de Spotify: {txt}"));
        }

        let token_json: Value = resp.json().await.map_err(|e| e.to_string())?;
        self.persist_tokens(&token_json)?;
        let _ = self.db.delete_setting("spotify_pkce_verifier");
        let _ = self.db.delete_setting("spotify_pkce_state");
        self.db.set_setting("metadata_provider", "spotify")?;

        let profile = self.get_profile().await?;
        self.db
            .set_setting("spotify_user_name", &profile.display_name)?;
        Ok(profile)
    }

    pub fn logout(&self) -> Result<(), String> {
        self.db.delete_setting("spotify_access_token")?;
        self.db.delete_setting("spotify_refresh_token")?;
        self.db.delete_setting("spotify_expires_at")?;
        self.db.delete_setting("spotify_user_name")?;
        Ok(())
    }

    fn persist_tokens(&self, json: &Value) -> Result<(), String> {
        let access = json["access_token"]
            .as_str()
            .ok_or_else(|| "Respuesta sin access_token".to_string())?;
        let expires_in = json["expires_in"].as_i64().unwrap_or(3600);
        let expires_at = unix_now() + expires_in - 60;

        self.db.set_setting("spotify_access_token", access)?;
        self.db
            .set_setting("spotify_expires_at", &expires_at.to_string())?;
        if let Some(refresh) = json["refresh_token"].as_str() {
            if !refresh.is_empty() {
                self.db.set_setting("spotify_refresh_token", refresh)?;
            }
        }
        Ok(())
    }

    async fn valid_token(&self) -> Result<String, String> {
        let expires_at = self
            .db
            .get_setting("spotify_expires_at")
            .and_then(|s| s.parse::<i64>().ok())
            .unwrap_or(0);
        if let Some(token) = self.db.get_setting("spotify_access_token") {
            if !token.is_empty() && unix_now() < expires_at {
                return Ok(token);
            }
        }
        self.refresh_access_token().await
    }

    async fn refresh_access_token(&self) -> Result<String, String> {
        let client_id = self.resolve_client_id()?;
        let refresh = self
            .db
            .get_setting("spotify_refresh_token")
            .filter(|s| !s.is_empty())
            .ok_or_else(|| "Inicia sesión en Spotify desde Ajustes.".to_string())?;

        let resp = self
            .http
            .post(SPOTIFY_TOKEN_URL)
            .form(&[
                ("client_id", client_id.as_str()),
                ("grant_type", "refresh_token"),
                ("refresh_token", refresh.as_str()),
            ])
            .send()
            .await
            .map_err(|e| format!("No se pudo refrescar el token de Spotify: {e}"))?;

        if !resp.status().is_success() {
            let txt = resp.text().await.unwrap_or_default();
            return Err(format!("Sesión de Spotify caducada ({txt}). Vuelve a iniciar sesión."));
        }
        let body: Value = resp.json().await.map_err(|e| e.to_string())?;
        self.persist_tokens(&body)?;
        body["access_token"]
            .as_str()
            .map(|s| s.to_string())
            .ok_or_else(|| "Token inválido al refrescar".to_string())
    }

    async fn api_get(&self, path: &str, query: &[(&str, &str)]) -> Result<Value, String> {
        let token = self.valid_token().await?;
        let url = if path.starts_with("http") {
            path.to_string()
        } else {
            format!("{SPOTIFY_API}{path}")
        };
        let mut resp = self
            .http
            .get(&url)
            .bearer_auth(&token)
            .query(query)
            .send()
            .await
            .map_err(|e| format!("Error de red con Spotify: {e}"))?;

        if resp.status() == StatusCode::UNAUTHORIZED {
            let fresh = self.refresh_access_token().await?;
            resp = self
                .http
                .get(&url)
                .bearer_auth(&fresh)
                .query(query)
                .send()
                .await
                .map_err(|e| e.to_string())?;
        }
        if resp.status() == StatusCode::TOO_MANY_REQUESTS {
            let retry = resp
                .headers()
                .get("Retry-After")
                .and_then(|v| v.to_str().ok())
                .unwrap_or("unos segundos");
            return Err(format!("Spotify aplicó rate-limit. Reintenta en {retry}s."));
        }
        if !resp.status().is_success() {
            let status = resp.status();
            let txt = resp.text().await.unwrap_or_default();
            return Err(format!("Spotify API ({status}): {txt}"));
        }
        resp.json::<Value>().await.map_err(|e| e.to_string())
    }

    async fn api_json(&self, method: reqwest::Method, path: &str, body: Value) -> Result<Value, String> {
        let token = self.valid_token().await?;
        let resp = self
            .http
            .request(method, format!("{SPOTIFY_API}{path}"))
            .bearer_auth(&token)
            .json(&body)
            .send()
            .await
            .map_err(|e| e.to_string())?;
        if !resp.status().is_success() {
            let status = resp.status();
            let txt = resp.text().await.unwrap_or_default();
            return Err(format!("Spotify API ({status}): {txt}"));
        }
        let text = resp.text().await.unwrap_or_default();
        if text.trim().is_empty() {
            Ok(Value::Null)
        } else {
            serde_json::from_str(&text).map_err(|e| e.to_string())
        }
    }

    pub async fn get_profile(&self) -> Result<SpotifyUserProfile, String> {
        let data = self.api_get("/me", &[]).await?;
        Ok(SpotifyUserProfile {
            id: data["id"].as_str().unwrap_or_default().to_string(),
            display_name: data["display_name"]
                .as_str()
                .or_else(|| data["id"].as_str())
                .unwrap_or("Usuario Spotify")
                .to_string(),
            image_url: first_image(&data["images"]),
        })
    }

    pub async fn get_browse_home(&self) -> Result<Vec<BrowseSection>, String> {
        let mut sections = Vec::new();

        if let Ok(recent) = self.api_get("/me/player/recently-played", &[("limit", "12")]).await {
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

        if let Ok(playlists) = self.get_user_playlists().await {
            if !playlists.is_empty() {
                sections.push(BrowseSection {
                    title: "Tus playlists de Spotify".to_string(),
                    items: playlists.into_iter().take(12).map(BrowseCard::Playlist).collect(),
                });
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

        Ok(sections)
    }

    pub async fn get_liked_tracks(&self, limit: u32, offset: u32) -> Result<Vec<Track>, String> {
        let data = self
            .api_get(
                "/me/tracks",
                &[("limit", &limit.min(50).to_string()), ("offset", &offset.to_string())],
            )
            .await?;
        Ok(data["items"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|it| parse_track(&it["track"]))
            .collect())
    }

    pub async fn get_all_liked_tracks(&self) -> Result<Vec<Track>, String> {
        let mut all = Vec::new();
        let mut offset = 0u32;
        loop {
            let page = self.get_liked_tracks(50, offset).await?;
            let count = page.len() as u32;
            all.extend(page);
            if count < 50 || offset >= 2000 {
                break;
            }
            offset += 50;
        }
        Ok(all)
    }

    pub async fn set_track_liked(&self, track_id: &str, liked: bool) -> Result<(), String> {
        let method = if liked {
            reqwest::Method::PUT
        } else {
            reqwest::Method::DELETE
        };
        let _ = self
            .api_json(method, "/me/tracks", json!({ "ids": [track_id] }))
            .await?;
        Ok(())
    }

    pub async fn get_user_playlists(&self) -> Result<Vec<PlaylistSummary>, String> {
        let data = self.api_get("/me/playlists", &[("limit", "50")]).await?;
        Ok(data["items"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(parse_playlist_summary)
            .collect())
    }

    pub async fn get_saved_albums(&self) -> Result<Vec<AlbumSummary>, String> {
        let data = self.api_get("/me/albums", &[("limit", "50")]).await?;
        Ok(data["items"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|it| parse_album_summary(&it["album"]))
            .collect())
    }

    pub async fn get_playlist(&self, id: &str) -> Result<PlaylistDetail, String> {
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

    pub async fn create_playlist(
        &self,
        name: &str,
        track_ids: Vec<String>,
    ) -> Result<PlaylistDetail, String> {
        let me = self.get_profile().await?;
        let created = self
            .api_json(
                reqwest::Method::POST,
                &format!("/users/{}/playlists", me.id),
                json!({
                    "name": name,
                    "public": false,
                    "description": "Creada desde SpotMel"
                }),
            )
            .await?;
        let pid = created["id"]
            .as_str()
            .ok_or_else(|| "No se recibió id de playlist".to_string())?
            .to_string();
        if !track_ids.is_empty() {
            self.add_tracks_to_playlist(&pid, track_ids).await?;
        }
        self.get_playlist(&pid).await
    }

    pub async fn add_tracks_to_playlist(
        &self,
        playlist_id: &str,
        track_ids: Vec<String>,
    ) -> Result<(), String> {
        let uris: Vec<String> = track_ids
            .into_iter()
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
        let _ = self
            .api_json(
                reqwest::Method::POST,
                &format!("/playlists/{playlist_id}/tracks"),
                json!({ "uris": uris }),
            )
            .await?;
        Ok(())
    }

    pub async fn get_album(&self, id: &str) -> Result<AlbumDetail, String> {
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
                    yt_video_id: None,
                })
            })
            .collect();
        Ok(AlbumDetail { summary, tracks })
    }

    pub async fn get_artist(&self, id: &str) -> Result<ArtistDetail, String> {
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

fn first_image(images: &Value) -> Option<String> {
    images
        .as_array()
        .and_then(|arr| arr.first())
        .and_then(|obj| obj["url"].as_str())
        .map(|s| s.to_string())
}

fn parse_artists(val: &Value) -> Vec<ArtistRef> {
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

fn parse_track(val: &Value) -> Option<Track> {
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
        yt_video_id: None,
    })
}

fn parse_playlist_summary(val: &Value) -> Option<PlaylistSummary> {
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

fn parse_album_summary(val: &Value) -> Option<AlbumSummary> {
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

fn parse_artist_summary(val: &Value) -> Option<ArtistSummary> {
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
