pub mod chrome;
pub mod lock;
pub mod music_service;
pub mod netflix_nav;
pub mod spawner;
pub mod window;

use crate::config::{
    AppConfig, CHROME_SIGKILL_POLL_INTERVAL, CHROME_SIGKILL_TIMEOUT, CHROME_SIGTERM_POLL_INTERVAL,
    CHROME_SIGTERM_TIMEOUT,
};
use crate::error::{AppError, AppResult};
use crate::overlay::OverlayManager;
use chrome::{
    build_browser_args, ensure_secure_profile_dir, ensure_youtube_language_prefs,
    resolve_browser_for_app, resolve_browser_profile_dir, sanitize_child_env, BrowserKind,
};
use lock::cleanup_stale_chrome_locks;
use music_service::MusicServiceManager;
use netflix_nav::{
    remove_stale_devtools_port_file, start_netflix_cdp_session,
    start_youtube_keyboard_cdp_session, NetflixNavSession,
};
use serde::Serialize;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::thread;
#[cfg(unix)]
use std::time::Duration;
use std::time::Instant;
use tauri::{AppHandle, Emitter, Manager};
use window::{focus_main_window, hide_main_window_if_active, should_hide_window_for_generation};

pub const APP_STATE_CHANGED_EVENT: &str = "app-state-changed";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StreamingApp {
    Youtube,
    Netflix,
    Music,
}

impl StreamingApp {
    pub fn from_id(id: &str) -> AppResult<Self> {
        match id {
            "youtube" => Ok(Self::Youtube),
            "netflix" => Ok(Self::Netflix),
            "music" => Ok(Self::Music),
            _ => Err(AppError::InvalidInput(
                "ไม่รู้จักแอปพลิเคชันที่ร้องขอ".to_string(),
            )),
        }
    }

    pub fn as_id(self) -> &'static str {
        match self {
            Self::Youtube => "youtube",
            Self::Netflix => "netflix",
            Self::Music => "music",
        }
    }

    pub fn static_url(self) -> Option<&'static str> {
        match self {
            Self::Youtube => Some("https://www.youtube.com/tv"),
            Self::Netflix => Some("https://www.netflix.com"),
            Self::Music => None,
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
    netflix_nav_session: Option<NetflixNavSession>,
}

struct LauncherInner {
    active: Option<ActiveAppProcess>,
    generation: u64,
}

#[derive(Clone)]
struct LauncherSettings {
    chrome_bin_override: Option<PathBuf>,
    chrome_profile_override: Option<PathBuf>,
    brave_bin_override: Option<PathBuf>,
    brave_profile_override: Option<PathBuf>,
    netflix_spatial_nav: bool,
}

/// Manages the lifecycle of the single active browser kiosk process (Brave/Chrome, FR-2.1..FR-2.5)
/// as well as the DSSI Music Jukebox backend service lifecycle.
#[derive(Clone)]
pub struct AppLauncher {
    /// Serializes high-level lifecycle operations (`launch_app`, `close_active_app`, `shutdown`)
    /// without blocking the background `child.wait()` watcher thread from updating `inner`.
    op_lock: Arc<Mutex<()>>,
    inner: Arc<Mutex<LauncherInner>>,
    settings: LauncherSettings,
    music_service: MusicServiceManager,
}

impl AppLauncher {
    pub fn new(config: &AppConfig) -> Self {
        Self {
            op_lock: Arc::new(Mutex::new(())),
            inner: Arc::new(Mutex::new(LauncherInner {
                active: None,
                generation: 0,
            })),
            settings: LauncherSettings {
                chrome_bin_override: config.chrome_bin.clone(),
                chrome_profile_override: config.chrome_profile_dir.clone(),
                brave_bin_override: config.brave_bin.clone(),
                brave_profile_override: config.brave_profile_dir.clone(),
                netflix_spatial_nav: config.netflix_spatial_nav,
            },
            music_service: MusicServiceManager::new(config),
        }
    }

    /// Returns the currently active streaming app ID (`"youtube"`, `"netflix"`, or `"music"`), if any.
    pub fn active_app_id(&self) -> Option<String> {
        let guard = self.inner.lock().unwrap_or_else(|p| p.into_inner());
        guard.active.as_ref().map(|a| a.app.as_id().to_string())
    }

