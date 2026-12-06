use crate::models::{JamParticipant, JamState, Track};
use reqwest::Client;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::Arc;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio::sync::{broadcast, Mutex};

const JAM_PORT: u16 = 43892;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct JamSyncPayload {
    pub room_code: String,
    pub participants: Vec<JamParticipant>,
    pub current_track: Option<Track>,
    pub playing: bool,
    pub position_ms: u64,
    pub server_time_ms: u64,
    pub next_in_queue: Vec<crate::models::QueueItem>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum JamActionRequest {
    Join {
        participant_id: String,
        name: String,
    },
    Leave {
        participant_id: String,
    },
    Kick {
        participant_id: String,
    },
    Suggest {
        tracks: Vec<Track>,
        added_by: String,
    },
    SetPlaying {
        playing: bool,
    },
    SkipNext,
    SkipPrevious,
    SeekTo {
        position_ms: u64,
    },
}

#[derive(Clone)]
pub struct JamCoordinator {
    state: Arc<Mutex<JamState>>,
    latest_payload: Arc<Mutex<Option<JamSyncPayload>>>,
    tx: broadcast::Sender<String>,
    http: Client,
    action_callback: Arc<Mutex<Option<tokio::sync::mpsc::UnboundedSender<JamActionRequest>>>>,
    host_server_started: Arc<Mutex<bool>>,
    guest_abort: Arc<Mutex<Option<tauri::async_runtime::JoinHandle<()>>>>,
}

impl JamCoordinator {
    pub fn new(http: Client) -> Self {
        let (tx, _) = broadcast::channel(64);
        let default_name = std::env::var("USER").unwrap_or_else(|_| "SpotMel".to_string());
        Self {
            state: Arc::new(Mutex::new(JamState {
                active: false,
                is_host: false,
                room_code: None,
                connect_url: None,
                display_name: default_name,
                participants: vec![],
            })),
            latest_payload: Arc::new(Mutex::new(None)),
            tx,
            http,
            action_callback: Arc::new(Mutex::new(None)),
            host_server_started: Arc::new(Mutex::new(false)),
            guest_abort: Arc::new(Mutex::new(None)),
        }
    }

    pub async fn set_action_sink(
        &self,
        sink: tokio::sync::mpsc::UnboundedSender<JamActionRequest>,
    ) {
        let mut guard = self.action_callback.lock().await;
        *guard = Some(sink);
    }

    pub async fn snapshot(&self) -> JamState {
        self.state.lock().await.clone()
    }

    pub async fn start_host(&self, display_name: Option<String>) -> Result<JamState, String> {
        self.stop_guest_poll().await;
        let code = generate_room_code();
        let ip = local_lan_ip().unwrap_or_else(|| "127.0.0.1".to_string());
        let connect_url = format!("http://{ip}:{JAM_PORT}");

        {
            let mut st = self.state.lock().await;
            if let Some(name) = display_name.filter(|s| !s.trim().is_empty()) {
                st.display_name = name.trim().to_string();
            }
            st.active = true;
            st.is_host = true;
            st.room_code = Some(code);
            st.connect_url = Some(connect_url);
            st.participants = vec![JamParticipant {
                id: "host".to_string(),
                name: st.display_name.clone(),
                is_host: true,
            }];
        }

        self.ensure_host_server().await?;
        Ok(self.snapshot().await)
    }

    pub async fn join_room(
        &self,
        server_url: &str,
        room_code: &str,
        display_name: Option<String>,
        guest_sink: tokio::sync::mpsc::UnboundedSender<JamSyncPayload>,
    ) -> Result<JamState, String> {
        self.stop_guest_poll().await;
        let base = server_url.trim().trim_end_matches('/').to_string();
        let code = room_code.trim().to_uppercase();
        if code.is_empty() {
            return Err("Ingresa un código de sala Jam.".to_string());
        }

        let participant_id = format!("guest_{}", crate::db::unix_now_ms());
        let name = {
            let mut st = self.state.lock().await;
            if let Some(n) = display_name.filter(|s| !s.trim().is_empty()) {
                st.display_name = n.trim().to_string();
            }
            st.display_name.clone()
        };

        let resp = self
            .http
            .post(format!("{base}/jam/action"))
            .query(&[("code", code.as_str())])
            .json(&JamActionRequest::Join {
                participant_id: participant_id.clone(),
                name: name.clone(),
            })
            .send()
            .await
            .map_err(|e| format!("No se pudo conectar a la sala Jam ({base}): {e}"))?;

        if !resp.status().is_success() {
            let txt = resp.text().await.unwrap_or_default();
            return Err(format!("Sala Jam rechazó conexión: {txt}"));
        }

        let initial: JamSyncPayload = resp.json().await.map_err(|e| e.to_string())?;
        {
            let mut st = self.state.lock().await;
            st.active = true;
            st.is_host = false;
            st.room_code = Some(code.clone());
            st.connect_url = Some(base.clone());
            st.participants = initial.participants.clone();
        }
        let _ = guest_sink.send(initial);

        let http = self.http.clone();
        let st_arc = self.state.clone();
        let handle = tauri::async_runtime::spawn(async move {
            loop {
                tokio::time::sleep(std::time::Duration::from_millis(900)).await;
                let active = {
                    let st = st_arc.lock().await;
                    st.active && !st.is_host
                };
                if !active {
                    break;
                }
                if let Ok(r) = http
                    .get(format!("{base}/jam/state"))
                    .query(&[("code", code.as_str())])
                    .send()
                    .await
                {
                    if r.status().is_success() {
                        if let Ok(payload) = r.json::<JamSyncPayload>().await {
                            {
                                let mut st = st_arc.lock().await;
                                st.participants = payload.participants.clone();
                            }
                            let _ = guest_sink.send(payload);
                        }
                    }
                }
            }
        });
        let mut abort_guard = self.guest_abort.lock().await;
        *abort_guard = Some(handle);
        Ok(self.snapshot().await)
    }

    pub async fn send_guest_action(&self, action: JamActionRequest) -> Result<(), String> {
        let (url, code) = {
            let st = self.state.lock().await;
            if !st.active || st.is_host {
                return Err("No estás conectado como invitado a una Jam.".to_string());
            }
            (
                st.connect_url.clone().unwrap_or_default(),
                st.room_code.clone().unwrap_or_default(),
            )
        };
        let resp = self
            .http
            .post(format!("{url}/jam/action"))
            .query(&[("code", code.as_str())])
            .json(&action)
            .send()
            .await
            .map_err(|e| e.to_string())?;
        if !resp.status().is_success() {
            return Err(format!("Error enviando acción Jam: {}", resp.status()));
        }
        Ok(())
    }

    pub async fn kick_participant(&self, participant_id: &str) -> Result<JamState, String> {
        let mut st = self.state.lock().await;
        if !st.is_host {
            return Err("Solo el anfitrión puede expulsar participantes.".to_string());
        }
        st.participants
            .retain(|p| p.id != participant_id || p.is_host);
        Ok(st.clone())
    }

    pub async fn leave(&self) -> JamState {
        self.stop_guest_poll().await;
        let mut st = self.state.lock().await;
        st.active = false;
        st.is_host = false;
        st.room_code = None;
        st.connect_url = None;
        st.participants.clear();
        st.clone()
    }

    pub async fn broadcast_host_state(&self, payload: JamSyncPayload) {
        {
            let mut latest = self.latest_payload.lock().await;
            *latest = Some(payload.clone());
        }
        if let Ok(json) = serde_json::to_string(&payload) {
            let _ = self.tx.send(json);
        }
    }

    async fn stop_guest_poll(&self) {
        let mut guard = self.guest_abort.lock().await;
        if let Some(h) = guard.take() {
            h.abort();
        }
    }

    async fn ensure_host_server(&self) -> Result<(), String> {
        let mut started = self.host_server_started.lock().await;
        if *started {
            return Ok(());
        }
        let listener = TcpListener::bind(format!("0.0.0.0:{JAM_PORT}"))
            .await
            .map_err(|e| format!("No se pudo abrir puerto Jam {JAM_PORT}: {e}"))?;
        *started = true;

        let state = self.state.clone();
        let latest = self.latest_payload.clone();
        let sink = self.action_callback.clone();

        tauri::async_runtime::spawn(async move {
            loop {
                let Ok((mut socket, _)) = listener.accept().await else {
                    continue;
                };
                let state = state.clone();
                let latest = latest.clone();
                let sink = sink.clone();
                tauri::async_runtime::spawn(async move {
                    let mut buf = vec![0u8; 32768];
                    let Ok(n) = socket.read(&mut buf).await else {
                        return;
                    };
                    let req = String::from_utf8_lossy(&buf[..n]);
                    let mut lines = req.lines();
                    let first = lines.next().unwrap_or("");
                    let mut parts = first.split_whitespace();
                    let method = parts.next().unwrap_or("");
                    let raw_target = parts.next().unwrap_or("/");
                    let (path, query_str) = raw_target.split_once('?').unwrap_or((raw_target, ""));
                    let qparams: HashMap<String, String> = url::form_urlencoded::parse(query_str.as_bytes())
                        .into_owned()
                        .collect();
                    let req_code = qparams.get("code").cloned().unwrap_or_default();

                    let active_code = {
                        let st = state.lock().await;
                        if st.active && st.is_host {
                            st.room_code.clone()
                        } else {
                            None
                        }
                    };
                    if active_code.as_deref() != Some(req_code.as_str()) {
                        let _ = write_http_json(&mut socket, 404, "{\"error\":\"Sala Jam no activa\"}").await;
                        return;
                    }

                    if method == "GET" && path == "/jam/state" {
                        let payload = latest.lock().await.clone();
                        let body = payload
                            .and_then(|p| serde_json::to_string(&p).ok())
                            .unwrap_or_else(|| "{}".to_string());
                        let _ = write_http_json(&mut socket, 200, &body).await;
                        return;
                    }

                    if method == "POST" && path == "/jam/action" {
                        let body_str = req.split("\r\n\r\n").nth(1).unwrap_or("").trim();
                        if let Ok(action) = serde_json::from_str::<JamActionRequest>(body_str) {
                            match &action {
                                JamActionRequest::Join { participant_id, name } => {
                                    let mut st = state.lock().await;
                                    if !st.participants.iter().any(|p| p.id == *participant_id) {
                                        st.participants.push(JamParticipant {
                                            id: participant_id.clone(),
                                            name: name.clone(),
                                            is_host: false,
                                        });
                                    }
                                    if let Some(ref mut p) = *latest.lock().await {
                                        p.participants = st.participants.clone();
                                    }
                                }
                                JamActionRequest::Leave { participant_id }
                                | JamActionRequest::Kick { participant_id } => {
                                    let mut st = state.lock().await;
                                    st.participants.retain(|p| p.id != *participant_id || p.is_host);
                                }
                                _ => {
                                    if let Some(ref s) = *sink.lock().await {
                                        let _ = s.send(action.clone());
                                    }
                                }
                            }
                            let payload = latest.lock().await.clone();
                            let body = payload
                                .and_then(|p| serde_json::to_string(&p).ok())
                                .unwrap_or_else(|| "{}".to_string());
                            let _ = write_http_json(&mut socket, 200, &body).await;
                        } else {
                            let _ = write_http_json(&mut socket, 400, "{\"error\":\"Acción inválida\"}").await;
                        }
                        return;
                    }

                    let _ = write_http_json(&mut socket, 404, "{\"error\":\"Not found\"}").await;
                });
            }
        });
        Ok(())
    }
}

async fn write_http_json(
    socket: &mut tokio::net::TcpStream,
    status: u16,
    body: &str,
) -> std::io::Result<()> {
    let reason = match status {
        200 => "OK",
        400 => "Bad Request",
        _ => "Not Found",
    };
    let resp = format!(
        "HTTP/1.1 {status} {reason}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    socket.write_all(resp.as_bytes()).await
}

fn generate_room_code() -> String {
    const CHARS: &[u8] = b"ABCDEFGHJKLMNPQRSTUVWXYZ23456789";
    let mut bytes = [0u8; 6];
    let _ = getrandom::getrandom(&mut bytes);
    bytes
        .iter()
        .map(|b| CHARS[(*b as usize) % CHARS.len()] as char)
        .collect()
}

fn local_lan_ip() -> Option<String> {
    let socket = std::net::UdpSocket::bind("0.0.0.0:0").ok()?;
    socket.connect("8.8.8.8:80").ok()?;
    Some(socket.local_addr().ok()?.ip().to_string())
}
