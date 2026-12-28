use crate::audio::{AudioEngine, AudioEvent};
use crate::db::{unix_now_ms, Database};
use crate::downloads::DownloadManager;
use crate::jam::{JamActionRequest, JamCoordinator, JamSyncPayload};
use crate::models::{
    AudioMatchCandidate, MetadataProviderId, PlaybackStatus, PlayerStateSnapshot, QueueItem,
    RepeatMode, ShuffleMode, Track,
};
use crate::providers::ytmusic::YtMusicClient;
use crate::resolver::AudioResolver;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::Arc;
use tauri::{AppHandle, Emitter};
use tokio::sync::{mpsc, Mutex};

#[cfg(target_os = "linux")]
use crate::desktop::mpris::{MprisCommand, MprisController};

#[derive(Serialize, Deserialize)]
struct PersistedQueue {
    current_track: Option<Track>,
    next_in_queue: Vec<QueueItem>,
    context_queue: Vec<QueueItem>,
    original_context: Vec<Track>,
    history: Vec<QueueItem>,
    context_label: Option<String>,
    context_uri: Option<String>,
    shuffle_mode: ShuffleMode,
    repeat_mode: RepeatMode,
    shuffle_seed: u64,
    volume: u8,
    #[serde(default)]
    position_ms: u64,
}

struct InnerState {
    current_track: Option<Track>,
    status: PlaybackStatus,
    position_ms: u64,
    duration_ms: u64,
    volume: u8,
    muted: bool,
    audio_loaded: bool,
    last_pos_persist_ms: u64,
    shuffle_mode: ShuffleMode,
    repeat_mode: RepeatMode,
    shuffle_seed: u64,
    next_in_queue: Vec<QueueItem>,
    context_queue: Vec<QueueItem>,
    original_context: Vec<Track>,
    history: Vec<QueueItem>,
    context_label: Option<String>,
    context_uri: Option<String>,
    active_source: Option<AudioMatchCandidate>,
    error: Option<String>,
    prefetched: Option<(String, String, u64)>,
    prefetching_key: Option<String>,
    last_removed_rec: Option<(usize, QueueItem)>,
    sleep_until_ms: Option<u64>,
    sleep_after_track: bool,
    playback_gen: u64,
    crossfaded_from_gen: u64,
    retry_count_in_gen: u8,
    play_recorded_gen: u64,
    listened_ms_in_gen: u64,
    last_tick_pos_ms: u64,
    state_seq: u64,
}

#[derive(Clone)]
pub struct PlayerCoordinator {
    app: AppHandle,
    db: Database,
    audio: AudioEngine,
    resolver: AudioResolver,
    ytmusic: YtMusicClient,
    jam: JamCoordinator,
    inner: Arc<Mutex<InnerState>>,
    #[cfg(target_os = "linux")]
    mpris: Arc<Mutex<Option<MprisController>>>,
}