    /// Returns the OS process ID (PID) of the currently active streaming browser, if any.
    pub fn active_app_pid(&self) -> Option<u32> {
        let guard = self.inner.lock().unwrap_or_else(|p| p.into_inner());
        guard.active.as_ref().map(|a| a.pid)
    }

    /// Toggles DSSI Music `mpv` play/pause over local IPC when Music mode is active.
    pub fn toggle_music_playback(&self) -> bool {
        self.music_service.toggle_playback()
    }

    /// Launches the requested streaming app, guaranteeing only one app runs at a time.
    pub fn launch_app(&self, app_handle: &AppHandle, app_id: &str) -> AppResult<()> {
        let app = StreamingApp::from_id(app_id)?;
        let _op_guard = self.op_lock.lock().unwrap_or_else(|p| p.into_inner());

        // FR-2.1: Close any previously active app before launching a new one.
        // Suppress its exit event so the UI does not flicker to idle mid-switch.
        let had_previous = self.terminate_active_process(true);
        if let Some(hub) = app_handle.try_state::<crate::game::GameHub>() {
            hub.end_session();
        }

        let browser = match resolve_browser_for_app(
            app,
            self.settings.brave_bin_override.as_deref(),
            self.settings.chrome_bin_override.as_deref(),
        ) {
            Ok(resolved) => resolved,
            Err(err) => {
                if had_previous {
                    self.recover_launcher_after_failed_switch(app_handle);
                }
                return Err(err);
            }
        };
        let profile_override = match browser.kind {
            BrowserKind::Brave => self.settings.brave_profile_override.as_deref(),
            BrowserKind::Chrome => self.settings.chrome_profile_override.as_deref(),
        };
        let profile_dir = match resolve_browser_profile_dir(browser.kind, profile_override) {
            Ok(dir) => dir,
            Err(err) => {
                if had_previous {
                    self.recover_launcher_after_failed_switch(app_handle);
                }
                return Err(err);
            }
        };
        if let Err(err) = ensure_secure_profile_dir(&profile_dir) {
            if had_previous {
                self.recover_launcher_after_failed_switch(app_handle);
            }
            return Err(err);
        }

        if app == StreamingApp::Youtube {
            ensure_youtube_language_prefs(&profile_dir);
        }

        let target_url = match app.static_url() {
            Some(url) => url.to_string(),
            None => match self.music_service.ensure_ready_and_resolve_url() {
                Ok(url) => url,
                Err(err) => {
                    if had_previous {
                        self.recover_launcher_after_failed_switch(app_handle);
                    }
                    return Err(err);
                }
            },
        };

        // Clean up any stale SingletonLock and stale DevToolsActivePort from a previous run.
        cleanup_stale_chrome_locks(&profile_dir);
        remove_stale_devtools_port_file(&profile_dir);

        let enable_cdp = app == StreamingApp::Youtube
            || (app == StreamingApp::Netflix && self.settings.netflix_spatial_nav);
        let args = build_browser_args(
            browser.kind,
            app,
            &target_url,
            &profile_dir,
            enable_cdp,
        );
        let mut cmd = Command::new(&browser.binary);
        sanitize_child_env(&mut cmd);
        cmd.args(&args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());

        let mut child = match spawner::spawn_managed_child(cmd) {
            Ok(child) => child,
            Err(err) => {
                eprintln!(
                    "[launcher] Failed to spawn {}: {err}",
                    browser.kind.display_name()
                );
                if app == StreamingApp::Music {
                    self.music_service.on_app_closed();
                }
                if had_previous {
                    self.recover_launcher_after_failed_switch(app_handle);
                }
                return Err(AppError::Process(format!(
                    "ไม่สามารถเปิด {} ได้ กรุณาตรวจสอบการติดตั้ง",
                    browser.kind.display_name()
                )));
            }
        };

        let pid = child.id();
        let netflix_nav_session = if app == StreamingApp::Youtube {
            Some(start_youtube_keyboard_cdp_session(profile_dir.clone()))
        } else if app == StreamingApp::Netflix && self.settings.netflix_spatial_nav {
            Some(start_netflix_cdp_session(profile_dir.clone()))
        } else {
            None
        };

        let generation = {
            let mut guard = self.inner.lock().unwrap_or_else(|p| p.into_inner());
            guard.generation += 1;
            let gen = guard.generation;
            guard.active = Some(ActiveAppProcess {
                app,
                pid,
                generation: gen,
                suppress_exit_event: false,
                netflix_nav_session,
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

        // Hide the WebKitGTK launcher window once Chrome is up so background compositing stops.
        let hide_inner = Arc::clone(&self.inner);
        hide_main_window_if_active(
            app_handle,
            Arc::new(move || {
                let active_gen = hide_inner
                    .lock()
                    .unwrap_or_else(|p| p.into_inner())
                    .active
                    .as_ref()
                    .map(|a| a.generation);
                should_hide_window_for_generation(active_gen, generation)
            }),
        );

        // Background watcher: waits on the child process to prevent zombies and detect external exits (e.g., Alt+F4).
        let inner = Arc::clone(&self.inner);
        let handle = app_handle.clone();
        let music_service = self.music_service.clone();
        thread::spawn(move || {
            let _ = child.wait();

            let (should_notify_exit, exited_app) = {
                let mut guard = inner.lock().unwrap_or_else(|p| p.into_inner());
                if let Some(active) = guard.active.as_ref() {
                    if active.generation == generation {
                        let notify = !active.suppress_exit_event;
                        let app_kind = active.app;
                        if let Some(old) = guard.active.take() {
                            drop(old.netflix_nav_session);
                        }
                        (notify, Some(app_kind))
                    } else {
                        (false, None)
                    }
                } else {
                    (false, None)
                }
            };

            if should_notify_exit {
                if exited_app == Some(StreamingApp::Music) {
                    music_service.on_app_closed();
                }
                if let Some(overlay) = handle.try_state::<OverlayManager>() {
                    overlay.close_quick_settings(&handle);
                }
                let _ = handle.emit(
                    APP_STATE_CHANGED_EVENT,
                    AppStateChangedPayload { active_app: None },
                );
                notify_remote_state(&handle);
                let idle_check_inner = Arc::clone(&inner);
                focus_main_window(
                    &handle,
                    Arc::new(move || {
                        idle_check_inner
                            .lock()
                            .unwrap_or_else(|p| p.into_inner())
                            .active
                            .is_none()
                    }),
                );
            }
        });

        Ok(())
    }

    /// Gracefully closes the active streaming app (SIGTERM -> fallback SIGKILL) and focuses the launcher.
    pub fn close_active_app(&self, app_handle: &AppHandle) -> AppResult<()> {
        if let Some(overlay) = app_handle.try_state::<OverlayManager>() {
            overlay.close_quick_settings(app_handle);
        }
        let _op_guard = self.op_lock.lock().unwrap_or_else(|p| p.into_inner());
        let had_active = self.terminate_active_process(true);

        if had_active {
            let _ = app_handle.emit(
                APP_STATE_CHANGED_EVENT,
                AppStateChangedPayload { active_app: None },
            );
            notify_remote_state(app_handle);
        }
        let idle_check_inner = Arc::clone(&self.inner);
        focus_main_window(
            app_handle,
            Arc::new(move || {
                idle_check_inner
                    .lock()
                    .unwrap_or_else(|p| p.into_inner())
                    .active
                    .is_none()
            }),
        );
        Ok(())
    }

    /// Restores the main launcher window and resets UI state when switching from a
    /// previously active app fails before the replacement Chrome process can start.
    fn recover_launcher_after_failed_switch(&self, app_handle: &AppHandle) {
        let _ = app_handle.emit(
            APP_STATE_CHANGED_EVENT,
            AppStateChangedPayload { active_app: None },
        );
        notify_remote_state(app_handle);
        let idle_check_inner = Arc::clone(&self.inner);
        focus_main_window(
            app_handle,
            Arc::new(move || {
                idle_check_inner
                    .lock()
                    .unwrap_or_else(|p| p.into_inner())
                    .active
                    .is_none()
            }),
        );
    }

    /// Terminates any running Chrome and launcher-spawned DSSI Music processes during shutdown (NFR-3).
    pub fn shutdown(&self) {
        let _op_guard = self.op_lock.lock().unwrap_or_else(|p| p.into_inner());
        self.terminate_active_process(true);
        self.music_service.shutdown();
    }

    /// Sends SIGTERM (with fallback SIGKILL) to the active browser process group and waits
    /// until both the tracked leader and all members of its process group exit cleanly.
    /// When the closed app is DSSI Music, also pauses `mpv` and stops any managed backend.
    /// Returns `true` if there was an active process that was terminated.
    fn terminate_active_process(&self, suppress_event: bool) -> bool {
        let target = {
            let mut guard = self.inner.lock().unwrap_or_else(|p| p.into_inner());
            if let Some(active) = guard.active.as_mut() {
                if suppress_event {
                    active.suppress_exit_event = true;
                }
                if let Some(session) = active.netflix_nav_session.take() {
                    session.stop();
                }
                Some((active.pid, active.generation, active.app))
            } else {
                None
            }
        };

        let Some((pid, generation, app_kind)) = target else {
            return false;
        };

        // Immediately prevent audio clash if leaving DSSI Music.
        if app_kind == StreamingApp::Music {
            self.music_service.on_app_closed();
        }

        #[cfg(unix)]
        let exited = terminate_process_group_and_wait(
            pid,
            || {
                let guard = self.inner.lock().unwrap_or_else(|p| p.into_inner());
                guard
                    .active
                    .as_ref()
                    .is_some_and(|a| a.generation == generation)
            },
            CHROME_SIGTERM_TIMEOUT,
            CHROME_SIGKILL_TIMEOUT,
        );

        #[cfg(not(unix))]
        let exited = false;

        if !exited {
            let mut guard = self.inner.lock().unwrap_or_else(|p| p.into_inner());
            if guard
                .active
                .as_ref()
                .is_some_and(|a| a.generation == generation)
            {
                guard.active = None;
            }
        }
        true
    }
}

/// Returns `true` if any process in Unix process group `-pgid` is still alive.
#[cfg(unix)]
pub(crate) fn is_process_group_alive(pgid: libc::pid_t) -> bool {
    if pgid <= 0 {
        return false;
    }
    let rc = unsafe { libc::kill(-pgid, 0) };
    if rc == 0 {
        return true;
    }
    std::io::Error::last_os_error().raw_os_error() == Some(libc::EPERM)
}

/// Sends `SIGTERM` to the entire process group `-pgid` (so non-`exec` wrappers like
/// `/usr/bin/brave-browser` and their browser child both exit cleanly without leaving
/// `PPID=1` orphans), waits for both leader and group exit, and falls back to `SIGKILL -pgid`.
#[cfg(unix)]
pub(crate) fn terminate_process_group_and_wait<F>(
    pid: u32,
    is_leader_tracked: F,
    sigterm_timeout: Duration,
    sigkill_timeout: Duration,
) -> bool
where
    F: Fn() -> bool,
{
    let pgid = pid as libc::pid_t;
    if pgid <= 0 {
        return false;
    }

    // FR-2.5: Send SIGTERM to the entire process group first so both any wrapper script and the
    // browser binary flush cookies/session cleanly and exit without leaving PPID=1 orphans.
    unsafe {
        libc::kill(-pgid, libc::SIGTERM);
        libc::kill(pgid, libc::SIGTERM);
    }

    let deadline = Instant::now() + sigterm_timeout;
    loop {
        if !is_leader_tracked() && !is_process_group_alive(pgid) {
            return true;
        }
        if Instant::now() >= deadline {
            break;
        }
        thread::sleep(CHROME_SIGTERM_POLL_INTERVAL);
    }

    // Fallback to SIGKILL against the entire browser process group (and main PID) if wedged.
    unsafe {
        libc::kill(-pgid, libc::SIGKILL);
        libc::kill(pgid, libc::SIGKILL);
    }

    let kill_deadline = Instant::now() + sigkill_timeout;
    while Instant::now() < kill_deadline {
        if !is_leader_tracked() && !is_process_group_alive(pgid) {
            return true;
        }
        thread::sleep(CHROME_SIGKILL_POLL_INTERVAL);
    }

    !is_leader_tracked() && !is_process_group_alive(pgid)
}

fn notify_remote_state(app_handle: &AppHandle) {
    if let Some(remote) = app_handle.try_state::<crate::remote::RemoteServer>() {
        remote.notify_state_changed();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
        assert_eq!(
            StreamingApp::from_id("music").unwrap(),
            StreamingApp::Music
        );
        assert_eq!(StreamingApp::Music.as_id(), "music");
        assert_eq!(StreamingApp::Music.static_url(), None);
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
    fn launcher_generation_guards_prevent_stale_hide_after_close_or_switch() {
        let mut inner = LauncherInner {
            active: None,
            generation: 0,
        };

        // Launch #1
        inner.generation += 1;
        let gen1 = inner.generation;
        inner.active = Some(ActiveAppProcess {
            app: StreamingApp::Youtube,
            pid: 1001,
            generation: gen1,
            suppress_exit_event: false,
            netflix_nav_session: None,
        });
        assert!(should_hide_window_for_generation(
            inner.active.as_ref().map(|a| a.generation),
            gen1
        ));

        // Switch to Launch #2: stale hide timer for gen1 must NOT hide gen2.
        inner.generation += 1;
        let gen2 = inner.generation;
        inner.active = Some(ActiveAppProcess {
            app: StreamingApp::Netflix,
            pid: 1002,
            generation: gen2,
            suppress_exit_event: false,
            netflix_nav_session: None,
        });
        assert!(!should_hide_window_for_generation(
            inner.active.as_ref().map(|a| a.generation),
            gen1
        ));
        assert!(should_hide_window_for_generation(
            inner.active.as_ref().map(|a| a.generation),
            gen2
        ));

        // Close active app: stale hide timer for gen2 must NOT hide idle window.
        inner.active = None;
        assert!(!should_hide_window_for_generation(
            inner.active.as_ref().map(|a| a.generation),
            gen2
        ));
    }

    #[cfg(unix)]
    #[test]
    fn terminate_process_group_kills_non_exec_wrapper_and_child_without_orphans() {
        use std::sync::atomic::{AtomicBool, Ordering};

        // Simulate `/usr/bin/brave-browser` ending with `"$HERE/brave" "$@" || true` (no `exec`).
        let mut cmd = Command::new("/bin/sh");
        cmd.args(["-c", "/bin/sleep 30 || true"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());

        let mut child = spawner::spawn_managed_child(cmd).unwrap();
        let pid = child.id();
        let pgid = pid as libc::pid_t;

        thread::sleep(Duration::from_millis(100));
        assert!(is_process_group_alive(pgid));

        let tracked = Arc::new(AtomicBool::new(true));
        let tracked_watcher = Arc::clone(&tracked);
        let watcher = thread::spawn(move || {
            let _ = child.wait();
            tracked_watcher.store(false, Ordering::SeqCst);
        });

        let terminated = terminate_process_group_and_wait(
            pid,
            || tracked.load(Ordering::SeqCst),
            Duration::from_millis(1500),
            Duration::from_millis(500),
        );
        let _ = watcher.join();

        assert!(terminated);
        assert!(!tracked.load(Ordering::SeqCst));
        assert!(!is_process_group_alive(pgid));
    }

    #[cfg(unix)]
    #[test]
    fn terminate_process_group_falls_back_to_sigkill_for_sigterm_ignoring_group() {
        use std::sync::atomic::{AtomicBool, Ordering};

        let mut cmd = Command::new("/bin/sh");
        cmd.args(["-c", "trap '' TERM; /bin/sleep 30 || true"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());

        let mut child = spawner::spawn_managed_child(cmd).unwrap();
        let pid = child.id();
        let pgid = pid as libc::pid_t;

        thread::sleep(Duration::from_millis(100));
        assert!(is_process_group_alive(pgid));

        let tracked = Arc::new(AtomicBool::new(true));
        let tracked_watcher = Arc::clone(&tracked);
        let watcher = thread::spawn(move || {
            let _ = child.wait();
            tracked_watcher.store(false, Ordering::SeqCst);
        });

        let terminated = terminate_process_group_and_wait(
            pid,
            || tracked.load(Ordering::SeqCst),
            Duration::from_millis(150),
            Duration::from_millis(800),
        );
        let _ = watcher.join();

        assert!(terminated);
        assert!(!tracked.load(Ordering::SeqCst));
        assert!(!is_process_group_alive(pgid));
    }
}
