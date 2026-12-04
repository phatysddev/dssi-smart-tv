use crate::config::{
    validate_music_url, validate_executable_file, AppConfig, DEFAULT_MUSIC_MPV_SOCKET,
    MPV_IPC_IO_TIMEOUT, MUSIC_HEALTH_CONNECT_TIMEOUT, MUSIC_HEALTH_IO_TIMEOUT,
    MUSIC_SIGKILL_POLL_INTERVAL, MUSIC_SIGKILL_TIMEOUT, MUSIC_SIGTERM_POLL_INTERVAL,
    MUSIC_SIGTERM_TIMEOUT, MUSIC_STARTUP_POLL_INTERVAL, MUSIC_STARTUP_TIMEOUT,
};
use crate::error::{AppError, AppResult};
use crate::launcher::chrome::sanitize_child_env;
use crate::remote::server::detect_local_ipv4;
use std::env;
use std::fs;
use std::io::{Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpStream};
#[cfg(unix)]
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Instant;

const MPV_PAUSE_CMD: &str = "{\"command\":[\"set_property\",\"pause\",true]}\n";
const MPV_TOGGLE_PAUSE_CMD: &str = "{\"command\":[\"cycle\",\"pause\"]}\n";

/// Manages service discovery, optional auto-start, audio-clash pausing, and clean shutdown
/// for the DSSI Music Jukebox backend (`uvicorn` + `mpv`).
#[derive(Clone)]
pub struct MusicServiceManager {
    music_url: Option<String>,
    music_dir: Option<PathBuf>,
    music_port: u16,
    music_auto_start: bool,
    managed_child: Arc<Mutex<Option<Child>>>,
}

impl MusicServiceManager {
    pub fn new(config: &AppConfig) -> Self {
        Self {
            music_url: config.music_url.clone(),
            music_dir: config.music_dir.clone(),
            music_port: config.music_port,
            music_auto_start: config.music_auto_start,
            managed_child: Arc::new(Mutex::new(None)),
        }
    }

    /// Ensures the DSSI Music backend is reachable and returns the TV Kiosk URL to open in Chrome.
    ///
    /// - Mode 1 (`DSSI_MUSIC_URL` set): validates and returns `<DSSI_MUSIC_URL>/tv` directly without spawning.
    /// - Mode 2 (local): probes `http://127.0.0.1:<PORT>/api/health`; if already running (e.g., via
    ///   `jukebox.service`), reuses it immediately; otherwise auto-starts `.venv/bin/uvicorn` when
    ///   `DSSI_MUSIC_AUTO_START=true`, waits until healthy, and returns `http://<LAN_IP>:<PORT>/tv`.
    pub fn ensure_ready_and_resolve_url(&self) -> AppResult<String> {
        if let Some(ref configured_url) = self.music_url {
            return build_music_tv_url(Some(configured_url), "", self.music_port);
        }

        self.reap_exited_managed_child();

        if !is_local_service_healthy(self.music_port) {
            if !self.music_auto_start {
                return Err(AppError::Process(format!(
                    "บริการ DSSI Music ยังไม่ได้เปิดทำงานบนพอร์ต {} (ปิดการเปิดอัตโนมัติไว้)",
                    self.music_port
                )));
            }
            self.start_managed_backend()?;
        }

        let lan_ip = detect_local_ipv4();
        build_music_tv_url(None, &lan_ip, self.music_port)
    }

    /// Toggles `mpv` play/pause over its local Unix IPC socket (used by Mobile Remote Play/Pause).
    pub fn toggle_playback(&self) -> bool {
        let socket_path = self.resolve_mpv_socket();
        send_mpv_ipc_command(&socket_path, MPV_TOGGLE_PAUSE_CMD)
    }

    /// Pauses `mpv` playback over its local Unix IPC socket to prevent audio clashes.
    pub fn pause_playback(&self) -> bool {
        let socket_path = self.resolve_mpv_socket();
        send_mpv_ipc_command(&socket_path, MPV_PAUSE_CMD)
    }

