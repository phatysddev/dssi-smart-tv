use serde::Serialize;
use std::env;
use std::ffi::CStr;
use std::fs;
#[cfg(unix)]
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager};

pub const APP_STATE_CHANGED_EVENT: &str = "app-state-changed";

/// Smart TV User-Agent used exclusively for YouTube TV Leanback mode (FR-2.2).
/// Must NOT be used for Netflix (FR-2.3).
pub const YOUTUBE_TV_USER_AGENT: &str =
    "Mozilla/5.0 (SMART-TV; LINUX; Tizen 6.5) AppleWebKit/537.36 (KHTML, like Gecko) 85.0.4183.93/6.5 TV Safari/537.36";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StreamingApp {
    Youtube,
    Netflix,
}

impl StreamingApp {
    pub fn from_id(id: &str) -> Result<Self, String> {
        match id {
            "youtube" => Ok(Self::Youtube),
            "netflix" => Ok(Self::Netflix),
            other => Err(format!("ไม่รู้จักแอปพลิเคชัน: {other}")),
        }
    }

    pub fn as_id(self) -> &'static str {
        match self {
            Self::Youtube => "youtube",
            Self::Netflix => "netflix",
        }
    }

    pub fn url(self) -> &'static str {
        match self {
            Self::Youtube => "https://www.youtube.com/tv",
            Self::Netflix => "https://www.netflix.com",
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppStateChangedPayload {
    pub active_app: Option<String>,
}

struct ActiveAppProcess {
    app: StreamingApp,
    pid: u32,
    generation: u64,
    suppress_exit_event: bool,
}

struct LauncherInner {
    active: Option<ActiveAppProcess>,
    generation: u64,
}

/// Manages the lifecycle of the single active `google-chrome-stable` kiosk process (FR-2.1..FR-2.5).
#[derive(Clone)]
pub struct AppLauncher {
    /// Serializes high-level lifecycle operations (`launch_app`, `close_active_app`, `shutdown`)
    /// without blocking the background `child.wait()` watcher thread from updating `inner`.
    op_lock: Arc<Mutex<()>>,
    inner: Arc<Mutex<LauncherInner>>,
}

impl Default for AppLauncher {
    fn default() -> Self {
        Self::new()
    }
}

impl AppLauncher {
    pub fn new() -> Self {
        Self {
            op_lock: Arc::new(Mutex::new(())),
            inner: Arc::new(Mutex::new(LauncherInner {
                active: None,
                generation: 0,
            })),
        }
    }

    /// Returns the currently active streaming app ID (`"youtube"` or `"netflix"`), if any.
    pub fn active_app_id(&self) -> Option<String> {
        let guard = self.inner.lock().unwrap_or_else(|p| p.into_inner());
        guard.active.as_ref().map(|a| a.app.as_id().to_string())
    }

    /// Launches the requested streaming app, guaranteeing only one app runs at a time.
    pub fn launch_app(&self, app_handle: &AppHandle, app_id: &str) -> Result<(), String> {
        let app = StreamingApp::from_id(app_id)?;
        let _op_guard = self.op_lock.lock().unwrap_or_else(|p| p.into_inner());

        // FR-2.1: Close any previously active app before launching a new one.
        // Suppress its exit event so the UI does not flicker to idle mid-switch.
        self.terminate_active_process(true);

        let chrome_bin = resolve_chrome_binary()?;
        let profile_dir = chrome_profile_dir()?;
        fs::create_dir_all(&profile_dir).map_err(|e| {
            format!(
                "ไม่สามารถสร้างโฟลเดอร์โปรไฟล์ Chrome ({}) ได้: {e}",
                profile_dir.display()
            )
        })?;

        // Clean up any stale SingletonLock left over from a previous crash or power loss.
        cleanup_stale_chrome_locks(&profile_dir);

        let args = build_chrome_args(app, &profile_dir);
        let mut cmd = Command::new(&chrome_bin);
        cmd.args(&args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());

        #[cfg(unix)]
        {
            // Place Chrome in its own process group so fallback SIGKILL can clean up all helpers.
            cmd.process_group(0);
        }

        #[cfg(target_os = "linux")]
        {
            let parent_pid = unsafe { libc::getpid() };
            // Ask the Linux kernel to send SIGTERM if the launcher parent dies unexpectedly.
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

        let mut child = cmd
            .spawn()
            .map_err(|e| format!("ไม่สามารถเปิด {chrome_bin} ได้: {e}"))?;

        let pid = child.id();
        let generation = {
            let mut guard = self.inner.lock().unwrap_or_else(|p| p.into_inner());
            guard.generation += 1;
            let gen = guard.generation;
            guard.active = Some(ActiveAppProcess {
                app,
                pid,
                generation: gen,
                suppress_exit_event: false,
            });
            gen
        };

        let _ = app_handle.emit(
            APP_STATE_CHANGED_EVENT,
            AppStateChangedPayload {
                active_app: Some(app.as_id().to_string()),
            },
        );
        notify_remote_state(app_handle);

        // Background watcher: waits on the child process to prevent zombies and detect external exits (e.g., Alt+F4).
        let inner = Arc::clone(&self.inner);
        let handle = app_handle.clone();
        thread::spawn(move || {
            let _ = child.wait();

            let should_notify_exit = {
                let mut guard = inner.lock().unwrap_or_else(|p| p.into_inner());
                if let Some(active) = guard.active.as_ref() {
                    if active.generation == generation {
                        let notify = !active.suppress_exit_event;
                        guard.active = None;
                        notify
                    } else {
                        false
                    }
                } else {
                    false
                }
            };

            if should_notify_exit {
                let _ = handle.emit(
                    APP_STATE_CHANGED_EVENT,
                    AppStateChangedPayload { active_app: None },
                );
                notify_remote_state(&handle);
                focus_main_window(&handle, &inner);
            }
        });

        Ok(())
    }

    /// Gracefully closes the active streaming app (SIGTERM -> fallback SIGKILL) and focuses the launcher.
    pub fn close_active_app(&self, app_handle: &AppHandle) -> Result<(), String> {
        let _op_guard = self.op_lock.lock().unwrap_or_else(|p| p.into_inner());
        let had_active = self.terminate_active_process(true);

        if had_active {
            let _ = app_handle.emit(
                APP_STATE_CHANGED_EVENT,
                AppStateChangedPayload { active_app: None },
            );
            notify_remote_state(app_handle);
        }
        focus_main_window(app_handle, &self.inner);
        Ok(())
    }

    /// Terminates any running Chrome process during application shutdown (NFR-3).
    pub fn shutdown(&self) {
        let _op_guard = self.op_lock.lock().unwrap_or_else(|p| p.into_inner());
        self.terminate_active_process(true);
    }

    /// Sends SIGTERM (with fallback SIGKILL) to the active Chrome process and waits for it to be reaped.
    /// Returns `true` if there was an active process that was terminated.
    fn terminate_active_process(&self, suppress_event: bool) -> bool {
        let target = {
            let mut guard = self.inner.lock().unwrap_or_else(|p| p.into_inner());
            if let Some(active) = guard.active.as_mut() {
                if suppress_event {
                    active.suppress_exit_event = true;
                }
                Some((active.pid, active.generation))
            } else {
                None
            }
        };

        let Some((pid, generation)) = target else {
            return false;
        };

        // FR-2.5: Send SIGTERM to the main Chrome process first so it flushes cookies/session cleanly.
        unsafe {
            libc::kill(pid as libc::pid_t, libc::SIGTERM);
        }

        // Wait up to 2.5s for the watcher thread to reap the process and clear state.
        let deadline = Instant::now() + Duration::from_millis(2500);
        loop {
            let still_active = {
                let guard = self.inner.lock().unwrap_or_else(|p| p.into_inner());
                guard
                    .active
                    .as_ref()
                    .is_some_and(|a| a.generation == generation)
            };

            if !still_active {
                return true;
            }

            if Instant::now() >= deadline {
                break;
            }
            thread::sleep(Duration::from_millis(40));
        }

        // Fallback to SIGKILL against the entire Chrome process group (and main PID) if wedged.
        unsafe {
            let pgid = pid as libc::pid_t;
            libc::kill(-pgid, libc::SIGKILL);
            libc::kill(pgid, libc::SIGKILL);
        }

        // Give the watcher thread up to 500ms to reap the killed child.
        let kill_deadline = Instant::now() + Duration::from_millis(500);
        while Instant::now() < kill_deadline {
            let still_active = {
                let guard = self.inner.lock().unwrap_or_else(|p| p.into_inner());
                guard
                    .active
                    .as_ref()
                    .is_some_and(|a| a.generation == generation)
            };
            if !still_active {
                return true;
            }
            thread::sleep(Duration::from_millis(25));
        }

        let mut guard = self.inner.lock().unwrap_or_else(|p| p.into_inner());
        if guard
            .active
            .as_ref()
            .is_some_and(|a| a.generation == generation)
        {
            guard.active = None;
        }
        true
    }
}

fn notify_remote_state(app_handle: &AppHandle) {
    if let Some(remote) = app_handle.try_state::<crate::remote_server::RemoteServer>() {
        remote.notify_state_changed();
    }
}

fn apply_window_focus(app_handle: &AppHandle) {
    if let Some(window) = app_handle.get_webview_window("main") {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_fullscreen(true);
        let _ = window.set_always_on_top(true);
        let _ = window.set_focus();
        let _ = window.set_always_on_top(false);
    }
}

/// Restores and focuses the main Tauri fullscreen window reliably across X11 and Wayland (GNOME/Mutter).
fn focus_main_window(app_handle: &AppHandle, inner: &Arc<Mutex<LauncherInner>>) {
    apply_window_focus(app_handle);

    // Schedule a follow-up focus pass on the main thread once the compositor finishes tearing down Chrome's surface.
    let handle = app_handle.clone();
    let inner_clone = Arc::clone(inner);
    thread::spawn(move || {
        thread::sleep(Duration::from_millis(120));
        let is_idle = {
            let guard = inner_clone.lock().unwrap_or_else(|p| p.into_inner());
            guard.active.is_none()
        };
        if is_idle {
            let h = handle.clone();
            let _ = handle.run_on_main_thread(move || {
                apply_window_focus(&h);
            });
        }
    });
}

/// Removes stale Chromium `SingletonLock` / `SingletonSocket` / `SingletonCookie` entries
/// if the owning process is no longer alive on this host.
pub fn cleanup_stale_chrome_locks(profile_dir: &Path) {
    let lock_path = profile_dir.join("SingletonLock");
    if fs::symlink_metadata(&lock_path).is_err() {
        return;
    }

    let is_live_owner = match fs::read_link(&lock_path) {
        Ok(target) => {
            let target_str = target.to_string_lossy();
            is_singleton_lock_target_alive(&target_str, &current_hostname())
        }
        Err(_) => false,
    };

    if !is_live_owner {
        for name in ["SingletonLock", "SingletonSocket", "SingletonCookie"] {
            let _ = fs::remove_file(profile_dir.join(name));
        }
    }
}

fn is_singleton_lock_target_alive(target: &str, local_hostname: &str) -> bool {
    let Some((host, pid_str)) = target.rsplit_once('-') else {
        return false;
    };
    if !local_hostname.is_empty() && host != local_hostname {
        return false;
    }
    let Ok(pid) = pid_str.parse::<i32>() else {
        return false;
    };
    if pid <= 0 {
        return false;
    }

    unsafe {
        let rc = libc::kill(pid as libc::pid_t, 0);
        if rc == 0 {
            return true;
        }
        std::io::Error::last_os_error().raw_os_error() == Some(libc::EPERM)
    }
}

fn current_hostname() -> String {
    let mut buf = [0 as libc::c_char; 256];
    let rc = unsafe { libc::gethostname(buf.as_mut_ptr(), buf.len() - 1) };
    if rc != 0 {
        return String::new();
    }
    unsafe { CStr::from_ptr(buf.as_ptr()) }
        .to_string_lossy()
        .into_owned()
}

/// Builds the isolated Chrome command-line arguments for a given streaming app.
pub fn build_chrome_args(app: StreamingApp, user_data_dir: &Path) -> Vec<String> {
    let mut args = vec![
        format!("--user-data-dir={}", user_data_dir.display()),
        "--kiosk".to_string(),
        "--no-first-run".to_string(),
        "--no-default-browser-check".to_string(),
        "--disable-session-crashed-bubble".to_string(),
        "--autoplay-policy=no-user-gesture-required".to_string(),
    ];

    if app == StreamingApp::Youtube {
        args.push(format!("--user-agent={YOUTUBE_TV_USER_AGENT}"));
    }

    args.push(app.url().to_string());
    args
}

pub fn chrome_profile_dir() -> Result<PathBuf, String> {
    let home = env::var("HOME").map_err(|_| "ไม่พบตัวแปรสภาพแวดล้อม HOME".to_string())?;
    Ok(PathBuf::from(home)
        .join(".local")
        .join("share")
        .join("smarttv-launcher")
        .join("chrome-profile"))
}

/// Resolves Google Chrome binary (`google-chrome-stable` on Ubuntu Linux,
/// or `/Applications/Google Chrome.app` on macOS).
/// Never uses Chromium because Netflix requires Widevine DRM.
pub fn resolve_chrome_binary() -> Result<String, String> {
    #[cfg(target_os = "macos")]
    {
        let mut mac_candidates = vec![PathBuf::from(
            "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
        )];
        if let Ok(home) = env::var("HOME") {
            mac_candidates.push(
                PathBuf::from(home)
                    .join("Applications/Google Chrome.app/Contents/MacOS/Google Chrome"),
            );
        }
        for path in mac_candidates {
            if path.is_file() {
                return Ok(path.to_string_lossy().into_owned());
            }
        }
    }

    let candidates = ["google-chrome-stable", "google-chrome"];
    for bin in candidates {
        if command_exists(bin) {
            return Ok(bin.to_string());
        }
    }
    Err("ไม่พบ Google Chrome ในระบบ กรุณาติดตั้ง Google Chrome ก่อนใช้งาน".to_string())
}

fn command_exists(bin: &str) -> bool {
    let Some(path_var) = env::var_os("PATH") else {
        return false;
    };
    env::split_paths(&path_var).any(|dir| {
        let candidate = dir.join(bin);
        candidate.is_file()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::symlink;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn make_temp_dir(prefix: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = env::temp_dir().join(format!("dssi_tv_test_{prefix}_{nanos}"));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn youtube_args_include_isolated_profile_kiosk_and_smart_tv_ua() {
        let dir = PathBuf::from("/home/test/.local/share/smarttv-launcher/chrome-profile");
        let args = build_chrome_args(StreamingApp::Youtube, &dir);

        assert!(args.contains(&format!("--user-data-dir={}", dir.display())));
        assert!(args.contains(&"--kiosk".to_string()));
        assert!(args.contains(&"--no-first-run".to_string()));
        assert!(args.contains(&"--no-default-browser-check".to_string()));
        assert!(args.contains(&"--disable-session-crashed-bubble".to_string()));
        assert!(args.contains(&"--autoplay-policy=no-user-gesture-required".to_string()));
        assert!(args
            .iter()
            .any(|a| a.starts_with("--user-agent=") && a.contains("SMART-TV")));
        assert_eq!(
            args.last().map(String::as_str),
            Some("https://www.youtube.com/tv")
        );
    }

    #[test]
    fn netflix_args_omit_smart_tv_user_agent_for_widevine() {
        let dir = PathBuf::from("/home/test/.local/share/smarttv-launcher/chrome-profile");
        let args = build_chrome_args(StreamingApp::Netflix, &dir);

        assert!(args.contains(&format!("--user-data-dir={}", dir.display())));
        assert!(args.contains(&"--kiosk".to_string()));
        assert!(!args.iter().any(|a| a.starts_with("--user-agent=")));
        assert_eq!(
            args.last().map(String::as_str),
            Some("https://www.netflix.com")
        );
    }

    #[test]
    fn streaming_app_from_id_validates_known_apps() {
        assert_eq!(
            StreamingApp::from_id("youtube").unwrap(),
            StreamingApp::Youtube
        );
        assert_eq!(
            StreamingApp::from_id("netflix").unwrap(),
            StreamingApp::Netflix
        );
        assert!(StreamingApp::from_id("hulu").is_err());
    }

    #[test]
    fn app_state_payload_serializes_to_camel_case() {
        let payload = AppStateChangedPayload {
            active_app: Some("youtube".to_string()),
        };
        let json = serde_json::to_value(&payload).unwrap();
        assert_eq!(json, serde_json::json!({ "activeApp": "youtube" }));
    }

    #[test]
    fn cleanup_stale_chrome_locks_removes_dead_lock_and_preserves_live_lock() {
        // 1. Dead PID lock -> must be cleaned up along with SingletonSocket & SingletonCookie
        let dead_dir = make_temp_dir("dead_lock");
        let host = current_hostname();
        symlink(format!("{host}-99999999"), dead_dir.join("SingletonLock")).unwrap();
        symlink("socket-target", dead_dir.join("SingletonSocket")).unwrap();
        symlink("cookie-target", dead_dir.join("SingletonCookie")).unwrap();

        cleanup_stale_chrome_locks(&dead_dir);
        assert!(fs::symlink_metadata(dead_dir.join("SingletonLock")).is_err());
        assert!(fs::symlink_metadata(dead_dir.join("SingletonSocket")).is_err());
        assert!(fs::symlink_metadata(dead_dir.join("SingletonCookie")).is_err());
        let _ = fs::remove_dir_all(&dead_dir);

        // 2. Current live PID lock -> must be preserved
        let live_dir = make_temp_dir("live_lock");
        let self_pid = std::process::id();
        symlink(format!("{host}-{self_pid}"), live_dir.join("SingletonLock")).unwrap();

        cleanup_stale_chrome_locks(&live_dir);
        assert!(fs::symlink_metadata(live_dir.join("SingletonLock")).is_ok());
        let _ = fs::remove_dir_all(&live_dir);
    }
}
