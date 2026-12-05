use crate::config::{
    validate_executable_file, RemoteTunnelMode, TUNNEL_SIGKILL_POLL_INTERVAL,
    TUNNEL_SIGKILL_TIMEOUT, TUNNEL_SIGTERM_POLL_INTERVAL, TUNNEL_SIGTERM_TIMEOUT,
    TUNNEL_STARTUP_TIMEOUT,
};
use crate::launcher::chrome::sanitize_child_env;
use crate::launcher::spawner::spawn_managed_child;
use serde_json::Value;
use std::collections::HashSet;
use std::env;
use std::io::{BufRead, BufReader, Read};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TunnelProvider {
    Cloudflare,
    Tailscale,
    Custom,
}

impl TunnelProvider {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Cloudflare => "cloudflare",
            Self::Tailscale => "tailscale",
            Self::Custom => "custom",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TunnelStatus {
    Ready,
    Connecting,
    Disabled,
    Unavailable,
}

impl TunnelStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Ready => "ready",
            Self::Connecting => "connecting",
            Self::Disabled => "disabled",
            Self::Unavailable => "unavailable",
        }
    }
}

/// Manages an optional background public tunnel (`cloudflared` or `tailscale funnel`)
/// so the Mobile Web Remote can be scanned from outside the local Wi-Fi network.
pub struct RemoteTunnel {
    stop_flag: Arc<AtomicBool>,
    child: Arc<Mutex<Option<Child>>>,
    worker: Mutex<Option<JoinHandle<()>>>,
}

impl RemoteTunnel {
    /// Starts the requested public tunnel provider in a background thread (non-blocking).
    /// Calls `on_update` whenever the public endpoint becomes ready or unavailable.
    pub fn start<F>(
        mode: RemoteTunnelMode,
        local_port: u16,
        probe_id: Option<String>,
        on_update: F,
    ) -> Self
    where
        F: Fn(Option<(String, TunnelProvider)>, TunnelStatus) + Send + Sync + 'static,
    {
        let stop_flag = Arc::new(AtomicBool::new(false));
        let child: Arc<Mutex<Option<Child>>> = Arc::new(Mutex::new(None));

        if mode == RemoteTunnelMode::Off {
            on_update(None, TunnelStatus::Disabled);
            return Self {
                stop_flag,
                child,
                worker: Mutex::new(None),
            };
        }

        let stop_ref = Arc::clone(&stop_flag);
        let child_ref = Arc::clone(&child);
        let worker = thread::Builder::new()
            .name("dssi-remote-tunnel".to_string())
            .spawn(move || {
                run_tunnel_supervisor(mode, local_port, probe_id, stop_ref, child_ref, on_update);
            })
            .ok();

        Self {
            stop_flag,
            child,
            worker: Mutex::new(worker),
        }
    }

