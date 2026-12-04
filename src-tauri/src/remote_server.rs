use crate::app_launcher::AppLauncher;
use crate::audio::{self, AudioStatus};
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{Query, State};
use axum::response::{Html, IntoResponse};
use axum::routing::get;
use axum::Router;
use futures_util::{SinkExt, StreamExt};
use qrcode::render::svg;
use qrcode::{EcLevel, QrCode};
use rand::Rng;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::net::{IpAddr, SocketAddr, TcpListener as StdTcpListener, UdpSocket};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::thread::{self, JoinHandle};
use tauri::{AppHandle, Emitter};
use tokio::sync::{broadcast, watch};

pub const DEFAULT_REMOTE_PORT: u16 = 8765;
pub const REMOTE_CLIENTS_CHANGED_EVENT: &str = "remote-clients-changed";
pub const REMOTE_COMMAND_EVENT: &str = "remote-command";
pub const AUDIO_STATE_CHANGED_EVENT: &str = "audio-state-changed";

const TOKEN_ALPHABET: &[u8] = b"ABCDEFGHJKLMNPQRSTUVWXYZ23456789";
const TOKEN_LENGTH: usize = 6;
const REMOTE_UI_HTML: &str = include_str!("remote_ui.html");

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RemoteServerInfo {
    pub url: String,
    pub qr_svg: String,
    pub ip: String,
    pub port: u16,
    pub token: String,
    pub connected_count: usize,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteClientsChangedPayload {
    pub connected_count: usize,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteCommandPayload {
    pub action: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RemoteStateSnapshot {
    pub active_app: Option<String>,
    pub volume: u8,
    pub muted: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct RemoteStateMessage {
    #[serde(rename = "type")]
    msg_type: &'static str,
    active_app: Option<String>,
    volume: u8,
    muted: bool,
    connected_count: usize,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum ClientMessage {
    Nav {
        key: String,
    },
    Volume {
        delta: i32,
    },
    MuteToggle,
    Launch {
        #[serde(rename = "appId")]
        app_id: String,
    },
}

#[derive(Debug, Deserialize)]
struct WsQuery {
    #[serde(default)]
    t: String,
}

#[derive(Debug, Clone)]
enum ServerBroadcast {
    State(String),
    TokenRevoked(u64),
    Shutdown,
}

/// Bridge connecting the embedded LAN Remote Server to the host application (Tauri in production,
/// mock implementation in unit/integration tests).
pub trait RemoteBridge: Send + Sync + 'static {
    fn snapshot(&self) -> RemoteStateSnapshot;
    fn on_clients_changed(&self, connected_count: usize);
    fn on_nav(&self, key: &str);
    fn on_volume(&self, delta: i32);
    fn on_mute_toggle(&self);
    fn on_launch(&self, app_id: &str);
}

pub struct TauriRemoteBridge {
    app_handle: AppHandle,
    launcher: AppLauncher,
    last_audio: Mutex<(u8, bool)>,
}

impl TauriRemoteBridge {
    pub fn new(app_handle: AppHandle, launcher: AppLauncher) -> Self {
        let initial = audio::get_audio_status()
            .map(|s| (s.volume, s.muted))
            .unwrap_or((70, false));
        Self {
            app_handle,
            launcher,
            last_audio: Mutex::new(initial),
        }
    }

    fn emit_audio_status(&self, status: &AudioStatus) {
        if let Ok(mut guard) = self.last_audio.lock() {
            *guard = (status.volume, status.muted);
        }
        let _ = self.app_handle.emit(AUDIO_STATE_CHANGED_EVENT, status);
    }
}

impl RemoteBridge for TauriRemoteBridge {
    fn snapshot(&self) -> RemoteStateSnapshot {
        let active_app = self.launcher.active_app_id();
        let (volume, muted) = match audio::get_audio_status() {
            Ok(status) => {
                if let Ok(mut guard) = self.last_audio.lock() {
                    *guard = (status.volume, status.muted);
                }
                (status.volume, status.muted)
            }
            Err(_) => self.last_audio.lock().map(|g| *g).unwrap_or((70, false)),
        };

        RemoteStateSnapshot {
            active_app,
            volume,
            muted,
        }
    }

    fn on_clients_changed(&self, connected_count: usize) {
        let _ = self.app_handle.emit(
            REMOTE_CLIENTS_CHANGED_EVENT,
            RemoteClientsChangedPayload { connected_count },
        );
    }

    fn on_nav(&self, key: &str) {
        if !is_valid_nav_key(key) {
            return;
        }

        if self.launcher.active_app_id().is_some() {
            if key == "home" {
                let _ = self.launcher.close_active_app(&self.app_handle);
            } else {
                send_os_keystroke(key);
            }
        } else {
            let _ = self.app_handle.emit(
                REMOTE_COMMAND_EVENT,
                RemoteCommandPayload {
                    action: key.to_string(),
                },
            );
        }
    }

    fn on_volume(&self, delta: i32) {
        let clamped_delta = delta.clamp(-25, 25);
        let current_vol = match audio::get_audio_status() {
            Ok(status) => status.volume,
            Err(_) => self.last_audio.lock().map(|g| g.0).unwrap_or(70),
        };
        let next_vol = (i32::from(current_vol) + clamped_delta).clamp(0, 100) as u8;

        if audio::set_volume(next_vol).is_ok() {
            if let Ok(updated) = audio::get_audio_status() {
                self.emit_audio_status(&updated);
            } else {
                let fallback = AudioStatus {
                    volume: next_vol,
                    muted: false,
                    sinks: Vec::new(),
                };
                self.emit_audio_status(&fallback);
            }
        }
    }

    fn on_mute_toggle(&self) {
        let current_muted = match audio::get_audio_status() {
            Ok(status) => status.muted,
            Err(_) => self.last_audio.lock().map(|g| g.1).unwrap_or(false),
        };
        let next_muted = !current_muted;

        if audio::set_mute(next_muted).is_ok() {
            if let Ok(updated) = audio::get_audio_status() {
                self.emit_audio_status(&updated);
            } else {
                let current_vol = self.last_audio.lock().map(|g| g.0).unwrap_or(70);
                let fallback = AudioStatus {
                    volume: current_vol,
                    muted: next_muted,
                    sinks: Vec::new(),
                };
                self.emit_audio_status(&fallback);
            }
        }
    }

    fn on_launch(&self, app_id: &str) {
        if app_id != "youtube" && app_id != "netflix" {
            return;
        }
        let _ = self.launcher.launch_app(&self.app_handle, app_id);
    }
}

struct TokenState {
    token: String,
    epoch: u64,
}

struct SharedState {
    ip: String,
    port: u16,
    token_state: RwLock<TokenState>,
    clients: Mutex<HashMap<u64, u64>>,
    next_client_id: AtomicU64,
    broadcast_tx: broadcast::Sender<ServerBroadcast>,
    bridge: Arc<dyn RemoteBridge>,
}

impl SharedState {
    fn connected_count(&self) -> usize {
        self.clients
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .len()
    }

    fn current_info(&self) -> Result<RemoteServerInfo, String> {
        let token = self
            .token_state
            .read()
            .unwrap_or_else(|p| p.into_inner())
            .token
            .clone();
        let url = format!("http://{}:{}/?t={}", self.ip, self.port, token);
        let qr_svg = generate_qr_svg(&url)?;
        let connected_count = self.connected_count();
        Ok(RemoteServerInfo {
            url,
            qr_svg,
            ip: self.ip.clone(),
            port: self.port,
            token,
            connected_count,
        })
    }

    fn build_state_json(&self) -> String {
        let snap = self.bridge.snapshot();
        let connected_count = self.connected_count();
        serde_json::to_string(&RemoteStateMessage {
            msg_type: "state",
            active_app: snap.active_app,
            volume: snap.volume,
            muted: snap.muted,
            connected_count,
        })
        .unwrap_or_else(|_| {
            r#"{"type":"state","activeApp":null,"volume":70,"muted":false,"connectedCount":0}"#
                .to_string()
        })
    }

    fn broadcast_state(&self) {
        let json = self.build_state_json();
        let _ = self.broadcast_tx.send(ServerBroadcast::State(json));
    }

    fn validate_token(&self, candidate: &str) -> Option<u64> {
        let guard = self.token_state.read().unwrap_or_else(|p| p.into_inner());
        if !candidate.is_empty() && candidate == guard.token {
            Some(guard.epoch)
        } else {
            None
        }
    }

    fn register_client(&self, epoch: u64) -> (u64, usize) {
        let client_id = self.next_client_id.fetch_add(1, Ordering::Relaxed) + 1;
        let count = {
            let mut clients = self.clients.lock().unwrap_or_else(|p| p.into_inner());
            clients.insert(client_id, epoch);
            clients.len()
        };
        self.bridge.on_clients_changed(count);
        (client_id, count)
    }

    fn unregister_client(&self, client_id: u64) {
        let removed_count = {
            let mut clients = self.clients.lock().unwrap_or_else(|p| p.into_inner());
            if clients.remove(&client_id).is_some() {
                Some(clients.len())
            } else {
                None
            }
        };

        if let Some(count) = removed_count {
            self.bridge.on_clients_changed(count);
            self.broadcast_state();
        }
    }

    fn regenerate_token(&self) -> Result<RemoteServerInfo, String> {
        let revoked_epoch = {
            let mut guard = self.token_state.write().unwrap_or_else(|p| p.into_inner());
            let old_epoch = guard.epoch;
            let mut next_token = generate_session_token();
            while next_token == guard.token {
                next_token = generate_session_token();
            }
            guard.token = next_token;
            guard.epoch = old_epoch + 1;
            old_epoch
        };

        {
            let mut clients = self.clients.lock().unwrap_or_else(|p| p.into_inner());
            clients.clear();
        }

        self.bridge.on_clients_changed(0);
        let _ = self
            .broadcast_tx
            .send(ServerBroadcast::TokenRevoked(revoked_epoch));

        self.current_info()
    }
}

struct ClientDropGuard {
    shared: Arc<SharedState>,
    client_id: u64,
}

impl Drop for ClientDropGuard {
    fn drop(&mut self) {
        self.shared.unregister_client(self.client_id);
    }
}

/// Embedded LAN HTTP + WebSocket server for Mobile Web Remote (`FR-4`).
pub struct RemoteServer {
    shared: Arc<SharedState>,
    shutdown_tx: watch::Sender<bool>,
    shutdown_called: AtomicBool,
    worker: Mutex<Option<JoinHandle<()>>>,
}

impl RemoteServer {
    /// Starts the embedded server on `0.0.0.0:8765`, automatically falling back to `0.0.0.0:0`
    /// if the default port is occupied.
    pub fn start(bridge: Arc<dyn RemoteBridge>) -> Result<Self, String> {
        Self::start_with_preferred_port(DEFAULT_REMOTE_PORT, bridge)
    }

    pub fn start_with_preferred_port(
        preferred_port: u16,
        bridge: Arc<dyn RemoteBridge>,
    ) -> Result<Self, String> {
        let std_listener = bind_listener_with_fallback(preferred_port)?;
        std_listener
            .set_nonblocking(true)
            .map_err(|e| format!("ไม่สามารถตั้งค่า non-blocking socket ได้: {e}"))?;

        let port = std_listener
            .local_addr()
            .map_err(|e| format!("ไม่สามารถอ่านพอร์ตของเซิร์ฟเวอร์รีโมทได้: {e}"))?
            .port();
        let ip = detect_local_ipv4();
        let token = generate_session_token();
        let (broadcast_tx, _) = broadcast::channel(64);
        let (shutdown_tx, mut shutdown_rx) = watch::channel(false);

        let shared = Arc::new(SharedState {
            ip,
            port,
            token_state: RwLock::new(TokenState { token, epoch: 1 }),
            clients: Mutex::new(HashMap::new()),
            next_client_id: AtomicU64::new(0),
            broadcast_tx,
            bridge,
        });

        let server_state = Arc::clone(&shared);
        let worker = thread::Builder::new()
            .name("dssi-remote-server".to_string())
            .spawn(move || {
                let runtime = match tokio::runtime::Builder::new_multi_thread()
                    .worker_threads(2)
                    .enable_all()
                    .build()
                {
                    Ok(rt) => rt,
                    Err(err) => {
                        eprintln!("[remote] Failed to start tokio runtime: {err}");
                        return;
                    }
                };

                runtime.block_on(async move {
                    let listener = match tokio::net::TcpListener::from_std(std_listener) {
                        Ok(l) => l,
                        Err(err) => {
                            eprintln!("[remote] Failed to convert TCP listener: {err}");
                            return;
                        }
                    };

                    let router = Router::new()
                        .route("/", get(handle_index))
                        .route("/ws", get(handle_ws_upgrade))
                        .with_state(server_state);

                    let server = axum::serve(listener, router).with_graceful_shutdown(async move {
                        while !*shutdown_rx.borrow() {
                            if shutdown_rx.changed().await.is_err() {
                                break;
                            }
                        }
                    });

                    if let Err(err) = server.await {
                        eprintln!("[remote] Server exited with error: {err}");
                    }
                });
            })
            .map_err(|e| format!("ไม่สามารถเริ่มเธรดเซิร์ฟเวอร์รีโมทได้: {e}"))?;

        Ok(Self {
            shared,
            shutdown_tx,
            shutdown_called: AtomicBool::new(false),
            worker: Mutex::new(Some(worker)),
        })
    }

    pub fn info(&self) -> Result<RemoteServerInfo, String> {
        self.shared.current_info()
    }

    pub fn regenerate_token(&self) -> Result<RemoteServerInfo, String> {
        self.shared.regenerate_token()
    }

    pub fn notify_state_changed(&self) {
        self.shared.broadcast_state();
    }

    /// Gracefully stops the embedded HTTP/WebSocket server and releases its bound port (NFR-3).
    pub fn shutdown(&self) {
        if self.shutdown_called.swap(true, Ordering::SeqCst) {
            return;
        }

        let _ = self.shared.broadcast_tx.send(ServerBroadcast::Shutdown);
        let _ = self.shutdown_tx.send(true);

        if let Some(handle) = self
            .worker
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .take()
        {
            let _ = handle.join();
        }
    }
}

impl Drop for RemoteServer {
    fn drop(&mut self) {
        self.shutdown();
    }
}

async fn handle_index() -> impl IntoResponse {
    Html(REMOTE_UI_HTML)
}

async fn handle_ws_upgrade(
    ws: WebSocketUpgrade,
    Query(query): Query<WsQuery>,
    State(shared): State<Arc<SharedState>>,
) -> impl IntoResponse {
    let token = query.t.trim().to_string();
    ws.on_upgrade(move |socket| handle_ws_connection(socket, token, shared))
}

async fn handle_ws_connection(mut socket: WebSocket, token: String, shared: Arc<SharedState>) {
    let Some(client_epoch) = shared.validate_token(&token) else {
        let _ = socket
            .send(Message::Text(r#"{"type":"token_rejected"}"#.into()))
            .await;
        let _ = socket.close().await;
        return;
    };

    // Subscribe before registering/snapshotting so no state or revocation events are missed.
    let mut rx = shared.broadcast_tx.subscribe();
    let (client_id, _count) = shared.register_client(client_epoch);
    let _drop_guard = ClientDropGuard {
        shared: Arc::clone(&shared),
        client_id,
    };

    // Send initial state to this client and update connectedCount on other clients.
    let initial_state = shared.build_state_json();
    if socket.send(Message::Text(initial_state.into())).await.is_err() {
        return;
    }
    shared.broadcast_state();

    let (mut sink, mut stream) = socket.split();

    loop {
        tokio::select! {
            broadcast_res = rx.recv() => {
                match broadcast_res {
                    Ok(ServerBroadcast::State(json)) => {
                        if sink.send(Message::Text(json.into())).await.is_err() {
                            break;
                        }
                    }
                    Ok(ServerBroadcast::TokenRevoked(revoked_epoch)) => {
                        if client_epoch <= revoked_epoch {
                            let _ = sink
                                .send(Message::Text(r#"{"type":"token_rejected"}"#.into()))
                                .await;
                            let _ = sink.close().await;
                            break;
                        }
                    }
                    Ok(ServerBroadcast::Shutdown) => {
                        let _ = sink.close().await;
                        break;
                    }
                    Err(broadcast::error::RecvError::Lagged(_)) => {
                        let latest = shared.build_state_json();
                        if sink.send(Message::Text(latest.into())).await.is_err() {
                            break;
                        }
                    }
                    Err(broadcast::error::RecvError::Closed) => break,
                }
            }
            incoming = stream.next() => {
                match incoming {
                    Some(Ok(Message::Text(text))) => {
                        if let Ok(cmd) = serde_json::from_str::<ClientMessage>(text.as_str()) {
                            let shared_clone = Arc::clone(&shared);
                            tokio::task::spawn_blocking(move || {
                                dispatch_client_command(&shared_clone, cmd);
                            });
                        }
                    }
                    Some(Ok(Message::Ping(payload))) => {
                        if sink.send(Message::Pong(payload)).await.is_err() {
                            break;
                        }
                    }
                    Some(Ok(Message::Close(_))) | None => break,
                    Some(Ok(_)) => {}
                    Some(Err(_)) => break,
                }
            }
        }
    }
}

fn dispatch_client_command(shared: &SharedState, cmd: ClientMessage) {
    match cmd {
        ClientMessage::Nav { key } => {
            shared.bridge.on_nav(&key);
        }
        ClientMessage::Volume { delta } => {
            shared.bridge.on_volume(delta);
            shared.broadcast_state();
        }
        ClientMessage::MuteToggle => {
            shared.bridge.on_mute_toggle();
            shared.broadcast_state();
        }
        ClientMessage::Launch { app_id } => {
            shared.bridge.on_launch(&app_id);
            shared.broadcast_state();
        }
    }
}

fn bind_listener_with_fallback(preferred_port: u16) -> Result<StdTcpListener, String> {
    if preferred_port != 0 {
        let primary = SocketAddr::from(([0, 0, 0, 0], preferred_port));
        if let Ok(listener) = StdTcpListener::bind(primary) {
            return Ok(listener);
        }
    }

    let fallback = SocketAddr::from(([0, 0, 0, 0], 0));
    StdTcpListener::bind(fallback)
        .map_err(|e| format!("ไม่สามารถเปิดพอร์ตเซิร์ฟเวอร์รีโมทได้: {e}"))
}

/// Detects the machine's local LAN IPv4 address offline without sending any network packets.
pub fn detect_local_ipv4() -> String {
    for probe in ["8.8.8.8:80", "1.1.1.1:80", "10.255.255.255:1"] {
        if let Ok(sock) = UdpSocket::bind("0.0.0.0:0") {
            if sock.connect(probe).is_ok() {
                if let Ok(addr) = sock.local_addr() {
                    if let IpAddr::V4(ipv4) = addr.ip() {
                        if !ipv4.is_loopback() && !ipv4.is_unspecified() {
                            return ipv4.to_string();
                        }
                    }
                }
            }
        }
    }
    "127.0.0.1".to_string()
}

/// Generates a 6-character pairing token from an unambiguous uppercase/digit alphabet.
pub fn generate_session_token() -> String {
    let mut rng = rand::thread_rng();
    (0..TOKEN_LENGTH)
        .map(|_| {
            let idx = rng.gen_range(0..TOKEN_ALPHABET.len());
            TOKEN_ALPHABET[idx] as char
        })
        .collect()
}

/// Generates a crisp offline SVG QR code without calling any external API.
pub fn generate_qr_svg(content: &str) -> Result<String, String> {
    let code = QrCode::with_error_correction_level(content.as_bytes(), EcLevel::L)
        .map_err(|e| format!("ไม่สามารถสร้าง QR Code ได้: {e}"))?;

    let svg_markup = code
        .render::<svg::Color<'_>>()
        .quiet_zone(true)
        .dark_color(svg::Color("#09090b"))
        .light_color(svg::Color("#ffffff"))
        .build();

    Ok(svg_markup)
}

pub fn is_valid_nav_key(key: &str) -> bool {
    matches!(
        key,
        "up" | "down" | "left" | "right" | "select" | "back" | "home" | "play_pause"
    )
}

/// Sends a synthetic OS-level keystroke to the currently focused streaming app window (FR-4.4).
pub fn send_os_keystroke(key: &str) {
    #[cfg(target_os = "linux")]
    {
        send_os_keystroke_linux(key);
    }

    #[cfg(target_os = "macos")]
    {
        send_os_keystroke_macos(key);
    }

    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
    {
        let _ = key;
    }
}

#[cfg(target_os = "linux")]
fn map_linux_x11_key(key: &str) -> Option<&'static str> {
    match key {
        "up" => Some("Up"),
        "down" => Some("Down"),
        "left" => Some("Left"),
        "right" => Some("Right"),
        "select" => Some("Return"),
        "back" => Some("Escape"),
        "play_pause" => Some("space"),
        _ => None,
    }
}

#[cfg(target_os = "linux")]
fn send_os_keystroke_linux(key: &str) {
    let Some(x11_key) = map_linux_x11_key(key) else {
        return;
    };

    if send_key_via_libxdo(x11_key) {
        return;
    }

    // Fallback to `xdotool` CLI if libxdo shared library is unavailable at runtime.
    let _ = std::process::Command::new("xdotool")
        .args(["key", "--clearmodifiers", x11_key])
        .status();
}

#[cfg(target_os = "linux")]
fn send_key_via_libxdo(x11_key: &str) -> bool {
    use std::ffi::{c_char, c_int, c_uint, c_ulong, c_void, CString};
    use std::ptr;

    type XdoNewFn = unsafe extern "C" fn(*const c_char) -> *mut c_void;
    type XdoSendKeyseqFn =
        unsafe extern "C" fn(*const c_void, c_ulong, *const c_char, c_uint) -> c_int;
    type XdoFreeFn = unsafe extern "C" fn(*mut c_void);

    const CURRENT_WINDOW: c_ulong = 0;

    let Ok(c_key) = CString::new(x11_key) else {
        return false;
    };

    unsafe {
        let mut handle = ptr::null_mut();
        for lib_name in [b"libxdo.so.3\0".as_slice(), b"libxdo.so\0".as_slice()] {
            handle = libc::dlopen(lib_name.as_ptr().cast::<c_char>(), libc::RTLD_LAZY);
            if !handle.is_null() {
                break;
            }
        }
        if handle.is_null() {
            return false;
        }

        let sym_new = libc::dlsym(handle, c"xdo_new".as_ptr());
        let sym_send = libc::dlsym(handle, c"xdo_send_keysequence_window".as_ptr());
        let sym_free = libc::dlsym(handle, c"xdo_free".as_ptr());

        if sym_new.is_null() || sym_send.is_null() || sym_free.is_null() {
            libc::dlclose(handle);
            return false;
        }

        let xdo_new: XdoNewFn = std::mem::transmute(sym_new);
        let xdo_send: XdoSendKeyseqFn = std::mem::transmute(sym_send);
        let xdo_free: XdoFreeFn = std::mem::transmute(sym_free);

        let xdo = xdo_new(ptr::null());
        if xdo.is_null() {
            libc::dlclose(handle);
            return false;
        }

        let rc = xdo_send(xdo, CURRENT_WINDOW, c_key.as_ptr(), 12_000);
        xdo_free(xdo);
        libc::dlclose(handle);
        rc == 0
    }
}

#[cfg(target_os = "macos")]
fn map_macos_key_code(key: &str) -> Option<u16> {
    match key {
        "up" => Some(126),
        "down" => Some(125),
        "left" => Some(123),
        "right" => Some(124),
        "select" => Some(36),
        "back" => Some(53),
        "play_pause" => Some(49),
        _ => None,
    }
}

#[cfg(target_os = "macos")]
fn send_os_keystroke_macos(key: &str) {
    let Some(code) = map_macos_key_code(key) else {
        return;
    };

    let script = format!("tell application \"System Events\" to key code {code}");
    let _ = std::process::Command::new("/usr/bin/osascript")
        .args(["-e", &script])
        .status();
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;
    use tokio_tungstenite::connect_async;
    use tokio_tungstenite::tungstenite::Message as ClientWsMessage;

    struct MockBridge {
        state: Mutex<RemoteStateSnapshot>,
        nav_events: Mutex<Vec<String>>,
        client_counts: Mutex<Vec<usize>>,
    }

    impl MockBridge {
        fn new() -> Self {
            Self {
                state: Mutex::new(RemoteStateSnapshot {
                    active_app: None,
                    volume: 70,
                    muted: false,
                }),
                nav_events: Mutex::new(Vec::new()),
                client_counts: Mutex::new(Vec::new()),
            }
        }
    }

    impl RemoteBridge for MockBridge {
        fn snapshot(&self) -> RemoteStateSnapshot {
            self.state.lock().unwrap().clone()
        }

        fn on_clients_changed(&self, connected_count: usize) {
            self.client_counts.lock().unwrap().push(connected_count);
        }

        fn on_nav(&self, key: &str) {
            self.nav_events.lock().unwrap().push(key.to_string());
        }

        fn on_volume(&self, delta: i32) {
            let mut s = self.state.lock().unwrap();
            s.muted = false;
            s.volume = (i32::from(s.volume) + delta).clamp(0, 100) as u8;
        }

        fn on_mute_toggle(&self) {
            let mut s = self.state.lock().unwrap();
            s.muted = !s.muted;
        }

        fn on_launch(&self, app_id: &str) {
            let mut s = self.state.lock().unwrap();
            s.active_app = Some(app_id.to_string());
        }
    }

    #[test]
    fn generates_valid_session_tokens() {
        for _ in 0..32 {
            let token = generate_session_token();
            assert_eq!(token.len(), TOKEN_LENGTH);
            assert!(token
                .bytes()
                .all(|b| TOKEN_ALPHABET.contains(&b)));
        }
    }

    #[test]
    fn generates_offline_svg_qr_code() {
        let svg = generate_qr_svg("http://192.168.1.45:8765/?t=A7K9M2").unwrap();
        assert!(svg.contains("<svg"));
        assert!(svg.contains("</svg>"));
        assert!(svg.contains("viewBox="));
        assert!(svg.contains("#09090b"));
    }

    #[test]
    fn port_fallback_succeeds_when_preferred_port_is_occupied() {
        let blocker = StdTcpListener::bind("0.0.0.0:0").unwrap();
        let occupied_port = blocker.local_addr().unwrap().port();

        let bridge = Arc::new(MockBridge::new());
        let server = RemoteServer::start_with_preferred_port(occupied_port, bridge).unwrap();
        let info = server.info().unwrap();

        assert_ne!(info.port, occupied_port);
        assert!(info.port > 0);
        assert!(info.url.contains(&format!(":{}", info.port)));
        server.shutdown();
    }

    #[tokio::test]
    async fn websocket_validates_token_routes_commands_and_revokes_on_regenerate() {
        let bridge = Arc::new(MockBridge::new());
        let server = RemoteServer::start_with_preferred_port(0, bridge.clone()).unwrap();
        let info = server.info().unwrap();

        // 1. Wrong token must receive `token_rejected` and NOT increment connectedCount.
        let bad_url = format!("ws://127.0.0.1:{}/ws?t=WRONG1", info.port);
        let (mut bad_ws, _) = connect_async(&bad_url).await.unwrap();
        let reject_msg = tokio::time::timeout(Duration::from_secs(2), bad_ws.next())
            .await
            .unwrap()
            .unwrap()
            .unwrap();
        let reject_json: serde_json::Value =
            serde_json::from_str(reject_msg.to_text().unwrap()).unwrap();
        assert_eq!(reject_json["type"], "token_rejected");
        assert_eq!(server.info().unwrap().connected_count, 0);

        // 2. Valid token connects, receives initial state, and increments connectedCount.
        let good_url = format!("ws://127.0.0.1:{}/ws?t={}", info.port, info.token);
        let (mut ws, _) = connect_async(&good_url).await.unwrap();

        let init_msg = tokio::time::timeout(Duration::from_secs(2), ws.next())
            .await
            .unwrap()
            .unwrap()
            .unwrap();
        let init_json: serde_json::Value =
            serde_json::from_str(init_msg.to_text().unwrap()).unwrap();
        assert_eq!(init_json["type"], "state");
        assert_eq!(init_json["volume"], 70);
        assert_eq!(init_json["muted"], false);
        assert_eq!(init_json["connectedCount"], 1);
        assert_eq!(server.info().unwrap().connected_count, 1);

        // 3. Send nav + volume + launch commands and verify state broadcast.
        ws.send(ClientWsMessage::Text(
            r#"{"type":"nav","key":"right"}"#.into(),
        ))
        .await
        .unwrap();
        ws.send(ClientWsMessage::Text(
            r#"{"type":"volume","delta":5}"#.into(),
        ))
        .await
        .unwrap();

        let mut saw_vol_75 = false;
        for _ in 0..5 {
            if let Ok(Some(Ok(ClientWsMessage::Text(txt)))) =
                tokio::time::timeout(Duration::from_secs(2), ws.next()).await
            {
                let v: serde_json::Value = serde_json::from_str(&txt).unwrap();
                if v["type"] == "state" && v["volume"] == 75 {
                    saw_vol_75 = true;
                    break;
                }
            }
        }
        assert!(saw_vol_75, "expected broadcast state with volume 75");
        assert!(bridge
            .nav_events
            .lock()
            .unwrap()
            .iter()
            .any(|k| k == "right"));

        // 4. Regenerating token must reset connectedCount to 0 and push `token_rejected` to existing client.
        let next_info = server.regenerate_token().unwrap();
        assert_ne!(next_info.token, info.token);
        assert_eq!(next_info.connected_count, 0);

        let mut saw_revoked = false;
        for _ in 0..5 {
            match tokio::time::timeout(Duration::from_secs(2), ws.next()).await {
                Ok(Some(Ok(ClientWsMessage::Text(txt)))) => {
                    let v: serde_json::Value = serde_json::from_str(&txt).unwrap();
                    if v["type"] == "token_rejected" {
                        saw_revoked = true;
                        break;
                    }
                }
                Ok(Some(Ok(ClientWsMessage::Close(_)))) | Ok(None) => break,
                _ => break,
            }
        }
        assert!(saw_revoked, "expected token_rejected on regenerate");

        server.shutdown();
    }
}
