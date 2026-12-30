use crate::models::{JamParticipant, JamState, MetadataProviderId, Track};
use reqwest::Client;
use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::pki_types::{CertificateDer, PrivateKeyDer, ServerName, UnixTime};
use rustls::{ClientConfig, DigitallySignedStruct, ServerConfig, SignatureScheme};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::fmt;
use std::sync::Arc;
use std::time::Duration;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{broadcast, Mutex};
use tokio::task::JoinSet;
use tokio_rustls::{TlsAcceptor, TlsConnector};

const JAM_PORT: u16 = 43892;
const MAX_HTTP_REQ_BYTES: usize = 64 * 1024;
const MAX_HTTP_RESP_BYTES: usize = 512 * 1024;
const MAX_SUGGEST_TRACKS: usize = 50;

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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session_token: Option<String>,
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

#[derive(Debug, Clone)]
struct ParsedJamEndpoint {
    host: String,
    port: u16,
    pin_sha256: [u8; 32],
    canonical_url: String,
}

#[derive(Debug)]
struct PinMismatchError;

impl fmt::Display for PinMismatchError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Certificado TLS de la sala Jam no coincide con el pin esperado")
    }
}

impl std::error::Error for PinMismatchError {}

#[derive(Debug)]
struct PinnedJamCertVerifier {
    expected_sha256: [u8; 32],
    provider: Arc<rustls::crypto::CryptoProvider>,
}

