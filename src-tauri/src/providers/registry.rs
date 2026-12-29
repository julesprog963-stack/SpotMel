use crate::commands::strip_accents_lower;
use crate::db::Database;
use crate::models::{
    AlbumDetail, ArtistDetail, AudioMatchCandidate, MetadataProviderId, PlaylistDetail,
    PlaylistSummary, SearchResult, Track,
};
use crate::providers::piped::PipedInvidiousAudioSource;
use crate::providers::spotify::SpotifyClient;
use crate::providers::traits::{AudioSearchQuery, AudioSourceProvider, BoxFuture, MetadataProvider};
use crate::providers::ytmusic::YtMusicClient;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

/// Central registry of catalog metadata providers keyed by `MetadataProviderId`.
#[derive(Clone, Default)]
pub struct ProviderRegistry {
    providers: HashMap<MetadataProviderId, Arc<dyn MetadataProvider>>,
}

impl ProviderRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_defaults(db: Database, spotify: SpotifyClient, ytmusic: YtMusicClient) -> Self {
        Self::new()
            .register(Arc::new(spotify))
            .register(Arc::new(ytmusic))
            .register(Arc::new(LocalMetadataProvider::new(db)))
    }

    pub fn register(mut self, provider: Arc<dyn MetadataProvider>) -> Self {
        self.providers.insert(provider.id(), provider);
        self
    }

    pub fn get(&self, id: MetadataProviderId) -> Result<Arc<dyn MetadataProvider>, String> {
        self.providers
            .get(&id)
            .cloned()
            .ok_or_else(|| format!("Proveedor de metadatos no registrado: {}", id.as_str()))
    }

    pub async fn search(
        &self,
        provider: MetadataProviderId,
        query: &str,
    ) -> Result<SearchResult, String> {
        self.get(provider)?.search(query).await
    }

    pub async fn get_album(
        &self,
        provider: MetadataProviderId,
        id: &str,
    ) -> Result<AlbumDetail, String> {
        self.get(provider)?.get_album(id).await
    }

    pub async fn get_playlist(
        &self,
        provider: MetadataProviderId,
        id: &str,
    ) -> Result<PlaylistDetail, String> {
        self.get(provider)?.get_playlist(id).await
    }

    pub async fn get_artist(
        &self,
        provider: MetadataProviderId,
        id_or_name: &str,
    ) -> Result<ArtistDetail, String> {
        self.get(provider)?.get_artist(id_or_name).await
    }

    pub async fn get_user_playlists(
        &self,
        provider: MetadataProviderId,
    ) -> Result<Vec<PlaylistSummary>, String> {
        self.get(provider)?.get_user_playlists().await
    }
}

/// Ordered fallback chain of `AudioSourceProvider`s used by `AudioResolver`.
#[derive(Clone)]
pub struct AudioSourceChain {
    sources: Vec<Arc<dyn AudioSourceProvider>>,
}

impl AudioSourceChain {
    pub fn from_sources(sources: Vec<Arc<dyn AudioSourceProvider>>) -> Self {
        Self { sources }
    }

    pub fn default_youtube(ytmusic: YtMusicClient) -> Self {
        let http = ytmusic.http_client();
        Self::from_sources(vec![
            Arc::new(YtMusicSongsSource::new(ytmusic.clone())),
            Arc::new(YtMusicIntlSongsSource::new(ytmusic.clone())),
            Arc::new(YtMusicBroadSearchSource::new(ytmusic.clone())),
            Arc::new(YouTubeWebAudioSource::new(ytmusic)),
            Arc::new(PipedInvidiousAudioSource::new(http)),
        ])
    }

    pub fn sources(&self) -> &[Arc<dyn AudioSourceProvider>] {
        &self.sources
    }
}

// ---------------------------------------------------------------------------
// MetadataProvider implementations for built-in providers
// ---------------------------------------------------------------------------

impl MetadataProvider for SpotifyClient {
    fn id(&self) -> MetadataProviderId {
        MetadataProviderId::Spotify
    }

    fn search<'a>(&'a self, query: &'a str) -> BoxFuture<'a, Result<SearchResult, String>> {
        Box::pin(SpotifyClient::search(self, query))
    }

    fn get_playlist<'a>(&'a self, id: &'a str) -> BoxFuture<'a, Result<PlaylistDetail, String>> {
        Box::pin(SpotifyClient::get_playlist(self, id))
    }

    fn get_album<'a>(&'a self, id: &'a str) -> BoxFuture<'a, Result<AlbumDetail, String>> {
        Box::pin(SpotifyClient::get_album(self, id))
    }

