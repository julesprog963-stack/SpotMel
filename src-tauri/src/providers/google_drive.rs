#[cfg(not(target_os = "android"))]
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};
use reqwest::Client;
use serde::Deserialize;
#[cfg(not(target_os = "android"))]
use sha2::{Digest, Sha256};
#[cfg(not(target_os = "android"))]
use tokio::io::{AsyncReadExt, AsyncWriteExt};
#[cfg(not(target_os = "android"))]
use tokio::net::TcpListener;

use crate::db::{unix_now, Database};
use crate::models::{GoogleSyncStatus, SpotMelBackupPayload};

#[cfg(not(target_os = "android"))]
const GOOGLE_AUTH_URL: &str = "https://accounts.google.com/o/oauth2/v2/auth";
const GOOGLE_TOKEN_URL: &str = "https://oauth2.googleapis.com/token";
const GOOGLE_USERINFO_URL: &str = "https://www.googleapis.com/oauth2/v3/userinfo";
const GOOGLE_DRIVE_FILES_URL: &str = "https://www.googleapis.com/drive/v3/files";
const GOOGLE_DRIVE_UPLOAD_URL: &str = "https://www.googleapis.com/upload/drive/v3/files";
#[cfg(not(target_os = "android"))]
const GOOGLE_DESKTOP_REDIRECT_URI: &str = "http://127.0.0.1:43893/callback";
#[cfg(not(target_os = "android"))]
const GOOGLE_SCOPES: &str = "https://www.googleapis.com/auth/drive.appdata https://www.googleapis.com/auth/userinfo.email https://www.googleapis.com/auth/userinfo.profile";
const BACKUP_FILE_NAME: &str = "spotmel-backup-v1.json";

const DEFAULT_GOOGLE_CLIENT_ID: Option<&str> = option_env!("SPOTMEL_GOOGLE_CLIENT_ID");
const DEFAULT_GOOGLE_CLIENT_SECRET: Option<&str> = option_env!("SPOTMEL_GOOGLE_CLIENT_SECRET");

#[derive(Clone)]
pub struct GoogleDriveClient {
    db: Database,
    http: Client,
}

#[derive(Debug, Deserialize)]
struct GoogleTokenResponse {
    access_token: String,
    expires_in: Option<i64>,
    #[cfg(not(target_os = "android"))]
    refresh_token: Option<String>,
}

#[derive(Debug, Deserialize)]
struct GoogleUserInfoResponse {
    email: Option<String>,
    name: Option<String>,
    picture: Option<String>,
}

#[derive(Debug, Deserialize)]
struct DriveFilesListResponse {
    #[serde(default)]
    files: Vec<DriveFileMetadata>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct DriveFileMetadata {
    id: String,
    #[allow(dead_code)]
    name: Option<String>,
    modified_time: Option<String>,
}

impl GoogleDriveClient {
    pub fn new(db: Database, http: Client) -> Self {
        Self { db, http }
    }

    pub fn client_id(&self) -> String {
        if let Some(saved) = self.db.get_setting("google_client_id") {
            let trimmed = saved.trim();
            if !trimmed.is_empty() {
                return trimmed.to_string();
            }
        }
        if let Some(compiled) = DEFAULT_GOOGLE_CLIENT_ID {
            let trimmed = compiled.trim();
            if !trimmed.is_empty() {
                return trimmed.to_string();
            }
        }
        if let Ok(env_val) = std::env::var("SPOTMEL_GOOGLE_CLIENT_ID") {
            let trimmed = env_val.trim();
            if !trimmed.is_empty() {
                return trimmed.to_string();
            }
        }
        String::new()
    }

    pub fn client_secret(&self) -> String {
        if let Some(saved) = self.db.get_setting("google_client_secret") {
            let trimmed = saved.trim();
            if !trimmed.is_empty() {
                return trimmed.to_string();
            }
        }
        if let Some(compiled) = DEFAULT_GOOGLE_CLIENT_SECRET {
            let trimmed = compiled.trim();
            if !trimmed.is_empty() {
                return trimmed.to_string();
            }
        }
        if let Ok(env_val) = std::env::var("SPOTMEL_GOOGLE_CLIENT_SECRET") {
            let trimmed = env_val.trim();
            if !trimmed.is_empty() {
                return trimmed.to_string();
            }
        }
        String::new()
    }

