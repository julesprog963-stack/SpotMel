use super::external::{is_valid_spotify_id, parse_external_music_url, validate_open_spotify_url, ParsedExternalUrl};
use super::library::{collect_all_liked_tracks, strip_accents_lower, track_canonical_signature};
use crate::db::Database;
use crate::models::{ArtistRef, DownloadEntry, MetadataProviderId, Track};
use crate::providers::spotify::SpotifyClient;


#[test]
fn canonical_signature_matches_across_providers_and_diacritics() {
    let sp = Track {
        id: "sp_aire".to_string(),
        provider: MetadataProviderId::Spotify,
        title: "Aire soy".to_string(),
        artists: vec![ArtistRef {
            id: "a1".to_string(),
            name: "Miguel Bosé".to_string(),
        }],
        album: None,
        duration_ms: 210_000,
        cover_url: None,
        isrc: None,
        explicit: false,
        external_uri: None,
        local_path: None,
        local_folder: None,
        yt_video_id: None,
    };
    let yt = Track {
        id: "yt_aire".to_string(),
        provider: MetadataProviderId::Ytmusic,
        title: "Aire soy (Official Audio)".to_string(),
        artists: vec![ArtistRef {
            id: String::new(),
            name: "Miguel Bose".to_string(),
        }],
        album: None,
        duration_ms: 210_000,
        cover_url: None,
        isrc: None,
        explicit: false,
        external_uri: None,
        local_path: None,
        local_folder: None,
        yt_video_id: Some("yt_aire".to_string()),
    };
    assert_eq!(track_canonical_signature(&sp), "aire soy::miguel bose");
    assert_eq!(
        track_canonical_signature(&sp),
        track_canonical_signature(&yt)
    );
}

