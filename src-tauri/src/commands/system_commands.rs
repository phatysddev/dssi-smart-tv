use crate::error::AppResult;
use crate::inhibitor::InhibitorGuard;
use crate::launcher::AppLauncher;
use crate::remote::RemoteServer;
use tauri::{AppHandle, Manager};

#[tauri::command]
pub fn quit_launcher(app: AppHandle) -> AppResult<()> {
    cleanup_all(&app);
    app.exit(0);
    Ok(())
}

/// Performs deterministic shutdown of all managed child processes and local servers (NFR-3).
pub fn cleanup_all(app: &AppHandle) {
    if let Some(hub) = app.try_state::<crate::game::GameHub>() {
        hub.end_session();
    }
    if let Some(remote) = app.try_state::<RemoteServer>() {
        remote.shutdown();
    }
    if let Some(launcher) = app.try_state::<AppLauncher>() {
        launcher.shutdown();
    }
    if let Some(inhibitor) = app.try_state::<InhibitorGuard>() {
        inhibitor.stop();
    }
}