impl PlayerCoordinator {
    pub fn init(
        app: AppHandle,
        db: Database,
        resolver: AudioResolver,
        ytmusic: YtMusicClient,
        jam: JamCoordinator,
    ) -> Result<Self, String> {
        let (tx, mut rx) = mpsc::unbounded_channel();
        let audio = AudioEngine::start(tx)?;
        let settings = db.load_app_settings();

        let mut initial = InnerState {
            current_track: None,
            status: PlaybackStatus::Stopped,
            position_ms: 0,
            duration_ms: 0,
            volume: 85,
            muted: false,
            audio_loaded: false,
            last_pos_persist_ms: 0,
            shuffle_mode: ShuffleMode::Off,
            repeat_mode: RepeatMode::Off,
            shuffle_seed: unix_now_ms().max(1),
            next_in_queue: vec![],
            context_queue: vec![],
            original_context: vec![],
            history: vec![],
            context_label: None,
            context_uri: None,
            active_source: None,
            error: None,
            prefetched: None,
            prefetching_key: None,
            last_removed_rec: None,
            sleep_until_ms: None,
            sleep_after_track: false,
            playback_gen: 0,
            crossfaded_from_gen: 0,
            retry_count_in_gen: 0,
            play_recorded_gen: 0,
            listened_ms_in_gen: 0,
            last_tick_pos_ms: 0,
            state_seq: 0,
        };

        if let Some(raw) = db.load_queue_state() {
            if let Ok(p) = serde_json::from_str::<PersistedQueue>(&raw) {
                initial.current_track = p.current_track;
                initial.next_in_queue = p.next_in_queue;
                initial.context_queue = p.context_queue;
                initial.original_context = p.original_context;
                initial.history = p.history;
                initial.context_label = p.context_label;
                initial.context_uri = p.context_uri;
                initial.shuffle_mode = p.shuffle_mode;
                initial.repeat_mode = p.repeat_mode;
                // Always rotate shuffle seed across restarts so enabling/restarting shuffle never replays the same sequence
                initial.shuffle_seed = fresh_shuffle_seed();
                initial.volume = p.volume.min(100);
                if let Some(ref ct) = initial.current_track {
                    initial.duration_ms = ct.duration_ms;
                    initial.status = PlaybackStatus::Paused;
                    let saved_pos = db
                        .get_setting("last_position_ms")
                        .and_then(|s| s.parse::<u64>().ok())
                        .unwrap_or(p.position_ms);
                    initial.position_ms = if ct.duration_ms > 0 {
                        saved_pos.min(ct.duration_ms.saturating_sub(1500))
                    } else {
                        saved_pos
                    };
                    initial.last_pos_persist_ms = initial.position_ms;
                    initial.last_tick_pos_ms = initial.position_ms;
                }
            }
        }
        if let Some(vol) = db
            .get_setting("player_volume")
            .and_then(|s| s.parse::<u8>().ok())
        {
            initial.volume = vol.min(100);
        }

        let coord = Self {
            app,
            db,
            audio,
            resolver,
            ytmusic,
            jam,
            inner: Arc::new(Mutex::new(initial)),
            #[cfg(target_os = "linux")]
            mpris: Arc::new(Mutex::new(None)),
        };

        let c_events = coord.clone();
        tauri::async_runtime::spawn(async move {
            let vol = c_events.inner.lock().await.volume;
            let _ = c_events.audio.set_volume(vol).await;
            let cfg = c_events.db.load_app_settings();
            let _ = c_events
                .audio
                .apply_audio_filters(&cfg.eq_bands, cfg.normalize_volume)
                .await;

            while let Some(ev) = rx.recv().await {
                c_events.handle_audio_event(ev).await;
            }
        });

        let c_jam = coord.clone();
        let (jam_tx, mut jam_rx) = mpsc::unbounded_channel::<JamActionRequest>();
        tauri::async_runtime::spawn(async move {
            c_jam.jam.set_action_sink(jam_tx).await;
            while let Some(action) = jam_rx.recv().await {
                c_jam.handle_jam_action(action).await;
            }
        });

        #[cfg(target_os = "linux")]
        {
            let c_mpris = coord.clone();
            tauri::async_runtime::spawn(async move {
                let (m_tx, mut m_rx) = mpsc::unbounded_channel();
                if let Ok(ctrl) = MprisController::start(m_tx).await {
                    {
                        let mut guard = c_mpris.mpris.lock().await;
                        *guard = Some(ctrl);
                    }
                    c_mpris.emit_state().await;
                    while let Some(cmd) = m_rx.recv().await {
                        c_mpris.handle_mpris_cmd(cmd).await;
                    }
                }
            });
        }

        let _ = settings;
        Ok(coord)
    }

    pub async fn snapshot(&self) -> PlayerStateSnapshot {
        let settings = self.db.load_app_settings();
        let jam_state = self.jam.snapshot().await;
        let mut st = self.inner.lock().await;
        st.state_seq = st.state_seq.wrapping_add(1);
        PlayerStateSnapshot {
            seq: st.state_seq,
            current_track: st.current_track.clone(),
            status: st.status,
            position_ms: st.position_ms,
            duration_ms: st.duration_ms,
            volume: st.volume,
            muted: st.muted,
            shuffle_mode: st.shuffle_mode,
            repeat_mode: st.repeat_mode,
            offline_mode: settings.offline_mode,
            autoplay: settings.autoplay,
            gapless: settings.gapless,
            crossfade_secs: settings.crossfade_secs,
            normalize_volume: settings.normalize_volume,
            eq_preset: settings.eq_preset,
            eq_bands: settings.eq_bands,
            next_in_queue: st.next_in_queue.clone(),
            context_queue: st.context_queue.clone(),
            history: st.history.clone(),
            context_label: st.context_label.clone(),
            context_uri: st.context_uri.clone(),
            active_source: st.active_source.clone(),
            jam: jam_state,
            error: st.error.clone(),
        }
    }

