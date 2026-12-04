mod audio;
mod commands;
mod config;
mod error;
mod inhibitor;
mod launcher;
mod remote;

use commands::app_commands::{close_active_app, get_active_app, launch_app};
use commands::audio_commands::{get_audio_status, set_audio_sink, set_mute, set_volume};
use commands::remote_commands::{get_remote_info, regenerate_remote_token};
use commands::system_commands::{cleanup_all, quit_launcher};
use config::AppConfig;
use inhibitor::InhibitorGuard;
use launcher::AppLauncher;
use remote::{RemoteServer, TauriRemoteBridge};
use std::sync::Arc;
use tauri::{Manager, RunEvent, WindowEvent};
use tauri_plugin_global_shortcut::{Code, GlobalShortcutExt, Modifiers, Shortcut, ShortcutState};

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let config = AppConfig::load_from_env();
    let launcher = AppLauncher::new(&config);
    let inhibitor = InhibitorGuard::start();

    let app = tauri::Builder::default()
        .manage(config)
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

            // FR-4.1: Start Embedded Local LAN Remote Server if enabled via `DSSI_REMOTE_ENABLED`.
            let cfg = app.state::<AppConfig>().inner().clone();
            if cfg.remote_enabled {
                let launcher_state = app.state::<AppLauncher>().inner().clone();
                let bridge =
                    Arc::new(TauriRemoteBridge::new(app.handle().clone(), launcher_state));
                match RemoteServer::start(&cfg, bridge) {
                    Ok(server) => {
                        app.manage(server);
                    }
                    Err(err) => {
                        eprintln!(
                            "[remote] Warning: failed to start embedded remote server: {err}"
                        );
                    }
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
