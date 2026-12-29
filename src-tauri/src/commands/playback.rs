use super::AppServices;
use crate::lyrics::{fetch_lyrics, translate_lyrics_lines};
use crate::models::{
    AudioMatchCandidate, LyricsData, LyricsTranslation, PlayerStateSnapshot, ShuffleMode, Track,
};
use tauri::State;

#[tauri::command]
pub async fn get_player_state(svc: State<'_, AppServices>) -> Result<PlayerStateSnapshot, String> {
    Ok(svc.player.snapshot().await)
}

#[tauri::command]
pub async fn play_context(
    svc: State<'_, AppServices>,
    tracks: Vec<Track>,
    start_index: usize,
    context_label: Option<String>,
    context_uri: Option<String>,
    force_shuffle: Option<ShuffleMode>,
) -> Result<PlayerStateSnapshot, String> {
    svc.player
        .play_context(tracks, start_index, context_label, context_uri, force_shuffle)
        .await
}

#[tauri::command]
pub async fn add_to_queue(
    svc: State<'_, AppServices>,
    tracks: Vec<Track>,
) -> Result<PlayerStateSnapshot, String> {
    Ok(svc.player.add_to_queue(tracks, None).await)
}

#[tauri::command]
pub async fn play_next(
    svc: State<'_, AppServices>,
    tracks: Vec<Track>,
) -> Result<PlayerStateSnapshot, String> {
    Ok(svc.player.play_next(tracks, None).await)
}

#[tauri::command]
pub async fn insert_into_queue(
    svc: State<'_, AppServices>,
    tracks: Vec<Track>,
    target_uid: Option<String>,
    after: bool,
) -> Result<PlayerStateSnapshot, String> {
    Ok(svc.player.insert_into_queue(tracks, target_uid, after).await)
}

#[tauri::command]
pub async fn reorder_queue(
    svc: State<'_, AppServices>,
    from_uid: String,
    target_uid: String,
    after: bool,
) -> Result<PlayerStateSnapshot, String> {
    Ok(svc.player.reorder_queue(&from_uid, &target_uid, after).await)
}

#[tauri::command]
pub async fn remove_from_queue(
    svc: State<'_, AppServices>,
    uid: String,
) -> Result<PlayerStateSnapshot, String> {
    Ok(svc.player.remove_from_queue(&uid).await)
}

#[tauri::command]
pub async fn undo_remove_recommendation(
    svc: State<'_, AppServices>,
) -> Result<PlayerStateSnapshot, String> {
    Ok(svc.player.undo_remove_recommendation().await)
}

#[tauri::command]
pub async fn clear_next_in_queue(
    svc: State<'_, AppServices>,
) -> Result<PlayerStateSnapshot, String> {
    Ok(svc.player.clear_next_in_queue().await)
}

#[tauri::command]
pub async fn jump_to_queue_item(
    svc: State<'_, AppServices>,
    uid: String,
) -> Result<PlayerStateSnapshot, String> {
    svc.player.jump_to_queue_item(&uid).await
}

#[tauri::command]
pub async fn toggle_play_pause(svc: State<'_, AppServices>) -> Result<PlayerStateSnapshot, String> {
    svc.player.toggle_play_pause().await
}

#[tauri::command]
pub async fn next_track(svc: State<'_, AppServices>) -> Result<PlayerStateSnapshot, String> {
    svc.player.next().await
}

#[tauri::command]
pub async fn previous_track(svc: State<'_, AppServices>) -> Result<PlayerStateSnapshot, String> {
    svc.player.previous().await
}

#[tauri::command]
pub async fn seek_track(
    svc: State<'_, AppServices>,
    position_ms: u64,
) -> Result<PlayerStateSnapshot, String> {
    svc.player.seek(position_ms).await
}

#[tauri::command]
pub async fn set_volume_fast(svc: State<'_, AppServices>, volume: u8) -> Result<u8, String> {
    svc.player.set_volume_fast(volume).await
}

#[tauri::command]
pub async fn save_playback_position(svc: State<'_, AppServices>) -> Result<(), String> {
    svc.player.save_playback_position().await;
    Ok(())
}

#[tauri::command]
pub async fn set_volume(
    svc: State<'_, AppServices>,
    volume: u8,
) -> Result<PlayerStateSnapshot, String> {
    svc.player.set_volume(volume).await
}

#[tauri::command]
pub async fn toggle_mute(svc: State<'_, AppServices>) -> Result<PlayerStateSnapshot, String> {
    svc.player.toggle_mute().await
}

#[tauri::command]
pub async fn cycle_shuffle(svc: State<'_, AppServices>) -> Result<PlayerStateSnapshot, String> {
    Ok(svc.player.cycle_shuffle().await)
}

#[tauri::command]
pub async fn set_shuffle_mode(
    svc: State<'_, AppServices>,
    mode: ShuffleMode,
) -> Result<PlayerStateSnapshot, String> {
    Ok(svc.player.set_shuffle_mode(mode).await)
}

#[tauri::command]
pub async fn cycle_repeat(svc: State<'_, AppServices>) -> Result<PlayerStateSnapshot, String> {
    Ok(svc.player.cycle_repeat().await)
}

#[tauri::command]
pub async fn set_sleep_timer(
    svc: State<'_, AppServices>,
    minutes: Option<u64>,
    after_current: bool,
) -> Result<(), String> {
    svc.player.set_sleep_timer(minutes, after_current).await;
    Ok(())
}

#[tauri::command]
pub async fn search_audio_alternatives(
    svc: State<'_, AppServices>,
    track: Track,
) -> Result<Vec<AudioMatchCandidate>, String> {
    svc.resolver.search_candidates(&track).await
}

#[tauri::command]
pub async fn pin_audio_source(
    svc: State<'_, AppServices>,
    track: Track,
    candidate: AudioMatchCandidate,
) -> Result<PlayerStateSnapshot, String> {
    let _ = svc.resolver.pin_match(&track, candidate)?;
    svc.player.reload_current_with_pinned(track).await
}

#[tauri::command]
pub async fn get_lyrics(
    svc: State<'_, AppServices>,
    track: Track,
) -> Result<LyricsData, String> {
    fetch_lyrics(&svc.db, &svc.http, &track).await
}

#[tauri::command]
pub async fn translate_lyrics(
    svc: State<'_, AppServices>,
    track: Track,
    target_lang: String,
    lines: Vec<String>,
) -> Result<LyricsTranslation, String> {
    translate_lyrics_lines(&svc.db, &svc.http, &track, &target_lang, &lines).await
}
