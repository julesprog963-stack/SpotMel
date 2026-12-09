use crate::db::{unix_now, unix_now_ms, Database};
use crate::models::{ArtistRef, DownloadEntry, MetadataProviderId, Track};
use crate::resolver::AudioResolver;
use futures_util::StreamExt;
use reqwest::{Client, StatusCode};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tauri::{AppHandle, Emitter};
use tokio::io::AsyncWriteExt;
use tokio::sync::{Mutex, Semaphore};

const CHUNK_SIZE: u64 = 1024 * 1024; // 1 MB HTTP Range chunks
const DL_UA: &str =
    "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/134.0.0.0 Safari/537.36";

#[derive(Default)]
struct BatchProgress {
    total: u32,
    completed: u32,
    failed: u32,
    current_title: String,
    current_track_progress: f32,
}

#[derive(Clone)]
pub struct DownloadManager {
    db: Database,
    resolver: AudioResolver,
    dl_http: Client,
    semaphore: Arc<Semaphore>,
    active_keys: Arc<Mutex<HashSet<String>>>,
    batch: Arc<Mutex<BatchProgress>>,
    last_emit_ms: Arc<AtomicI64>,
    last_notif_ms: Arc<AtomicI64>,
}

impl DownloadManager {
    pub fn new(db: Database, resolver: AudioResolver, fallback_http: Client) -> Self {
        let dl_http = Client::builder()
            .connect_timeout(Duration::from_secs(20))
            .read_timeout(Duration::from_secs(30))
            .build()
            .unwrap_or(fallback_http);
        Self {
            db,
            resolver,
            dl_http,
            semaphore: Arc::new(Semaphore::new(2)),
            active_keys: Arc::new(Mutex::new(HashSet::new())),
            batch: Arc::new(Mutex::new(BatchProgress::default())),
            last_emit_ms: Arc::new(AtomicI64::new(0)),
            last_notif_ms: Arc::new(AtomicI64::new(0)),
        }
    }

    async fn rollback_queued_slot(&self, track_key: &str) {
        self.active_keys.lock().await.remove(track_key);
        let mut b = self.batch.lock().await;
        b.total = b.total.saturating_sub(1);
    }

    async fn push_android_notification(&self, force: bool) {
        #[cfg(target_os = "android")]
        {
            let now = unix_now_ms() as i64;
            let prev = self.last_notif_ms.load(Ordering::Relaxed);
            if !force && now - prev < 850 {
                return;
            }
            self.last_notif_ms.store(now, Ordering::Relaxed);

            let active_len = self.active_keys.lock().await.len();
            let mut b = self.batch.lock().await;
            if active_len == 0 {
                let done = b.completed;
                *b = BatchProgress::default();
                let _ = crate::audio::android::update_download_notification(false, done, done, "", 100);
            } else {
                let total = b.total.max(active_len as u32);
                let finished = b.completed + b.failed;
                let frac = ((finished as f32) + b.current_track_progress.clamp(0.0, 0.99)) / (total.max(1) as f32);
                let pct = (frac * 100.0).round().clamp(0.0, 99.0) as u32;
                let _ = crate::audio::android::update_download_notification(
                    true,
                    finished,
                    total,
                    &b.current_title,
                    pct,
                );
            }
        }
        #[cfg(not(target_os = "android"))]
        {
            let _ = force;
        }
    }

    pub async fn resume_interrupted(&self, app: AppHandle) {
        let pending: Vec<Track> = self
            .db
            .list_downloads()
            .into_iter()
            .filter(|d| d.status == "waiting" || d.status == "downloading")
            .map(|d| Track {
                id: d.track_id,
                provider: d.provider,
                title: d.title,
                artists: vec![ArtistRef {
                    id: String::new(),
                    name: d.artist,
                }],
                album: d.album.map(|name| crate::models::AlbumRef {
                    id: String::new(),
                    name,
                    cover_url: d.cover_url.clone(),
                }),
                duration_ms: d.duration_ms,
                cover_url: d.cover_url,
                isrc: None,
                explicit: false,
                external_uri: None,
                local_path: None,
                yt_video_id: None,
            })
            .collect();
        if !pending.is_empty() {
            self.enqueue_many(app, pending).await;
        }
    }