    /// Called whenever the Music kiosk window closes or switches to another app (`FR-2.1`).
    ///
    /// 1. Immediately pauses `mpv` via IPC socket (works even for externally managed `jukebox.service`).
    /// 2. If this launcher spawned `uvicorn`, gracefully shuts it down so no background audio or
    ///    child processes linger while watching YouTube/Netflix.
    pub fn on_app_closed(&self) {
        let _ = self.pause_playback();
        self.stop_managed_backend();
    }

    /// Terminates any launcher-spawned `dssi-music` process cleanly during launcher exit (`NFR-3`).
    pub fn shutdown(&self) {
        self.stop_managed_backend();
    }

    fn resolve_mpv_socket(&self) -> PathBuf {
        let dir = resolve_music_dir(self.music_dir.as_deref());
        resolve_mpv_socket_path(dir.as_deref())
    }

    fn reap_exited_managed_child(&self) {
        let mut guard = self.managed_child.lock().unwrap_or_else(|p| p.into_inner());
        if let Some(child) = guard.as_mut() {
            if matches!(child.try_wait(), Ok(Some(_))) {
                *guard = None;
            }
        }
    }

    fn start_managed_backend(&self) -> AppResult<()> {
        let music_dir = resolve_music_dir(self.music_dir.as_deref()).ok_or_else(|| {
            AppError::NotFound(
                "ไม่พบโฟลเดอร์โปรเจกต์ DSSI Music กรุณากำหนดค่า DSSI_MUSIC_DIR หรือติดตั้งไว้ที่ ../dssi-music"
                    .to_string(),
            )
        })?;

        let backend_dir = music_dir.join("backend");
        let uvicorn_bin = backend_dir.join(".venv").join("bin").join("uvicorn");
        if validate_executable_file(&uvicorn_bin).is_err() {
            return Err(AppError::NotFound(
                "ไม่พบสภาพแวดล้อม Python ของ DSSI Music (.venv/bin/uvicorn) กรุณารัน deploy/start.sh เพื่อติดตั้งก่อน"
                    .to_string(),
            ));
        }

        let frontend_index = music_dir.join("frontend").join("dist").join("index.html");
        if !frontend_index.is_file() {
            return Err(AppError::NotFound(
                "ยังไม่ได้สร้างไฟล์หน้าเว็บ DSSI Music (frontend/dist) กรุณารัน npm run build ในโฟลเดอร์ frontend ก่อน"
                    .to_string(),
            ));
        }

        let port_str = self.music_port.to_string();
        let mut cmd = Command::new(&uvicorn_bin);
        sanitize_child_env(&mut cmd);
        cmd.current_dir(&backend_dir)
            .env("PYTHONUNBUFFERED", "1")
            .args([
                "main:app",
                "--host",
                "0.0.0.0",
                "--port",
                &port_str,
                "--proxy-headers",
                "--forwarded-allow-ips=*",
            ])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());

        #[cfg(target_os = "linux")]
        {
            if env::var_os("XDG_RUNTIME_DIR").is_none() {
                let uid = unsafe { libc::geteuid() };
                cmd.env("XDG_RUNTIME_DIR", format!("/run/user/{uid}"));
            }
        }

        #[cfg(unix)]
        {
            // Place uvicorn (and its mpv child) in its own process group for deterministic cleanup.
            cmd.process_group(0);
        }

