pub mod auth;
pub mod input_router;
pub mod protocol;
pub mod qr;
pub mod rate_limit;
pub mod server;

pub use protocol::{
    LaunchAppId, NavKey, RemoteClientsChangedPayload, RemoteCommandPayload, RemoteServerInfo,
    RemoteStateSnapshot, AUDIO_STATE_CHANGED_EVENT, REMOTE_CLIENTS_CHANGED_EVENT,
    REMOTE_COMMAND_EVENT,
};
pub use server::RemoteServer;

use crate::audio::{self, AudioStatus};
use crate::config::{DEFAULT_VOLUME_FALLBACK, VOLUME_DELTA_CLAMP};
use crate::launcher::AppLauncher;
use input_router::send_os_keystroke;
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
            .unwrap_or((DEFAULT_VOLUME_FALLBACK, false));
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
            Err(_) => self
                .last_audio
                .lock()
                .map(|g| *g)
                .unwrap_or((DEFAULT_VOLUME_FALLBACK, false)),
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

    fn on_nav(&self, key: NavKey) {
        if self.launcher.active_app_id().is_some() {
            if key == NavKey::Home {
                let _ = self.launcher.close_active_app(&self.app_handle);
            } else {
                send_os_keystroke(key);
            }
        } else {
            let _ = self
                .app_handle
                .emit(REMOTE_COMMAND_EVENT, RemoteCommandPayload { action: key });
        }
    }

    fn on_volume(&self, delta: i32) {
        let clamped_delta = delta.clamp(-VOLUME_DELTA_CLAMP, VOLUME_DELTA_CLAMP);
        let current_vol = match audio::get_audio_status() {
            Ok(status) => status.volume,
            Err(_) => self
                .last_audio
                .lock()
                .map(|g| g.0)
                .unwrap_or(DEFAULT_VOLUME_FALLBACK),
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
                let current_vol = self
                    .last_audio
                    .lock()
                    .map(|g| g.0)
                    .unwrap_or(DEFAULT_VOLUME_FALLBACK);
                let fallback = AudioStatus {
                    volume: current_vol,
                    muted: next_muted,
                    sinks: Vec::new(),
                };
                self.emit_audio_status(&fallback);
            }
        }
    }

    fn on_launch(&self, app_id: LaunchAppId) {
        let _ = self.launcher.launch_app(&self.app_handle, app_id.as_str());
    }
}
