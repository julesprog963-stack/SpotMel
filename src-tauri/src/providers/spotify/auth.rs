use super::{
    SpotifyClient, FALLBACK_TOTP_SECRET, FALLBACK_TOTP_VER, SPOTIFY_NUANCES_URL,
    SPOTIFY_TOKEN_URL, SPOTIFY_WEB_SERVER_TIME_URL, SPOTIFY_WEB_TOKEN_URL, WEB_PLAYER_UA,
};
use crate::db::unix_now;
use crate::models::SpotifyUserProfile;
use serde_json::Value;

impl SpotifyClient {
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

    pub(super) async fn valid_token(&self) -> Result<String, String> {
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

    pub(super) async fn refresh_access_token(&self) -> Result<String, String> {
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

    for chunk in msg.as_chunks::<64>().0 {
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
