use super::downloads_local::scan_local_tracks_platform;
use super::AppServices;
use crate::models::{AppSettings, MetadataProviderId, ProfileStats, ShuffleMode};
use tauri::State;

#[tauri::command]
pub fn get_settings(svc: State<'_, AppServices>) -> AppSettings {
    svc.db.load_app_settings()
}

#[tauri::command]
pub fn update_local_profile(
    svc: State<'_, AppServices>,
    name: Option<String>,
    bio: Option<String>,
    avatar_data_url: Option<String>,
    clear_avatar: Option<bool>,
) -> Result<AppSettings, String> {
    if let Some(raw_name) = name {
        let trimmed: String = raw_name.trim().chars().take(40).collect();
        if trimmed.is_empty() {
            svc.db.delete_setting("local_user_name")?;
        } else {
            svc.db.set_setting("local_user_name", &trimmed)?;
        }
    }
    if let Some(raw_bio) = bio {
        let trimmed: String = raw_bio.trim().chars().take(140).collect();
        if trimmed.is_empty() {
            svc.db.delete_setting("local_user_bio")?;
        } else {
            svc.db.set_setting("local_user_bio", &trimmed)?;
        }
    }
    if clear_avatar == Some(true) {
        svc.db.delete_setting("local_user_avatar")?;
    } else if let Some(avatar) = avatar_data_url {
        let trimmed = avatar.trim();
        if trimmed.is_empty() {
            svc.db.delete_setting("local_user_avatar")?;
        } else if !trimmed.starts_with("data:image/") || trimmed.len() > 350_000 {
            return Err("Imagen de perfil inválida o demasiado grande.".to_string());
        } else {
            svc.db.set_setting("local_user_avatar", trimmed)?;
        }
    }
    Ok(svc.db.load_app_settings())
}

#[tauri::command]
pub fn get_profile_stats(svc: State<'_, AppServices>, range: String) -> ProfileStats {
    svc.db.compute_profile_stats(&range)
}

#[tauri::command]
pub fn record_usage_event(svc: State<'_, AppServices>, kind: String, value: String) {
    #[cfg(target_os = "android")]
    if kind == "mp3_skin" {
        crate::audio::android::set_widget_skin(&value).ok();
    }
    svc.db.record_usage_event(&kind, &value);
}

#[allow(clippy::too_many_arguments)]
#[tauri::command]
pub async fn update_settings(
    svc: State<'_, AppServices>,
    metadata_provider: Option<MetadataProviderId>,
    spotify_client_id: Option<String>,
    audio_quality: Option<String>,
    download_dir: Option<String>,
    local_music_dirs: Option<Vec<String>>,
    offline_mode: Option<bool>,
    auto_download_liked: Option<bool>,
    download_only_wifi: Option<bool>,
    shuffle_preference: Option<ShuffleMode>,
    autoplay: Option<bool>,
    gapless: Option<bool>,
    crossfade_secs: Option<u8>,
    normalize_volume: Option<bool>,
    minimize_to_tray: Option<bool>,
    eq_preset: Option<String>,
    eq_bands: Option<Vec<f32>>,
    theme_style: Option<String>,
) -> Result<AppSettings, String> {
    if let Some(p) = metadata_provider {
        svc.db.set_setting("metadata_provider", p.as_str())?;
    }
    if let Some(cid) = spotify_client_id {
        svc.db.set_setting("spotify_client_id", cid.trim())?;
    }
    if let Some(q) = audio_quality {
        svc.db.set_setting("audio_quality", &q)?;
    }
    if let Some(d) = download_dir {
        svc.db.set_setting("download_dir", &d)?;
    }
    if let Some(dirs) = local_music_dirs {
        let json = serde_json::to_string(&dirs).map_err(|e| e.to_string())?;
        svc.db.set_setting("local_music_dirs", &json)?;
        let db_bg = svc.db.clone();
        let dirs_bg = dirs.clone();
        let _ = tokio::task::spawn_blocking(move || scan_local_tracks_platform(&db_bg, &dirs_bg))
            .await;
    }
    if let Some(v) = offline_mode {
        svc.db
            .set_setting("offline_mode", if v { "true" } else { "false" })?;
    }
    if let Some(v) = auto_download_liked {
        svc.db
            .set_setting("auto_download_liked", if v { "true" } else { "false" })?;
    }
    if let Some(v) = download_only_wifi {
        svc.db
            .set_setting("download_only_wifi", if v { "true" } else { "false" })?;
    }
    if let Some(s) = shuffle_preference {
        let str_val = match s {
            ShuffleMode::FewerRepeats => "fewer_repeats",
            ShuffleMode::SmartShuffle => "smart_shuffle",
            _ => "classic",
        };
        svc.db.set_setting("shuffle_preference", str_val)?;
    }
    if let Some(v) = autoplay {
        svc.db
            .set_setting("autoplay", if v { "true" } else { "false" })?;
    }
    if let Some(v) = gapless {
        svc.db
            .set_setting("gapless", if v { "true" } else { "false" })?;
    }
    if let Some(v) = crossfade_secs {
        svc.db
            .set_setting("crossfade_secs", &v.min(12).to_string())?;
    }
    if let Some(v) = normalize_volume {
        svc.db
            .set_setting("normalize_volume", if v { "true" } else { "false" })?;
    }
    if let Some(v) = minimize_to_tray {
        svc.db
            .set_setting("minimize_to_tray", if v { "true" } else { "false" })?;
    }
    if let Some(preset) = eq_preset {
        svc.db.set_setting("eq_preset", &preset)?;
    }
    if let Some(bands) = eq_bands {
        if bands.len() == 10 {
            let json = serde_json::to_string(&bands).map_err(|e| e.to_string())?;
            svc.db.set_setting("eq_bands", &json)?;
        }
    }
    if let Some(style) = theme_style {
        let normalized = match style.as_str() {
            "pink" | "emerald" | "amber" | "violet" | "silver" | "crimson" | "cyan" | "coral"
            | "lime" | "indigo" | "rosegold" => style.as_str(),
            _ => "blue",
        };
        svc.db.set_setting("theme_style", normalized)?;
    }

    svc.player.apply_audio_settings().await;
    Ok(svc.db.load_app_settings())
}
