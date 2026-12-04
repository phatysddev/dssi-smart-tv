use crate::config::{
    NETFLIX_CDP_ATTACH_TIMEOUT, NETFLIX_CDP_IO_TIMEOUT, NETFLIX_CDP_POLL_INTERVAL,
};
use futures_util::{SinkExt, StreamExt};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};
use tokio::time::timeout;
use tokio_tungstenite::connect_async;
use tokio_tungstenite::tungstenite::Message as WsMessage;

/// Embedded 10-foot Spatial Navigation engine injected strictly into `https://*.netflix.com/*`.
pub const NETFLIX_SPATIAL_NAV_JS: &str = include_str!("assets/netflix_spatial_nav.js");

/// Embedded YouTube TV search-keyboard language restrictor (Thai + English only)
/// injected strictly into `https://*.youtube.com/*`.
pub const YOUTUBE_KEYBOARD_LANG_JS: &str = include_str!("assets/youtube_keyboard_lang.js");

/// Filename written by Chrome inside `--user-data-dir` when `--remote-debugging-port=0` is passed.
pub const DEVTOOLS_ACTIVE_PORT_FILE: &str = "DevToolsActivePort";

const CDP_LOOPBACK_HOST: &str = "127.0.0.1";
const CDP_BROWSER_PATH_PREFIX: &str = "/devtools/browser/";
const MAX_DEVTOOLS_PATH_LEN: usize = 256;

/// Handle to the background loopback CDP session injecting Netflix Spatial Navigation.
/// Dropping or calling `stop()` signals the background worker to exit cleanly.
pub struct NetflixNavSession {
    cancel: Arc<AtomicBool>,
}

impl NetflixNavSession {
    pub fn stop(&self) {
        self.cancel.store(true, Ordering::SeqCst);
    }
}

impl Drop for NetflixNavSession {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Removes any stale `DevToolsActivePort` left inside the isolated Chrome profile before launch
/// so we never attach to an old port from a previous run.
pub fn remove_stale_devtools_port_file(profile_dir: &Path) {
    let _ = fs::remove_file(profile_dir.join(DEVTOOLS_ACTIVE_PORT_FILE));
}

/// Parses Chrome's `DevToolsActivePort` file (`<port>\n/devtools/browser/<uuid>`).
/// Strictly validates the port (`> 0`) and browser WebSocket path characters.
pub fn parse_devtools_active_port(content: &str) -> Option<(u16, String)> {
    let mut lines = content.lines().map(str::trim).filter(|l| !l.is_empty());
    let port_str = lines.next()?;
    let ws_path = lines.next()?;

    let port = port_str.parse::<u16>().ok()?;
    if port == 0 {
        return None;
    }

    if !is_safe_devtools_browser_path(ws_path) {
        return None;
    }

    Some((port, ws_path.to_string()))
}

fn is_safe_devtools_browser_path(path: &str) -> bool {
    if !path.starts_with(CDP_BROWSER_PATH_PREFIX)
        || path.len() <= CDP_BROWSER_PATH_PREFIX.len()
        || path.len() > MAX_DEVTOOLS_PATH_LEN
    {
        return false;
    }
    if path.contains("..") {
        return false;
    }
    path.bytes()
        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'/' | b'-' | b'_' | b'.'))
}

/// Builds a strictly loopback (`127.0.0.1`) CDP WebSocket URL. Never targets a non-loopback host.
pub fn build_loopback_cdp_url(port: u16, ws_path: &str) -> Option<String> {
    if port == 0 || !is_safe_devtools_browser_path(ws_path) {
        return None;
    }
    Some(format!("ws://{CDP_LOOPBACK_HOST}:{port}{ws_path}"))
}

fn is_https_domain(url: &str, root_domain: &str) -> bool {
    let trimmed = url.trim();
    let Some(rest) = trimmed.strip_prefix("https://") else {
        return false;
    };
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    if authority.is_empty() || authority.contains('@') {
        return false;
    }
    let host = authority.split(':').next().unwrap_or("").to_ascii_lowercase();
    host == root_domain
        || (host.len() > root_domain.len() + 1
            && host.ends_with(root_domain)
            && host.as_bytes()[host.len() - root_domain.len() - 1] == b'.')
}

