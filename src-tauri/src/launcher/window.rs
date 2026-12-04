use crate::config::{WINDOW_FOCUS_RETRY_DELAY, WINDOW_HIDE_AFTER_LAUNCH_DELAY};
use std::sync::Arc;
use std::thread;
use std::time::Duration;
use tauri::{AppHandle, Manager};

/// Returns `true` when the active launcher generation still matches `expected_generation`,
/// ensuring a delayed `window.hide()` never hides the window after an app closed or switched.
pub(crate) fn should_hide_window_for_generation(
    active_generation: Option<u64>,
    expected_generation: u64,
) -> bool {
    active_generation == Some(expected_generation)
}

/// Sleeps for `delay` and executes `action` only if `should_run` still returns `true`.
pub(crate) fn run_delayed_if<F, A>(delay: Duration, should_run: F, action: A)
where
    F: FnOnce() -> bool,
    A: FnOnce(),
{
    thread::sleep(delay);
    if should_run() {
        action();
    }
}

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

/// Hides the main Tauri window shortly after Chrome launches so WebKitGTK stops
/// background compositing and software repaints while a streaming app is active.
///
/// Re-checks `should_hide` both after the brief delay and inside the GTK main thread
/// so a fast exit or app switch cannot leave the launcher hidden.
pub fn hide_main_window_if_active<F>(app_handle: &AppHandle, should_hide: Arc<F>)
where
    F: Fn() -> bool + Send + Sync + 'static,
{
    let handle = app_handle.clone();
    thread::spawn(move || {
        let check_after_delay = Arc::clone(&should_hide);
        run_delayed_if(
            WINDOW_HIDE_AFTER_LAUNCH_DELAY,
            move || check_after_delay(),
            move || {
                let h = handle.clone();
                let check_on_main = Arc::clone(&should_hide);
                let _ = handle.run_on_main_thread(move || {
                    if check_on_main() {
                        if let Some(window) = h.get_webview_window("main") {
                            let _ = window.hide();
                        }
                    }
                });
            },
        );
    });
}

/// Restores and focuses the main Tauri fullscreen window reliably across Linux (X11/Wayland)
/// and macOS, serializing visibility transitions on the main thread and scheduling a
/// follow-up pass once the compositor tears down Chrome's surface.
pub fn focus_main_window<F>(app_handle: &AppHandle, is_idle: Arc<F>)
where
    F: Fn() -> bool + Send + Sync + 'static,
{
    let immediate_handle = app_handle.clone();
    let immediate_idle = Arc::clone(&is_idle);
    let _ = app_handle.run_on_main_thread(move || {
        if immediate_idle() {
            apply_window_focus(&immediate_handle);
        }
    });

    let retry_handle = app_handle.clone();
    thread::spawn(move || {
        let check_after_delay = Arc::clone(&is_idle);
        run_delayed_if(
            WINDOW_FOCUS_RETRY_DELAY,
            move || check_after_delay(),
            move || {
                let h = retry_handle.clone();
                let check_on_main = Arc::clone(&is_idle);
                let _ = retry_handle.run_on_main_thread(move || {
                    if check_on_main() {
                        apply_window_focus(&h);
                    }
                });
            },
        );
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, Ordering};

    #[test]
    fn should_hide_window_matches_only_expected_active_generation() {
        assert!(should_hide_window_for_generation(Some(3), 3));
        assert!(!should_hide_window_for_generation(None, 3));
        assert!(!should_hide_window_for_generation(Some(4), 3));
        assert!(!should_hide_window_for_generation(Some(2), 3));
    }

    #[test]
    fn run_delayed_if_executes_only_when_predicate_remains_true() {
        let ran_true = Arc::new(AtomicBool::new(false));
        let ran_true_flag = Arc::clone(&ran_true);
        run_delayed_if(
            Duration::from_millis(5),
            || true,
            move || ran_true_flag.store(true, Ordering::SeqCst),
        );
        assert!(ran_true.load(Ordering::SeqCst));

        let still_active = Arc::new(AtomicBool::new(true));
        let check_flag = Arc::clone(&still_active);
        let ran_cancelled = Arc::new(AtomicBool::new(false));
        let ran_cancelled_flag = Arc::clone(&ran_cancelled);
        still_active.store(false, Ordering::SeqCst);
        run_delayed_if(
            Duration::from_millis(5),
            move || check_flag.load(Ordering::SeqCst),
            move || ran_cancelled_flag.store(true, Ordering::SeqCst),
        );
        assert!(!ran_cancelled.load(Ordering::SeqCst));
    }
}
