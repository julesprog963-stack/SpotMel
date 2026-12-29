use super::auth::{build_sapisidhash, extract_sapisid, sha1_hex};
use super::parsers::parse_yt_web_video;
use serde_json::json;

#[test]
fn sha1_matches_rfc3174_test_vector() {
    assert_eq!(
        sha1_hex(b"abc"),
        "a9993e364706816aba3e25717850c26c9cd0d89d"
    );
}

#[test]
fn extract_sapisid_finds_secure_or_plain_cookie() {
    let header = "PREF=f4=4000000; __Secure-1PAPISID=fallback123; SAPISID=abc_123/xyz; SID=999";
    assert_eq!(extract_sapisid(header).as_deref(), Some("abc_123/xyz"));
    assert_eq!(
        extract_sapisid("__Secure-3PAPISID=sec3p; OTHER=1").as_deref(),
        Some("sec3p")
    );
    assert_eq!(
        extract_sapisid("__Secure-1PAPISID=sec1p; OTHER=1").as_deref(),
        Some("sec1p")
    );
    assert!(extract_sapisid("SID=only_sid").is_none());
}

#[test]
fn build_sapisidhash_formats_expected_header() {
    let hdr = build_sapisidhash("test_sid", 1_700_000_000);
    let expected = format!(
        "SAPISIDHASH 1700000000_{}",
        sha1_hex(b"1700000000 test_sid https://music.youtube.com")
    );
    assert_eq!(hdr, expected);
}

#[test]
fn parse_yt_web_video_extracts_id_title_owner_duration_and_thumb() {
    let sample = json!({
        "videoId": "xFrGuyw1V8s",
        "title": { "runs": [{ "text": "ABBA - Dancing Queen (Official Music Video)" }] },
        "ownerText": {
            "runs": [{
                "text": "ABBA",
                "navigationEndpoint": { "browseEndpoint": { "browseId": "UCuubAXN9AYgtcmSrD0frggQ" } }
            }]
        },
        "lengthText": { "simpleText": "3:53" },
        "thumbnail": { "thumbnails": [{ "url": "https://i.ytimg.com/vi/xFrGuyw1V8s/hqdefault.jpg" }] }
    });
    let track = parse_yt_web_video(&sample).expect("parse videoRenderer");
    assert_eq!(track.id, "xFrGuyw1V8s");
    assert_eq!(track.title, "ABBA - Dancing Queen (Official Music Video)");
    assert_eq!(track.artists.len(), 1);
    assert_eq!(track.artists[0].name, "ABBA");
    assert_eq!(track.duration_ms, 233_000);
    assert_eq!(
        track.cover_url.as_deref(),
        Some("https://i.ytimg.com/vi/xFrGuyw1V8s/hqdefault.jpg")
    );
}