    pub fn is_connected(&self) -> bool {
        let has_token = self
            .db
            .get_setting("google_access_token")
            .map(|t| !t.trim().is_empty())
            .unwrap_or(false)
            || self
                .db
                .get_setting("google_refresh_token")
                .map(|t| !t.trim().is_empty())
                .unwrap_or(false);
        let has_email = self
            .db
            .get_setting("google_user_email")
            .map(|e| !e.trim().is_empty())
            .unwrap_or(false);
        has_token && has_email
    }

    pub fn read_cached_status(&self) -> GoogleSyncStatus {
        let connected = self.is_connected();
        let email = self.db.get_setting("google_user_email");
        let name = self.db.get_setting("google_user_name");
        let avatar_url = self.db.get_setting("google_user_avatar");
        let auto_sync = self
            .db
            .get_setting("google_auto_sync")
            .map(|v| v == "true")
            .unwrap_or(connected);
        let last_sync_at = self
            .db
            .get_setting("google_last_sync_at")
            .and_then(|s| s.parse::<i64>().ok());
        let last_sync_device = self.db.get_setting("google_last_sync_device");
        let has_remote_backup = self
            .db
            .get_setting("google_has_remote_backup")
            .map(|v| v == "true")
            .unwrap_or(false);
        let remote_modified_at = self.db.get_setting("google_remote_modified_at");

        GoogleSyncStatus {
            connected,
            email,
            name,
            avatar_url,
            auto_sync,
            last_sync_at,
            last_sync_device,
            has_remote_backup,
            remote_modified_at,
            client_id: self.client_id(),
            has_client_secret: !self.client_secret().is_empty(),
        }
    }

    pub async fn get_status(&self, check_remote: bool) -> GoogleSyncStatus {
        if check_remote && self.is_connected() {
            if let Ok(token) = self.ensure_access_token().await {
                match self.find_backup_file(&token).await {
                    Ok(Some((_id, modified))) => {
                        let _ = self.db.set_setting("google_has_remote_backup", "true");
                        if let Some(ref m) = modified {
                            let _ = self.db.set_setting("google_remote_modified_at", m);
                        }
                    }
                    Ok(None) => {
                        let _ = self.db.set_setting("google_has_remote_backup", "false");
                        let _ = self.db.delete_setting("google_remote_modified_at");
                    }
                    Err(_) => {}
                }
            }
        }
        self.read_cached_status()
    }

    #[cfg(not(target_os = "android"))]
    pub fn start_desktop_oauth(&self) -> Result<(String, String, String), String> {
        let cid = self.client_id();
        if cid.is_empty() {
            return Err(
                "Falta configurar un Client ID de Google para escritorio. Define SPOTMEL_GOOGLE_CLIENT_ID (y opcionalmente SPOTMEL_GOOGLE_CLIENT_SECRET) antes de compilar o ejecutar (ver docs/GOOGLE_DRIVE_SETUP.md)."
                    .to_string(),
            );
        }

        let (verifier, challenge) = pkce_pair()?;
        let state = random_b64(18)?;
        self.db.set_setting("google_pkce_verifier", &verifier)?;
        self.db.set_setting("google_pkce_state", &state)?;

        let url = url::Url::parse_with_params(
            GOOGLE_AUTH_URL,
            &[
                ("client_id", cid.as_str()),
                ("redirect_uri", GOOGLE_DESKTOP_REDIRECT_URI),
                ("response_type", "code"),
                ("scope", GOOGLE_SCOPES),
                ("access_type", "offline"),
                ("prompt", "consent select_account"),
                ("code_challenge", challenge.as_str()),
                ("code_challenge_method", "S256"),
                ("state", state.as_str()),
            ],
        )
        .map_err(|e| format!("No se pudo construir URL OAuth de Google: {e}"))?;

        Ok((url.to_string(), verifier, state))
    }