    fn emit_downloads(&self, app: &AppHandle, force: bool) {
        let now = unix_now_ms() as i64;
        let prev = self.last_emit_ms.load(Ordering::Relaxed);
        if !force && now - prev < 750 {
            return;
        }
        self.last_emit_ms.store(now, Ordering::Relaxed);
        let _ = app.emit("downloads-updated", self.db.list_downloads());
    }

    pub async fn enqueue_track(&self, app: AppHandle, track: Track) -> Result<(), String> {
        let res = self.enqueue_internal(app, track, true, true).await;
        self.push_android_notification(true).await;
        res
    }

    pub async fn enqueue_many(&self, app: AppHandle, tracks: Vec<Track>) {
        let is_bulk = tracks.len() > 2;
        for track in tracks {
            let _ = self.enqueue_internal(app.clone(), track, false, !is_bulk).await;
        }
        self.emit_downloads(&app, true);
        self.push_android_notification(true).await;
    }

    async fn enqueue_internal(
        &self,
        app: AppHandle,
        track: Track,
        emit_now: bool,
        notify_errors: bool,
    ) -> Result<(), String> {
        let track_key = track.key();
        if self.db.get_completed_download_path(&track_key).is_some() {
            return Ok(());
        }
        {
            let mut active = self.active_keys.lock().await;
            if !active.insert(track_key.clone()) {
                return Ok(());
            }
        }
        {
            let mut b = self.batch.lock().await;
            b.total += 1;
            if b.current_title.is_empty() {
                b.current_title = track.title.clone();
            }
        }

        let settings = self.db.load_app_settings();
        let download_dir = PathBuf::from(&settings.download_dir);
        if let Err(e) = std::fs::create_dir_all(&download_dir) {
            self.rollback_queued_slot(&track_key).await;
            return Err(format!("No se pudo crear carpeta de descargas: {e}"));
        }
        let safe_name = sanitize_filename(&format!(
            "{} - {} [{}]",
            track.primary_artist(),
            track.title,
            track.id
        ));

        let mut entry = DownloadEntry {
            track_key: track_key.clone(),
            provider: track.provider,
            track_id: track.id.clone(),
            title: track.title.clone(),
            artist: track.artists_display(),
            album: track.album.as_ref().map(|a| a.name.clone()),
            cover_url: track.cover_url.clone(),
            duration_ms: track.duration_ms,
            file_path: download_dir
                .join(format!("{safe_name}.m4a"))
                .to_string_lossy()
                .to_string(),
            format: "m4a".to_string(),
            file_size: 0,
            status: "waiting".to_string(),
            progress: 0.0,
            created_at: unix_now(),
        };
        if let Err(err) = self.db.upsert_download(&entry) {
            self.rollback_queued_slot(&track_key).await;
            return Err(err);
        }
        if emit_now {
            self.emit_downloads(&app, true);
        }

        let mgr = self.clone();
        tokio::spawn(async move {
            let _permit = mgr.semaphore.acquire().await;
            {
                let mut b = mgr.batch.lock().await;
                b.current_title = track.title.clone();
                b.current_track_progress = 0.02;
            }
            mgr.push_android_notification(true).await;

            let mut res = mgr
                .execute_download(&app, &track, &mut entry, &download_dir, &safe_name)
                .await;
            // Retry once on transient network/background hiccups
            if res.is_err() {
                tokio::time::sleep(Duration::from_millis(1400)).await;
                res = mgr
                    .execute_download(&app, &track, &mut entry, &download_dir, &safe_name)
                    .await;
            }

            if let Err(err) = res {
                entry.status = "failed".to_string();
                let _ = mgr.db.upsert_download(&entry);
                mgr.emit_downloads(&app, false);
                {
                    let mut b = mgr.batch.lock().await;
                    b.failed += 1;
                    b.current_track_progress = 0.0;
                }
                if notify_errors {
                    let _ = app.emit(
                        "download-error",
                        format!("No se pudo descargar \"{}\": {err}", track.title),
                    );
                }
            } else {
                let mut b = mgr.batch.lock().await;
                b.completed += 1;
                b.current_track_progress = 0.0;
            }
            {
                let mut active = mgr.active_keys.lock().await;
                active.remove(&track_key);
            }
            mgr.push_android_notification(true).await;
        });

        Ok(())
    }

