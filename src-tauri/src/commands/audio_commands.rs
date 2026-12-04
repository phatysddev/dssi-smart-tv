use crate::audio::{self, AudioStatus};
use crate::error::AppResult;
use crate::remote::RemoteServer;
use tauri::{AppHandle, Manager};

#[tauri::command]
pub fn get_audio_status() -> AppResult<AudioStatus> {
    audio::get_audio_status()
}

#[tauri::command]
pub fn set_volume(app: AppHandle, volume: u8) -> AppResult<()> {
    audio::set_volume(volume)?;
    if let Some(remote) = app.try_state::<RemoteServer>() {
        remote.notify_state_changed();
    }
    Ok(())
}

#[tauri::command]
pub fn set_mute(app: AppHandle, muted: bool) -> AppResult<()> {
    audio::set_mute(muted)?;
    if let Some(remote) = app.try_state::<RemoteServer>() {
        remote.notify_state_changed();
    }
    Ok(())
}

#[tauri::command(rename_all = "camelCase")]
pub fn set_audio_sink(sink_id: String) -> AppResult<()> {
    audio::set_audio_sink(&sink_id)
}
