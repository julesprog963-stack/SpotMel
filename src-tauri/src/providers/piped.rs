use crate::models::{ArtistRef, AudioMatchCandidate, MetadataProviderId, Track};
use crate::providers::traits::{AudioSearchQuery, AudioSourceProvider, BoxFuture};
use reqwest::Client;
use serde_json::Value;
use std::collections::HashSet;
use std::time::Duration;

const DEFAULT_PIPED_INSTANCES: &[&str] = &[
    "https://pipedapi.kavin.rocks",
    "https://pipedapi.adminforge.de",
    "https://api.piped.private.coffee",
];

const DEFAULT_INVIDIOUS_INSTANCES: &[&str] = &[
    "https://inv.nadeko.net",
    "https://invidious.nerdvpn.de",
    "https://yewtu.be",
];

const INSTANCE_TIMEOUT: Duration = Duration::from_millis(3500);
const MAX_CANDIDATES: usize = 12;

/// Independent federated audio-candidate source backed by public Piped and
/// Invidious search APIs. Only invoked when direct YouTube Music / YouTube Web
/// sources fail or fail to find a confident (`>= 0.72`) match.
#[derive(Clone)]
pub struct PipedInvidiousAudioSource {
    http: Client,
    piped_instances: Vec<String>,
    invidious_instances: Vec<String>,
    timeout: Duration,
}

impl PipedInvidiousAudioSource {
    pub fn new(http: Client) -> Self {
        Self::with_instances(
            http,
            DEFAULT_PIPED_INSTANCES
                .iter()
                .map(|s| (*s).to_string())
                .collect(),
            DEFAULT_INVIDIOUS_INSTANCES
                .iter()
                .map(|s| (*s).to_string())
                .collect(),
        )
    }

    pub fn with_instances(
        http: Client,
        piped_instances: Vec<String>,
        invidious_instances: Vec<String>,
    ) -> Self {
        Self {
            http,
            piped_instances,
            invidious_instances,
            timeout: INSTANCE_TIMEOUT,
        }
    }

    #[cfg(test)]
    pub fn with_timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }

    async fn query_piped(&self, base_url: &str, q: &str) -> Result<Vec<Track>, String> {
        let base = base_url.trim_end_matches('/');
        let url = format!("{base}/search");
        let resp = tokio::time::timeout(
            self.timeout,
            self.http
                .get(&url)
                .query(&[("q", q), ("filter", "music_songs")])
                .header("Accept", "application/json")
                .header("User-Agent", "SpotMel/1.0 (+https://github.com/julesprog963-stack/SpotMel)")
                .send(),
        )
        .await
        .map_err(|_| format!("timeout consultando Piped ({base})"))?
        .map_err(|e| format!("error de red Piped ({base}): {e}"))?;

        if !resp.status().is_success() {
            return Err(format!("Piped ({base}) HTTP {}", resp.status()));
        }

        let body = tokio::time::timeout(self.timeout, resp.json::<Value>())
            .await
            .map_err(|_| format!("timeout leyendo JSON de Piped ({base})"))?
            .map_err(|e| format!("JSON inválido Piped ({base}): {e}"))?;

        let tracks = parse_piped_search_json(&body);
        if tracks.is_empty() {
            return Err(format!("Piped ({base}) sin resultados utilizables"));
        }
        Ok(tracks)
    }

    async fn query_invidious(&self, base_url: &str, q: &str) -> Result<Vec<Track>, String> {
        let base = base_url.trim_end_matches('/');
        let url = format!("{base}/api/v1/search");
        let resp = tokio::time::timeout(
            self.timeout,
            self.http
                .get(&url)
                .query(&[("q", q), ("type", "video")])
                .header("Accept", "application/json")
                .header("User-Agent", "SpotMel/1.0 (+https://github.com/julesprog963-stack/SpotMel)")
                .send(),
        )
        .await
        .map_err(|_| format!("timeout consultando Invidious ({base})"))?
        .map_err(|e| format!("error de red Invidious ({base}): {e}"))?;

        if !resp.status().is_success() {
            return Err(format!("Invidious ({base}) HTTP {}", resp.status()));
        }

        let body = tokio::time::timeout(self.timeout, resp.json::<Value>())
            .await
            .map_err(|_| format!("timeout leyendo JSON de Invidious ({base})"))?
            .map_err(|e| format!("JSON inválido Invidious ({base}): {e}"))?;

        let tracks = parse_invidious_search_json(&body);
        if tracks.is_empty() {
            return Err(format!("Invidious ({base}) sin resultados utilizables"));
        }
        Ok(tracks)
    }
}