    /// Terminates any active tunnel child process cleanly without leaving orphans (`NFR-3`).
    pub fn stop(&self) {
        self.stop_flag.store(true, Ordering::SeqCst);

        if let Some(mut active_child) = self
            .child
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .take()
        {
            stop_child_gracefully(&mut active_child);
        }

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

impl Drop for RemoteTunnel {
    fn drop(&mut self) {
        self.stop();
    }
}

fn run_tunnel_supervisor<F>(
    mode: RemoteTunnelMode,
    local_port: u16,
    probe_id: Option<String>,
    stop_flag: Arc<AtomicBool>,
    child_slot: Arc<Mutex<Option<Child>>>,
    on_update: F,
) where
    F: Fn(Option<(String, TunnelProvider)>, TunnelStatus) + Send + Sync + 'static,
{
    if matches!(mode, RemoteTunnelMode::Auto | RemoteTunnelMode::Tailscale) {
        if let Some(inspect) = inspect_tailscale_funnel(local_port) {
            if let Some(url) = inspect.existing_url {
                on_update(Some((url, TunnelProvider::Tailscale)), TunnelStatus::Ready);
                while !stop_flag.load(Ordering::SeqCst) {
                    thread::sleep(Duration::from_millis(250));
                }
                return;
            }
        } else if let Some(ref pid) = probe_id {
            // Non-operator users (e.g. kiosk user `smarttv`) cannot call `tailscale funnel status --json`,
            // so read `Self.DNSName` via `tailscale status --json` and verify Funnel end-to-end via `/_probe`.
            thread::sleep(Duration::from_millis(150));
            for attempt in 0..3 {
                if stop_flag.load(Ordering::SeqCst) {
                    return;
                }
                if let Some(dns_name) = query_tailscale_dns_name() {
                    if let Some(url) = probe_tailscale_funnel_url(&dns_name, pid) {
                        on_update(Some((url, TunnelProvider::Tailscale)), TunnelStatus::Ready);
                        while !stop_flag.load(Ordering::SeqCst) {
                            thread::sleep(Duration::from_millis(250));
                        }
                        return;
                    }
                }
                if attempt < 2 {
                    for _ in 0..6 {
                        if stop_flag.load(Ordering::SeqCst) {
                            return;
                        }
                        thread::sleep(Duration::from_millis(250));
                    }
                }
            }
        }
    }

    let providers: &[TunnelProvider] = match mode {
        RemoteTunnelMode::Auto => &[TunnelProvider::Cloudflare, TunnelProvider::Tailscale],
        RemoteTunnelMode::Cloudflare => &[TunnelProvider::Cloudflare],
        RemoteTunnelMode::Tailscale => &[TunnelProvider::Tailscale],
        RemoteTunnelMode::Off => &[],
    };

    for &provider in providers {
        if stop_flag.load(Ordering::SeqCst) {
            return;
        }

        let Some((child, rx, reader_handles)) = spawn_provider(provider, local_port) else {
            continue;
        };

        {
            let mut guard = child_slot.lock().unwrap_or_else(|p| p.into_inner());
            *guard = Some(child);
        }

        let startup_deadline = Instant::now() + TUNNEL_STARTUP_TIMEOUT;
        let mut pending_url: Option<String> = None;
        let mut cloudflare_registered = false;
        let mut blocked_errors: u8 = 0;
        let mut announced_url: Option<String> = None;

        loop {
            if stop_flag.load(Ordering::SeqCst) {
                break;
            }

            if announced_url.is_none() && Instant::now() >= startup_deadline {
                eprintln!(
                    "[remote-tunnel] {} timed out waiting for public URL; cleaning up.",
                    provider.as_str()
                );
                break;
            }

            match rx.recv_timeout(Duration::from_millis(200)) {
                Ok(line) => {
                    if announced_url.is_none() {
                        match provider {
                            TunnelProvider::Cloudflare => {
                                if pending_url.is_none() {
                                    if let Some(url) = extract_trycloudflare_url(&line) {
                                        pending_url = Some(url);
                                    }
                                }
                                if is_cloudflare_tunnel_registered(&line) {
                                    cloudflare_registered = true;
                                }
                                if cloudflare_registered {
                                    if let Some(url) = pending_url.as_ref() {
                                        announced_url = Some(url.clone());
                                        on_update(
                                            Some((url.clone(), provider)),
                                            TunnelStatus::Ready,
                                        );
                                    }
                                } else if is_cloudflare_edge_blocked(&line) {
                                    blocked_errors = blocked_errors.saturating_add(1);
                                    if blocked_errors >= 2 {
                                        eprintln!(
                                            "[remote-tunnel] cloudflared edge port 7844 appears blocked; falling back."
                                        );
                                        break;
                                    }
                                }
                            }
                            TunnelProvider::Tailscale => {
                                if let Some(url) = extract_tailscale_funnel_url(&line) {
                                    announced_url = Some(url.clone());
                                    on_update(Some((url, provider)), TunnelStatus::Ready);
                                }
                            }
                            TunnelProvider::Custom => {}
                        }
                    }
                }
                Err(mpsc::RecvTimeoutError::Timeout) => {
                    let exited = {
                        let mut guard = child_slot.lock().unwrap_or_else(|p| p.into_inner());
                        guard
                            .as_mut()
                            .is_none_or(|c| matches!(c.try_wait(), Ok(Some(_))))
                    };
                    if exited {
                        break;
                    }
                }
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
            }
        }

        if let Some(mut old_child) = child_slot
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .take()
        {
            stop_child_gracefully(&mut old_child);
        }

        for h in reader_handles {
            let _ = h.join();
        }

        if stop_flag.load(Ordering::SeqCst) {
            return;
        }

        if announced_url.is_some() {
            // Lost an already-active tunnel unexpectedly; clear public URL and report unavailable.
            on_update(None, TunnelStatus::Unavailable);
            return;
        }
    }

    if !stop_flag.load(Ordering::SeqCst) {
        on_update(None, TunnelStatus::Unavailable);
    }
}

fn spawn_provider(
    provider: TunnelProvider,
    local_port: u16,
) -> Option<(Child, mpsc::Receiver<String>, Vec<JoinHandle<()>>)> {
    match provider {
        TunnelProvider::Cloudflare => {
            let bin = find_binary_in_path(
                &["cloudflared"],
                &[
                    "/usr/local/bin/cloudflared",
                    "/usr/bin/cloudflared",
                    "/opt/homebrew/bin/cloudflared",
                ],
            )?;
            let mut cmd = Command::new(&bin);
            sanitize_child_env(&mut cmd);
            cmd.args([
                "tunnel",
                "--no-autoupdate",
                "--protocol",
                "http2",
                "--url",
                &format!("http://127.0.0.1:{local_port}"),
            ])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped());

            let mut child = match spawn_managed_child(cmd) {
                Ok(c) => c,
                Err(err) => {
                    eprintln!("[remote-tunnel] Failed to spawn cloudflared: {err}");
                    return None;
                }
            };

            let stderr = child.stderr.take()?;
            let (tx, rx) = mpsc::channel();
            let reader = spawn_pipe_drainer(stderr, tx);
            Some((child, rx, vec![reader]))
        }
        TunnelProvider::Tailscale => {
            let https_port = match inspect_tailscale_funnel(local_port) {
                Some(inspect) => match inspect.free_https_port {
                    Some(port) => port,
                    None => {
                        eprintln!(
                            "[remote-tunnel] No free Tailscale Funnel HTTPS port (443, 8443, 10000 all occupied)."
                        );
                        return None;
                    }
                },
                None => 8443,
            };
            let bin = find_tailscale_binary()?;
            let mut cmd = Command::new(&bin);
            sanitize_child_env(&mut cmd);
            cmd.args([
                "funnel",
                &format!("--https={https_port}"),
                "--yes",
                &local_port.to_string(),
            ])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());

            let mut child = match spawn_managed_child(cmd) {
                Ok(c) => c,
                Err(err) => {
                    eprintln!("[remote-tunnel] Failed to spawn tailscale funnel: {err}");
                    return None;
                }
            };

            let (tx, rx) = mpsc::channel();
            let mut handles = Vec::new();
            if let Some(stdout) = child.stdout.take() {
                handles.push(spawn_pipe_drainer(stdout, tx.clone()));
            }
            if let Some(stderr) = child.stderr.take() {
                handles.push(spawn_pipe_drainer(stderr, tx));
            }
            Some((child, rx, handles))
        }
        TunnelProvider::Custom => None,
    }
}

