mod audio;
mod bluetooth;
mod commands;
mod config;
mod error;
mod game;
mod inhibitor;
mod launcher;
mod network;
mod overlay;
mod remote;

use commands::app_commands::{close_active_app, get_active_app, launch_app};
use commands::audio_commands::{
    get_audio_status, set_audio_sink, set_audio_source, set_input_mute, set_input_volume, set_mute,
    set_volume,
};
use commands::bluetooth_commands::{
    connect_bluetooth_device, disconnect_bluetooth_device, get_bluetooth_status,
    scan_bluetooth_devices, set_bluetooth_power,
};
use commands::game_commands::{
    end_game_session, game_pad_vibrate, game_save_data, game_set_controller, game_set_pad_hud,
    get_game_session, list_games, start_game_session, TauriGameBridge,
};
use commands::network_commands::{connect_wifi, disconnect_wifi, get_wifi_status, set_wifi_enabled};
use commands::overlay_commands::{close_overlay_settings, toggle_settings};
use commands::remote_commands::{get_remote_info, regenerate_remote_token};
use commands::system_commands::{cleanup_all, quit_launcher};
use config::AppConfig;
use inhibitor::InhibitorGuard;
use launcher::AppLauncher;
use overlay::OverlayManager;
use remote::{NavKey, RemoteCommandPayload, RemoteServer, TauriRemoteBridge, REMOTE_COMMAND_EVENT};
use std::sync::Arc;
use tauri::{Emitter, Manager, RunEvent, WindowEvent};
use tauri_plugin_global_shortcut::{Code, GlobalShortcutExt, Modifiers, Shortcut, ShortcutState};

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let config = AppConfig::load_from_env();
    let launcher = AppLauncher::new(&config);
    let inhibitor = InhibitorGuard::start();
    let overlay_manager = OverlayManager::new();
    let game_hub = game::GameHub::with_dirs(
        game::registry::resolve_games_dirs(config.games_dir.clone(), None),
        Arc::new(game::NoopGameBridge),
    );

    let alt_s_shortcut = Shortcut::new(Some(Modifiers::ALT), Code::KeyS);

    let app = tauri::Builder::default()
        .manage(config)
        .manage(launcher)
        .manage(inhibitor)
        .manage(overlay_manager)
        .manage(game_hub)
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(move |app, shortcut, event| {
                    if event.state == ShortcutState::Pressed {
                        if shortcut == &alt_s_shortcut {
                            if let (Some(overlay), Some(launcher)) =
                                (app.try_state::<OverlayManager>(), app.try_state::<AppLauncher>())
                            {
                                overlay.toggle_settings(app, &launcher);
                            }
                        } else if let Some(launcher) = app.try_state::<AppLauncher>() {
                            if launcher.active_app_id().is_some() {
                                let _ = launcher.close_active_app(app);
                            } else {
                                if let Some(hub) = app.try_state::<game::GameHub>() {
                                    hub.end_session();
                                }
                                let _ = app.emit_to(
                                    "main",
                                    REMOTE_COMMAND_EVENT,
                                    RemoteCommandPayload {
                                        action: NavKey::Home,
                                    },
                                );
                            }
                        }
                    }
                })
                .build(),
        )
        .setup(|app| {
            // FR-2.5: Register ONLY F12, Alt+Home, and Alt+S as global shortcuts.
            // NEVER register Escape or single-letter keys (R, Q, S) globally.
            let shortcuts = [
                ("F12", Shortcut::new(None, Code::F12)),
                ("Alt+Home", Shortcut::new(Some(Modifiers::ALT), Code::Home)),
                ("Alt+S", Shortcut::new(Some(Modifiers::ALT), Code::KeyS)),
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
            let resource_dir = app.path().resource_dir().ok();
            let hub = app.state::<game::GameHub>().inner().clone();
            hub.set_games_dirs(game::registry::resolve_games_dirs(
                cfg.games_dir.clone(),
                resource_dir,
            ));
            hub.set_bridge(Arc::new(TauriGameBridge::new(app.handle().clone())));

            if cfg.remote_enabled {
                let launcher_state = app.state::<AppLauncher>().inner().clone();
                let overlay_state = app.state::<OverlayManager>().inner().clone();
                let bridge = Arc::new(TauriRemoteBridge::new(
                    app.handle().clone(),
                    launcher_state,
                    overlay_state,
                ));
                match RemoteServer::start(&cfg, bridge, hub) {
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
            let label = window.label();
            match event {
                WindowEvent::Destroyed if label == "main" => {
                    cleanup_all(window.app_handle());
                }
                WindowEvent::CloseRequested { api, .. } if label == "overlay" => {
                    api.prevent_close();
                    if let Some(overlay) = window.app_handle().try_state::<OverlayManager>() {
                        overlay.close_quick_settings(window.app_handle());
                    }
                }
                _ => {}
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
            set_input_volume,
            set_input_mute,
            set_audio_source,
            get_wifi_status,
            set_wifi_enabled,
            connect_wifi,
            disconnect_wifi,
            get_bluetooth_status,
            set_bluetooth_power,
            scan_bluetooth_devices,
            connect_bluetooth_device,
            disconnect_bluetooth_device,
            close_overlay_settings,
            toggle_settings,
            get_remote_info,
            regenerate_remote_token,
            list_games,
            start_game_session,
            get_game_session,
            end_game_session,
            game_pad_vibrate,
            game_save_data,
            game_set_controller,
            game_set_pad_hud,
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
