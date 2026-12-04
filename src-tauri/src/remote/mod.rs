pub mod auth;
pub mod input_router;
pub mod protocol;
pub mod qr;
pub mod rate_limit;
pub mod server;
pub mod tunnel;

pub use protocol::{
    clamp_mouse_delta, clamp_mouse_scroll, LaunchAppId, MouseButton, NavKey,
    RemoteClientsChangedPayload, RemoteCommandPayload, RemoteServerInfo, RemoteStateSnapshot,
    AUDIO_STATE_CHANGED_EVENT, REMOTE_CLIENTS_CHANGED_EVENT, REMOTE_COMMAND_EVENT,
    REMOTE_INFO_CHANGED_EVENT,
};
pub use server::RemoteServer;

use crate::audio::{self, AudioStatus};
use crate::config::{DEFAULT_VOLUME_FALLBACK, VOLUME_DELTA_CLAMP};
use crate::launcher::AppLauncher;
use crate::overlay::{decide_nav_target, NavRoute, OsdHudKind, OsdHudPayload, OverlayManager};
use input_router::{
    send_os_keystroke_to_pid, send_os_mouse_click, send_os_mouse_move, send_os_mouse_scroll,
};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;
use tauri::{AppHandle, Emitter};

/// Bridge connecting the embedded LAN Remote Server to the host application (Tauri in production,
/// mock implementation in unit/integration tests).
pub trait RemoteBridge: Send + Sync + 'static {
    fn snapshot(&self) -> RemoteStateSnapshot;
    fn on_clients_changed(&self, connected_count: usize);
    fn on_nav(&self, key: NavKey);
    fn on_volume(&self, delta: i32);
    fn on_mute_toggle(&self);
    fn on_launch(&self, app_id: LaunchAppId);
    fn on_mouse_move(&self, dx: i16, dy: i16);
    fn on_mouse_click(&self, button: MouseButton);
    fn on_mouse_scroll(&self, dy: i16);
    fn on_settings_toggle(&self);
    fn on_text_input(&self, text: String);
    fn on_remote_info_changed(&self, _info: RemoteServerInfo) {}
}

pub struct TauriRemoteBridge {
    app_handle: AppHandle,
    launcher: AppLauncher,
    overlay: OverlayManager,
    last_audio: Mutex<(u8, bool)>,
    last_client_count: AtomicUsize,
}

impl TauriRemoteBridge {
    pub fn new(app_handle: AppHandle, launcher: AppLauncher, overlay: OverlayManager) -> Self {
        let initial = audio::get_audio_status()
            .map(|s| (s.volume, s.muted))
            .unwrap_or((DEFAULT_VOLUME_FALLBACK, false));
        Self {
            app_handle,
            launcher,
            overlay,
            last_audio: Mutex::new(initial),
            last_client_count: AtomicUsize::new(0),
        }
    }

    fn fallback_audio_status(volume: u8, muted: bool) -> AudioStatus {
        AudioStatus {
            volume,
            muted,
            sinks: Vec::new(),
            input_volume: 0,
            input_muted: true,
            sources: Vec::new(),
        }
    }

    fn emit_audio_status(&self, status: &AudioStatus) {
        if let Ok(mut guard) = self.last_audio.lock() {
            *guard = (status.volume, status.muted);
        }
        let _ = self.app_handle.emit(AUDIO_STATE_CHANGED_EVENT, status);
    }

    fn current_cached_audio(&self) -> (u8, bool) {
        self.last_audio
            .lock()
            .map(|g| *g)
            .unwrap_or((DEFAULT_VOLUME_FALLBACK, false))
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
            Err(_) => self.current_cached_audio(),
        };

