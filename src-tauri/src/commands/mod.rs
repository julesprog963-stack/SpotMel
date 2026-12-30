pub mod auth;
pub mod downloads_local;
pub mod external;
pub mod google_drive;
pub mod library;
pub mod playback;
pub mod radio;
pub mod settings;
#[cfg(test)]
mod tests;

pub use auth::*;
pub use downloads_local::*;
pub use external::*;
pub use google_drive::*;
pub use library::*;
pub use playback::*;
pub use radio::*;
pub use settings::*;

use crate::db::Database;
use crate::downloads::DownloadManager;
use crate::jam::JamCoordinator;
use crate::providers::registry::ProviderRegistry;
use crate::providers::spotify::SpotifyClient;
use crate::providers::ytmusic::YtMusicClient;
use crate::resolver::AudioResolver;
use crate::state::PlayerCoordinator;
use reqwest::Client;
use std::sync::atomic::AtomicBool;

pub struct AppServices {
    pub db: Database,
    pub http: Client,
    pub providers: ProviderRegistry,
    pub spotify: SpotifyClient,
    pub ytmusic: YtMusicClient,
    pub google_drive: crate::providers::google_drive::GoogleDriveClient,
    pub resolver: AudioResolver,
    pub downloads: DownloadManager,
    pub jam: JamCoordinator,
    pub player: PlayerCoordinator,
}


pub(super) static SPOTIFY_BOOT_HYDRATED: AtomicBool = AtomicBool::new(false);
pub(super) static YTMUSIC_BOOT_HYDRATED: AtomicBool = AtomicBool::new(false);
pub(super) static PENDING_SPOTIFY_SYNC_LOCK: std::sync::LazyLock<tokio::sync::Mutex<()>> =
    std::sync::LazyLock::new(|| tokio::sync::Mutex::new(()));
