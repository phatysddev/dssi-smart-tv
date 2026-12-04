use crate::error::{AppError, AppResult};
use crate::launcher::AppLauncher;
use tauri::{AppHandle, State};

#[tauri::command(rename_all = "camelCase")]
pub async fn launch_app(
    app: AppHandle,
    launcher: State<'_, AppLauncher>,
    app_id: String,
) -> AppResult<()> {
    let launcher = launcher.inner().clone();
    tauri::async_runtime::spawn_blocking(move || launcher.launch_app(&app, &app_id))
        .await
        .map_err(|_| AppError::Process("เกิดข้อผิดพลาดขณะเปิดแอปพลิเคชัน".to_string()))?
}

#[tauri::command]
pub async fn close_active_app(
    app: AppHandle,
    launcher: State<'_, AppLauncher>,
) -> AppResult<()> {
    let launcher = launcher.inner().clone();
    tauri::async_runtime::spawn_blocking(move || launcher.close_active_app(&app))
        .await
        .map_err(|_| AppError::Process("เกิดข้อผิดพลาดขณะปิดแอปพลิเคชัน".to_string()))?
}

#[tauri::command]
pub fn get_active_app(launcher: State<'_, AppLauncher>) -> Option<String> {
    launcher.active_app_id()
}
