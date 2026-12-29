use crate::models::{
    AlbumDetail, ArtistDetail, AudioMatchCandidate, MetadataProviderId, PlaylistDetail,
    PlaylistSummary, SearchResult, Track,
};
use std::future::Future;
use std::pin::Pin;

pub type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// Structured queries derived once from a target `Track` so every `AudioSourceProvider`
/// can apply its own lookup strategy without duplicating text normalization.
#[derive(Debug, Clone)]
pub struct AudioSearchQuery {
    pub track: Track,
    pub primary_queries: Vec<String>,
    pub intl_query: String,
    pub broad_queries: Vec<String>,
    pub web_query: String,
}

/// Decoupled catalog/metadata contract implemented by Spotify, YouTube Music, Local library,
/// and any future provider (e.g. Deezer, Jellyfin, Subsonic).
pub trait MetadataProvider: Send + Sync {
    fn id(&self) -> MetadataProviderId;

    fn search<'a>(&'a self, query: &'a str) -> BoxFuture<'a, Result<SearchResult, String>>;

    fn get_playlist<'a>(&'a self, id: &'a str) -> BoxFuture<'a, Result<PlaylistDetail, String>>;

    fn get_album<'a>(&'a self, id: &'a str) -> BoxFuture<'a, Result<AlbumDetail, String>>;

    fn get_artist<'a>(&'a self, id_or_name: &'a str) -> BoxFuture<'a, Result<ArtistDetail, String>>;

    fn get_user_playlists<'a>(&'a self) -> BoxFuture<'a, Result<Vec<PlaylistSummary>, String>>;
}

/// Decoupled audio-candidate discovery contract used by `AudioResolver`.
/// Sources are evaluated in priority order inside `AudioSourceChain`, allowing
/// automatic fallback (e.g. YT Music -> YT Music US/en -> YT Music broad -> YouTube WEB -> Piped)
/// and offline unit testing with mock sources.
pub trait AudioSourceProvider: Send + Sync {
    fn id(&self) -> &'static str;

    /// Optional confidence adjustment applied after scoring candidates from this source.
    fn confidence_penalty(&self) -> f32 {
        0.0
    }

    /// Gate deciding whether this source should run given candidates already scored by
    /// higher-priority sources in the chain.
    fn should_run(&self, existing: &[AudioMatchCandidate]) -> bool {
        let _ = existing;
        true
    }

    fn search_tracks<'a>(
        &'a self,
        query: &'a AudioSearchQuery,
    ) -> BoxFuture<'a, Result<Vec<Track>, String>>;
}
