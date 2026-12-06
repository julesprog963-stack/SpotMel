use crate::models::{PlaybackStatus, PlayerStateSnapshot, RepeatMode, ShuffleMode};
use mpris_server::{
    zbus::{fdo, Result as ZResult},
    LoopStatus, Metadata, PlaybackRate, PlaybackStatus as MprisPlaybackStatus, PlayerInterface,
    Property, RootInterface, Server, Time, TrackId, Volume,
};
use std::sync::Arc;
use tokio::sync::{mpsc, RwLock};

#[derive(Debug, Clone)]
pub enum MprisCommand {
    Play,
    Pause,
    PlayPause,
    Stop,
    Next,
    Previous,
    SeekRelativeUs(i64),
    SetPositionMs(u64),
    SetVolume(f64),
    SetShuffle(bool),
    SetLoop(LoopStatus),
    RaiseWindow,
}

#[derive(Clone)]
pub struct MprisHandler {
    snapshot: Arc<RwLock<Option<PlayerStateSnapshot>>>,
    cmd_tx: mpsc::UnboundedSender<MprisCommand>,
}

impl MprisHandler {
    fn to_metadata(snap: &PlayerStateSnapshot) -> Metadata {
        let mut meta = Metadata::new();
        if let Some(ref track) = snap.current_track {
            let safe_id = track
                .id
                .chars()
                .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
                .collect::<String>();
            if let Ok(tid) = TrackId::try_from(format!("/org/spotmel/track/{safe_id}")) {
                meta.set_trackid(Some(tid));
            }
            meta.set_title(Some(track.title.clone()));
            let artists: Vec<String> = track.artists.iter().map(|a| a.name.clone()).collect();
            if !artists.is_empty() {
                meta.set_artist(Some(artists));
            }
            if let Some(ref album) = track.album {
                meta.set_album(Some(album.name.clone()));
            }
            if let Some(ref art) = track.cover_url {
                meta.set_art_url(Some(art.clone()));
            }
            let len_ms = snap.duration_ms.max(track.duration_ms);
            if len_ms > 0 {
                meta.set_length(Some(Time::from_millis(len_ms as i64)));
            }
        }
        meta
    }

    fn to_status(status: PlaybackStatus) -> MprisPlaybackStatus {
        match status {
            PlaybackStatus::Playing | PlaybackStatus::Loading => MprisPlaybackStatus::Playing,
            PlaybackStatus::Paused => MprisPlaybackStatus::Paused,
            PlaybackStatus::Stopped | PlaybackStatus::Error => MprisPlaybackStatus::Stopped,
        }
    }

    fn to_loop(mode: RepeatMode) -> LoopStatus {
        match mode {
            RepeatMode::Off => LoopStatus::None,
            RepeatMode::Context => LoopStatus::Playlist,
            RepeatMode::Track => LoopStatus::Track,
        }
    }
}

impl RootInterface for MprisHandler {
    async fn raise(&self) -> fdo::Result<()> {
        let _ = self.cmd_tx.send(MprisCommand::RaiseWindow);
        Ok(())
    }
    async fn quit(&self) -> fdo::Result<()> {
        Ok(())
    }
    async fn can_quit(&self) -> fdo::Result<bool> {
        Ok(false)
    }
    async fn fullscreen(&self) -> fdo::Result<bool> {
        Ok(false)
    }
    async fn set_fullscreen(&self, _fullscreen: bool) -> ZResult<()> {
        Ok(())
    }
    async fn can_set_fullscreen(&self) -> fdo::Result<bool> {
        Ok(false)
    }
    async fn can_raise(&self) -> fdo::Result<bool> {
        Ok(true)
    }
    async fn has_track_list(&self) -> fdo::Result<bool> {
        Ok(false)
    }
    async fn identity(&self) -> fdo::Result<String> {
        Ok("SpotMel".to_string())
    }
    async fn desktop_entry(&self) -> fdo::Result<String> {
        Ok("spotmel".to_string())
    }
    async fn supported_uri_schemes(&self) -> fdo::Result<Vec<String>> {
        Ok(vec![])
    }
    async fn supported_mime_types(&self) -> fdo::Result<Vec<String>> {
        Ok(vec![])
    }
}