        #[cfg(target_os = "linux")]
        {
            let parent_pid = unsafe { libc::getpid() };
            unsafe {
                cmd.pre_exec(move || {
                    let _ = libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGTERM);
                    if libc::getppid() != parent_pid {
                        libc::_exit(1);
                    }
                    Ok(())
                });
            }
        }

        let mut child = cmd.spawn().map_err(|err| {
            eprintln!("[music] Failed to spawn DSSI Music backend: {err}");
            AppError::Process(
                "ไม่สามารถเริ่มต้นบริการ DSSI Music ได้ กรุณาตรวจสอบการติดตั้ง Python และ mpv"
                    .to_string(),
            )
        })?;

        let deadline = Instant::now() + MUSIC_STARTUP_TIMEOUT;
        loop {
            if is_local_service_healthy(self.music_port) {
                let mut guard = self.managed_child.lock().unwrap_or_else(|p| p.into_inner());
                if let Some(mut old) = guard.replace(child) {
                    stop_child_gracefully(&mut old);
                }
                return Ok(());
            }

            if let Ok(Some(status)) = child.try_wait() {
                eprintln!("[music] DSSI Music backend exited prematurely with status: {status}");
                return Err(AppError::Process(
                    "บริการ DSSI Music หยุดทำงานระหว่างเริ่มต้น กรุณาตรวจสอบการตั้งค่า mpv และ backend/.env"
                        .to_string(),
                ));
            }

            if Instant::now() >= deadline {
                stop_child_gracefully(&mut child);
                return Err(AppError::Process(
                    "เริ่มต้นบริการ DSSI Music ไม่ทันเวลา กรุณาลองใหม่อีกครั้ง".to_string(),
                ));
            }

            thread::sleep(MUSIC_STARTUP_POLL_INTERVAL);
        }
    }

    fn stop_managed_backend(&self) {
        let child = self
            .managed_child
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .take();
        if let Some(mut child) = child {
            stop_child_gracefully(&mut child);
        }
    }
}

/// Builds the full `/tv` URL for DSSI Music Kiosk mode.
///
/// - When `configured_url` is provided (`DSSI_MUSIC_URL`), validates `http://`/`https://`
///   and appends `/tv` if not already ending with `/tv`.
/// - Otherwise uses `lan_ip` (`detect_local_ipv4()`) and `port` so the TV screen's
///   QR code encodes a scannable LAN address rather than `127.0.0.1`.
pub fn build_music_tv_url(
    configured_url: Option<&str>,
    lan_ip: &str,
    port: u16,
) -> AppResult<String> {
    if let Some(raw) = configured_url {
        let base = validate_music_url(raw)?;
        if base.ends_with("/tv") {
            return Ok(base);
        }
        return Ok(format!("{base}/tv"));
    }

    if port == 0 {
        return Err(AppError::Config(
            "พอร์ตของ DSSI Music ไม่ถูกต้อง".to_string(),
        ));
    }

    let host = lan_ip.trim();
    if host.is_empty()
        || host
            .chars()
            .any(|c| c.is_control() || c.is_whitespace() || c == '/')
    {
        return Err(AppError::Config(
            "ไม่สามารถระบุที่อยู่ IP ของเครือข่ายสำหรับ DSSI Music ได้".to_string(),
        ));
    }

    Ok(format!("http://{host}:{port}/tv"))
}

/// Performs a fast loopback-only HTTP health probe against `GET /api/health`.
pub fn is_local_service_healthy(port: u16) -> bool {
    if port == 0 {
        return false;
    }

    let addr = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
    let Ok(mut stream) = TcpStream::connect_timeout(&addr, MUSIC_HEALTH_CONNECT_TIMEOUT) else {
        return false;
    };

    let _ = stream.set_read_timeout(Some(MUSIC_HEALTH_IO_TIMEOUT));
    let _ = stream.set_write_timeout(Some(MUSIC_HEALTH_IO_TIMEOUT));

    let req = format!(
        "GET /api/health HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\r\n"
    );
    if stream.write_all(req.as_bytes()).is_err() {
        return false;
    }

    let mut buf = [0u8; 1024];
    let Ok(n) = stream.read(&mut buf) else {
        return false;
    };
    if n == 0 {
        return false;
    }

    let resp = String::from_utf8_lossy(&buf[..n]);
    let status_ok = resp.starts_with("HTTP/1.1 200") || resp.starts_with("HTTP/1.0 200");
    status_ok && resp.contains("\"ok\"")
}

