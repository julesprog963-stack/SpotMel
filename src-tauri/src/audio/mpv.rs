use crate::audio::{crossfade_gains, AudioEvent};
use serde_json::{json, Value};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicU8, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::unix::OwnedWriteHalf;
use tokio::net::UnixStream;
use tokio::sync::{mpsc, Mutex as AsyncMutex};

struct MpvSlot {
    writer: Arc<AsyncMutex<Option<OwnedWriteHalf>>>,
    _child: Arc<Mutex<Option<Child>>>,
    socket_path: PathBuf,
    _socket_dir: Arc<SocketDirGuard>,
}

#[derive(Clone)]
pub struct MpvController {
    slots: [Arc<AsyncMutex<Option<MpvSlot>>>; 2],
    active: Arc<AtomicUsize>,
    fade_gen: Arc<AtomicU64>,
    fading: Arc<AtomicBool>,
    is_paused: Arc<AtomicBool>,
    saved_volume: Arc<AtomicU8>,
    is_muted: Arc<AtomicBool>,
    last_af: Arc<Mutex<String>>,
    event_tx: mpsc::UnboundedSender<AudioEvent>,
}

struct SocketDirGuard(PathBuf);

impl Drop for SocketDirGuard {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn create_private_socket_dir() -> Result<PathBuf, String> {
    let base = std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .filter(|p| p.is_dir())
        .unwrap_or_else(std::env::temp_dir);
    let mut rnd = [0u8; 8];
    getrandom::getrandom(&mut rnd)
        .map_err(|e| format!("No se pudo generar sufijo seguro para socket mpv: {e}"))?;
    let suffix: String = rnd.iter().map(|b| format!("{b:02x}")).collect();
    let dir = base.join(format!("spotmel-mpv-{}-{suffix}", std::process::id()));
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        std::fs::DirBuilder::new()
            .mode(0o700)
            .create(&dir)
            .map_err(|e| format!("No se pudo crear directorio privado para socket mpv: {e}"))?;
    }
    #[cfg(not(unix))]
    {
        std::fs::create_dir(&dir)
            .map_err(|e| format!("No se pudo crear directorio privado para socket mpv: {e}"))?;
    }
    Ok(dir)
}

