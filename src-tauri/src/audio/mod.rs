#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub mod mpv;

#[cfg(target_os = "android")]
pub mod android;

use crate::models::Track;
use tokio::sync::mpsc;

#[derive(Debug, Clone)]
pub enum AudioEvent {
    PositionMs(u64),
    DurationMs(u64),
    Paused(bool),
    TrackEnded,
    #[cfg(target_os = "android")]
    RemoteNext,
    #[cfg(target_os = "android")]
    RemotePrevious,
    #[cfg(target_os = "android")]
    RemoteToggleLike,
    Error(String),
}

/// Equal-power crossfade gains `(fade_in, fade_out)` for normalized progress in `[0.0, 1.0]`.
#[cfg(any(not(any(target_os = "android", target_os = "ios")), test))]
pub fn crossfade_gains(progress: f32) -> (f32, f32) {
    let t = progress.clamp(0.0, 1.0);
    let theta = t * std::f32::consts::FRAC_PI_2;
    (theta.sin(), theta.cos())
}

#[derive(Clone)]
pub struct AudioEngine {
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    inner: mpv::MpvController,
}

impl AudioEngine {
    pub fn start(event_tx: mpsc::UnboundedSender<AudioEvent>) -> Result<Self, String> {
        #[cfg(not(any(target_os = "android", target_os = "ios")))]
        {
            let inner = mpv::MpvController::start(event_tx)?;
            Ok(Self { inner })
        }
        #[cfg(target_os = "android")]
        {
            android::register_event_sender(event_tx);
            Ok(Self {})
        }
        #[cfg(target_os = "ios")]
        {
            let _ = event_tx;
            Ok(Self {})
        }
    }

    pub async fn load_track_at(&self, url: &str, track: &Track, start_pos_ms: u64) -> Result<(), String> {
        #[cfg(not(any(target_os = "android", target_os = "ios")))]
        {
            let _ = track;
            self.inner.load_url(url, start_pos_ms).await
        }
        #[cfg(target_os = "android")]
        {
            let title = track.title.clone();
            let artist = track
                .artists
                .iter()
                .map(|a| a.name.as_str())
                .collect::<Vec<_>>()
                .join(", ");
            let album = track
                .album
                .as_ref()
                .map(|a| a.name.clone())
                .unwrap_or_default();
            let artwork = track.cover_url.clone().unwrap_or_default();
            android::load_track(url, &title, &artist, &album, &artwork, start_pos_ms)
        }
        #[cfg(target_os = "ios")]
        {
            let _ = (url, track, start_pos_ms);
            Ok(())
        }
    }

    pub async fn crossfade_to_track(
        &self,
        url: &str,
        track: &Track,
        fade_ms: u64,
    ) -> Result<(), String> {
        #[cfg(not(any(target_os = "android", target_os = "ios")))]
        {
            let _ = track;
            self.inner.crossfade_to_url(url, fade_ms).await
        }
        #[cfg(target_os = "android")]
        {
            let title = track.title.clone();
            let artist = track
                .artists
                .iter()
                .map(|a| a.name.as_str())
                .collect::<Vec<_>>()
                .join(", ");
            let album = track
                .album
                .as_ref()
                .map(|a| a.name.clone())
                .unwrap_or_default();
            let artwork = track.cover_url.clone().unwrap_or_default();
            android::crossfade_to_track(url, &title, &artist, &album, &artwork, fade_ms)
        }
        #[cfg(target_os = "ios")]
        {
            let _ = fade_ms;
            self.load_track_at(url, track, 0).await
        }
    }

    pub async fn set_paused(&self, paused: bool) -> Result<(), String> {
        #[cfg(not(any(target_os = "android", target_os = "ios")))]
        {
            self.inner.set_paused(paused).await
        }
        #[cfg(target_os = "android")]
        {
            android::set_paused(paused)
        }
        #[cfg(target_os = "ios")]
        {
            let _ = paused;
            Ok(())
        }
    }

    pub async fn stop(&self) -> Result<(), String> {
        #[cfg(not(any(target_os = "android", target_os = "ios")))]
        {
            self.inner.stop().await
        }
        #[cfg(target_os = "android")]
        {
            android::stop()
        }
        #[cfg(target_os = "ios")]
        {
            Ok(())
        }
    }