        RemoteStateSnapshot {
            active_app,
            volume,
            muted,
            settings_open: self.overlay.is_settings_open(),
        }
    }

    fn on_clients_changed(&self, connected_count: usize) {
        let prev = self.last_client_count.swap(connected_count, Ordering::SeqCst);
        let _ = self.app_handle.emit(
            REMOTE_CLIENTS_CHANGED_EVENT,
            RemoteClientsChangedPayload { connected_count },
        );

        if connected_count > prev && self.launcher.active_app_id().is_some() {
            let (volume, muted) = self.current_cached_audio();
            self.overlay.show_hud(
                &self.app_handle,
                OsdHudPayload {
                    kind: OsdHudKind::Remote,
                    volume,
                    muted,
                    label: format!("เชื่อมต่อรีโมทแล้ว ({connected_count})"),
                },
            );
        }
    }

    fn on_remote_info_changed(&self, info: RemoteServerInfo) {
        let _ = self.app_handle.emit(REMOTE_INFO_CHANGED_EVENT, &info);
    }

    fn on_nav(&self, key: NavKey) {
        let active_app = self.launcher.active_app_id();
        let overlay_open = self.overlay.is_settings_open();
        match decide_nav_target(active_app.as_deref(), overlay_open, key) {
            NavRoute::Overlay => {
                self.overlay.dispatch_overlay_nav(&self.app_handle, key);
            }
            NavRoute::CloseAppAndOverlay => {
                self.overlay.close_quick_settings(&self.app_handle);
                let _ = self.launcher.close_active_app(&self.app_handle);
            }
            NavRoute::MusicPlayPause => {
                if !self.launcher.toggle_music_playback() {
                    send_os_keystroke_to_pid(key, self.launcher.active_app_pid());
                }
                let (volume, muted) = self.current_cached_audio();
                self.overlay.show_hud(
                    &self.app_handle,
                    OsdHudPayload {
                        kind: OsdHudKind::PlayPause,
                        volume,
                        muted,
                        label: "เล่น / หยุดชั่วคราว".to_string(),
                    },
                );
            }
            NavRoute::OsKeystroke => {
                send_os_keystroke_to_pid(key, self.launcher.active_app_pid());
                if key == NavKey::PlayPause {
                    let (volume, muted) = self.current_cached_audio();
                    self.overlay.show_hud(
                        &self.app_handle,
                        OsdHudPayload {
                            kind: OsdHudKind::PlayPause,
                            volume,
                            muted,
                            label: "เล่น / หยุดชั่วคราว".to_string(),
                        },
                    );
                }
            }
            NavRoute::Home => {
                let _ = self.app_handle.emit_to(
                    "main",
                    REMOTE_COMMAND_EVENT,
                    RemoteCommandPayload { action: key },
                );
            }
        }
    }

    fn on_volume(&self, delta: i32) {
        let clamped_delta = delta.clamp(-VOLUME_DELTA_CLAMP, VOLUME_DELTA_CLAMP);
        let current_vol = match audio::get_audio_status() {
            Ok(status) => status.volume,
            Err(_) => self.current_cached_audio().0,
        };
        let next_vol = (i32::from(current_vol) + clamped_delta).clamp(0, 100) as u8;

        if audio::set_volume(next_vol).is_ok() {
            let status = audio::get_audio_status()
                .unwrap_or_else(|_| Self::fallback_audio_status(next_vol, false));
            self.emit_audio_status(&status);
            self.overlay.show_hud(
                &self.app_handle,
                OsdHudPayload {
                    kind: OsdHudKind::Volume,
                    volume: status.volume,
                    muted: status.muted,
                    label: format!("ระดับเสียง {}%", status.volume),
                },
            );
        }
    }

    fn on_mute_toggle(&self) {
        let current_muted = match audio::get_audio_status() {
            Ok(status) => status.muted,
            Err(_) => self.current_cached_audio().1,
        };
        let next_muted = !current_muted;

        if audio::set_mute(next_muted).is_ok() {
            let status = audio::get_audio_status().unwrap_or_else(|_| {
                let current_vol = self.current_cached_audio().0;
                Self::fallback_audio_status(current_vol, next_muted)
            });
            self.emit_audio_status(&status);
            let label = if status.muted {
                "ปิดเสียง".to_string()
            } else {
                format!("ระดับเสียง {}%", status.volume)
            };
            self.overlay.show_hud(
                &self.app_handle,
                OsdHudPayload {
                    kind: OsdHudKind::Mute,
                    volume: status.volume,
                    muted: status.muted,
                    label,
                },
            );
        }
    }

    fn on_launch(&self, app_id: LaunchAppId) {
        self.overlay.close_quick_settings(&self.app_handle);
        let _ = self.launcher.launch_app(&self.app_handle, app_id.as_str());
    }

    fn on_mouse_move(&self, dx: i16, dy: i16) {
        if self.overlay.is_settings_open() {
            return;
        }
        let (dx, dy) = clamp_mouse_delta(dx, dy);
        send_os_mouse_move(dx, dy);
    }

    fn on_mouse_click(&self, button: MouseButton) {
        if self.overlay.is_settings_open() {
            return;
        }
        send_os_mouse_click(button);
    }

    fn on_mouse_scroll(&self, dy: i16) {
        if self.overlay.is_settings_open() {
            return;
        }
        let dy = clamp_mouse_scroll(dy);
        send_os_mouse_scroll(dy);
    }

    fn on_settings_toggle(&self) {
        self.overlay.toggle_settings(&self.app_handle, &self.launcher);
    }

    fn on_text_input(&self, text: String) {
        self.overlay.dispatch_text_input(&self.app_handle, text);
    }
}