    async fn emit_state(&self) {
        let snap = self.snapshot().await;
        let _ = self.app.emit("player-state", &snap);

        #[cfg(target_os = "android")]
        {
            if let Some(ref tr) = snap.current_track {
                let is_liked = self.db.is_local_liked(&tr.key())
                    || self
                        .db
                        .get_setting("spotify_liked_cache")
                        .and_then(|raw| serde_json::from_str::<Vec<Track>>(&raw).ok())
                        .map(|list| list.iter().any(|t| t.key() == tr.key()))
                        .unwrap_or(false);
                let playing = matches!(snap.status, PlaybackStatus::Playing | PlaybackStatus::Loading);
                crate::audio::update_widget(
                    &tr.title,
                    &tr.artists_display(),
                    tr.cover_url.as_deref().unwrap_or(""),
                    playing,
                    is_liked,
                );
            } else {
                crate::audio::update_widget("SpotMel", "", "", false, false);
            }
        }

        #[cfg(target_os = "linux")]
        if let Some(ref mpris) = *self.mpris.lock().await {
            mpris.sync(&snap).await;
        }

        if snap.jam.active && snap.jam.is_host {
            if let Some(code) = snap.jam.room_code.clone() {
                self.jam
                    .broadcast_host_state(JamSyncPayload {
                        room_code: code,
                        participants: snap.jam.participants.clone(),
                        current_track: snap.current_track.clone(),
                        playing: matches!(snap.status, PlaybackStatus::Playing | PlaybackStatus::Loading),
                        position_ms: snap.position_ms,
                        server_time_ms: unix_now_ms(),
                        next_in_queue: snap.next_in_queue.clone(),
                        session_token: None,
                    })
                    .await;
            }
        }
    }

    fn persist_queue(&self, st: &InnerState) {
        let persisted = PersistedQueue {
            current_track: st.current_track.clone(),
            next_in_queue: st.next_in_queue.clone(),
            context_queue: st.context_queue.clone(),
            original_context: st.original_context.clone(),
            history: st.history.clone(),
            context_label: st.context_label.clone(),
            context_uri: st.context_uri.clone(),
            shuffle_mode: st.shuffle_mode,
            repeat_mode: st.repeat_mode,
            shuffle_seed: st.shuffle_seed,
            volume: st.volume,
            position_ms: st.position_ms,
        };
        if let Ok(json) = serde_json::to_string(&persisted) {
            self.db.save_queue_state(&json);
        }
    }

    pub async fn play_context(
        &self,
        tracks: Vec<Track>,
        start_index: usize,
        context_label: Option<String>,
        context_uri: Option<String>,
        force_shuffle: Option<ShuffleMode>,
    ) -> Result<PlayerStateSnapshot, String> {
        if tracks.is_empty() {
            return Err("No hay canciones para reproducir.".to_string());
        }
        let idx = start_index.min(tracks.len() - 1);
        let chosen = tracks[idx].clone();

        {
            let mut st = self.inner.lock().await;
            if let Some(prev) = st.current_track.take() {
                push_history(&mut st.history, prev);
            }
            if let Some(mode) = force_shuffle {
                st.shuffle_mode = mode;
                st.shuffle_seed = fresh_shuffle_seed();
            } else if st.shuffle_mode != ShuffleMode::Off {
                st.shuffle_seed = fresh_shuffle_seed();
            }
            st.original_context = tracks;
            st.context_label = context_label;
            st.context_uri = context_uri;
            st.prefetched = None;
            st.prefetching_key = None;
            st.error = None;

            let mode = st.shuffle_mode;
            let seed = st.shuffle_seed;
            let chosen_key = chosen.key();
            st.context_queue = self.build_context_from_current(
                &st.original_context,
                Some(chosen_key.as_str()),
                mode,
                seed,
            );
            st.current_track = Some(chosen.clone());
            self.persist_queue(&st);
        }

        self.start_track_playback(chosen.clone()).await?;
        if self.inner.lock().await.shuffle_mode == ShuffleMode::SmartShuffle
            && !self.db.load_app_settings().offline_mode
        {
            let coord = self.clone();
            tauri::async_runtime::spawn(async move {
                coord.inject_smart_recommendations(&chosen).await;
                coord.emit_state().await;
            });
        }
        Ok(self.snapshot().await)
    }