impl AudioSourceProvider for PipedInvidiousAudioSource {
    fn id(&self) -> &'static str {
        "piped_invidious"
    }

    fn confidence_penalty(&self) -> f32 {
        0.06
    }

    fn should_run(&self, existing: &[AudioMatchCandidate]) -> bool {
        !existing.iter().any(|c| c.confidence >= 0.72)
    }

    fn search_tracks<'a>(
        &'a self,
        query: &'a AudioSearchQuery,
    ) -> BoxFuture<'a, Result<Vec<Track>, String>> {
        Box::pin(async move {
            let needle = if !query.intl_query.trim().is_empty() {
                query.intl_query.trim()
            } else if !query.web_query.trim().is_empty() {
                query.web_query.trim()
            } else if let Some(first) = query.primary_queries.first() {
                first.trim()
            } else {
                return Ok(Vec::new());
            };

            let mut last_err = String::new();

            for base in &self.piped_instances {
                match self.query_piped(base, needle).await {
                    Ok(tracks) => return Ok(tracks.into_iter().take(MAX_CANDIDATES).collect()),
                    Err(e) => last_err = e,
                }
            }

            for base in &self.invidious_instances {
                match self.query_invidious(base, needle).await {
                    Ok(tracks) => return Ok(tracks.into_iter().take(MAX_CANDIDATES).collect()),
                    Err(e) => last_err = e,
                }
            }

            if last_err.is_empty() {
                Ok(Vec::new())
            } else {
                Err(last_err)
            }
        })
    }
}