/// Continuously reads lines from `pipe` until EOF so the child tunnel process
/// never receives `SIGPIPE` when logging after startup.
fn spawn_pipe_drainer<R: Read + Send + 'static>(
    pipe: R,
    tx: mpsc::Sender<String>,
) -> JoinHandle<()> {
    thread::spawn(move || {
        let reader = BufReader::new(pipe);
        for line in reader.lines().map_while(Result::ok) {
            let _ = tx.send(line);
        }
    })
}

fn find_binary_in_path(names: &[&str], extra_paths: &[&str]) -> Option<PathBuf> {
    if let Some(path_var) = env::var_os("PATH") {
        for dir in env::split_paths(&path_var) {
            for name in names {
                let candidate = dir.join(name);
                if validate_executable_file(&candidate).is_ok() {
                    return Some(candidate);
                }
            }
        }
    }

    for raw in extra_paths {
        let candidate = PathBuf::from(raw);
        if validate_executable_file(&candidate).is_ok() {
            return Some(candidate);
        }
    }

    None
}

/// Inspects existing `tailscale funnel status --json` output without spawning any long-lived process.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TailscaleFunnelInspect {
    pub existing_url: Option<String>,
    pub free_https_port: Option<u16>,
}

fn find_tailscale_binary() -> Option<PathBuf> {
    find_binary_in_path(
        &["tailscale"],
        &[
            "/usr/bin/tailscale",
            "/usr/local/bin/tailscale",
            "/opt/homebrew/bin/tailscale",
        ],
    )
}