    pub async fn add_to_queue(&self, tracks: Vec<Track>, queued_by: Option<String>) -> PlayerStateSnapshot {
        let jam = self.jam.snapshot().await;
        if jam.active && !jam.is_host {
            let _ = self
                .jam
                .send_guest_action(JamActionRequest::Suggest {
                    tracks,
                    added_by: jam.display_name,
                })
                .await;
            return self.snapshot().await;
        }

        {
            let mut st = self.inner.lock().await;
            for t in tracks {
                st.next_in_queue.push(make_queue_item(t, queued_by.clone(), false));
            }
            self.persist_queue(&st);
        }
        self.emit_state().await;
        self.snapshot().await
    }

    pub async fn play_next(&self, tracks: Vec<Track>, queued_by: Option<String>) -> PlayerStateSnapshot {
        {
            let mut st = self.inner.lock().await;
            for t in tracks.into_iter().rev() {
                st.next_in_queue
                    .insert(0, make_queue_item(t, queued_by.clone(), false));
            }
            self.persist_queue(&st);
        }
        self.emit_state().await;
        self.snapshot().await
    }

    pub async fn insert_into_queue(
        &self,
        tracks: Vec<Track>,
        target_uid: Option<String>,
        after: bool,
    ) -> PlayerStateSnapshot {
        {
            let mut st = self.inner.lock().await;
            let items: Vec<QueueItem> = tracks
                .into_iter()
                .map(|t| make_queue_item(t, None, false))
                .collect();

            if let Some(ref uid) = target_uid {
                if let Some(pos) = st.next_in_queue.iter().position(|x| x.uid == *uid) {
                    let insert_idx = if after { pos + 1 } else { pos };
                    for (offset, it) in items.into_iter().enumerate() {
                        st.next_in_queue.insert(insert_idx + offset, it);
                    }
                    self.persist_queue(&st);
                    drop(st);
                    self.emit_state().await;
                    return self.snapshot().await;
                }
            }
            st.next_in_queue.extend(items);
            self.persist_queue(&st);
        }
        self.emit_state().await;
        self.snapshot().await
    }

    pub async fn reorder_queue(
        &self,
        from_uid: &str,
        target_uid: &str,
        after: bool,
    ) -> PlayerStateSnapshot {
        if from_uid == target_uid {
            return self.snapshot().await;
        }
        {
            let mut st = self.inner.lock().await;
            if let Some(from_idx) = st.next_in_queue.iter().position(|x| x.uid == from_uid) {
                let item = st.next_in_queue.remove(from_idx);
                if let Some(target_idx) = st.next_in_queue.iter().position(|x| x.uid == target_uid) {
                    let idx = if after { target_idx + 1 } else { target_idx };
                    let clamped = idx.min(st.next_in_queue.len());
                    st.next_in_queue.insert(clamped, item);
                } else {
                    st.next_in_queue.push(item);
                }
                self.persist_queue(&st);
            } else if let Some(from_idx) = st.context_queue.iter().position(|x| x.uid == from_uid) {
                let item = st.context_queue.remove(from_idx);
                if let Some(target_idx) = st.context_queue.iter().position(|x| x.uid == target_uid) {
                    let idx = if after { target_idx + 1 } else { target_idx };
                    let clamped = idx.min(st.context_queue.len());
                    st.context_queue.insert(clamped, item);
                } else {
                    st.context_queue.push(item);
                }
                self.persist_queue(&st);
            }
        }
        self.emit_state().await;
        self.snapshot().await
    }

    pub async fn remove_from_queue(&self, uid: &str) -> PlayerStateSnapshot {
        {
            let mut st = self.inner.lock().await;
            st.next_in_queue.retain(|x| x.uid != uid);
            if let Some(pos) = st.context_queue.iter().position(|x| x.uid == uid) {
                let removed = st.context_queue.remove(pos);
                if removed.is_smart_rec {
                    st.last_removed_rec = Some((pos, removed));
                }
            }
            self.persist_queue(&st);
        }
        self.emit_state().await;
        self.snapshot().await
    }

