use serde::Serialize;
#[cfg(not(any(target_os = "android", target_os = "ios")))]
use std::process::Command;
use tauri::{AppHandle, Manager};

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EnvDiagnostics {
    pub platform: String,
    pub yt_dlp_version: Option<String>,
    pub mpv_available: bool,
    pub ffmpeg_available: bool,
    pub node_available: bool,
    pub cache_dir: String,
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn command_version(bin: &str, arg: &str) -> Option<String> {
    let output = Command::new(bin).arg(arg).output().ok()?;
    if !output.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&output.stdout).trim().to_string();
    text.lines().next().map(|l| l.trim().to_string())
}

#[tauri::command]
pub fn check_environment(app: AppHandle) -> EnvDiagnostics {
    let cache_dir = app
        .path()
        .app_cache_dir()
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_else(|_| "unavailable".to_string());

    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    let (yt_dlp_version, mpv_available, ffmpeg_available, node_available) = (
        command_version("yt-dlp", "--version"),
        command_version("mpv", "--version").is_some(),
        command_version("ffmpeg", "-version").is_some(),
        command_version("node", "--version").is_some(),
    );

    #[cfg(any(target_os = "android", target_os = "ios"))]
    let (yt_dlp_version, mpv_available, ffmpeg_available, node_available) =
        (None, false, false, false);

    EnvDiagnostics {
        platform: std::env::consts::OS.to_string(),
        yt_dlp_version,
        mpv_available,
        ffmpeg_available,
        node_available,
        cache_dir,
    }
}