fn proxy_matches_local_port(proxy: &str, local_port: u16) -> bool {
    let trimmed = proxy.trim().trim_end_matches('/');
    trimmed.eq_ignore_ascii_case(&format!("http://127.0.0.1:{local_port}"))
        || trimmed.eq_ignore_ascii_case(&format!("http://localhost:{local_port}"))
}

pub(crate) fn parse_tailscale_funnel_status_json(
    raw: &str,
    local_port: u16,
) -> Option<TailscaleFunnelInspect> {
    let root: Value = serde_json::from_str(raw).ok()?;
    if !root.is_object() {
        return None;
    }

    let mut occupied_ports = HashSet::new();
    if let Some(tcp_map) = root.get("TCP").and_then(Value::as_object) {
        for key in tcp_map.keys() {
            if let Ok(port) = key.trim().parse::<u16>() {
                if port > 0 {
                    occupied_ports.insert(port);
                }
            }
        }
    }

    let web_map = root.get("Web").and_then(Value::as_object);
    if let Some(web) = web_map {
        for key in web.keys() {
            if let Some((_, port_str)) = key.rsplit_once(':') {
                if let Ok(port) = port_str.trim().parse::<u16>() {
                    if port > 0 {
                        occupied_ports.insert(port);
                    }
                }
            }
        }
    }

    let mut existing_url = None;
    if let (Some(allow_funnel), Some(web)) = (
        root.get("AllowFunnel").and_then(Value::as_object),
        web_map,
    ) {
        for (authority, allowed_val) in allow_funnel {
            if allowed_val.as_bool() != Some(true) {
                continue;
            }
            let Some(proxy) = web
                .get(authority)
                .and_then(|entry| entry.get("Handlers"))
                .and_then(|handlers| handlers.get("/"))
                .and_then(|root_handler| root_handler.get("Proxy"))
                .and_then(Value::as_str)
            else {
                continue;
            };

            if !proxy_matches_local_port(proxy, local_port) {
                continue;
            }

            let candidate = match authority.rsplit_once(':') {
                Some((host, "443")) => format!("https://{host}"),
                Some((host, port)) => format!("https://{host}:{port}"),
                None => format!("https://{authority}"),
            };
            if let Some(valid) = extract_tailscale_funnel_url(&candidate) {
                existing_url = Some(valid);
                break;
            }
        }
    }

    let free_https_port = [443u16, 8443, 10000]
        .into_iter()
        .find(|port| !occupied_ports.contains(port));

    Some(TailscaleFunnelInspect {
        existing_url,
        free_https_port,
    })
}

