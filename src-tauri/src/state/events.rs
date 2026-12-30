use super::PlayerCoordinator;
use crate::audio::AudioEvent;
use crate::db::unix_now_ms;
#[cfg(target_os = "linux")]
use crate::desktop::mpris::MprisCommand;
use crate::jam::JamActionRequest;
use crate::models::{MetadataProviderId, PlaybackStatus, RepeatMode};
#[cfg(target_os = "linux")]
use crate::models::ShuffleMode;
use tauri::Emitter;

impl PlayerCoordinator {
    pub(super) async fn handle_jam_action(&self, action: JamActionRequest) {
        match action {
            JamActionRequest::Suggest { tracks, added_by } => {
                self.add_to_queue(tracks, Some(added_by)).await;
            }
            JamActionRequest::SetPlaying { playing } => {
                let _ = self.audio.set_paused(!playing).await;
                self.inner.lock().await.status = if playing {
                    PlaybackStatus::Playing
                } else {
                    PlaybackStatus::Paused
                };
                self.emit_state().await;
            }
            JamActionRequest::SkipNext => {
                let _ = self.advance_next(false).await;
            }
            JamActionRequest::SkipPrevious => {
                let _ = self.previous().await;
            }
            JamActionRequest::SeekTo { position_ms } => {
                let _ = self.seek(position_ms).await;
            }
            _ => {}
        }
    }

    #[cfg(target_os = "linux")]
    pub(super) async fn handle_mpris_cmd(&self, cmd: MprisCommand) {
        match cmd {
            MprisCommand::Play => {
                let _ = self.audio.set_paused(false).await;
                self.inner.lock().await.status = PlaybackStatus::Playing;
                self.emit_state().await;
            }
            MprisCommand::Pause => {
                let _ = self.audio.set_paused(true).await;
                self.inner.lock().await.status = PlaybackStatus::Paused;
                self.emit_state().await;
            }
            MprisCommand::PlayPause => {
                let _ = self.toggle_play_pause().await;
            }
            MprisCommand::Stop => {
                let _ = self.audio.stop().await;
                self.inner.lock().await.status = PlaybackStatus::Stopped;
                self.emit_state().await;
            }
            MprisCommand::Next => {
                let _ = self.next().await;
            }
            MprisCommand::Previous => {
                let _ = self.previous().await;
            }
            MprisCommand::SeekRelativeUs(us) => {
                let pos = self.inner.lock().await.position_ms as i64;
                let target = (pos + us / 1000).max(0) as u64;
                let _ = self.seek(target).await;
            }
            MprisCommand::SetPositionMs(ms) => {
                let _ = self.seek(ms).await;
            }
            MprisCommand::SetVolume(vol) => {
                let _ = self.set_volume((vol * 100.0).round().clamp(0.0, 100.0) as u8).await;
            }
            MprisCommand::SetShuffle(on) => {
                let pref = self.db.load_app_settings().shuffle_preference;
                let target = if on {
                    if pref == ShuffleMode::Off {
                        ShuffleMode::Classic
                    } else {
                        pref
                    }
                } else {
                    ShuffleMode::Off
                };
                self.set_shuffle_mode(target).await;
            }
            MprisCommand::SetLoop(ls) => {
                let mode = match ls {
                    mpris_server::LoopStatus::None => RepeatMode::Off,
                    mpris_server::LoopStatus::Playlist => RepeatMode::Context,
                    mpris_server::LoopStatus::Track => RepeatMode::Track,
                };
                {
                    let mut st = self.inner.lock().await;
                    st.repeat_mode = mode;
                    self.persist_queue(&st);
                }
                self.emit_state().await;
            }
            MprisCommand::RaiseWindow => {
                if let Some(w) = tauri::Manager::get_webview_window(&self.app, "main") {
                    let _ = w.show();
                    let _ = w.set_focus();
                }
            }
        }
    }

