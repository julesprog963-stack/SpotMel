use super::*;
use super::library::LOCAL_COVER_PREFIX;
use crate::models::{AlbumRef, ArtistRef, AudioMatchCandidate, MetadataProviderId, Track};
use rusqlite::params;
use std::path::Path;

#[test]
fn encrypts_sensitive_settings_and_migrates_legacy_plaintext() {
    let base = std::env::temp_dir().join(format!(
        "spotmel_db_test_{}_{}",
        std::process::id(),
        unix_now_ms()
    ));
    let _ = std::fs::remove_dir_all(&base);
    let dl_dir = base.join("downloads");
    let db = Database::open(&base, dl_dir).expect("open db");

    db.set_setting("spotify_sp_dc", "secret_cookie_abc")
        .expect("save secret");
    db.set_setting("accent_theme", "blue")
        .expect("save public setting");

    // Verify SQLite stores ciphertext, not plaintext, for sensitive keys
    let raw_secret: String = {
        let conn = db.conn.lock().unwrap();
        conn.query_row(
            "SELECT value FROM settings WHERE key = 'spotify_sp_dc'",
            [],
            |r| r.get(0),
        )
        .unwrap()
    };
    assert!(raw_secret.starts_with("enc:v1:"));
    assert!(!raw_secret.contains("secret_cookie_abc"));
    assert_eq!(db.get_setting("spotify_sp_dc").as_deref(), Some("secret_cookie_abc"));
    assert_eq!(db.get_setting("accent_theme").as_deref(), Some("blue"));

    // Simulate legacy plaintext row and verify transparent migration on read
    {
        let conn = db.conn.lock().unwrap();
        conn.execute(
            "UPDATE settings SET value = 'legacy_plain_token' WHERE key = 'spotify_sp_dc'",
            [],
        )
        .unwrap();
    }
    assert_eq!(db.get_setting("spotify_sp_dc").as_deref(), Some("legacy_plain_token"));
    let migrated_raw: String = {
        let conn = db.conn.lock().unwrap();
        conn.query_row(
            "SELECT value FROM settings WHERE key = 'spotify_sp_dc'",
            [],
            |r| r.get(0),
        )
        .unwrap()
    };
    assert!(migrated_raw.starts_with("enc:v1:"));

    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn records_play_events_and_computes_wrapped_stats() {
    let base = std::env::temp_dir().join(format!(
        "spotmel_stats_test_{}_{}",
        std::process::id(),
        unix_now_ms()
    ));
    let _ = std::fs::remove_dir_all(&base);
    let db = Database::open(&base, base.join("dl")).expect("open db");

    let t1 = Track {
        id: "v1".to_string(),
        provider: MetadataProviderId::Ytmusic,
        title: "De Música Ligera".to_string(),
        artists: vec![ArtistRef {
            id: "ar1".to_string(),
            name: "Soda Stereo".to_string(),
        }],
        album: Some(AlbumRef {
            id: "al1".to_string(),
            name: "Canción Animal".to_string(),
            cover_url: Some("https://example.com/c.jpg".to_string()),
        }),
        duration_ms: 210_000,
        cover_url: Some("https://example.com/c.jpg".to_string()),
        isrc: None,
        explicit: false,
        external_uri: None,
        local_path: None,
        local_folder: None,
        yt_video_id: Some("v1".to_string()),
    };

    db.record_play(&t1.key());
    db.record_play_event(&t1);
    db.record_play(&t1.key());
    db.record_play_event(&t1);

    let stats_7d = db.compute_profile_stats("7d");
    assert_eq!(stats_7d.total_plays, 2);
    assert_eq!(stats_7d.total_minutes, 7);
    assert_eq!(stats_7d.top_tracks.len(), 1);
    assert_eq!(stats_7d.top_tracks[0].play_count, 2);
    assert_eq!(stats_7d.top_artists[0].name, "Soda Stereo");
    assert_eq!(stats_7d.top_albums[0].name, "Canción Animal");
    assert_eq!(stats_7d.active_days, 1);
    assert_eq!(stats_7d.monthly_plays.len(), 12);

    db.record_usage_event("mp3_skin", "atomic");
    db.record_usage_event("mp3_skin", "atomic");
    db.record_usage_event("mp3_skin", "gameboy");
    db.record_usage_event("scene", "rain");
    db.record_usage_event("theme", "pink");

    let cur_ym = stats_7d.available_months.first().expect("current month").clone();
    let cur_year = &cur_ym[0..4];
    let stats_month = db.compute_profile_stats(&format!("month:{cur_ym}"));
    assert_eq!(stats_month.total_plays, 2);
    assert_eq!(stats_month.top_mp3_skin.as_deref(), Some("atomic"));
    assert_eq!(stats_month.top_mp3_skin_count, 2);
    assert_eq!(stats_month.top_backdrop.as_deref(), Some("rain"));
    assert_eq!(stats_month.top_theme.as_deref(), Some("pink"));

    let stats_year = db.compute_profile_stats(&format!("year:{cur_year}"));
    assert_eq!(stats_year.total_plays, 2);
    assert_eq!(stats_year.monthly_plays.iter().sum::<u32>(), 2);

    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn deduplicates_cross_provider_tracks_and_breaks_ties_by_recency() {
    let base = std::env::temp_dir().join(format!(
        "spotmel_stats_dedup_test_{}_{}",
        std::process::id(),
        unix_now_ms()
    ));
    let _ = std::fs::remove_dir_all(&base);
    let db = Database::open(&base, base.join("dl")).expect("open db");

    let t_sp = Track {
        id: "sp123".to_string(),
        provider: MetadataProviderId::Spotify,
        title: "Garage".to_string(),
        artists: vec![ArtistRef {
            id: "ar_p".to_string(),
            name: "Porter".to_string(),
        }],
        album: Some(AlbumRef {
            id: "al_p".to_string(),
            name: "Atemahawke".to_string(),
            cover_url: Some("https://example.com/p.jpg".to_string()),
        }),
        duration_ms: 200_000,
        cover_url: Some("https://example.com/p.jpg".to_string()),
        isrc: None,
        explicit: false,
        external_uri: None,
        local_path: None,
        local_folder: None,
        yt_video_id: None,
    };
    let t_yt = Track {
        id: "yt999".to_string(),
        provider: MetadataProviderId::Ytmusic,
        title: "  garage ".to_string(),
        artists: vec![ArtistRef {
            id: String::new(),
            name: "porter".to_string(),
        }],
        album: None,
        duration_ms: 200_000,
        cover_url: None,
        isrc: None,
        explicit: false,
        external_uri: None,
        local_path: None,
        local_folder: None,
        yt_video_id: Some("yt999".to_string()),
    };
    let t_tie_newer = Track {
        id: "sp456".to_string(),
        provider: MetadataProviderId::Spotify,
        title: "Xoloitzcuintle".to_string(),
        artists: vec![ArtistRef {
            id: "ar_p".to_string(),
            name: "Porter".to_string(),
        }],
        album: None,
        duration_ms: 210_000,
        cover_url: Some("https://example.com/x.jpg".to_string()),
        isrc: None,
        explicit: false,
        external_uri: None,
        local_path: None,
        local_folder: None,
        yt_video_id: None,
    };

    // Insert deterministic timestamps directly into play_events
    {
        let now = unix_now();
        let conn = db.conn.lock().unwrap();
        conn.execute(
            "INSERT INTO play_events (track_key, title, artist, album, cover_url, duration_ms, played_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![t_sp.key(), t_sp.title, "Porter", "Atemahawke", t_sp.cover_url, 200_000i64, now - 200],
        ).unwrap();
        conn.execute(
            "INSERT INTO play_events (track_key, title, artist, album, cover_url, duration_ms, played_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![t_yt.key(), t_yt.title, "porter", Option::<String>::None, Option::<String>::None, 200_000i64, now - 100],
        ).unwrap();
        // Two plays for Xoloitzcuintle with a MORE RECENT timestamp than Garage's merged plays
        conn.execute(
            "INSERT INTO play_events (track_key, title, artist, album, cover_url, duration_ms, played_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![t_tie_newer.key(), t_tie_newer.title, "Porter", Option::<String>::None, t_tie_newer.cover_url, 210_000i64, now - 50],
        ).unwrap();
        conn.execute(
            "INSERT INTO play_events (track_key, title, artist, album, cover_url, duration_ms, played_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![t_tie_newer.key(), t_tie_newer.title, "Porter", Option::<String>::None, t_tie_newer.cover_url, 210_000i64, now - 10],
        ).unwrap();
    }

    let stats = db.compute_profile_stats("7d");
    assert_eq!(stats.total_plays, 4);
    // Garage (Spotify + YT Music) merged into 1 entry with play_count = 2
    assert_eq!(stats.unique_tracks, 2);
    assert_eq!(stats.top_tracks.len(), 2);
    assert_eq!(stats.top_tracks[0].play_count, 2);
    assert_eq!(stats.top_tracks[1].play_count, 2);
    // Deterministic recency tie-breaker puts Xoloitzcuintle first
    assert_eq!(stats.top_tracks[0].track.title, "Xoloitzcuintle");
    assert_eq!(stats.top_tracks[1].track.title, "Garage");
    assert!(stats.top_tracks[1].track.cover_url.is_some());

    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn exports_and_merges_cloud_backup_idempotently() {
    let base = std::env::temp_dir().join(format!(
        "spotmel_backup_test_{}_{}",
        std::process::id(),
        unix_now_ms()
    ));
    let _ = std::fs::remove_dir_all(&base);
    let db1 = Database::open(&base.join("p1"), base.join("dl1")).expect("open db1");
    let db2 = Database::open(&base.join("p2"), base.join("dl2")).expect("open db2");

    db1.set_setting("spotify_sp_dc", "top_secret_cookie").unwrap();
    db1.set_setting("spotify_access_token", "top_secret_token").unwrap();
    db1.set_setting("ytmusic_cookie", "SAPISID=yt_secret; SID=abc").unwrap();
    db1.set_setting("ytmusic_sapisid", "yt_secret").unwrap();
    db1.set_setting("google_refresh_token", "top_secret_google").unwrap();
    db1.set_setting("local_user_name", "Jules").unwrap();
    db1.set_setting("local_user_bio", "Rock & pixel art").unwrap();
    db1.set_setting("theme_style", "cyber").unwrap();
    db1.set_setting("download_dir", "/storage/emulated/0/Music").unwrap();

    let t1 = Track {
        id: "sp1".to_string(),
        provider: MetadataProviderId::Spotify,
        title: "De Música Ligera".to_string(),
        artists: vec![ArtistRef {
            id: "ar1".to_string(),
            name: "Soda Stereo".to_string(),
        }],
        album: Some(AlbumRef {
            id: "al1".to_string(),
            name: "Canción Animal".to_string(),
            cover_url: Some("https://example.com/ca.jpg".to_string()),
        }),
        duration_ms: 210_000,
        cover_url: Some("https://example.com/ca.jpg".to_string()),
        isrc: None,
        explicit: false,
        external_uri: None,
        local_path: None,
        local_folder: None,
        yt_video_id: None,
    };
    let t2 = Track {
        id: "yt2".to_string(),
        provider: MetadataProviderId::Ytmusic,
        title: "Noko".to_string(),
        artists: vec![ArtistRef {
            id: "ar2".to_string(),
            name: "Molotov".to_string(),
        }],
        album: None,
        duration_ms: 205_000,
        cover_url: None,
        isrc: None,
        explicit: false,
        external_uri: None,
        local_path: None,
        local_folder: None,
        yt_video_id: Some("yt2".to_string()),
    };

    db1.toggle_local_like(&t1).unwrap();
    let sp_cache = serde_json::to_string(&vec![t2.clone()]).unwrap();
    db1.set_setting("spotify_liked_cache", &sp_cache).unwrap();
    db1.create_local_playlist("Roadtrip", vec![t1.clone(), t2.clone()])
        .unwrap();
    let sp_pl_summary = crate::models::PlaylistSummary {
        id: "sp_pl_1".to_string(),
        provider: MetadataProviderId::Spotify,
        name: "Spotify Mix".to_string(),
        description: Some("Sync mix".to_string()),
        cover_url: None,
        owner: Some("Jules".to_string()),
        track_count: Some(1),
        is_local: false,
    };
    let sp_pl_detail = crate::models::PlaylistDetail {
        summary: sp_pl_summary.clone(),
        tracks: vec![t1.clone()],
    };
    db1.set_setting(
        "spotify_playlists_cache",
        &serde_json::to_string(&vec![sp_pl_summary]).unwrap(),
    )
    .unwrap();
    db1.set_setting(
        "playlist_detail_cache:spotify:sp_pl_1",
        &serde_json::to_string(&sp_pl_detail).unwrap(),
    )
    .unwrap();
    let yt_pl_summary = crate::models::PlaylistSummary {
        id: "yt_pl_1".to_string(),
        provider: MetadataProviderId::Ytmusic,
        name: "YouTube Mix".to_string(),
        description: Some("YT sync mix".to_string()),
        cover_url: None,
        owner: Some("Jules".to_string()),
        track_count: Some(1),
        is_local: false,
    };
    let yt_pl_detail = crate::models::PlaylistDetail {
        summary: yt_pl_summary.clone(),
        tracks: vec![t2.clone()],
    };
    db1.set_setting(
        "ytmusic_playlists_cache",
        &serde_json::to_string(&vec![yt_pl_summary]).unwrap(),
    )
    .unwrap();
    db1.set_setting(
        "playlist_detail_cache:ytmusic:yt_pl_1",
        &serde_json::to_string(&yt_pl_detail).unwrap(),
    )
    .unwrap();
    let ext_ts = parse_iso8601_utc_secs("2026-12-14T10:15:30Z").unwrap();
    assert_eq!(db1.import_external_play_events(&[(t2.clone(), ext_ts)]).unwrap(), 1);
    assert_eq!(db1.import_external_play_events(&[(t2.clone(), ext_ts)]).unwrap(), 0);
    db1.record_play(&t1.key());
    db1.record_play_event(&t1);
    db1.record_usage_event("mp3_skin", "gameboy");
    db1.save_track_match(
        MetadataProviderId::Spotify,
        "sp1",
        &AudioMatchCandidate {
            video_id: "vid123".to_string(),
            title: "De Musica Ligera".to_string(),
            uploader: "Soda Stereo - Topic".to_string(),
            duration_ms: 210_000,
            thumbnail_url: None,
            confidence: 0.99,
            is_topic_channel: true,
            user_pinned: true,
        },
    )
    .unwrap();

    let payload = db1.export_cloud_backup("Galaxy S22").expect("export");
    assert!(!payload.safe_settings.contains_key("spotify_sp_dc"));
    assert!(!payload.safe_settings.contains_key("spotify_access_token"));
    assert!(!payload.safe_settings.contains_key("ytmusic_cookie"));
    assert!(!payload.safe_settings.contains_key("ytmusic_sapisid"));
    assert!(!payload.safe_settings.contains_key("google_refresh_token"));
    assert!(!payload.safe_settings.contains_key("download_dir"));
    assert_eq!(
        payload.safe_settings.get("theme_style").map(String::as_str),
        Some("cyber")
    );
    assert_eq!(payload.liked_tracks.len(), 1);
    assert_eq!(payload.cached_spotify_likes.len(), 1);
    assert_eq!(payload.cached_ytmusic_playlist_summaries.len(), 1);
    assert_eq!(payload.cached_ytmusic_playlists.len(), 1);
    assert_eq!(payload.playlists.len(), 1);

    let t3 = Track {
        id: "yt3".to_string(),
        provider: MetadataProviderId::Ytmusic,
        title: "Atemahawke".to_string(),
        artists: vec![ArtistRef {
            id: "ar3".to_string(),
            name: "Porter".to_string(),
        }],
        album: None,
        duration_ms: 190_000,
        cover_url: None,
        isrc: None,
        explicit: false,
        external_uri: None,
        local_path: None,
        local_folder: None,
        yt_video_id: Some("yt3".to_string()),
    };
    db2.create_local_playlist("Roadtrip", vec![t3.clone()])
        .unwrap();

    let summary = db2.import_cloud_backup(&payload).expect("first import");
    assert_eq!(summary.liked_added, 2);
    assert_eq!(summary.playlists_merged, 5);
    assert_eq!(summary.events_added, 3);
    assert_eq!(summary.matches_merged, 1);
    assert!(summary.profile_updated);
    assert_eq!(db2.get_setting("local_user_name").as_deref(), Some("Jules"));
    assert_eq!(db2.get_setting("theme_style").as_deref(), Some("cyber"));
    assert_eq!(db2.list_local_likes().len(), 1);
    let restored_sp_likes: Vec<Track> = db2
        .get_setting("spotify_liked_cache")
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default();
    assert_eq!(restored_sp_likes.len(), 1);
    assert_eq!(restored_sp_likes[0].id, "yt2");
    let cached_pls: Vec<crate::models::PlaylistSummary> = db2
        .get_setting("spotify_playlists_cache")
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default();
    assert_eq!(cached_pls.len(), 1);
    assert_eq!(cached_pls[0].id, "sp_pl_1");
    assert!(db2.get_setting("playlist_detail_cache:spotify:sp_pl_1").is_some());
    let cached_yt_pls: Vec<crate::models::PlaylistSummary> = db2
        .get_setting("ytmusic_playlists_cache")
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default();
    assert_eq!(cached_yt_pls.len(), 1);
    assert_eq!(cached_yt_pls[0].id, "yt_pl_1");
    assert!(db2.get_setting("playlist_detail_cache:ytmusic:yt_pl_1").is_some());
    let merged_pls = db2.list_local_playlists();
    assert_eq!(merged_pls.len(), 1);
    assert_eq!(merged_pls[0].track_count, Some(3));
    let stats = db2.compute_profile_stats("all");
    assert_eq!(stats.total_plays, 2);
    assert_eq!(stats.top_mp3_skin.as_deref(), Some("gameboy"));

    let summary2 = db2.import_cloud_backup(&payload).expect("second import");
    assert_eq!(summary2.liked_added, 0);
    assert_eq!(summary2.playlists_merged, 0);
    assert_eq!(summary2.events_added, 0);
    assert_eq!(summary2.matches_merged, 0);
    assert!(!summary2.profile_updated);

    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn drive_backup_syncs_tombstones_pending_likes_and_protects_from_prune() {
    let base = std::env::temp_dir().join(format!(
        "spotmel_drive_sync_lww_test_{}_{}",
        std::process::id(),
        unix_now_ms()
    ));
    let _ = std::fs::remove_dir_all(&base);
    let db_dev = Database::open(&base.join("dev"), base.join("dl_dev")).expect("open dev db");
    let db_prod = Database::open(&base.join("prod"), base.join("dl_prod")).expect("open prod db");

    let mk_track = |provider: MetadataProviderId, id: &str, title: &str, artist: &str| Track {
        id: id.to_string(),
        provider,
        title: title.to_string(),
        artists: vec![ArtistRef {
            id: format!("ar_{id}"),
            name: artist.to_string(),
        }],
        album: None,
        duration_ms: 200_000,
        cover_url: None,
        isrc: None,
        explicit: false,
        external_uri: None,
        local_path: None,
        local_folder: None,
        yt_video_id: (provider == MetadataProviderId::Ytmusic).then(|| id.to_string()),
    };

    let now = unix_now();
    let old_sp = mk_track(MetadataProviderId::Spotify, "old_1", "Old Song", "Old Artist");
    let keep_sp = mk_track(MetadataProviderId::Spotify, "keep_1", "Keep Song", "Keep Artist");
    let new_sp = mk_track(MetadataProviderId::Spotify, "new_1", "New Sp Song", "New Artist");
    let new_yt = mk_track(MetadataProviderId::Ytmusic, "dz:42", "Clocks Salsa", "Vio Friedmann");
    let reliked_sp = mk_track(
        MetadataProviderId::Spotify,
        "reliked_1",
        "Reliked Song",
        "Reliked Artist",
    );

    // Seed prod with old_1 (in both local and cache), keep_1 (in cache), and reliked_1 (liked recently).
    db_prod.toggle_local_like(&old_sp).unwrap();
    db_prod.toggle_local_like(&reliked_sp).unwrap();
    db_prod
        .set_setting(
            "spotify_liked_cache",
            &serde_json::to_string(&vec![old_sp.clone(), keep_sp.clone()]).unwrap(),
        )
        .unwrap();
    // Warm in-memory cache to verify backup import invalidates it.
    assert!(db_prod.is_in_spotify_liked_cache(&old_sp.key()));

    // Dev (without Spotify) adds new_1 (spotify:...) & dz:42 (ytmusic:...), unlikes old_1,
    // and carries an OLDER tombstone for reliked_1.
    db_dev.toggle_local_like(&new_sp).unwrap();
    db_dev.upsert_pending_spotify_sync(&new_sp, true, now).unwrap();
    db_dev.toggle_local_like(&new_yt).unwrap();
    db_dev.upsert_pending_spotify_sync(&new_yt, true, now).unwrap();
    let old_sig = crate::commands::library::track_canonical_signature(&old_sp);
    db_dev
        .record_like_tombstone(&old_sp.key(), &old_sig, now + 10)
        .unwrap();
    db_dev
        .upsert_pending_spotify_sync(&old_sp, false, now + 10)
        .unwrap();
    let reliked_sig = crate::commands::library::track_canonical_signature(&reliked_sp);
    db_dev
        .record_like_tombstone(&reliked_sp.key(), &reliked_sig, now - 600)
        .unwrap();

    let payload = db_dev.export_cloud_backup("SpotMel Dev").expect("export");
    assert_eq!(payload.schema_version, 1);
    assert_eq!(payload.liked_tombstones.len(), 2);
    assert_eq!(payload.pending_spotify_sync.len(), 3);

    db_prod.import_cloud_backup(&payload).expect("import into prod");

    // old_1 must be removed from liked_local and spotify_liked_cache (and memory cache invalidated).
    assert!(!db_prod.is_local_liked(&old_sp.key()));
    assert!(!db_prod.is_in_spotify_liked_cache(&old_sp.key()));
    assert!(db_prod.is_in_spotify_liked_cache(&keep_sp.key()));
    // reliked_1 must stay because its local liked_at is newer than the incoming tombstone.
    assert!(db_prod.is_local_liked(&reliked_sp.key()));
    // new_1 & dz:42 must be present locally and queued in pending_spotify_sync.
    assert!(db_prod.is_local_liked(&new_sp.key()));
    assert!(db_prod.is_local_liked(&new_yt.key()));
    let pending = db_prod.list_pending_spotify_sync();
    assert_eq!(pending.len(), 3);

    // Prune must NOT delete spotify:new_1 even though Spotify doesn't have it yet and grace window passed.
    let active_ids: std::collections::HashSet<String> = ["keep_1".to_string(), "reliked_1".to_string()]
        .into_iter()
        .collect();
    let removed = db_prod.prune_stale_local_spotify_likes(&active_ids, now + 3600);
    assert_eq!(removed, 0);
    assert!(db_prod.is_local_liked(&new_sp.key()));

    // Pending unlike filter hides old_1 even if Spotify briefly returns it before flush succeeds.
    let filtered =
        crate::commands::library::filter_out_pending_spotify_unlikes(&db_prod, vec![old_sp.clone(), keep_sp.clone()]);
    assert_eq!(filtered.len(), 1);
    assert_eq!(filtered[0].id, "keep_1");

    // Re-importing a stale backup containing old_1 must NOT resurrect old_1.
    let mut stale_payload = payload.clone();
    stale_payload.liked_tombstones.clear();
    stale_payload.pending_spotify_sync.clear();
    stale_payload.liked_tracks.push(crate::models::BackupLikedTrack {
        track: old_sp.clone(),
        liked_at: now - 10,
    });
    stale_payload.cached_spotify_likes.push(old_sp.clone());
    db_prod.import_cloud_backup(&stale_payload).unwrap();
    assert!(!db_prod.is_local_liked(&old_sp.key()));
    assert!(!db_prod.is_in_spotify_liked_cache(&old_sp.key()));

    // A NEWER re-like from another device (liked_at > tombstone.unliked_at) clears tombstone & restores.
    let mut relike_payload = payload;
    relike_payload.liked_tombstones.clear();
    relike_payload.pending_spotify_sync.clear();
    relike_payload.liked_tracks.push(crate::models::BackupLikedTrack {
        track: old_sp.clone(),
        liked_at: now + 100,
    });
    relike_payload
        .pending_spotify_sync
        .push(crate::models::BackupPendingSpotifySync {
            track: old_sp.clone(),
            desired_liked: true,
            updated_at: now + 100,
        });
    db_prod.import_cloud_backup(&relike_payload).unwrap();
    assert!(db_prod.is_local_liked(&old_sp.key()));

    // Once flushed/removed from pending_spotify_sync, prune removes unconfirmed spotify:... rows normally
    // while keeping old_1 which is still protected by its pending re-like.
    db_prod.remove_pending_spotify_sync(&new_sp.key()).unwrap();
    let removed_after = db_prod.prune_stale_local_spotify_likes(&active_ids, now + 3600);
    assert_eq!(removed_after, 1);
    assert!(!db_prod.is_local_liked(&new_sp.key()));
    assert!(db_prod.is_local_liked(&old_sp.key()));

    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn replace_local_tracks_preserves_enriched_metadata() {
    let base = std::env::temp_dir().join(format!(
        "spotmel_local_preserve_test_{}_{}",
        std::process::id(),
        unix_now_ms()
    ));
    let _ = std::fs::remove_dir_all(&base);
    let db = Database::open(&base, base.join("dl")).expect("open db");

    let path = "content://com.android.externalstorage.documents/tree/primary%3ADownload%2FMusica%20Offline/document/song.mp4".to_string();
    let enriched = Track {
        id: path.clone(),
        provider: MetadataProviderId::Local,
        title: "Xoloitzcuintle Chicloso".to_string(),
        artists: vec![ArtistRef {
            id: String::new(),
            name: "Porter".to_string(),
        }],
        album: Some(AlbumRef {
            id: "al1".to_string(),
            name: "Moctezuma".to_string(),
            cover_url: Some("data:image/jpeg;base64,ZmFrZQ==".to_string()),
        }),
        duration_ms: 215_000,
        cover_url: Some("data:image/jpeg;base64,ZmFrZQ==".to_string()),
        isrc: None,
        explicit: false,
        external_uri: None,
        local_path: Some(path.clone()),
        local_folder: Some("Musica Offline".to_string()),
        yt_video_id: None,
    };
    db.upsert_local_track(&enriched).unwrap();

    let bare_rescan = Track {
        id: path.clone(),
        provider: MetadataProviderId::Local,
        title: "Xoloitzcuintle Chicloso".to_string(),
        artists: vec![ArtistRef {
            id: String::new(),
            name: "Archivo local".to_string(),
        }],
        album: Some(AlbumRef {
            id: "Musica Offline".to_string(),
            name: "Musica Offline".to_string(),
            cover_url: None,
        }),
        duration_ms: 0,
        cover_url: None,
        isrc: None,
        explicit: false,
        external_uri: None,
        local_path: Some(path),
        local_folder: Some("Musica Offline".to_string()),
        yt_video_id: None,
    };
    db.replace_local_tracks(&[bare_rescan]).unwrap();

    let listed = db.list_local_tracks();
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].primary_artist(), "Porter");
    assert_eq!(listed[0].album.as_ref().map(|a| a.name.as_str()), Some("Moctezuma"));
    assert_eq!(listed[0].cover_url.as_deref(), Some("data:image/jpeg;base64,ZmFrZQ=="));
    assert_eq!(listed[0].duration_ms, 215_000);

    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn local_covers_deduplicate_hydrate_and_prune_orphans() {
    let base = std::env::temp_dir().join(format!(
        "spotmel_local_cover_dedup_{}_{}",
        std::process::id(),
        unix_now()
    ));
    let _ = std::fs::remove_dir_all(&base);
    let db = Database::open(&base.join("db"), base.join("dl")).expect("open db");

    let cover_a = format!("data:image/jpeg;base64,{}", "A".repeat(256));
    let cover_b = format!("data:image/jpeg;base64,{}", "B".repeat(256));
    let mk = |path: &str, title: &str, cover: &str| Track {
        id: path.to_string(),
        provider: MetadataProviderId::Local,
        title: title.to_string(),
        artists: vec![ArtistRef { id: String::new(), name: "Artist".to_string() }],
        album: Some(AlbumRef {
            id: "Album".to_string(),
            name: "Album".to_string(),
            cover_url: Some(cover.to_string()),
        }),
        duration_ms: 180_000,
        cover_url: Some(cover.to_string()),
        isrc: None,
        explicit: false,
        external_uri: None,
        local_path: Some(path.to_string()),
        local_folder: Some("Album".to_string()),
        yt_video_id: None,
    };

    db.replace_local_tracks_with_sigs(&[
        (mk("/m/1.flac", "T1", &cover_a), "10:1".to_string()),
        (mk("/m/2.flac", "T2", &cover_a), "10:2".to_string()),
        (mk("/m/3.flac", "T3", &cover_b), "10:3".to_string()),
    ])
    .unwrap();

    let payload = db.list_local_library_payload();
    assert_eq!(payload.tracks.len(), 3);
    assert_eq!(payload.covers.len(), 2);
    assert!(payload.tracks[0].cover_url.as_deref().unwrap().starts_with(LOCAL_COVER_PREFIX));
    assert_eq!(payload.tracks[0].cover_url, payload.tracks[1].cover_url);
    assert_ne!(payload.tracks[0].cover_url, payload.tracks[2].cover_url);
    assert!(payload.tracks[0].album.as_ref().unwrap().cover_url.is_none());

    let hydrated = db.list_local_tracks();
    assert_eq!(hydrated[0].cover_url.as_deref(), Some(cover_a.as_str()));
    assert_eq!(hydrated[2].cover_url.as_deref(), Some(cover_b.as_str()));

    db.replace_local_tracks_with_sigs(&[
        (mk("/m/1.flac", "T1", &cover_a), "10:1".to_string()),
        (mk("/m/2.flac", "T2", &cover_a), "10:2".to_string()),
    ])
    .unwrap();
    let payload_after = db.list_local_library_payload();
    assert_eq!(payload_after.tracks.len(), 2);
    assert_eq!(payload_after.covers.len(), 1);

    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn delete_download_never_removes_files_outside_download_dir() {
    let base = std::env::temp_dir().join(format!("spotmel_dl_safe_{}", unix_now()));
    let app_dir = base.join("app");
    let dl_dir = base.join("downloads");
    let outside_dir = base.join("outside");
    std::fs::create_dir_all(&dl_dir).unwrap();
    std::fs::create_dir_all(&outside_dir).unwrap();
    let outside_file = outside_dir.join("precious.mp3");
    std::fs::write(&outside_file, b"keep-me").unwrap();
    let inside_file = dl_dir.join("track.m4a");
    std::fs::write(&inside_file, b"delete-me").unwrap();

    let db = Database::open(&app_dir, dl_dir.clone()).unwrap();
    let make_entry = |key: &str, path: &Path| crate::models::DownloadEntry {
        track_key: key.to_string(),
        provider: MetadataProviderId::Spotify,
        track_id: key.to_string(),
        title: "T".to_string(),
        artist: "A".to_string(),
        album: None,
        cover_url: None,
        duration_ms: 180_000,
        file_path: path.to_string_lossy().to_string(),
        format: "m4a".to_string(),
        file_size: 7,
        status: "completed".to_string(),
        progress: 1.0,
        created_at: unix_now(),
    };
    db.upsert_download(&make_entry("ext:1", &outside_file)).unwrap();
    db.upsert_download(&make_entry("int:1", &inside_file)).unwrap();

    db.delete_download("ext:1").unwrap();
    assert!(outside_file.exists(), "outside file must never be deleted");
    db.delete_download("int:1").unwrap();
    assert!(!inside_file.exists(), "inside download file should be deleted");

    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn track_match_persists_duration_retry_flag() {
    let base = std::env::temp_dir().join(format!(
        "spotmel_match_retry_test_{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let app_dir = base.join("app");
    let dl_dir = base.join("dl");
    std::fs::create_dir_all(&app_dir).unwrap();
    std::fs::create_dir_all(&dl_dir).unwrap();

    let db = Database::open(&app_dir, dl_dir).unwrap();
    let cand = AudioMatchCandidate {
        video_id: "xkbVRGxsd8E".to_string(),
        title: "When You're Gone".to_string(),
        uploader: "The Cranberries".to_string(),
        duration_ms: 297_000,
        thumbnail_url: None,
        confidence: 0.55,
        is_topic_channel: false,
        user_pinned: false,
    };
    db.save_track_match(MetadataProviderId::Spotify, "t1", &cand).unwrap();
    let (_, retry_before) = db
        .get_track_match_with_retry_flag(MetadataProviderId::Spotify, "t1")
        .expect("cached match");
    assert!(!retry_before);

    db.save_track_match_with_retry_flag(MetadataProviderId::Spotify, "t1", &cand, true)
        .unwrap();
    let (_, retry_after) = db
        .get_track_match_with_retry_flag(MetadataProviderId::Spotify, "t1")
        .expect("cached match after retry");
    assert!(retry_after);

    let _ = std::fs::remove_dir_all(&base);
}
