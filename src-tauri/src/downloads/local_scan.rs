use crate::db::Database;
use crate::models::{ArtistRef, MetadataProviderId, Track};
use base64::{engine::general_purpose::STANDARD, Engine as _};
use lofty::file::{AudioFile, TaggedFileExt};
use lofty::probe::Probe;
use lofty::tag::Accessor;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;

pub fn scan_local_audio_dirs(db: &Database, dirs: &[String]) -> Result<Vec<Track>, String> {
    let mut candidates: Vec<(String, PathBuf, String)> = Vec::new();
    let mut seen_paths = HashSet::new();
    let exts = [
        "mp3", "flac", "ogg", "opus", "m4a", "m4b", "mp4", "wav", "aac", "webm", "mpeg", "mpga",
        "3gp", "amr", "mka", "aif", "aiff", "wma",
    ];
    for dir in dirs {
        let root = Path::new(dir);
        if !root.exists() {
            continue;
        }
        collect_audio_paths(root, &exts, &mut candidates, &mut seen_paths, 0);
    }

    // Load cached (file_sig, track) so unchanged files skip lofty probing and cover encoding.
    let cached = db.list_local_track_cache();
    let mut resolved: Vec<(Track, String)> = Vec::with_capacity(candidates.len());
    let mut to_parse: Vec<(String, PathBuf, String)> = Vec::new();

    for (path_str, path, sig) in candidates {
        if !sig.is_empty() {
            if let Some((cached_sig, cached_track)) = cached.get(&path_str) {
                if cached_sig == &sig {
                    resolved.push((cached_track.clone(), sig));
                    continue;
                }
            }
        }
        to_parse.push((path_str, path, sig));
    }

    if !to_parse.is_empty() {
        let folder_cover_cache = std::sync::Mutex::new(HashMap::<PathBuf, Option<String>>::new());
        let workers = std::thread::available_parallelism()
            .map(|n| n.get().clamp(1, 4))
            .unwrap_or(2)
            .min(to_parse.len());

        let parsed: Vec<(Track, String)> = if workers <= 1 || to_parse.len() < 16 {
            to_parse
                .into_iter()
                .map(|(_ps, path, sig)| {
                    let t = build_local_track_from_path(&path, &folder_cover_cache);
                    (t, sig)
                })
                .collect()
        } else {
            let next_idx = std::sync::atomic::AtomicUsize::new(0);
            let mut results: Vec<(Track, String)> = Vec::with_capacity(to_parse.len());
            std::thread::scope(|scope| {
                let mut handles = Vec::with_capacity(workers);
                for _ in 0..workers {
                    let items = &to_parse;
                    let idx_ref = &next_idx;
                    let cache_ref = &folder_cover_cache;
                    handles.push(scope.spawn(move || {
                        let mut local_out = Vec::new();
                        loop {
                            let i = idx_ref.fetch_add(1, Ordering::Relaxed);
                            if i >= items.len() {
                                break;
                            }
                            let (_ps, path, sig) = &items[i];
                            local_out.push((
                                build_local_track_from_path(path, cache_ref),
                                sig.clone(),
                            ));
                        }
                        local_out
                    }));
                }
                for h in handles {
                    if let Ok(chunk) = h.join() {
                        results.extend(chunk);
                    }
                }
            });
            results
        };
        resolved.extend(parsed);
    }

    resolved.sort_by(|(a, _), (b, _)| {
        let al = a.album.as_ref().map(|x| x.name.as_str()).unwrap_or("");
        let bl = b.album.as_ref().map(|x| x.name.as_str()).unwrap_or("");
        al.cmp(bl).then_with(|| a.local_path.cmp(&b.local_path))
    });
    db.replace_local_tracks_with_sigs(&resolved)?;
    Ok(resolved.into_iter().map(|(t, _)| t).collect())
}

fn file_signature(path: &Path) -> String {
    let Ok(meta) = std::fs::metadata(path) else {
        return String::new();
    };
    let size = meta.len();
    let mtime_ms = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_millis())
        .unwrap_or(0);
    format!("{size}:{mtime_ms}")
}

