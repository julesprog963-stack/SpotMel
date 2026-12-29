use crate::db::{unix_now, unix_now_ms, Database};
use crate::models::{ArtistRef, DownloadEntry, Track};
use crate::resolver::AudioResolver;
use reqwest::Client;
use std::collections::{HashSet, VecDeque};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tauri::{AppHandle, Emitter};
use tokio::sync::{Mutex, Notify};

#[cfg(not(target_os = "android"))]
mod local_scan;
mod metadata;
#[cfg(test)]
mod tests;
mod transfer;

#[cfg(not(target_os = "android"))]
pub use local_scan::scan_local_audio_dirs;
use metadata::sanitize_filename;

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
                let err_low = res
                    .as_ref()
                    .err()
                    .map(|e| e.to_lowercase())
                    .unwrap_or_default();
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
                let _ =
                    crate::audio::android::update_download_notification(false, done, done, "", 100);
            } else {
                let total = b.total.max(active_len as u32);
                let finished = b.completed + b.failed;
                let frac = ((finished as f32) + b.current_track_progress.clamp(0.0, 0.99))
                    / (total.max(1) as f32);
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
}
