use crate::config::{
    AppConfig, RemoteTunnelMode, MAX_REMOTE_TEXT_INPUT_LEN, WS_BROADCAST_CAPACITY,
    WS_MAX_FRAME_BYTES, WS_MAX_MESSAGE_BYTES,
};
use crate::error::{AppError, AppResult};
use crate::remote::auth::{
    client_ip_for_rate_limit, constant_time_eq, generate_session_token,
    is_tailscale_funnel_host_header, validate_host_header, validate_ws_origin,
};
use crate::remote::protocol::{
    clamp_mouse_delta, clamp_mouse_scroll, ClientMessage, RemoteServerInfo, RemoteStateMessage,
    WsQuery,
};
use crate::remote::qr::generate_qr_svg;
use crate::remote::rate_limit::{AuthRateLimiter, ClientRateLimiters, CommandCategory};
use crate::remote::tunnel::{RemoteTunnel, TunnelProvider, TunnelStatus};
use crate::remote::RemoteBridge;
use crate::game::protocol::{GameJoinSlot, GameSessionInfo, PadClientMessage, PadWsQuery};
use crate::game::registry::{content_type_for, resolve_asset};
use crate::game::{GameHub, NoopGameBridge, PadOutbound};
use crate::remote::rate_limit::CommandRateLimiter;
use crate::config::{GAME_PAD_MAX_AXIS_EVENTS_PER_SEC, GAME_PAD_MAX_BUTTON_EVENTS_PER_SEC};
use axum::extract::Path as AxumPath;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{ConnectInfo, Query, State};
use axum::http::{header, HeaderMap, HeaderValue, StatusCode};
use axum::response::{Html, IntoResponse, Response};
use axum::routing::get;
use axum::Router;
use futures_util::{SinkExt, StreamExt};
use std::collections::HashMap;
use std::net::{IpAddr, SocketAddr, TcpListener as StdTcpListener, UdpSocket};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::thread::{self, JoinHandle};
use tokio::sync::{broadcast, watch};

const REMOTE_UI_HTML: &str = include_str!("assets/remote_ui.html");

const GAMEPAD_UI_HTML: &str = include_str!("assets/gamepad_ui.html");
const GAME_SDK_JS: &str = include_str!("../../../sdk/dssi-game-sdk.js");

/// Builds the CSP for game assets served to the sandboxed Game Host iframe (`<iframe sandbox="allow-scripts">`).
/// Because the sandboxed iframe has an opaque origin (`null`), `'self'` would block sub-resources
/// including `/games/_sdk/dssi-game-sdk.js`; bind explicitly to the loopback server origin instead.
fn build_game_asset_csp(port: u16) -> String {
    let origin = format!("http://127.0.0.1:{port}");
    format!(
        "default-src {origin}; script-src {origin} 'unsafe-inline' 'wasm-unsafe-eval' blob:; style-src {origin} 'unsafe-inline'; img-src {origin} data: blob:; media-src {origin} data: blob:; font-src {origin} data:; connect-src {origin} data: blob:; worker-src {origin} blob:; object-src 'none'; base-uri 'none'; form-action 'none'"
    )
}

const REMOTE_UI_CSP: &str = "default-src 'none'; script-src 'unsafe-inline'; style-src 'unsafe-inline'; connect-src 'self' ws: wss:; img-src 'self' data:";

#[derive(Debug, Clone)]
enum ServerBroadcast {
    State(String),
    TokenRevoked(u64),
    Shutdown,
}

struct TokenState {
    token: String,
    epoch: u64,
}

#[derive(Clone)]
struct PublicEndpointState {
    public_url: Option<String>,
    provider: Option<TunnelProvider>,
    status: TunnelStatus,
}

struct SharedState {
    ip: String,
    bind_addr: IpAddr,
    port: u16,
    max_clients: usize,
    probe_id: String,
    token_state: RwLock<TokenState>,
    public_endpoint: RwLock<PublicEndpointState>,
    clients: Mutex<HashMap<u64, u64>>,
    next_client_id: AtomicU64,
    auth_limiter: AuthRateLimiter,
    broadcast_tx: broadcast::Sender<ServerBroadcast>,
    bridge: Arc<dyn RemoteBridge>,
    game_hub: GameHub,
}

impl SharedState {
    fn connected_count(&self) -> usize {
        self.clients
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .len()
    }

    fn current_public_url(&self) -> Option<String> {
        self.public_endpoint
            .read()
            .unwrap_or_else(|p| p.into_inner())
            .public_url
            .clone()
    }

    fn current_info(&self) -> AppResult<RemoteServerInfo> {
        let token = self
            .token_state
            .read()
            .unwrap_or_else(|p| p.into_inner())
            .token
            .clone();
        let endpoint = self
            .public_endpoint
            .read()
            .unwrap_or_else(|p| p.into_inner())
            .clone();

        let local_url = format!("http://{}:{}/?t={}", self.ip, self.port, token);
        let url = match endpoint.public_url.as_deref() {
            Some(base) => format!("{base}/?t={token}"),
            None => local_url.clone(),
        };
        let qr_svg = generate_qr_svg(&url)?;
        let connected_count = self.connected_count();
        Ok(RemoteServerInfo {
            url,
            qr_svg,
            ip: self.ip.clone(),
            port: self.port,
            token,
            connected_count,
            public_url: endpoint.public_url,
            local_url,
            tunnel_provider: endpoint.provider.map(|p| p.as_str().to_string()),
            tunnel_status: endpoint.status.as_str().to_string(),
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
            settings_open: snap.settings_open,
            connected_count,
        })
        .unwrap_or_else(|_| {
            r#"{"type":"state","activeApp":null,"volume":70,"muted":false,"settingsOpen":false,"connectedCount":0}"#
                .to_string()
        })
    }

    fn broadcast_state(&self) {
        let json = self.build_state_json();
        let _ = self.broadcast_tx.send(ServerBroadcast::State(json));
    }

    /// Constant-time token validation preventing timing side-channel leaks.
    fn validate_token(&self, candidate: &str) -> Option<u64> {
        let guard = self.token_state.read().unwrap_or_else(|p| p.into_inner());
        if !candidate.is_empty() && constant_time_eq(candidate.as_bytes(), guard.token.as_bytes()) {
            Some(guard.epoch)
        } else {
            None
        }
    }