    pub async fn undo_remove_recommendation(&self) -> PlayerStateSnapshot {
        {
            let mut st = self.inner.lock().await;
            if let Some((pos, item)) = st.last_removed_rec.take() {
                let idx = pos.min(st.context_queue.len());
                st.context_queue.insert(idx, item);
                self.persist_queue(&st);
            }
        }
        self.emit_state().await;
        self.snapshot().await
    }

    pub async fn clear_next_in_queue(&self) -> PlayerStateSnapshot {
        {
            let mut st = self.inner.lock().await;
            st.next_in_queue.clear();
            self.persist_queue(&st);
        }
        self.emit_state().await;
        self.snapshot().await
    }

    pub async fn jump_to_queue_item(&self, uid: &str) -> Result<PlayerStateSnapshot, String> {
        let chosen = {
            let mut st = self.inner.lock().await;
            if let Some(pos) = st.next_in_queue.iter().position(|x| x.uid == uid) {
                if let Some(cur) = st.current_track.take() {
                    push_history(&mut st.history, cur);
                }
                let item = st.next_in_queue.remove(pos);
                st.next_in_queue.drain(0..pos);
                st.current_track = Some(item.track.clone());
                self.persist_queue(&st);
                Some(item.track)
            } else if let Some(pos) = st.context_queue.iter().position(|x| x.uid == uid) {
                if let Some(cur) = st.current_track.take() {
                    push_history(&mut st.history, cur);
                }
                let item = st.context_queue.remove(pos);
                st.context_queue.drain(0..pos);
                st.current_track = Some(item.track.clone());
                self.persist_queue(&st);
                Some(item.track)
            } else {
                None
            }
        };
        if let Some(track) = chosen {
            self.start_track_playback(track).await?;
        }
        Ok(self.snapshot().await)
    }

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