    async fn execute_download(
        &self,
        app: &AppHandle,
        track: &Track,
        entry: &mut DownloadEntry,
        download_dir: &Path,
        safe_name: &str,
    ) -> Result<(), String> {
        if let Some(ref local) = track.local_path {
            if Path::new(local).exists() {
                entry.file_path = local.clone();
                entry.status = "completed".to_string();
                entry.progress = 1.0;
                self.db.upsert_download(entry)?;
                self.emit_downloads(app, true);
                return Ok(());
            }
        }

        entry.status = "downloading".to_string();
        entry.progress = 0.02;
        self.db.upsert_download(entry)?;
        self.emit_downloads(app, false);

        let matched = self.resolver.resolve_match(track).await?;
        let settings = self.db.load_app_settings();

        // Build candidate video IDs: primary match first, then fallback search if 403/failed
        let mut video_ids = vec![matched.video_id.clone()];
        let qualities: Vec<&str> = match settings.audio_quality.as_str() {
            "best" => vec!["best", "high", "medium"],
            "high" => vec!["high", "medium", "best"],
            _ => vec!["medium", "high"],
        };

        let mut last_err = "No se pudo descargar el audio.".to_string();
        let mut alt_loaded = false;

        let mut idx = 0usize;
        while idx < video_ids.len() {
            let vid = video_ids[idx].clone();
            idx += 1;

            for qual in &qualities {
                let Ok((stream_url, ext)) = self.resolver.extract_stream_url(&vid, qual).await else {
                    continue;
                };
                if !stream_url.starts_with("http") {
                    continue;
                }
                let final_path = download_dir.join(format!("{safe_name}.{ext}"));
                let part_path = download_dir.join(format!("{safe_name}.{ext}.part"));
                entry.format = ext.clone();
                entry.file_path = final_path.to_string_lossy().to_string();

                let attempt_res = self
                    .try_download_stream(app, entry, &stream_url, &part_path)
                    .await;

                match attempt_res {
                    Ok(bytes) if bytes >= 1024 => {
                        tokio::fs::rename(&part_path, &final_path)
                            .await
                            .map_err(|e| e.to_string())?;
                        entry.file_size = bytes;
                        entry.progress = 1.0;
                        entry.status = "completed".to_string();
                        self.db.upsert_download(entry)?;
                        self.emit_downloads(app, true);
                        return Ok(());
                    }
                    Ok(_) => {
                        let _ = tokio::fs::remove_file(&part_path).await;
                        last_err = "Archivo incompleto.".to_string();
                    }
                    Err(e) => {
                        let _ = tokio::fs::remove_file(&part_path).await;
                        last_err = e;
                    }
                }
            }

            if !alt_loaded {
                alt_loaded = true;
                if let Ok(cands) = self.resolver.search_candidates(track).await {
                    for c in cands.into_iter().take(2) {
                        if !video_ids.contains(&c.video_id) {
                            video_ids.push(c.video_id);
                        }
                    }
                }
            }
        }

        Err(last_err)
    }

