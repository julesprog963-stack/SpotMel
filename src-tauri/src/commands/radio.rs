use super::AppServices;
use crate::models::{RadioMataloStation, RadioMataloVibe};
use tauri::State;

#[tauri::command]
pub async fn get_radio_matalo(
    services: State<'_, AppServices>,
    vibe: Option<String>,
    force_refresh: Option<bool>,
) -> Result<RadioMataloStation, String> {
    let parsed_vibe = vibe
        .as_deref()
        .map(RadioMataloVibe::from_str)
        .unwrap_or(RadioMataloVibe::Mix);
    let refresh = force_refresh.unwrap_or(false);
    crate::discovery::get_or_build_station(
        &services.db,
        &services.http,
        &services.ytmusic,
        parsed_vibe,
        refresh,
    )
    .await
}

#[tauri::command]
pub fn dismiss_radio_track(
    services: State<'_, AppServices>,
    track_key: String,
) -> Result<(), String> {
    services.db.set_radio_feedback(&track_key, "dismissed")?;
    services.db.remove_track_from_cached_radio_stations(&track_key);
    Ok(())
}
