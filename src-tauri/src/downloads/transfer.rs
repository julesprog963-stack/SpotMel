use super::metadata::{embed_download_metadata, fetch_cover_bytes, sanitize_audio_ext};
use super::DownloadManager;
use crate::models::{DownloadEntry, MetadataProviderId, Track};
use futures_util::StreamExt;
use reqwest::StatusCode;
use std::path::Path;
use std::time::Duration;
use tauri::AppHandle;
use tokio::io::AsyncWriteExt;

const CHUNK_SIZE: u64 = 1024 * 1024; // 1 MB HTTP Range chunks
const DL_UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/134.0.0.0 Safari/537.36";

impl DownloadManager {
    pub(super) async fn execute_download(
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
                    return Err(
                        "Las pistas locales ya están disponibles en tu dispositivo.".to_string()
                    );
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
                            let cached_lyrics = match db_lyrics.get_cached_lyrics(&track_meta.key())
                            {
                                Some(l) => Some(l),
                                None => {
                                    crate::lyrics::fetch_lyrics(&db_lyrics, &http_meta, &track_meta)
                                        .await
                                        .ok()
                                        .filter(|l| !l.lines.is_empty())
                                }
                            };
                            let cover_bytes = match track_meta.cover_url.as_deref() {
                                Some(url)
                                    if url.starts_with("https://")
                                        || url.starts_with("http://") =>
                                {
                                    fetch_cover_bytes(&http_meta, url).await
                                }
                                _ => None,
                            };
                            let lyrics_text = cached_lyrics.and_then(|l| l.plain);
                            let _ = tokio::task::spawn_blocking(move || {
                                embed_download_metadata(
                                    &path_meta,
                                    &track_meta,
                                    cover_bytes,
                                    lyrics_text,
                                );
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
