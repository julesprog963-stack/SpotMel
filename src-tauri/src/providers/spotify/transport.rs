use super::parsers::parse_track;
use super::{
    SpotifyClient, FALLBACK_WEB_CLIENT_ID, FALLBACK_WEB_CLIENT_VERSION, SPOTIFY_API,
    SPOTIFY_CLIENT_TOKEN_URL, SPOTIFY_GQL_URL, SPOTIFY_OPEN_HOME_URL, SPOTIFY_SPCLIENT_URL,
    WEB_PLAYER_UA,
};
use crate::db::unix_now;
use crate::models::Track;
use reqwest::StatusCode;
use serde_json::{json, Value};

impl SpotifyClient {
    pub(super) async fn fetch_web_client_version(&self) -> String {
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

    pub(super) async fn fetch_spclient_context(&self) -> Result<(String, String), String> {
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

    pub(super) async fn spclient_post_json(&self, path: &str, body: Value) -> Result<Value, String> {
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

    pub(super) async fn gql_post(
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

    pub(super) async fn fetch_tracks_by_ids(&self, ids: &[String]) -> Result<Vec<Track>, String> {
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

    pub(super) async fn api_get(&self, path: &str, query: &[(&str, &str)]) -> Result<Value, String> {
        let token = self.valid_token().await?;
        let url = if path.starts_with("http") {
            validate_spotify_api_url(path)?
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

    pub(super) async fn api_json(&self, method: reqwest::Method, path: &str, body: Value) -> Result<Value, String> {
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
}

fn validate_spotify_api_url(raw: &str) -> Result<String, String> {
    let parsed = url::Url::parse(raw.trim())
        .map_err(|_| "URL de API de Spotify inválida.".to_string())?;
    if parsed.scheme() != "https"
        || parsed.host_str() != Some("api.spotify.com")
        || parsed.port().is_some()
        || !parsed.username().is_empty()
        || parsed.password().is_some()
    {
        return Err("URL de API de Spotify fuera de origen permitido.".to_string());
    }
    Ok(parsed.to_string())
}

#[cfg(test)]
mod security_tests {
    use super::*;

    #[test]
    fn validate_spotify_api_url_blocks_non_spotify_and_cleartext() {
        assert!(validate_spotify_api_url("https://api.spotify.com/v1/me/tracks?offset=50").is_ok());
        assert!(validate_spotify_api_url("http://api.spotify.com/v1/me/tracks").is_err());
        assert!(validate_spotify_api_url("https://evil.example/api.spotify.com").is_err());
        assert!(validate_spotify_api_url("https://user@api.spotify.com/v1/me").is_err());
        assert!(validate_spotify_api_url("https://api.spotify.com:8443/v1/me").is_err());
    }
}