    fn get_artist<'a>(
        &'a self,
        id_or_name: &'a str,
    ) -> BoxFuture<'a, Result<ArtistDetail, String>> {
        Box::pin(SpotifyClient::get_artist(self, id_or_name))
    }

    fn get_user_playlists<'a>(&'a self) -> BoxFuture<'a, Result<Vec<PlaylistSummary>, String>> {
        Box::pin(SpotifyClient::get_user_playlists(self))
    }
}

impl MetadataProvider for YtMusicClient {
    fn id(&self) -> MetadataProviderId {
        MetadataProviderId::Ytmusic
    }

    fn search<'a>(&'a self, query: &'a str) -> BoxFuture<'a, Result<SearchResult, String>> {
        Box::pin(YtMusicClient::search(self, query))
    }

    fn get_playlist<'a>(&'a self, id: &'a str) -> BoxFuture<'a, Result<PlaylistDetail, String>> {
        Box::pin(YtMusicClient::get_playlist(self, id))
    }

    fn get_album<'a>(&'a self, id: &'a str) -> BoxFuture<'a, Result<AlbumDetail, String>> {
        Box::pin(YtMusicClient::get_album(self, id))
    }

    fn get_artist<'a>(
        &'a self,
        id_or_name: &'a str,
    ) -> BoxFuture<'a, Result<ArtistDetail, String>> {
        Box::pin(YtMusicClient::get_artist(self, id_or_name))
    }

    fn get_user_playlists<'a>(&'a self) -> BoxFuture<'a, Result<Vec<PlaylistSummary>, String>> {
        Box::pin(YtMusicClient::get_user_playlists(self))
    }
}

#[derive(Clone)]
pub struct LocalMetadataProvider {
    db: Database,
}

impl LocalMetadataProvider {
    pub fn new(db: Database) -> Self {
        Self { db }
    }
}

impl MetadataProvider for LocalMetadataProvider {
    fn id(&self) -> MetadataProviderId {
        MetadataProviderId::Local
    }

    fn search<'a>(&'a self, query: &'a str) -> BoxFuture<'a, Result<SearchResult, String>> {
        let q = strip_accents_lower(query);
        let db = self.db.clone();
        Box::pin(async move {
            let tracks = db
                .list_local_tracks()
                .into_iter()
                .filter(|t| {
                    strip_accents_lower(&t.title).contains(&q)
                        || strip_accents_lower(&t.artists_display()).contains(&q)
                        || t.album
                            .as_ref()
                            .map(|a| strip_accents_lower(&a.name).contains(&q))
                            .unwrap_or(false)
                })
                .collect();
            Ok(SearchResult {
                provider: MetadataProviderId::Local,
                tracks,
                albums: vec![],
                artists: vec![],
                playlists: vec![],
            })
        })
    }

    fn get_playlist<'a>(&'a self, id: &'a str) -> BoxFuture<'a, Result<PlaylistDetail, String>> {
        let db = self.db.clone();
        let id = id.to_string();
        Box::pin(async move { db.get_local_playlist(&id) })
    }

    fn get_album<'a>(&'a self, _id: &'a str) -> BoxFuture<'a, Result<AlbumDetail, String>> {
        Box::pin(async { Err("Álbum local no soportado por ID".to_string()) })
    }

    fn get_artist<'a>(
        &'a self,
        _id_or_name: &'a str,
    ) -> BoxFuture<'a, Result<ArtistDetail, String>> {
        Box::pin(async { Err("Artista local no soportado por ID".to_string()) })
    }

    fn get_user_playlists<'a>(&'a self) -> BoxFuture<'a, Result<Vec<PlaylistSummary>, String>> {
        let db = self.db.clone();
        Box::pin(async move { Ok(db.list_local_playlists()) })
    }
}

// ---------------------------------------------------------------------------
// Built-in AudioSourceProvider adapters (ordered fallback chain)
// ---------------------------------------------------------------------------

struct YtMusicSongsSource {
    ytmusic: YtMusicClient,
}

impl YtMusicSongsSource {
    fn new(ytmusic: YtMusicClient) -> Self {
        Self { ytmusic }
    }
}

