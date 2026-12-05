use crate::error::{AppError, AppResult};
use crate::game::protocol::{GameInputPayload, GamePlayersPayload, GameSessionInfo};
use crate::game::registry::GameManifest;
use crate::game::{GameBridge, GameHub, GAME_INPUT_EVENT, GAME_PLAYERS_EVENT};
use crate::launcher::AppLauncher;
use crate::remote::RemoteServer;
use tauri::{AppHandle, Emitter, Manager};

/// Emits Game Hub events only to the `main` WebView hosting the game iframe.
pub struct TauriGameBridge {
    app_handle: AppHandle,
}

impl TauriGameBridge {
    pub fn new(app_handle: AppHandle) -> Self {
        Self { app_handle }
    }
}

impl GameBridge for TauriGameBridge {
    fn on_players_changed(&self, payload: GamePlayersPayload) {
        let _ = self.app_handle.emit_to("main", GAME_PLAYERS_EVENT, payload);
    }

    fn on_input(&self, payload: GameInputPayload) {
        let _ = self.app_handle.emit_to("main", GAME_INPUT_EVENT, payload);
    }
}

fn hub(app: &AppHandle) -> AppResult<GameHub> {
    app.try_state::<GameHub>()
        .map(|h| h.inner().clone())
        .ok_or(AppError::RemoteUnavailable)
}

fn remote(app: &AppHandle) -> AppResult<tauri::State<'_, RemoteServer>> {
    app.try_state::<RemoteServer>().ok_or(AppError::RemoteUnavailable)
}

#[tauri::command]
pub fn list_games(app: AppHandle) -> AppResult<Vec<GameManifest>> {
    Ok(hub(&app)?.list_games())
}

#[tauri::command]
pub fn start_game_session(app: AppHandle, game_id: String) -> AppResult<GameSessionInfo> {
    let server = remote(&app)?;
    // FR-2.1: single active experience — close any running browser app first.
    if let Some(launcher) = app.try_state::<AppLauncher>() {
        if launcher.active_app_id().is_some() {
            let _ = launcher.close_active_app(&app);
        }
    }
    hub(&app)?.start_session(game_id.trim())?;
    server.game_session_info()
}

#[tauri::command]
pub fn get_game_session(app: AppHandle) -> AppResult<GameSessionInfo> {
    remote(&app)?.game_session_info()
}

#[tauri::command]
pub fn end_game_session(app: AppHandle) -> AppResult<()> {
    hub(&app)?.end_session();
    Ok(())
}

#[tauri::command]
pub fn game_pad_vibrate(app: AppHandle, slot: u8, ms: u16) -> AppResult<()> {
    hub(&app)?.vibrate(slot, ms)
}