impl PlayerInterface for MprisHandler {
    async fn next(&self) -> fdo::Result<()> {
        let _ = self.cmd_tx.send(MprisCommand::Next);
        Ok(())
    }
    async fn previous(&self) -> fdo::Result<()> {
        let _ = self.cmd_tx.send(MprisCommand::Previous);
        Ok(())
    }
    async fn pause(&self) -> fdo::Result<()> {
        let _ = self.cmd_tx.send(MprisCommand::Pause);
        Ok(())
    }
    async fn play_pause(&self) -> fdo::Result<()> {
        let _ = self.cmd_tx.send(MprisCommand::PlayPause);
        Ok(())
    }
    async fn stop(&self) -> fdo::Result<()> {
        let _ = self.cmd_tx.send(MprisCommand::Stop);
        Ok(())
    }
    async fn play(&self) -> fdo::Result<()> {
        let _ = self.cmd_tx.send(MprisCommand::Play);
        Ok(())
    }
    async fn seek(&self, offset: Time) -> fdo::Result<()> {
        let _ = self.cmd_tx.send(MprisCommand::SeekRelativeUs(offset.as_micros()));
        Ok(())
    }
    async fn set_position(&self, _track_id: TrackId, position: Time) -> fdo::Result<()> {
        let _ = self
            .cmd_tx
            .send(MprisCommand::SetPositionMs(position.as_millis().max(0) as u64));
        Ok(())
    }
    async fn open_uri(&self, _uri: String) -> fdo::Result<()> {
        Ok(())
    }
    async fn playback_status(&self) -> fdo::Result<MprisPlaybackStatus> {
        let guard = self.snapshot.read().await;
        Ok(guard
            .as_ref()
            .map(|s| Self::to_status(s.status))
            .unwrap_or(MprisPlaybackStatus::Stopped))
    }
    async fn loop_status(&self) -> fdo::Result<LoopStatus> {
        let guard = self.snapshot.read().await;
        Ok(guard
            .as_ref()
            .map(|s| Self::to_loop(s.repeat_mode))
            .unwrap_or(LoopStatus::None))
    }
    async fn set_loop_status(&self, loop_status: LoopStatus) -> ZResult<()> {
        let _ = self.cmd_tx.send(MprisCommand::SetLoop(loop_status));
        Ok(())
    }
    async fn rate(&self) -> fdo::Result<PlaybackRate> {
        Ok(1.0)
    }
    async fn set_rate(&self, _rate: PlaybackRate) -> ZResult<()> {
        Ok(())
    }
    async fn shuffle(&self) -> fdo::Result<bool> {
        let guard = self.snapshot.read().await;
        Ok(guard
            .as_ref()
            .map(|s| s.shuffle_mode != ShuffleMode::Off)
            .unwrap_or(false))
    }
    async fn set_shuffle(&self, shuffle: bool) -> ZResult<()> {
        let _ = self.cmd_tx.send(MprisCommand::SetShuffle(shuffle));
        Ok(())
    }
    async fn metadata(&self) -> fdo::Result<Metadata> {
        let guard = self.snapshot.read().await;
        Ok(guard
            .as_ref()
            .map(Self::to_metadata)
            .unwrap_or_else(Metadata::new))
    }
    async fn volume(&self) -> fdo::Result<Volume> {
        let guard = self.snapshot.read().await;
        Ok(guard
            .as_ref()
            .map(|s| s.volume as f64 / 100.0)
            .unwrap_or(1.0))
    }
    async fn set_volume(&self, volume: Volume) -> ZResult<()> {
        let _ = self.cmd_tx.send(MprisCommand::SetVolume(volume));
        Ok(())
    }
    async fn position(&self) -> fdo::Result<Time> {
        let guard = self.snapshot.read().await;
        Ok(guard
            .as_ref()
            .map(|s| Time::from_millis(s.position_ms as i64))
            .unwrap_or(Time::ZERO))
    }
    async fn minimum_rate(&self) -> fdo::Result<PlaybackRate> {
        Ok(1.0)
    }
    async fn maximum_rate(&self) -> fdo::Result<PlaybackRate> {
        Ok(1.0)
    }
    async fn can_go_next(&self) -> fdo::Result<bool> {
        Ok(true)
    }
    async fn can_go_previous(&self) -> fdo::Result<bool> {
        Ok(true)
    }
    async fn can_play(&self) -> fdo::Result<bool> {
        Ok(true)
    }
    async fn can_pause(&self) -> fdo::Result<bool> {
        Ok(true)
    }
    async fn can_seek(&self) -> fdo::Result<bool> {
        Ok(true)
    }
    async fn can_control(&self) -> fdo::Result<bool> {
        Ok(true)
    }
}

#[derive(Clone)]
pub struct MprisController {
    server: Arc<Server<MprisHandler>>,
    snapshot: Arc<RwLock<Option<PlayerStateSnapshot>>>,
}

impl MprisController {
    pub async fn start(cmd_tx: mpsc::UnboundedSender<MprisCommand>) -> Result<Self, String> {
        let snapshot = Arc::new(RwLock::new(None));
        let handler = MprisHandler {
            snapshot: snapshot.clone(),
            cmd_tx,
        };
        let server = Server::new("SpotMel", handler)
            .await
            .map_err(|e| format!("MPRIS error: {e}"))?;
        Ok(Self {
            server: Arc::new(server),
            snapshot,
        })
    }

    pub async fn sync(&self, snap: &PlayerStateSnapshot) {
        {
            let mut guard = self.snapshot.write().await;
            *guard = Some(snap.clone());
        }
        let _ = self
            .server
            .properties_changed([
                Property::PlaybackStatus(MprisHandler::to_status(snap.status)),
                Property::Metadata(MprisHandler::to_metadata(snap)),
                Property::LoopStatus(MprisHandler::to_loop(snap.repeat_mode)),
                Property::Shuffle(snap.shuffle_mode != ShuffleMode::Off),
                Property::Volume(snap.volume as f64 / 100.0),
            ])
            .await;
    }
}
