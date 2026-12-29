use crate::db::{unix_now, unix_now_ms, Database};
use crate::models::{ArtistRef, DownloadEntry, MetadataProviderId, Track};
use crate::resolver::AudioResolver;
#[cfg(not(target_os = "android"))]
use base64::{engine::general_purpose::STANDARD, Engine as _};
use futures_util::StreamExt;
#[cfg(not(target_os = "android"))]
use lofty::file::AudioFile;
use lofty::file::TaggedFileExt;
use lofty::picture::{MimeType, Picture, PictureType};
use lofty::probe::Probe;
use lofty::tag::{Accessor, ItemKey, Tag, TagExt};
use reqwest::{Client, StatusCode};
#[cfg(not(target_os = "android"))]
use std::collections::HashMap;
use std::collections::{HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tauri::{AppHandle, Emitter};
use tokio::io::AsyncWriteExt;
use tokio::sync::{Mutex, Notify};

const CHUNK_SIZE: u64 = 1024 * 1024; // 1 MB HTTP Range chunks

async fn fetch_cover_bytes(http: &Client, url: &str) -> Option<(Vec<u8>, MimeType)> {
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

fn embed_download_metadata(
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
const DL_UA: &str =
    "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/134.0.0.0 Safari/537.36";
const WORKER_COUNT: usize = 2;

#[derive(Default)]
struct BatchProgress {
    total: u32,
    completed: u32,
    failed: u32,
    current_title: String,
    current_track_progress: f32,
}

#[derive(Clone)]
struct QueueJob {
    app: AppHandle,
    track: Track,
    entry: DownloadEntry,
    download_dir: PathBuf,
    safe_name: String,
    notify_errors: bool,
}

#[derive(Clone)]
pub struct DownloadManager {
    db: Database,
    resolver: AudioResolver,
    dl_http: Client,
    active_keys: Arc<Mutex<HashSet<String>>>,
    queue: Arc<Mutex<VecDeque<QueueJob>>>,
    queue_notify: Arc<Notify>,
    workers_started: Arc<AtomicBool>,
    batch: Arc<Mutex<BatchProgress>>,
    last_emit_ms: Arc<AtomicI64>,
    last_item_emit_ms: Arc<AtomicI64>,
    #[cfg(target_os = "android")]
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
            active_keys: Arc::new(Mutex::new(HashSet::new())),
            queue: Arc::new(Mutex::new(VecDeque::new())),
            queue_notify: Arc::new(Notify::new()),
            workers_started: Arc::new(AtomicBool::new(false)),
            batch: Arc::new(Mutex::new(BatchProgress::default())),
            last_emit_ms: Arc::new(AtomicI64::new(0)),
            last_item_emit_ms: Arc::new(AtomicI64::new(0)),
            #[cfg(target_os = "android")]
            last_notif_ms: Arc::new(AtomicI64::new(0)),
        }
    }

    fn ensure_workers_started(&self) {
        if self.workers_started.swap(true, Ordering::SeqCst) {
            return;
        }
        for _ in 0..WORKER_COUNT {
            let mgr = self.clone();
            tokio::spawn(async move {
                mgr.worker_loop().await;
            });
        }
    }

    async fn worker_loop(&self) {
        loop {
            let notified = self.queue_notify.notified();
            tokio::pin!(notified);
            let next_job = {
                let mut q = self.queue.lock().await;
                q.pop_front()
            };
            let Some(mut job) = next_job else {
                notified.await;
                continue;
            };

            let track_key = job.entry.track_key.clone();
            {
                let mut b = self.batch.lock().await;
                b.current_title = job.track.title.clone();
                b.current_track_progress = 0.02;
            }
            self.push_android_notification(true).await;

            let mut res = self
                .execute_download(
                    &job.app,
                    &job.track,
                    &mut job.entry,
                    &job.download_dir,
                    &job.safe_name,
                )
                .await;
            if res.is_err() {
                let err_low = res.as_ref().err().map(|e| e.to_lowercase()).unwrap_or_default();
                let non_transient = err_low.contains("age")
                    || err_low.contains("edad")
                    || err_low.contains("18")
                    || err_low.contains("inappropriate");
                if !non_transient {
                    tokio::time::sleep(Duration::from_millis(1200)).await;
                    res = self
                        .execute_download(
                            &job.app,
                            &job.track,
                            &mut job.entry,
                            &job.download_dir,
                            &job.safe_name,
                        )
                        .await;
                }
            }

            if let Err(err) = res {
                job.entry.status = "failed".to_string();
                let _ = self.db.upsert_download(&job.entry);
                self.emit_item(&job.app, &job.entry, true);
                {
                    let mut b = self.batch.lock().await;
                    b.failed += 1;
                    b.current_track_progress = 0.0;
                }
                if job.notify_errors {
                    let _ = job.app.emit(
                        "download-error",
                        format!("No se pudo descargar \"{}\": {err}", job.track.title),
                    );
                }
            } else {
                let mut b = self.batch.lock().await;
                b.completed += 1;
                b.current_track_progress = 0.0;
            }

            let remaining_active = {
                let mut active = self.active_keys.lock().await;
                active.remove(&track_key);
                active.len()
            };
            if remaining_active == 0 {
                self.emit_downloads(&job.app, true);
            }
            self.push_android_notification(remaining_active == 0).await;
        }
    }

    async fn push_android_notification(&self, force: bool) {
        #[cfg(target_os = "android")]
        {
            let now = unix_now_ms() as i64;
            let prev = self.last_notif_ms.load(Ordering::Relaxed);
            if !force && now - prev < 950 {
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
                local_folder: None,
                yt_video_id: None,
            })
            .collect();
        if !pending.is_empty() {
            self.enqueue_many(app, pending).await;
        }
    }

    fn should_emit_ui(&self) -> bool {
        #[cfg(target_os = "android")]
        {
            crate::audio::android::is_foreground()
        }
        #[cfg(not(target_os = "android"))]
        {
            true
        }
    }

    fn emit_downloads(&self, app: &AppHandle, force: bool) {
        if !self.should_emit_ui() {
            return;
        }
        let now = unix_now_ms() as i64;
        let prev = self.last_emit_ms.load(Ordering::Relaxed);
        if !force && now - prev < 1800 {
            return;
        }
        self.last_emit_ms.store(now, Ordering::Relaxed);
        let _ = app.emit("downloads-updated", self.db.list_downloads());
    }

    fn emit_item(&self, app: &AppHandle, entry: &DownloadEntry, force: bool) {
        if !self.should_emit_ui() {
            return;
        }
        let now = unix_now_ms() as i64;
        let prev = self.last_item_emit_ms.load(Ordering::Relaxed);
        if !force && now - prev < 450 {
            return;
        }
        self.last_item_emit_ms.store(now, Ordering::Relaxed);
        let _ = app.emit("download-item-updated", entry);
    }

    pub async fn enqueue_track(&self, app: AppHandle, track: Track) -> Result<(), String> {
        self.enqueue_many_internal(app, vec![track], true).await
    }

    pub async fn enqueue_many(&self, app: AppHandle, tracks: Vec<Track>) {
        let is_bulk = tracks.len() > 2;
        let _ = self.enqueue_many_internal(app, tracks, !is_bulk).await;
    }

    async fn enqueue_many_internal(
        &self,
        app: AppHandle,
        tracks: Vec<Track>,
        notify_errors: bool,
    ) -> Result<(), String> {
        if tracks.is_empty() {
            return Ok(());
        }
        self.ensure_workers_started();

        let settings = self.db.load_app_settings();
        let download_dir = PathBuf::from(&settings.download_dir);
        std::fs::create_dir_all(&download_dir)
            .map_err(|e| format!("No se pudo crear carpeta de descargas: {e}"))?;

        let now = unix_now();
        let mut candidate_entries = Vec::with_capacity(tracks.len());
        let mut candidate_tracks = Vec::with_capacity(tracks.len());

        {
            let mut active = self.active_keys.lock().await;
            for track in tracks {
                let key = track.key();
                if !active.insert(key.clone()) {
                    continue;
                }
                let safe_name = sanitize_filename(&format!(
                    "{} - {} [{}]",
                    track.primary_artist(),
                    track.title,
                    track.id
                ));
                let entry = DownloadEntry {
                    track_key: key,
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
                    created_at: now,
                };
                candidate_entries.push(entry);
                candidate_tracks.push((track, safe_name));
            }
        }

        if candidate_entries.is_empty() {
            return Ok(());
        }

        let accepted = match self.db.enqueue_downloads_batch(&candidate_entries) {
            Ok(acc) => acc,
            Err(e) => {
                let mut active = self.active_keys.lock().await;
                for ent in &candidate_entries {
                    active.remove(&ent.track_key);
                }
                return Err(e);
            }
        };

        let accepted_set: HashSet<String> = accepted.iter().map(|e| e.track_key.clone()).collect();
        let mut jobs = Vec::with_capacity(accepted.len());
        {
            let mut active = self.active_keys.lock().await;
            for (ent, (track, safe_name)) in candidate_entries.into_iter().zip(candidate_tracks) {
                if accepted_set.contains(&ent.track_key) {
                    jobs.push(QueueJob {
                        app: app.clone(),
                        track,
                        entry: ent,
                        download_dir: download_dir.clone(),
                        safe_name,
                        notify_errors,
                    });
                } else {
                    active.remove(&ent.track_key);
                }
            }
        }

        if jobs.is_empty() {
            return Ok(());
        }

        {
            let mut b = self.batch.lock().await;
            b.total += jobs.len() as u32;
            if b.current_title.is_empty() {
                b.current_title = jobs[0].track.title.clone();
            }
        }
        {
            let mut q = self.queue.lock().await;
            for j in jobs {
                q.push_back(j);
            }
        }
        self.queue_notify.notify_waiters();
        self.emit_downloads(&app, true);
        self.push_android_notification(true).await;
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
        if track.provider == MetadataProviderId::Local {
            if let Some(ref local) = track.local_path {
                if Path::new(local).exists() {
                    return Err("Las pistas locales ya están disponibles en tu dispositivo.".to_string());
                }
            }
        }

        entry.status = "downloading".to_string();
        entry.progress = 0.02;
        self.db.upsert_download(entry)?;
        self.emit_item(app, entry, false);

        let matched = self.resolver.resolve_match(track).await?;
        let settings = self.db.load_app_settings();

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
                let (stream_url, ext) = match self.resolver.extract_stream_url(&vid, qual).await {
                    Ok(pair) => pair,
                    Err(e) => {
                        let low = e.to_lowercase();
                        last_err = e;
                        if low.contains("age")
                            || low.contains("edad")
                            || low.contains("18")
                            || low.contains("inappropriate")
                            || low.contains("unavailable")
                        {
                            break;
                        }
                        continue;
                    }
                };
                if !stream_url.starts_with("http") {
                    continue;
                }
                let safe_ext = sanitize_audio_ext(&ext);
                let final_path = download_dir.join(format!("{safe_name}.{safe_ext}"));
                let part_path = download_dir.join(format!("{safe_name}.{safe_ext}.part"));
                entry.format = safe_ext.to_string();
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
                        self.emit_item(app, entry, true);
                        let db_lyrics = self.db.clone();
                        let http_meta = self.dl_http.clone();
                        let track_meta = track.clone();
                        let path_meta = final_path.clone();
                        tokio::spawn(async move {
                            let cached_lyrics = match db_lyrics.get_cached_lyrics(&track_meta.key()) {
                                Some(l) => Some(l),
                                None => crate::lyrics::fetch_lyrics(&db_lyrics, &http_meta, &track_meta)
                                    .await
                                    .ok()
                                    .filter(|l| !l.lines.is_empty()),
                            };
                            let cover_bytes = match track_meta.cover_url.as_deref() {
                                Some(url) if url.starts_with("https://") || url.starts_with("http://") => {
                                    fetch_cover_bytes(&http_meta, url).await
                                }
                                _ => None,
                            };
                            let lyrics_text = cached_lyrics.and_then(|l| l.plain);
                            let _ = tokio::task::spawn_blocking(move || {
                                embed_download_metadata(&path_meta, &track_meta, cover_bytes, lyrics_text);
                            })
                            .await;
                        });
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
                    for c in cands.into_iter().take(5) {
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
                    self.emit_item(app, entry, false);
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
                            self.emit_item(app, entry, false);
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
                            self.emit_item(app, entry, false);
                        }
                    }
                }
                break;
            }
        }

        Ok(downloaded)
    }
}