impl ServerCertVerifier for PinnedJamCertVerifier {
    fn verify_server_cert(
        &self,
        end_entity: &CertificateDer<'_>,
        _intermediates: &[CertificateDer<'_>],
        _server_name: &ServerName<'_>,
        _ocsp_response: &[u8],
        _now: UnixTime,
    ) -> Result<ServerCertVerified, rustls::Error> {
        let actual = Sha256::digest(end_entity.as_ref());
        if constant_time_eq(actual.as_slice(), &self.expected_sha256) {
            Ok(ServerCertVerified::assertion())
        } else {
            Err(rustls::Error::InvalidCertificate(
                rustls::CertificateError::Other(rustls::OtherError(Arc::new(PinMismatchError))),
            ))
        }
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls12_signature(
            message,
            cert,
            dss,
            &self.provider.signature_verification_algorithms,
        )
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls13_signature(
            message,
            cert,
            dss,
            &self.provider.signature_verification_algorithms,
        )
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.provider
            .signature_verification_algorithms
            .supported_schemes()
    }
}

#[allow(deprecated)]
fn jam_crypto_provider() -> Arc<rustls::crypto::CryptoProvider> {
    Arc::new(rustls::crypto::ring::default_provider())
}

fn generate_ephemeral_jam_tls(lan_ip: &str) -> Result<(Arc<ServerConfig>, String), String> {
    let mut sans = vec!["localhost".to_string(), "127.0.0.1".to_string()];
    if !lan_ip.is_empty() && !sans.iter().any(|s| s == lan_ip) {
        sans.push(lan_ip.to_string());
    }
    let certified = rcgen::generate_simple_self_signed(sans)
        .map_err(|e| format!("No se pudo generar certificado TLS para Jam: {e}"))?;
    let cert_der_bytes = certified.cert.der().to_vec();
    let pin_digest = Sha256::digest(&cert_der_bytes);
    let pin_hex: String = pin_digest.iter().map(|b| format!("{b:02x}")).collect();

    let cert_der = CertificateDer::from(cert_der_bytes);
    let key_der = PrivateKeyDer::try_from(certified.key_pair.serialize_der())
        .map_err(|e| format!("Clave privada TLS inválida: {e}"))?;

    let provider = jam_crypto_provider();
    let server_cfg = ServerConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .map_err(|e| format!("Error configurando TLS de Jam: {e}"))?
        .with_no_client_auth()
        .with_single_cert(vec![cert_der], key_der)
        .map_err(|e| format!("Error cargando certificado TLS de Jam: {e}"))?;

    Ok((Arc::new(server_cfg), pin_hex))
}

fn decode_sha256_hex(hex: &str) -> Option<[u8; 32]> {
    let clean = hex.trim();
    if clean.len() != 64 || !clean.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let mut out = [0u8; 32];
    for (i, slot) in out.iter_mut().enumerate() {
        *slot = u8::from_str_radix(&clean[i * 2..i * 2 + 2], 16).ok()?;
    }
    Some(out)
}

fn parse_jam_server_url(raw: &str) -> Result<ParsedJamEndpoint, String> {
    let trimmed = raw.trim();
    let parsed = url::Url::parse(trimmed)
        .map_err(|_| "URL de sala Jam inválida. Usa el enlace https://...#pin=... compartido por el anfitrión.".to_string())?;
    if parsed.scheme() != "https" {
        return Err(
            "La sala Jam requiere conexión cifrada (https://...#pin=...). Copia el enlace completo del anfitrión."
                .to_string(),
        );
    }
    let host = parsed
        .host_str()
        .map(|h| h.trim_matches(['[', ']']).to_string())
        .filter(|h| !h.is_empty())
        .ok_or_else(|| "La URL de sala Jam no incluye host.".to_string())?;
    let port = parsed.port().unwrap_or(JAM_PORT);

    let pin_str = parsed
        .fragment()
        .and_then(|frag| {
            frag.split('&').find_map(|pair| {
                let (k, v) = pair.split_once('=')?;
                if k.eq_ignore_ascii_case("pin") {
                    Some(v)
                } else {
                    None
                }
            })
        })
        .ok_or_else(|| {
            "Falta el pin TLS (#pin=...) en el enlace de la sala Jam.".to_string()
        })?;
    let pin_sha256 = decode_sha256_hex(pin_str).ok_or_else(|| {
        "El pin TLS (#pin=...) de la sala Jam es inválido (se esperan 64 caracteres hexadecimales)."
            .to_string()
    })?;
    let pin_lower = pin_str.trim().to_ascii_lowercase();
    let host_fmt = if host.contains(':') {
        format!("[{host}]")
    } else {
        host.clone()
    };
    Ok(ParsedJamEndpoint {
        host,
        port,
        pin_sha256,
        canonical_url: format!("https://{host_fmt}:{port}#pin={pin_lower}"),
    })
}

fn build_pinned_tls_connector(pin_sha256: [u8; 32]) -> Result<TlsConnector, String> {
    let provider = jam_crypto_provider();
    let verifier = Arc::new(PinnedJamCertVerifier {
        expected_sha256: pin_sha256,
        provider: provider.clone(),
    });
    let cfg = ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .map_err(|e| format!("Error TLS cliente Jam: {e}"))?
        .dangerous()
        .with_custom_certificate_verifier(verifier)
        .with_no_client_auth();
    Ok(TlsConnector::from(Arc::new(cfg)))
}

async fn jam_tls_request(
    endpoint: &ParsedJamEndpoint,
    method: &str,
    path_and_query: &str,
    bearer_token: Option<&str>,
    json_body: Option<&str>,
) -> Result<(u16, String), String> {
    let connector = build_pinned_tls_connector(endpoint.pin_sha256)?;
    let server_name = ServerName::try_from(endpoint.host.clone())
        .map_err(|_| format!("Host Jam inválido para TLS: {}", endpoint.host))?;

    let tcp = tokio::time::timeout(
        Duration::from_secs(4),
        TcpStream::connect((endpoint.host.as_str(), endpoint.port)),
    )
    .await
    .map_err(|_| format!("Tiempo de espera agotado conectando a {}:{}", endpoint.host, endpoint.port))?
    .map_err(|e| format!("No se pudo conectar a la sala Jam: {e}"))?;

    let mut tls = tokio::time::timeout(Duration::from_secs(4), connector.connect(server_name, tcp))
        .await
        .map_err(|_| "Tiempo de espera agotado durante el handshake TLS de Jam.".to_string())?
        .map_err(|e| format!("Validación TLS / pin de sala Jam rechazada: {e}"))?;

    let body_bytes = json_body.unwrap_or("").as_bytes();
    let host_header = if endpoint.host.contains(':') {
        format!("[{}]:{}", endpoint.host, endpoint.port)
    } else {
        format!("{}:{}", endpoint.host, endpoint.port)
    };
    let mut req = format!(
        "{method} {path_and_query} HTTP/1.1\r\nHost: {host_header}\r\nConnection: close\r\n"
    );
    if let Some(tok) = bearer_token {
        req.push_str(&format!("Authorization: Bearer {tok}\r\n"));
    }
    if json_body.is_some() {
        req.push_str("Content-Type: application/json\r\n");
        req.push_str(&format!("Content-Length: {}\r\n", body_bytes.len()));
    }
    req.push_str("\r\n");

    tokio::time::timeout(Duration::from_secs(4), async {
        tls.write_all(req.as_bytes()).await?;
        if !body_bytes.is_empty() {
            tls.write_all(body_bytes).await?;
        }
        tls.flush().await
    })
    .await
    .map_err(|_| "Tiempo de espera agotado enviando petición Jam.".to_string())?
    .map_err(|e| format!("Error enviando petición Jam TLS: {e}"))?;

    let raw = tokio::time::timeout(Duration::from_secs(5), async {
        let mut buf = Vec::with_capacity(4096);
        let mut chunk = [0u8; 4096];
        loop {
            let n = tls.read(&mut chunk).await?;
            if n == 0 {
                break;
            }
            if buf.len() + n > MAX_HTTP_RESP_BYTES {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::InvalidData,
                    "Respuesta Jam demasiado grande",
                ));
            }
            buf.extend_from_slice(&chunk[..n]);
        }
        Ok::<Vec<u8>, std::io::Error>(buf)
    })
    .await
    .map_err(|_| "Tiempo de espera agotado leyendo respuesta Jam.".to_string())?
    .map_err(|e| format!("Error leyendo respuesta Jam TLS: {e}"))?;

    let text = String::from_utf8_lossy(&raw);
    let (head, body) = text.split_once("\r\n\r\n").unwrap_or((text.as_ref(), ""));
    let status = head
        .lines()
        .next()
        .and_then(|l| l.split_whitespace().nth(1))
        .and_then(|s| s.parse::<u16>().ok())
        .ok_or_else(|| "Respuesta HTTP inválida desde la sala Jam.".to_string())?;
    Ok((status, body.to_string()))
}

#[derive(Clone)]
pub struct JamCoordinator {
    state: Arc<Mutex<JamState>>,
    latest_payload: Arc<Mutex<Option<JamSyncPayload>>>,
    tx: broadcast::Sender<String>,
    action_callback: Arc<Mutex<Option<tokio::sync::mpsc::UnboundedSender<JamActionRequest>>>>,
    host_server_handle: Arc<Mutex<Option<tauri::async_runtime::JoinHandle<()>>>>,
    guest_abort: Arc<Mutex<Option<tauri::async_runtime::JoinHandle<()>>>>,
    guest_tokens: Arc<Mutex<HashMap<String, String>>>,
    my_guest_token: Arc<Mutex<Option<String>>>,
    my_guest_endpoint: Arc<Mutex<Option<ParsedJamEndpoint>>>,
}

