use crate::db::{unix_now, Database};
use crate::models::{ArtistRef, DownloadEntry, MetadataProviderId, Track};
use crate::resolver::AudioResolver;
use futures_util::StreamExt;
use reqwest::Client;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tauri::{AppHandle, Emitter};
use tokio::io::AsyncWriteExt;
use tokio::sync::{Mutex, Semaphore};

#[derive(Clone)]
pub struct DownloadManager {
    db: Database,
    resolver: AudioResolver,
    http: Client,
    semaphore: Arc<Semaphore>,
    active_keys: Arc<Mutex<HashSet<String>>>,
}

impl DownloadManager {
    pub fn new(db: Database, resolver: AudioResolver, http: Client) -> Self {
        Self {
            db,
            resolver,
            http,
            semaphore: Arc::new(Semaphore::new(3)),
            active_keys: Arc::new(Mutex::new(HashSet::new())),
        }
    }

    pub async fn enqueue_track(&self, app: AppHandle, track: Track) -> Result<(), String> {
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

        let settings = self.db.load_app_settings();
        let download_dir = PathBuf::from(&settings.download_dir);
        let _ = std::fs::create_dir_all(&download_dir);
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
            file_path: download_dir.join(format!("{safe_name}.webm")).to_string_lossy().to_string(),
            format: "webm".to_string(),
            file_size: 0,
            status: "waiting".to_string(),
            progress: 0.0,
            created_at: unix_now(),
        };
        self.db.upsert_download(&entry)?;
        let _ = app.emit("downloads-updated", self.db.list_downloads());

        let mgr = self.clone();
        tokio::spawn(async move {
            let _permit = mgr.semaphore.acquire().await;
            let res = mgr.execute_download(&app, &track, &mut entry, &download_dir, &safe_name).await;
            if let Err(err) = res {
                entry.status = format!("failed: {err}");
                let _ = mgr.db.upsert_download(&entry);
                let _ = app.emit("downloads-updated", mgr.db.list_downloads());
            }
            let mut active = mgr.active_keys.lock().await;
            active.remove(&track_key);
        });

        Ok(())
    }

    pub async fn enqueue_many(&self, app: AppHandle, tracks: Vec<Track>) {
        for track in tracks {
            let _ = self.enqueue_track(app.clone(), track).await;
        }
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
                let _ = app.emit("downloads-updated", self.db.list_downloads());
                return Ok(());
            }
        }

        entry.status = "downloading".to_string();
        self.db.upsert_download(entry)?;
        let _ = app.emit("downloads-updated", self.db.list_downloads());

        let matched = self.resolver.resolve_match(track).await?;
        let settings = self.db.load_app_settings();
        let (stream_url, ext) = self
            .resolver
            .extract_stream_url(&matched.video_id, &settings.audio_quality)
            .await?;

        if !stream_url.starts_with("http") {
            return Err("Descarga directa pendiente en extractor nativo móvil.".to_string());
        }

        let final_path = download_dir.join(format!("{safe_name}.{ext}"));
        let part_path = download_dir.join(format!("{safe_name}.{ext}.part"));
        entry.format = ext;
        entry.file_path = final_path.to_string_lossy().to_string();

        let resp = self
            .http
            .get(&stream_url)
            .header("User-Agent", "Mozilla/5.0")
            .send()
            .await
            .map_err(|e| e.to_string())?;
        if !resp.status().is_success() {
            return Err(format!("HTTP {} al descargar audio", resp.status()));
        }

        let total_len = resp.content_length().unwrap_or(0);
        let mut file = tokio::fs::File::create(&part_path)
            .await
            .map_err(|e| e.to_string())?;

        let mut downloaded = 0u64;
        let mut last_emitted = 0.0f32;
        let mut stream = resp.bytes_stream();
        while let Some(chunk) = stream.next().await {
            let bytes = chunk.map_err(|e| e.to_string())?;
            file.write_all(&bytes).await.map_err(|e| e.to_string())?;
            downloaded += bytes.len() as u64;
            if total_len > 0 {
                let p = (downloaded as f32 / total_len as f32).clamp(0.0, 0.99);
                if p - last_emitted >= 0.05 {
                    last_emitted = p;
                    entry.progress = p;
                    entry.file_size = downloaded;
                    let _ = self.db.upsert_download(entry);
                    let _ = app.emit("downloads-updated", self.db.list_downloads());
                }
            }
        }
        file.flush().await.map_err(|e| e.to_string())?;
        drop(file);

        if downloaded < 1024 {
            let _ = tokio::fs::remove_file(&part_path).await;
            return Err("Archivo descargado incompleto o vacío.".to_string());
        }

        tokio::fs::rename(&part_path, &final_path)
            .await
            .map_err(|e| e.to_string())?;

        entry.file_size = downloaded;
        entry.progress = 1.0;
        entry.status = "completed".to_string();
        self.db.upsert_download(entry)?;
        let _ = app.emit("downloads-updated", self.db.list_downloads());
        Ok(())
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