/// Discovers the DSSI Music project directory from `DSSI_MUSIC_DIR` or conventional locations.
pub fn resolve_music_dir(configured: Option<&Path>) -> Option<PathBuf> {
    let mut candidates: Vec<PathBuf> = Vec::new();

    if let Some(dir) = configured {
        candidates.push(dir.to_path_buf());
    }

    if let Ok(cwd) = env::current_dir() {
        candidates.push(cwd.join("services").join("dssi-music"));
        if let Some(parent) = cwd.parent() {
            candidates.push(parent.join("dssi-music"));
            candidates.push(parent.join("services").join("dssi-music"));
        }
    }

    if let Ok(home) = env::var("HOME") {
        let home_path = PathBuf::from(home);
        candidates.push(home_path.join("Production").join("dssi-music"));
        candidates.push(home_path.join("dssi-music"));
    }

    candidates
        .into_iter()
        .find(|dir| dir.join("backend").join("main.py").is_file())
}

/// Resolves the `mpv` JSON IPC Unix socket path, honoring `MPV_SOCKET` in `backend/.env` if set.
pub fn resolve_mpv_socket_path(music_dir: Option<&Path>) -> PathBuf {
    if let Some(dir) = music_dir {
        let dotenv_path = dir.join("backend").join(".env");
        if let Ok(contents) = fs::read_to_string(dotenv_path) {
            if let Some(parsed) = parse_mpv_socket_from_dotenv(&contents) {
                return PathBuf::from(parsed);
            }
        }
    }
    PathBuf::from(DEFAULT_MUSIC_MPV_SOCKET)
}

pub(crate) fn parse_mpv_socket_from_dotenv(contents: &str) -> Option<String> {
    for raw_line in contents.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let line = line.strip_prefix("export ").unwrap_or(line).trim();
        let Some((key, val)) = line.split_once('=') else {
            continue;
        };
        if key.trim() != "MPV_SOCKET" {
            continue;
        }
        let cleaned = val
            .trim()
            .trim_matches('"')
            .trim_matches('\'')
            .trim()
            .to_string();
        if !cleaned.is_empty() && !cleaned.contains('\0') {
            return Some(cleaned);
        }
    }
    None
}

#[cfg(unix)]
pub(crate) fn send_mpv_ipc_command(socket_path: &Path, json_line: &str) -> bool {
    use std::os::unix::net::UnixStream;

    let Ok(mut stream) = UnixStream::connect(socket_path) else {
        return false;
    };
    let _ = stream.set_write_timeout(Some(MPV_IPC_IO_TIMEOUT));
    let _ = stream.set_read_timeout(Some(MPV_IPC_IO_TIMEOUT));
    stream.write_all(json_line.as_bytes()).is_ok() && stream.flush().is_ok()
}

#[cfg(not(unix))]
pub(crate) fn send_mpv_ipc_command(_socket_path: &Path, _json_line: &str) -> bool {
    false
}