    async fn try_download_stream(
        &self,
        app: &AppHandle,
        entry: &mut DownloadEntry,
        stream_url: &str,
        part_path: &Path,
    ) -> Result<u64, String> {
        // First try Range chunked download; if 403 Forbidden, immediately fall back to direct GET
        let mut file = tokio::fs::File::create(part_path)
            .await
            .map_err(|e| format!("Error creando archivo: {e}"))?;

        match self
            .download_with_ranges(app, entry, stream_url, &mut file)
            .await
        {
            Ok(bytes) => {
                file.flush().await.map_err(|e| e.to_string())?;
                Ok(bytes)
            }
            Err(err) if err.contains("403") => {
                drop(file);
                let _ = tokio::fs::remove_file(part_path).await;
                let mut file2 = tokio::fs::File::create(part_path)
                    .await
                    .map_err(|e| format!("Error creando archivo: {e}"))?;
                let bytes = self
                    .download_direct(app, entry, stream_url, &mut file2)
                    .await?;
                file2.flush().await.map_err(|e| e.to_string())?;
                Ok(bytes)
            }
            Err(err) => Err(err),
        }
    }

    async fn download_direct(
        &self,
        app: &AppHandle,
        entry: &mut DownloadEntry,
        stream_url: &str,
        file: &mut tokio::fs::File,
    ) -> Result<u64, String> {
        let resp = self
            .dl_http
            .get(stream_url)
            .header("User-Agent", DL_UA)
            .header("Origin", "https://www.youtube.com")
            .header("Referer", "https://www.youtube.com/")
            .send()
            .await
            .map_err(|e| format!("Error de red descargando: {e}"))?;

        if !resp.status().is_success() {
            return Err(format!("HTTP {} al descargar audio", resp.status()));
        }

        let total_len = resp.content_length().unwrap_or(0);
        let mut downloaded = 0u64;
        let mut last_emitted = 0.0f32;
        let mut stream = resp.bytes_stream();
        while let Some(chunk) = stream.next().await {
            let bytes = chunk.map_err(|e| format!("Error leyendo flujo: {e}"))?;
            file.write_all(&bytes).await.map_err(|e| e.to_string())?;
            downloaded += bytes.len() as u64;
            if total_len > 0 {
                let p = (downloaded as f32 / total_len as f32).clamp(0.0, 0.99);
                if p - last_emitted >= 0.12 {
                    last_emitted = p;
                    entry.progress = p;
                    entry.file_size = downloaded;
                    let _ = self.db.upsert_download(entry);
                    self.emit_downloads(app, false);
                    {
                        let mut b = self.batch.lock().await;
                        b.current_track_progress = p;
                    }
                    self.push_android_notification(false).await;
                }
            }
        }
        Ok(downloaded)
    }

