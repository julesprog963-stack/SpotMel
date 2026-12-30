use super::queue::{make_queue_item, push_history};
use super::PlayerCoordinator;
use crate::db::unix_now_ms;
use crate::models::{AudioMatchCandidate, MetadataProviderId, PlaybackStatus, RepeatMode, Track};
use std::path::Path;

impl PlayerCoordinator {
    pub(super) async fn advance_next(&self, from_eof: bool) -> Result<(), String> {
        let (repeat_mode, current_opt) = {
            let st = self.inner.lock().await;
            (st.repeat_mode, st.current_track.clone())
        };
        if from_eof && repeat_mode == RepeatMode::Track {
            if let Some(cur) = current_opt {
                return self.start_track_playback(cur).await;
            }
        }

        let next_track = {
            let mut st = self.inner.lock().await;
            self.pop_next_track_locked(&mut st, repeat_mode)
        };

        if let Some(track) = next_track {
            return self.start_track_playback(track).await;
        }

        // Autoplay via YouTube Music Up Next Radio when queue ends
        let settings = self.db.load_app_settings();
        if settings.autoplay && !settings.offline_mode {
            if let Some(last) = current_opt {
                let _wake = crate::audio::TransitionWakeGuard::acquire();
                if let Ok(vid) = self.resolve_video_id_only(&last).await {
                    if let Ok(radio) = self.ytmusic.get_up_next_radio(&vid).await {
                        if !radio.is_empty() {
                            let first = radio[0].clone();
                            {
                                let mut st = self.inner.lock().await;
                                if let Some(cur) = st.current_track.take() {
                                    push_history(&mut st.history, cur);
                                }
                                st.context_queue = radio
                                    .into_iter()
                                    .skip(1)
                                    .take(15)
                                    .map(|t| make_queue_item(t, None, true))
                                    .collect();
                                st.context_label = Some(format!("Autoplay · {}", last.title));
                                st.current_track = Some(first.clone());
                                self.persist_queue(&st);
                            }
                            return self.start_track_playback(first).await;
                        }
                    }
                }
            }
        }

        {
            let mut st = self.inner.lock().await;
            st.status = PlaybackStatus::Stopped;
            st.position_ms = 0;
        }
        let _ = self.audio.stop().await;
        self.emit_state().await;
        Ok(())
    }


    pub(super) async fn resolve_video_id_only(&self, track: &Track) -> Result<String, String> {
        let matched = self.resolver.resolve_match(track).await?;
        Ok(matched.video_id)
    }

    pub(super) async fn prefetch_upcoming(&self) {
        let upcoming = {
            let mut st = self.inner.lock().await;
            let next = st
                .next_in_queue
                .first()
                .or_else(|| st.context_queue.first())
                .map(|q| q.track.clone());
            if let Some(ref t) = next {
                st.prefetching_key = Some(t.key());
            }
            next
        };
        let Some(track) = upcoming else {
            return;
        };
        let key = track.key();
        let url_res = self.resolve_playable_target(&track).await.map(|(u, _)| u);
        let mut st = self.inner.lock().await;
        st.prefetching_key = None;
        match url_res {
            Ok(url) => {
                st.prefetch_failed_at = None;
                st.prefetched = Some((key, url, unix_now_ms()));
            }
            Err(_) => {
                st.prefetch_failed_at = Some((key, unix_now_ms()));
            }
        }
    }

    pub(super) async fn start_track_playback(&self, track: Track) -> Result<(), String> {
        self.start_track_playback_at(track, 0).await
    }

    pub(super) async fn start_track_playback_at(&self, track: Track, start_pos_ms: u64) -> Result<(), String> {
        // Hold CPU/Wi-Fi awake BEFORE stopping ExoPlayer so Android Doze never freezes
        // track resolution between songs when the screen is off or the app is backgrounded.
        let wake_guard = crate::audio::TransitionWakeGuard::acquire();
        let (my_gen, had_audio) = {
            let mut st = self.inner.lock().await;
            let had_audio = st.audio_loaded;
            st.playback_gen = st.playback_gen.wrapping_add(1);
            st.retry_count_in_gen = 0;
            st.listened_ms_in_gen = 0;
            st.last_tick_pos_ms = start_pos_ms;
            if start_pos_ms > 15_000 {
                // Resuming an already-started track after app restart shouldn't double-count a play.
                st.play_recorded_gen = st.playback_gen;
            }
            st.status = PlaybackStatus::Loading;
            st.audio_loaded = true;
            st.position_ms = start_pos_ms;
            st.last_pos_persist_ms = start_pos_ms;
            st.duration_ms = track.duration_ms;
            st.error = None;
            self.persist_queue(&st);
            (st.playback_gen, had_audio)
        };
        if had_audio {
            let _ = self.audio.stop().await;
        }
        let _ = self
            .db
            .set_setting("last_position_ms", &start_pos_ms.to_string());
        // Emit immediately so title, artist, cover art & queue counter update in 0ms!
        self.emit_state().await;

        let coord = self.clone();
        tauri::async_runtime::spawn(async move {
            let _wake = wake_guard;
            coord
                .finish_track_playback_with_fade(track, my_gen, start_pos_ms, None)
                .await;
        });
        Ok(())
    }

