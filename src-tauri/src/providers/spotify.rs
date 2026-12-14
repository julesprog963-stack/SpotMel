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
const SPOTIFY_GQL_URL: &str = "https://api-partner.spotify.com/pathfinder/v2/query";
const SPOTIFY_SPCLIENT_URL: &str = "https://spclient.wg.spotify.com";
const SPOTIFY_CLIENT_TOKEN_URL: &str = "https://clienttoken.spotify.com/v1/clienttoken";
const SPOTIFY_OPEN_HOME_URL: &str = "https://open.spotify.com/";
const FALLBACK_WEB_CLIENT_VERSION: &str = "1.3.15.552.g2fb6e8dbe4d1";
const FALLBACK_WEB_CLIENT_ID: &str = "d8a5ed958d274c2e8ee717e6a4b0971d";
const HASH_ADD_TO_PLAYLIST: &str =
    "b907ad6b088d5bf7680fa81198996d58398c2d55dfcdf59fcc959e0be98a418a";
const HASH_FETCH_LIBRARY_TRACKS: &str =
    "087278b20b743578a6262c2b0b4bcd20d879c503cc359a2285baf083ef944240";
const HASH_LIBRARY_V3: &str =
    "2de10199b2441d6e4ae875f27d2db361020c399fb10b03951120223fbed10b08";
const HASH_HOME: &str =
    "d62af2714f2623c923cc9eeca4b9545b4363abaa9188a9e94e2b63b823419a2c";
const HASH_SEARCH_DESKTOP: &str =
    "4801118d4a100f756e833d33984436a3899cff359c532f8fd3aaf174b60b3b49";
const HASH_MUTATE_LIBRARY: &str =
    "a3c1ff58e6a36fec5fe1e3a193dc95d9071d96b9ba53c5ba9c1494fb1ee73915";
const HASH_PROFILE_ATTRIBUTES: &str =
    "53bcb064f6cd18c23f752bc324a791194d20df612d8e1239c735144ab0399ced";
const HASH_FETCH_PLAYLIST: &str =
    "73a3b3470804983e4d55d83cd6cc99715019228fd999d51429cc69473a18789d";
const HASH_GET_ALBUM: &str =
    "46ae954ef2d2fe7732b4b2b4022157b2e18b7ea84f70591ceb164e4de1b5d5d3";
const HASH_ARTIST_OVERVIEW: &str =
    "35648a112beb1794e39ab931365f6ae4a8d45e65396d641eeda94e4003d41497";
const SPOTIFY_AUTH_URL: &str = "https://accounts.spotify.com/authorize";
const SPOTIFY_TOKEN_URL: &str = "https://accounts.spotify.com/api/token";
const SPOTIFY_WEB_SERVER_TIME_URL: &str = "https://open.spotify.com/api/server-time";
const SPOTIFY_WEB_TOKEN_URL: &str = "https://open.spotify.com/api/token";
const SPOTIFY_NUANCES_URL: &str =
    "https://gist.githubusercontent.com/sonic-liberation/22ed9c6ba463899e933427f7de1f0eef/raw/nuances.json";
const FALLBACK_TOTP_VER: i64 = 61;
const FALLBACK_TOTP_SECRET: &str =
    "GM3TMMJTGYZTQNZVGM4DINJZHA4TGOBYGMZTCMRTGEYDSMJRHE4TEOBUG4YTCMRUGQ4DQOJUGQYTAMRRGA2TCMJSHE3TCMBY";