    pub(super) async fn handle_audio_event(&self, ev: AudioEvent) {
        match ev {
            AudioEvent::PositionMs(pos) => {
                let (should_prefetch, sleep_expired, promoted_playing, persist_pos, track_to_record, crossfade_plan) = {
                    let mut st = self.inner.lock().await;
                    if st.status == PlaybackStatus::Playing && pos > st.last_tick_pos_ms {
                        let delta = pos - st.last_tick_pos_ms;
                        if delta <= 3_000 {
                            st.listened_ms_in_gen = st.listened_ms_in_gen.saturating_add(delta);
                        }
                    }
                    st.last_tick_pos_ms = pos;
                    st.position_ms = pos;
                    let promoted = if st.status == PlaybackStatus::Loading && pos > 0 {
                        st.status = PlaybackStatus::Playing;
                        true
                    } else {
                        false
                    };
                    let threshold_ms = if st.duration_ms > 0 {
                        (st.duration_ms * 40 / 100).clamp(5_000, 15_000)
                    } else {
                        15_000
                    };
                    let track_to_record = if st.status == PlaybackStatus::Playing
                        && st.play_recorded_gen != st.playback_gen
                        && st.listened_ms_in_gen >= threshold_ms
                    {
                        st.play_recorded_gen = st.playback_gen;
                        st.current_track.clone()
                    } else {
                        None
                    };
                    let expired = st
                        .sleep_until_ms
                        .map(|until| unix_now_ms() >= until)
                        .unwrap_or(false);
                    if expired {
                        st.sleep_until_ms = None;
                    }
                    let remaining = st.duration_ms.saturating_sub(pos);
                    let fade_ms = if st.duration_ms > 20_000 && remaining <= 30_000 {
                        (self.db.load_app_settings().crossfade_secs as u64).min(12) * 1000
                    } else {
                        0
                    };
                    let prefetch_lead = fade_ms.saturating_add(18_000).max(20_000);
                    let next_key = st
                        .next_in_queue
                        .first()
                        .or_else(|| st.context_queue.first())
                        .map(|q| q.track.key());
                    let cooled_down = match (&st.prefetch_failed_at, &next_key) {
                        (Some((fk, ts)), Some(nk)) if fk == nk => {
                            unix_now_ms().saturating_sub(*ts) >= 30_000
                        }
                        _ => true,
                    };
                    let eager_prefetch = st.listened_ms_in_gen >= 6_000
                        && !self.db.load_app_settings().offline_mode;
                    let prefetch = cooled_down
                        && (eager_prefetch || (st.duration_ms > 25_000 && remaining <= prefetch_lead))
                        && st.prefetched.is_none()
                        && st.prefetching_key.is_none()
                        && next_key.is_some();
                    let has_upcoming = !st.next_in_queue.is_empty()
                        || !st.context_queue.is_empty()
                        || (st.repeat_mode == RepeatMode::Context && !st.original_context.is_empty());
                    let crossfade_plan = if should_trigger_crossfade(
                        fade_ms,
                        st.status,
                        st.duration_ms,
                        remaining,
                        st.listened_ms_in_gen,
                        st.sleep_after_track,
                        st.repeat_mode,
                        st.crossfaded_from_gen,
                        st.playback_gen,
                        has_upcoming,
                    ) {
                        st.crossfaded_from_gen = st.playback_gen;
                        let repeat_mode = st.repeat_mode;
                        let outgoing_rec = if st.play_recorded_gen != st.playback_gen
                            && st.listened_ms_in_gen >= 3_000
                        {
                            st.play_recorded_gen = st.playback_gen;
                            st.current_track.clone()
                        } else {
                            None
                        };
                        self.pop_next_track_locked(&mut st, repeat_mode).map(|next_track| {
                            st.playback_gen = st.playback_gen.wrapping_add(1);
                            st.retry_count_in_gen = 0;
                            st.listened_ms_in_gen = 0;
                            st.last_tick_pos_ms = 0;
                            st.position_ms = 0;
                            st.last_pos_persist_ms = 0;
                            st.duration_ms = next_track.duration_ms;
                            st.error = None;
                            st.audio_loaded = true;
                            st.status = PlaybackStatus::Playing;
                            self.persist_queue(&st);
                            let eff_fade = fade_ms.min(remaining.max(1_000));
                            (next_track, st.playback_gen, eff_fade, outgoing_rec)
                        })
                    } else {
                        None
                    };
                    let persist = if st.audio_loaded && pos.abs_diff(st.last_pos_persist_ms) >= 4000 {
                        st.last_pos_persist_ms = pos;
                        true
                    } else {
                        false
                    };
                    (prefetch, expired, promoted, persist, track_to_record, crossfade_plan)
                };
                if let Some(track) = track_to_record {
                    self.db.record_play(&track.key());
                    self.db.record_play_event(&track);
                }
                if let Some((next_track, my_gen, eff_fade, outgoing_rec)) = crossfade_plan {
                    if let Some(prev) = outgoing_rec {
                        self.db.record_play(&prev.key());
                        self.db.record_play_event(&prev);
                    }
                    let _ = self.db.set_setting("last_position_ms", "0");
                    self.emit_state().await;
                    let coord = self.clone();
                    tauri::async_runtime::spawn(async move {
                        coord
                            .finish_track_playback_with_fade(next_track, my_gen, 0, Some(eff_fade))
                            .await;
                    });
                    return;
                }
                if persist_pos {
                    let _ = self.db.set_setting("last_position_ms", &pos.to_string());
                }
                if sleep_expired {
                    let _ = self.audio.set_paused(true).await;
                    self.inner.lock().await.status = PlaybackStatus::Paused;
                    self.emit_state().await;
                    return;
                }
                if promoted_playing {
                    self.emit_state().await;
                }
                if should_prefetch {
                    let coord = self.clone();
                    tauri::async_runtime::spawn(async move {
                        coord.prefetch_upcoming().await;
                    });
                }
                #[cfg(target_os = "android")]
                let should_emit_pos = crate::audio::android::is_foreground();
                #[cfg(not(target_os = "android"))]
                let should_emit_pos = true;
                if should_emit_pos {
                    let _ = self.app.emit("player-position", pos);
                }
            }
            AudioEvent::DurationMs(dur) => {
                let mut st = self.inner.lock().await;
                if dur > 0 {
                    st.duration_ms = dur;
                }
                drop(st);
                self.emit_state().await;
            }
            AudioEvent::Paused(paused) => {
                let mut changed = false;
                {
                    let mut st = self.inner.lock().await;
                    if !paused {
                        if st.status != PlaybackStatus::Playing {
                            st.status = PlaybackStatus::Playing;
                            changed = true;
                        }
                    } else if st.status != PlaybackStatus::Loading && st.status != PlaybackStatus::Paused {
                        st.status = PlaybackStatus::Paused;
                        changed = true;
                    }
                }
                if changed {
                    let pos = self.inner.lock().await.position_ms;
                    let _ = self.db.set_setting("last_position_ms", &pos.to_string());
                    self.emit_state().await;
                }
            }
            AudioEvent::TrackEnded => {
                let (stop_after, track_to_record) = {
                    let mut st = self.inner.lock().await;
                    let s = st.sleep_after_track;
                    st.sleep_after_track = false;
                    let rec = if st.play_recorded_gen != st.playback_gen
                        && st.listened_ms_in_gen >= 3_000
                    {
                        st.play_recorded_gen = st.playback_gen;
                        st.current_track.clone()
                    } else {
                        None
                    };
                    (s, rec)
                };
                if let Some(track) = track_to_record {
                    self.db.record_play(&track.key());
                    self.db.record_play_event(&track);
                }
                if stop_after {
                    self.inner.lock().await.status = PlaybackStatus::Paused;
                    self.emit_state().await;
                    return;
                }
                let _ = self.advance_next(true).await;
            }
            #[cfg(target_os = "android")]
            AudioEvent::RemoteNext => {
                let _ = self.next().await;
            }
            #[cfg(target_os = "android")]
            AudioEvent::RemotePrevious => {
                let _ = self.previous().await;
            }
            #[cfg(target_os = "android")]
            AudioEvent::RemoteToggleLike => {
                use tauri::Manager;
                // Drop the player guard before emit_state acquires it again.
                let current = self.inner.lock().await.current_track.clone();
                if let Some(track) = current {
                    let svc = self.app.state::<crate::commands::AppServices>();
                    if let Err(e) =
                        crate::commands::toggle_like_track_inner(&self.app, &svc, track.clone())
                            .await
                    {
                        eprintln!("RemoteToggleLike sync failed, falling back to local toggle: {e}");
                        let _ = self.db.toggle_local_like(&track);
                        let _ = self.app.emit("likes-updated", ());
                    }
                    self.emit_state().await;
                }
            }
            AudioEvent::Error(err) => {
                let is_recoverable_source = is_recoverable_audio_error(&err);

                let retry_plan = {
                    let mut st = self.inner.lock().await;
                    let can_retry = is_recoverable_source
                        && !self.db.load_app_settings().offline_mode
                        && st.retry_count_in_gen < 2
                        && st
                            .current_track
                            .as_ref()
                            .map(|t| t.provider != MetadataProviderId::Local)
                            .unwrap_or(false);
                    if can_retry {
                        st.retry_count_in_gen += 1;
                        st.status = PlaybackStatus::Loading;
                        st.error = None;
                        st.prefetched = None;
                        st.current_track
                            .clone()
                            .map(|t| (t, st.playback_gen, st.position_ms, st.retry_count_in_gen))
                    } else {
                        st.status = PlaybackStatus::Error;
                        st.error = Some(err);
                        None
                    }
                };

                self.emit_state().await;
                if let Some((track, my_gen, pos_ms, attempt)) = retry_plan {
                    let coord = self.clone();
                    tauri::async_runtime::spawn(async move {
                        tokio::time::sleep(std::time::Duration::from_millis(350)).await;
                        coord.retry_stream_playback(track, my_gen, pos_ms, attempt).await;
                    });
                }
            }
        }
    }

}