    pub async fn seek_ms(&self, position_ms: u64) -> Result<(), String> {
        #[cfg(not(any(target_os = "android", target_os = "ios")))]
        {
            self.inner.seek_ms(position_ms).await
        }
        #[cfg(target_os = "android")]
        {
            android::seek_ms(position_ms)
        }
        #[cfg(target_os = "ios")]
        {
            let _ = position_ms;
            Ok(())
        }
    }

    pub async fn set_volume(&self, volume: u8) -> Result<(), String> {
        #[cfg(not(any(target_os = "android", target_os = "ios")))]
        {
            self.inner.set_volume(volume).await
        }
        #[cfg(target_os = "android")]
        {
            android::set_volume(volume)
        }
        #[cfg(target_os = "ios")]
        {
            let _ = volume;
            Ok(())
        }
    }

    pub async fn set_muted(&self, muted: bool) -> Result<(), String> {
        #[cfg(not(any(target_os = "android", target_os = "ios")))]
        {
            self.inner.set_muted(muted).await
        }
        #[cfg(target_os = "android")]
        {
            android::set_muted(muted)
        }
        #[cfg(target_os = "ios")]
        {
            let _ = muted;
            Ok(())
        }
    }

    pub async fn apply_audio_filters(&self, eq_bands: &[f32], normalize: bool) -> Result<(), String> {
        #[cfg(not(any(target_os = "android", target_os = "ios")))]
        {
            self.inner.apply_audio_filters(eq_bands, normalize).await
        }
        #[cfg(target_os = "android")]
        {
            android::apply_audio_filters(eq_bands, normalize)
        }
        #[cfg(target_os = "ios")]
        {
            let _ = (eq_bands, normalize);
            Ok(())
        }
    }
}

pub fn is_unmetered_network() -> bool {
    #[cfg(target_os = "android")]
    {
        android::is_unmetered_network().unwrap_or(true)
    }
    #[cfg(not(target_os = "android"))]
    {
        true
    }
}

#[cfg(target_os = "android")]
pub fn update_widget(
    title: &str,
    artist: &str,
    cover_url: &str,
    is_playing: bool,
    is_liked: bool,
) {
    let _ = android::update_widget(title, artist, cover_url, is_playing, is_liked);
}

#[cfg(target_os = "android")]
static TRANSITION_WAKE_REFS: std::sync::atomic::AtomicUsize =
    std::sync::atomic::AtomicUsize::new(0);

/// Holds Android's transition `PARTIAL_WAKE_LOCK` + `WifiLock` (and keeps AudioFocus
/// across track switches) while Rust resolves/extracts the next online track in background.
pub struct TransitionWakeGuard;

impl TransitionWakeGuard {
    pub fn acquire() -> Self {
        #[cfg(target_os = "android")]
        {
            if TRANSITION_WAKE_REFS.fetch_add(1, std::sync::atomic::Ordering::SeqCst) == 0 {
                let _ = android::set_transition_wakelock(true);
            }
        }
        Self
    }
}

impl Drop for TransitionWakeGuard {
    fn drop(&mut self) {
        #[cfg(target_os = "android")]
        {
            if TRANSITION_WAKE_REFS.fetch_sub(1, std::sync::atomic::Ordering::SeqCst) == 1 {
                let _ = android::set_transition_wakelock(false);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crossfade_gains_is_equal_power_and_bounded() {
        let (in0, out0) = crossfade_gains(0.0);
        assert!(in0.abs() < 1e-5 && (out0 - 1.0).abs() < 1e-5);
        let (in1, out1) = crossfade_gains(1.0);
        assert!((in1 - 1.0).abs() < 1e-5 && out1.abs() < 1e-5);
        let (in_mid, out_mid) = crossfade_gains(0.5);
        let power = in_mid * in_mid + out_mid * out_mid;
        assert!((power - 1.0).abs() < 1e-5, "power={power}");
        assert_eq!(crossfade_gains(-1.0), crossfade_gains(0.0));
        assert_eq!(crossfade_gains(2.0), crossfade_gains(1.0));
    }
}