    #[cfg(not(target_os = "android"))]
    pub async fn wait_for_desktop_callback(&self, expected_state: &str) -> Result<String, String> {
        let listener = TcpListener::bind("127.0.0.1:43893")
            .await
            .map_err(|e| format!("No se pudo iniciar listener OAuth local (puerto 43893): {e}"))?;
        let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(240);

        loop {
            let remaining = deadline.saturating_duration_since(tokio::time::Instant::now());
            if remaining.is_zero() {
                return Err("Tiempo agotado esperando la autorización de Google.".to_string());
            }
            let (mut socket, _) = tokio::time::timeout(remaining, listener.accept())
                .await
                .map_err(|_| "Tiempo agotado esperando la autorización de Google.".to_string())?
                .map_err(|e| format!("Error recibiendo callback de Google: {e}"))?;

            let mut buf = vec![0u8; 4096];
            let Ok(Ok(n)) = tokio::time::timeout(
                std::time::Duration::from_secs(5),
                socket.read(&mut buf),
            )
            .await
            else {
                continue;
            };
            if n == 0 {
                continue;
            }
            let req_str = String::from_utf8_lossy(&buf[..n]);
            let path = req_str
                .lines()
                .next()
                .and_then(|l| l.split_whitespace().nth(1))
                .unwrap_or("/");

            if !path.starts_with('/') {
                continue;
            }
            let Ok(parsed) = url::Url::parse(&format!("http://127.0.0.1:43893{path}")) else {
                let _ = write_oauth_html(
                    &mut socket,
                    "HTTP/1.1 400 Bad Request",
                    "<h2>Callback inválido</h2><p>Vuelve a intentarlo desde SpotMel.</p>",
                )
                .await;
                continue;
            };
            // Ignore browser noise such as /favicon.ico without aborting the OAuth flow.
            if parsed.path() != "/callback" {
                let _ = write_oauth_html(&mut socket, "HTTP/1.1 404 Not Found", "<p>Not found</p>")
                    .await;
                continue;
            }

            let mut code: Option<String> = None;
            let mut state: Option<String> = None;
            let mut err: Option<String> = None;
            for (k, v) in parsed.query_pairs() {
                match k.as_ref() {
                    "code" => code = Some(v.to_string()),
                    "state" => state = Some(v.to_string()),
                    "error" => err = Some(v.to_string()),
                    _ => {}
                }
            }

            let state_ok = state
                .as_deref()
                .map(|s| crate::jam::constant_time_eq(s.as_bytes(), expected_state.as_bytes()))
                .unwrap_or(false);

            // Always verify OAuth state BEFORE honoring ?error= so unauthenticated tabs cannot abort login.
            if !state_ok {
                let _ = write_oauth_html(
                    &mut socket,
                    "HTTP/1.1 400 Bad Request",
                    "<h2>Estado OAuth inválido</h2><p>Vuelve a intentarlo desde SpotMel.</p>",
                )
                .await;
                continue;
            }
            if let Some(e) = err {
                let safe_err = escape_html(&e);
                let _ = write_oauth_html(
                    &mut socket,
                    "HTTP/1.1 400 Bad Request",
                    &format!("<h2>Autorización cancelada</h2><p>{safe_err}</p>"),
                )
                .await;
                return Err(format!("Autorización de Google cancelada: {e}"));
            }
            if code.is_none() {
                let _ = write_oauth_html(
                    &mut socket,
                    "HTTP/1.1 400 Bad Request",
                    "<h2>Callback incompleto</h2><p>Vuelve a intentarlo desde SpotMel.</p>",
                )
                .await;
                continue;
            }

            let _ = write_oauth_html(
                &mut socket,
                "HTTP/1.1 200 OK",
                "<h2>Google Drive conectado</h2><p>Ya puedes cerrar esta pestaña y volver a SpotMel.</p>",
            )
            .await;
            return code.ok_or_else(|| "Google no devolvió un código de autorización.".to_string());
        }
    }