/// Returns `true` strictly for `https://netflix.com` or `https://<subdomain>.netflix.com` URLs.
pub fn is_netflix_url(url: &str) -> bool {
    is_https_domain(url, "netflix.com")
}

/// Returns `true` strictly for `https://youtube.com` or `https://<subdomain>.youtube.com` URLs.
pub fn is_youtube_url(url: &str) -> bool {
    is_https_domain(url, "youtube.com")
}

/// Returns `true` for page targets we should attach to so `Page.addScriptToEvaluateOnNewDocument`
/// is registered before or during navigation to a matched origin (initial blank tab or matching origin).
fn should_attach_url_for(url: &str, url_matcher: fn(&str) -> bool) -> bool {
    let trimmed = url.trim();
    trimmed.is_empty() || trimmed == "about:blank" || url_matcher(trimmed)
}

fn start_cdp_session(
    thread_name: &str,
    log_tag: &'static str,
    profile_dir: PathBuf,
    url_matcher: fn(&str) -> bool,
    script_source: &'static str,
) -> NetflixNavSession {
    let cancel = Arc::new(AtomicBool::new(false));
    let cancel_worker = Arc::clone(&cancel);

    let _ = thread::Builder::new()
        .name(thread_name.to_string())
        .spawn(move || {
            let runtime = match tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
            {
                Ok(rt) => rt,
                Err(err) => {
                    eprintln!("[{log_tag}] Failed to create tokio runtime: {err}");
                    return;
                }
            };

            runtime.block_on(async move {
                run_cdp_injector_loop(profile_dir, cancel_worker, url_matcher, script_source).await;
            });
        });

    NetflixNavSession { cancel }
}

/// Starts a background loopback CDP worker that waits for `<profile_dir>/DevToolsActivePort`,
/// connects strictly over `127.0.0.1`, and injects the 10-foot Spatial Navigation engine into
/// `https://*.netflix.com/*` pages without modifying User-Agent or Widevine DRM.
pub fn start_netflix_cdp_session(profile_dir: PathBuf) -> NetflixNavSession {
    start_cdp_session(
        "dssi-netflix-cdp",
        "netflix-nav",
        profile_dir,
        is_netflix_url,
        NETFLIX_SPATIAL_NAV_JS,
    )
}

/// Starts a background loopback CDP worker that waits for `<profile_dir>/DevToolsActivePort`,
/// connects strictly over `127.0.0.1`, and injects the Thai/English keyboard language guard into
/// `https://*.youtube.com/*` pages.
pub fn start_youtube_keyboard_cdp_session(profile_dir: PathBuf) -> NetflixNavSession {
    start_cdp_session(
        "dssi-youtube-cdp",
        "youtube-nav",
        profile_dir,
        is_youtube_url,
        YOUTUBE_KEYBOARD_LANG_JS,
    )
}

