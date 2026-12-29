use crate::models::Track;
use lofty::file::TaggedFileExt;
use lofty::picture::{MimeType, Picture, PictureType};
use lofty::probe::Probe;
use lofty::tag::{Accessor, ItemKey, Tag, TagExt};
use reqwest::Client;
use std::path::Path;
use std::time::Duration;

pub(super) async fn fetch_cover_bytes(http: &Client, url: &str) -> Option<(Vec<u8>, MimeType)> {
    let resp = tokio::time::timeout(Duration::from_secs(10), http.get(url).send())
        .await
        .ok()?
        .ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let ct = resp
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_lowercase();
    let bytes = tokio::time::timeout(Duration::from_secs(12), resp.bytes())
        .await
        .ok()?
        .ok()?;
    if bytes.is_empty() || bytes.len() > 2 * 1024 * 1024 {
        return None;
    }
    let mime = if ct.contains("png") || bytes.starts_with(&[0x89, 0x50, 0x4E, 0x47]) {
        MimeType::Png
    } else if ct.contains("webp") {
        // Skip WebP for maximum car/USB hardware player compatibility; JPEG/PNG are universally supported
        return None;
    } else {
        MimeType::Jpeg
    };
    Some((bytes.to_vec(), mime))
}

pub(super) fn embed_download_metadata(
    path: &Path,
    track: &Track,
    cover: Option<(Vec<u8>, MimeType)>,
    lyrics: Option<String>,
) {
    let Ok(mut tagged_file) = Probe::open(path)
        .and_then(|p| Ok(p.guess_file_type()?))
        .and_then(|p| p.read())
    else {
        return;
    };
    let tag_type = tagged_file.primary_tag_type();
    if tagged_file.primary_tag_mut().is_none() {
        tagged_file.insert_tag(Tag::new(tag_type));
    }
    let Some(tag) = tagged_file.primary_tag_mut() else {
        return;
    };
    if !track.title.trim().is_empty() {
        tag.set_title(track.title.trim().to_string());
    }
    let artists = track.artists_display();
    if !artists.trim().is_empty() {
        tag.set_artist(artists.trim().to_string());
    }
    if let Some(ref album) = track.album {
        if !album.name.trim().is_empty() {
            tag.set_album(album.name.trim().to_string());
        }
    }
    if let Some(lrc) = lyrics.filter(|s| !s.trim().is_empty()) {
        tag.insert_text(ItemKey::Lyrics, lrc);
    }
    if let Some((img_bytes, mime)) = cover {
        let mut pic = Picture::new_unchecked(PictureType::CoverFront, Some(mime), None, img_bytes);
        pic.set_description(Some("Cover".to_string()));
        tag.push_picture(pic);
    }
    let _ = tag.save_to_path(path, lofty::config::WriteOptions::default());
}

pub(super) fn sanitize_filename(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|c| match c {
            '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' => '_',
            _ => c,
        })
        .collect();
    cleaned.chars().take(120).collect()
}

pub(crate) fn sanitize_audio_ext(ext: &str) -> &'static str {
    match ext.trim().to_ascii_lowercase().as_str() {
        "m4a" => "m4a",
        "webm" => "webm",
        "opus" => "opus",
        "ogg" => "ogg",
        "mp3" => "mp3",
        "mp4" => "mp4",
        "flac" => "flac",
        "wav" => "wav",
        "aac" => "aac",
        _ => "m4a",
    }
}
