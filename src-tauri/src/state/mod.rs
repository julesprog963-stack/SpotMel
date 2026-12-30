mod events;
mod playback;
mod queue;
mod recommendations;
mod transport;
#[cfg(test)]
mod tests;

use self::queue::fresh_shuffle_seed;
use crate::audio::AudioEngine;
use crate::db::{unix_now_ms, Database};
use crate::downloads::DownloadManager;
use crate::jam::{JamActionRequest, JamCoordinator, JamSyncPayload};
use crate::models::{
    AudioMatchCandidate, PlaybackStatus, PlayerStateSnapshot, QueueItem, RepeatMode, ShuffleMode,
    Track,
};
use crate::providers::ytmusic::YtMusicClient;
use crate::resolver::AudioResolver;
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use tauri::{AppHandle, Emitter};
use tokio::sync::{mpsc, Mutex};

#[cfg(target_os = "linux")]
use crate::desktop::mpris::MprisController;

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
    prefetch_failed_at: Option<(String, u64)>,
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
            prefetch_failed_at: None,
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

