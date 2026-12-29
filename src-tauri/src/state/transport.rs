use super::queue::{fresh_shuffle_seed, make_queue_item};
use super::PlayerCoordinator;
use crate::db::unix_now_ms;
use crate::jam::{JamActionRequest, JamSyncPayload};
use crate::models::{PlaybackStatus, PlayerStateSnapshot, QueueItem, RepeatMode, ShuffleMode, Track};
use tauri::Emitter;

impl PlayerCoordinator {
    pub async fn toggle_play_pause(&self) -> Result<PlayerStateSnapshot, String> {
        let jam = self.jam.snapshot().await;
        let (status, cur) = {
            let st = self.inner.lock().await;
            (st.status, st.current_track.clone())
        };
        if jam.active && !jam.is_host {
            let target_playing = !matches!(status, PlaybackStatus::Playing | PlaybackStatus::Loading);
            let _ = self
                .jam
                .send_guest_action(JamActionRequest::SetPlaying {
                    playing: target_playing,
                })
                .await;
        }
        match status {
            PlaybackStatus::Playing => {
                self.audio.set_paused(true).await?;
                let pos = {
                    let mut st = self.inner.lock().await;
                    st.status = PlaybackStatus::Paused;
                    self.persist_queue(&st);
                    st.position_ms
                };
                let _ = self.db.set_setting("last_position_ms", &pos.to_string());
            }
            PlaybackStatus::Paused => {
                if let Some(track) = cur {
                    let (pos, loaded) = {
                        let st = self.inner.lock().await;
                        (st.position_ms, st.audio_loaded)
                    };
                    if !loaded {
                        self.start_track_playback_at(track, pos).await?;
                    } else {
                        self.audio.set_paused(false).await?;
                        self.inner.lock().await.status = PlaybackStatus::Playing;
                    }
                }
            }
            PlaybackStatus::Stopped | PlaybackStatus::Error => {
                if let Some(track) = cur {
                    let pos = self.inner.lock().await.position_ms;
                    self.start_track_playback_at(track, pos).await?;
                }
            }
            PlaybackStatus::Loading => {}
        }
        self.emit_state().await;
        Ok(self.snapshot().await)
    }

    pub async fn next(&self) -> Result<PlayerStateSnapshot, String> {
        let jam = self.jam.snapshot().await;
        if jam.active && !jam.is_host {
            let _ = self.jam.send_guest_action(JamActionRequest::SkipNext).await;
            return Ok(self.snapshot().await);
        }
        self.advance_next(false).await?;
        Ok(self.snapshot().await)
    }

    pub async fn previous(&self) -> Result<PlayerStateSnapshot, String> {
        let jam = self.jam.snapshot().await;
        if jam.active && !jam.is_host {
            let _ = self
                .jam
                .send_guest_action(JamActionRequest::SkipPrevious)
                .await;
            return Ok(self.snapshot().await);
        }

        let pos = self.inner.lock().await.position_ms;
        if pos > 3500 {
            self.seek(0).await?;
            return Ok(self.snapshot().await);
        }

        let prev_track = {
            let mut st = self.inner.lock().await;
            let Some(prev) = st.history.pop() else {
                drop(st);
                let _ = self.seek(0).await;
                return Ok(self.snapshot().await);
            };
            if let Some(cur) = st.current_track.take() {
                st.context_queue.insert(0, make_queue_item(cur, None, false));
            }
            st.current_track = Some(prev.track.clone());
            self.persist_queue(&st);
            prev.track
        };
        self.start_track_playback(prev_track).await?;
        Ok(self.snapshot().await)
    }

    pub async fn seek(&self, position_ms: u64) -> Result<PlayerStateSnapshot, String> {
        let loaded = self.inner.lock().await.audio_loaded;
        if loaded {
            self.audio.seek_ms(position_ms).await?;
        }
        {
            let mut st = self.inner.lock().await;
            st.position_ms = position_ms;
            st.last_pos_persist_ms = position_ms;
            st.last_tick_pos_ms = position_ms;
            self.persist_queue(&st);
        }
        let _ = self
            .db
            .set_setting("last_position_ms", &position_ms.to_string());
        self.emit_state().await;
        Ok(self.snapshot().await)
    }

    pub async fn save_playback_position(&self) {
        let pos = {
            let st = self.inner.lock().await;
            self.persist_queue(&st);
            st.position_ms
        };
        let _ = self.db.set_setting("last_position_ms", &pos.to_string());
    }

    pub async fn set_volume_fast(&self, volume: u8) -> Result<u8, String> {
        let clamped = volume.min(100);
        self.audio.set_volume(clamped).await?;
        {
            let mut st = self.inner.lock().await;
            st.volume = clamped;
            if clamped > 0 {
                st.muted = false;
            }
        }
        let _ = self.db.set_setting("player_volume", &clamped.to_string());
        let _ = self.app.emit("player-volume", clamped);
        Ok(clamped)
    }

    pub async fn set_volume(&self, volume: u8) -> Result<PlayerStateSnapshot, String> {
        let clamped = self.set_volume_fast(volume).await?;
        {
            let st = self.inner.lock().await;
            self.persist_queue(&st);
        }
        self.emit_state().await;
        let _ = clamped;
        Ok(self.snapshot().await)
    }

    pub async fn toggle_mute(&self) -> Result<PlayerStateSnapshot, String> {
        let new_muted = {
            let mut st = self.inner.lock().await;
            st.muted = !st.muted;
            st.muted
        };
        self.audio.set_muted(new_muted).await?;
        self.emit_state().await;
        Ok(self.snapshot().await)
    }