impl JamCoordinator {
    pub fn new(_http: Client) -> Self {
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
            action_callback: Arc::new(Mutex::new(None)),
            host_server_handle: Arc::new(Mutex::new(None)),
            guest_abort: Arc::new(Mutex::new(None)),
            guest_tokens: Arc::new(Mutex::new(HashMap::new())),
            my_guest_token: Arc::new(Mutex::new(None)),
            my_guest_endpoint: Arc::new(Mutex::new(None)),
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
        self.stop_host_server().await;
        self.guest_tokens.lock().await.clear();
        *self.my_guest_token.lock().await = None;
        *self.my_guest_endpoint.lock().await = None;

        let code = generate_room_code()?;
        let ip = local_lan_ip().unwrap_or_else(|| "127.0.0.1".to_string());
        let (tls_config, pin_hex) = generate_ephemeral_jam_tls(&ip)?;
        let connect_url = format!("https://{ip}:{JAM_PORT}#pin={pin_hex}");
        self.ensure_host_server(tls_config).await?;

        let initial_participants = {
            let mut st = self.state.lock().await;
            if let Some(name) = display_name.filter(|s| !s.trim().is_empty()) {
                st.display_name = sanitize_display_text(name.trim(), 48);
            }
            st.active = true;
            st.is_host = true;
            st.room_code = Some(code.clone());
            st.connect_url = Some(connect_url);
            st.participants = vec![JamParticipant {
                id: "host".to_string(),
                name: st.display_name.clone(),
                is_host: true,
            }];
            st.participants.clone()
        };
        *self.latest_payload.lock().await = Some(JamSyncPayload {
            room_code: code,
            participants: initial_participants,
            current_track: None,
            playing: false,
            position_ms: 0,
            server_time_ms: crate::db::unix_now_ms(),
            next_in_queue: vec![],
            session_token: None,
        });

        Ok(self.snapshot().await)
    }