    pub(super) async fn finish_track_playback_with_fade(
        &self,
        track: Track,
        my_gen: u64,
        start_pos_ms: u64,
        crossfade_ms: Option<u64>,
    ) {
        let _wake = crate::audio::TransitionWakeGuard::acquire();
        let key = track.key();
        let prefetched_url = {
            let mut st = self.inner.lock().await;
            if st.playback_gen != my_gen {
                return;
            }
            match st.prefetched.take() {
                // YouTube stream URLs stay valid for hours; keep prefetched URLs for 10 min
                // so mid-song lockscreen skips stay instant even with the screen off.
                Some((k, u, ts)) if k == key && unix_now_ms().saturating_sub(ts) <= 600_000 => Some(u),
                _ => None,
            }
        };

        let mut resolved = if let Some(url) = prefetched_url {
            Ok((url, self.db.get_track_match(track.provider, &track.id)))
        } else {
            self.resolve_playable_target(&track).await
        };

        // One quick retry on transient background network/DNS blips before surfacing an error.
        if let Err(ref err) = resolved {
            if super::events::is_recoverable_audio_error(err)
                && !self.db.load_app_settings().offline_mode
                && self.inner.lock().await.playback_gen == my_gen
            {
                tokio::time::sleep(std::time::Duration::from_millis(600)).await;
                if self.inner.lock().await.playback_gen == my_gen {
                    resolved = self.resolve_playable_target(&track).await;
                }
            }
        }

        // Bail out cleanly if user already skipped to another track while resolving
        if self.inner.lock().await.playback_gen != my_gen {
            return;
        }

        match resolved {
            Ok((target, match_cand)) => {
                let load_res = match crossfade_ms {
                    Some(fade_ms) if fade_ms >= 250 && start_pos_ms == 0 => {
                        self.audio.crossfade_to_track(&target, &track, fade_ms).await
                    }
                    _ => self.audio.load_track_at(&target, &track, start_pos_ms).await,
                };
                if let Err(err) = load_res {
                    let mut st = self.inner.lock().await;
                    if st.playback_gen != my_gen {
                        return;
                    }
                    st.status = PlaybackStatus::Error;
                    st.error = Some(err);
                    drop(st);
                    self.emit_state().await;
                    return;
                }
                {
                    let mut st = self.inner.lock().await;
                    if st.playback_gen != my_gen {
                        return;
                    }
                    st.active_source = match_cand;
                    // Keep Loading on Android until ExoPlayer emits PositionMs(>0) or Paused(false)
                    // so a late paused(1) from the previous track's stop() can never stick status in Paused.
                    #[cfg(not(target_os = "android"))]
                    {
                        st.status = PlaybackStatus::Playing;
                    }
                }
                self.emit_state().await;
            }
            Err(err) => {
                {
                    let mut st = self.inner.lock().await;
                    if st.playback_gen != my_gen {
                        return;
                    }
                    st.status = PlaybackStatus::Error;
                    st.error = Some(err);
                }
                self.emit_state().await;
            }
        }
    }

    pub(super) async fn retry_stream_playback(
        &self,
        track: Track,
        my_gen: u64,
        start_pos_ms: u64,
        attempt: u8,
    ) {
        let _wake = crate::audio::TransitionWakeGuard::acquire();
        if self.inner.lock().await.playback_gen != my_gen {
            return;
        }
        let resolved = if attempt == 1 {
            // Re-extract a fresh m4a stream URL (never reusing expired/prefetched URLs)
            match self.resolver.resolve_match(&track).await {
                Ok(cand) => match self
                    .resolver
                    .extract_stream_url(&cand.video_id, "m4a_fallback")
                    .await
                {
                    Ok((url, _)) => Ok((url, Some(cand))),
                    Err(e) => Err(e),
                },
                Err(e) => Err(e),
            }
        } else {
            // Second retry: try a different YouTube candidate altogether
            self.resolve_alternative_playable_target(&track).await
        };

        if self.inner.lock().await.playback_gen != my_gen {
            return;
        }
        match resolved {
            Ok((target, match_cand)) => {
                if let Err(err) = self.audio.load_track_at(&target, &track, start_pos_ms).await {
                    let mut st = self.inner.lock().await;
                    if st.playback_gen == my_gen {
                        st.status = PlaybackStatus::Error;
                        st.error = Some(err);
                    }
                } else {
                    let mut st = self.inner.lock().await;
                    if st.playback_gen == my_gen {
                        st.active_source = match_cand;
                        st.status = PlaybackStatus::Loading;
                    }
                }
                self.emit_state().await;
            }
            Err(err) => {
                let mut st = self.inner.lock().await;
                if st.playback_gen == my_gen {
                    st.status = PlaybackStatus::Error;
                    st.error = Some(err);
                }
                drop(st);
                self.emit_state().await;
            }
        }
    }