#[test]
fn sign_out_preserves_liked_songs_downloads_and_preferences() {
    let base = std::env::temp_dir().join(format!(
        "spotmel_cmd_test_{}_{}",
        std::process::id(),
        crate::db::unix_now_ms()
    ));
    let _ = std::fs::remove_dir_all(&base);
    let dl_dir = base.join("downloads");
    let db = Database::open(&base, dl_dir).expect("open db");

    db.set_setting("spotify_sp_dc", "spdc_secret").unwrap();
    db.set_setting("spotify_access_token", "tok_secret").unwrap();
    db.set_setting("metadata_provider", "spotify").unwrap();
    db.set_setting("theme_style", "cyber").unwrap();
    db.set_setting("mp3_skin", "gameboy").unwrap();

    let sp_track = Track {
        id: "sp123".to_string(),
        provider: MetadataProviderId::Spotify,
        title: "Brillas".to_string(),
        artists: vec![ArtistRef {
            id: "a1".to_string(),
            name: "León Larregui".to_string(),
        }],
        album: None,
        duration_ms: 210_000,
        cover_url: None,
        isrc: None,
        explicit: false,
        external_uri: None,
        local_path: None,
        local_folder: None,
        yt_video_id: None,
    };
    let local_track = Track {
        id: "yt999".to_string(),
        provider: MetadataProviderId::Ytmusic,
        title: "Labios Rotos".to_string(),
        artists: vec![ArtistRef {
            id: "a2".to_string(),
            name: "Zoé".to_string(),
        }],
        album: None,
        duration_ms: 240_000,
        cover_url: None,
        isrc: None,
        explicit: false,
        external_uri: None,
        local_path: None,
        local_folder: None,
        yt_video_id: Some("yt999".to_string()),
    };

    db.set_setting(
        "spotify_liked_cache",
        &serde_json::to_string(&vec![sp_track.clone()]).unwrap(),
    )
    .unwrap();
    assert!(db.toggle_local_like(&local_track).unwrap());
    db.upsert_download(&DownloadEntry {
        track_key: sp_track.key(),
        provider: MetadataProviderId::Spotify,
        track_id: sp_track.id.clone(),
        title: sp_track.title.clone(),
        artist: "León Larregui".to_string(),
        album: None,
        cover_url: None,
        duration_ms: sp_track.duration_ms,
        file_path: "/tmp/brillas.m4a".to_string(),
        format: "m4a".to_string(),
        file_size: 1024,
        status: "completed".to_string(),
        progress: 1.0,
        created_at: 1,
    })
    .unwrap();

    let sp = SpotifyClient::new(db.clone(), reqwest::Client::new());
    sp.logout().unwrap();

    let settings = db.load_app_settings();
    assert!(!settings.spotify_logged_in);
    assert_eq!(settings.metadata_provider, MetadataProviderId::Ytmusic);
    assert_eq!(db.get_setting("theme_style").as_deref(), Some("cyber"));
    assert_eq!(db.get_setting("mp3_skin").as_deref(), Some("gameboy"));
    assert_eq!(db.list_downloads().len(), 1);

    let liked = collect_all_liked_tracks(&db);
    assert_eq!(liked.len(), 2);
    assert!(liked.iter().any(|t| t.id == "sp123"));
    assert!(liked.iter().any(|t| t.id == "yt999"));

    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn canonical_signature_preserves_version_qualifiers_and_strips_upload_noise() {
    let mk = |id: &str, title: &str, artist: &str| Track {
        id: id.to_string(),
        provider: MetadataProviderId::Spotify,
        title: title.to_string(),
        artists: vec![ArtistRef {
            id: String::new(),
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
        yt_video_id: None,
    };
    let studio = mk("1", "Vía Láctea", "Zoé");
    let official_audio = mk("2", "Vía Láctea (Official Audio)", "Zoe");
    let unplugged = mk("3", "Vía Láctea (MTV Unplugged)", "Zoé");
    let live = mk("4", "Vía Láctea (Live 281111)", "Zoé");
    assert_eq!(
        track_canonical_signature(&studio),
        track_canonical_signature(&official_audio)
    );
    assert_ne!(
        track_canonical_signature(&studio),
        track_canonical_signature(&unplugged)
    );
    assert_ne!(
        track_canonical_signature(&studio),
        track_canonical_signature(&live)
    );
    assert!(strip_accents_lower("Rincón Yucateco").contains("rincon"));
}

#[test]
fn newer_spotify_like_sits_above_older_local_only_like() {
    let base = std::env::temp_dir().join(format!(
        "spotmel_like_order_{}_{}",
        std::process::id(),
        crate::db::unix_now()
    ));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();
    let db = Database::open(&base.join("db"), base.join("dl")).expect("open db");

    let old_local = Track {
        id: "local_mv".to_string(),
        provider: MetadataProviderId::Local,
        title: "La Media Vuelta".to_string(),
        artists: vec![ArtistRef {
            id: String::new(),
            name: "Ballroom Orchestra".to_string(),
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
    };
    let new_sp = Track {
        id: "sp_ry".to_string(),
        provider: MetadataProviderId::Spotify,
        title: "Rincón Yucateco".to_string(),
        artists: vec![ArtistRef {
            id: String::new(),
            name: "Porter".to_string(),
        }],
        album: None,
        duration_ms: 210_000,
        cover_url: None,
        isrc: None,
        explicit: false,
        external_uri: None,
        local_path: None,
        local_folder: None,
        yt_video_id: None,
    };

    db.toggle_local_like(&old_local).unwrap();
    let head_ts = crate::db::unix_now() + 10;
    db.set_setting("spotify_liked_head_at", &head_ts.to_string()).unwrap();
    db.set_setting(
        "spotify_liked_cache",
        &serde_json::to_string(&vec![new_sp]).unwrap(),
    )
    .unwrap();

    let liked = collect_all_liked_tracks(&db);
    assert_eq!(liked[0].id, "sp_ry");
    assert_eq!(liked[1].id, "local_mv");

    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn upgrade_with_missing_spotify_head_at_keeps_spotify_list_first() {
    let base = std::env::temp_dir().join(format!(
        "spotmel_liked_upgrade_{}_{}",
        std::process::id(),
        crate::db::unix_now_ms()
    ));
    let _ = std::fs::remove_dir_all(&base);
    let db = Database::open(&base.join("db"), base.join("dl")).unwrap();
    let old_local = Track {
        id: "local_old".to_string(),
        provider: MetadataProviderId::Local,
        title: "Local Old".to_string(),
        artists: vec![ArtistRef { id: String::new(), name: "A".to_string() }],
        album: None,
        duration_ms: 180_000,
        cover_url: None,
        isrc: None,
        explicit: false,
        external_uri: None,
        local_path: Some("/music/old.mp3".to_string()),
        local_folder: None,
        yt_video_id: None,
    };
    let sp_top = Track {
        id: "sp_top".to_string(),
        provider: MetadataProviderId::Spotify,
        title: "Spotify Top".to_string(),
        artists: vec![ArtistRef { id: String::new(), name: "B".to_string() }],
        album: None,
        duration_ms: 200_000,
        cover_url: None,
        isrc: None,
        explicit: false,
        external_uri: None,
        local_path: None,
        local_folder: None,
        yt_video_id: None,
    };
    db.toggle_local_like(&old_local).unwrap();
    db.set_setting(
        "spotify_liked_cache",
        &serde_json::to_string(&vec![sp_top]).unwrap(),
    )
    .unwrap();

    let liked = collect_all_liked_tracks(&db);
    assert_eq!(liked[0].id, "sp_top");
    assert_eq!(liked[1].id, "local_old");

    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn drive_restore_without_head_at_places_newer_local_likes_above_spotify_cache() {
    let base = std::env::temp_dir().join(format!(
        "spotmel_drive_likes_{}_{}",
        std::process::id(),
        crate::db::unix_now_ms()
    ));
    let _ = std::fs::remove_dir_all(&base);
    let db = Database::open(&base.join("db"), base.join("dl")).unwrap();
    let mk = |id: &str, provider: MetadataProviderId, title: &str| Track {
        id: id.to_string(),
        provider,
        title: title.to_string(),
        artists: vec![ArtistRef { id: String::new(), name: "Artist".to_string() }],
        album: None,
        duration_ms: 200_000,
        cover_url: None,
        isrc: None,
        explicit: false,
        external_uri: None,
        local_path: None,
        local_folder: None,
        yt_video_id: None,
    };
    let sp_head = mk("sp_walrus", MetadataProviderId::Spotify, "I Am The Walrus");
    let newer_radio_like = mk("dz:476363402", MetadataProviderId::Ytmusic, "Clocks (Salsa 33 T/M)");

    db.toggle_local_like(&sp_head).unwrap();
    std::thread::sleep(std::time::Duration::from_millis(1050));
    db.toggle_local_like(&newer_radio_like).unwrap();
    db.set_setting(
        "spotify_liked_cache",
        &serde_json::to_string(&vec![sp_head.clone()]).unwrap(),
    )
    .unwrap();
    assert!(db.is_in_spotify_liked_cache(&sp_head.key()));
    assert!(!db.is_in_spotify_liked_cache(&newer_radio_like.key()));

    // No `spotify_liked_head_at` stored: baseline is inferred from `sp_head`'s `liked_at`.
    let liked = collect_all_liked_tracks(&db);
    assert_eq!(liked[0].id, "dz:476363402");
    assert_eq!(liked[1].id, "sp_walrus");

    // Deleting cache invalidates the in-memory lookup immediately.
    db.delete_setting("spotify_liked_cache").unwrap();
    assert!(!db.is_in_spotify_liked_cache(&sp_head.key()));

    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn parses_shared_spotify_and_ytmusic_urls() {
    assert_eq!(
        parse_external_music_url(
            "https://open.spotify.com/track/4tcLxWZs2YYmggQRWGsYTZ?si=bB6pk_FRQMass9b6QJKDbg&utm_source=whatsapp&sci=spotify%3Acard-config%3AXom3cpI5bCfwtncWP6cft"
        ),
        Some(ParsedExternalUrl {
            provider: MetadataProviderId::Spotify,
            kind: "track".to_string(),
            id: "4tcLxWZs2YYmggQRWGsYTZ".to_string(),
        })
    );
    assert_eq!(
        parse_external_music_url("https://open.spotify.com/intl-es/album/12345AbCdE?si=abc"),
        Some(ParsedExternalUrl {
            provider: MetadataProviderId::Spotify,
            kind: "album".to_string(),
            id: "12345AbCdE".to_string(),
        })
    );
    assert_eq!(
        parse_external_music_url("spotify:playlist:37i9dQZF1DXcBWIGoYBM5M"),
        Some(ParsedExternalUrl {
            provider: MetadataProviderId::Spotify,
            kind: "playlist".to_string(),
            id: "37i9dQZF1DXcBWIGoYBM5M".to_string(),
        })
    );
    assert_eq!(
        parse_external_music_url("https://music.youtube.com/watch?v=dQw4w9WgXcQ&si=xyz"),
        Some(ParsedExternalUrl {
            provider: MetadataProviderId::Ytmusic,
            kind: "track".to_string(),
            id: "dQw4w9WgXcQ".to_string(),
        })
    );
    assert_eq!(
        parse_external_music_url("https://open.spotify.com/search/Porter%20Garage"),
        Some(ParsedExternalUrl {
            provider: MetadataProviderId::Spotify,
            kind: "search".to_string(),
            id: "Porter Garage".to_string(),
        })
    );
    assert_eq!(
        parse_external_music_url("spotmel://track/spotify/4tcLxWZs2YYmggQRWGsYTZ"),
        Some(ParsedExternalUrl {
            provider: MetadataProviderId::Spotify,
            kind: "track".to_string(),
            id: "4tcLxWZs2YYmggQRWGsYTZ".to_string(),
        })
    );
}


#[test]
fn validate_open_spotify_url_blocks_spoofed_schemes_and_hosts() {
    assert!(validate_open_spotify_url("https://open.spotify.com/track/4uLU6hMCjMI75M1A2tKUQC").is_some());
    assert!(validate_open_spotify_url("http://open.spotify.com/track/abc").is_none());
    assert!(validate_open_spotify_url("file:///etc/passwd?open.spotify.com/").is_none());
    assert!(validate_open_spotify_url("https://evil.example/?u=open.spotify.com/track/1").is_none());
    assert!(validate_open_spotify_url("https://user@open.spotify.com/track/1").is_none());
    assert!(validate_open_spotify_url("https://open.spotify.com:8443/track/1").is_none());
    assert!(is_valid_spotify_id("4uLU6hMCjMI75M1A2tKUQC"));
    assert!(!is_valid_spotify_id("../evil?x=1"));
}
