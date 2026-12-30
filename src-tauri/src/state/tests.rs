use super::events::should_trigger_crossfade;
use super::queue::{compute_context_queue_tracks, fresh_shuffle_seed};
use crate::models::{ArtistRef, MetadataProviderId, PlaybackStatus, RepeatMode, ShuffleMode, Track};
use std::collections::HashMap;


fn mk_track(id: &str) -> Track {
    Track {
        id: id.to_string(),
        provider: MetadataProviderId::Spotify,
        title: format!("Track {id}"),
        artists: vec![ArtistRef {
            id: "a1".to_string(),
            name: "Artist".to_string(),
        }],
        album: None,
        duration_ms: 180_000,
        cover_url: None,
        isrc: None,
        explicit: false,
        external_uri: None,
        local_path: None,
        local_folder: None,
        yt_video_id: None,
    }
}

#[test]
fn toggling_shuffle_off_resumes_next_track_in_list_not_start() {
    let ctx: Vec<Track> = ["0", "1", "2", "3", "4", "5"].into_iter().map(mk_track).collect();
    // Currently playing track "2"
    let shuffled = compute_context_queue_tracks(
        &ctx,
        Some("spotify:2"),
        ShuffleMode::Classic,
        42,
        None,
    );
    assert_eq!(shuffled.len(), 5);
    assert!(!shuffled.iter().any(|t| t.id == "2"));

    // Disable shuffle while on track "2": next must be "3", "4", "5" (never "0")
    let restored = compute_context_queue_tracks(
        &ctx,
        Some("spotify:2"),
        ShuffleMode::Off,
        42,
        None,
    );
    let ids: Vec<&str> = restored.iter().map(|t| t.id.as_str()).collect();
    assert_eq!(ids, vec!["3", "4", "5"]);
}

#[test]
fn fresh_shuffle_seed_rotates_and_fewer_repeats_shuffles_within_buckets() {
    let s1 = fresh_shuffle_seed();
    let s2 = fresh_shuffle_seed();
    assert_ne!(s1, s2);

    let ctx: Vec<Track> = (0..12).map(|i| mk_track(&i.to_string())).collect();
    let mut rec = HashMap::new();
    let now = crate::db::unix_now();
    // Mark 0..4 as recently played (<24h), 4..12 unplayed
    for i in 0..4 {
        rec.insert(format!("spotify:{i}"), now - (i as i64 + 1) * 60);
    }
    let q = compute_context_queue_tracks(&ctx, None, ShuffleMode::FewerRepeats, 12345, Some(&rec));
    assert_eq!(q.len(), 12);
    // All 8 unplayed tracks must appear before any recently played track
    assert!(q[..8].iter().all(|t| t.id.parse::<u32>().unwrap() >= 4));
    assert!(q[8..].iter().all(|t| t.id.parse::<u32>().unwrap() < 4));
}

#[test]
fn crossfade_trigger_respects_guards_and_window() {
    assert!(should_trigger_crossfade(
        6_000, PlaybackStatus::Playing, 180_000, 5_500, 120_000, false, RepeatMode::Off, 0, 1, true
    ));
    // Off
    assert!(!should_trigger_crossfade(
        0, PlaybackStatus::Playing, 180_000, 5_500, 120_000, false, RepeatMode::Off, 0, 1, true
    ));
    // Too early
    assert!(!should_trigger_crossfade(
        6_000, PlaybackStatus::Playing, 180_000, 8_000, 120_000, false, RepeatMode::Off, 0, 1, true
    ));
    // Already triggered for this generation
    assert!(!should_trigger_crossfade(
        6_000, PlaybackStatus::Playing, 180_000, 4_000, 120_000, false, RepeatMode::Off, 1, 1, true
    ));
    // Brand-new track guard prevents late tick from outgoing deck chaining a second fade
    assert!(!should_trigger_crossfade(
        6_000, PlaybackStatus::Playing, 180_000, 4_000, 0, false, RepeatMode::Off, 0, 2, true
    ));
    // Sleep timer or Repeat One or short clip or empty queue
    assert!(!should_trigger_crossfade(
        6_000, PlaybackStatus::Playing, 180_000, 4_000, 120_000, true, RepeatMode::Off, 0, 1, true
    ));
    assert!(!should_trigger_crossfade(
        6_000, PlaybackStatus::Playing, 180_000, 4_000, 120_000, false, RepeatMode::Track, 0, 1, true
    ));
    assert!(!should_trigger_crossfade(
        6_000, PlaybackStatus::Playing, 12_000, 4_000, 8_000, false, RepeatMode::Off, 0, 1, true
    ));
    assert!(!should_trigger_crossfade(
        6_000, PlaybackStatus::Playing, 180_000, 4_000, 120_000, false, RepeatMode::Off, 0, 1, false
    ));
}

#[test]
fn recoverable_audio_error_catches_background_network_failures() {
    use super::events::is_recoverable_audio_error;
    assert!(is_recoverable_audio_error("Source error (HTTP 403)"));
    assert!(is_recoverable_audio_error("UnknownHostException: Unable to resolve host"));
    assert!(is_recoverable_audio_error("SocketTimeoutException: timed out"));
    assert!(is_recoverable_audio_error("Connection reset by peer"));
    assert!(is_recoverable_audio_error("HTTP 503 Service Unavailable"));
    assert!(!is_recoverable_audio_error("El archivo local 'foo.mp3' no existe"));
    assert!(!is_recoverable_audio_error("AGE_RESTRICTED: +18"));
}
