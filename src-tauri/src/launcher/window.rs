use crate::config::WINDOW_FOCUS_RETRY_DELAY;
use std::sync::Arc;
use std::thread;
use tauri::{AppHandle, Manager};

/// Applies fullscreen + focus restoration immediately on the main Tauri window.
pub fn apply_window_focus(app_handle: &AppHandle) {
    if let Some(window) = app_handle.get_webview_window("main") {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_fullscreen(true);
        let _ = window.set_always_on_top(true);
        let _ = window.set_focus();
        let _ = window.set_always_on_top(false);
    }
}

/// Restores and focuses the main Tauri fullscreen window reliably across Linux (X11/Wayland)
/// and macOS, scheduling a follow-up pass once the compositor tears down Chrome's surface.
pub fn focus_main_window<F>(app_handle: &AppHandle, is_idle: Arc<F>)
where
    F: Fn() -> bool + Send + Sync + 'static,
{
    apply_window_focus(app_handle);

    let handle = app_handle.clone();
    thread::spawn(move || {
        thread::sleep(WINDOW_FOCUS_RETRY_DELAY);
        if is_idle() {
            let h = handle.clone();
            let _ = handle.run_on_main_thread(move || {
                apply_window_focus(&h);
            });
        }
    });
}
