use super::AppServices;
use crate::db::Database;
#[cfg(not(target_os = "android"))]
use crate::downloads::scan_local_audio_dirs;
use crate::models::{DownloadEntry, JamState, Track};
use crate::resolver::update_yt_dlp_binary;
use tauri::{AppHandle, State};

#[tauri::command]
pub async fn download_tracks(
    app: AppHandle,
    svc: State<'_, AppServices>,
    tracks: Vec<Track>,
) -> Result<(), String> {
    svc.downloads.enqueue_many(app, tracks).await;
    Ok(())
}

#[tauri::command]
pub fn list_downloads(svc: State<'_, AppServices>) -> Vec<DownloadEntry> {
    svc.db.list_downloads()
}

#[tauri::command]
pub fn delete_download(svc: State<'_, AppServices>, track_key: String) -> Result<(), String> {
    svc.db.delete_download(&track_key)
}

#[tauri::command]
pub async fn toggle_collection_sync(
    app: AppHandle,
    svc: State<'_, AppServices>,
    collection_key: String,
    synced: bool,
    tracks: Vec<Track>,
) -> Result<Vec<String>, String> {
    svc.db.set_collection_synced(&collection_key, synced)?;
    if synced && !tracks.is_empty() {
        svc.downloads.enqueue_many(app, tracks).await;
    }
    Ok(svc.db.list_synced_collections())
}

#[tauri::command]
pub fn list_synced_collections(svc: State<'_, AppServices>) -> Vec<String> {
    svc.db.list_synced_collections()
}

pub(super) fn scan_local_tracks_platform(db: &Database, dirs: &[String]) -> Result<Vec<Track>, String> {
    #[cfg(target_os = "android")]
    {
        let has_perm = crate::audio::android::has_local_audio_permission().unwrap_or(false);
        let has_saf = dirs.iter().any(|d| d.starts_with("content://"));
        if !has_perm && !has_saf {
            return Err(
                "Permiso de audio requerido en Android para escanear tu música local.".to_string(),
            );
        }
        let tracks = crate::audio::android::scan_android_local_audio(dirs)?;
        db.replace_local_tracks(&tracks)?;
        Ok(db.list_local_tracks())
    }
    #[cfg(not(target_os = "android"))]
    {
        scan_local_audio_dirs(db, dirs)?;
        Ok(db.list_local_tracks())
    }
}

#[tauri::command]
pub async fn request_local_audio_permission() -> Result<bool, String> {
    #[cfg(target_os = "android")]
    {
        crate::audio::android::request_local_audio_permission().await
    }
    #[cfg(not(target_os = "android"))]
    {
        Ok(true)
    }
}

#[tauri::command]
pub async fn pick_local_music_dir(app: AppHandle) -> Result<Option<String>, String> {
    #[cfg(target_os = "android")]
    {
        let _ = app;
        crate::audio::android::pick_local_music_folder().await
    }
    #[cfg(not(target_os = "android"))]
    {
        use tauri_plugin_dialog::DialogExt;
        let (tx, rx) = tokio::sync::oneshot::channel();
        app.dialog().file().pick_folder(move |folder| {
            let path = folder.and_then(|fp| fp.into_path().ok()).map(|p| p.to_string_lossy().to_string());
            let _ = tx.send(path);
        });
        rx.await.map_err(|e| e.to_string())
    }
}

#[tauri::command]
pub async fn scan_local_files(
    app: AppHandle,
    svc: State<'_, AppServices>,
) -> Result<crate::db::LocalLibraryPayload, String> {
    #[cfg(target_os = "android")]
    {
        let settings = svc.db.load_app_settings();
        let has_saf = settings.local_music_dirs.iter().any(|d| d.starts_with("content://"));
        if !has_saf && !crate::audio::android::has_local_audio_permission().unwrap_or(false) {
            let granted = crate::audio::android::request_local_audio_permission().await?;
            if !granted {
                return Err("Permiso de audio denegado. Concédelo para escanear tus archivos FLAC/MP3/Opus.".to_string());
            }
        }
    }
    let settings = svc.db.load_app_settings();
    let db = svc.db.clone();
    let db_for_payload = svc.db.clone();
    let dirs = settings.local_music_dirs;
    let payload = tokio::task::spawn_blocking(move || {
        scan_local_tracks_platform(&db, &dirs)?;
        Ok::<_, String>(db_for_payload.list_local_library_payload())
    })
    .await
    .map_err(|e| e.to_string())??;
    crate::local_enrich::spawn_local_enrichment(
        app,
        svc.db.clone(),
        svc.http.clone(),
        svc.ytmusic.clone(),
    );
    Ok(payload)
}

#[tauri::command]
pub fn list_local_files(svc: State<'_, AppServices>) -> crate::db::LocalLibraryPayload {
    svc.db.list_local_library_payload()
}

#[tauri::command]
pub async fn update_yt_dlp() -> Result<String, String> {
    tokio::task::spawn_blocking(update_yt_dlp_binary)
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn start_jam_host(
    svc: State<'_, AppServices>,
    display_name: Option<String>,
) -> Result<JamState, String> {
    let st = svc.jam.start_host(display_name).await?;
    let snap = svc.player.snapshot().await;
    if let Some(code) = st.room_code.clone() {
        svc.jam
            .broadcast_host_state(crate::jam::JamSyncPayload {
                room_code: code,
                participants: st.participants.clone(),
                current_track: snap.current_track,
                playing: matches!(snap.status, crate::models::PlaybackStatus::Playing),
                position_ms: snap.position_ms,
                server_time_ms: crate::db::unix_now_ms(),
                next_in_queue: snap.next_in_queue,
                session_token: None,
            })
            .await;
    }
    Ok(st)
}

#[tauri::command]
pub async fn join_jam_room(
    svc: State<'_, AppServices>,
    server_url: String,
    room_code: String,
    display_name: Option<String>,
) -> Result<JamState, String> {
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
    let res = svc
        .jam
        .join_room(&server_url, &room_code, display_name, tx)
        .await?;
    let player = svc.player.clone();
    tauri::async_runtime::spawn(async move {
        while let Some(payload) = rx.recv().await {
            player.apply_guest_jam_sync(payload).await;
        }
    });
    Ok(res)
}

#[tauri::command]
pub async fn kick_jam_participant(
    svc: State<'_, AppServices>,
    participant_id: String,
) -> Result<JamState, String> {
    svc.jam.kick_participant(&participant_id).await
}

#[tauri::command]
pub async fn leave_jam(svc: State<'_, AppServices>) -> Result<JamState, String> {
    Ok(svc.jam.leave().await)
}

#[tauri::command]
pub async fn check_app_update(
    svc: State<'_, AppServices>,
) -> Result<crate::updater::UpdateInfo, String> {
    crate::updater::check_for_updates(&svc.http).await
}
