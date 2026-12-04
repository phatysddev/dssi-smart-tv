mod app_launcher;
mod audio;
mod inhibitor;
mod remote_server;

use app_launcher::AppLauncher;
use audio::AudioStatus;
use inhibitor::InhibitorGuard;
use remote_server::{RemoteServer, RemoteServerInfo, TauriRemoteBridge};
use std::sync::Arc;
use tauri::{AppHandle, Manager, RunEvent, State, WindowEvent};
use tauri_plugin_global_shortcut::{Code, GlobalShortcutExt, Modifiers, Shortcut, ShortcutState};

#[tauri::command(rename_all = "camelCase")]
fn launch_app(
    app: AppHandle,
    launcher: State<'_, AppLauncher>,
    app_id: String,
) -> Result<(), String> {
    launcher.launch_app(&app, &app_id)
}

#[tauri::command]
fn close_active_app(app: AppHandle, launcher: State<'_, AppLauncher>) -> Result<(), String> {
    launcher.close_active_app(&app)
}

#[tauri::command]
fn get_active_app(launcher: State<'_, AppLauncher>) -> Option<String> {
    launcher.active_app_id()
}

#[tauri::command]
fn get_audio_status() -> Result<AudioStatus, String> {
    audio::get_audio_status()
}

#[tauri::command]
fn set_volume(app: AppHandle, volume: u8) -> Result<(), String> {
    audio::set_volume(volume)?;
    if let Some(remote) = app.try_state::<RemoteServer>() {
        remote.notify_state_changed();
    }
    Ok(())
}

#[tauri::command]
fn set_mute(app: AppHandle, muted: bool) -> Result<(), String> {
    audio::set_mute(muted)?;
    if let Some(remote) = app.try_state::<RemoteServer>() {
        remote.notify_state_changed();
    }
    Ok(())
}

#[tauri::command(rename_all = "camelCase")]
fn set_audio_sink(sink_id: String) -> Result<(), String> {
    audio::set_audio_sink(&sink_id)
}

#[tauri::command]
fn get_remote_info(app: AppHandle) -> Result<RemoteServerInfo, String> {
    let remote = app
        .try_state::<RemoteServer>()
        .ok_or_else(|| "เซิร์ฟเวอร์รีโมทมือถือยังไม่พร้อมใช้งาน".to_string())?;
    remote.info()
}

#[tauri::command]
fn regenerate_remote_token(app: AppHandle) -> Result<RemoteServerInfo, String> {
    let remote = app
        .try_state::<RemoteServer>()
        .ok_or_else(|| "เซิร์ฟเวอร์รีโมทมือถือยังไม่พร้อมใช้งาน".to_string())?;
    remote.regenerate_token()
}

#[tauri::command]
fn quit_launcher(app: AppHandle) -> Result<(), String> {
    cleanup_all(&app);
    app.exit(0);
    Ok(())
}

fn cleanup_all(app: &AppHandle) {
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

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let launcher = AppLauncher::new();
    let inhibitor = InhibitorGuard::start();

    let app = tauri::Builder::default()
        .manage(launcher)
        .manage(inhibitor)
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app, _shortcut, event| {
                    if event.state == ShortcutState::Pressed {
                        if let Some(launcher) = app.try_state::<AppLauncher>() {
                            let _ = launcher.close_active_app(app);
                        }
                    }
                })
                .build(),
        )
        .setup(|app| {
            // FR-2.5: Register ONLY F12 and Alt+Home as global shortcuts.
            // NEVER register Escape or single-letter keys (R, Q) globally.
            let shortcuts = [
                ("F12", Shortcut::new(None, Code::F12)),
                ("Alt+Home", Shortcut::new(Some(Modifiers::ALT), Code::Home)),
            ];

            let gs = app.global_shortcut();
            for (label, shortcut) in shortcuts {
                if !gs.is_registered(shortcut) {
                    if let Err(err) = gs.register(shortcut) {
                        eprintln!(
                            "[shortcut] Warning: failed to register global shortcut {label}: {err}"
                        );
                    }
                }
            }

            // FR-4.1: Start Embedded Local LAN Remote Server (HTTP + WebSocket + Offline QR).
            let launcher_state = app.state::<AppLauncher>().inner().clone();
            let bridge = Arc::new(TauriRemoteBridge::new(app.handle().clone(), launcher_state));
            match RemoteServer::start(bridge) {
                Ok(server) => {
                    app.manage(server);
                }
                Err(err) => {
                    eprintln!("[remote] Warning: failed to start embedded remote server: {err}");
                }
            }

            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::Destroyed = event {
                cleanup_all(window.app_handle());
            }
        })
        .invoke_handler(tauri::generate_handler![
            launch_app,
            close_active_app,
            get_active_app,
            get_audio_status,
            set_volume,
            set_mute,
            set_audio_sink,
            get_remote_info,
            regenerate_remote_token,
            quit_launcher
        ])
        .build(tauri::generate_context!())
        .expect("error while building DSSI Smart TV application");

    app.run(|app_handle, event| {
        if let RunEvent::Exit = event {
            cleanup_all(app_handle);
        }
    });
}