    /// Atomically reserves a client slot up to `max_clients`. Returns `None` if at capacity.
    fn try_register_client(&self, epoch: u64) -> Option<(u64, usize)> {
        let mut clients = self.clients.lock().unwrap_or_else(|p| p.into_inner());
        if clients.len() >= self.max_clients {
            return None;
        }
        let client_id = self.next_client_id.fetch_add(1, Ordering::Relaxed) + 1;
        clients.insert(client_id, epoch);
        let count = clients.len();
        drop(clients);
        self.bridge.on_clients_changed(count);
        Some((client_id, count))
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

    fn regenerate_token(&self) -> AppResult<RemoteServerInfo> {
        let revoked_epoch = {
            let mut guard = self.token_state.write().unwrap_or_else(|p| p.into_inner());
            let old_epoch = guard.epoch;
            let mut next_token = generate_session_token();
            while constant_time_eq(next_token.as_bytes(), guard.token.as_bytes()) {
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
    tunnel: Mutex<Option<RemoteTunnel>>,
}

impl RemoteServer {
    /// Starts the embedded server using validated `AppConfig` settings (`DSSI_REMOTE_*`).
    pub fn start(
        config: &AppConfig,
        bridge: Arc<dyn RemoteBridge>,
        game_hub: GameHub,
    ) -> AppResult<Self> {
        Self::start_inner(
            config.remote_bind_addr,
            config.remote_port,
            config.remote_max_clients,
            config.remote_tunnel,
            config.remote_public_url.clone(),
            bridge,
            game_hub,
        )
    }

    /// Starts the embedded LAN-only server with explicit bind address, preferred port, and client limit.
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn start_with_options(
        bind_addr: IpAddr,
        preferred_port: u16,
        max_clients: usize,
        bridge: Arc<dyn RemoteBridge>,
    ) -> AppResult<Self> {
        Self::start_with_full_options(
            bind_addr,
            preferred_port,
            max_clients,
            RemoteTunnelMode::Off,
            None,
            bridge,
        )
    }

    /// Starts the embedded server with explicit tunnel mode and optional fixed public URL override.
    pub fn start_with_full_options(
        bind_addr: IpAddr,
        preferred_port: u16,
        max_clients: usize,
        tunnel_mode: RemoteTunnelMode,
        configured_public_url: Option<String>,
        bridge: Arc<dyn RemoteBridge>,
    ) -> AppResult<Self> {
        Self::start_inner(
            bind_addr,
            preferred_port,
            max_clients,
            tunnel_mode,
            configured_public_url,
            bridge,
            GameHub::new(None, Arc::new(NoopGameBridge)),
        )
    }

    fn start_inner(
        bind_addr: IpAddr,
        preferred_port: u16,
        max_clients: usize,
        tunnel_mode: RemoteTunnelMode,
        configured_public_url: Option<String>,
        bridge: Arc<dyn RemoteBridge>,
        game_hub: GameHub,
    ) -> AppResult<Self> {
        let std_listener = bind_listener_with_fallback(bind_addr, preferred_port)?;
        std_listener.set_nonblocking(true).map_err(|err| {
            eprintln!("[remote] Failed to set non-blocking listener: {err}");
            AppError::Remote("ไม่สามารถตั้งค่าซ็อกเก็ตเซิร์ฟเวอร์รีโมทได้".to_string())
        })?;

        let port = std_listener
            .local_addr()
            .map_err(|err| {
                eprintln!("[remote] Failed to read bound port: {err}");
                AppError::Remote("ไม่สามารถอ่านพอร์ตของเซิร์ฟเวอร์รีโมทได้".to_string())
            })?
            .port();

        let ip = if bind_addr.is_unspecified() {
            detect_local_ipv4()
        } else {
            bind_addr.to_string()
        };

        let initial_endpoint = if let Some(ref public_url) = configured_public_url {
            PublicEndpointState {
                public_url: Some(public_url.clone()),
                provider: Some(TunnelProvider::Custom),
                status: TunnelStatus::Ready,
            }
        } else if tunnel_mode != RemoteTunnelMode::Off {
            PublicEndpointState {
                public_url: None,
                provider: None,
                status: TunnelStatus::Connecting,
            }
        } else {
            PublicEndpointState {
                public_url: None,
                provider: None,
                status: TunnelStatus::Disabled,
            }
        };

        let probe_id = generate_session_token();
        let token = generate_session_token();
        let (broadcast_tx, _) = broadcast::channel(WS_BROADCAST_CAPACITY);
        let (shutdown_tx, mut shutdown_rx) = watch::channel(false);

        let shared = Arc::new(SharedState {
            ip,
            bind_addr,
            port,
            max_clients: max_clients.max(1),
            probe_id,
            token_state: RwLock::new(TokenState { token, epoch: 1 }),
            public_endpoint: RwLock::new(initial_endpoint),
            clients: Mutex::new(HashMap::new()),
            next_client_id: AtomicU64::new(0),
            auth_limiter: AuthRateLimiter::default(),
            broadcast_tx,
            bridge,
            game_hub,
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
                        .route("/_probe", get(handle_probe))
                        .route("/ws", get(handle_ws_upgrade))
                        .route("/game", get(handle_gamepad_index))
                        .route("/game/ws", get(handle_pad_ws_upgrade))
                        .route("/games/{id}/{*path}", get(handle_game_asset))
                        .with_state(server_state);

                    let service = router.into_make_service_with_connect_info::<SocketAddr>();
                    let server = axum::serve(listener, service).with_graceful_shutdown(async move {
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
            .map_err(|err| {
                eprintln!("[remote] Failed to spawn server thread: {err}");
                AppError::Remote("ไม่สามารถเริ่มต้นเธรดเซิร์ฟเวอร์รีโมทได้".to_string())
            })?;

        let tunnel = if configured_public_url.is_none() && tunnel_mode != RemoteTunnelMode::Off {
            let tunnel_shared = Arc::clone(&shared);
            Some(RemoteTunnel::start(
                tunnel_mode,
                port,
                Some(shared.probe_id.clone()),
                move |endpoint, status| {
                    {
                        let mut guard = tunnel_shared
                            .public_endpoint
                            .write()
                            .unwrap_or_else(|p| p.into_inner());
                        match endpoint {
                            Some((url, provider)) => {
                                guard.public_url = Some(url);
                                guard.provider = Some(provider);
                                guard.status = status;
                            }
                            None => {
                                guard.public_url = None;
                                guard.provider = None;
                                guard.status = status;
                            }
                        }
                    }
                    if let Ok(info) = tunnel_shared.current_info() {
                        tunnel_shared.bridge.on_remote_info_changed(info);
                    }
                },
            ))
        } else {
            None
        };

        Ok(Self {
            shared,
            shutdown_tx,
            shutdown_called: AtomicBool::new(false),
            worker: Mutex::new(Some(worker)),
            tunnel: Mutex::new(tunnel),
        })
    }

    pub fn info(&self) -> AppResult<RemoteServerInfo> {
        self.shared.current_info()
    }

    pub fn regenerate_token(&self) -> AppResult<RemoteServerInfo> {
        self.shared.regenerate_token()
    }

    /// Builds join URLs + QR codes for the active game session (`FR-6`).
    pub fn game_session_info(&self) -> AppResult<GameSessionInfo> {
        let active = self
            .shared
            .game_hub
            .active()
            .ok_or_else(|| AppError::InvalidInput("ไม่มีเกมที่กำลังเล่นอยู่".to_string()))?;
        let base = self
            .shared
            .current_public_url()
            .unwrap_or_else(|| format!("http://{}:{}", self.shared.ip, self.shared.port));
        let slots = active
            .connected
            .iter()
            .enumerate()
            .map(|(i, connected)| {
                let slot = u8::try_from(i + 1).unwrap_or(u8::MAX);
                let url = format!("{base}/game?t={}&s={slot}", active.token);
                Ok(GameJoinSlot {
                    slot,
                    qr_svg: generate_qr_svg(&url)?,
                    url,
                    connected: *connected,
                })
            })
            .collect::<AppResult<Vec<_>>>()?;
        let game_origin = format!("http://127.0.0.1:{}", self.shared.port);
        let save_data = self.shared.game_hub.load_active_save_data();
        Ok(GameSessionInfo {
            game_url: format!("{game_origin}/games/{}/{}", active.game.id, active.game.entry),
            game_origin,
            game: active.game,
            slots,
            save_data,
        })
    }

    pub fn notify_state_changed(&self) {
        self.shared.broadcast_state();
    }

    /// Gracefully stops the embedded HTTP/WebSocket server, public tunnel, and releases ports (NFR-3).
    pub fn shutdown(&self) {
        if self.shutdown_called.swap(true, Ordering::SeqCst) {
            return;
        }

        if let Some(tunnel) = self
            .tunnel
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .take()
        {
            tunnel.stop();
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

async fn handle_index(headers: HeaderMap, State(shared): State<Arc<SharedState>>) -> Response {
    let public_url = shared.current_public_url();
    if !validate_host_header(
        &headers,
        &shared.ip,
        shared.bind_addr,
        shared.port,
        public_url.as_deref(),
    ) {
        return (StatusCode::FORBIDDEN, "Forbidden").into_response();
    }

    let mut response = Html(REMOTE_UI_HTML).into_response();
    let hdrs = response.headers_mut();
    hdrs.insert(
        header::CONTENT_SECURITY_POLICY,
        HeaderValue::from_static(REMOTE_UI_CSP),
    );
    hdrs.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    hdrs.insert(header::X_FRAME_OPTIONS, HeaderValue::from_static("DENY"));
    hdrs.insert(
        header::REFERRER_POLICY,
        HeaderValue::from_static("no-referrer"),
    );
    hdrs.insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static("no-store"),
    );
    response
}

async fn handle_probe(
    ConnectInfo(peer_addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    State(shared): State<Arc<SharedState>>,
) -> Response {
    if !peer_addr.ip().is_loopback() {
        return (StatusCode::FORBIDDEN, "Forbidden").into_response();
    }

    let public_url = shared.current_public_url();
    let host_allowed = validate_host_header(
        &headers,
        &shared.ip,
        shared.bind_addr,
        shared.port,
        public_url.as_deref(),
    ) || headers
        .get(header::HOST)
        .and_then(|v| v.to_str().ok())
        .is_some_and(is_tailscale_funnel_host_header);

    if !host_allowed {
        return (StatusCode::FORBIDDEN, "Forbidden").into_response();
    }

    let mut response = (StatusCode::OK, format!("dssi-remote:{}", shared.probe_id)).into_response();
    response
        .headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    response
}

async fn handle_ws_upgrade(
    ws: WebSocketUpgrade,
    ConnectInfo(peer_addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Query(query): Query<WsQuery>,
    State(shared): State<Arc<SharedState>>,
) -> Response {
    let public_url = shared.current_public_url();

    // 1. DNS Rebinding defense: verify Host header
    if !validate_host_header(
        &headers,
        &shared.ip,
        shared.bind_addr,
        shared.port,
        public_url.as_deref(),
    ) {
        return (StatusCode::FORBIDDEN, "Invalid Host header").into_response();
    }

    // 2. CSWSH defense: verify Origin header when present
    if !validate_ws_origin(
        &headers,
        &shared.ip,
        shared.bind_addr,
        shared.port,
        public_url.as_deref(),
    ) {
        return (StatusCode::FORBIDDEN, "Invalid Origin header").into_response();
    }

    // 3. Brute-force defense: enforce per-IP failed auth rate limit
    let peer_ip = client_ip_for_rate_limit(peer_addr, &headers, public_url.is_some());
    if shared.auth_limiter.is_blocked(peer_ip) {
        return (StatusCode::TOO_MANY_REQUESTS, "Too many failed pairing attempts").into_response();
    }

    // 4. Constant-time session token verification
    let token = query.t.trim();
    let ws = ws
        .max_message_size(WS_MAX_MESSAGE_BYTES)
        .max_frame_size(WS_MAX_FRAME_BYTES);

    let Some(client_epoch) = shared.validate_token(token) else {
        let now_blocked = shared.auth_limiter.record_failure(peer_ip);
        if now_blocked {
            return (
                StatusCode::TOO_MANY_REQUESTS,
                "Too many failed pairing attempts",
            )
                .into_response();
        }
        return ws
            .on_upgrade(|mut socket| async move {
                let _ = socket
                    .send(Message::Text(r#"{"type":"token_rejected"}"#.into()))
                    .await;
                let _ = socket.close().await;
            })
            .into_response();
    };

    shared.auth_limiter.record_success(peer_ip);

    // 5. Subscribe BEFORE registering so no revocation/shutdown events can slip through,
    //    and atomically enforce `DSSI_REMOTE_MAX_CLIENTS`.
    let rx = shared.broadcast_tx.subscribe();
    let Some((client_id, _count)) = shared.try_register_client(client_epoch) else {
        return (
            StatusCode::SERVICE_UNAVAILABLE,
            "Maximum remote client limit reached",
        )
            .into_response();
    };

    let drop_guard = ClientDropGuard {
        shared: Arc::clone(&shared),
        client_id,
    };

    ws.on_upgrade(move |socket| {
        handle_ws_connection(socket, client_epoch, rx, drop_guard, shared)
    })
    .into_response()
}

async fn handle_ws_connection(
    mut socket: WebSocket,
    client_epoch: u64,
    mut rx: broadcast::Receiver<ServerBroadcast>,
    _drop_guard: ClientDropGuard,
    shared: Arc<SharedState>,
) {
    // Send initial state to this client and update connectedCount on other clients.
    let initial_state = shared.build_state_json();
    if socket
        .send(Message::Text(initial_state.into()))
        .await
        .is_err()
    {
        return;
    }
    shared.broadcast_state();

    let (mut sink, mut stream) = socket.split();
    let mut cmd_limiters = ClientRateLimiters::default();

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
                        if text.len() > WS_MAX_MESSAGE_BYTES {
                            let _ = sink.close().await;
                            break;
                        }
                        match serde_json::from_str::<ClientMessage>(text.as_str()) {
                            Ok(cmd) => {
                                let category = if cmd.is_pointer_stream() {
                                    CommandCategory::Pointer
                                } else {
                                    CommandCategory::Discrete
                                };
                                if !cmd_limiters.allow(category) {
                                    continue;
                                }
                                let shared_clone = Arc::clone(&shared);
                                tokio::task::spawn_blocking(move || {
                                    dispatch_client_command(&shared_clone, cmd);
                                });
                            }
                            Err(_) => {
                                let _ = cmd_limiters.allow(CommandCategory::Discrete);
                            }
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
            shared.bridge.on_nav(key);
        }
        ClientMessage::Volume { delta } => {
            shared.bridge.on_volume(delta);
            shared.broadcast_state();
        }
        ClientMessage::MuteToggle => {
            shared.bridge.on_mute_toggle();
            shared.broadcast_state();
        }
        ClientMessage::SettingsToggle => {
            shared.bridge.on_settings_toggle();
            shared.broadcast_state();
        }
        ClientMessage::TextInput { text } => {
            if !text.is_empty()
                && text.len() <= MAX_REMOTE_TEXT_INPUT_LEN
                && !text.chars().any(|c| c.is_control())
            {
                shared.bridge.on_text_input(text);
            }
        }
        ClientMessage::Launch { app_id } => {
            shared.bridge.on_launch(app_id);
            shared.broadcast_state();
        }
        ClientMessage::MouseMove { dx, dy } => {
            let (dx, dy) = clamp_mouse_delta(dx, dy);
            if dx != 0 || dy != 0 {
                shared.bridge.on_mouse_move(dx, dy);
            }
        }
        ClientMessage::MouseClick { button } => {
            shared.bridge.on_mouse_click(button);
        }
        ClientMessage::MouseScroll { dy } => {
            let dy = clamp_mouse_scroll(dy);
            if dy != 0 {
                shared.bridge.on_mouse_scroll(dy);
            }
        }
    }
}

fn apply_hardened_headers(response: &mut Response, csp: &str) {
    let hdrs = response.headers_mut();
    let csp_header =
        HeaderValue::from_str(csp).unwrap_or_else(|_| HeaderValue::from_static("default-src 'none'"));
    hdrs.insert(header::CONTENT_SECURITY_POLICY, csp_header);
    hdrs.insert(header::X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"));
    hdrs.insert(header::REFERRER_POLICY, HeaderValue::from_static("no-referrer"));
    hdrs.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
}

/// Serves the phone gamepad UI (`/game?t=<room token>&s=<slot>`).
async fn handle_gamepad_index(headers: HeaderMap, State(shared): State<Arc<SharedState>>) -> Response {
    let public_url = shared.current_public_url();
    if !validate_host_header(&headers, &shared.ip, shared.bind_addr, shared.port, public_url.as_deref()) {
        return (StatusCode::FORBIDDEN, "Forbidden").into_response();
    }
    let mut response = Html(GAMEPAD_UI_HTML).into_response();
    apply_hardened_headers(&mut response, REMOTE_UI_CSP);
    response
        .headers_mut()
        .insert(header::X_FRAME_OPTIONS, HeaderValue::from_static("DENY"));
    response
}

/// Loopback-only static file server for the Game Host iframe + SDK.
/// Rejects tunnel-forwarded traffic (Host must be exactly `127.0.0.1:<port>`, no proxy headers).
async fn handle_game_asset(
    ConnectInfo(peer_addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    AxumPath((id, path)): AxumPath<(String, String)>,
    State(shared): State<Arc<SharedState>>,
) -> Response {
    let expected_host = format!("127.0.0.1:{}", shared.port);
    let host_ok = headers
        .get(header::HOST)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|h| h.eq_ignore_ascii_case(&expected_host));
    let proxied = ["cf-connecting-ip", "x-forwarded-for", "tailscale-user-login", "forwarded"]
        .iter()
        .any(|h| headers.contains_key(*h));
    if !peer_addr.ip().is_loopback() || !host_ok || proxied {
        return (StatusCode::FORBIDDEN, "Forbidden").into_response();
    }

    let game_csp = build_game_asset_csp(shared.port);

    if id == "_sdk" {
        if path != "dssi-game-sdk.js" {
            return (StatusCode::NOT_FOUND, "Not found").into_response();
        }
        let mut response = (
            [(header::CONTENT_TYPE, "text/javascript; charset=utf-8")],
            GAME_SDK_JS,
        )
            .into_response();
        apply_hardened_headers(&mut response, &game_csp);
        response.headers_mut().insert(
            header::ACCESS_CONTROL_ALLOW_ORIGIN,
            HeaderValue::from_static("*"),
        );
        return response;
    }

    // Only the currently active game is served, strictly from its own game_dir.
    let Some(dir) = shared
        .game_hub
        .active()
        .filter(|a| a.game.id == id)
        .map(|a| a.game_dir)
    else {
        return (StatusCode::NOT_FOUND, "Not found").into_response();
    };
    let Some(file) = resolve_asset(&dir, &id, &path) else {
        return (StatusCode::NOT_FOUND, "Not found").into_response();
    };
    match tokio::fs::read(&file).await {
        Ok(bytes) => {
            let mut response =
                ([(header::CONTENT_TYPE, content_type_for(&file))], bytes).into_response();
            apply_hardened_headers(&mut response, &game_csp);
            // Game docs run in an opaque-origin sandbox; allow them to fetch() their own assets.
            response.headers_mut().insert(
                header::ACCESS_CONTROL_ALLOW_ORIGIN,
                HeaderValue::from_static("*"),
            );
            response
        }
        Err(_) => (StatusCode::NOT_FOUND, "Not found").into_response(),
    }
}

async fn handle_pad_ws_upgrade(
    ws: WebSocketUpgrade,
    ConnectInfo(peer_addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Query(query): Query<PadWsQuery>,
    State(shared): State<Arc<SharedState>>,
) -> Response {
    let public_url = shared.current_public_url();
    if !validate_host_header(&headers, &shared.ip, shared.bind_addr, shared.port, public_url.as_deref()) {
        return (StatusCode::FORBIDDEN, "Invalid Host header").into_response();
    }
    if !validate_ws_origin(&headers, &shared.ip, shared.bind_addr, shared.port, public_url.as_deref()) {
        return (StatusCode::FORBIDDEN, "Invalid Origin header").into_response();
    }
    let peer_ip = client_ip_for_rate_limit(peer_addr, &headers, public_url.is_some());
    if shared.auth_limiter.is_blocked(peer_ip) {
        return (StatusCode::TOO_MANY_REQUESTS, "Too many failed pairing attempts").into_response();
    }
    let ws = ws
        .max_message_size(WS_MAX_MESSAGE_BYTES)
        .max_frame_size(WS_MAX_FRAME_BYTES);

    let Some((session_id, game)) = shared.game_hub.validate_token(query.t.trim()) else {
        if shared.auth_limiter.record_failure(peer_ip) {
            return (StatusCode::TOO_MANY_REQUESTS, "Too many failed pairing attempts").into_response();
        }
        return ws
            .on_upgrade(|mut socket| async move {
                let _ = socket
                    .send(Message::Text(r#"{"type":"token_rejected"}"#.into()))
                    .await;
                let _ = socket.close().await;
            })
            .into_response();
    };
    shared.auth_limiter.record_success(peer_ip);

    let pad_rx = shared.game_hub.subscribe();
    let server_rx = shared.broadcast_tx.subscribe();
    let Some((slot, conn_id)) = shared.game_hub.claim_slot(session_id, query.s) else {
        return ws
            .on_upgrade(|mut socket| async move {
                let _ = socket
                    .send(Message::Text(r#"{"type":"slot_taken"}"#.into()))
                    .await;
                let _ = socket.close().await;
            })
            .into_response();
    };

    let (welcome_ctrl, welcome_hud) = shared
        .game_hub
        .slot_welcome(session_id, slot)
        .unwrap_or_else(|| (game.controller.clone(), Default::default()));

    let joined = serde_json::json!({
        "type": "joined",
        "slot": slot,
        "game": game.name,
        "controller": welcome_ctrl,
        "hud": welcome_hud,
    })
    .to_string();

    ws.on_upgrade(move |socket| async move {
        let hub = shared.game_hub.clone();
        let _guard = PadSlotGuard { hub: hub.clone(), session_id, slot, conn_id };
        handle_pad_connection(socket, joined, hub, session_id, slot, conn_id, pad_rx, server_rx).await;
    })
    .into_response()
}

struct PadSlotGuard {
    hub: GameHub,
    session_id: u64,
    slot: u8,
    conn_id: u64,
}

impl Drop for PadSlotGuard {
    fn drop(&mut self) {
        self.hub.release_slot(self.session_id, self.slot, self.conn_id);
    }
}

#[allow(clippy::too_many_arguments)]
async fn handle_pad_connection(
    socket: WebSocket,
    joined: String,
    hub: GameHub,
    session_id: u64,
    slot: u8,
    conn_id: u64,
    mut pad_rx: broadcast::Receiver<PadOutbound>,
    mut server_rx: broadcast::Receiver<ServerBroadcast>,
) {
    let (mut sink, mut stream) = socket.split();
    if sink.send(Message::Text(joined.into())).await.is_err() {
        return;
    }
    let mut button_limiter =
        CommandRateLimiter::new(GAME_PAD_MAX_BUTTON_EVENTS_PER_SEC, std::time::Duration::from_secs(1));
    let mut axis_limiter =
        CommandRateLimiter::new(GAME_PAD_MAX_AXIS_EVENTS_PER_SEC, std::time::Duration::from_secs(1));

    loop {
        tokio::select! {
            out = pad_rx.recv() => match out {
                Ok(PadOutbound::Vibrate { session_id: sid, slot: target, pattern }) if sid == session_id && (target == 0 || target == slot) => {
                    let first = pattern.first().copied().unwrap_or(60);
                    let msg = serde_json::json!({ "type": "vibrate", "ms": first, "pattern": pattern }).to_string();
                    if sink.send(Message::Text(msg.into())).await.is_err() { break; }
                }
                Ok(PadOutbound::Controller { session_id: sid, slot: target, controller }) if sid == session_id && (target == 0 || target == slot) => {
                    let msg = serde_json::json!({ "type": "controller", "controller": controller }).to_string();
                    if sink.send(Message::Text(msg.into())).await.is_err() { break; }
                }
                Ok(PadOutbound::Hud { session_id: sid, slot: target, hud }) if sid == session_id && (target == 0 || target == slot) => {
                    let msg = serde_json::json!({ "type": "hud", "text": hud.text, "accent": hud.accent }).to_string();
                    if sink.send(Message::Text(msg.into())).await.is_err() { break; }
                }
                Ok(PadOutbound::Ended { session_id: sid }) if sid == session_id => {
                    let _ = sink.send(Message::Text(r#"{"type":"ended"}"#.into())).await;
                    let _ = sink.close().await;
                    break;
                }
                Ok(_) | Err(broadcast::error::RecvError::Lagged(_)) => {}
                Err(broadcast::error::RecvError::Closed) => break,
            },
            srv = server_rx.recv() => {
                if matches!(srv, Ok(ServerBroadcast::Shutdown) | Err(broadcast::error::RecvError::Closed)) {
                    let _ = sink.close().await;
                    break;
                }
            }
            incoming = stream.next() => match incoming {
                Some(Ok(Message::Text(text))) => {
                    if text.len() > WS_MAX_MESSAGE_BYTES { break; }
                    if let Ok(msg) = serde_json::from_str::<PadClientMessage>(text.as_str()) {
                        let allowed = if msg.is_axis() { axis_limiter.allow() } else { button_limiter.allow() };
                        if allowed {
                            hub.dispatch_input(session_id, slot, conn_id, msg);
                        }
                    }
                }
                Some(Ok(Message::Ping(p))) => {
                    if sink.send(Message::Pong(p)).await.is_err() { break; }
                }
                Some(Ok(Message::Close(_))) | None | Some(Err(_)) => break,
                Some(Ok(_)) => {}
            },
        }
    }
}

fn bind_listener_with_fallback(bind_addr: IpAddr, preferred_port: u16) -> AppResult<StdTcpListener> {
    if preferred_port != 0 {
        let primary = SocketAddr::new(bind_addr, preferred_port);
        if let Ok(listener) = StdTcpListener::bind(primary) {
            return Ok(listener);
        }
    }

    let fallback = SocketAddr::new(bind_addr, 0);
    StdTcpListener::bind(fallback).map_err(|err| {
        eprintln!("[remote] Failed to bind TCP listener on {bind_addr}: {err}");
        AppError::Remote("ไม่สามารถเปิดพอร์ตเซิร์ฟเวอร์รีโมทได้".to_string())
    })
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::remote::protocol::{LaunchAppId, MouseButton, NavKey, RemoteStateSnapshot};
    use std::net::Ipv4Addr;
    use std::time::Duration;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpStream;
    use tokio_tungstenite::connect_async;
    use tokio_tungstenite::tungstenite::client::IntoClientRequest;
    use tokio_tungstenite::tungstenite::http::HeaderValue as WsHeaderValue;
    use tokio_tungstenite::tungstenite::Message as ClientWsMessage;

    struct MockBridge {
        state: Mutex<RemoteStateSnapshot>,
        nav_events: Mutex<Vec<NavKey>>,
        mouse_moves: Mutex<Vec<(i16, i16)>>,
        mouse_clicks: Mutex<Vec<MouseButton>>,
        mouse_scrolls: Mutex<Vec<i16>>,
        client_counts: Mutex<Vec<usize>>,
        settings_toggles: Mutex<usize>,
        text_inputs: Mutex<Vec<String>>,
    }

    impl MockBridge {
        fn new() -> Self {
            Self {
                state: Mutex::new(RemoteStateSnapshot {
                    active_app: None,
                    volume: 70,
                    muted: false,
                    settings_open: false,
                }),
                nav_events: Mutex::new(Vec::new()),
                mouse_moves: Mutex::new(Vec::new()),
                mouse_clicks: Mutex::new(Vec::new()),
                mouse_scrolls: Mutex::new(Vec::new()),
                client_counts: Mutex::new(Vec::new()),
                settings_toggles: Mutex::new(0),
                text_inputs: Mutex::new(Vec::new()),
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

        fn on_nav(&self, key: NavKey) {
            self.nav_events.lock().unwrap().push(key);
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

        fn on_launch(&self, app_id: LaunchAppId) {
            let mut s = self.state.lock().unwrap();
            s.active_app = Some(app_id.as_str().to_string());
        }

        fn on_mouse_move(&self, dx: i16, dy: i16) {
            self.mouse_moves.lock().unwrap().push((dx, dy));
        }

        fn on_mouse_click(&self, button: MouseButton) {
            self.mouse_clicks.lock().unwrap().push(button);
        }

        fn on_mouse_scroll(&self, dy: i16) {
            self.mouse_scrolls.lock().unwrap().push(dy);
        }

        fn on_settings_toggle(&self) {
            *self.settings_toggles.lock().unwrap() += 1;
            let mut s = self.state.lock().unwrap();
            s.settings_open = !s.settings_open;
        }

        fn on_text_input(&self, text: String) {
            self.text_inputs.lock().unwrap().push(text);
        }
    }

    #[test]
    fn port_fallback_succeeds_when_preferred_port_is_occupied() {
        let blocker = StdTcpListener::bind("127.0.0.1:0").unwrap();
        let occupied_port = blocker.local_addr().unwrap().port();

        let bridge = Arc::new(MockBridge::new());
        let server = RemoteServer::start_with_options(
            IpAddr::V4(Ipv4Addr::LOCALHOST),
            occupied_port,
            4,
            bridge,
        )
        .unwrap();
        let info = server.info().unwrap();

        assert_ne!(info.port, occupied_port);
        assert!(info.port > 0);
        assert!(info.url.contains(&format!(":{}", info.port)));
        server.shutdown();
    }

    #[tokio::test]
    async fn index_serves_strict_security_headers_and_blocks_dns_rebinding_host() {
        let bridge = Arc::new(MockBridge::new());
        let server = RemoteServer::start_with_options(
            IpAddr::V4(Ipv4Addr::LOCALHOST),
            0,
            4,
            bridge,
        )
        .unwrap();
        let info = server.info().unwrap();

        // 1. Valid Host -> 200 OK + required security headers
        let mut stream = TcpStream::connect(("127.0.0.1", info.port)).await.unwrap();
        let req = format!(
            "GET / HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nConnection: close\r\n\r\n",
            info.port
        );
        stream.write_all(req.as_bytes()).await.unwrap();
        let mut buf = Vec::new();
        stream.read_to_end(&mut buf).await.unwrap();
        let resp = String::from_utf8_lossy(&buf).to_lowercase();

        assert!(resp.starts_with("http/1.1 200 ok"));
        assert!(resp.contains("content-security-policy: default-src 'none'"));
        assert!(resp.contains("x-content-type-options: nosniff"));
        assert!(resp.contains("x-frame-options: deny"));
        assert!(resp.contains("referrer-policy: no-referrer"));
        assert!(resp.contains("cache-control: no-store"));

        // 2. DNS Rebinding Host -> 403 Forbidden
        let mut bad_stream = TcpStream::connect(("127.0.0.1", info.port)).await.unwrap();
        let bad_req = format!(
            "GET / HTTP/1.1\r\nHost: evil.rebinding.test:{}\r\nConnection: close\r\n\r\n",
            info.port
        );
        bad_stream.write_all(bad_req.as_bytes()).await.unwrap();
        let mut bad_buf = Vec::new();
        bad_stream.read_to_end(&mut bad_buf).await.unwrap();
        let bad_resp = String::from_utf8_lossy(&bad_buf);
        assert!(bad_resp.starts_with("HTTP/1.1 403"));

        server.shutdown();
    }

    #[tokio::test]
    async fn websocket_blocks_cross_site_origin_for_cswsh_defense() {
        let bridge = Arc::new(MockBridge::new());
        let server = RemoteServer::start_with_options(
            IpAddr::V4(Ipv4Addr::LOCALHOST),
            0,
            4,
            bridge,
        )
        .unwrap();
        let info = server.info().unwrap();

        let url = format!("ws://127.0.0.1:{}/ws?t={}", info.port, info.token);
        let mut req = url.into_client_request().unwrap();
        req.headers_mut()
            .insert("Origin", WsHeaderValue::from_static("https://evil.example"));

        let err = connect_async(req).await.unwrap_err();
        let err_str = err.to_string();
        assert!(
            err_str.contains("403"),
            "expected HTTP 403 Forbidden for cross-site Origin, got: {err_str}"
        );

        server.shutdown();
    }

    #[tokio::test]
    async fn websocket_rate_limits_brute_force_with_http_429() {
        let bridge = Arc::new(MockBridge::new());
        let server = RemoteServer::start_with_options(
            IpAddr::V4(Ipv4Addr::LOCALHOST),
            0,
            4,
            bridge,
        )
        .unwrap();
        let info = server.info().unwrap();

        let bad_url = format!("ws://127.0.0.1:{}/ws?t=WRONGTOKEN", info.port);

        // First 4 bad attempts receive token_rejected (preserving expired-token UX)
        for _ in 0..4 {
            let (mut bad_ws, _) = connect_async(&bad_url).await.unwrap();
            let msg = tokio::time::timeout(Duration::from_secs(2), bad_ws.next())
                .await
                .unwrap()
                .unwrap()
                .unwrap();
            let json: serde_json::Value = serde_json::from_str(msg.to_text().unwrap()).unwrap();
            assert_eq!(json["type"], "token_rejected");
        }

        // 5th bad attempt triggers the brute-force block -> HTTP 429 Too Many Requests
        let err = connect_async(&bad_url).await.unwrap_err();
        assert!(
            err.to_string().contains("429"),
            "expected HTTP 429 Too Many Requests after 5 failed attempts, got: {err}"
        );

        // Even with the valid token from the same blocked IP, HTTP 429 persists
        let good_url = format!("ws://127.0.0.1:{}/ws?t={}", info.port, info.token);
        let blocked_err = connect_async(&good_url).await.unwrap_err();
        assert!(
            blocked_err.to_string().contains("429"),
            "expected HTTP 429 while IP is rate-limited, got: {blocked_err}"
        );

        server.shutdown();
    }

    #[tokio::test]
    async fn websocket_enforces_max_clients_and_max_payload_size() {
        let bridge = Arc::new(MockBridge::new());
        let server = RemoteServer::start_with_options(
            IpAddr::V4(Ipv4Addr::LOCALHOST),
            0,
            2,
            bridge,
        )
        .unwrap();
        let info = server.info().unwrap();
        let good_url = format!("ws://127.0.0.1:{}/ws?t={}", info.port, info.token);

        let (mut ws1, _) = connect_async(&good_url).await.unwrap();
        let _ = tokio::time::timeout(Duration::from_secs(2), ws1.next()).await;

        let (mut ws2, _) = connect_async(&good_url).await.unwrap();
        let _ = tokio::time::timeout(Duration::from_secs(2), ws2.next()).await;

        assert_eq!(server.info().unwrap().connected_count, 2);

        // 3rd client exceeds max_clients=2 -> HTTP 503 Service Unavailable
        let cap_err = connect_async(&good_url).await.unwrap_err();
        assert!(
            cap_err.to_string().contains("503"),
            "expected HTTP 503 when max_clients reached, got: {cap_err}"
        );

        // Oversized payload (> 1024 bytes) causes server to terminate ws1 cleanly
        let huge_payload = "A".repeat(2048);
        let _ = ws1.send(ClientWsMessage::Text(huge_payload.into())).await;

        let mut closed = false;
        for _ in 0..5 {
            match tokio::time::timeout(Duration::from_secs(2), ws1.next()).await {
                Ok(Some(Ok(ClientWsMessage::Close(_)))) | Ok(Some(Err(_))) | Ok(None) => {
                    closed = true;
                    break;
                }
                Ok(Some(Ok(_))) => continue,
                Err(_) => break,
            }
        }
        assert!(closed, "expected oversized WebSocket message to close connection");

        server.shutdown();
    }

    #[tokio::test]
    async fn websocket_validates_token_routes_commands_and_revokes_on_regenerate() {
        let bridge = Arc::new(MockBridge::new());
        let server = RemoteServer::start_with_options(
            IpAddr::V4(Ipv4Addr::LOCALHOST),
            0,
            4,
            bridge.clone(),
        )
        .unwrap();
        let info = server.info().unwrap();

        // 1. Valid token with matching Origin connects, receives initial state, and increments connectedCount.
        let good_url = format!("ws://127.0.0.1:{}/ws?t={}", info.port, info.token);
        let mut req = good_url.into_client_request().unwrap();
        req.headers_mut().insert(
            "Origin",
            WsHeaderValue::from_str(&format!("http://127.0.0.1:{}", info.port)).unwrap(),
        );
        let (mut ws, _) = connect_async(req).await.unwrap();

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

        // 2. Send typed nav + volume commands and verify state broadcast.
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
        assert!(bridge.nav_events.lock().unwrap().contains(&NavKey::Right));

        // 3. Regenerating token resets connectedCount to 0 and revokes existing client.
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

    #[tokio::test]
    async fn websocket_throttles_command_flood_per_client() {
        let bridge = Arc::new(MockBridge::new());
        let server = RemoteServer::start_with_options(
            IpAddr::V4(Ipv4Addr::LOCALHOST),
            0,
            4,
            bridge.clone(),
        )
        .unwrap();
        let info = server.info().unwrap();
        let good_url = format!("ws://127.0.0.1:{}/ws?t={}", info.port, info.token);

        let (mut ws, _) = connect_async(&good_url).await.unwrap();
        let _ = tokio::time::timeout(Duration::from_secs(2), ws.next()).await;

        // Send 35 rapid nav commands within milliseconds (limit is 20/sec)
        for _ in 0..35 {
            ws.send(ClientWsMessage::Text(
                r#"{"type":"nav","key":"up"}"#.into(),
            ))
            .await
            .unwrap();
        }

        tokio::time::sleep(Duration::from_millis(150)).await;
        let received = bridge.nav_events.lock().unwrap().len();
        assert!(
            received <= crate::config::WS_CLIENT_MAX_COMMANDS_PER_WINDOW,
            "expected command throttling to cap events at <= {}, got {received}",
            crate::config::WS_CLIENT_MAX_COMMANDS_PER_WINDOW
        );
        assert!(received >= 1, "expected allowed commands to pass through");

        server.shutdown();
    }

    #[tokio::test]
    async fn websocket_routes_clamped_mouse_commands_with_dedicated_pointer_rate_limit() {
        let bridge = Arc::new(MockBridge::new());
        let server = RemoteServer::start_with_options(
            IpAddr::V4(Ipv4Addr::LOCALHOST),
            0,
            4,
            bridge.clone(),
        )
        .unwrap();
        let info = server.info().unwrap();
        let good_url = format!("ws://127.0.0.1:{}/ws?t={}", info.port, info.token);

        let (mut ws, _) = connect_async(&good_url).await.unwrap();
        let _ = tokio::time::timeout(Duration::from_secs(2), ws.next()).await;

        // Send out-of-range mouse_move & mouse_scroll and a valid left click
        ws.send(ClientWsMessage::Text(
            r#"{"type":"mouse_move","dx":999,"dy":-999}"#.into(),
        ))
        .await
        .unwrap();
        ws.send(ClientWsMessage::Text(
            r#"{"type":"mouse_scroll","dy":99}"#.into(),
        ))
        .await
        .unwrap();
        ws.send(ClientWsMessage::Text(
            r#"{"type":"mouse_click","button":"left"}"#.into(),
        ))
        .await
        .unwrap();

        // Burst 110 pointer events (> 90/sec pointer cap) alongside 1 nav command
        for _ in 0..110 {
            ws.send(ClientWsMessage::Text(
                r#"{"type":"mouse_move","dx":3,"dy":-2}"#.into(),
            ))
            .await
            .unwrap();
        }
        ws.send(ClientWsMessage::Text(
            r#"{"type":"nav","key":"select"}"#.into(),
        ))
        .await
        .unwrap();

        tokio::time::sleep(Duration::from_millis(200)).await;

        let moves = bridge.mouse_moves.lock().unwrap();
        let scrolls = bridge.mouse_scrolls.lock().unwrap();
        let clicks = bridge.mouse_clicks.lock().unwrap();
        let navs = bridge.nav_events.lock().unwrap();

        assert!(moves.contains(&(250, -250)), "expected clamped mouse_move (250, -250)");
        assert!(scrolls.contains(&15), "expected clamped mouse_scroll (15)");
        assert_eq!(*clicks, vec![MouseButton::Left]);
        assert!(
            navs.contains(&NavKey::Select),
            "discrete nav command must not be blocked by pointer bucket saturation"
        );
        let total_pointer = moves.len() + scrolls.len();
        assert!(
            total_pointer <= crate::config::WS_CLIENT_MAX_POINTER_EVENTS_PER_WINDOW,
            "pointer stream must be capped at <= {}, got {total_pointer}",
            crate::config::WS_CLIENT_MAX_POINTER_EVENTS_PER_WINDOW
        );
        assert!(
            total_pointer > crate::config::WS_CLIENT_MAX_COMMANDS_PER_WINDOW,
            "pointer stream must allow higher throughput than discrete 20/sec bucket, got {total_pointer}"
        );

        server.shutdown();
    }

    #[tokio::test]
    async fn websocket_routes_settings_toggle_and_sanitized_text_input() {
        let bridge = Arc::new(MockBridge::new());
        let server = RemoteServer::start_with_options(
            IpAddr::V4(Ipv4Addr::LOCALHOST),
            0,
            4,
            bridge.clone(),
        )
        .unwrap();
        let info = server.info().unwrap();
        let good_url = format!("ws://127.0.0.1:{}/ws?t={}", info.port, info.token);

        let (mut ws, _) = connect_async(&good_url).await.unwrap();
        let _ = tokio::time::timeout(Duration::from_secs(2), ws.next()).await;

        ws.send(ClientWsMessage::Text(r#"{"type":"settings_toggle"}"#.into()))
            .await
            .unwrap();
        ws.send(ClientWsMessage::Text(
            r#"{"type":"text_input","text":"MyWifiKey!"}"#.into(),
        ))
        .await
        .unwrap();
        // Control chars should be rejected silently
        ws.send(ClientWsMessage::Text(
            r#"{"type":"text_input","text":"bad\nkey"}"#.into(),
        ))
        .await
        .unwrap();

        let mut saw_settings_open = false;
        let deadline = tokio::time::Instant::now() + Duration::from_secs(2);
        while tokio::time::Instant::now() < deadline {
            match tokio::time::timeout(Duration::from_millis(250), ws.next()).await {
                Ok(Some(Ok(msg))) => {
                    if let Ok(txt) = msg.into_text() {
                        if txt.contains(r#""settingsOpen":true"#) {
                            saw_settings_open = true;
                            break;
                        }
                    }
                }
                _ => break,
            }
        }
        assert!(saw_settings_open, "expected settingsOpen:true in state broadcast");

        tokio::time::sleep(Duration::from_millis(120)).await;
        assert_eq!(*bridge.settings_toggles.lock().unwrap(), 1);
        assert_eq!(
            *bridge.text_inputs.lock().unwrap(),
            vec!["MyWifiKey!".to_string()]
        );

        server.shutdown();
    }

    #[tokio::test]
    async fn public_url_generates_https_qr_and_validates_public_host_and_origin() {
        let bridge = Arc::new(MockBridge::new());
        let server = RemoteServer::start_with_full_options(
            IpAddr::V4(Ipv4Addr::LOCALHOST),
            0,
            4,
            RemoteTunnelMode::Auto,
            Some("https://tv-remote.trycloudflare.com".to_string()),
            bridge,
        )
        .unwrap();
        let info = server.info().unwrap();

        assert_eq!(
            info.url,
            format!("https://tv-remote.trycloudflare.com/?t={}", info.token)
        );
        assert_eq!(
            info.public_url.as_deref(),
            Some("https://tv-remote.trycloudflare.com")
        );
        assert_eq!(
            info.local_url,
            format!("http://127.0.0.1:{}/?t={}", info.port, info.token)
        );
        assert_eq!(info.tunnel_provider.as_deref(), Some("custom"));
        assert_eq!(info.tunnel_status, "ready");
        assert!(info.qr_svg.contains("<svg"));

        // 1. GET / with public Host header succeeds; unknown Host returns 403
        let mut ok_stream = TcpStream::connect(("127.0.0.1", info.port)).await.unwrap();
        let req = "GET / HTTP/1.1\r\nHost: tv-remote.trycloudflare.com\r\nConnection: close\r\n\r\n";
        ok_stream.write_all(req.as_bytes()).await.unwrap();
        let mut ok_buf = Vec::new();
        ok_stream.read_to_end(&mut ok_buf).await.unwrap();
        let ok_resp = String::from_utf8_lossy(&ok_buf);
        assert!(ok_resp.starts_with("HTTP/1.1 200 OK"));

        let mut bad_stream = TcpStream::connect(("127.0.0.1", info.port)).await.unwrap();
        let bad_req = "GET / HTTP/1.1\r\nHost: evil.example\r\nConnection: close\r\n\r\n";
        bad_stream.write_all(bad_req.as_bytes()).await.unwrap();
        let mut bad_buf = Vec::new();
        bad_stream.read_to_end(&mut bad_buf).await.unwrap();
        assert!(String::from_utf8_lossy(&bad_buf).starts_with("HTTP/1.1 403"));

        // 2. WebSocket upgrade with public Host & Origin succeeds; evil Origin returns 403
        let ws_url = format!("ws://127.0.0.1:{}/ws?t={}", info.port, info.token);
        let mut ok_ws_req = ws_url.clone().into_client_request().unwrap();
        ok_ws_req.headers_mut().insert(
            "Host",
            WsHeaderValue::from_static("tv-remote.trycloudflare.com"),
        );
        ok_ws_req.headers_mut().insert(
            "Origin",
            WsHeaderValue::from_static("https://tv-remote.trycloudflare.com"),
        );
        let (mut ws, _) = connect_async(ok_ws_req).await.unwrap();
        let init = tokio::time::timeout(Duration::from_secs(2), ws.next())
            .await
            .unwrap()
            .unwrap()
            .unwrap();
        assert!(init.to_text().unwrap().contains("\"type\":\"state\""));

        let mut bad_ws_req = ws_url.into_client_request().unwrap();
        bad_ws_req.headers_mut().insert(
            "Host",
            WsHeaderValue::from_static("tv-remote.trycloudflare.com"),
        );
        bad_ws_req
            .headers_mut()
            .insert("Origin", WsHeaderValue::from_static("https://evil.example"));
        let err = connect_async(bad_ws_req).await.unwrap_err();
        assert!(err.to_string().contains("403"));

        // 3. /_probe allows loopback Tailscale Funnel Host and blocks arbitrary Host
        let mut probe_ok = TcpStream::connect(("127.0.0.1", info.port)).await.unwrap();
        let probe_req = "GET /_probe HTTP/1.1\r\nHost: tv.tail1234.ts.net:8443\r\nConnection: close\r\n\r\n";
        probe_ok.write_all(probe_req.as_bytes()).await.unwrap();
        let mut probe_ok_buf = Vec::new();
        probe_ok.read_to_end(&mut probe_ok_buf).await.unwrap();
        let probe_ok_resp = String::from_utf8_lossy(&probe_ok_buf);
        assert!(probe_ok_resp.starts_with("HTTP/1.1 200 OK"));
        assert!(probe_ok_resp.contains("dssi-remote:"));

        let mut probe_bad = TcpStream::connect(("127.0.0.1", info.port)).await.unwrap();
        let probe_bad_req =
            "GET /_probe HTTP/1.1\r\nHost: evil.example.com\r\nConnection: close\r\n\r\n";
        probe_bad.write_all(probe_bad_req.as_bytes()).await.unwrap();
        let mut probe_bad_buf = Vec::new();
        probe_bad.read_to_end(&mut probe_bad_buf).await.unwrap();
        assert!(String::from_utf8_lossy(&probe_bad_buf).starts_with("HTTP/1.1 403"));

        server.shutdown();
    }

    #[tokio::test]
    async fn game_hub_routes_gamepads_enforces_slots_and_protects_loopback_assets() {
        use crate::game::protocol::{GameInputPayload, GamePlayersPayload, PadButton};
        use crate::game::GameBridge;

        struct TestGameBridge {
            inputs: Mutex<Vec<GameInputPayload>>,
            players: Mutex<Vec<GamePlayersPayload>>,
        }
        impl GameBridge for TestGameBridge {
            fn on_players_changed(&self, p: GamePlayersPayload) {
                self.players.lock().unwrap().push(p);
            }
            fn on_input(&self, p: GameInputPayload) {
                self.inputs.lock().unwrap().push(p);
            }
        }

        let dir = std::env::temp_dir().join(format!("dssi-srv-games-{}", generate_session_token()));
        let pong_dir = dir.join("pong");
        std::fs::create_dir_all(&pong_dir).unwrap();
        std::fs::write(pong_dir.join("index.html"), "<html>pong</html>").unwrap();
        std::fs::write(
            pong_dir.join("manifest.json"),
            r#"{"id":"pong","name":"Neon Pong","minPlayers":1,"maxPlayers":2,"entry":"index.html"}"#,
        )
        .unwrap();

        let game_bridge = Arc::new(TestGameBridge {
            inputs: Mutex::new(Vec::new()),
            players: Mutex::new(Vec::new()),
        });
        let hub = GameHub::new(Some(dir.canonicalize().unwrap()), game_bridge.clone());
        let cfg = AppConfig {
            remote_bind_addr: IpAddr::V4(Ipv4Addr::LOCALHOST),
            remote_port: 0,
            remote_tunnel: RemoteTunnelMode::Off,
            ..AppConfig::default()
        };

        let server = RemoteServer::start(&cfg, Arc::new(MockBridge::new()), hub.clone()).unwrap();
        let port = server.info().unwrap().port;

        // Before session starts, game asset returns 404
        let mut pre_stream = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
        pre_stream
            .write_all(
                format!("GET /games/pong/index.html HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\r\n")
                    .as_bytes(),
            )
            .await
            .unwrap();
        let mut pre_buf = Vec::new();
        pre_stream.read_to_end(&mut pre_buf).await.unwrap();
        assert!(String::from_utf8_lossy(&pre_buf).starts_with("HTTP/1.1 404"));

        // Start session and verify QR/URL generation
        let active = hub.start_session("pong").unwrap();
        let sess_info = server.game_session_info().unwrap();
        assert_eq!(sess_info.slots.len(), 2);
        assert!(sess_info.slots[0].qr_svg.contains("<svg"));

        // Active game asset + SDK succeed on loopback, but proxied requests return 403
        let mut asset_ok = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
        asset_ok
            .write_all(
                format!("GET /games/pong/index.html HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\r\n")
                    .as_bytes(),
            )
            .await
            .unwrap();
        let mut asset_buf = Vec::new();
        asset_ok.read_to_end(&mut asset_buf).await.unwrap();
        let asset_resp = String::from_utf8_lossy(&asset_buf);
        assert!(asset_resp.starts_with("HTTP/1.1 200 OK"));
        assert!(asset_resp.contains("<html>pong</html>"));
        assert!(
            asset_resp.contains(&format!("script-src http://127.0.0.1:{port}")),
            "expected explicit loopback origin in game CSP, got: {asset_resp}"
        );
        assert!(
            !asset_resp.contains("script-src 'self'"),
            "opaque-origin sandbox iframe must not rely on 'self' CSP"
        );

        let mut proxied = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
        proxied
            .write_all(
                format!(
                    "GET /games/_sdk/dssi-game-sdk.js HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nX-Forwarded-For: 1.2.3.4\r\nConnection: close\r\n\r\n"
                )
                .as_bytes(),
            )
            .await
            .unwrap();
        let mut proxied_buf = Vec::new();
        proxied.read_to_end(&mut proxied_buf).await.unwrap();
        assert!(String::from_utf8_lossy(&proxied_buf).starts_with("HTTP/1.1 403"));

        // Connect P1 and P2 gamepads; 3rd gamepad receives slot_taken
        let ws1_url = format!("ws://127.0.0.1:{port}/game/ws?t={}&s=1", active.token);
        let ws2_url = format!("ws://127.0.0.1:{port}/game/ws?t={}&s=2", active.token);
        let ws3_url = format!("ws://127.0.0.1:{port}/game/ws?t={}&s=0", active.token);

        let (mut ws1, _) = connect_async(&ws1_url).await.unwrap();
        let joined1 = ws1.next().await.unwrap().unwrap().into_text().unwrap();
        assert!(joined1.contains(r#""type":"joined""#) && joined1.contains(r#""slot":1"#));

        let (mut ws2, _) = connect_async(&ws2_url).await.unwrap();
        let joined2 = ws2.next().await.unwrap().unwrap().into_text().unwrap();
        assert!(joined2.contains(r#""slot":2"#));

        let (mut ws3, _) = connect_async(&ws3_url).await.unwrap();
        let taken = ws3.next().await.unwrap().unwrap().into_text().unwrap();
        assert!(taken.contains(r#""type":"slot_taken""#));

        // Send button + out-of-range axis from P1, vibrate P1, and end session
        ws1.send(ClientWsMessage::Text(
            r#"{"type":"button","button":"a","pressed":true}"#.into(),
        ))
        .await
        .unwrap();
        ws1.send(ClientWsMessage::Text(
            r#"{"type":"axis","x":9.5,"y":-4.0}"#.into(),
        ))
        .await
        .unwrap();

        tokio::time::sleep(Duration::from_millis(80)).await;
        {
            let inputs = game_bridge.inputs.lock().unwrap();
            assert_eq!(inputs.len(), 2);
            assert_eq!(inputs[0].button, Some(PadButton::A));
            assert_eq!(inputs[1].x, Some(1.0));
            assert_eq!(inputs[1].y, Some(-1.0));
        }

        hub.vibrate(1, 9999).unwrap();
        let vib = tokio::time::timeout(Duration::from_secs(2), ws1.next())
            .await
            .unwrap()
            .unwrap()
            .unwrap()
            .into_text()
            .unwrap();
        assert_eq!(vib.as_str(), r#"{"ms":600,"pattern":[600],"type":"vibrate"}"#);

        hub.set_pad_hud(1, "SCORE 42\n".to_string(), Some("#32D74B".to_string()))
            .unwrap();
        let hud_msg = tokio::time::timeout(Duration::from_secs(2), ws1.next())
            .await
            .unwrap()
            .unwrap()
            .unwrap()
            .into_text()
            .unwrap();
        assert!(hud_msg.contains(r#""type":"hud""#) && hud_msg.contains("SCORE 42") && hud_msg.contains("#32d74b"));

        hub.set_controller(
            2,
            crate::game::registry::ControllerSpec {
                stick: crate::game::registry::StickKind::Joystick,
                buttons: vec![PadButton::A, PadButton::B],
                labels: [("a".to_string(), "BOOST".to_string())].into_iter().collect(),
            },
        )
        .unwrap();
        let ctrl_msg = tokio::time::timeout(Duration::from_secs(2), ws2.next())
            .await
            .unwrap()
            .unwrap()
            .unwrap()
            .into_text()
            .unwrap();
        assert!(ctrl_msg.contains(r#""type":"controller""#) && ctrl_msg.contains("BOOST"));

        hub.end_session();
        let ended = tokio::time::timeout(Duration::from_secs(2), ws2.next())
            .await
            .unwrap()
            .unwrap()
            .unwrap()
            .into_text()
            .unwrap();
        assert_eq!(ended.as_str(), r#"{"type":"ended"}"#);

        server.shutdown();
        let _ = std::fs::remove_dir_all(&dir);
    }
}