    #[cfg(not(target_os = "android"))]
    pub async fn exchange_desktop_code(
        &self,
        code: &str,
        verifier: &str,
    ) -> Result<GoogleSyncStatus, String> {
        let cid = self.client_id();
        if cid.is_empty() {
            return Err("Client ID de Google no configurado.".to_string());
        }
        let secret = self.client_secret();

        let mut form = vec![
            ("grant_type", "authorization_code".to_string()),
            ("code", code.trim().to_string()),
            ("redirect_uri", GOOGLE_DESKTOP_REDIRECT_URI.to_string()),
            ("client_id", cid),
            ("code_verifier", verifier.to_string()),
        ];
        if !secret.is_empty() {
            form.push(("client_secret", secret));
        }

        let resp = self
            .http
            .post(GOOGLE_TOKEN_URL)
            .form(&form)
            .send()
            .await
            .map_err(|e| format!("Error conectando con Google OAuth: {e}"))?;

        if !resp.status().is_success() {
            let body = resp.text().await.unwrap_or_default();
            return Err(format!("Error intercambiando token de Google: {body}"));
        }

        let token_data: GoogleTokenResponse = resp
            .json()
            .await
            .map_err(|e| format!("Respuesta OAuth de Google inválida: {e}"))?;

        self.db
            .set_setting("google_access_token", &token_data.access_token)?;
        if let Some(ref rt) = token_data.refresh_token {
            if !rt.trim().is_empty() {
                self.db.set_setting("google_refresh_token", rt)?;
            }
        }
        let expires_at = unix_now() + token_data.expires_in.unwrap_or(3500).max(60);
        let _ = self
            .db
            .set_setting("google_expires_at", &expires_at.to_string());
        let _ = self.db.delete_setting("google_pkce_verifier");
        let _ = self.db.delete_setting("google_pkce_state");
        if self.db.get_setting("google_auto_sync").is_none() {
            let _ = self.db.set_setting("google_auto_sync", "true");
        }

        self.fetch_and_save_userinfo(&token_data.access_token).await?;
        Ok(self.get_status(true).await)
    }

    pub async fn complete_android_access_token(
        &self,
        access_token: &str,
    ) -> Result<GoogleSyncStatus, String> {
        let token = access_token.trim();
        if token.is_empty() {
            return Err("Token de acceso de Google vacío.".to_string());
        }
        self.db.set_setting("google_access_token", token)?;
        let expires_at = unix_now() + 3300;
        self.db
            .set_setting("google_expires_at", &expires_at.to_string())?;
        if self.db.get_setting("google_auto_sync").is_none() {
            let _ = self.db.set_setting("google_auto_sync", "true");
        }
        self.fetch_and_save_userinfo(token).await?;
        Ok(self.get_status(true).await)
    }

    async fn fetch_and_save_userinfo(&self, access_token: &str) -> Result<(), String> {
        let resp = self
            .http
            .get(GOOGLE_USERINFO_URL)
            .bearer_auth(access_token)
            .send()
            .await
            .map_err(|e| format!("No se pudo obtener perfil de Google: {e}"))?;

        if !resp.status().is_success() {
            let code = resp.status();
            let body = resp.text().await.unwrap_or_default();
            return Err(format!("Google perfil devolvió {code}: {body}"));
        }

        let info: GoogleUserInfoResponse = resp
            .json()
            .await
            .map_err(|e| format!("Perfil de Google inválido: {e}"))?;

        if let Some(ref email) = info.email {
            if !email.trim().is_empty() {
                self.db.set_setting("google_user_email", email.trim())?;
            }
        }
        if let Some(ref name) = info.name {
            if !name.trim().is_empty() {
                self.db.set_setting("google_user_name", name.trim())?;
            }
        }
        if let Some(ref pic) = info.picture {
            if !pic.trim().is_empty() {
                self.db.set_setting("google_user_avatar", pic.trim())?;
            }
        }
        Ok(())
    }