fn inspect_tailscale_funnel(local_port: u16) -> Option<TailscaleFunnelInspect> {
    let bin = find_tailscale_binary()?;
    let mut cmd = Command::new(&bin);
    sanitize_child_env(&mut cmd);
    let output = cmd
        .args(["funnel", "status", "--json"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let stdout = String::from_utf8_lossy(&output.stdout);
    parse_tailscale_funnel_status_json(&stdout, local_port)
}

/// Extracts and validates the local node's `.ts.net` hostname from `tailscale status --json`.
/// Works for non-operator users when `tailscale funnel status --json` is restricted by permissions.
pub(crate) fn parse_tailscale_status_dns_name(raw: &str) -> Option<String> {
    let root: Value = serde_json::from_str(raw).ok()?;
    let backend_state = root.get("BackendState").and_then(Value::as_str)?;
    if !backend_state.eq_ignore_ascii_case("Running") {
        return None;
    }

    let raw_dns = root
        .get("Self")
        .and_then(|s| s.get("DNSName"))
        .and_then(Value::as_str)?;
    let trimmed = raw_dns.trim().trim_end_matches('.').to_ascii_lowercase();
    let valid_url = extract_tailscale_funnel_url(&format!("https://{trimmed}"))?;
    Some(valid_url.strip_prefix("https://")?.to_string())
}

fn query_tailscale_dns_name() -> Option<String> {
    let bin = find_tailscale_binary()?;
    let mut cmd = Command::new(&bin);
    sanitize_child_env(&mut cmd);
    let output = cmd
        .args(["status", "--json"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let stdout = String::from_utf8_lossy(&output.stdout);
    parse_tailscale_status_dns_name(&stdout)
}

fn probe_tailscale_funnel_url(dns_name: &str, probe_id: &str) -> Option<String> {
    let curl_bin =
        find_binary_in_path(&["curl"], &["/usr/bin/curl", "/usr/local/bin/curl"])?;
    let expected_body = format!("dssi-remote:{probe_id}");

    for port in [8443u16, 10000, 443] {
        let candidate = if port == 443 {
            format!("https://{dns_name}")
        } else {
            format!("https://{dns_name}:{port}")
        };
        let probe_url = format!("{candidate}/_probe");
        let mut cmd = Command::new(&curl_bin);
        sanitize_child_env(&mut cmd);
        let Ok(output) = cmd
            .args([
                "-4",
                "-fsS",
                "--connect-timeout",
                "3",
                "--max-time",
                "4",
                &probe_url,
            ])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .output()
        else {
            continue;
        };
        if output.status.success() && String::from_utf8_lossy(&output.stdout).trim() == expected_body
        {
            return Some(candidate);
        }
    }

    None
}

/// Returns `true` when `cloudflared` logs that an edge tunnel connection is actually registered.
pub(crate) fn is_cloudflare_tunnel_registered(line: &str) -> bool {
    line.to_ascii_lowercase()
        .contains("registered tunnel connection")
}

/// Returns `true` when `cloudflared` reports outbound edge port 7844 is blocked/refused.
pub(crate) fn is_cloudflare_edge_blocked(line: &str) -> bool {
    let lower = line.to_ascii_lowercase();
    lower.contains("connection refused") && lower.contains(":7844")
}

/// Strictly extracts a Cloudflare Quick Tunnel URL (`https://<slug>.trycloudflare.com`)
/// from `cloudflared` output, rejecting malformed or injected hostnames.
pub(crate) fn extract_trycloudflare_url(line: &str) -> Option<String> {
    let mut rest = line;
    while let Some(idx) = rest.find("https://") {
        let after = &rest[idx + 8..];
        let host_end = after
            .find(|c: char| !c.is_ascii_alphanumeric() && c != '-' && c != '.')
            .unwrap_or(after.len());
        let host = after[..host_end].to_ascii_lowercase();
        if let Some(slug) = host.strip_suffix(".trycloudflare.com") {
            if !slug.is_empty()
                && slug.len() <= 63
                && !slug.starts_with('-')
                && !slug.ends_with('-')
                && slug.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
            {
                return Some(format!("https://{slug}.trycloudflare.com"));
            }
        }
        rest = after;
    }
    None
}

/// Strictly extracts a Tailscale Funnel URL (`https://<host>.ts.net[:port]`)
/// from `tailscale funnel` output, rejecting malformed or injected hostnames.
pub(crate) fn extract_tailscale_funnel_url(line: &str) -> Option<String> {
    let mut rest = line;
    while let Some(idx) = rest.find("https://") {
        let after = &rest[idx + 8..];
        let auth_end = after
            .find(|c: char| {
                c.is_whitespace() || matches!(c, '/' | '?' | '#' | '"' | '\'' | ')' | '>' | ',')
            })
            .unwrap_or(after.len());
        let authority = &after[..auth_end];
        let (raw_host, port_opt) = match authority.rsplit_once(':') {
            Some((h, p)) => (h, Some(p)),
            None => (authority, None),
        };
        let host = raw_host.to_ascii_lowercase();

        let valid_port = port_opt.is_none_or(|p| p.parse::<u16>().is_ok_and(|n| n > 0));
        if valid_port
            && host.ends_with(".ts.net")
            && host.len() > ".ts.net".len()
            && !host.starts_with('.')
            && !host.starts_with('-')
            && !host.contains("..")
            && host
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-'))
        {
            return match port_opt {
                Some(p) => Some(format!("https://{host}:{p}")),
                None => Some(format!("https://{host}")),
            };
        }
        rest = after;
    }
    None
}

/// Gracefully stops a managed tunnel process (`SIGTERM -pgid` -> fallback `SIGKILL -pgid`) and reaps it.
fn stop_child_gracefully(child: &mut Child) {
    if matches!(child.try_wait(), Ok(Some(_))) {
        return;
    }

    #[cfg(unix)]
    {
        let pgid = child.id() as libc::pid_t;
        if pgid > 0 {
            unsafe {
                libc::kill(-pgid, libc::SIGTERM);
                libc::kill(pgid, libc::SIGTERM);
            }
        }

        let deadline = Instant::now() + TUNNEL_SIGTERM_TIMEOUT;
        while Instant::now() < deadline {
            if matches!(child.try_wait(), Ok(Some(_))) {
                return;
            }
            thread::sleep(TUNNEL_SIGTERM_POLL_INTERVAL);
        }

        if pgid > 0 {
            unsafe {
                libc::kill(-pgid, libc::SIGKILL);
                libc::kill(pgid, libc::SIGKILL);
            }
        }

        let kill_deadline = Instant::now() + TUNNEL_SIGKILL_TIMEOUT;
        while Instant::now() < kill_deadline {
            if matches!(child.try_wait(), Ok(Some(_))) {
                return;
            }
            thread::sleep(TUNNEL_SIGKILL_POLL_INTERVAL);
        }
    }

    let _ = child.kill();
    let _ = child.wait();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_strict_trycloudflare_urls_and_rejects_malicious_or_malformed_lines() {
        let log_line = "2026-12-04T13:45:00Z INF |  https://quiet-river-42.trycloudflare.com   |";
        assert_eq!(
            extract_trycloudflare_url(log_line).as_deref(),
            Some("https://quiet-river-42.trycloudflare.com")
        );

        let mixed_case = "Your quick Tunnel: https://TV-Box-99.TryCloudflare.com/some/path";
        assert_eq!(
            extract_trycloudflare_url(mixed_case).as_deref(),
            Some("https://tv-box-99.trycloudflare.com")
        );

        // Reject subdomain tricks, bad hosts, or non-trycloudflare domains
        assert_eq!(
            extract_trycloudflare_url("https://a.b.trycloudflare.com"),
            None
        );
        assert_eq!(
            extract_trycloudflare_url("https://-bad.trycloudflare.com"),
            None
        );
        assert_eq!(
            extract_trycloudflare_url("https://trycloudflare.com.evil.test"),
            None
        );
        assert_eq!(
            extract_trycloudflare_url("http://quiet-river-42.trycloudflare.com"),
            None
        );
    }

    #[test]
    fn extracts_strict_tailscale_funnel_urls_and_rejects_invalid_hosts() {
        assert_eq!(
            extract_tailscale_funnel_url("https://living-room-tv.tail1234.ts.net/").as_deref(),
            Some("https://living-room-tv.tail1234.ts.net")
        );
        assert_eq!(
            extract_tailscale_funnel_url(
                "|-- proxy http://127.0.0.1:8765 via https://tv-node.ts.net:8443/ --|"
            )
            .as_deref(),
            Some("https://tv-node.ts.net:8443")
        );

        assert_eq!(
            extract_tailscale_funnel_url("https://evil.ts.net.attacker.com"),
            None
        );
        assert_eq!(extract_tailscale_funnel_url("https://.ts.net"), None);
        assert_eq!(extract_tailscale_funnel_url("https://tv.ts.net:0"), None);
        assert_eq!(
            extract_tailscale_funnel_url("http://living-room.ts.net"),
            None
        );
    }

    #[test]
    fn detects_cloudflare_registration_and_port_7844_block_lines() {
        assert!(is_cloudflare_tunnel_registered(
            "2026-12-04T14:21:05Z INF Registered tunnel connection connIndex=0 connection=abc location=sin04 protocol=http2"
        ));
        assert!(!is_cloudflare_tunnel_registered(
            "2026-12-04T14:21:03Z INF Requesting new quick Tunnel on trycloudflare.com..."
        ));

        assert!(is_cloudflare_edge_blocked(
            "2026-12-04T14:21:30Z ERR Unable to establish connection with Cloudflare edge error=\"DialContext error: dial tcp 198.41.200.33:7844: connect: connection refused\""
        ));
        assert!(!is_cloudflare_edge_blocked(
            "2026-12-04T14:21:08Z ERR Failed to dial a quic connection error=\"timeout: no recent network activity\""
        ));
    }

    #[test]
    fn parses_tailscale_funnel_status_json_for_existing_proxy_and_free_port() {
        // 1. Port 443 used by DSSI Music (27420) -> existing_url None, next free port 8443
        let music_only = r#"{
            "TCP": { "443": { "HTTPS": true } },
            "Web": {
                "phatysd.tail498b15.ts.net:443": {
                    "Handlers": { "/": { "Proxy": "http://127.0.0.1:27420" } }
                }
            },
            "AllowFunnel": { "phatysd.tail498b15.ts.net:443": true }
        }"#;
        assert_eq!(
            parse_tailscale_funnel_status_json(music_only, 8765),
            Some(TailscaleFunnelInspect {
                existing_url: None,
                free_https_port: Some(8443),
            })
        );

        // 2. Port 8443 Funnel enabled for 127.0.0.1:8765 -> returns :8443 URL, next free 10000
        let both_services = r#"{
            "TCP": { "443": { "HTTPS": true }, "8443": { "HTTPS": true } },
            "Web": {
                "phatysd.tail498b15.ts.net:443": {
                    "Handlers": { "/": { "Proxy": "http://127.0.0.1:27420" } }
                },
                "phatysd.tail498b15.ts.net:8443": {
                    "Handlers": { "/": { "Proxy": "http://127.0.0.1:8765" } }
                }
            },
            "AllowFunnel": {
                "phatysd.tail498b15.ts.net:443": true,
                "phatysd.tail498b15.ts.net:8443": true
            }
        }"#;
        assert_eq!(
            parse_tailscale_funnel_status_json(both_services, 8765),
            Some(TailscaleFunnelInspect {
                existing_url: Some("https://phatysd.tail498b15.ts.net:8443".to_string()),
                free_https_port: Some(10000),
            })
        );

        // 3. Port 443 Funnel enabled for 127.0.0.1:8765 -> strips :443
        let root_remote = r#"{
            "TCP": { "443": { "HTTPS": true } },
            "Web": {
                "phatysd.tail498b15.ts.net:443": {
                    "Handlers": { "/": { "Proxy": "http://127.0.0.1:8765/" } }
                }
            },
            "AllowFunnel": { "phatysd.tail498b15.ts.net:443": true }
        }"#;
        assert_eq!(
            parse_tailscale_funnel_status_json(root_remote, 8765),
            Some(TailscaleFunnelInspect {
                existing_url: Some("https://phatysd.tail498b15.ts.net".to_string()),
                free_https_port: Some(8443),
            })
        );

        // 4. AllowFunnel missing or false -> existing_url None
        let serve_only = r#"{
            "TCP": { "8443": { "HTTPS": true } },
            "Web": {
                "phatysd.tail498b15.ts.net:8443": {
                    "Handlers": { "/": { "Proxy": "http://127.0.0.1:8765" } }
                }
            },
            "AllowFunnel": { "phatysd.tail498b15.ts.net:8443": false }
        }"#;
        assert_eq!(
            parse_tailscale_funnel_status_json(serve_only, 8765),
            Some(TailscaleFunnelInspect {
                existing_url: None,
                free_https_port: Some(443),
            })
        );

        // 5. All 3 supported ports occupied -> free_https_port None
        let full_ports = r#"{
            "TCP": {
                "443": { "HTTPS": true },
                "8443": { "HTTPS": true },
                "10000": { "HTTPS": true }
            },
            "Web": {},
            "AllowFunnel": {}
        }"#;
        assert_eq!(
            parse_tailscale_funnel_status_json(full_ports, 8765),
            Some(TailscaleFunnelInspect {
                existing_url: None,
                free_https_port: None,
            })
        );
    }

    #[test]
    fn parses_tailscale_status_dns_name_and_rejects_non_running_or_invalid_hosts() {
        let running = r#"{
            "BackendState": "Running",
            "Self": { "DNSName": "PhatYSD.Tail498B15.ts.net." }
        }"#;
        assert_eq!(
            parse_tailscale_status_dns_name(running).as_deref(),
            Some("phatysd.tail498b15.ts.net")
        );

        let stopped = r#"{
            "BackendState": "Stopped",
            "Self": { "DNSName": "phatysd.tail498b15.ts.net." }
        }"#;
        assert_eq!(parse_tailscale_status_dns_name(stopped), None);

        let invalid = r#"{
            "BackendState": "Running",
            "Self": { "DNSName": "evil.example.com." }
        }"#;
        assert_eq!(parse_tailscale_status_dns_name(invalid), None);
    }

    #[cfg(unix)]
    #[test]
    fn stop_tunnel_child_terminates_and_reaps_process_group_cleanly() {
        let mut cmd = Command::new("/bin/sleep");
        cmd.arg("30")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        let mut child = spawn_managed_child(cmd).unwrap();
        stop_child_gracefully(&mut child);
        assert!(matches!(child.try_wait(), Ok(Some(_))));
    }
}