async fn run_cdp_injector_loop(
    profile_dir: PathBuf,
    cancel: Arc<AtomicBool>,
    url_matcher: fn(&str) -> bool,
    script_source: &'static str,
) {
    let Some(ws_url) = wait_for_devtools_ws_url(&profile_dir, &cancel).await else {
        return;
    };

    // Chrome may create DevToolsActivePort a moment before accepting WebSocket connections;
    // retry loopback connection briefly until ready or cancelled.
    let deadline = Instant::now() + NETFLIX_CDP_ATTACH_TIMEOUT;
    let ws_stream = loop {
        if cancel.load(Ordering::Relaxed) || Instant::now() >= deadline {
            return;
        }
        match timeout(NETFLIX_CDP_IO_TIMEOUT, connect_async(&ws_url)).await {
            Ok(Ok((stream, _))) => break stream,
            _ => {
                tokio::time::sleep(NETFLIX_CDP_POLL_INTERVAL).await;
            }
        }
    };

    let (mut sink, mut stream) = ws_stream.split();
    let mut next_id: u64 = 1;

    // Enable target discovery & flattened auto-attach, and query existing targets.
    if send_cdp_command(
        &mut sink,
        &mut next_id,
        None,
        "Target.setDiscoverTargets",
        json!({ "discover": true }),
    )
    .await
    .is_none()
    {
        return;
    }
    let _ = send_cdp_command(
        &mut sink,
        &mut next_id,
        None,
        "Target.setAutoAttach",
        json!({
            "autoAttach": true,
            "waitForDebuggerOnStart": false,
            "flatten": true
        }),
    )
    .await;
    let get_targets_id =
        send_cdp_command(&mut sink, &mut next_id, None, "Target.getTargets", json!({})).await;

    let mut attach_requested: HashSet<String> = HashSet::new();
    let mut target_to_session: HashMap<String, String> = HashMap::new();
    let mut injected_new_doc: HashSet<String> = HashSet::new();
    let mut evaluated_targets: HashSet<String> = HashSet::new();

    while !cancel.load(Ordering::Relaxed) {
        let next_msg = timeout(Duration::from_millis(250), stream.next()).await;
        let msg = match next_msg {
            Ok(Some(Ok(WsMessage::Text(text)))) => text,
            Ok(Some(Ok(WsMessage::Close(_)))) | Ok(None) | Ok(Some(Err(_))) => break,
            Ok(Some(Ok(_))) | Err(_) => continue,
        };

        let Ok(val) = serde_json::from_str::<Value>(msg.as_str()) else {
            continue;
        };

        // Handle response to Target.getTargets
        if let (Some(resp_id), Some(expected_id)) = (val.get("id").and_then(Value::as_u64), get_targets_id) {
            if resp_id == expected_id {
                if let Some(infos) = val
                    .pointer("/result/targetInfos")
                    .and_then(Value::as_array)
                {
                    for info in infos {
                        let target_type = info.get("type").and_then(Value::as_str).unwrap_or("");
                        let target_id = info.get("targetId").and_then(Value::as_str).unwrap_or("");
                        let url = info.get("url").and_then(Value::as_str).unwrap_or("");

                        if target_type == "page"
                            && !target_id.is_empty()
                            && should_attach_url_for(url, url_matcher)
                            && attach_requested.insert(target_id.to_string())
                        {
                            let _ = send_cdp_command(
                                &mut sink,
                                &mut next_id,
                                None,
                                "Target.attachToTarget",
                                json!({ "targetId": target_id, "flatten": true }),
                            )
                            .await;
                        }
                    }
                }
            }
            continue;
        }

        let Some(method) = val.get("method").and_then(Value::as_str) else {
            continue;
        };
        let Some(params) = val.get("params") else {
            continue;
        };

        match method {
            "Target.attachedToTarget" => {
                let session_id = params.get("sessionId").and_then(Value::as_str).unwrap_or("");
                let target_type = params
                    .pointer("/targetInfo/type")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let target_id = params
                    .pointer("/targetInfo/targetId")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let url = params
                    .pointer("/targetInfo/url")
                    .and_then(Value::as_str)
                    .unwrap_or("");

                if session_id.is_empty() || target_type != "page" {
                    continue;
                }

                if !should_attach_url_for(url, url_matcher) {
                    let _ = send_cdp_command(
                        &mut sink,
                        &mut next_id,
                        None,
                        "Target.detachFromTarget",
                        json!({ "sessionId": session_id }),
                    )
                    .await;
                    continue;
                }

                if !target_id.is_empty() {
                    target_to_session.insert(target_id.to_string(), session_id.to_string());
                }

                if injected_new_doc.insert(session_id.to_string()) {
                    let _ =
                        send_cdp_command(&mut sink, &mut next_id, Some(session_id), "Page.enable", json!({}))
                            .await;
                    let _ = send_cdp_command(
                        &mut sink,
                        &mut next_id,
                        Some(session_id),
                        "Page.addScriptToEvaluateOnNewDocument",
                        json!({ "source": script_source }),
                    )
                    .await;
                }

                if url_matcher(url) && evaluated_targets.insert(session_id.to_string()) {
                    let _ = send_cdp_command(
                        &mut sink,
                        &mut next_id,
                        Some(session_id),
                        "Runtime.evaluate",
                        json!({
                            "expression": script_source,
                            "awaitPromise": false,
                            "returnByValue": false
                        }),
                    )
                    .await;
                }
            }
            "Target.targetCreated" | "Target.targetInfoChanged" => {
                let target_type = params
                    .pointer("/targetInfo/type")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let target_id = params
                    .pointer("/targetInfo/targetId")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let url = params
                    .pointer("/targetInfo/url")
                    .and_then(Value::as_str)
                    .unwrap_or("");

                if target_type != "page" || target_id.is_empty() {
                    continue;
                }

                if !should_attach_url_for(url, url_matcher) {
                    if let Some(session_id) = target_to_session.remove(target_id) {
                        let _ = send_cdp_command(
                            &mut sink,
                            &mut next_id,
                            None,
                            "Target.detachFromTarget",
                            json!({ "sessionId": session_id }),
                        )
                        .await;
                    }
                    continue;
                }

                if let Some(session_id) = target_to_session.get(target_id).cloned() {
                    if url_matcher(url) && evaluated_targets.insert(session_id.clone()) {
                        let _ = send_cdp_command(
                            &mut sink,
                            &mut next_id,
                            Some(&session_id),
                            "Runtime.evaluate",
                            json!({
                                "expression": script_source,
                                "awaitPromise": false,
                                "returnByValue": false
                            }),
                        )
                        .await;
                    }
                } else if attach_requested.insert(target_id.to_string()) {
                    let _ = send_cdp_command(
                        &mut sink,
                        &mut next_id,
                        None,
                        "Target.attachToTarget",
                        json!({ "targetId": target_id, "flatten": true }),
                    )
                    .await;
                }
            }
            "Target.detachedFromTarget" => {
                if let Some(sid) = params.get("sessionId").and_then(Value::as_str) {
                    injected_new_doc.remove(sid);
                    evaluated_targets.remove(sid);
                    target_to_session.retain(|_, v| v != sid);
                }
            }
            _ => {}
        }
    }

    let _ = sink.close().await;
}