    async fn ensure_access_token(&self) -> Result<String, String> {
        let cached = self.db.get_setting("google_access_token");
        let expires_at = self
            .db
            .get_setting("google_expires_at")
            .and_then(|s| s.parse::<i64>().ok())
            .unwrap_or(0);

        if let Some(tok) = cached {
            if !tok.trim().is_empty() && expires_at > unix_now() + 90 {
                return Ok(tok);
            }
        }

        self.force_refresh_token().await
    }

    async fn force_refresh_token(&self) -> Result<String, String> {
        if let Some(rt) = self.db.get_setting("google_refresh_token") {
            let cid = self.client_id();
            if !rt.trim().is_empty() && !cid.is_empty() {
                let mut form = vec![
                    ("grant_type", "refresh_token".to_string()),
                    ("refresh_token", rt),
                    ("client_id", cid),
                ];
                let secret = self.client_secret();
                if !secret.is_empty() {
                    form.push(("client_secret", secret));
                }
                let resp = self
                    .http
                    .post(GOOGLE_TOKEN_URL)
                    .form(&form)
                    .send()
                    .await
                    .map_err(|e| format!("Error renovando sesión de Google: {e}"))?;
                if resp.status().is_success() {
                    let parsed: GoogleTokenResponse = resp
                        .json()
                        .await
                        .map_err(|e| format!("Error leyendo token renovado de Google: {e}"))?;
                    self.db
                        .set_setting("google_access_token", &parsed.access_token)?;
                    let expires_at = unix_now() + parsed.expires_in.unwrap_or(3500).max(60);
                    self.db
                        .set_setting("google_expires_at", &expires_at.to_string())?;
                    return Ok(parsed.access_token);
                }
            }
        }

        #[cfg(target_os = "android")]
        {
            let fresh = crate::audio::android::refresh_google_token_silent().await?;
            self.db.set_setting("google_access_token", &fresh)?;
            let expires_at = unix_now() + 3300;
            self.db
                .set_setting("google_expires_at", &expires_at.to_string())?;
            return Ok(fresh);
        }

        #[cfg(not(target_os = "android"))]
        Err("Tu sesión de Google Drive expiró. Conecta de nuevo para continuar.".to_string())
    }

    async fn find_backup_file(&self, token: &str) -> Result<Option<(String, Option<String>)>, String> {
        let q = format!("name='{BACKUP_FILE_NAME}' and trashed=false");
        let resp = self
            .http
            .get(GOOGLE_DRIVE_FILES_URL)
            .bearer_auth(token)
            .query(&[
                ("spaces", "appDataFolder"),
                ("q", q.as_str()),
                ("fields", "files(id,name,modifiedTime)"),
                ("orderBy", "modifiedTime desc"),
                ("pageSize", "5"),
            ])
            .send()
            .await
            .map_err(|e| format!("No se pudo consultar Google Drive: {e}"))?;

        if resp.status() == reqwest::StatusCode::UNAUTHORIZED {
            return Err("UNAUTH".to_string());
        }
        if !resp.status().is_success() {
            let status = resp.status();
            let body = resp.text().await.unwrap_or_default();
            return Err(format!("Google Drive ({status}): {body}"));
        }

        let list: DriveFilesListResponse = resp
            .json()
            .await
            .map_err(|e| format!("Respuesta de Google Drive inválida: {e}"))?;

        Ok(list
            .files
            .into_iter()
            .next()
            .map(|f| (f.id, f.modified_time)))
    }