fn spawn_mpv_slot() -> Result<MpvSlot, String> {
    let socket_dir = SocketDirGuard(create_private_socket_dir()?);
    let socket_path = socket_dir.0.join("ipc.sock");

    let child = Command::new("mpv")
        .args([
            "--no-video",
            "--idle=yes",
            "--really-quiet",
            "--audio-display=no",
            "--gapless-audio=yes",
            "--cache=yes",
            "--demuxer-max-bytes=32MiB",
            "--demuxer-max-back-bytes=8MiB",
            &format!("--input-ipc-server={}", socket_path.to_string_lossy()),
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("No se pudo iniciar mpv: {e}"))?;

    Ok(MpvSlot {
        writer: Arc::new(AsyncMutex::new(None)),
        _child: Arc::new(Mutex::new(Some(child))),
        socket_path,
        _socket_dir: Arc::new(socket_dir),
    })
}

impl MpvController {
    pub fn start(event_tx: mpsc::UnboundedSender<AudioEvent>) -> Result<Self, String> {
        let primary = spawn_mpv_slot()?;
        let ctrl = Self {
            slots: [
                Arc::new(AsyncMutex::new(Some(primary))),
                Arc::new(AsyncMutex::new(None)),
            ],
            active: Arc::new(AtomicUsize::new(0)),
            fade_gen: Arc::new(AtomicU64::new(0)),
            fading: Arc::new(AtomicBool::new(false)),
            is_paused: Arc::new(AtomicBool::new(false)),
            saved_volume: Arc::new(AtomicU8::new(85)),
            is_muted: Arc::new(AtomicBool::new(false)),
            last_af: Arc::new(Mutex::new(String::new())),
            event_tx,
        };

        let ctrl_clone = ctrl.clone();
        tauri::async_runtime::spawn(async move {
            let _ = ctrl_clone.ensure_slot_connected(0).await;
        });

        Ok(ctrl)
    }

    async fn ensure_slot_connected(&self, slot_idx: usize) -> Result<(), String> {
        let (writer_ref, socket_path) = {
            let mut slot_guard = self.slots[slot_idx].lock().await;
            if slot_guard.is_none() {
                *slot_guard = Some(spawn_mpv_slot()?);
            }
            let slot = slot_guard.as_ref().ok_or_else(|| "Slot mpv no disponible".to_string())?;
            (slot.writer.clone(), slot.socket_path.clone())
        };

        {
            let guard = writer_ref.lock().await;
            if guard.is_some() {
                return Ok(());
            }
        }

        for _ in 0..30 {
            if socket_path.exists() {
                if let Ok(stream) = UnixStream::connect(&socket_path).await {
                    let (read_half, mut write_half) = stream.into_split();
                    for (id, prop) in [(1, "time-pos"), (2, "duration"), (3, "pause")] {
                        let cmd = format!(
                            "{{\"command\":[\"observe_property\",{id},\"{prop}\"]}}\n"
                        );
                        let _ = write_half.write_all(cmd.as_bytes()).await;
                    }
                    let af_val = self
                        .last_af
                        .lock()
                        .map(|g| g.clone())
                        .unwrap_or_default();
                    if !af_val.is_empty() {
                        let cmd = format!(
                            "{}\n",
                            json!({ "command": ["set_property", "af", af_val] })
                        );
                        let _ = write_half.write_all(cmd.as_bytes()).await;
                    }
                    let _ = write_half.flush().await;
                    {
                        let mut guard = writer_ref.lock().await;
                        *guard = Some(write_half);
                    }
                    self.spawn_reader(slot_idx, read_half);
                    return Ok(());
                }
            }
            tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        }
        Err("No se pudo conectar al socket IPC de mpv".to_string())
    }

    fn spawn_reader(&self, slot_idx: usize, read_half: tokio::net::unix::OwnedReadHalf) {
        let tx = self.event_tx.clone();
        let active = self.active.clone();
        let is_paused = self.is_paused.clone();
        tauri::async_runtime::spawn(async move {
            let mut lines = BufReader::new(read_half).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                if active.load(Ordering::Relaxed) != slot_idx {
                    continue;
                }
                let Ok(val) = serde_json::from_str::<Value>(&line) else {
                    continue;
                };
                match val["event"].as_str() {
                    Some("property-change") => {
                        let name = val["name"].as_str().unwrap_or("");
                        match name {
                            "time-pos" => {
                                if let Some(sec) = val["data"].as_f64() {
                                    let _ = tx.send(AudioEvent::PositionMs(
                                        (sec.max(0.0) * 1000.0) as u64,
                                    ));
                                }
                            }
                            "duration" => {
                                if let Some(sec) = val["data"].as_f64() {
                                    let _ = tx.send(AudioEvent::DurationMs(
                                        (sec.max(0.0) * 1000.0) as u64,
                                    ));
                                }
                            }
                            "pause" => {
                                if let Some(p) = val["data"].as_bool() {
                                    is_paused.store(p, Ordering::Relaxed);
                                    let _ = tx.send(AudioEvent::Paused(p));
                                }
                            }
                            _ => {}
                        }
                    }
                    Some("end-file") => {
                        let reason = val["reason"].as_str().unwrap_or("");
                        if reason == "eof" {
                            let _ = tx.send(AudioEvent::TrackEnded);
                        } else if reason == "error" {
                            let file_err = val["file_error"]
                                .as_str()
                                .unwrap_or("Error de reproducción en mpv");
                            let _ = tx.send(AudioEvent::Error(file_err.to_string()));
                        }
                    }
                    _ => {}
                }
            }
        });
    }

    async fn send_cmd_slot(&self, slot_idx: usize, payload: Value) -> Result<(), String> {
        self.ensure_slot_connected(slot_idx).await?;
        let writer_ref = {
            let slot_guard = self.slots[slot_idx].lock().await;
            slot_guard
                .as_ref()
                .map(|s| s.writer.clone())
                .ok_or_else(|| "Socket mpv no inicializado".to_string())?
        };
        let mut line = serde_json::to_string(&payload).map_err(|e| e.to_string())?;
        line.push('\n');
        let mut guard = writer_ref.lock().await;
        if let Some(ref mut writer) = *guard {
            writer
                .write_all(line.as_bytes())
                .await
                .map_err(|e| format!("Error enviando comando a mpv: {e}"))?;
            writer.flush().await.map_err(|e| e.to_string())?;
            Ok(())
        } else {
            Err("Socket mpv cerrado".to_string())
        }
    }

    async fn send_cmd_if_spawned(&self, slot_idx: usize, payload: Value) {
        let is_spawned = self.slots[slot_idx].lock().await.is_some();
        if is_spawned {
            let _ = self.send_cmd_slot(slot_idx, payload).await;
        }
    }

    async fn send_cmd(&self, payload: Value) -> Result<(), String> {
        self.send_cmd_slot(self.active.load(Ordering::Relaxed), payload)
            .await
    }

    fn effective_volume(&self) -> f64 {
        if self.is_muted.load(Ordering::Relaxed) {
            0.0
        } else {
            self.saved_volume.load(Ordering::Relaxed).min(100) as f64
        }
    }

    fn cancel_fade(&self) {
        self.fade_gen.fetch_add(1, Ordering::Relaxed);
        self.fading.store(false, Ordering::Relaxed);
    }

    pub async fn load_url(&self, url: &str, start_pos_ms: u64) -> Result<(), String> {
        self.cancel_fade();
        let active_idx = self.active.load(Ordering::Relaxed);
        let other_idx = 1 - active_idx;
        self.send_cmd_if_spawned(other_idx, json!({ "command": ["stop"] }))
            .await;

        let vol = self.effective_volume();
        let muted = self.is_muted.load(Ordering::Relaxed);
        let _ = self
            .send_cmd_slot(active_idx, json!({ "command": ["set_property", "mute", muted] }))
            .await;
        let _ = self
            .send_cmd_slot(active_idx, json!({ "command": ["set_property", "volume", vol] }))
            .await;
        self.send_cmd_slot(active_idx, json!({ "command": ["loadfile", url, "replace"] }))
            .await?;
        if start_pos_ms > 0 {
            let secs = start_pos_ms as f64 / 1000.0;
            let _ = self
                .send_cmd_slot(active_idx, json!({ "command": ["seek", secs, "absolute"] }))
                .await;
        }
        self.is_paused.store(false, Ordering::Relaxed);
        self.send_cmd_slot(active_idx, json!({ "command": ["set_property", "pause", false] }))
            .await
    }

    pub async fn crossfade_to_url(&self, url: &str, fade_ms: u64) -> Result<(), String> {
        if fade_ms < 250 {
            return self.load_url(url, 0).await;
        }
        let my_fade = self.fade_gen.fetch_add(1, Ordering::Relaxed).wrapping_add(1);
        let outgoing_idx = self.active.load(Ordering::Relaxed);
        let incoming_idx = 1 - outgoing_idx;

        if let Err(err) = self.ensure_slot_connected(incoming_idx).await {
            eprintln!("No se pudo iniciar segundo mpv para crossfade ({err}); usando cambio directo");
            return self.load_url(url, 0).await;
        }

        let muted = self.is_muted.load(Ordering::Relaxed);
        let _ = self
            .send_cmd_slot(incoming_idx, json!({ "command": ["set_property", "mute", muted] }))
            .await;
        let _ = self
            .send_cmd_slot(incoming_idx, json!({ "command": ["set_property", "volume", 0.0] }))
            .await;
        if let Err(err) = self
            .send_cmd_slot(incoming_idx, json!({ "command": ["loadfile", url, "replace"] }))
            .await
        {
            return Err(err);
        }
        let _ = self
            .send_cmd_slot(incoming_idx, json!({ "command": ["set_property", "pause", false] }))
            .await;

        self.active.store(incoming_idx, Ordering::Relaxed);
        self.fading.store(true, Ordering::Relaxed);
        self.is_paused.store(false, Ordering::Relaxed);

        let ctrl = self.clone();
        tauri::async_runtime::spawn(async move {
            let steps: u32 = 24;
            let step_ms = (fade_ms / steps as u64).max(30);
            let mut step: u32 = 0;
            while step < steps {
                tokio::time::sleep(std::time::Duration::from_millis(step_ms)).await;
                if ctrl.fade_gen.load(Ordering::Relaxed) != my_fade {
                    return;
                }
                if ctrl.is_paused.load(Ordering::Relaxed) {
                    continue;
                }
                step += 1;
                let (g_in, g_out) = crossfade_gains(step as f32 / steps as f32);
                let base_vol = ctrl.effective_volume();
                let _ = ctrl
                    .send_cmd_slot(
                        incoming_idx,
                        json!({ "command": ["set_property", "volume", base_vol * g_in as f64] }),
                    )
                    .await;
                let _ = ctrl
                    .send_cmd_slot(
                        outgoing_idx,
                        json!({ "command": ["set_property", "volume", base_vol * g_out as f64] }),
                    )
                    .await;
            }
            if ctrl.fade_gen.load(Ordering::Relaxed) == my_fade {
                let final_vol = ctrl.effective_volume();
                let _ = ctrl
                    .send_cmd_slot(
                        incoming_idx,
                        json!({ "command": ["set_property", "volume", final_vol] }),
                    )
                    .await;
                ctrl.send_cmd_if_spawned(outgoing_idx, json!({ "command": ["stop"] }))
                    .await;
                ctrl.fading.store(false, Ordering::Relaxed);
            }
        });

        Ok(())
    }

    pub async fn set_paused(&self, paused: bool) -> Result<(), String> {
        self.is_paused.store(paused, Ordering::Relaxed);
        let active_idx = self.active.load(Ordering::Relaxed);
        let res = self
            .send_cmd_slot(active_idx, json!({ "command": ["set_property", "pause", paused] }))
            .await;
        if self.fading.load(Ordering::Relaxed) {
            self.send_cmd_if_spawned(
                1 - active_idx,
                json!({ "command": ["set_property", "pause", paused] }),
            )
            .await;
        }
        res
    }

    pub async fn stop(&self) -> Result<(), String> {
        self.cancel_fade();
        self.send_cmd_if_spawned(0, json!({ "command": ["stop"] }))
            .await;
        self.send_cmd_if_spawned(1, json!({ "command": ["stop"] }))
            .await;
        Ok(())
    }

    pub async fn seek_ms(&self, position_ms: u64) -> Result<(), String> {
        let secs = position_ms as f64 / 1000.0;
        self.send_cmd(json!({ "command": ["seek", secs, "absolute"] }))
            .await
    }

    pub async fn set_volume(&self, volume: u8) -> Result<(), String> {
        let clamped = volume.min(100);
        self.saved_volume.store(clamped, Ordering::Relaxed);
        if !self.fading.load(Ordering::Relaxed) {
            let eff = self.effective_volume();
            self.send_cmd(json!({ "command": ["set_property", "volume", eff] }))
                .await?;
        }
        Ok(())
    }

    pub async fn set_muted(&self, muted: bool) -> Result<(), String> {
        self.is_muted.store(muted, Ordering::Relaxed);
        for idx in [0, 1] {
            self.send_cmd_if_spawned(idx, json!({ "command": ["set_property", "mute", muted] }))
                .await;
        }
        Ok(())
    }

    pub async fn apply_audio_filters(&self, eq_bands: &[f32], normalize: bool) -> Result<(), String> {
        const FREQS: [u32; 10] = [31, 62, 125, 250, 500, 1000, 2000, 4000, 8000, 16000];
        let mut filters = Vec::new();
        if eq_bands.len() == 10 && eq_bands.iter().any(|g| g.abs() > 0.1) {
            let eq_chain: Vec<String> = FREQS
                .iter()
                .zip(eq_bands.iter())
                .filter(|(_, gain)| gain.abs() > 0.1)
                .map(|(freq, gain)| {
                    let g = gain.clamp(-12.0, 12.0);
                    format!("equalizer=f={freq}:t=q:w=1.4:g={g:.1}")
                })
                .collect();
            if !eq_chain.is_empty() {
                filters.push(format!("lavfi=[{}]", eq_chain.join(",")));
            }
        }
        if normalize {
            filters.push("lavfi=[loudnorm=I=-14:TP=-1.5:LRA=11]".to_string());
        }
        let af_value = filters.join(",");
        if let Ok(mut g) = self.last_af.lock() {
            *g = af_value.clone();
        }
        let active_idx = self.active.load(Ordering::Relaxed);
        let res = self
            .send_cmd_slot(active_idx, json!({ "command": ["set_property", "af", af_value.clone()] }))
            .await;
        self.send_cmd_if_spawned(
            1 - active_idx,
            json!({ "command": ["set_property", "af", af_value] }),
        )
        .await;
        res
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(unix)]
    #[test]
    fn private_socket_dir_has_0700_and_cleans_up_on_drop() {
        use std::os::unix::fs::PermissionsExt;
        let dir = create_private_socket_dir().expect("create socket dir");
        assert!(dir.is_dir());
        let mode = std::fs::metadata(&dir).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o700);
        {
            let _guard = SocketDirGuard(dir.clone());
        }
        assert!(!dir.exists(), "socket dir must be removed on Drop");
    }
}