impl AudioSourceProvider for YtMusicSongsSource {
    fn id(&self) -> &'static str {
        "ytmusic_songs"
    }

    fn search_tracks<'a>(
        &'a self,
        query: &'a AudioSearchQuery,
    ) -> BoxFuture<'a, Result<Vec<Track>, String>> {
        Box::pin(async move {
            let mut seen_ids = HashSet::new();
            let mut out = Vec::new();
            let mut strong_studio_found = false;
            for q in &query.primary_queries {
                if let Ok(results) = self.ytmusic.search_songs(q).await {
                    for r in results {
                        if !seen_ids.insert(r.id.clone()) {
                            continue;
                        }
                        if !strong_studio_found
                            && crate::resolver::score_candidate(&query.track, &r).confidence >= 0.90
                        {
                            strong_studio_found = true;
                        }
                        out.push(r);
                    }
                }
                if strong_studio_found && out.len() >= 3 {
                    break;
                }
            }
            Ok(out)
        })
    }
}

struct YtMusicIntlSongsSource {
    ytmusic: YtMusicClient,
}

impl YtMusicIntlSongsSource {
    fn new(ytmusic: YtMusicClient) -> Self {
        Self { ytmusic }
    }
}

impl AudioSourceProvider for YtMusicIntlSongsSource {
    fn id(&self) -> &'static str {
        "ytmusic_us_en"
    }

    fn should_run(&self, existing: &[AudioMatchCandidate]) -> bool {
        !existing.iter().any(|c| c.confidence >= 0.85)
    }

    fn search_tracks<'a>(
        &'a self,
        query: &'a AudioSearchQuery,
    ) -> BoxFuture<'a, Result<Vec<Track>, String>> {
        Box::pin(async move {
            if query.intl_query.is_empty() {
                return Ok(Vec::new());
            }
            self.ytmusic
                .search_songs_with_locale(&query.intl_query, "US", "en")
                .await
        })
    }
}

struct YtMusicBroadSearchSource {
    ytmusic: YtMusicClient,
}

impl YtMusicBroadSearchSource {
    fn new(ytmusic: YtMusicClient) -> Self {
        Self { ytmusic }
    }
}

impl AudioSourceProvider for YtMusicBroadSearchSource {
    fn id(&self) -> &'static str {
        "ytmusic_broad"
    }

    fn confidence_penalty(&self) -> f32 {
        0.06
    }

    fn should_run(&self, existing: &[AudioMatchCandidate]) -> bool {
        existing.iter().filter(|c| c.confidence >= 0.75).count() < 3
    }

    fn search_tracks<'a>(
        &'a self,
        query: &'a AudioSearchQuery,
    ) -> BoxFuture<'a, Result<Vec<Track>, String>> {
        Box::pin(async move {
            let mut seen = HashSet::new();
            let mut out = Vec::new();
            for q in &query.broad_queries {
                if let Ok(res) = self.ytmusic.search(q).await {
                    for r in res.tracks {
                        if seen.insert(r.id.clone()) {
                            out.push(r);
                        }
                    }
                }
            }
            Ok(out)
        })
    }
}

struct YouTubeWebAudioSource {
    ytmusic: YtMusicClient,
}

impl YouTubeWebAudioSource {
    fn new(ytmusic: YtMusicClient) -> Self {
        Self { ytmusic }
    }
}