    pub async fn upload_backup(
        &self,
        payload: &SpotMelBackupPayload,
    ) -> Result<GoogleSyncStatus, String> {
        let json_bytes = serde_json::to_vec(payload)
            .map_err(|e| format!("Error serializando respaldo: {e}"))?;

        let mut token = self.ensure_access_token().await?;
        let found = match self.find_backup_file(&token).await {
            Ok(res) => res,
            Err(e) if e == "UNAUTH" => {
                token = self.force_refresh_token().await?;
                self.find_backup_file(&token).await?
            }
            Err(e) => return Err(e),
        };

        let meta_res = match found {
            Some((file_id, _)) => self.patch_backup_file(&token, &file_id, json_bytes.clone()).await,
            None => self.create_backup_file(&token, json_bytes.clone()).await,
        };

        let meta = match meta_res {
            Ok(m) => m,
            Err(e) if e == "UNAUTH" => {
                let fresh = self.force_refresh_token().await?;
                match self.find_backup_file(&fresh).await? {
                    Some((file_id, _)) => self.patch_backup_file(&fresh, &file_id, json_bytes).await?,
                    None => self.create_backup_file(&fresh, json_bytes).await?,
                }
            }
            Err(e) => return Err(e),
        };

        let _ = self
            .db
            .set_setting("google_last_sync_at", &unix_now().to_string());
        if !payload.device_name.trim().is_empty() {
            let _ = self
                .db
                .set_setting("google_last_sync_device", payload.device_name.trim());
        }
        let _ = self.db.set_setting("google_has_remote_backup", "true");
        if let Some(ref modified) = meta.modified_time {
            let _ = self.db.set_setting("google_remote_modified_at", modified);
        }

        Ok(self.read_cached_status())
    }

    async fn create_backup_file(
        &self,
        token: &str,
        json_bytes: Vec<u8>,
    ) -> Result<DriveFileMetadata, String> {
        let boundary = format!("spotmel_backup_{}", crate::db::unix_now_ms());
        let metadata_json = serde_json::json!({
            "name": BACKUP_FILE_NAME,
            "parents": ["appDataFolder"],
            "mimeType": "application/json"
        })
        .to_string();

        let mut body = Vec::with_capacity(metadata_json.len() + json_bytes.len() + 256);
        body.extend_from_slice(format!("--{boundary}\r\n").as_bytes());
        body.extend_from_slice(b"Content-Type: application/json; charset=UTF-8\r\n\r\n");
        body.extend_from_slice(metadata_json.as_bytes());
        body.extend_from_slice(format!("\r\n--{boundary}\r\n").as_bytes());
        body.extend_from_slice(b"Content-Type: application/json\r\n\r\n");
        body.extend_from_slice(&json_bytes);
        body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());

        let resp = self
            .http
            .post(GOOGLE_DRIVE_UPLOAD_URL)
            .bearer_auth(token)
            .query(&[("uploadType", "multipart"), ("fields", "id,name,modifiedTime")])
            .header(
                reqwest::header::CONTENT_TYPE,
                format!("multipart/related; boundary={boundary}"),
            )
            .body(body)
            .send()
            .await
            .map_err(|e| format!("Error subiendo respaldo a Google Drive: {e}"))?;

        if resp.status() == reqwest::StatusCode::UNAUTHORIZED {
            return Err("UNAUTH".to_string());
        }
        if !resp.status().is_success() {
            let status = resp.status();
            let txt = resp.text().await.unwrap_or_default();
            return Err(format!("No se pudo crear respaldo en Drive ({status}): {txt}"));
        }
        resp.json::<DriveFileMetadata>()
            .await
            .map_err(|e| format!("Respuesta de subida Drive inválida: {e}"))
    }

    async fn patch_backup_file(
        &self,
        token: &str,
        file_id: &str,
        json_bytes: Vec<u8>,
    ) -> Result<DriveFileMetadata, String> {
        let url = format!("{GOOGLE_DRIVE_UPLOAD_URL}/{file_id}");
        let resp = self
            .http
            .patch(&url)
            .bearer_auth(token)
            .query(&[("uploadType", "media"), ("fields", "id,name,modifiedTime")])
            .header(reqwest::header::CONTENT_TYPE, "application/json")
            .body(json_bytes)
            .send()
            .await
            .map_err(|e| format!("Error actualizando respaldo en Drive: {e}"))?;

        if resp.status() == reqwest::StatusCode::UNAUTHORIZED {
            return Err("UNAUTH".to_string());
        }
        if !resp.status().is_success() {
            let status = resp.status();
            let txt = resp.text().await.unwrap_or_default();
            return Err(format!("No se pudo actualizar respaldo en Drive ({status}): {txt}"));
        }
        resp.json::<DriveFileMetadata>()
            .await
            .map_err(|e| format!("Respuesta de actualización Drive inválida: {e}"))
    }