fn is_valid_video_id(id: &str) -> bool {
    id.len() == 11
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

pub(crate) fn extract_video_id_from_piped_url(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if is_valid_video_id(trimmed) {
        return Some(trimmed.to_string());
    }
    let query_part = trimmed.split_once('?')?.1;
    for pair in query_part.split('&') {
        if let Some((k, v)) = pair.split_once('=') {
            if k == "v" {
                let id = v.split('#').next().unwrap_or(v).trim();
                if is_valid_video_id(id) {
                    return Some(id.to_string());
                }
            }
        }
    }
    None
}

fn extract_channel_id(raw_url: Option<&str>) -> String {
    let Some(path) = raw_url else {
        return String::new();
    };
    let tail = path.trim_end_matches('/').rsplit('/').next().unwrap_or("");
    if tail.starts_with("UC") {
        tail.to_string()
    } else {
        String::new()
    }
}

fn safe_https_thumb(url: Option<&str>, video_id: &str) -> Option<String> {
    url.map(str::trim)
        .filter(|u| u.starts_with("https://"))
        .map(|u| u.to_string())
        .or_else(|| Some(format!("https://i.ytimg.com/vi/{video_id}/hqdefault.jpg")))
}

pub(crate) fn parse_piped_search_json(val: &Value) -> Vec<Track> {
    let Some(items) = val.get("items").and_then(Value::as_array) else {
        return Vec::new();
    };
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for item in items {
        if let Some(kind) = item.get("type").and_then(Value::as_str) {
            if kind != "stream" {
                continue;
            }
        }
        if item
            .get("isShort")
            .and_then(Value::as_bool)
            .unwrap_or(false)
        {
            continue;
        }
        let duration_secs = item
            .get("duration")
            .and_then(Value::as_i64)
            .unwrap_or(0);
        if duration_secs <= 0 {
            continue;
        }
        let Some(video_id) = item
            .get("url")
            .and_then(Value::as_str)
            .and_then(extract_video_id_from_piped_url)
        else {
            continue;
        };
        if !seen.insert(video_id.clone()) {
            continue;
        }
        let Some(title) = item
            .get("title")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
        else {
            continue;
        };
        let uploader = item
            .get("uploaderName")
            .and_then(Value::as_str)
            .map(str::trim)
            .unwrap_or("");
        let channel_id = extract_channel_id(item.get("uploaderUrl").and_then(Value::as_str));
        let artists = if uploader.is_empty() {
            Vec::new()
        } else {
            vec![ArtistRef {
                id: channel_id,
                name: uploader.to_string(),
            }]
        };
        let cover_url = safe_https_thumb(item.get("thumbnail").and_then(Value::as_str), &video_id);
        out.push(Track {
            id: video_id.clone(),
            provider: MetadataProviderId::Ytmusic,
            title: title.to_string(),
            artists,
            album: None,
            duration_ms: (duration_secs as u64).saturating_mul(1000),
            cover_url,
            isrc: None,
            explicit: false,
            external_uri: Some(format!("https://music.youtube.com/watch?v={video_id}")),
            local_path: None,
            local_folder: None,
            yt_video_id: Some(video_id),
        });
    }
    out
}

pub(crate) fn parse_invidious_search_json(val: &Value) -> Vec<Track> {
    let Some(items) = val.as_array() else {
        return Vec::new();
    };
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for item in items {
        if let Some(kind) = item.get("type").and_then(Value::as_str) {
            if kind != "video" {
                continue;
            }
        }
        if item
            .get("liveNow")
            .and_then(Value::as_bool)
            .unwrap_or(false)
        {
            continue;
        }
        let duration_secs = item
            .get("lengthSeconds")
            .and_then(Value::as_i64)
            .unwrap_or(0);
        if duration_secs <= 0 {
            continue;
        }
        let Some(video_id) = item
            .get("videoId")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|id| is_valid_video_id(id))
            .map(ToString::to_string)
        else {
            continue;
        };
        if !seen.insert(video_id.clone()) {
            continue;
        }
        let Some(title) = item
            .get("title")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
        else {
            continue;
        };
        let author = item
            .get("author")
            .and_then(Value::as_str)
            .map(str::trim)
            .unwrap_or("");
        let author_id = item
            .get("authorId")
            .and_then(Value::as_str)
            .map(str::trim)
            .unwrap_or("");
        let artists = if author.is_empty() {
            Vec::new()
        } else {
            vec![ArtistRef {
                id: author_id.to_string(),
                name: author.to_string(),
            }]
        };
        let thumb_from_list = item
            .get("videoThumbnails")
            .and_then(Value::as_array)
            .and_then(|arr| {
                arr.iter()
                    .find(|t| t.get("quality").and_then(Value::as_str) == Some("high"))
                    .or_else(|| arr.first())
            })
            .and_then(|t| t.get("url").and_then(Value::as_str));
        let cover_url = safe_https_thumb(thumb_from_list, &video_id);
        out.push(Track {
            id: video_id.clone(),
            provider: MetadataProviderId::Ytmusic,
            title: title.to_string(),
            artists,
            album: None,
            duration_ms: (duration_secs as u64).saturating_mul(1000),
            cover_url,
            isrc: None,
            explicit: false,
            external_uri: Some(format!("https://music.youtube.com/watch?v={video_id}")),
            local_path: None,
            local_folder: None,
            yt_video_id: Some(video_id),
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::Database;
    use crate::providers::registry::AudioSourceChain;
    use crate::resolver::AudioResolver;
    use serde_json::json;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Arc;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    async fn spawn_mock_http_server(status: &'static str, body: String) -> (String, Arc<AtomicUsize>) {
        let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
        let addr = listener.local_addr().expect("local_addr");
        let hits = Arc::new(AtomicUsize::new(0));
        let hits_bg = hits.clone();
        tokio::spawn(async move {
            loop {
                let Ok((mut sock, _)) = listener.accept().await else {
                    break;
                };
                hits_bg.fetch_add(1, Ordering::SeqCst);
                let mut buf = [0u8; 2048];
                let _ = sock.read(&mut buf).await;
                let resp = format!(
                    "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    body.len(),
                    body
                );
                let _ = sock.write_all(resp.as_bytes()).await;
                let _ = sock.shutdown().await;
            }
        });
        (format!("http://{addr}"), hits)
    }

    #[test]
    fn parse_piped_search_json_extracts_music_streams_and_skips_shorts_and_channels() {
        let payload = json!({
            "items": [
                {
                    "type": "channel",
                    "url": "/channel/UC12345",
                    "name": "ABBA"
                },
                {
                    "type": "stream",
                    "url": "/watch?v=shortVid001",
                    "title": "Short Clip",
                    "uploaderName": "Random",
                    "duration": 25,
                    "isShort": true
                },
                {
                    "type": "stream",
                    "url": "/watch?v=liveVid0001",
                    "title": "Live Radio",
                    "uploaderName": "Radio",
                    "duration": -1
                },
                {
                    "type": "stream",
                    "url": "/watch?v=YkLLcIKhJ64",
                    "title": "Dancing Queen",
                    "uploaderName": "ABBA - Topic",
                    "uploaderUrl": "/channel/UCuubAXN9AYgtcmSrD0frggQ",
                    "duration": 231,
                    "thumbnail": "https://pipedproxy.example/vi/YkLLcIKhJ64/hqdefault.jpg"
                }
            ]
        });
        let tracks = parse_piped_search_json(&payload);
        assert_eq!(tracks.len(), 1);
        assert_eq!(tracks[0].id, "YkLLcIKhJ64");
        assert_eq!(tracks[0].title, "Dancing Queen");
        assert_eq!(tracks[0].artists[0].name, "ABBA - Topic");
        assert_eq!(tracks[0].artists[0].id, "UCuubAXN9AYgtcmSrD0frggQ");
        assert_eq!(tracks[0].duration_ms, 231_000);
        assert_eq!(
            tracks[0].cover_url.as_deref(),
            Some("https://pipedproxy.example/vi/YkLLcIKhJ64/hqdefault.jpg")
        );
    }

    #[test]
    fn parse_invidious_search_json_extracts_videos_and_skips_live_or_invalid() {
        let payload = json!([
            {
                "type": "playlist",
                "playlistId": "PL123",
                "title": "ABBA Mix"
            },
            {
                "type": "video",
                "videoId": "liveStream1",
                "title": "ABBA 24/7 Live",
                "author": "Live",
                "lengthSeconds": 0,
                "liveNow": true
            },
            {
                "type": "video",
                "videoId": "bad_id",
                "title": "Invalid ID",
                "author": "Nobody",
                "lengthSeconds": 180
            },
            {
                "type": "video",
                "videoId": "xFrGuyw1V8s",
                "title": "ABBA - Dancing Queen",
                "author": "ABBA",
                "authorId": "UCuubAXN9AYgtcmSrD0frggQ",
                "lengthSeconds": 232,
                "videoThumbnails": [
                    { "quality": "default", "url": "http://insecure.local/thumb.jpg" },
                    { "quality": "high", "url": "https://inv.example/vi/xFrGuyw1V8s/hqdefault.jpg" }
                ]
            }
        ]);
        let tracks = parse_invidious_search_json(&payload);
        assert_eq!(tracks.len(), 1);
        assert_eq!(tracks[0].id, "xFrGuyw1V8s");
        assert_eq!(tracks[0].title, "ABBA - Dancing Queen");
        assert_eq!(tracks[0].artists[0].name, "ABBA");
        assert_eq!(tracks[0].duration_ms, 232_000);
        assert_eq!(
            tracks[0].cover_url.as_deref(),
            Some("https://inv.example/vi/xFrGuyw1V8s/hqdefault.jpg")
        );
    }

    #[test]
    fn piped_invidious_source_skips_when_existing_candidate_is_confident() {
        let src = PipedInvidiousAudioSource::new(Client::new());
        let weak = AudioMatchCandidate {
            video_id: "aaaaaaaaaaa".into(),
            title: "Other".into(),
            uploader: "Someone".into(),
            duration_ms: 200_000,
            thumbnail_url: None,
            confidence: 0.60,
            is_topic_channel: false,
            user_pinned: false,
        };
        let strong = AudioMatchCandidate {
            confidence: 0.80,
            ..weak.clone()
        };
        assert!(src.should_run(&[]));
        assert!(src.should_run(&[weak]));
        assert!(!src.should_run(&[strong]));
    }

    struct FailingSource;

    impl AudioSourceProvider for FailingSource {
        fn id(&self) -> &'static str {
            "yt_down"
        }

        fn search_tracks<'a>(
            &'a self,
            _query: &'a AudioSearchQuery,
        ) -> BoxFuture<'a, Result<Vec<Track>, String>> {
            Box::pin(async { Err("youtube 503".into()) })
        }
    }

    #[tokio::test]
    async fn piped_invidious_fails_over_from_down_piped_to_healthy_invidious_and_resolves_track() {
        let (piped_down_url, piped_hits) =
            spawn_mock_http_server("503 Service Unavailable", r#"{"error":"down"}"#.into()).await;
        let invidious_body = json!([
            {
                "type": "video",
                "videoId": "YkLLcIKhJ64",
                "title": "Dancing Queen",
                "author": "ABBA - Topic",
                "authorId": "UCuubAXN9AYgtcmSrD0frggQ",
                "lengthSeconds": 231,
                "videoThumbnails": [
                    { "quality": "high", "url": "https://i.ytimg.com/vi/YkLLcIKhJ64/hqdefault.jpg" }
                ]
            }
        ])
        .to_string();
        let (inv_ok_url, inv_hits) = spawn_mock_http_server("200 OK", invidious_body).await;

        let base = std::env::temp_dir().join(format!(
            "spotmel_piped_test_{}",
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

        let fallback = PipedInvidiousAudioSource::with_instances(
            Client::builder().no_proxy().build().expect("test http client"),
            vec![piped_down_url],
            vec![inv_ok_url],
        )
        .with_timeout(Duration::from_secs(2));

        let chain = AudioSourceChain::from_sources(vec![
            Arc::new(FailingSource),
            Arc::new(fallback),
        ]);
        let resolver = AudioResolver::with_sources(db, chain);

        let target = Track {
            id: "sp_abba".into(),
            provider: MetadataProviderId::Spotify,
            title: "Dancing Queen".into(),
            artists: vec![ArtistRef {
                id: String::new(),
                name: "ABBA".into(),
            }],
            album: None,
            duration_ms: 231_000,
            cover_url: None,
            isrc: None,
            explicit: false,
            external_uri: None,
            local_path: None,
            local_folder: None,
            yt_video_id: None,
        };

        let matched = resolver
            .resolve_match(&target)
            .await
            .expect("resolve via invidious fallback");
        assert_eq!(matched.video_id, "YkLLcIKhJ64");
        assert!(matched.confidence >= 0.70);
        assert_eq!(piped_hits.load(Ordering::SeqCst), 1);
        assert_eq!(inv_hits.load(Ordering::SeqCst), 1);

        let _ = std::fs::remove_dir_all(&base);
    }
}