/// Gracefully stops a managed child process (`SIGTERM` -> fallback `SIGKILL` process group) and reaps it.
fn stop_child_gracefully(child: &mut Child) {
    if matches!(child.try_wait(), Ok(Some(_))) {
        return;
    }

    #[cfg(unix)]
    {
        let pid = child.id() as libc::pid_t;
        // Send SIGTERM to uvicorn first so FastAPI lifespan cleanly saves state and quits mpv.
        unsafe {
            libc::kill(pid, libc::SIGTERM);
        }

        let deadline = Instant::now() + MUSIC_SIGTERM_TIMEOUT;
        while Instant::now() < deadline {
            if matches!(child.try_wait(), Ok(Some(_))) {
                return;
            }
            thread::sleep(MUSIC_SIGTERM_POLL_INTERVAL);
        }

        // Fallback: SIGKILL the entire process group (uvicorn + any lingering mpv helper).
        unsafe {
            libc::kill(-pid, libc::SIGKILL);
            libc::kill(pid, libc::SIGKILL);
        }

        let kill_deadline = Instant::now() + MUSIC_SIGKILL_TIMEOUT;
        while Instant::now() < kill_deadline {
            if matches!(child.try_wait(), Ok(Some(_))) {
                return;
            }
            thread::sleep(MUSIC_SIGKILL_POLL_INTERVAL);
        }
    }

    let _ = child.kill();
    let _ = child.wait();
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn builds_lan_tv_url_without_loopback_when_no_override_is_configured() {
        let url = build_music_tv_url(None, "192.168.1.42", 27420).unwrap();
        assert_eq!(url, "http://192.168.1.42:27420/tv");
        assert!(!url.contains("127.0.0.1"));
        assert!(url.ends_with("/tv"));
    }

    #[test]
    fn builds_configured_music_url_with_tv_suffix_and_rejects_unsafe_schemes() {
        assert_eq!(
            build_music_tv_url(Some("https://jukebox.example.com"), "192.168.1.42", 27420)
                .unwrap(),
            "https://jukebox.example.com/tv"
        );
        assert_eq!(
            build_music_tv_url(Some("https://jukebox.example.com/"), "192.168.1.42", 27420)
                .unwrap(),
            "https://jukebox.example.com/tv"
        );
        assert_eq!(
            build_music_tv_url(
                Some("http://192.168.1.99:27420/tv"),
                "192.168.1.42",
                27420
            )
            .unwrap(),
            "http://192.168.1.99:27420/tv"
        );

        assert!(build_music_tv_url(Some("file:///etc/passwd"), "192.168.1.42", 27420).is_err());
        assert!(build_music_tv_url(Some("javascript:alert(1)"), "192.168.1.42", 27420).is_err());
        assert!(build_music_tv_url(None, "192.168.1.42", 0).is_err());
    }

    #[test]
    fn health_probe_detects_ok_and_unhealthy_local_services() {
        // 1. Healthy mock server
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let handle = thread::spawn(move || {
            if let Ok((mut stream, _)) = listener.accept() {
                let mut req_buf = [0u8; 512];
                let _ = stream.read(&mut req_buf);
                let body = r#"{"status":"ok","bluetooth_connected":false,"ads_enabled":false}"#;
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    body.len(),
                    body
                );
                let _ = stream.write_all(resp.as_bytes());
            }
        });

        assert!(is_local_service_healthy(port));
        let _ = handle.join();

        // 2. Unhealthy (503) mock server
        let bad_listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let bad_port = bad_listener.local_addr().unwrap().port();
        let bad_handle = thread::spawn(move || {
            if let Ok((mut stream, _)) = bad_listener.accept() {
                let mut req_buf = [0u8; 512];
                let _ = stream.read(&mut req_buf);
                let _ = stream.write_all(
                    b"HTTP/1.1 503 Service Unavailable\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                );
            }
        });

        assert!(!is_local_service_healthy(bad_port));
        let _ = bad_handle.join();
    }

    #[test]
    fn parses_mpv_socket_from_dotenv_safely() {
        let dotenv = "# comment\nHOST=0.0.0.0\nMPV_SOCKET=\"/run/user/1000/mpv.sock\"\n";
        assert_eq!(
            parse_mpv_socket_from_dotenv(dotenv).as_deref(),
            Some("/run/user/1000/mpv.sock")
        );
        assert_eq!(parse_mpv_socket_from_dotenv("HOST=0.0.0.0\n"), None);
    }

    #[cfg(unix)]
    #[test]
    fn sends_mpv_ipc_json_command_over_unix_socket() {
        use std::os::unix::net::UnixListener;

        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let sock_path = env::temp_dir().join(format!("dssi_mpv_test_{nanos}.sock"));
        let _ = fs::remove_file(&sock_path);

        let listener = UnixListener::bind(&sock_path).unwrap();
        let handle = thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut received = String::new();
            let _ = stream.read_to_string(&mut received);
            received
        });

        assert!(send_mpv_ipc_command(&sock_path, MPV_PAUSE_CMD));
        let received = handle.join().unwrap();
        assert_eq!(received, MPV_PAUSE_CMD);

        let _ = fs::remove_file(&sock_path);
    }

    #[cfg(unix)]
    #[test]
    fn stop_child_gracefully_terminates_and_reaps_process() {
        let mut cmd = Command::new("/bin/sleep");
        cmd.arg("30")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .process_group(0);
        let mut child = cmd.spawn().unwrap();
        stop_child_gracefully(&mut child);
        assert!(matches!(child.try_wait(), Ok(Some(_))));
    }
}
