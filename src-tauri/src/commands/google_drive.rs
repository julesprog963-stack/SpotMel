use super::AppServices;
use tauri::{AppHandle, Emitter, State};

fn backup_device_label() -> String {
    #[cfg(target_os = "android")]
    {
        "Android".to_string()
    }
    #[cfg(not(target_os = "android"))]
    {
        std::fs::read_to_string("/etc/hostname")
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| std::env::consts::OS.to_string())
    }
}

#[tauri::command]
pub async fn get_google_sync_status(
    svc: State<'_, AppServices>,
    check_remote: bool,
) -> Result<crate::models::GoogleSyncStatus, String> {
    Ok(svc.google_drive.get_status(check_remote).await)
}

#[tauri::command]
pub async fn start_google_login(
    app: AppHandle,
    svc: State<'_, AppServices>,
) -> Result<Option<crate::models::GoogleSyncStatus>, String> {
    #[cfg(target_os = "android")]
    {
        let _ = (app, svc);
        crate::audio::android::start_google_auth(false)?;
        Ok(None)
    }

    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    {
        use tauri_plugin_opener::OpenerExt;
        let (auth_url, verifier, state) = svc.google_drive.start_desktop_oauth()?;
        let gd = svc.google_drive.clone();
        let wait_handle = tokio::spawn(async move { gd.wait_for_desktop_callback(&state).await });
        tokio::task::yield_now().await;

        if let Err(e) = app.opener().open_url(&auth_url, None::<&str>) {
            wait_handle.abort();
            return Err(format!("No se pudo abrir el navegador para Google: {e}"));
        }

        let code = wait_handle
            .await
            .map_err(|e| format!("Tarea OAuth de Google interrumpida: {e}"))??;
        let status = svc
            .google_drive
            .exchange_desktop_code(&code, &verifier)
            .await?;
        let _ = app.emit("google-sync-updated", &status);
        Ok(Some(status))
    }

    #[cfg(target_os = "ios")]
    {
        let _ = (app, svc);
        Err("Google Drive aún no está disponible en iOS.".to_string())
    }
}

#[tauri::command]
pub async fn complete_google_token(
    app: AppHandle,
    svc: State<'_, AppServices>,
    access_token: Option<String>,
) -> Result<crate::models::GoogleSyncStatus, String> {
    let resolved = match access_token.filter(|s| !s.trim().is_empty()) {
        Some(v) => v,
        None => {
            #[cfg(target_os = "android")]
            {
                crate::audio::android::take_pending_google_token()
                    .ok_or_else(|| "No se recibió el token de acceso de Google.".to_string())?
            }
            #[cfg(not(target_os = "android"))]
            {
                return Err("No se recibió el token de acceso de Google.".to_string());
            }
        }
    };
    let status = svc
        .google_drive
        .complete_android_access_token(&resolved)
        .await?;
    let _ = app.emit("google-sync-updated", &status);
    Ok(status)
}

#[tauri::command]
pub fn logout_google(app: AppHandle, svc: State<'_, AppServices>) -> Result<(), String> {
    svc.google_drive.logout()?;
    let status = svc.google_drive.read_cached_status();
    let _ = app.emit("google-sync-updated", &status);
    Ok(())
}

#[tauri::command]
pub async fn backup_to_google_drive(
    app: AppHandle,
    svc: State<'_, AppServices>,
) -> Result<crate::models::GoogleSyncStatus, String> {
    let payload = svc.db.export_cloud_backup(&backup_device_label())?;
    let status = svc.google_drive.upload_backup(&payload).await?;
    let _ = app.emit("google-sync-updated", &status);
    Ok(status)
}

#[tauri::command]
pub async fn restore_from_google_drive(
    app: AppHandle,
    svc: State<'_, AppServices>,
) -> Result<crate::models::BackupImportSummary, String> {
    let (payload, _modified) = svc.google_drive.download_backup().await?;
    let summary = svc.db.import_cloud_backup(&payload)?;
    let _ = svc
        .db
        .set_setting("google_last_sync_at", &crate::db::unix_now().to_string());
    let status = svc.google_drive.read_cached_status();
    let _ = app.emit("likes-updated", ());
    let _ = app.emit("cloud-backup-restored", &summary);
    let _ = app.emit("google-sync-updated", &status);
    let settings = svc.db.load_app_settings();
    if settings.spotify_logged_in && !settings.offline_mode && svc.db.has_pending_spotify_sync() {
        let app_bg = app.clone();
        let db_bg = svc.db.clone();
        let spotify_bg = svc.spotify.clone();
        tokio::spawn(async move {
            let _ = super::library::flush_pending_spotify_sync(&app_bg, &db_bg, &spotify_bg).await;
        });
    }
    Ok(summary)
}