    async fn handle_jam_action(&self, action: JamActionRequest) {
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
    async fn handle_mpris_cmd(&self, cmd: MprisCommand) {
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

    async fn handle_audio_event(&self, ev: AudioEvent) {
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
                    let prefetch = st.duration_ms > 25_000
                        && remaining <= prefetch_lead
                        && st.prefetched.is_none()
                        && st.prefetching_key.is_none();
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
                let err_low = err.to_lowercase();
                let is_recoverable_source = err_low.contains("403")
                    || err_low.contains("source error")
                    || err_low.contains("timeout")
                    || err_low.contains("io")
                    || err_low.contains("reset")
                    || err_low.contains("unexpected end");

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

    async fn advance_next(&self, from_eof: bool) -> Result<(), String> {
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

    fn pop_next_track_locked(&self, st: &mut InnerState, repeat_mode: RepeatMode) -> Option<Track> {
        if let Some(item) = (!st.next_in_queue.is_empty()).then(|| st.next_in_queue.remove(0)) {
            if let Some(cur) = st.current_track.take() {
                push_history(&mut st.history, cur);
            }
            st.current_track = Some(item.track.clone());
            self.persist_queue(st);
            Some(item.track)
        } else if let Some(item) =
            (!st.context_queue.is_empty()).then(|| st.context_queue.remove(0))
        {
            if let Some(cur) = st.current_track.take() {
                push_history(&mut st.history, cur);
            }
            st.current_track = Some(item.track.clone());
            self.persist_queue(st);
            Some(item.track)
        } else if repeat_mode == RepeatMode::Context && !st.original_context.is_empty() {
            if let Some(cur) = st.current_track.take() {
                push_history(&mut st.history, cur);
            }
            let base = st.original_context.clone();
            let mode = st.shuffle_mode;
            let seed = fresh_shuffle_seed();
            st.shuffle_seed = seed;
            st.context_queue = self.build_context_queue(base, mode, seed);
            if let Some(first) = (!st.context_queue.is_empty()).then(|| st.context_queue.remove(0)) {
                st.current_track = Some(first.track.clone());
                self.persist_queue(st);
                Some(first.track)
            } else {
                None
            }
        } else {
            None
        }
    }

    async fn resolve_video_id_only(&self, track: &Track) -> Result<String, String> {
        let matched = self.resolver.resolve_match(track).await?;
        Ok(matched.video_id)
    }

    async fn prefetch_upcoming(&self) {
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
        if let Ok(url) = url_res {
            st.prefetched = Some((key, url, unix_now_ms()));
        }
    }

    async fn start_track_playback(&self, track: Track) -> Result<(), String> {
        self.start_track_playback_at(track, 0).await
    }

    async fn start_track_playback_at(&self, track: Track, start_pos_ms: u64) -> Result<(), String> {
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
            coord
                .finish_track_playback_with_fade(track, my_gen, start_pos_ms, None)
                .await;
        });
        Ok(())
    }

    async fn finish_track_playback_with_fade(
        &self,
        track: Track,
        my_gen: u64,
        start_pos_ms: u64,
        crossfade_ms: Option<u64>,
    ) {
        let key = track.key();
        let prefetched_url = {
            let mut st = self.inner.lock().await;
            if st.playback_gen != my_gen {
                return;
            }
            match st.prefetched.take() {
                Some((k, u, ts)) if k == key && unix_now_ms().saturating_sub(ts) <= 90_000 => Some(u),
                _ => None,
            }
        };

        let resolved = if let Some(url) = prefetched_url {
            Ok((url, self.db.get_track_match(track.provider, &track.id)))
        } else {
            self.resolve_playable_target(&track).await
        };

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

    async fn retry_stream_playback(
        &self,
        track: Track,
        my_gen: u64,
        start_pos_ms: u64,
        attempt: u8,
    ) {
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

    async fn resolve_alternative_playable_target(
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

    async fn resolve_playable_target(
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
            Ok((stream_url, _)) => return Ok((stream_url, Some(cand))),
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

    fn build_context_from_current(
        &self,
        original_context: &[Track],
        current_key: Option<&str>,
        mode: ShuffleMode,
        seed: u64,
    ) -> Vec<QueueItem> {
        let recency = if mode == ShuffleMode::FewerRepeats {
            Some(self.db.get_play_recency_map())
        } else {
            None
        };
        compute_context_queue_tracks(original_context, current_key, mode, seed, recency.as_ref())
            .into_iter()
            .map(|t| make_queue_item(t, None, false))
            .collect()
    }

    fn build_context_queue(
        &self,
        tracks: Vec<Track>,
        mode: ShuffleMode,
        seed: u64,
    ) -> Vec<QueueItem> {
        self.build_context_from_current(&tracks, None, mode, seed)
    }

    async fn inject_smart_recommendations(&self, seed_track: &Track) {
        if self.db.load_app_settings().offline_mode {
            return;
        }
        let mut recs: Vec<Track> = Vec::new();
        if let Ok(vid) = self.resolve_video_id_only(seed_track).await {
            if let Ok(radio) = self.ytmusic.get_up_next_radio(&vid).await {
                recs.extend(radio);
            }
        }
        if recs.len() < 4 {
            let q = format!("{} {}", seed_track.primary_artist(), seed_track.title);
            if let Ok(found) = self.ytmusic.search_songs(&q).await {
                recs.extend(found);
            }
        }
        if recs.len() < 4 {
            let known = self.db.list_known_tracks_map();
            for (k, _, _) in self.db.list_top_played_keys(6) {
                if let Some(t) = known.get(&k) {
                    if let Ok(vid) = self.resolve_video_id_only(t).await {
                        if let Ok(radio) = self.ytmusic.get_up_next_radio(&vid).await {
                            recs.extend(radio);
                            if recs.len() >= 8 {
                                break;
                            }
                        }
                    }
                }
            }
        }
        if recs.is_empty() {
            return;
        }
        let recency = self.db.get_play_recency_map();
        let now = crate::db::unix_now();
        let mut st = self.inner.lock().await;
        if st.shuffle_mode != ShuffleMode::SmartShuffle {
            return;
        }
        st.context_queue.retain(|q| !q.is_smart_rec);
        let mut seen_keys: HashSet<String> = st
            .context_queue
            .iter()
            .map(|q| q.track.key())
            .chain(st.current_track.iter().map(|t| t.key()))
            .chain(st.history.iter().map(|q| q.track.key()))
            .collect();
        let mut candidates: Vec<Track> = Vec::new();
        for t in recs {
            let k = t.key();
            if seen_keys.insert(k) {
                candidates.push(t);
            }
        }
        // Prefer tracks not played recently so recommendations stay fresh
        candidates.sort_by_key(|t| {
            let played_at = recency.get(&t.key()).copied().unwrap_or(0);
            i64::from(now - played_at < 21_600)
        });
        let fresh: Vec<Track> = candidates.into_iter().take(6).collect();

        let mut merged = Vec::new();
        let mut rec_iter = fresh.into_iter();
        for (i, item) in st.context_queue.drain(..).enumerate() {
            merged.push(item);
            if (i + 1) % 3 == 0 {
                if let Some(rec) = rec_iter.next() {
                    merged.push(make_queue_item(rec, None, true));
                }
            }
        }
        for rec in rec_iter {
            merged.push(make_queue_item(rec, None, true));
        }
        st.context_queue = merged;
        self.persist_queue(&st);
        drop(st);
        self.emit_state().await;
    }
}

pub fn auto_download_if_needed(
    app: &AppHandle,
    db: &Database,
    downloads: &DownloadManager,
    collection_key: Option<&str>,
    track: Track,
) {
    let settings = db.load_app_settings();
    if settings.download_only_wifi && !crate::audio::is_unmetered_network() {
        return;
    }
    let should = (collection_key == Some("liked") && settings.auto_download_liked)
        || collection_key
            .map(|k| db.is_collection_synced(k))
            .unwrap_or(false);
    if should {
        let app_c = app.clone();
        let dl_c = downloads.clone();
        tauri::async_runtime::spawn(async move {
            let _ = dl_c.enqueue_track(app_c, track).await;
        });
    }
}

fn make_queue_item(track: Track, queued_by: Option<String>, is_smart_rec: bool) -> QueueItem {
    static COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    let n = COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    QueueItem {
        uid: format!("q_{}_{n}", unix_now_ms()),
        track,
        queued_by,
        is_smart_rec,
    }
}

fn push_history(history: &mut Vec<QueueItem>, track: Track) {
    history.push(make_queue_item(track, None, false));
    if history.len() > 80 {
        let excess = history.len() - 80;
        history.drain(0..excess);
    }
}

fn fresh_shuffle_seed() -> u64 {
    use std::collections::hash_map::RandomState;
    use std::hash::{BuildHasher, Hasher};
    static SEED_COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    let n = SEED_COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let mut h = RandomState::new().build_hasher();
    h.write_u64(unix_now_ms());
    h.write_u64(n);
    h.finish().max(1)
}

fn seeded_shuffle<T>(items: &mut [T], mut seed: u64) {
    if items.len() <= 1 {
        return;
    }
    for i in (1..items.len()).rev() {
        seed = seed.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = seed;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^= z >> 31;
        let j = (z as usize) % (i + 1);
        items.swap(i, j);
    }
}

pub fn compute_context_queue_tracks(
    original_context: &[Track],
    current_key: Option<&str>,
    mode: ShuffleMode,
    seed: u64,
    recency: Option<&HashMap<String, i64>>,
) -> Vec<Track> {
    if mode == ShuffleMode::Off {
        if let Some(cur) = current_key {
            if let Some(pos) = original_context.iter().position(|t| t.key() == cur) {
                return original_context[pos + 1..].to_vec();
            }
        }
        return original_context.to_vec();
    }

    let mut tracks: Vec<Track> = original_context
        .iter()
        .filter(|t| current_key.map(|k| t.key() != k).unwrap_or(true))
        .cloned()
        .collect();
    seeded_shuffle(&mut tracks, seed);
    if mode == ShuffleMode::FewerRepeats {
        if let Some(rec) = recency {
            // Partition into 3 shuffled buckets so order stays fresh on every run
            // while still strongly prioritizing unplayed and older tracks.
            let now_s = crate::db::unix_now();
            let day_ago = now_s - 86_400;
            let mut never_played = Vec::new();
            let mut older = Vec::new();
            let mut recent = Vec::new();
            for t in tracks {
                match rec.get(&t.key()).copied().unwrap_or(0) {
                    0 => never_played.push(t),
                    ts if ts < day_ago => older.push(t),
                    _ => recent.push(t),
                }
            }
            let mut out = Vec::with_capacity(never_played.len() + older.len() + recent.len());
            out.extend(never_played);
            out.extend(older);
            out.extend(recent);
            tracks = out;
        }
    }
    tracks
}

#[allow(clippy::too_many_arguments)]
fn should_trigger_crossfade(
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{ArtistRef, MetadataProviderId};

    fn mk_track(id: &str) -> Track {
        Track {
            id: id.to_string(),
            provider: MetadataProviderId::Spotify,
            title: format!("Track {id}"),
            artists: vec![ArtistRef {
                id: "a1".to_string(),
                name: "Artist".to_string(),
            }],
            album: None,
            duration_ms: 180_000,
            cover_url: None,
            isrc: None,
            explicit: false,
            external_uri: None,
            local_path: None,
            local_folder: None,
            yt_video_id: None,
        }
    }

    #[test]
    fn toggling_shuffle_off_resumes_next_track_in_list_not_start() {
        let ctx: Vec<Track> = ["0", "1", "2", "3", "4", "5"].into_iter().map(mk_track).collect();
        // Currently playing track "2"
        let shuffled = compute_context_queue_tracks(
            &ctx,
            Some("spotify:2"),
            ShuffleMode::Classic,
            42,
            None,
        );
        assert_eq!(shuffled.len(), 5);
        assert!(!shuffled.iter().any(|t| t.id == "2"));

        // Disable shuffle while on track "2": next must be "3", "4", "5" (never "0")
        let restored = compute_context_queue_tracks(
            &ctx,
            Some("spotify:2"),
            ShuffleMode::Off,
            42,
            None,
        );
        let ids: Vec<&str> = restored.iter().map(|t| t.id.as_str()).collect();
        assert_eq!(ids, vec!["3", "4", "5"]);
    }

    #[test]
    fn fresh_shuffle_seed_rotates_and_fewer_repeats_shuffles_within_buckets() {
        let s1 = fresh_shuffle_seed();
        let s2 = fresh_shuffle_seed();
        assert_ne!(s1, s2);

        let ctx: Vec<Track> = (0..12).map(|i| mk_track(&i.to_string())).collect();
        let mut rec = HashMap::new();
        let now = crate::db::unix_now();
        // Mark 0..4 as recently played (<24h), 4..12 unplayed
        for i in 0..4 {
            rec.insert(format!("spotify:{i}"), now - (i as i64 + 1) * 60);
        }
        let q = compute_context_queue_tracks(&ctx, None, ShuffleMode::FewerRepeats, 12345, Some(&rec));
        assert_eq!(q.len(), 12);
        // All 8 unplayed tracks must appear before any recently played track
        assert!(q[..8].iter().all(|t| t.id.parse::<u32>().unwrap() >= 4));
        assert!(q[8..].iter().all(|t| t.id.parse::<u32>().unwrap() < 4));
    }

    #[test]
    fn crossfade_trigger_respects_guards_and_window() {
        assert!(should_trigger_crossfade(
            6_000, PlaybackStatus::Playing, 180_000, 5_500, 120_000, false, RepeatMode::Off, 0, 1, true
        ));
        // Off
        assert!(!should_trigger_crossfade(
            0, PlaybackStatus::Playing, 180_000, 5_500, 120_000, false, RepeatMode::Off, 0, 1, true
        ));
        // Too early
        assert!(!should_trigger_crossfade(
            6_000, PlaybackStatus::Playing, 180_000, 8_000, 120_000, false, RepeatMode::Off, 0, 1, true
        ));
        // Already triggered for this generation
        assert!(!should_trigger_crossfade(
            6_000, PlaybackStatus::Playing, 180_000, 4_000, 120_000, false, RepeatMode::Off, 1, 1, true
        ));
        // Brand-new track guard prevents late tick from outgoing deck chaining a second fade
        assert!(!should_trigger_crossfade(
            6_000, PlaybackStatus::Playing, 180_000, 4_000, 0, false, RepeatMode::Off, 0, 2, true
        ));
        // Sleep timer or Repeat One or short clip or empty queue
        assert!(!should_trigger_crossfade(
            6_000, PlaybackStatus::Playing, 180_000, 4_000, 120_000, true, RepeatMode::Off, 0, 1, true
        ));
        assert!(!should_trigger_crossfade(
            6_000, PlaybackStatus::Playing, 180_000, 4_000, 120_000, false, RepeatMode::Track, 0, 1, true
        ));
        assert!(!should_trigger_crossfade(
            6_000, PlaybackStatus::Playing, 12_000, 4_000, 8_000, false, RepeatMode::Off, 0, 1, true
        ));
        assert!(!should_trigger_crossfade(
            6_000, PlaybackStatus::Playing, 180_000, 4_000, 120_000, false, RepeatMode::Off, 0, 1, false
        ));
    }
}
