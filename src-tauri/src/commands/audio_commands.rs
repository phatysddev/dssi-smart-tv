use crate::audio::{self, AudioStatus};
use crate::error::AppResult;
use crate::launcher::AppLauncher;
use crate::overlay::{OsdHudKind, OsdHudPayload, OverlayManager};
use crate::remote::{RemoteServer, AUDIO_STATE_CHANGED_EVENT};
use tauri::{AppHandle, Emitter, Manager};

fn sync_audio_and_remote(app: &AppHandle) -> Option<AudioStatus> {
    if let Some(remote) = app.try_state::<RemoteServer>() {
        remote.notify_state_changed();
    }
    if let Ok(status) = audio::get_audio_status() {
        let _ = app.emit(AUDIO_STATE_CHANGED_EVENT, &status);
        return Some(status);
    }
    None
}

#[tauri::command]
pub fn get_audio_status() -> AppResult<AudioStatus> {
    audio::get_audio_status()
}

#[tauri::command]
pub fn set_volume(app: AppHandle, volume: u8) -> AppResult<()> {
    audio::set_volume(volume)?;
    let _ = sync_audio_and_remote(&app);
    Ok(())
}

#[tauri::command]
pub fn set_mute(app: AppHandle, muted: bool) -> AppResult<()> {
    audio::set_mute(muted)?;
    let _ = sync_audio_and_remote(&app);
    Ok(())
}

#[tauri::command(rename_all = "camelCase")]
pub fn set_audio_sink(app: AppHandle, sink_id: String) -> AppResult<()> {
    audio::set_audio_sink(&sink_id)?;
    let status = sync_audio_and_remote(&app);

    let is_app_active = app
        .try_state::<AppLauncher>()
        .and_then(|l| l.active_app_id())
        .is_some();

    if is_app_active {
        if let Some(overlay) = app.try_state::<OverlayManager>() {
            let active_name = status
                .as_ref()
                .and_then(|s| s.sinks.iter().find(|k| k.is_default))
                .map(|k| k.short.clone())
                .unwrap_or_else(|| "Audio".to_string());
            overlay.show_hud(
                &app,
                OsdHudPayload {
                    kind: OsdHudKind::Sink,
                    volume: status.as_ref().map_or(70, |s| s.volume),
                    muted: status.as_ref().is_some_and(|s| s.muted),
                    label: format!("สลับเสียง: {active_name}"),
                },
            );
        }
    }

    Ok(())
}

#[tauri::command]
pub fn set_input_volume(app: AppHandle, volume: u8) -> AppResult<()> {
    audio::set_input_volume(volume)?;
    let _ = sync_audio_and_remote(&app);
    Ok(())
}

#[tauri::command]
pub fn set_input_mute(app: AppHandle, muted: bool) -> AppResult<()> {
    audio::set_input_mute(muted)?;
    let _ = sync_audio_and_remote(&app);
    Ok(())
}

#[tauri::command(rename_all = "camelCase")]
pub fn set_audio_source(app: AppHandle, source_id: String) -> AppResult<()> {
    audio::set_audio_source(&source_id)?;
    let _ = sync_audio_and_remote(&app);
    Ok(())
}