#[cfg(not(target_os = "android"))]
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
        al.cmp(bl)
            .then_with(|| a.local_path.cmp(&b.local_path))
    });
    db.replace_local_tracks_with_sigs(&resolved)?;
    Ok(resolved.into_iter().map(|(t, _)| t).collect())
}

#[cfg(not(target_os = "android"))]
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

#[cfg(not(target_os = "android"))]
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

    #[cfg(not(target_os = "android"))]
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
                if out.status.success() && !out.stdout.is_empty() && out.stdout.len() <= MAX_FALLBACK_BYTES {
                    return Some(format!("data:image/jpeg;base64,{}", STANDARD.encode(&out.stdout)));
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

#[cfg(not(target_os = "android"))]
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

#[cfg(not(target_os = "android"))]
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
            if let Some(t) = tag.title().as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                title = t.to_string();
            }
            if let Some(a) = tag.artist().as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                artist = a.to_string();
            }
            if let Some(al) = tag.album().as_deref().map(str::trim).filter(|s| !s.is_empty()) {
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

#[cfg(not(target_os = "android"))]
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitize_filename_replaces_illegal_chars_and_truncates() {
        let raw = r#"Artista / Título: "Especial"? * <test> | \ok"#;
        let clean = sanitize_filename(raw);
        assert!(!clean.contains('/'));
        assert!(!clean.contains(':'));
        assert!(!clean.contains('"'));
        assert!(!clean.contains('*'));
        assert!(!clean.contains('|'));
        assert!(!clean.contains('\\'));
        let long = "a".repeat(200);
        let _ = sanitize_filename(&long);
        assert_eq!(sanitize_filename(&long).chars().count(), 120);
    }

    #[test]
    fn scan_local_audio_dirs_deduplicates_and_reads_supported_extensions() {
        let base = std::env::temp_dir().join(format!(
            "spotmel_local_scan_test_{}_{}",
            std::process::id(),
            unix_now_ms()
        ));
        let _ = std::fs::remove_dir_all(&base);
        let music_dir = base.join("AlbumX");
        std::fs::create_dir_all(&music_dir).unwrap();
        std::fs::write(music_dir.join("Soda - Persiana.flac"), b"not a real flac").unwrap();
        std::fs::write(music_dir.join("Track02.opus"), b"not a real opus").unwrap();
        std::fs::write(music_dir.join("Porter - Xoloitzcuintle Chicloso.mp4"), b"not a real mp4").unwrap();
        std::fs::write(music_dir.join("notes.txt"), b"ignore me").unwrap();

        let db = Database::open(&base.join("db"), base.join("dl")).expect("open db");
        let dir_str = music_dir.to_string_lossy().to_string();
        let tracks = scan_local_audio_dirs(&db, &[dir_str.clone(), dir_str]).expect("scan");
        assert_eq!(tracks.len(), 3);
        assert!(tracks
            .iter()
            .any(|t| t.title == "Persiana"
                && t.artists[0].name == "Soda"
                && t.local_folder.as_deref() == Some("AlbumX")));
        assert!(tracks
            .iter()
            .any(|t| t.title == "Track02"
                && t.provider == MetadataProviderId::Local
                && t.local_folder.as_deref() == Some("AlbumX")));
        assert!(tracks
            .iter()
            .any(|t| t.title == "Xoloitzcuintle Chicloso"
                && t.artists[0].name == "Porter"
                && t.local_folder.as_deref() == Some("AlbumX")));
        assert_eq!(db.list_local_tracks().len(), 3);

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    #[ignore]
    fn bench_local_scan_3000_tracks() {
        let base = std::env::temp_dir().join(format!(
            "spotmel_bench_3k_{}_{}",
            std::process::id(),
            unix_now_ms()
        ));
        let _ = std::fs::remove_dir_all(&base);
        // 100 album folders x 30 tracks = 3,000 tracks, each folder with a distinct ~20 KB cover.jpg
        let mut dir_list = Vec::new();
        for a in 0..100 {
            let dir = base.join("music").join(format!("Album_{a:03}"));
            std::fs::create_dir_all(&dir).unwrap();
            let mut fake_cover = vec![0xABu8; 20 * 1024];
            fake_cover[0] = a as u8;
            fake_cover[1] = (a as u8).wrapping_mul(37);
            std::fs::write(dir.join("cover.jpg"), &fake_cover).unwrap();
            for t in 0..30 {
                std::fs::write(
                    dir.join(format!("Artist_{a:03} - Track_{t:02}.flac")),
                    b"not a real flac payload",
                )
                .unwrap();
            }
            if a == 0 {
                dir_list.push(base.join("music").to_string_lossy().to_string());
            }
        }

        let db = Database::open(&base.join("db"), base.join("dl")).expect("open db");

        let t0 = std::time::Instant::now();
        let cold = scan_local_audio_dirs(&db, &dir_list).expect("cold scan");
        let cold_ms = t0.elapsed().as_millis();

        let t1 = std::time::Instant::now();
        let warm = scan_local_audio_dirs(&db, &dir_list).expect("warm scan");
        let warm_ms = t1.elapsed().as_millis();

        let t2 = std::time::Instant::now();
        let payload = db.list_local_library_payload();
        let list_ms = t2.elapsed().as_millis();

        let t3 = std::time::Instant::now();
        let json = serde_json::to_string(&payload).expect("serialize");
        let ser_ms = t3.elapsed().as_millis();

        let t4 = std::time::Instant::now();
        let _parsed: serde_json::Value = serde_json::from_str(&json).expect("deserialize");
        let de_ms = t4.elapsed().as_millis();

        let db_file = base.join("db").join("spotmel.db");
        let wal_file = base.join("db").join("spotmel.db-wal");
        let db_bytes = std::fs::metadata(&db_file).map(|m| m.len()).unwrap_or(0)
            + std::fs::metadata(&wal_file).map(|m| m.len()).unwrap_or(0);

        println!(
            "BENCH 3000 tracks | cold_scan={}ms ({}) | warm_scan={}ms ({}) | db_list={}ms | ipc_json_bytes={} ({:.1} MB) | covers={} | ser={}ms | de={}ms | db_bytes={} ({:.1} MB)",
            cold_ms,
            cold.len(),
            warm_ms,
            warm.len(),
            list_ms,
            json.len(),
            json.len() as f64 / (1024.0 * 1024.0),
            payload.covers.len(),
            ser_ms,
            de_ms,
            db_bytes,
            db_bytes as f64 / (1024.0 * 1024.0),
        );

        let _ = std::fs::remove_dir_all(&base);
    }

    #[tokio::test]
    async fn queue_notify_registered_before_lock_never_loses_wakeup() {
        let queue: Arc<Mutex<VecDeque<u32>>> = Arc::new(Mutex::new(VecDeque::new()));
        let notify = Arc::new(Notify::new());
        let processed = Arc::new(std::sync::atomic::AtomicU32::new(0));

        let q_worker = queue.clone();
        let n_worker = notify.clone();
        let p_worker = processed.clone();
        let worker = tokio::spawn(async move {
            loop {
                let notified = n_worker.notified();
                tokio::pin!(notified);
                let item = { q_worker.lock().await.pop_front() };
                let Some(_) = item else {
                    notified.await;
                    continue;
                };
                if p_worker.fetch_add(1, Ordering::SeqCst) + 1 >= 50 {
                    break;
                }
            }
        });

        for i in 0..50u32 {
            {
                let mut q = queue.lock().await;
                q.push_back(i);
            }
            notify.notify_waiters();
            tokio::task::yield_now().await;
        }

        tokio::time::timeout(Duration::from_secs(3), worker)
            .await
            .expect("worker must not deadlock from lost notify")
            .expect("worker join");
        assert_eq!(processed.load(Ordering::SeqCst), 50);
    }

    #[test]
    fn sanitize_audio_ext_rejects_traversal_and_unsafe_extensions() {
        assert_eq!(sanitize_audio_ext("opus"), "opus");
        assert_eq!(sanitize_audio_ext(" M4A "), "m4a");
        assert_eq!(sanitize_audio_ext("m4a/../../evil"), "m4a");
        assert_eq!(sanitize_audio_ext("sh"), "m4a");
        assert_eq!(sanitize_audio_ext("desktop"), "m4a");
        assert_eq!(sanitize_audio_ext("opus\0"), "m4a");
    }
}
