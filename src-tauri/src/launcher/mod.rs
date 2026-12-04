pub mod chrome;
pub mod lock;
pub mod music_service;
pub mod netflix_nav;
pub mod window;

use crate::config::{
    AppConfig, CHROME_SIGKILL_POLL_INTERVAL, CHROME_SIGKILL_TIMEOUT, CHROME_SIGTERM_POLL_INTERVAL,
    CHROME_SIGTERM_TIMEOUT,
};
use crate::error::{AppError, AppResult};
use chrome::{
    build_chrome_args, ensure_secure_profile_dir, resolve_chrome_binary,
    resolve_chrome_profile_dir, sanitize_child_env,
};
use lock::cleanup_stale_chrome_locks;
use music_service::MusicServiceManager;
use netflix_nav::{
    remove_stale_devtools_port_file, start_netflix_cdp_session, NetflixNavSession,
};
use serde::Serialize;
#[cfg(unix)]
use std::os::unix::process::CommandExt;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Instant;
use tauri::{AppHandle, Emitter, Manager};
use window::focus_main_window;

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
    netflix_spatial_nav: bool,
}

/// Manages the lifecycle of the single active `google-chrome-stable` kiosk process (FR-2.1..FR-2.5)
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
        self.terminate_active_process(true);

        let chrome_bin = resolve_chrome_binary(self.settings.chrome_bin_override.as_deref())?;
        let profile_dir =
            resolve_chrome_profile_dir(self.settings.chrome_profile_override.as_deref())?;
        ensure_secure_profile_dir(&profile_dir)?;

        let target_url = match app.static_url() {
            Some(url) => url.to_string(),
            None => self.music_service.ensure_ready_and_resolve_url()?,
        };

        // Clean up any stale SingletonLock and stale DevToolsActivePort from a previous run.
        cleanup_stale_chrome_locks(&profile_dir);
        remove_stale_devtools_port_file(&profile_dir);

        let enable_netflix_nav =
            app == StreamingApp::Netflix && self.settings.netflix_spatial_nav;
        let args = build_chrome_args(app, &target_url, &profile_dir, enable_netflix_nav);
        let mut cmd = Command::new(&chrome_bin);
        sanitize_child_env(&mut cmd);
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

        let mut child = match cmd.spawn() {
            Ok(child) => child,
            Err(err) => {
                eprintln!("[launcher] Failed to spawn Chrome: {err}");
                if app == StreamingApp::Music {
                    self.music_service.on_app_closed();
                }
                return Err(AppError::Process(
                    "ไม่สามารถเปิด Google Chrome ได้ กรุณาตรวจสอบการติดตั้ง".to_string(),
                ));
            }
        };

        let pid = child.id();
        let netflix_nav_session = if enable_netflix_nav {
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

    /// Terminates any running Chrome and launcher-spawned DSSI Music processes during shutdown (NFR-3).
    pub fn shutdown(&self) {
        let _op_guard = self.op_lock.lock().unwrap_or_else(|p| p.into_inner());
        self.terminate_active_process(true);
        self.music_service.shutdown();
    }

    /// Sends SIGTERM (with fallback SIGKILL) to the active Chrome process and waits for it to be reaped.
    /// When the closed app is DSSI Music, also pauses `mpv` and stops any managed backend to prevent audio clashes.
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

        // FR-2.5: Send SIGTERM to the main Chrome process first so it flushes cookies/session cleanly.
        unsafe {
            libc::kill(pid as libc::pid_t, libc::SIGTERM);
        }

        let deadline = Instant::now() + CHROME_SIGTERM_TIMEOUT;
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
            thread::sleep(CHROME_SIGTERM_POLL_INTERVAL);
        }

        // Fallback to SIGKILL against the entire Chrome process group (and main PID) if wedged.
        unsafe {
            let pgid = pid as libc::pid_t;
            libc::kill(-pgid, libc::SIGKILL);
            libc::kill(pgid, libc::SIGKILL);
        }

        let kill_deadline = Instant::now() + CHROME_SIGKILL_TIMEOUT;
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
            thread::sleep(CHROME_SIGKILL_POLL_INTERVAL);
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
}
