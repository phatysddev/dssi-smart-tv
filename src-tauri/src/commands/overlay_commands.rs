use crate::error::AppResult;
use crate::launcher::AppLauncher;
use crate::overlay::OverlayManager;
use tauri::{AppHandle, State};

#[tauri::command]
pub fn close_overlay_settings(app: AppHandle, overlay: State<'_, OverlayManager>) -> AppResult<()> {
    overlay.close_quick_settings(&app);
    Ok(())
}

#[tauri::command]
pub fn toggle_settings(
    app: AppHandle,
    overlay: State<'_, OverlayManager>,
    launcher: State<'_, AppLauncher>,
) -> AppResult<()> {
    overlay.toggle_settings(&app, &launcher);
    Ok(())
}