    pub async fn join_room(
        &self,
        server_url: &str,
        room_code: &str,
        display_name: Option<String>,
        guest_sink: tokio::sync::mpsc::UnboundedSender<JamSyncPayload>,
    ) -> Result<JamState, String> {
        let endpoint = parse_jam_server_url(server_url)?;
        let code = room_code.trim().to_uppercase();
        if code.is_empty() {
            return Err("Ingresa un código de sala Jam.".to_string());
        }
        let participant_id = format!("guest_{}", generate_participant_suffix()?);
        let name = {
            let mut st = self.state.lock().await;
            if let Some(n) = display_name.filter(|s| !s.trim().is_empty()) {
                st.display_name = sanitize_display_text(n.trim(), 48);
            }
            st.display_name.clone()
        };

        let join_body = serde_json::to_string(&JamActionRequest::Join {
            participant_id: participant_id.clone(),
            name: name.clone(),
        })
        .map_err(|e| e.to_string())?;
        let path = format!(
            "/jam/action?code={}",
            url::form_urlencoded::byte_serialize(code.as_bytes()).collect::<String>()
        );
        let (status, resp_body) =
            jam_tls_request(&endpoint, "POST", &path, None, Some(&join_body)).await?;

        if !(200..300).contains(&status) {
            return Err(format!("Sala Jam rechazó conexión: {resp_body}"));
        }

        let mut initial: JamSyncPayload =
            serde_json::from_str(&resp_body).map_err(|e| e.to_string())?;
        let token = initial
            .session_token
            .take()
            .filter(|t| !t.trim().is_empty())
            .ok_or_else(|| "La sala Jam no emitió un token de sesión válido.".to_string())?;
        self.stop_guest_poll().await;
        self.stop_host_server().await;
        self.guest_tokens.lock().await.clear();
        *self.latest_payload.lock().await = None;
        *self.my_guest_token.lock().await = Some(token.clone());
        *self.my_guest_endpoint.lock().await = Some(endpoint.clone());

        {
            let mut st = self.state.lock().await;
            st.active = true;
            st.is_host = false;
            st.room_code = Some(code.clone());
            st.connect_url = Some(endpoint.canonical_url.clone());
            st.participants = initial.participants.clone();
        }
        let _ = guest_sink.send(initial);

        let poll_endpoint = endpoint;
        let st_arc = self.state.clone();
        let my_token_arc = self.my_guest_token.clone();
        let my_endpoint_arc = self.my_guest_endpoint.clone();
        let state_path = format!(
            "/jam/state?code={}",
            url::form_urlencoded::byte_serialize(code.as_bytes()).collect::<String>()
        );
        let handle = tauri::async_runtime::spawn(async move {
            loop {
                tokio::time::sleep(Duration::from_millis(900)).await;
                let active = {
                    let st = st_arc.lock().await;
                    st.active && !st.is_host
                };
                if !active {
                    break;
                }
                if let Ok((status, body)) = jam_tls_request(
                    &poll_endpoint,
                    "GET",
                    &state_path,
                    Some(&token),
                    None,
                )
                .await
                {
                    if status == 401 || status == 403 {
                        let mut st = st_arc.lock().await;
                        st.active = false;
                        st.is_host = false;
                        st.room_code = None;
                        st.connect_url = None;
                        st.participants.clear();
                        *my_token_arc.lock().await = None;
                        *my_endpoint_arc.lock().await = None;
                        break;
                    }
                    if (200..300).contains(&status) {
                        if let Ok(payload) = serde_json::from_str::<JamSyncPayload>(&body) {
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
        let code = {
            let st = self.state.lock().await;
            if !st.active || st.is_host {
                return Err("No estás conectado como invitado a una Jam.".to_string());
            }
            st.room_code.clone().unwrap_or_default()
        };
        let endpoint = self
            .my_guest_endpoint
            .lock()
            .await
            .clone()
            .ok_or_else(|| "Sesión Jam sin endpoint TLS fijado.".to_string())?;
        let token = self
            .my_guest_token
            .lock()
            .await
            .clone()
            .ok_or_else(|| "Sesión Jam sin token de autenticación.".to_string())?;
        let body = serde_json::to_string(&action).map_err(|e| e.to_string())?;
        let path = format!(
            "/jam/action?code={}",
            url::form_urlencoded::byte_serialize(code.as_bytes()).collect::<String>()
        );
        let (status, _) =
            jam_tls_request(&endpoint, "POST", &path, Some(&token), Some(&body)).await?;
        if !(200..300).contains(&status) {
            return Err(format!("Error enviando acción Jam: HTTP {status}"));
        }
        Ok(())
    }

    pub async fn kick_participant(&self, participant_id: &str) -> Result<JamState, String> {
        let snap = {
            let mut st = self.state.lock().await;
            if !st.is_host {
                return Err("Solo el anfitrión puede expulsar participantes.".to_string());
            }
            st.participants
                .retain(|p| p.id != participant_id || p.is_host);
            st.clone()
        };
        {
            let mut tokens = self.guest_tokens.lock().await;
            tokens.retain(|_, pid| pid != participant_id);
        }
        if let Some(ref mut p) = *self.latest_payload.lock().await {
            p.participants = snap.participants.clone();
        }
        Ok(snap)
    }

    pub async fn leave(&self) -> JamState {
        self.stop_guest_poll().await;
        self.stop_host_server().await;
        self.guest_tokens.lock().await.clear();
        *self.my_guest_token.lock().await = None;
        *self.my_guest_endpoint.lock().await = None;
        *self.latest_payload.lock().await = None;
        let mut st = self.state.lock().await;
        st.active = false;
        st.is_host = false;
        st.room_code = None;
        st.connect_url = None;
        st.participants.clear();
        st.clone()
    }

    pub async fn broadcast_host_state(&self, mut payload: JamSyncPayload) {
        payload.session_token = None;
        payload.current_track = payload.current_track.and_then(sanitize_jam_track);
        payload.next_in_queue = payload
            .next_in_queue
            .into_iter()
            .filter_map(|mut item| {
                item.track = sanitize_jam_track(item.track)?;
                Some(item)
            })
            .collect();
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
            let _ = h.await;
        }
    }

    async fn stop_host_server(&self) {
        let mut guard = self.host_server_handle.lock().await;
        if let Some(h) = guard.take() {
            h.abort();
            let _ = h.await;
        }
    }

    async fn ensure_host_server(&self, tls_config: Arc<ServerConfig>) -> Result<(), String> {
        let mut handle_guard = self.host_server_handle.lock().await;
        if handle_guard.is_some() {
            return Ok(());
        }
        let listener = TcpListener::bind(format!("0.0.0.0:{JAM_PORT}"))
            .await
            .map_err(|e| format!("No se pudo abrir puerto Jam {JAM_PORT}: {e}"))?;

        let tls_acceptor = TlsAcceptor::from(tls_config);
        let state = self.state.clone();
        let latest = self.latest_payload.clone();
        let sink = self.action_callback.clone();
        let guest_tokens = self.guest_tokens.clone();

        let handle = tauri::async_runtime::spawn(async move {
            let mut connections = JoinSet::new();
            loop {
                let accepted = tokio::select! {
                    result = listener.accept() => result,
                    _ = connections.join_next(), if !connections.is_empty() => continue,
                };
                let Ok((tcp_socket, _)) = accepted else {
                    tokio::time::sleep(Duration::from_millis(50)).await;
                    continue;
                };
                let acceptor = tls_acceptor.clone();
                let state = state.clone();
                let latest = latest.clone();
                let sink = sink.clone();
                let guest_tokens = guest_tokens.clone();
                connections.spawn(async move {
                    let Ok(Ok(mut socket)) =
                        tokio::time::timeout(Duration::from_secs(5), acceptor.accept(tcp_socket))
                            .await
                    else {
                        return;
                    };
                    let Some(raw_bytes) = read_http_request_with_limit(&mut socket).await else {
                        return;
                    };
                    let req = String::from_utf8_lossy(&raw_bytes);
                    let (head, body_str) = req.split_once("\r\n\r\n").unwrap_or((req.as_ref(), ""));
                    let mut lines = head.lines();
                    let first = lines.next().unwrap_or("");
                    let mut parts = first.split_whitespace();
                    let method = parts.next().unwrap_or("");
                    let raw_target = parts.next().unwrap_or("/");
                    let (path, query_str) = raw_target.split_once('?').unwrap_or((raw_target, ""));
                    let qparams: HashMap<String, String> =
                        url::form_urlencoded::parse(query_str.as_bytes())
                            .into_owned()
                            .collect();
                    let req_code = qparams.get("code").cloned().unwrap_or_default();

                    let bearer_token = extract_bearer_token(lines);

                    let active_code = {
                        let st = state.lock().await;
                        if st.active && st.is_host {
                            st.room_code.clone()
                        } else {
                            None
                        }
                    };
                    let Some(expected_code) = active_code else {
                        let _ = write_http_json(
                            &mut socket,
                            404,
                            "{\"error\":\"Sala Jam no activa\"}",
                        )
                        .await;
                        return;
                    };
                    if !constant_time_eq(expected_code.as_bytes(), req_code.as_bytes()) {
                        let _ = write_http_json(
                            &mut socket,
                            404,
                            "{\"error\":\"Sala Jam no activa\"}",
                        )
                        .await;
                        return;
                    }

                    if method == "GET" && path == "/jam/state" {
                        let authed = match bearer_token.as_deref() {
                            Some(tok) => guest_tokens.lock().await.contains_key(tok),
                            None => false,
                        };
                        if !authed {
                            let _ = write_http_json(
                                &mut socket,
                                401,
                                "{\"error\":\"Token de sesión requerido o expirado\"}",
                            )
                            .await;
                            return;
                        }
                        let payload = latest.lock().await.clone();
                        let body = payload
                            .and_then(|p| serde_json::to_string(&p).ok())
                            .unwrap_or_else(|| "{}".to_string());
                        let _ = write_http_json(&mut socket, 200, &body).await;
                        return;
                    }

                    if method == "POST" && path == "/jam/action" {
                        let body_trimmed = body_str.trim();
                        if let Ok(action) = serde_json::from_str::<JamActionRequest>(body_trimmed) {
                            let mut issued_token: Option<String> = None;
                            match action {
                                JamActionRequest::Kick { .. } => {
                                    let _ = write_http_json(
                                        &mut socket,
                                        403,
                                        "{\"error\":\"Solo el anfitrión puede expulsar participantes\"}",
                                    )
                                    .await;
                                    return;
                                }
                                JamActionRequest::Join {
                                    participant_id,
                                    name,
                                } => {
                                    let clean_id = sanitize_display_text(&participant_id, 64);
                                    if clean_id.is_empty() || clean_id == "host" {
                                        let _ = write_http_json(
                                            &mut socket,
                                            400,
                                            "{\"error\":\"ID de participante inválido\"}",
                                        )
                                        .await;
                                        return;
                                    }
                                    let clean_name = {
                                        let n = sanitize_display_text(&name, 48);
                                        if n.is_empty() {
                                            "Invitado".to_string()
                                        } else {
                                            n
                                        }
                                    };
                                    let token = match generate_session_token() {
                                        Ok(t) => t,
                                        Err(_) => {
                                            let _ = write_http_json(
                                                &mut socket,
                                                500,
                                                "{\"error\":\"No se pudo generar token de sesión\"}",
                                            )
                                            .await;
                                            return;
                                        }
                                    };
                                    {
                                        let mut tokens = guest_tokens.lock().await;
                                        if tokens.values().any(|pid| pid == &clean_id) {
                                            let caller_owns = bearer_token
                                                .as_deref()
                                                .and_then(|bt| tokens.get(bt))
                                                .map(|pid| pid == &clean_id)
                                                .unwrap_or(false);
                                            if !caller_owns {
                                                let _ = write_http_json(
                                                    &mut socket,
                                                    409,
                                                    "{\"error\":\"ID de participante ya en uso\"}",
                                                )
                                                .await;
                                                return;
                                            }
                                            tokens.retain(|_, pid| pid != &clean_id);
                                        }
                                        tokens.insert(token.clone(), clean_id.clone());
                                    }
                                    {
                                        let mut st = state.lock().await;
                                        if !st.participants.iter().any(|p| p.id == clean_id) {
                                            st.participants.push(JamParticipant {
                                                id: clean_id,
                                                name: clean_name,
                                                is_host: false,
                                            });
                                        }
                                        if let Some(ref mut p) = *latest.lock().await {
                                            p.participants = st.participants.clone();
                                        }
                                    }
                                    issued_token = Some(token);
                                }
                                other => {
                                    let Some(tok) = bearer_token.as_deref() else {
                                        let _ = write_http_json(
                                            &mut socket,
                                            401,
                                            "{\"error\":\"Token de sesión requerido\"}",
                                        )
                                        .await;
                                        return;
                                    };
                                    let authed_pid = guest_tokens.lock().await.get(tok).cloned();
                                    let Some(pid) = authed_pid else {
                                        let _ = write_http_json(
                                            &mut socket,
                                            401,
                                            "{\"error\":\"Token de sesión inválido o revocado\"}",
                                        )
                                        .await;
                                        return;
                                    };

                                    match other {
                                        JamActionRequest::Leave { .. } => {
                                            guest_tokens.lock().await.remove(tok);
                                            let mut st = state.lock().await;
                                            st.participants.retain(|p| p.id != pid || p.is_host);
                                            if let Some(ref mut p) = *latest.lock().await {
                                                p.participants = st.participants.clone();
                                            }
                                        }
                                        JamActionRequest::Suggest {
                                            tracks,
                                            added_by: _,
                                        } => {
                                            let clean_tracks: Vec<Track> = tracks
                                                .into_iter()
                                                .take(MAX_SUGGEST_TRACKS)
                                                .filter_map(sanitize_jam_track)
                                                .collect();
                                            if !clean_tracks.is_empty() {
                                                let clean_added = {
                                                    let st = state.lock().await;
                                                    st.participants
                                                        .iter()
                                                        .find(|p| p.id == pid)
                                                        .map(|p| sanitize_display_text(&p.name, 48))
                                                        .filter(|s| !s.is_empty())
                                                        .unwrap_or_else(|| "Invitado".to_string())
                                                };
                                                if let Some(ref s) = *sink.lock().await {
                                                    let _ = s.send(JamActionRequest::Suggest {
                                                        tracks: clean_tracks,
                                                        added_by: clean_added,
                                                    });
                                                }
                                            }
                                        }
                                        JamActionRequest::SetPlaying { playing } => {
                                            if let Some(ref s) = *sink.lock().await {
                                                let _ = s.send(JamActionRequest::SetPlaying {
                                                    playing,
                                                });
                                            }
                                        }
                                        JamActionRequest::SkipNext => {
                                            if let Some(ref s) = *sink.lock().await {
                                                let _ = s.send(JamActionRequest::SkipNext);
                                            }
                                        }
                                        JamActionRequest::SkipPrevious => {
                                            if let Some(ref s) = *sink.lock().await {
                                                let _ = s.send(JamActionRequest::SkipPrevious);
                                            }
                                        }
                                        JamActionRequest::SeekTo { position_ms } => {
                                            if let Some(ref s) = *sink.lock().await {
                                                let _ = s.send(JamActionRequest::SeekTo {
                                                    position_ms,
                                                });
                                            }
                                        }
                                        JamActionRequest::Join { .. }
                                        | JamActionRequest::Kick { .. } => {}
                                    }
                                }
                            }
                            let mut payload = latest.lock().await.clone();
                            if let (Some(ref mut p), Some(tok)) = (&mut payload, issued_token) {
                                p.session_token = Some(tok);
                            }
                            let body = payload
                                .and_then(|p| serde_json::to_string(&p).ok())
                                .unwrap_or_else(|| "{}".to_string());
                            let _ = write_http_json(&mut socket, 200, &body).await;
                        } else {
                            let _ = write_http_json(
                                &mut socket,
                                400,
                                "{\"error\":\"Acción inválida\"}",
                            )
                            .await;
                        }
                        return;
                    }

                    let _ = write_http_json(&mut socket, 404, "{\"error\":\"Not found\"}").await;
                });
            }
        });
        *handle_guard = Some(handle);
        Ok(())
    }
}

async fn write_http_json<S: AsyncWrite + Unpin>(
    socket: &mut S,
    status: u16,
    body: &str,
) -> std::io::Result<()> {
    let reason = match status {
        200 => "OK",
        400 => "Bad Request",
        401 => "Unauthorized",
        403 => "Forbidden",
        409 => "Conflict",
        500 => "Internal Server Error",
        _ => "Not Found",
    };
    let resp = format!(
        "HTTP/1.1 {status} {reason}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    socket.write_all(resp.as_bytes()).await?;
    socket.flush().await?;
    socket.shutdown().await
}

async fn read_http_request_with_limit<S: AsyncRead + Unpin>(socket: &mut S) -> Option<Vec<u8>> {
    let mut buf = Vec::with_capacity(4096);
    let mut chunk = [0u8; 4096];
    let mut expected_total: Option<usize> = None;

    let res = tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            let n = socket.read(&mut chunk).await.ok()?;
            if n == 0 {
                break;
            }
            if buf.len() + n > MAX_HTTP_REQ_BYTES {
                return None;
            }
            buf.extend_from_slice(&chunk[..n]);
            if expected_total.is_none() {
                if let Some(hdr_end) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                    let head_str = String::from_utf8_lossy(&buf[..hdr_end]);
                    let content_len = head_str
                        .lines()
                        .find_map(|l| {
                            let (k, v) = l.split_once(':')?;
                            if k.trim().eq_ignore_ascii_case("content-length") {
                                v.trim().parse::<usize>().ok()
                            } else {
                                None
                            }
                        })
                        .unwrap_or(0);
                    if content_len > MAX_HTTP_REQ_BYTES {
                        return None;
                    }
                    let total = hdr_end.checked_add(4)?.checked_add(content_len)?;
                    if total > MAX_HTTP_REQ_BYTES {
                        return None;
                    }
                    expected_total = Some(total);
                }
            }
            if let Some(total) = expected_total {
                if buf.len() >= total {
                    break;
                }
            }
        }
        Some(buf)
    })
    .await;

    res.ok().flatten()
}

fn extract_bearer_token<'a>(headers: impl Iterator<Item = &'a str>) -> Option<String> {
    for line in headers {
        if let Some((name, value)) = line.split_once(':') {
            if name.trim().eq_ignore_ascii_case("authorization") {
                let v = value.trim();
                if let Some(rest) = v
                    .strip_prefix("Bearer ")
                    .or_else(|| v.strip_prefix("bearer "))
                {
                    let tok = rest.trim();
                    if !tok.is_empty() {
                        return Some(tok.to_string());
                    }
                }
            }
        }
    }
    None
}

pub fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff: u8 = 0;
    for (&x, &y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

fn sanitize_display_text(input: &str, max_chars: usize) -> String {
    input
        .chars()
        .filter(|c| !c.is_control())
        .take(max_chars)
        .collect::<String>()
        .trim()
        .to_string()
}

fn sanitize_https_url(raw: Option<String>) -> Option<String> {
    let u = raw?.trim().to_string();
    if u.len() <= 512 && u.starts_with("https://") && !u.chars().any(|c| c.is_control()) {
        Some(u)
    } else {
        None
    }
}

fn sanitize_yt_id(raw: Option<String>) -> Option<String> {
    let s = raw?.trim().to_string();
    if (6..=24).contains(&s.len())
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
    {
        Some(s)
    } else {
        None
    }
}

pub fn sanitize_jam_track(mut track: Track) -> Option<Track> {
    if track.provider == MetadataProviderId::Local {
        return None;
    }
    track.id = sanitize_display_text(&track.id, 128);
    track.title = sanitize_display_text(&track.title, 200);
    if track.id.is_empty() || track.title.is_empty() {
        return None;
    }
    track.local_path = None;
    track.local_folder = None;
    track.yt_video_id = sanitize_yt_id(track.yt_video_id);
    track.cover_url = sanitize_https_url(track.cover_url);
    track.external_uri = sanitize_https_url(track.external_uri);
    track.artists.truncate(10);
    for a in &mut track.artists {
        a.id = sanitize_display_text(&a.id, 128);
        a.name = sanitize_display_text(&a.name, 120);
    }
    if let Some(ref mut alb) = track.album {
        alb.id = sanitize_display_text(&alb.id, 128);
        alb.name = sanitize_display_text(&alb.name, 160);
        alb.cover_url = sanitize_https_url(alb.cover_url.take());
    }
    Some(track)
}

fn generate_session_token() -> Result<String, String> {
    let mut bytes = [0u8; 16];
    getrandom::getrandom(&mut bytes)
        .map_err(|e| format!("No se pudo generar token de sesión: {e}"))?;
    Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}

fn generate_participant_suffix() -> Result<String, String> {
    let mut bytes = [0u8; 8];
    getrandom::getrandom(&mut bytes).map_err(|e| format!("No se pudo crear el ID de Jam: {e}"))?;
    Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}

fn generate_room_code() -> Result<String, String> {
    const CHARS: &[u8] = b"ABCDEFGHJKLMNPQRSTUVWXYZ23456789";
    let mut bytes = [0u8; 6];
    getrandom::getrandom(&mut bytes)
        .map_err(|e| format!("No se pudo generar código de sala: {e}"))?;
    Ok(bytes
        .iter()
        .map(|b| CHARS[(*b as usize) % CHARS.len()] as char)
        .collect())
}

fn local_lan_ip() -> Option<String> {
    let socket = std::net::UdpSocket::bind("0.0.0.0:0").ok()?;
    socket.connect("8.8.8.8:80").ok()?;
    Some(socket.local_addr().ok()?.ip().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{AlbumRef, ArtistRef};

    fn sample_track(provider: MetadataProviderId) -> Track {
        Track {
            id: "trk_123".to_string(),
            provider,
            title: "Canción de prueba\n\x00".to_string(),
            artists: vec![ArtistRef {
                id: "art_1".to_string(),
                name: "Artista".to_string(),
            }],
            album: Some(AlbumRef {
                id: "alb_1".to_string(),
                name: "Álbum".to_string(),
                cover_url: None,
            }),
            duration_ms: 180_000,
            cover_url: Some("https://i.scdn.co/image/abc".to_string()),
            isrc: None,
            explicit: false,
            external_uri: Some("javascript:alert(1)".to_string()),
            local_path: Some("/etc/passwd".to_string()),
            local_folder: None,
            yt_video_id: Some("dQw4w9WgXcQ".to_string()),
        }
    }

    #[test]
    fn sanitize_jam_track_strips_local_path_and_invalid_urls() {
        let clean = sanitize_jam_track(sample_track(MetadataProviderId::Spotify)).expect("valid");
        assert!(clean.local_path.is_none());
        assert_eq!(clean.title, "Canción de prueba");
        assert_eq!(
            clean.cover_url.as_deref(),
            Some("https://i.scdn.co/image/abc")
        );
        assert!(clean.external_uri.is_none());
        assert_eq!(clean.yt_video_id.as_deref(), Some("dQw4w9WgXcQ"));

        let mut bad_vid = sample_track(MetadataProviderId::Ytmusic);
        bad_vid.yt_video_id = Some("../../sh".to_string());
        let cleaned_bad = sanitize_jam_track(bad_vid).expect("valid track");
        assert!(cleaned_bad.yt_video_id.is_none());

        assert!(sanitize_jam_track(sample_track(MetadataProviderId::Local)).is_none());
    }

    #[test]
    fn parse_jam_server_url_enforces_https_and_valid_sha256_pin() {
        let pin = "a".repeat(64);
        let parsed = parse_jam_server_url(&format!("https://192.168.1.20:43892#pin={pin}"))
            .expect("valid pinned https url");
        assert_eq!(parsed.host, "192.168.1.20");
        assert_eq!(parsed.port, 43892);
        assert_eq!(parsed.pin_sha256, [0xAA; 32]);

        assert!(parse_jam_server_url(&format!("http://192.168.1.20:43892#pin={pin}")).is_err());
        assert!(parse_jam_server_url("https://192.168.1.20:43892").is_err());
        assert!(parse_jam_server_url("https://192.168.1.20:43892#pin=nothex").is_err());
    }

    #[test]
    fn constant_time_eq_and_bearer_extraction_work() {
        assert!(constant_time_eq(b"ABC123", b"ABC123"));
        assert!(!constant_time_eq(b"ABC123", b"ABC124"));
        assert!(!constant_time_eq(b"ABC", b"ABCD"));

        let headers = ["Host: 127.0.0.1:43892", "Authorization: Bearer tok_999"];
        assert_eq!(
            extract_bearer_token(headers.into_iter()).as_deref(),
            Some("tok_999")
        );
        assert!(extract_bearer_token(["Authorization: Basic abc"].into_iter()).is_none());
    }

    #[test]
    fn kick_action_deserializes_for_rejection_check() {
        let req: JamActionRequest =
            serde_json::from_str(r#"{"type":"kick","participant_id":"guest_1"}"#)
                .expect("deserialize kick");
        assert!(matches!(req, JamActionRequest::Kick { .. }));
    }

    #[test]
    fn participant_suffix_is_16_hex_chars_and_unique() {
        let a = generate_participant_suffix().expect("random participant ID");
        let b = generate_participant_suffix().expect("random participant ID");
        assert_eq!(a.len(), 16);
        assert_eq!(b.len(), 16);
        assert!(a.chars().all(|c| c.is_ascii_hexdigit()));
        assert_ne!(a, b);
    }

    #[tokio::test]
    async fn host_tls_server_pins_cert_joins_rejects_bad_pin_and_releases_port_on_leave() {
        let http = Client::builder()
            .no_proxy()
            .timeout(Duration::from_secs(3))
            .build()
            .expect("http client");

        let host = JamCoordinator::new(http.clone());
        let host_state = host
            .start_host(Some("Host Test".to_string()))
            .await
            .expect("start_host");
        assert!(host_state.active);
        assert!(host_state.is_host);
        let code = host_state.room_code.clone().expect("room code");
        assert_eq!(code.len(), 6);
        let connect_url = host_state.connect_url.clone().expect("connect_url");
        assert!(connect_url.starts_with("https://"));
        let pin_part = connect_url.split_once("#pin=").expect("pin fragment").1;
        assert_eq!(pin_part.len(), 64);

        let local_pinned_url = format!("https://127.0.0.1:{JAM_PORT}#pin={pin_part}");

        // Cleartext http:// must be rejected
        let guest_plain = JamCoordinator::new(http.clone());
        let (tx_plain, _rx_plain) = tokio::sync::mpsc::unbounded_channel();
        assert!(guest_plain
            .join_room(
                &format!("http://127.0.0.1:{JAM_PORT}#pin={pin_part}"),
                &code,
                None,
                tx_plain
            )
            .await
            .is_err());

        // Tampered TLS pin (MITM simulation) must be rejected during TLS handshake
        let wrong_pin = "0".repeat(64);
        let guest_mitm = JamCoordinator::new(http.clone());
        let (tx_mitm, _rx_mitm) = tokio::sync::mpsc::unbounded_channel();
        let mitm_res = guest_mitm
            .join_room(
                &format!("https://127.0.0.1:{JAM_PORT}#pin={wrong_pin}"),
                &code,
                Some("MITM".to_string()),
                tx_mitm,
            )
            .await;
        assert!(mitm_res.is_err(), "wrong TLS pin must be rejected");

        // A failed attempt to join another room must leave the current server running.
        let (tx_failed, _rx_failed) = tokio::sync::mpsc::unbounded_channel();
        let failed = host
            .join_room(&local_pinned_url, "INVALID", None, tx_failed)
            .await;
        assert!(failed.is_err());
        assert!(host.snapshot().await.is_host);

        // Wrong room code must be rejected
        let guest_bad = JamCoordinator::new(http.clone());
        let (tx_bad, _rx_bad) = tokio::sync::mpsc::unbounded_channel();
        let bad_res = guest_bad
            .join_room(
                &local_pinned_url,
                "WRONG1",
                Some("Intruder".to_string()),
                tx_bad,
            )
            .await;
        assert!(bad_res.is_err(), "wrong room code must be rejected");

        // Two legitimate guests join over real localhost TLS with pinned cert
        let guest1 = JamCoordinator::new(http.clone());
        let (tx1, _rx1) = tokio::sync::mpsc::unbounded_channel();
        let g1_state = guest1
            .join_room(&local_pinned_url, &code, Some("Guest Uno".to_string()), tx1)
            .await
            .expect("guest1 join");
        assert!(g1_state.active);
        assert!(!g1_state.is_host);

        let guest2 = JamCoordinator::new(http.clone());
        let (tx2, _rx2) = tokio::sync::mpsc::unbounded_channel();
        let g2_state = guest2
            .join_room(&local_pinned_url, &code, Some("Guest Dos".to_string()), tx2)
            .await
            .expect("guest2 join");
        assert!(g2_state.active);

        let snap = host.snapshot().await;
        assert_eq!(snap.participants.len(), 3, "host + 2 guests expected");
        let guest_ids: Vec<&str> = snap
            .participants
            .iter()
            .filter(|p| !p.is_host)
            .map(|p| p.id.as_str())
            .collect();
        assert_eq!(guest_ids.len(), 2);
        assert_ne!(guest_ids[0], guest_ids[1], "guest IDs must never collide");
        assert!(guest_ids
            .iter()
            .all(|id| id.starts_with("guest_") && id.len() == 22));

        // Unauthenticated re-Join with victim's participant_id must return 409 and preserve victim token
        let parsed_ep = parse_jam_server_url(&local_pinned_url).expect("parse ep");
        let hijack_body = serde_json::to_string(&JamActionRequest::Join {
            participant_id: guest_ids[0].to_string(),
            name: "Hijacker".to_string(),
        })
        .unwrap();
        let (hijack_status, _) = jam_tls_request(
            &parsed_ep,
            "POST",
            &format!("/jam/action?code={code}"),
            None,
            Some(&hijack_body),
        )
        .await
        .expect("hijack request");
        assert_eq!(hijack_status, 409);

        // broadcast_host_state must strip local_path/local_folder and Local tracks
        let mut dl_track = sample_track(MetadataProviderId::Spotify);
        dl_track.local_path = Some("/home/secret/song.m4a".to_string());
        dl_track.local_folder = Some("SecretFolder".to_string());
        host.broadcast_host_state(JamSyncPayload {
            room_code: code.clone(),
            participants: snap.participants.clone(),
            current_track: Some(dl_track),
            playing: true,
            position_ms: 0,
            server_time_ms: 1,
            next_in_queue: vec![crate::models::QueueItem {
                uid: "u1".to_string(),
                track: sample_track(MetadataProviderId::Local),
                queued_by: Some("Host".to_string()),
                is_smart_rec: false,
            }],
            session_token: None,
        })
        .await;
        let synced = host.latest_payload.lock().await.clone().expect("payload");
        let ct = synced.current_track.expect("sanitized track");
        assert!(ct.local_path.is_none());
        assert!(ct.local_folder.is_none());
        assert!(synced.next_in_queue.is_empty());

        // Clean up guests and host: stop_host_server must release port 43892
        let _ = guest1.leave().await;
        let _ = guest2.leave().await;
        let left = host.leave().await;
        assert!(!left.active);

        // Verify port 43892 is released and a new host can bind immediately with a fresh cert pin
        let host2 = JamCoordinator::new(http.clone());
        let host2_state = host2
            .start_host(Some("Host Rebind".to_string()))
            .await
            .expect("rebind on 43892 after leave");
        assert!(host2_state.active);
        assert_ne!(host2_state.connect_url, Some(connect_url));
        let _ = host2.leave().await;
    }
}
