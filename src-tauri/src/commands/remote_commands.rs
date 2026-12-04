use crate::config::AppConfig;
use crate::error::{AppError, AppResult};
use crate::remote::{RemoteServer, RemoteServerInfo};
use tauri::{AppHandle, Manager};

#[tauri::command]
pub fn get_remote_info(app: AppHandle) -> AppResult<RemoteServerInfo> {
    if let Some(cfg) = app.try_state::<AppConfig>() {
        if !cfg.remote_enabled {
            return Err(AppError::RemoteDisabled);
        }
    }
    let remote = app
        .try_state::<RemoteServer>()
        .ok_or(AppError::RemoteUnavailable)?;
    remote.info()
}

#[tauri::command]
pub fn regenerate_remote_token(app: AppHandle) -> AppResult<RemoteServerInfo> {
    if let Some(cfg) = app.try_state::<AppConfig>() {
        if !cfg.remote_enabled {
            return Err(AppError::RemoteDisabled);
        }
    }
    let remote = app
        .try_state::<RemoteServer>()
        .ok_or(AppError::RemoteUnavailable)?;
    remote.regenerate_token()
}
