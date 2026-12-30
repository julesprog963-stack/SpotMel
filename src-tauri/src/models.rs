use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MetadataProviderId {
    Spotify,
    Ytmusic,
    Local,
}

impl MetadataProviderId {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Spotify => "spotify",
            Self::Ytmusic => "ytmusic",
            Self::Local => "local",
        }
    }

    pub fn from_str(s: &str) -> Self {
        match s.to_lowercase().as_str() {
            "spotify" => Self::Spotify,
            "local" => Self::Local,
            _ => Self::Ytmusic,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ArtistRef {
    pub id: String,
    pub name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AlbumRef {
    pub id: String,
    pub name: String,
    pub cover_url: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Track {
    pub id: String,
    pub provider: MetadataProviderId,
    pub title: String,
    pub artists: Vec<ArtistRef>,
    pub album: Option<AlbumRef>,
    pub duration_ms: u64,
    pub cover_url: Option<String>,
    pub isrc: Option<String>,
    pub explicit: bool,
    pub external_uri: Option<String>,
    pub local_path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub local_folder: Option<String>,
    pub yt_video_id: Option<String>,
}

impl Track {
    pub fn key(&self) -> String {
        format!("{}:{}", self.provider.as_str(), self.id)
    }

    pub fn primary_artist(&self) -> &str {
        self.artists
            .first()
            .map(|a| a.name.as_str())
            .unwrap_or("Artista desconocido")
    }

    pub fn artists_display(&self) -> String {
        if self.artists.is_empty() {
            "Artista desconocido".to_string()
        } else {
            self.artists
                .iter()
                .map(|a| a.name.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlaylistSummary {
    pub id: String,
    pub provider: MetadataProviderId,
    pub name: String,
    pub description: Option<String>,
    pub owner: Option<String>,
    pub cover_url: Option<String>,
    pub track_count: Option<u32>,
    pub is_local: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlaylistDetail {
    pub summary: PlaylistSummary,
    pub tracks: Vec<Track>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AlbumSummary {
    pub id: String,
    pub provider: MetadataProviderId,
    pub title: String,
    pub artists: Vec<ArtistRef>,
    pub cover_url: Option<String>,
    pub release_date: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AlbumDetail {
    pub summary: AlbumSummary,
    pub tracks: Vec<Track>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ArtistSummary {
    pub id: String,
    pub provider: MetadataProviderId,
    pub name: String,
    pub cover_url: Option<String>,
    pub subtitle: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ArtistDetail {
    pub summary: ArtistSummary,
    pub top_tracks: Vec<Track>,
    pub albums: Vec<AlbumSummary>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(tag = "kind", content = "item")]
pub enum BrowseCard {
    Playlist(PlaylistSummary),
    Album(AlbumSummary),
    Artist(ArtistSummary),
    Track(Track),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BrowseSection {
    pub title: String,
    pub items: Vec<BrowseCard>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchResult {
    pub provider: MetadataProviderId,
    pub tracks: Vec<Track>,
    pub albums: Vec<AlbumSummary>,
    pub artists: Vec<ArtistSummary>,
    pub playlists: Vec<PlaylistSummary>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AudioMatchCandidate {
    pub video_id: String,
    pub title: String,
    pub uploader: String,
    pub duration_ms: u64,
    pub thumbnail_url: Option<String>,
    pub confidence: f32,
    pub is_topic_channel: bool,
    pub user_pinned: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LyricLine {
    pub time_ms: Option<u64>,
    pub text: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LyricsData {
    pub synced: bool,
    pub lines: Vec<LyricLine>,
    pub plain: Option<String>,
    pub source: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LyricsTranslation {
    pub target_lang: String,
    pub detected_lang: Option<String>,
    pub same_language: bool,
    pub lines: Vec<Option<String>>,
    pub source: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadEntry {
    pub track_key: String,
    pub provider: MetadataProviderId,
    pub track_id: String,
    pub title: String,
    pub artist: String,
    pub album: Option<String>,
    pub cover_url: Option<String>,
    pub duration_ms: u64,
    pub file_path: String,
    pub format: String,
    pub file_size: u64,
    pub status: String,
    pub progress: f32,
    pub created_at: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ShuffleMode {
    Off,
    Classic,
    FewerRepeats,
    SmartShuffle,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RepeatMode {
    Off,
    Context,
    Track,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PlaybackStatus {
    Stopped,
    Loading,
    Playing,
    Paused,
    Error,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QueueItem {
    pub uid: String,
    pub track: Track,
    pub queued_by: Option<String>,
    pub is_smart_rec: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppSettings {
    pub metadata_provider: MetadataProviderId,
    pub spotify_client_id: String,
    pub spotify_logged_in: bool,
    pub spotify_user_name: Option<String>,
    pub spotify_user_image: Option<String>,
    pub ytmusic_logged_in: bool,
    pub ytmusic_user_name: Option<String>,
    pub ytmusic_user_image: Option<String>,
    pub local_user_name: Option<String>,
    pub local_user_bio: Option<String>,
    pub local_user_avatar: Option<String>,
    pub audio_quality: String,
    pub download_dir: String,
    pub local_music_dirs: Vec<String>,
    pub offline_mode: bool,
    pub auto_download_liked: bool,
    pub download_only_wifi: bool,
    pub shuffle_preference: ShuffleMode,
    pub autoplay: bool,
    pub gapless: bool,
    pub crossfade_secs: u8,
    pub normalize_volume: bool,
    pub minimize_to_tray: bool,
    pub eq_preset: String,
    pub eq_bands: Vec<f32>,
    pub theme_style: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct JamParticipant {
    pub id: String,
    pub name: String,
    pub is_host: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct JamState {
    pub active: bool,
    pub is_host: bool,
    pub room_code: Option<String>,
    pub connect_url: Option<String>,
    pub display_name: String,
    pub participants: Vec<JamParticipant>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlayerStateSnapshot {
    pub seq: u64,
    pub current_track: Option<Track>,
    pub status: PlaybackStatus,
    pub position_ms: u64,
    pub duration_ms: u64,
    pub volume: u8,
    pub muted: bool,
    pub shuffle_mode: ShuffleMode,
    pub repeat_mode: RepeatMode,
    pub offline_mode: bool,
    pub autoplay: bool,
    pub gapless: bool,
    pub crossfade_secs: u8,
    pub normalize_volume: bool,
    pub eq_preset: String,
    pub eq_bands: Vec<f32>,
    pub next_in_queue: Vec<QueueItem>,
    pub context_queue: Vec<QueueItem>,
    pub history: Vec<QueueItem>,
    pub context_label: Option<String>,
    pub context_uri: Option<String>,
    pub active_source: Option<AudioMatchCandidate>,
    pub jam: JamState,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SpotifyUserProfile {
    pub id: String,
    pub display_name: String,
    pub image_url: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RankedTrackStat {
    pub track: Track,
    pub play_count: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RankedArtistStat {
    pub name: String,
    pub play_count: u32,
    pub cover_url: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RankedAlbumStat {
    pub name: String,
    pub artist: String,
    pub cover_url: Option<String>,
    pub play_count: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProfileStats {
    pub range: String,
    pub total_plays: u32,
    pub total_minutes: u32,
    pub unique_tracks: u32,
    pub unique_artists: u32,
    pub liked_count: u32,
    pub downloaded_count: u32,
    pub peak_hour: u8,
    pub active_days: u32,
    pub streak_days: u32,
    pub vibe_code: String,
    pub top_tracks: Vec<RankedTrackStat>,
    pub top_artists: Vec<RankedArtistStat>,
    pub top_albums: Vec<RankedAlbumStat>,
    pub top_mp3_skin: Option<String>,
    pub top_mp3_skin_count: u32,
    pub top_backdrop: Option<String>,
    pub top_backdrop_count: u32,
    pub top_theme: Option<String>,
    pub monthly_plays: Vec<u32>,
    pub available_months: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExternalOpenResult {
    pub kind: String,
    pub provider: MetadataProviderId,
    pub id: String,
    pub title: Option<String>,
    pub subtitle: Option<String>,
    pub player_state: Option<PlayerStateSnapshot>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GoogleSyncStatus {
    pub connected: bool,
    pub email: Option<String>,
    pub name: Option<String>,
    pub avatar_url: Option<String>,
    pub auto_sync: bool,
    pub last_sync_at: Option<i64>,
    pub last_sync_device: Option<String>,
    pub has_remote_backup: bool,
    pub remote_modified_at: Option<String>,
    pub client_id: String,
    pub has_client_secret: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupImportSummary {
    pub liked_added: u32,
    pub playlists_merged: u32,
    pub events_added: u32,
    pub matches_merged: u32,
    pub profile_updated: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupProfile {
    pub local_user_name: Option<String>,
    pub local_user_bio: Option<String>,
    pub local_user_avatar: Option<String>,
    #[serde(default)]
    pub updated_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupLikedTrack {
    pub track: Track,
    #[serde(default)]
    pub liked_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupPlaylistRecord {
    pub id: String,
    pub name: String,
    pub description: Option<String>,
    pub tracks: Vec<Track>,
    #[serde(default)]
    pub updated_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupTrackMatch {
    pub provider: String,
    pub track_id: String,
    pub youtube_id: String,
    pub title: String,
    pub uploader: String,
    pub duration_ms: u64,
    pub thumbnail_url: Option<String>,
    pub confidence: f32,
    pub user_pinned: bool,
    #[serde(default)]
    pub updated_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupPlayHistory {
    pub track_key: String,
    pub play_count: i64,
    pub last_played_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupPlayEvent {
    pub track_key: String,
    pub title: String,
    pub artist: String,
    pub album: Option<String>,
    pub cover_url: Option<String>,
    pub duration_ms: i64,
    pub played_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupUsageEvent {
    pub kind: String,
    pub value: String,
    pub used_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupLikedTombstone {
    pub track_key: String,
    #[serde(default)]
    pub track_sig: String,
    pub unliked_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupPendingSpotifySync {
    pub track: Track,
    pub desired_liked: bool,
    pub updated_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SpotMelBackupPayload {
    pub schema_version: u32,
    pub exported_at: i64,
    pub device_name: String,
    #[serde(default)]
    pub profile: BackupProfile,
    #[serde(default)]
    pub safe_settings: std::collections::HashMap<String, String>,
    #[serde(default)]
    pub liked_tracks: Vec<BackupLikedTrack>,
    #[serde(default)]
    pub liked_tombstones: Vec<BackupLikedTombstone>,
    #[serde(default)]
    pub pending_spotify_sync: Vec<BackupPendingSpotifySync>,
    #[serde(default)]
    pub playlists: Vec<BackupPlaylistRecord>,
    #[serde(default)]
    pub synced_collections: Vec<String>,
    #[serde(default)]
    pub track_matches: Vec<BackupTrackMatch>,
    #[serde(default)]
    pub play_history: Vec<BackupPlayHistory>,
    #[serde(default)]
    pub play_events: Vec<BackupPlayEvent>,
    #[serde(default)]
    pub usage_events: Vec<BackupUsageEvent>,
    #[serde(default)]
    pub cached_spotify_playlist_summaries: Vec<PlaylistSummary>,
    #[serde(default)]
    pub cached_spotify_playlists: Vec<PlaylistDetail>,
    #[serde(default)]
    pub cached_spotify_likes: Vec<Track>,
    #[serde(default)]
    pub cached_ytmusic_playlist_summaries: Vec<PlaylistSummary>,
    #[serde(default)]
    pub cached_ytmusic_playlists: Vec<PlaylistDetail>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RadioMataloBucket {
    Favorite,
    DeepCut,
    NewArtist,
    Similar,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RadioMataloVibe {
    Mix,
    New,
    Deep,
    Chill,
}

impl RadioMataloVibe {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Mix => "mix",
            Self::New => "new",
            Self::Deep => "deep",
            Self::Chill => "chill",
        }
    }

    pub fn from_str(s: &str) -> Self {
        match s.trim().to_lowercase().as_str() {
            "new" => Self::New,
            "deep" => Self::Deep,
            "chill" => Self::Chill,
            _ => Self::Mix,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RadioMataloItem {
    pub track: Track,
    pub bucket: RadioMataloBucket,
    pub reason_code: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason_arg: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RadioMataloCounts {
    pub favorite: usize,
    pub deep_cut: usize,
    pub new_artist: usize,
    pub similar: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RadioMataloStation {
    pub vibe: RadioMataloVibe,
    pub generated_at: i64,
    pub updated_ago_secs: i64,
    pub items: Vec<RadioMataloItem>,
    pub counts: RadioMataloCounts,
    pub offline: bool,
    pub stale: bool,
}