impl AudioSourceProvider for YouTubeWebAudioSource {
    fn id(&self) -> &'static str {
        "youtube_web"
    }

    fn confidence_penalty(&self) -> f32 {
        0.08
    }

    fn should_run(&self, existing: &[AudioMatchCandidate]) -> bool {
        !existing.iter().any(|c| c.confidence >= 0.75)
    }

    fn search_tracks<'a>(
        &'a self,
        query: &'a AudioSearchQuery,
    ) -> BoxFuture<'a, Result<Vec<Track>, String>> {
        Box::pin(async move {
            if query.web_query.is_empty() {
                return Ok(Vec::new());
            }
            let results = self.ytmusic.search_youtube_web(&query.web_query).await?;
            Ok(results.into_iter().take(12).collect())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{ArtistRef, Track};
    use crate::resolver::AudioResolver;
    use std::sync::atomic::{AtomicUsize, Ordering};

    struct FakeMetadataProvider {
        id: MetadataProviderId,
        track_title: String,
    }

    impl MetadataProvider for FakeMetadataProvider {
        fn id(&self) -> MetadataProviderId {
            self.id
        }

        fn search<'a>(&'a self, _query: &'a str) -> BoxFuture<'a, Result<SearchResult, String>> {
            let id = self.id;
            let title = self.track_title.clone();
            Box::pin(async move {
                Ok(SearchResult {
                    provider: id,
                    tracks: vec![mk_track("fake1", id, &title, "Artist", 200_000)],
                    albums: vec![],
                    artists: vec![],
                    playlists: vec![],
                })
            })
        }

        fn get_playlist<'a>(
            &'a self,
            _id: &'a str,
        ) -> BoxFuture<'a, Result<PlaylistDetail, String>> {
            Box::pin(async { Err("unused".into()) })
        }

        fn get_album<'a>(&'a self, id: &'a str) -> BoxFuture<'a, Result<AlbumDetail, String>> {
            let pid = self.id;
            let title = self.track_title.clone();
            let id = id.to_string();
            Box::pin(async move {
                Ok(AlbumDetail {
                    summary: crate::models::AlbumSummary {
                        id,
                        provider: pid,
                        title,
                        artists: vec![ArtistRef {
                            id: String::new(),
                            name: "Artist".into(),
                        }],
                        cover_url: None,
                        release_date: None,
                    },
                    tracks: vec![],
                })
            })
        }

        fn get_artist<'a>(
            &'a self,
            _id_or_name: &'a str,
        ) -> BoxFuture<'a, Result<ArtistDetail, String>> {
            Box::pin(async { Err("unused".into()) })
        }

        fn get_user_playlists<'a>(
            &'a self,
        ) -> BoxFuture<'a, Result<Vec<PlaylistSummary>, String>> {
            Box::pin(async { Ok(vec![]) })
        }
    }

    struct MockAudioSource {
        id: &'static str,
        penalty: f32,
        skip_above: Option<f32>,
        calls: Arc<AtomicUsize>,
        result: Result<Vec<Track>, String>,
    }

    impl AudioSourceProvider for MockAudioSource {
        fn id(&self) -> &'static str {
            self.id
        }

        fn confidence_penalty(&self) -> f32 {
            self.penalty
        }

        fn should_run(&self, existing: &[AudioMatchCandidate]) -> bool {
            match self.skip_above {
                Some(thresh) => !existing.iter().any(|c| c.confidence >= thresh),
                None => true,
            }
        }

        fn search_tracks<'a>(
            &'a self,
            _query: &'a AudioSearchQuery,
        ) -> BoxFuture<'a, Result<Vec<Track>, String>> {
            self.calls.fetch_add(1, Ordering::SeqCst);
            let res = self.result.clone();
            Box::pin(async move { res })
        }
    }

    fn mk_track(
        id: &str,
        provider: MetadataProviderId,
        title: &str,
        artist: &str,
        duration_ms: u64,
    ) -> Track {
        Track {
            id: id.to_string(),
            provider,
            title: title.to_string(),
            artists: vec![ArtistRef {
                id: String::new(),
                name: artist.to_string(),
            }],
            album: None,
            duration_ms,
            cover_url: None,
            isrc: None,
            explicit: false,
            external_uri: None,
            local_path: None,
            local_folder: None,
            yt_video_id: None,
        }
    }

    fn temp_db(tag: &str) -> (Database, std::path::PathBuf) {
        let base = std::env::temp_dir().join(format!(
            "spotmel_provider_test_{tag}_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let app = base.join("app");
        let dl = base.join("dl");
        std::fs::create_dir_all(&app).unwrap();
        std::fs::create_dir_all(&dl).unwrap();
        let db = Database::open(&app, dl).unwrap();
        (db, base)
    }

    #[tokio::test]
    async fn provider_registry_routes_and_rejects_unregistered() {
        let reg = ProviderRegistry::new().register(Arc::new(FakeMetadataProvider {
            id: MetadataProviderId::Spotify,
            track_title: "Dancing Queen".into(),
        }));
        let res = reg
            .search(MetadataProviderId::Spotify, "dancing queen")
            .await
            .expect("registered search");
        assert_eq!(res.tracks.len(), 1);
        assert_eq!(res.tracks[0].title, "Dancing Queen");

        let album = reg
            .get_album(MetadataProviderId::Spotify, "alb1")
            .await
            .expect("registered album");
        assert_eq!(album.summary.id, "alb1");

        let err = reg.search(MetadataProviderId::Ytmusic, "x").await;
        assert!(err.is_err());
    }

    #[tokio::test]
    async fn resolver_falls_back_when_primary_audio_source_fails_and_skips_when_strong() {
        let (db, base) = temp_db("fallback");
        let target = mk_track(
            "sp_abba",
            MetadataProviderId::Spotify,
            "Dancing Queen",
            "ABBA",
            231_000,
        );

        let primary_calls = Arc::new(AtomicUsize::new(0));
        let fallback_calls = Arc::new(AtomicUsize::new(0));
        let third_calls = Arc::new(AtomicUsize::new(0));

        let chain = AudioSourceChain::from_sources(vec![
            Arc::new(MockAudioSource {
                id: "primary_down",
                penalty: 0.0,
                skip_above: None,
                calls: primary_calls.clone(),
                result: Err("upstream 503".into()),
            }),
            Arc::new(MockAudioSource {
                id: "secondary_ok",
                penalty: 0.0,
                skip_above: Some(0.85),
                calls: fallback_calls.clone(),
                result: Ok(vec![mk_track(
                    "YkLLcIKhJ64",
                    MetadataProviderId::Ytmusic,
                    "Dancing Queen",
                    "ABBA - Topic",
                    231_000,
                )]),
            }),
            Arc::new(MockAudioSource {
                id: "third_skipped",
                penalty: 0.08,
                skip_above: Some(0.75),
                calls: third_calls.clone(),
                result: Ok(vec![mk_track(
                    "other123456",
                    MetadataProviderId::Ytmusic,
                    "Dancing Queen",
                    "ABBA",
                    231_000,
                )]),
            }),
        ]);

        let resolver = AudioResolver::with_sources(db, chain);
        let matched = resolver.resolve_match(&target).await.expect("fallback match");
        assert_eq!(matched.video_id, "YkLLcIKhJ64");
        assert_eq!(primary_calls.load(Ordering::SeqCst), 1);
        assert_eq!(fallback_calls.load(Ordering::SeqCst), 1);
        assert_eq!(
            third_calls.load(Ordering::SeqCst),
            0,
            "third source must be skipped once a strong >= 0.75 match exists"
        );

        // Second call hits SQLite cache without invoking any source.
        let cached = resolver.resolve_match(&target).await.expect("cached match");
        assert_eq!(cached.video_id, "YkLLcIKhJ64");
        assert_eq!(primary_calls.load(Ordering::SeqCst), 1);
        assert_eq!(fallback_calls.load(Ordering::SeqCst), 1);

        let _ = std::fs::remove_dir_all(&base);
    }

    #[tokio::test]
    async fn resolver_retries_large_duration_mismatch_once_and_persists_flag() {
        let (db, base) = temp_db("dur_retry");
        let target = mk_track(
            "sp_cran",
            MetadataProviderId::Spotify,
            "When You're Gone",
            "The Cranberries",
            232_000,
        );
        // Seed a stale cached match with >60s duration mismatch (confidence 0.55 >= 0.45).
        let stale = AudioMatchCandidate {
            video_id: "xkbVRGxsd8E".into(),
            title: "When You're Gone".into(),
            uploader: "The Cranberries - Topic".into(),
            duration_ms: 297_000,
            thumbnail_url: None,
            confidence: 0.55,
            is_topic_channel: true,
            user_pinned: false,
        };
        db.save_track_match(MetadataProviderId::Spotify, "sp_cran", &stale)
            .unwrap();

        let calls = Arc::new(AtomicUsize::new(0));
        let chain = AudioSourceChain::from_sources(vec![Arc::new(MockAudioSource {
            id: "mock_exact",
            penalty: 0.0,
            skip_above: None,
            calls: calls.clone(),
            result: Ok(vec![mk_track(
                "exact123456",
                MetadataProviderId::Ytmusic,
                "When You're Gone",
                "The Cranberries - Topic",
                233_000,
            )]),
        })]);

        let resolver = AudioResolver::with_sources(db, chain);
        let first = resolver.resolve_match(&target).await.expect("one-shot retry");
        assert_eq!(first.video_id, "exact123456");
        assert_eq!(calls.load(Ordering::SeqCst), 1);

        // Next call must NOT retry again.
        let second = resolver.resolve_match(&target).await.expect("cached winner");
        assert_eq!(second.video_id, "exact123456");
        assert_eq!(calls.load(Ordering::SeqCst), 1);

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn default_audio_source_chain_includes_independent_piped_invidious_fallback() {
        let (db, base) = temp_db("chain_ids");
        let ytm = YtMusicClient::new(db, reqwest::Client::new());
        let chain = AudioSourceChain::default_youtube(ytm);
        let ids: Vec<&str> = chain.sources().iter().map(|s| s.id()).collect();
        assert_eq!(
            ids,
            vec![
                "ytmusic_songs",
                "ytmusic_us_en",
                "ytmusic_broad",
                "youtube_web",
                "piped_invidious",
            ]
        );
        let _ = std::fs::remove_dir_all(&base);
    }
}
