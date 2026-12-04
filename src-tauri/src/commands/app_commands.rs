use crate::error::AppResult;
use crate::launcher::AppLauncher;
use tauri::{AppHandle, State};

#[tauri::command(rename_all = "camelCase")]
pub fn launch_app(
    app: AppHandle,
    launcher: State<'_, AppLauncher>,
    app_id: String,
) -> AppResult<()> {
    launcher.launch_app(&app, &app_id)
}

#[tauri::command]
pub fn close_active_app(app: AppHandle, launcher: State<'_, AppLauncher>) -> AppResult<()> {
    launcher.close_active_app(&app)
}

#[tauri::command]
pub fn get_active_app(launcher: State<'_, AppLauncher>) -> Option<String> {
    launcher.active_app_id()
}