    async fn download_with_ranges(
        &self,
        app: &AppHandle,
        entry: &mut DownloadEntry,
        stream_url: &str,
        file: &mut tokio::fs::File,
    ) -> Result<u64, String> {
        let mut downloaded = 0u64;
        let mut total_size: Option<u64> = None;
        let mut last_emitted = 0.0f32;

        loop {
            let range_end = match total_size {
                Some(total) => (downloaded + CHUNK_SIZE - 1).min(total.saturating_sub(1)),
                None => downloaded + CHUNK_SIZE - 1,
            };
            let range_header = format!("bytes={downloaded}-{range_end}");

            let mut attempt = 0u8;
            let resp = loop {
                attempt += 1;
                let res = self
                    .dl_http
                    .get(stream_url)
                    .header("User-Agent", DL_UA)
                    .header("Origin", "https://www.youtube.com")
                    .header("Referer", "https://www.youtube.com/")
                    .header("Range", &range_header)
                    .send()
                    .await;
                match res {
                    Ok(r)
                        if r.status().is_success() || r.status() == StatusCode::PARTIAL_CONTENT =>
                    {
                        break r;
                    }
                    Ok(r) if attempt < 2 && r.status().is_server_error() => {
                        tokio::time::sleep(Duration::from_millis(400 * attempt as u64)).await;
                    }
                    Ok(r) => {
                        return Err(format!("HTTP {} al descargar audio", r.status()));
                    }
                    Err(e) if attempt < 2 => {
                        let _ = e;
                        tokio::time::sleep(Duration::from_millis(400 * attempt as u64)).await;
                    }
                    Err(e) => {
                        return Err(format!("Error de red descargando: {e}"));
                    }
                }
            };

            let status = resp.status();
            if status == StatusCode::PARTIAL_CONTENT {
                if total_size.is_none() {
                    if let Some(cr) = resp
                        .headers()
                        .get(reqwest::header::CONTENT_RANGE)
                        .and_then(|v| v.to_str().ok())
                    {
                        if let Some((_, total_str)) = cr.rsplit_once('/') {
                            if let Ok(parsed) = total_str.parse::<u64>() {
                                total_size = Some(parsed);
                            }
                        }
                    }
                }
                let bytes = resp
                    .bytes()
                    .await
                    .map_err(|e| format!("Error leyendo bloque de audio: {e}"))?;
                if bytes.is_empty() {
                    break;
                }
                file.write_all(&bytes).await.map_err(|e| e.to_string())?;
                downloaded += bytes.len() as u64;

                if let Some(total) = total_size {
                    if total > 0 {
                        let p = (downloaded as f32 / total as f32).clamp(0.0, 0.99);
                        if p - last_emitted >= 0.12 {
                            last_emitted = p;
                            entry.progress = p;
                            entry.file_size = downloaded;
                            let _ = self.db.upsert_download(entry);
                            self.emit_downloads(app, false);
                        }
                    }
                    if downloaded >= total {
                        break;
                    }
                } else if (bytes.len() as u64) < CHUNK_SIZE {
                    break;
                }
            } else {
                let total_len = resp.content_length().unwrap_or(0);
                let mut stream = resp.bytes_stream();
                while let Some(chunk) = stream.next().await {
                    let bytes = chunk.map_err(|e| format!("Error leyendo flujo: {e}"))?;
                    file.write_all(&bytes).await.map_err(|e| e.to_string())?;
                    downloaded += bytes.len() as u64;
                    if total_len > 0 {
                        let p = (downloaded as f32 / total_len as f32).clamp(0.0, 0.99);
                        if p - last_emitted >= 0.12 {
                            last_emitted = p;
                            entry.progress = p;
                            entry.file_size = downloaded;
                            let _ = self.db.upsert_download(entry);
                            self.emit_downloads(app, false);
                        }
                    }
                }
                break;
            }
        }

        Ok(downloaded)
    }
}

pub fn scan_local_audio_dirs(db: &Database, dirs: &[String]) -> Result<Vec<Track>, String> {
    let mut found = Vec::new();
    let exts = ["mp3", "flac", "ogg", "opus", "m4a", "wav", "aac", "webm"];
    for dir in dirs {
        let root = Path::new(dir);
        if !root.exists() {
            continue;
        }
        visit_audio_dir(root, &exts, &mut found, 0);
    }
    db.replace_local_tracks(&found)?;
    Ok(found)
}

fn visit_audio_dir(dir: &Path, exts: &[&str], out: &mut Vec<Track>, depth: usize) {
    if depth > 5 {
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            visit_audio_dir(&path, exts, out, depth + 1);
            continue;
        }
        let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
            continue;
        };
        if !exts.contains(&ext.to_ascii_lowercase().as_str()) {
            continue;
        }
        let stem = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("Pista local")
            .to_string();
        let (artist, title) = if let Some((a, t)) = stem.split_once(" - ") {
            (a.trim().to_string(), t.trim().to_string())
        } else {
            ("Archivo local".to_string(), stem.clone())
        };
        let path_str = path.to_string_lossy().to_string();
        out.push(Track {
            id: path_str.clone(),
            provider: MetadataProviderId::Local,
            title,
            artists: vec![ArtistRef {
                id: String::new(),
                name: artist,
            }],
            album: path
                .parent()
                .and_then(|p| p.file_name())
                .and_then(|n| n.to_str())
                .map(|folder| crate::models::AlbumRef {
                    id: folder.to_string(),
                    name: folder.to_string(),
                    cover_url: None,
                }),
            duration_ms: 0,
            cover_url: None,
            isrc: None,
            explicit: false,
            external_uri: None,
            local_path: Some(path_str),
            yt_video_id: None,
        });
    }
}

fn sanitize_filename(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|c| match c {
            '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' => '_',
            _ => c,
        })
        .collect();
    cleaned.chars().take(120).collect()
}