fn encode_cover_data_url(bytes: &[u8], mime: Option<&str>) -> Option<String> {
    if bytes.is_empty() {
        return None;
    }
    const MAX_DIRECT_BYTES: usize = 96 * 1024;
    const MAX_FALLBACK_BYTES: usize = 256 * 1024;

    if bytes.len() <= MAX_DIRECT_BYTES {
        let safe_mime = mime
            .map(|m| m.trim())
            .filter(|m| m.starts_with("image/"))
            .unwrap_or("image/jpeg");
        return Some(format!("data:{safe_mime};base64,{}", STANDARD.encode(bytes)));
    }

    {
        use std::io::Write;
        use std::process::{Command, Stdio};

        if let Ok(mut child) = Command::new("ffmpeg")
            .args([
                "-hide_banner",
                "-loglevel",
                "error",
                "-i",
                "pipe:0",
                "-vf",
                "scale=192:192:force_original_aspect_ratio=decrease",
                "-frames:v",
                "1",
                "-f",
                "image2",
                "-c:v",
                "mjpeg",
                "-q:v",
                "6",
                "pipe:1",
            ])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
        {
            if let Some(mut stdin) = child.stdin.take() {
                let payload = bytes.to_vec();
                std::thread::spawn(move || {
                    let _ = stdin.write_all(&payload);
                });
            }
            if let Ok(out) = child.wait_with_output() {
                if out.status.success()
                    && !out.stdout.is_empty()
                    && out.stdout.len() <= MAX_FALLBACK_BYTES
                {
                    return Some(format!(
                        "data:image/jpeg;base64,{}",
                        STANDARD.encode(&out.stdout)
                    ));
                }
            }
        }
    }

    if bytes.len() <= MAX_FALLBACK_BYTES {
        let safe_mime = mime
            .map(|m| m.trim())
            .filter(|m| m.starts_with("image/"))
            .unwrap_or("image/jpeg");
        return Some(format!("data:{safe_mime};base64,{}", STANDARD.encode(bytes)));
    }
    None
}

fn find_folder_cover(
    dir: &Path,
    cache: &std::sync::Mutex<HashMap<PathBuf, Option<String>>>,
) -> Option<String> {
    if let Ok(guard) = cache.lock() {
        if let Some(cached) = guard.get(dir) {
            return cached.clone();
        }
    }
    let candidates = [
        ("cover.jpg", "image/jpeg"),
        ("cover.jpeg", "image/jpeg"),
        ("cover.png", "image/png"),
        ("folder.jpg", "image/jpeg"),
        ("folder.png", "image/png"),
        ("front.jpg", "image/jpeg"),
    ];
    let mut found = None;
    for (name, mime) in candidates {
        let p = dir.join(name);
        if p.is_file() {
            if let Ok(bytes) = std::fs::read(&p) {
                if let Some(url) = encode_cover_data_url(&bytes, Some(mime)) {
                    found = Some(url);
                    break;
                }
            }
        }
    }
    if let Ok(mut guard) = cache.lock() {
        guard.insert(dir.to_path_buf(), found.clone());
    }
    found
}

fn build_local_track_from_path(
    path: &Path,
    folder_cover_cache: &std::sync::Mutex<HashMap<PathBuf, Option<String>>>,
) -> Track {
    let stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("Pista local")
        .to_string();
    let (fallback_artist, fallback_title) = if let Some((a, t)) = stem.split_once(" - ") {
        (a.trim().to_string(), t.trim().to_string())
    } else {
        ("Archivo local".to_string(), stem.clone())
    };
    let folder_name = path
        .parent()
        .and_then(|p| p.file_name())
        .and_then(|n| n.to_str())
        .map(|s| s.to_string());

    let mut title = fallback_title;
    let mut artist = fallback_artist;
    let mut album_name = folder_name.clone();
    let mut duration_ms = 0u64;
    let mut cover_url: Option<String> = None;

    if let Ok(tagged) = Probe::open(path).and_then(|p| p.read()) {
        duration_ms = tagged.properties().duration().as_millis() as u64;
        if let Some(tag) = tagged.primary_tag().or_else(|| tagged.first_tag()) {
            if let Some(t) = tag
                .title()
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                title = t.to_string();
            }
            if let Some(a) = tag
                .artist()
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                artist = a.to_string();
            }
            if let Some(al) = tag
                .album()
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                album_name = Some(al.to_string());
            }
            if let Some(pic) = tag.pictures().first() {
                let mime = pic.mime_type().map(|m| m.as_str());
                cover_url = encode_cover_data_url(pic.data(), mime);
            }
        }
    }

    if cover_url.is_none() {
        if let Some(parent) = path.parent() {
            cover_url = find_folder_cover(parent, folder_cover_cache);
        }
    }

    let path_str = path.to_string_lossy().to_string();
    Track {
        id: path_str.clone(),
        provider: MetadataProviderId::Local,
        title,
        artists: vec![ArtistRef {
            id: String::new(),
            name: artist,
        }],
        album: album_name.map(|name| crate::models::AlbumRef {
            id: name.clone(),
            name,
            // Avoid duplicating large base64 cover strings inside album; UI reads track.coverUrl.
            cover_url: None,
        }),
        duration_ms,
        cover_url,
        isrc: None,
        explicit: false,
        external_uri: None,
        local_path: Some(path_str),
        local_folder: folder_name,
        yt_video_id: None,
    }
}

fn collect_audio_paths(
    dir: &Path,
    exts: &[&str],
    out: &mut Vec<(String, PathBuf, String)>,
    seen_paths: &mut HashSet<String>,
    depth: usize,
) {
    if depth > 6 {
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_audio_paths(&path, exts, out, seen_paths, depth + 1);
            continue;
        }
        let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
            continue;
        };
        if !exts.contains(&ext.to_ascii_lowercase().as_str()) {
            continue;
        }
        let path_str = path.to_string_lossy().to_string();
        if !seen_paths.insert(path_str.clone()) {
            continue;
        }
        let sig = file_signature(&path);
        out.push((path_str, path, sig));
    }
}