    pub(super) async fn resolve_alternative_playable_target(
        &self,
        track: &Track,
    ) -> Result<(String, Option<AudioMatchCandidate>), String> {
        let prev_vid = self
            .inner
            .lock()
            .await
            .active_source
            .as_ref()
            .map(|c| c.video_id.clone());
        let alts = self.resolver.search_candidates(track).await?;
        let mut last_err = "No se encontró fuente alternativa.".to_string();
        for alt in alts.into_iter().take(6) {
            if prev_vid.as_deref() == Some(alt.video_id.as_str()) {
                continue;
            }
            match self
                .resolver
                .extract_stream_url(&alt.video_id, "m4a_fallback")
                .await
            {
                Ok((url, _)) => return Ok((url, Some(alt))),
                Err(e) => last_err = e,
            }
        }
        Err(last_err)
    }

    pub(super) async fn resolve_playable_target(
        &self,
        track: &Track,
    ) -> Result<(String, Option<AudioMatchCandidate>), String> {
        if let Some(ref local) = track.local_path {
            if local.starts_with("content://")
                || local.starts_with("file://")
                || Path::new(local).exists()
            {
                return Ok((local.clone(), None));
            }
        }
        if track.provider == MetadataProviderId::Local {
            return Err(format!(
                "El archivo local '{}' no existe o no es accesible.",
                track.title
            ));
        }
        if let Some((offline_path, match_cand)) = self.db.find_completed_download_for_track(track) {
            return Ok((offline_path, match_cand));
        }

        let settings = self.db.load_app_settings();
        if settings.offline_mode {
            return Err(format!(
                "'{}' no está descargada para reproducción offline.",
                track.title
            ));
        }

        let cand = self.resolver.resolve_match(track).await.map_err(|e| {
            let lower = e.to_lowercase();
            if lower.contains("dns")
                || lower.contains("resolve host")
                || lower.contains("network")
                || lower.contains("connect")
            {
                format!(
                    "Sin conexión a internet. '{}' no está descargada para uso offline.",
                    track.title
                )
            } else {
                e
            }
        })?;

        let primary_vid = cand.video_id.clone();
        match self
            .resolver
            .extract_stream_url(&primary_vid, &settings.audio_quality)
            .await
        {
            Ok((stream_url, _)) => Ok((stream_url, Some(cand))),
            Err(first_err) => {
                let lower = first_err.to_lowercase();
                if lower.contains("unable to resolve host")
                    || lower.contains("no address associated")
                    || lower.contains("network")
                {
                    return Err(format!(
                        "Sin conexión a internet. '{}' no está descargada para uso offline.",
                        track.title
                    ));
                }

                // Primary video was unusable (e.g. age-restricted / geo / no stream):
                // try alternative public audio/lyric sources automatically.
                let mut last_err = first_err;
                if let Ok(alts) = self.resolver.search_candidates(track).await {
                    let mut tried = 0usize;
                    for alt in alts {
                        if alt.video_id == primary_vid {
                            continue;
                        }
                        tried += 1;
                        if tried > 5 {
                            break;
                        }
                        match self
                            .resolver
                            .extract_stream_url(&alt.video_id, &settings.audio_quality)
                            .await
                        {
                            Ok((stream_url, _)) => {
                                return Ok((stream_url, Some(alt)));
                            }
                            Err(e) => {
                                last_err = e;
                            }
                        }
                    }
                }
                let l_err = last_err.to_lowercase();
                if l_err.contains("age")
                    || l_err.contains("edad")
                    || l_err.contains("18")
                    || l_err.contains("inappropriate")
                {
                    return Err(
                        "AGE_RESTRICTED: Esta canción tiene restricción de edad (+18) en YouTube."
                            .to_string(),
                    );
                }
                Err(last_err)
            }
        }
    }

}
