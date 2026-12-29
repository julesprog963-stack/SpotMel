mod auth;
mod catalog;
mod library;
mod parsers;
mod transport;

use crate::db::Database;
use reqwest::Client;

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

}