pub(super) fn is_recoverable_audio_error(err: &str) -> bool {
    let err_low = err.to_lowercase();
    err_low.contains("403")
        || err_low.contains("429")
        || err_low.contains("500")
        || err_low.contains("502")
        || err_low.contains("503")
        || err_low.contains("source error")
        || err_low.contains("timeout")
        || err_low.contains("timed out")
        || err_low.contains("network")
        || err_low.contains("host")
        || err_low.contains("connect")
        || err_low.contains("socket")
        || err_low.contains("eof")
        || err_low.contains("io")
        || err_low.contains("reset")
        || err_low.contains("unexpected end")
}

#[allow(clippy::too_many_arguments)]
pub(super) fn should_trigger_crossfade(
    fade_ms: u64,
    status: PlaybackStatus,
    duration_ms: u64,
    remaining_ms: u64,
    listened_ms_in_gen: u64,
    sleep_after_track: bool,
    repeat_mode: RepeatMode,
    crossfaded_from_gen: u64,
    playback_gen: u64,
    has_upcoming: bool,
) -> bool {
    fade_ms >= 250
        && status == PlaybackStatus::Playing
        && duration_ms > fade_ms.saturating_add(10_000)
        && remaining_ms > 0
        && remaining_ms <= fade_ms
        && listened_ms_in_gen >= 5_000
        && !sleep_after_track
        && repeat_mode != RepeatMode::Track
        && crossfaded_from_gen != playback_gen
        && has_upcoming
}

