use crate::db::Database;
use reqwest::Client;
use serde_json::{json, Value};
use std::time::{SystemTime, UNIX_EPOCH};

mod auth;
mod catalog;
mod parsers;
#[cfg(test)]
mod tests;

pub use auth::{build_sapisidhash, extract_sapisid};
use parsers::{collect_objects_by_key, extract_last_thumb, extract_runs_text};

const YTM_INNERTUBE: &str = "https://music.youtube.com/youtubei/v1";
const YTM_CLIENT_NAME: &str = "WEB_REMIX";
const YTM_CLIENT_VERSION: &str = "1.20250101.01.00";

#[derive(Clone)]
pub struct YtMusicClient {
    pub(super) db: Database,
    pub(super) http: Client,
}

impl YtMusicClient {
    pub fn new(db: Database, http: Client) -> Self {
        Self { db, http }
    }

    pub(crate) fn http_client(&self) -> Client {
        self.http.clone()
    }

    pub(super) async fn post(&self, endpoint: &str, payload: Value) -> Result<Value, String> {
        self.post_with_locale(endpoint, payload, "MX", "es").await
    }

    pub(super) async fn post_with_locale(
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
}