    pub async fn cycle_shuffle(&self) -> PlayerStateSnapshot {
        let pref = self.db.load_app_settings().shuffle_preference;
        let current_track_opt = {
            let mut st = self.inner.lock().await;
            let next_mode = match st.shuffle_mode {
                ShuffleMode::Off => {
                    if pref == ShuffleMode::FewerRepeats {
                        ShuffleMode::FewerRepeats
                    } else {
                        ShuffleMode::Classic
                    }
                }
                ShuffleMode::Classic | ShuffleMode::FewerRepeats => ShuffleMode::SmartShuffle,
                ShuffleMode::SmartShuffle => ShuffleMode::Off,
            };
            st.shuffle_mode = next_mode;
            if next_mode != ShuffleMode::Off {
                st.shuffle_seed = fresh_shuffle_seed();
            }
            let current_key = st.current_track.as_ref().map(|t| t.key());
            let seed = st.shuffle_seed;
            st.context_queue = self.build_context_from_current(
                &st.original_context,
                current_key.as_deref(),
                next_mode,
                seed,
            );
            st.prefetched = None;
            st.prefetching_key = None;
            self.persist_queue(&st);
            if next_mode == ShuffleMode::SmartShuffle {
                st.current_track.clone()
            } else {
                None
            }
        };

        self.emit_state().await;
        if let Some(track) = current_track_opt {
            if !self.db.load_app_settings().offline_mode {
                let coord = self.clone();
                tauri::async_runtime::spawn(async move {
                    coord.inject_smart_recommendations(&track).await;
                    coord.emit_state().await;
                });
            }
        }
        self.snapshot().await
    }

    pub async fn set_shuffle_mode(&self, mode: ShuffleMode) -> PlayerStateSnapshot {
        let current_track_opt = {
            let mut st = self.inner.lock().await;
            st.shuffle_mode = mode;
            if mode != ShuffleMode::Off {
                st.shuffle_seed = fresh_shuffle_seed();
            }
            let current_key = st.current_track.as_ref().map(|t| t.key());
            let seed = st.shuffle_seed;
            st.context_queue = self.build_context_from_current(
                &st.original_context,
                current_key.as_deref(),
                mode,
                seed,
            );
            st.prefetched = None;
            st.prefetching_key = None;
            self.persist_queue(&st);
            if mode == ShuffleMode::SmartShuffle {
                st.current_track.clone()
            } else {
                None
            }
        };
        self.emit_state().await;
        if let Some(track) = current_track_opt {
            if !self.db.load_app_settings().offline_mode {
                let coord = self.clone();
                tauri::async_runtime::spawn(async move {
                    coord.inject_smart_recommendations(&track).await;
                    coord.emit_state().await;
                });
            }
        }
        self.snapshot().await
    }

    pub async fn cycle_repeat(&self) -> PlayerStateSnapshot {
        {
            let mut st = self.inner.lock().await;
            st.repeat_mode = match st.repeat_mode {
                RepeatMode::Off => RepeatMode::Context,
                RepeatMode::Context => RepeatMode::Track,
                RepeatMode::Track => RepeatMode::Off,
            };
            self.persist_queue(&st);
        }
        self.emit_state().await;
        self.snapshot().await
    }

    pub async fn apply_audio_settings(&self) {
        let cfg = self.db.load_app_settings();
        let _ = self
            .audio
            .apply_audio_filters(&cfg.eq_bands, cfg.normalize_volume)
            .await;
        self.emit_state().await;
    }

    pub async fn set_sleep_timer(&self, minutes: Option<u64>, after_current: bool) {
        let mut st = self.inner.lock().await;
        st.sleep_after_track = after_current;
        st.sleep_until_ms = minutes.map(|m| unix_now_ms() + m * 60_000);
    }

    pub async fn reload_current_with_pinned(&self, track: Track) -> Result<PlayerStateSnapshot, String> {
        {
            let mut st = self.inner.lock().await;
            st.prefetched = None;
            st.prefetching_key = None;
        }
        self.start_track_playback(track).await?;
        Ok(self.snapshot().await)
    }

    pub async fn apply_guest_jam_sync(&self, payload: JamSyncPayload) {
        let sanitized_queue: Vec<QueueItem> = payload
            .next_in_queue
            .into_iter()
            .filter_map(|mut item| {
                item.track = crate::jam::sanitize_jam_track(item.track)?;
                Some(item)
            })
            .collect();
        let current_key = {
            let st = self.inner.lock().await;
            st.current_track.as_ref().map(|t| t.key())
        };
        if let Some(incoming) = payload.current_track.and_then(crate::jam::sanitize_jam_track) {
            if Some(incoming.key()) != current_key {
                {
                    let mut st = self.inner.lock().await;
                    st.current_track = Some(incoming.clone());
                    st.next_in_queue = sanitized_queue.clone();
                }
                let _ = self.start_track_playback(incoming).await;
                if payload.position_ms > 1500 {
                    let _ = self.audio.seek_ms(payload.position_ms).await;
                }
                if !payload.playing {
                    let _ = self.audio.set_paused(true).await;
                }
            } else {
                let (local_pos, local_status) = {
                    let mut st = self.inner.lock().await;
                    st.next_in_queue = sanitized_queue;
                    (st.position_ms, st.status)
                };
                if payload.playing && local_status == PlaybackStatus::Paused {
                    let _ = self.audio.set_paused(false).await;
                    self.inner.lock().await.status = PlaybackStatus::Playing;
                } else if !payload.playing && local_status == PlaybackStatus::Playing {
                    let _ = self.audio.set_paused(true).await;
                    self.inner.lock().await.status = PlaybackStatus::Paused;
                }
                if local_pos.abs_diff(payload.position_ms) > 2500 {
                    let _ = self.audio.seek_ms(payload.position_ms).await;
                }
            }
        }
        self.emit_state().await;
    }

}