    pub async fn download_backup(&self) -> Result<(SpotMelBackupPayload, Option<String>), String> {
        let mut token = self.ensure_access_token().await?;
        let found = match self.find_backup_file(&token).await {
            Ok(res) => res,
            Err(e) if e == "UNAUTH" => {
                token = self.force_refresh_token().await?;
                self.find_backup_file(&token).await?
            }
            Err(e) => return Err(e),
        };

        let (file_id, modified) = found.ok_or_else(|| {
            "Todavía no existe un respaldo guardado en esta cuenta de Google Drive.".to_string()
        })?;

        let url = format!("{GOOGLE_DRIVE_FILES_URL}/{file_id}");
        let resp = self
            .http
            .get(&url)
            .bearer_auth(&token)
            .query(&[("alt", "media")])
            .send()
            .await
            .map_err(|e| format!("Error descargando respaldo desde Drive: {e}"))?;

        if !resp.status().is_success() {
            let status = resp.status();
            let txt = resp.text().await.unwrap_or_default();
            return Err(format!("Error leyendo respaldo en Drive ({status}): {txt}"));
        }

        let bytes = resp
            .bytes()
            .await
            .map_err(|e| format!("Error leyendo bytes de respaldo: {e}"))?;
        let payload: SpotMelBackupPayload = serde_json::from_slice(&bytes)
            .map_err(|e| format!("El respaldo de Google Drive no tiene un formato válido: {e}"))?;

        let _ = self.db.set_setting("google_has_remote_backup", "true");
        if let Some(ref m) = modified {
            let _ = self.db.set_setting("google_remote_modified_at", m);
        }

        Ok((payload, modified))
    }

    pub fn logout(&self) -> Result<(), String> {
        for key in [
            "google_access_token",
            "google_refresh_token",
            "google_expires_at",
            "google_pkce_verifier",
            "google_pkce_state",
            "google_user_email",
            "google_user_name",
            "google_user_avatar",
            "google_has_remote_backup",
            "google_remote_modified_at",
            "google_last_sync_at",
            "google_last_sync_device",
        ] {
            let _ = self.db.delete_setting(key);
        }
        Ok(())
    }
}

#[cfg(not(target_os = "android"))]
fn random_b64(len: usize) -> Result<String, String> {
    let mut bytes = vec![0u8; len];
    getrandom::getrandom(&mut bytes).map_err(|e| format!("Error de entropía PKCE: {e}"))?;
    Ok(URL_SAFE_NO_PAD.encode(bytes))
}

#[cfg(not(target_os = "android"))]
fn pkce_pair() -> Result<(String, String), String> {
    let verifier = random_b64(48)?;
    let digest = Sha256::digest(verifier.as_bytes());
    let challenge = URL_SAFE_NO_PAD.encode(digest);
    Ok((verifier, challenge))
}

#[cfg(not(target_os = "android"))]
fn escape_html(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for ch in raw.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(ch),
        }
    }
    out
}

#[cfg(not(target_os = "android"))]
async fn write_oauth_html(
    socket: &mut tokio::net::TcpStream,
    status_line: &str,
    inner_html: &str,
) -> std::io::Result<()> {
    let body = format!(
        "<html><body style='font-family:sans-serif;background:#111;color:#eee;padding:24px'>{inner_html}</body></html>"
    );
    let resp = format!(
        "{status_line}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Security-Policy: default-src 'none'; style-src 'unsafe-inline'\r\nX-Content-Type-Options: nosniff\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    socket.write_all(resp.as_bytes()).await
}

#[cfg(all(test, not(target_os = "android")))]
mod tests {
    use super::*;

    #[test]
    fn escape_html_blocks_script_injection() {
        let escaped = escape_html("<script>alert(\"x\" & 'y')</script>");
        assert_eq!(
            escaped,
            "&lt;script&gt;alert(&quot;x&quot; &amp; &#39;y&#39;)&lt;/script&gt;"
        );
        assert!(!escaped.contains("<script"));
    }
}