async fn send_cdp_command<S>(
    sink: &mut S,
    next_id: &mut u64,
    session_id: Option<&str>,
    method: &str,
    params: Value,
) -> Option<u64>
where
    S: futures_util::Sink<WsMessage> + Unpin,
{
    let id = *next_id;
    *next_id += 1;
    let mut msg = json!({
        "id": id,
        "method": method,
        "params": params,
    });
    if let Some(sid) = session_id {
        msg["sessionId"] = Value::String(sid.to_string());
    }
    let payload = serde_json::to_string(&msg).ok()?;
    timeout(NETFLIX_CDP_IO_TIMEOUT, sink.send(WsMessage::Text(payload.into())))
        .await
        .ok()?
        .ok()?;
    Some(id)
}

async fn wait_for_devtools_ws_url(profile_dir: &Path, cancel: &AtomicBool) -> Option<String> {
    let port_file = profile_dir.join(DEVTOOLS_ACTIVE_PORT_FILE);
    let deadline = Instant::now() + NETFLIX_CDP_ATTACH_TIMEOUT;

    while !cancel.load(Ordering::Relaxed) && Instant::now() < deadline {
        if let Ok(content) = fs::read_to_string(&port_file) {
            if let Some((port, ws_path)) = parse_devtools_active_port(&content) {
                if let Some(url) = build_loopback_cdp_url(port, &ws_path) {
                    return Some(url);
                }
            }
        }
        tokio::time::sleep(NETFLIX_CDP_POLL_INTERVAL).await;
    }

    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::extract::ws::{Message as AxumWsMessage, WebSocket, WebSocketUpgrade};
    use axum::response::IntoResponse;
    use axum::routing::get;
    use axum::Router;
    use std::env;
    use std::sync::Mutex;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn parses_valid_devtools_active_port_and_rejects_malicious_paths() {
        let valid = "41235\n/devtools/browser/a1b2c3d4-5678-90ab-cdef-1234567890ab\n";
        let (port, path) = parse_devtools_active_port(valid).unwrap();
        assert_eq!(port, 41235);
        assert_eq!(path, "/devtools/browser/a1b2c3d4-5678-90ab-cdef-1234567890ab");
        assert_eq!(
            build_loopback_cdp_url(port, &path).as_deref(),
            Some("ws://127.0.0.1:41235/devtools/browser/a1b2c3d4-5678-90ab-cdef-1234567890ab")
        );

        // Rejects port 0, missing path, traversal, and foreign hosts/query injection
        assert!(parse_devtools_active_port("0\n/devtools/browser/abc").is_none());
        assert!(parse_devtools_active_port("not-a-port\n/devtools/browser/abc").is_none());
        assert!(parse_devtools_active_port("9222\n").is_none());
        assert!(parse_devtools_active_port("9222\n/devtools/page/abc").is_none());
        assert!(parse_devtools_active_port("9222\n/devtools/browser/../evil").is_none());
        assert!(parse_devtools_active_port("9222\n/devtools/browser/abc?x=1").is_none());
        assert!(build_loopback_cdp_url(0, "/devtools/browser/abc").is_none());
        assert!(build_loopback_cdp_url(9222, "@evil.com/devtools/browser/abc").is_none());
    }

    #[test]
    fn netflix_url_matcher_strictly_scopes_to_https_netflix_domains() {
        assert!(is_netflix_url("https://www.netflix.com"));
        assert!(is_netflix_url("https://www.netflix.com/browse"));
        assert!(is_netflix_url("https://www.netflix.com/watch/80192098"));
        assert!(is_netflix_url("https://netflix.com/login"));
        assert!(is_netflix_url("https://help.netflix.com/th/node/123"));

        // Must reject non-HTTPS, spoofing subdomains, and unrelated sites
        assert!(!is_netflix_url("http://www.netflix.com/browse"));
        assert!(!is_netflix_url("https://netflix.com.evil.test/browse"));
        assert!(!is_netflix_url("https://evilnetflix.com/browse"));
        assert!(!is_netflix_url("https://evil.test/?next=https://www.netflix.com"));
        assert!(!is_netflix_url("https://user@www.netflix.com/browse"));
        assert!(!is_netflix_url("javascript:alert(1)"));
        assert!(!is_netflix_url("https://www.youtube.com/tv"));

        // Initial tab attachment permits empty/about:blank and Netflix only
        assert!(should_attach_url_for("", is_netflix_url));
        assert!(should_attach_url_for("about:blank", is_netflix_url));
        assert!(should_attach_url_for("https://www.netflix.com/browse", is_netflix_url));
        assert!(!should_attach_url_for("https://www.youtube.com/tv", is_netflix_url));
    }

    #[test]
    fn spatial_nav_script_includes_required_security_and_ux_invariants() {
        assert!(NETFLIX_SPATIAL_NAV_JS.contains("window.__DSSI_NETFLIX_SPATIAL_NAV__"));
        assert!(NETFLIX_SPATIAL_NAV_JS.contains("netflix\\.com"));
        assert!(NETFLIX_SPATIAL_NAV_JS.contains("getBoundingClientRect"));
        assert!(NETFLIX_SPATIAL_NAV_JS.contains("scrollIntoView"));
        assert!(NETFLIX_SPATIAL_NAV_JS.contains("[data-uia*='skip']"));
        assert!(NETFLIX_SPATIAL_NAV_JS.contains("[data-uia*='next-episode']"));
        assert!(NETFLIX_SPATIAL_NAV_JS.contains(".previewModal--wrapper"));
        assert!(NETFLIX_SPATIAL_NAV_JS.contains("[role='dialog']"));
        assert!(NETFLIX_SPATIAL_NAV_JS.contains("handleNext"));
        assert!(NETFLIX_SPATIAL_NAV_JS.contains("handlePrev"));
    }

    #[test]
    fn youtube_url_matcher_strictly_scopes_to_https_youtube_domains() {
        assert!(is_youtube_url("https://www.youtube.com/tv"));
        assert!(is_youtube_url("https://youtube.com/tv"));
        assert!(is_youtube_url("https://m.youtube.com/results?search_query=test"));

        assert!(!is_youtube_url("http://www.youtube.com/tv"));
        assert!(!is_youtube_url("https://youtube.com.evil.test/tv"));
        assert!(!is_youtube_url("https://evilyoutube.com/tv"));
        assert!(!is_youtube_url("https://user@www.youtube.com/tv"));
        assert!(!is_youtube_url("https://www.netflix.com/browse"));

        assert!(should_attach_url_for("", is_youtube_url));
        assert!(should_attach_url_for("about:blank", is_youtube_url));
        assert!(should_attach_url_for("https://www.youtube.com/tv", is_youtube_url));
        assert!(!should_attach_url_for("https://www.netflix.com/browse", is_youtube_url));
    }

    #[test]
    fn youtube_keyboard_lang_script_includes_required_invariants() {
        assert!(YOUTUBE_KEYBOARD_LANG_JS.contains("__dssiYoutubeKeyboardLangInstalled"));
        assert!(YOUTUBE_KEYBOARD_LANG_JS.contains("youtube\\.com"));
        assert!(YOUTUBE_KEYBOARD_LANG_JS.contains("search-menu-languages-key"));
        assert!(YOUTUBE_KEYBOARD_LANG_JS.contains("DssiFilteredMap"));
        assert!(YOUTUBE_KEYBOARD_LANG_JS.contains("\"th\""));
        assert!(YOUTUBE_KEYBOARD_LANG_JS.contains("\"en\""));
        assert!(YOUTUBE_KEYBOARD_LANG_JS.contains("th-TH"));
        assert!(YOUTUBE_KEYBOARD_LANG_JS.contains("MutationObserver"));
    }

    async fn assert_cdp_injector_scopes_to_target(
        allowed_target_id: &'static str,
        allowed_target_url: &'static str,
        start_fn: fn(PathBuf) -> NetflixNavSession,
    ) {
        type RecordedCalls = Arc<Mutex<Vec<(Option<String>, String)>>>;

        let recorded_methods: RecordedCalls = Arc::new(Mutex::new(Vec::new()));
        let recorded_for_srv = Arc::clone(&recorded_methods);

        async fn mock_cdp_ws(
            ws: WebSocketUpgrade,
            recorded: RecordedCalls,
            allowed_tid: &'static str,
            allowed_url: &'static str,
        ) -> impl IntoResponse {
            ws.on_upgrade(move |socket| {
                handle_mock_cdp(socket, recorded, allowed_tid, allowed_url)
            })
        }

        async fn handle_mock_cdp(
            mut socket: WebSocket,
            recorded: RecordedCalls,
            allowed_tid: &'static str,
            allowed_url: &'static str,
        ) {
            while let Some(Ok(AxumWsMessage::Text(txt))) = socket.recv().await {
                let Ok(v) = serde_json::from_str::<Value>(txt.as_str()) else {
                    continue;
                };
                let id = v.get("id").and_then(Value::as_u64).unwrap_or(0);
                let method = v
                    .get("method")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string();
                let session_id = v
                    .get("sessionId")
                    .and_then(Value::as_str)
                    .map(ToString::to_string);

                recorded.lock().unwrap().push((session_id.clone(), method.clone()));

                if method == "Target.getTargets" {
                    let resp = json!({
                        "id": id,
                        "result": {
                            "targetInfos": [
                                {
                                    "targetId": allowed_tid,
                                    "type": "page",
                                    "url": allowed_url
                                },
                                {
                                    "targetId": "T_OTHER",
                                    "type": "page",
                                    "url": "https://example.com"
                                }
                            ]
                        }
                    });
                    let _ = socket
                        .send(AxumWsMessage::Text(resp.to_string().into()))
                        .await;
                } else if method == "Target.attachToTarget" {
                    let tid = v
                        .pointer("/params/targetId")
                        .and_then(Value::as_str)
                        .unwrap_or("");
                    let sid = format!("S_{tid}");
                    let url = if tid == allowed_tid {
                        allowed_url
                    } else {
                        "https://example.com"
                    };
                    let attached = json!({
                        "method": "Target.attachedToTarget",
                        "params": {
                            "sessionId": sid,
                            "targetInfo": {
                                "targetId": tid,
                                "type": "page",
                                "url": url
                            }
                        }
                    });
                    let _ = socket
                        .send(AxumWsMessage::Text(attached.to_string().into()))
                        .await;
                } else {
                    let ok = json!({ "id": id, "result": {} });
                    let _ = socket
                        .send(AxumWsMessage::Text(ok.to_string().into()))
                        .await;
                }
            }
        }

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let app = Router::new().route(
            "/devtools/browser/test-session",
            get(move |ws: WebSocketUpgrade| {
                mock_cdp_ws(ws, Arc::clone(&recorded_for_srv), allowed_target_id, allowed_target_url)
            }),
        );
        let server_task = tokio::spawn(async move {
            let _ = axum::serve(listener, app).await;
        });

        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let temp_profile = env::temp_dir().join(format!("dssi_cdp_test_{allowed_target_id}_{nanos}"));
        fs::create_dir_all(&temp_profile).unwrap();
        fs::write(
            temp_profile.join(DEVTOOLS_ACTIVE_PORT_FILE),
            format!("{port}\n/devtools/browser/test-session\n"),
        )
        .unwrap();

        let session = start_fn(temp_profile.clone());
        let expected_sid = format!("S_{allowed_target_id}");

        let deadline = Instant::now() + Duration::from_secs(3);
        loop {
            let has_both = {
                let logs = recorded_methods.lock().unwrap();
                logs.iter().any(|(sid, m)| {
                    sid.as_deref() == Some(expected_sid.as_str())
                        && m == "Page.addScriptToEvaluateOnNewDocument"
                }) && logs.iter().any(|(sid, m)| {
                    sid.as_deref() == Some(expected_sid.as_str()) && m == "Runtime.evaluate"
                })
            };
            if has_both || Instant::now() >= deadline {
                break;
            }
            tokio::time::sleep(Duration::from_millis(40)).await;
        }

        session.stop();
        server_task.abort();
        let _ = fs::remove_dir_all(&temp_profile);

        let logs = recorded_methods.lock().unwrap();
        assert!(logs.iter().any(|(sid, m)| {
            sid.as_deref() == Some(expected_sid.as_str())
                && m == "Page.addScriptToEvaluateOnNewDocument"
        }));
        assert!(logs.iter().any(|(sid, m)| {
            sid.as_deref() == Some(expected_sid.as_str()) && m == "Runtime.evaluate"
        }));
        assert!(
            !logs
                .iter()
                .any(|(sid, _)| sid.as_deref() == Some("S_T_OTHER")),
            "must NEVER inject script into non-allowed target"
        );
    }

    #[tokio::test]
    async fn cdp_injector_attaches_over_loopback_and_injects_only_into_netflix_targets() {
        assert_cdp_injector_scopes_to_target(
            "T_NETFLIX",
            "https://www.netflix.com/browse",
            start_netflix_cdp_session,
        )
        .await;
    }

    #[tokio::test]
    async fn cdp_injector_attaches_over_loopback_and_injects_only_into_youtube_targets() {
        assert_cdp_injector_scopes_to_target(
            "T_YOUTUBE",
            "https://www.youtube.com/tv",
            start_youtube_keyboard_cdp_session,
        )
        .await;
    }
}
