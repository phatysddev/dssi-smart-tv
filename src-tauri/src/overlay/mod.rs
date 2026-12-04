use crate::config::{OSD_HUD_DISPLAY_DURATION, OSD_HUD_FADE_GRACE};
use crate::launcher::AppLauncher;
use crate::remote::protocol::{NavKey, RemoteCommandPayload, REMOTE_COMMAND_EVENT};
use serde::Serialize;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager};

pub const OSD_HUD_EVENT: &str = "osd-hud";
pub const OVERLAY_SETTINGS_CHANGED_EVENT: &str = "overlay-settings-changed";
pub const SETTINGS_TOGGLE_EVENT: &str = "settings-toggle";
pub const REMOTE_TEXT_INPUT_EVENT: &str = "remote-text-input";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum OsdHudKind {
    Volume,
    Mute,
    Sink,
    Remote,
    PlayPause,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OsdHudPayload {
    pub kind: OsdHudKind,
    pub volume: u8,
    pub muted: bool,
    pub label: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OverlaySettingsChangedPayload {
    pub open: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteTextInputPayload {
    pub text: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NavRoute {
    Home,
    Overlay,
    CloseAppAndOverlay,
    MusicPlayPause,
    OsKeystroke,
}

/// Returns `true` when closing quick settings needs to touch the `"overlay"` window.
/// If the overlay was neither open nor displaying a passive HUD, skipping GTK window calls
/// prevents `tao` `CursorIgnoreEvents` panics on an unrealized (`gdk::Window == None`) window.
pub(crate) fn should_update_overlay_window_on_close(was_open: bool, hud_visible: bool) -> bool {
    was_open || hud_visible
}

/// Returns `true` when `OverlayManager` thinks Quick Settings is open (`settings_open`), yet the
/// `"overlay"` window failed to become visible or hold focus (e.g. trapped behind fullscreen kiosk WM).
/// Auto-closing prevents remote D-Pad input from getting stranded inside an invisible settings menu.
pub(crate) fn should_auto_close_unfocused_overlay(
    settings_open: bool,
    is_visible: bool,
    is_focused: bool,
) -> bool {
    settings_open && (!is_visible || !is_focused)
}

/// Pure routing decision for Mobile Remote navigation commands across Home, Active App, and Overlay.
pub fn decide_nav_target(
    active_app: Option<&str>,
    overlay_settings_open: bool,
    key: NavKey,
) -> NavRoute {
    if overlay_settings_open {
        if key == NavKey::Home {
            return NavRoute::CloseAppAndOverlay;
        }
        return NavRoute::Overlay;
    }

    match active_app {
        None => NavRoute::Home,
        Some(app_id) => {
            if key == NavKey::Home {
                NavRoute::CloseAppAndOverlay
            } else if key == NavKey::PlayPause && app_id == "music" {
                NavRoute::MusicPlayPause
            } else {
                NavRoute::OsKeystroke
            }
        }
    }
}

struct OverlayInner {
    settings_open: bool,
    open_generation: u64,
    hud_visible: bool,
    hud_generation: u64,
}

#[derive(Clone)]
pub struct OverlayManager {
    inner: Arc<Mutex<OverlayInner>>,
}

impl Default for OverlayManager {
    fn default() -> Self {
        Self::new()
    }
}

fn notify_remote_state(app: &AppHandle) {
    if let Some(remote) = app.try_state::<crate::remote::RemoteServer>() {
        remote.notify_state_changed();
    }
}

fn restore_active_app_focus(app: &AppHandle) {
    let Some(pid) = app
        .try_state::<AppLauncher>()
        .and_then(|l| l.active_app_pid())
    else {
        return;
    };

    thread::spawn(move || {
        thread::sleep(Duration::from_millis(45));
        crate::remote::input_router::ensure_app_window_focused(pid);
    });
}

impl OverlayManager {
    pub fn new() -> Self {
        Self {
            inner: Arc::new(Mutex::new(OverlayInner {
                settings_open: false,
                open_generation: 0,
                hud_visible: false,
                hud_generation: 0,
            })),
        }
    }

    pub fn is_settings_open(&self) -> bool {
        self.inner
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .settings_open
    }

    /// Shows the non-intrusive top-right Passive OSD HUD pill without stealing focus from Chrome,
    /// and automatically hides the `"overlay"` window once the display + fade duration elapses.
    pub fn show_hud(&self, app: &AppHandle, payload: OsdHudPayload) {
        let (generation, settings_open) = {
            let mut guard = self.inner.lock().unwrap_or_else(|p| p.into_inner());
            guard.hud_generation += 1;
            guard.hud_visible = true;
            (guard.hud_generation, guard.settings_open)
        };

        let _ = app.emit_to("overlay", OSD_HUD_EVENT, &payload);

        if !settings_open {
            let handle = app.clone();
            let inner = Arc::clone(&self.inner);
            let _ = app.run_on_main_thread(move || {
                let still_passive = {
                    let guard = inner.lock().unwrap_or_else(|p| p.into_inner());
                    guard.hud_visible && !guard.settings_open
                };
                if still_passive {
                    if let Some(win) = handle.get_webview_window("overlay") {
                        let _ = win.set_focusable(false);
                        let _ = win.set_always_on_top(true);
                        // Show BEFORE `set_ignore_cursor_events(true)` so GTK realizes
                        // `gdk::Window` before tao calls `window.window().unwrap()`.
                        let _ = win.show();
                        let _ = win.set_ignore_cursor_events(true);
                    }
                }
            });
        }

        let hide_handle = app.clone();
        let hide_inner = Arc::clone(&self.inner);
        thread::spawn(move || {
            thread::sleep(OSD_HUD_DISPLAY_DURATION + OSD_HUD_FADE_GRACE);

            let should_hide_window = {
                let mut guard = hide_inner.lock().unwrap_or_else(|p| p.into_inner());
                if guard.hud_generation != generation {
                    return;
                }
                guard.hud_visible = false;
                !guard.settings_open
            };

            if should_hide_window {
                let inner_check = Arc::clone(&hide_inner);
                let main_handle = hide_handle.clone();
                let _ = hide_handle.run_on_main_thread(move || {
                    let can_hide = {
                        let guard = inner_check.lock().unwrap_or_else(|p| p.into_inner());
                        !guard.hud_visible && !guard.settings_open
                    };
                    if can_hide {
                        if let Some(win) = main_handle.get_webview_window("overlay") {
                            let _ = win.hide();
                        }
                        restore_active_app_focus(&main_handle);
                    }
                });
            }
        });
    }

    /// Opens the Slide-Over Quick Settings Overlay on top of the active streaming app and grants it focus.
    pub fn open_quick_settings(&self, app: &AppHandle) {
        let open_generation = {
            let mut guard = self.inner.lock().unwrap_or_else(|p| p.into_inner());
            guard.open_generation += 1;
            guard.settings_open = true;
            guard.open_generation
        };

        let _ = app.emit_to(
            "overlay",
            OVERLAY_SETTINGS_CHANGED_EVENT,
            OverlaySettingsChangedPayload { open: true },
        );
        notify_remote_state(app);

        let handle = app.clone();
        let inner = Arc::clone(&self.inner);
        let _ = app.run_on_main_thread(move || {
            let should_open = inner
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .settings_open;
            if should_open {
                if let Some(win) = handle.get_webview_window("overlay") {
                    let _ = win.set_focusable(true);
                    let _ = win.set_always_on_top(true);
                    if win.is_minimized().unwrap_or(false) {
                        let _ = win.unminimize();
                    }
                    if !win.is_fullscreen().unwrap_or(false) {
                        let _ = win.set_fullscreen(true);
                    }
                    let _ = win.show();
                    let _ = win.set_ignore_cursor_events(false);
                    let _ = win.set_focus();
                }
            }
        });

        let verify_handle = app.clone();
        let verify_manager = self.clone();
        thread::spawn(move || {
            thread::sleep(Duration::from_millis(180));
            {
                let guard = verify_manager
                    .inner
                    .lock()
                    .unwrap_or_else(|p| p.into_inner());
                if !guard.settings_open || guard.open_generation != open_generation {
                    return;
                }
            }

            let nudge_handle = verify_handle.clone();
            let nudge_inner = Arc::clone(&verify_manager.inner);
            let _ = verify_handle.run_on_main_thread(move || {
                let guard = nudge_inner.lock().unwrap_or_else(|p| p.into_inner());
                if !guard.settings_open || guard.open_generation != open_generation {
                    return;
                }
                drop(guard);
                if let Some(win) = nudge_handle.get_webview_window("overlay") {
                    if !win.is_focused().unwrap_or(false) {
                        let _ = win.set_always_on_top(true);
                        let _ = win.set_focus();
                    }
                }
            });

            thread::sleep(Duration::from_millis(250));
            {
                let guard = verify_manager
                    .inner
                    .lock()
                    .unwrap_or_else(|p| p.into_inner());
                if !guard.settings_open || guard.open_generation != open_generation {
                    return;
                }
            }

            let final_handle = verify_handle.clone();
            let final_manager = verify_manager.clone();
            let _ = verify_handle.run_on_main_thread(move || {
                let still_open = {
                    let guard = final_manager
                        .inner
                        .lock()
                        .unwrap_or_else(|p| p.into_inner());
                    guard.settings_open && guard.open_generation == open_generation
                };
                if !still_open {
                    return;
                }

                let (is_visible, is_focused) = final_handle
                    .get_webview_window("overlay")
                    .map(|win| {
                        (
                            win.is_visible().unwrap_or(false),
                            win.is_focused().unwrap_or(false),
                        )
                    })
                    .unwrap_or((false, false));

                if should_auto_close_unfocused_overlay(true, is_visible, is_focused) {
                    eprintln!(
                        "[overlay] Quick Settings failed to gain visibility/focus above active app; closing to prevent stuck remote input."
                    );
                    final_manager.close_quick_settings(&final_handle);
                }
            });
        });
    }

    /// Closes the Slide-Over Quick Settings Overlay and yields OS focus back to Chrome beneath.
    pub fn close_quick_settings(&self, app: &AppHandle) {
        let (was_open, hud_visible) = {
            let mut guard = self.inner.lock().unwrap_or_else(|p| p.into_inner());
            let prev = guard.settings_open;
            guard.open_generation += 1;
            guard.settings_open = false;
            (prev, guard.hud_visible)
        };

        if was_open {
            let _ = app.emit_to(
                "overlay",
                OVERLAY_SETTINGS_CHANGED_EVENT,
                OverlaySettingsChangedPayload { open: false },
            );
            notify_remote_state(app);
        }

        if !should_update_overlay_window_on_close(was_open, hud_visible) {
            return;
        }

        let handle = app.clone();
        let inner = Arc::clone(&self.inner);
        let _ = app.run_on_main_thread(move || {
            let (is_open, is_hud) = {
                let guard = inner.lock().unwrap_or_else(|p| p.into_inner());
                (guard.settings_open, guard.hud_visible)
            };
            if !is_open {
                if let Some(win) = handle.get_webview_window("overlay") {
                    if win.is_visible().unwrap_or(false) {
                        let _ = win.set_ignore_cursor_events(true);
                    }
                    let _ = win.set_focusable(false);
                    if !is_hud && !hud_visible {
                        let _ = win.hide();
                    }
                }
                if was_open {
                    restore_active_app_focus(&handle);
                }
            }
        });
    }

    /// Dual-mode settings toggle:
    /// - Home (`activeApp == null`) -> toggles Full-Screen Settings in `"main"`
    /// - Streaming app active -> toggles Slide-Over Quick Settings in `"overlay"`
    pub fn toggle_settings(&self, app: &AppHandle, launcher: &AppLauncher) {
        if launcher.active_app_id().is_none() {
            if self.is_settings_open() {
                self.close_quick_settings(app);
            }
            let _ = app.emit_to("main", SETTINGS_TOGGLE_EVENT, ());
        } else if self.is_settings_open() {
            self.close_quick_settings(app);
        } else {
            self.open_quick_settings(app);
        }
    }

    /// Emits a navigation action exclusively to the `"overlay"` window while quick settings is open.
    pub fn dispatch_overlay_nav(&self, app: &AppHandle, key: NavKey) {
        let _ = app.emit_to(
            "overlay",
            REMOTE_COMMAND_EVENT,
            RemoteCommandPayload { action: key },
        );
    }

    /// Emits remote text/password input to the active Settings window (`"overlay"` or `"main"`).
    pub fn dispatch_text_input(&self, app: &AppHandle, text: String) {
        let target = if self.is_settings_open() {
            "overlay"
        } else {
            "main"
        };
        let _ = app.emit_to(
            target,
            REMOTE_TEXT_INPUT_EVENT,
            RemoteTextInputPayload { text },
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn smart_remote_routing_isolates_overlay_from_chrome_and_handles_home() {
        // When Overlay Quick Settings is open over YouTube/Netflix, nav keys stay in Overlay
        for key in [
            NavKey::Up,
            NavKey::Down,
            NavKey::Left,
            NavKey::Right,
            NavKey::Select,
            NavKey::Back,
            NavKey::PlayPause,
        ] {
            assert_eq!(decide_nav_target(Some("netflix"), true, key), NavRoute::Overlay);
        }

        // Pressing Home while Overlay is open closes both the active app and the overlay
        assert_eq!(
            decide_nav_target(Some("youtube"), true, NavKey::Home),
            NavRoute::CloseAppAndOverlay
        );

        // When Overlay is closed and an app is active, navigation goes to OS keystroke (music PlayPause uses IPC)
        assert_eq!(
            decide_nav_target(Some("youtube"), false, NavKey::Up),
            NavRoute::OsKeystroke
        );
        assert_eq!(
            decide_nav_target(Some("music"), false, NavKey::PlayPause),
            NavRoute::MusicPlayPause
        );
        assert_eq!(
            decide_nav_target(Some("netflix"), false, NavKey::Home),
            NavRoute::CloseAppAndOverlay
        );

        // When idle on Home, navigation goes to Home Launcher
        assert_eq!(
            decide_nav_target(None, false, NavKey::Select),
            NavRoute::Home
        );
    }

    #[test]
    fn close_quick_settings_skips_unrealized_overlay_when_idle() {
        assert!(!should_update_overlay_window_on_close(false, false));
        assert!(should_update_overlay_window_on_close(true, false));
        assert!(should_update_overlay_window_on_close(false, true));
        assert!(should_update_overlay_window_on_close(true, true));
    }

    #[test]
    fn auto_close_guard_triggers_only_when_overlay_is_open_and_unfocused_or_hidden() {
        assert!(!should_auto_close_unfocused_overlay(false, false, false));
        assert!(!should_auto_close_unfocused_overlay(false, true, false));
        assert!(should_auto_close_unfocused_overlay(true, false, false));
        assert!(should_auto_close_unfocused_overlay(true, true, false));
        assert!(should_auto_close_unfocused_overlay(true, false, true));
        assert!(!should_auto_close_unfocused_overlay(true, true, true));
    }
}