const WEB_PLAYER_UA: &str =
    "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/134.0.0.0 Safari/537.36";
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
        if let Some(ref img) = profile.image_url {
            let _ = self.db.set_setting("spotify_user_image", img);
        }
        Ok(profile)
    }

    pub async fn login_with_sp_dc(&self, raw_sp_dc: &str) -> Result<SpotifyUserProfile, String> {
        let sp_dc = normalize_sp_dc(raw_sp_dc)?;
        self.exchange_sp_dc_for_token(&sp_dc).await?;
        self.db.set_setting("metadata_provider", "spotify")?;

        let profile = self.get_profile().await?;
        self.db
            .set_setting("spotify_user_name", &profile.display_name)?;
        if let Some(ref img) = profile.image_url {
            let _ = self.db.set_setting("spotify_user_image", img);
        }
        Ok(profile)
    }

    async fn fetch_latest_nuance(&self) -> (i64, String) {
        if let Ok(resp) = self
            .http
            .get(SPOTIFY_NUANCES_URL)
            .header("User-Agent", WEB_PLAYER_UA)
            .send()
            .await
        {
            if resp.status().is_success() {
                if let Ok(text) = resp.text().await {
                    if let Ok(Value::Array(mut items)) = serde_json::from_str::<Value>(&text) {
                        items.sort_by(|a, b| {
                            let va = a["v"].as_i64().unwrap_or(0);
                            let vb = b["v"].as_i64().unwrap_or(0);
                            vb.cmp(&va)
                        });
                        if let Some(first) = items.first() {
                            if let (Some(v), Some(s)) = (first["v"].as_i64(), first["s"].as_str()) {
                                if !s.trim().is_empty() {
                                    return (v, s.trim().to_string());
                                }
                            }
                        }
                    }
                }
            }
        }
        (FALLBACK_TOTP_VER, FALLBACK_TOTP_SECRET.to_string())
    }

    async fn fetch_server_time_secs(&self) -> i64 {
        if let Ok(resp) = self
            .http
            .get(SPOTIFY_WEB_SERVER_TIME_URL)
            .header("User-Agent", WEB_PLAYER_UA)
            .send()
            .await
        {
            if resp.status().is_success() {
                if let Ok(val) = resp.json::<Value>().await {
                    if let Some(ts) = val["serverTime"].as_i64() {
                        return ts;
                    }
                }
            }
        }
        unix_now()
    }

    async fn exchange_sp_dc_for_token(&self, sp_dc: &str) -> Result<String, String> {
        let (totp_ver, secret_b32) = self.fetch_latest_nuance().await;
        let server_time = self.fetch_server_time_secs().await;
        let totp = generate_totp_sha1(&secret_b32, server_time)?;

        let url = format!(
            "{SPOTIFY_WEB_TOKEN_URL}?reason=transport&productType=web-player&totp={totp}&totpServer={totp}&totpVer={totp_ver}"
        );
        let resp = self
            .http
            .get(&url)
            .header("Cookie", format!("sp_dc={sp_dc};"))
            .header("User-Agent", WEB_PLAYER_UA)
            .header("Accept", "application/json")
            .send()
            .await
            .map_err(|e| format!("No se pudo conectar con Spotify: {e}"))?;

        if !resp.status().is_success() {
            let status = resp.status();
            let txt = resp.text().await.unwrap_or_default();
            return Err(format!("Error autenticando con Spotify ({status}): {txt}"));
        }

        let body: Value = resp.json().await.map_err(|e| e.to_string())?;
        if body["isAnonymous"].as_bool() == Some(true) {
            return Err(
                "La sesión de Spotify expiró o no se completó. Vuelve a iniciar sesión."
                    .to_string(),
            );
        }
        let access = body["accessToken"]
            .as_str()
            .filter(|s| !s.is_empty())
            .ok_or_else(|| "Spotify no devolvió un token de acceso válido.".to_string())?;

        let exp_ms = body["accessTokenExpirationTimestampMs"]
            .as_i64()
            .unwrap_or_else(|| (unix_now() + 3600) * 1000);
        let expires_at = (exp_ms / 1000) - 60;

        self.db.set_setting("spotify_sp_dc", sp_dc)?;
        self.db.set_setting("spotify_access_token", access)?;
        self.db
            .set_setting("spotify_expires_at", &expires_at.to_string())?;
        if let Some(cid) = body["clientId"].as_str().filter(|s| !s.trim().is_empty()) {
            let _ = self.db.set_setting("spotify_web_client_id", cid.trim());
        }
        Ok(access.to_string())
    }

    pub fn logout(&self) -> Result<(), String> {
        self.db.delete_setting("spotify_sp_dc")?;
        self.db.delete_setting("spotify_access_token")?;
        self.db.delete_setting("spotify_refresh_token")?;
        self.db.delete_setting("spotify_expires_at")?;
        self.db.delete_setting("spotify_user_name")?;
        self.db.delete_setting("spotify_user_image")?;
        let _ = self.db.delete_setting("spotify_web_client_id");
        let _ = self.db.delete_setting("spotify_client_token");
        let _ = self.db.delete_setting("spotify_client_token_exp");
        // Preserve all liked caches, downloads, local playlists and preferences,
        // switching back to SpotMel's built-in catalog when signing out of Spotify.
        if self
            .db
            .get_setting("metadata_provider")
            .map(|p| p.eq_ignore_ascii_case("spotify"))
            .unwrap_or(false)
        {
            let _ = self.db.set_setting("metadata_provider", "ytmusic");
        }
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
        if let Some(sp_dc) = self
            .db
            .get_setting("spotify_sp_dc")
            .filter(|s| !s.trim().is_empty())
        {
            return self.exchange_sp_dc_for_token(sp_dc.trim()).await;
        }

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

    async fn fetch_web_client_version(&self) -> String {
        if let Some(cached) = self
            .db
            .get_setting("spotify_web_client_version")
            .filter(|s| !s.trim().is_empty())
        {
            let exp = self
                .db
                .get_setting("spotify_web_client_version_exp")
                .and_then(|s| s.parse::<i64>().ok())
                .unwrap_or(0);
            if unix_now() < exp {
                return cached;
            }
        }
        if let Ok(resp) = self
            .http
            .get(SPOTIFY_OPEN_HOME_URL)
            .header("User-Agent", WEB_PLAYER_UA)
            .send()
            .await
        {
            if resp.status().is_success() {
                if let Ok(html) = resp.text().await {
                    let marker = "<script id=\"appServerConfig\" type=\"text/plain\">";
                    if let Some((_, rest)) = html.split_once(marker) {
                        if let Some((encoded, _)) = rest.split_once("</script>") {
                            use base64::Engine as _;
                            if let Ok(decoded) = base64::engine::general_purpose::STANDARD.decode(encoded.trim()) {
                                if let Ok(cfg) = serde_json::from_slice::<Value>(&decoded) {
                                    if let Some(ver) = cfg["clientVersion"].as_str().filter(|s| !s.is_empty()) {
                                        let _ = self.db.set_setting("spotify_web_client_version", ver);
                                        let _ = self.db.set_setting(
                                            "spotify_web_client_version_exp",
                                            &(unix_now() + 21_600).to_string(),
                                        );
                                        return ver.to_string();
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
        FALLBACK_WEB_CLIENT_VERSION.to_string()
    }

    async fn fetch_spclient_context(&self) -> Result<(String, String), String> {
        let client_version = self.fetch_web_client_version().await;
        let exp = self
            .db
            .get_setting("spotify_client_token_exp")
            .and_then(|s| s.parse::<i64>().ok())
            .unwrap_or(0);
        if let Some(cached) = self
            .db
            .get_setting("spotify_client_token")
            .filter(|s| !s.trim().is_empty())
        {
            if unix_now() < exp {
                return Ok((client_version, cached));
            }
        }

        let client_id = self
            .db
            .get_setting("spotify_web_client_id")
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| FALLBACK_WEB_CLIENT_ID.to_string());

        let payload = json!({
            "client_data": {
                "client_version": client_version,
                "client_id": client_id,
                "js_sdk_data": {
                    "device_brand": "unknown",
                    "device_model": "unknown",
                    "os": "Linux",
                    "os_version": "x86_64",
                    "device_id": format!("spotmel-{}", unix_now()),
                    "device_type": "computer",
                }
            }
        });
        let resp = self
            .http
            .post(SPOTIFY_CLIENT_TOKEN_URL)
            .header("User-Agent", WEB_PLAYER_UA)
            .header("Accept", "application/json")
            .header("Content-Type", "application/json")
            .json(&payload)
            .send()
            .await
            .map_err(|e| format!("Error obteniendo client-token de Spotify: {e}"))?;

        if !resp.status().is_success() {
            let status = resp.status();
            let txt = resp.text().await.unwrap_or_default();
            return Err(format!("Spotify client-token ({status}): {txt}"));
        }
        let body: Value = resp.json().await.map_err(|e| e.to_string())?;
        let token = body["granted_token"]["token"]
            .as_str()
            .filter(|s| !s.trim().is_empty())
            .ok_or_else(|| "Spotify no devolvió client-token válido.".to_string())?
            .to_string();
        let ttl = body["granted_token"]["refresh_after_seconds"]
            .as_i64()
            .or_else(|| body["granted_token"]["expires_after_seconds"].as_i64())
            .unwrap_or(1800)
            .clamp(60, 43_200);
        let _ = self.db.set_setting("spotify_client_token", &token);
        let _ = self
            .db
            .set_setting("spotify_client_token_exp", &(unix_now() + ttl - 30).to_string());
        Ok((client_version, token))
    }

    async fn spclient_post_json(&self, path: &str, body: Value) -> Result<Value, String> {
        let token = self.valid_token().await?;
        let (client_version, client_token) = self.fetch_spclient_context().await?;
        let url = format!("{SPOTIFY_SPCLIENT_URL}{path}");
        let mut resp = self
            .http
            .post(&url)
            .bearer_auth(&token)
            .header("client-token", &client_token)
            .header("spotify-app-version", &client_version)
            .header("app-platform", "WebPlayer")
            .header("User-Agent", WEB_PLAYER_UA)
            .header("Origin", "https://open.spotify.com")
            .header("Referer", "https://open.spotify.com/")
            .header("Accept", "application/json")
            .header("Content-Type", "application/json;charset=UTF-8")
            .json(&body)
            .send()
            .await
            .map_err(|e| format!("Error de red con Spotify spclient: {e}"))?;

        if resp.status() == StatusCode::UNAUTHORIZED {
            let fresh = self.refresh_access_token().await?;
            resp = self
                .http
                .post(&url)
                .bearer_auth(&fresh)
                .header("client-token", &client_token)
                .header("spotify-app-version", &client_version)
                .header("app-platform", "WebPlayer")
                .header("User-Agent", WEB_PLAYER_UA)
                .header("Origin", "https://open.spotify.com")
                .header("Referer", "https://open.spotify.com/")
                .header("Accept", "application/json")
                .header("Content-Type", "application/json;charset=UTF-8")
                .json(&body)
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
            return Err(format!("Spotify spclient ({status}): {txt}"));
        }
        let text = resp.text().await.unwrap_or_default();
        if text.trim().is_empty() {
            Ok(Value::Null)
        } else {
            serde_json::from_str(&text).map_err(|e| e.to_string())
        }
    }

    async fn gql_post(
        &self,
        operation_name: &str,
        sha256_hash: &str,
        variables: Value,
    ) -> Result<Value, String> {
        let token = self.valid_token().await?;
        let client_ctx = self.fetch_spclient_context().await.ok();
        let payload = json!({
            "variables": variables,
            "operationName": operation_name,
            "extensions": {
                "persistedQuery": {
                    "version": 1,
                    "sha256Hash": sha256_hash,
                }
            }
        });
        let mut req = self
            .http
            .post(SPOTIFY_GQL_URL)
            .bearer_auth(&token)
            .header("User-Agent", WEB_PLAYER_UA)
            .header("Origin", "https://open.spotify.com")
            .header("Referer", "https://open.spotify.com/")
            .header("app-platform", "WebPlayer")
            .header("Accept", "application/json");
        if let Some((ref ver, ref ctok)) = client_ctx {
            req = req
                .header("client-token", ctok)
                .header("spotify-app-version", ver);
        }
        let mut resp = req
            .json(&payload)
            .send()
            .await
            .map_err(|e| format!("Error de red con Spotify GQL: {e}"))?;

        if resp.status() == StatusCode::UNAUTHORIZED {
            let fresh = self.refresh_access_token().await?;
            let mut retry_req = self
                .http
                .post(SPOTIFY_GQL_URL)
                .bearer_auth(&fresh)
                .header("User-Agent", WEB_PLAYER_UA)
                .header("Origin", "https://open.spotify.com")
                .header("Referer", "https://open.spotify.com/")
                .header("app-platform", "WebPlayer")
                .header("Accept", "application/json");
            if let Some((ref ver, ref ctok)) = client_ctx {
                retry_req = retry_req
                    .header("client-token", ctok)
                    .header("spotify-app-version", ver);
            }
            resp = retry_req
                .json(&payload)
                .send()
                .await
                .map_err(|e| format!("Error de red con Spotify GQL: {e}"))?;
        }
        if !resp.status().is_success() {
            let status = resp.status();
            let txt = resp.text().await.unwrap_or_default();
            return Err(format!("Spotify GQL ({status}): {txt}"));
        }
        let val: Value = resp.json().await.map_err(|e| e.to_string())?;
        if let Some(errs) = val["errors"].as_array() {
            let data_empty = val["data"].is_null()
                || val["data"]
                    .as_object()
                    .map(|m| m.is_empty())
                    .unwrap_or(false);
            if !errs.is_empty() && data_empty {
                let msg = errs[0]["message"]
                    .as_str()
                    .unwrap_or("Error en consulta GraphQL de Spotify");
                return Err(format!("Spotify GQL: {msg}"));
            }
        }
        Ok(val)
    }

    async fn fetch_tracks_by_ids(&self, ids: &[String]) -> Result<Vec<Track>, String> {
        let mut out = Vec::new();
        for chunk in ids.chunks(50) {
            if chunk.is_empty() {
                continue;
            }
            let joined = chunk.join(",");
            if let Ok(data) = self.api_get("/tracks", &[("ids", &joined)]).await {
                out.extend(
                    data["tracks"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter_map(parse_track),
                );
            }
        }
        Ok(out)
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
            .header("User-Agent", WEB_PLAYER_UA)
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
                .header("User-Agent", WEB_PLAYER_UA)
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
        let url = format!("{SPOTIFY_API}{path}");
        let mut resp = self
            .http
            .request(method.clone(), &url)
            .bearer_auth(&token)
            .header("User-Agent", WEB_PLAYER_UA)
            .header("Origin", "https://open.spotify.com")
            .header("Referer", "https://open.spotify.com/")
            .json(&body)
            .send()
            .await
            .map_err(|e| e.to_string())?;
        if resp.status() == StatusCode::UNAUTHORIZED {
            let fresh = self.refresh_access_token().await?;
            resp = self
                .http
                .request(method.clone(), &url)
                .bearer_auth(&fresh)
                .header("User-Agent", WEB_PLAYER_UA)
                .header("Origin", "https://open.spotify.com")
                .header("Referer", "https://open.spotify.com/")
                .json(&body)
                .send()
                .await
                .map_err(|e| e.to_string())?;
        }
        if resp.status() == StatusCode::TOO_MANY_REQUESTS {
            let retry_secs = resp
                .headers()
                .get("Retry-After")
                .and_then(|v| v.to_str().ok())
                .and_then(|s| s.trim().parse::<u64>().ok());
            if let Some(secs) = retry_secs.filter(|&s| s <= 3) {
                tokio::time::sleep(std::time::Duration::from_secs(secs.max(1))).await;
                let fresh = self.valid_token().await?;
                resp = self
                    .http
                    .request(method, &url)
                    .bearer_auth(&fresh)
                    .header("User-Agent", WEB_PLAYER_UA)
                    .header("Origin", "https://open.spotify.com")
                    .header("Referer", "https://open.spotify.com/")
                    .json(&body)
                    .send()
                    .await
                    .map_err(|e| e.to_string())?;
            } else {
                let wait = retry_secs.unwrap_or(5);
                return Err(format!("Spotify aplicó rate-limit. Reintenta en {wait}s."));
            }
        }
        if resp.status() == StatusCode::TOO_MANY_REQUESTS {
            let retry = resp
                .headers()
                .get("Retry-After")
                .and_then(|v| v.to_str().ok())
                .unwrap_or("5");
            return Err(format!("Spotify aplicó rate-limit. Reintenta en {retry}s."));
        }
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

fn normalize_sp_dc(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("No se recibió la cookie de sesión de Spotify.".to_string());
    }
    for part in trimmed.split(';') {
        let p = part.trim();
        if let Some(val) = p.strip_prefix("sp_dc=") {
            let v = val.trim();
            if !v.is_empty() {
                return Ok(v.to_string());
            }
        }
    }
    Ok(trimmed.to_string())
}

fn decode_base32(input: &str) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    let mut buffer: u32 = 0;
    let mut bits_left: u8 = 0;
    for ch in input.bytes() {
        if ch == b'=' || ch.is_ascii_whitespace() {
            continue;
        }
        let val = match ch {
            b'A'..=b'Z' => ch - b'A',
            b'a'..=b'z' => ch - b'a',
            b'2'..=b'7' => ch - b'2' + 26,
            _ => return Err("Secreto Base32 inválido para TOTP de Spotify.".to_string()),
        };
        buffer = (buffer << 5) | (val as u32);
        bits_left += 5;
        if bits_left >= 8 {
            bits_left -= 8;
            out.push(((buffer >> bits_left) & 0xff) as u8);
        }
    }
    Ok(out)
}

fn sha1_digest(data: &[u8]) -> [u8; 20] {
    let mut h0: u32 = 0x67452301;
    let mut h1: u32 = 0xEFCDAB89;
    let mut h2: u32 = 0x98BADCFE;
    let mut h3: u32 = 0x10325476;
    let mut h4: u32 = 0xC3D2E1F0;

    let bit_len = (data.len() as u64).wrapping_mul(8);
    let mut msg = data.to_vec();
    msg.push(0x80);
    while (msg.len() % 64) != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_be_bytes());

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
                0..=19 => ((b & c) | ((!b) & d), 0x5A827999),
                20..=39 => (b ^ c ^ d, 0x6ED9EBA1),
                40..=59 => ((b & c) | (b & d) | (c & d), 0x8F1BBCDC),
                _ => (b ^ c ^ d, 0xCA62C1D6),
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

    let mut out = [0u8; 20];
    out[0..4].copy_from_slice(&h0.to_be_bytes());
    out[4..8].copy_from_slice(&h1.to_be_bytes());
    out[8..12].copy_from_slice(&h2.to_be_bytes());
    out[12..16].copy_from_slice(&h3.to_be_bytes());
    out[16..20].copy_from_slice(&h4.to_be_bytes());
    out
}

fn hmac_sha1(key: &[u8], msg: &[u8]) -> [u8; 20] {
    let mut k = [0u8; 64];
    if key.len() > 64 {
        let hashed = sha1_digest(key);
        k[..20].copy_from_slice(&hashed);
    } else {
        k[..key.len()].copy_from_slice(key);
    }
    let mut ipad = [0x36u8; 64];
    let mut opad = [0x5cu8; 64];
    for i in 0..64 {
        ipad[i] ^= k[i];
        opad[i] ^= k[i];
    }
    let mut inner = Vec::with_capacity(64 + msg.len());
    inner.extend_from_slice(&ipad);
    inner.extend_from_slice(msg);
    let inner_hash = sha1_digest(&inner);

    let mut outer = Vec::with_capacity(64 + 20);
    outer.extend_from_slice(&opad);
    outer.extend_from_slice(&inner_hash);
    sha1_digest(&outer)
}

fn generate_totp_sha1(secret_b32: &str, unix_secs: i64) -> Result<String, String> {
    let key = decode_base32(secret_b32)?;
    let counter = (unix_secs.max(0) as u64) / 30;
    let hash = hmac_sha1(&key, &counter.to_be_bytes());
    let offset = (hash[19] & 0x0f) as usize;
    let binary = ((hash[offset] as u32 & 0x7f) << 24)
        | ((hash[offset + 1] as u32) << 16)
        | ((hash[offset + 2] as u32) << 8)
        | (hash[offset + 3] as u32);
    Ok(format!("{:06}", binary % 1_000_000))
}

fn parse_gql_track_data(d: &Value) -> Option<Track> {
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
        yt_video_id: None,
    })
}

fn parse_gql_library_track(entry: &Value) -> Option<Track> {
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

fn first_gql_image(images: &Value) -> Option<String> {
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

fn parse_gql_playlist_data(uri: &str, pl: &Value) -> Option<PlaylistSummary> {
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

fn parse_gql_library_playlist(entry: &Value) -> Option<PlaylistSummary> {
    let item = &entry["item"];
    if item["__typename"].as_str() != Some("PlaylistResponseWrapper") {
        return None;
    }
    let uri = item["_uri"]
        .as_str()
        .or_else(|| item["data"]["uri"].as_str())?;
    parse_gql_playlist_data(uri, &item["data"])
}

fn parse_gql_album_data(al: &Value) -> Option<AlbumSummary> {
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

fn parse_gql_library_album(entry: &Value) -> Option<AlbumSummary> {
    let item = &entry["item"];
    if item["__typename"].as_str() != Some("AlbumResponseWrapper") {
        return None;
    }
    parse_gql_album_data(&item["data"])
}

fn parse_gql_artist_data(ar: &Value) -> Option<ArtistSummary> {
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

fn parse_gql_browse_card(item: &Value) -> Option<BrowseCard> {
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

fn parse_spotify_embed_track_html(clean_id: &str, html: &str) -> Option<Track> {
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
        yt_video_id: None,
    })
}
