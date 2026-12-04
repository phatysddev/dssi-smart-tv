use crate::remote::protocol::{clamp_mouse_delta, clamp_mouse_scroll, MouseButton, NavKey};

/// Sends a synthetic OS-level keystroke to the currently focused streaming app window (FR-4.4).
///
/// Accepts ONLY the strictly typed `NavKey` enum — never arbitrary strings — eliminating
/// any possibility of command or key-sequence injection into `libxdo`, `xdotool`, or `osascript`.
#[allow(dead_code)]
pub fn send_os_keystroke(key: NavKey) {
    send_os_keystroke_to_pid(key, None);
}

/// Ensures the visible top-level window belonging to `target_pid` currently holds OS input focus.
pub fn ensure_app_window_focused(target_pid: u32) {
    #[cfg(target_os = "linux")]
    {
        linux_xdo::ensure_pid_window_focused(target_pid);
    }

    #[cfg(not(target_os = "linux"))]
    {
        let _ = target_pid;
    }
}

/// Sends a synthetic OS-level keystroke, verifying/restoring X11 focus onto `target_pid` first
/// on Linux when provided so Openbox cannot silently swallow navigation keys.
pub fn send_os_keystroke_to_pid(key: NavKey, target_pid: Option<u32>) {
    #[cfg(target_os = "linux")]
    {
        send_os_keystroke_linux(key, target_pid);
    }

    #[cfg(target_os = "macos")]
    {
        let _ = target_pid;
        send_os_keystroke_macos(key);
    }

    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
    {
        let _ = (key, target_pid);
    }
}

/// Moves the OS mouse cursor by relative `(dx, dy)` pixels (clamped to safe bounds).
pub fn send_os_mouse_move(dx: i16, dy: i16) {
    let (dx, dy) = clamp_mouse_delta(dx, dy);
    if dx == 0 && dy == 0 {
        return;
    }

    #[cfg(target_os = "linux")]
    {
        send_os_mouse_move_linux(dx, dy);
    }

    #[cfg(target_os = "macos")]
    {
        send_os_mouse_move_macos(dx, dy);
    }

    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
    {
        let _ = (dx, dy);
    }
}

/// Sends a synthetic OS mouse click using a strictly typed `MouseButton`.
pub fn send_os_mouse_click(button: MouseButton) {
    #[cfg(target_os = "linux")]
    {
        send_os_mouse_click_linux(button);
    }

    #[cfg(target_os = "macos")]
    {
        send_os_mouse_click_macos(button);
    }

    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
    {
        let _ = button;
    }
}

/// Sends vertical scroll wheel steps (`dy > 0` scrolls down, `dy < 0` scrolls up), clamped to safe bounds.
pub fn send_os_mouse_scroll(dy: i16) {
    let dy = clamp_mouse_scroll(dy);
    if dy == 0 {
        return;
    }

    #[cfg(target_os = "linux")]
    {
        send_os_mouse_scroll_linux(dy);
    }

    #[cfg(target_os = "macos")]
    {
        send_os_mouse_scroll_macos(dy);
    }

    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
    {
        let _ = dy;
    }
}

#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub(crate) fn map_linux_x11_key(key: NavKey) -> Option<&'static str> {
    match key {
        NavKey::Up => Some("Up"),
        NavKey::Down => Some("Down"),
        NavKey::Left => Some("Left"),
        NavKey::Right => Some("Right"),
        NavKey::Select => Some("Return"),
        NavKey::Back => Some("Escape"),
        NavKey::PlayPause => Some("space"),
        NavKey::Home => None,
    }
}

#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub(crate) fn map_linux_x11_mouse_button(button: MouseButton) -> i32 {
    match button {
        MouseButton::Left => 1,
        MouseButton::Right => 3,
    }
}

/// Maps clamped vertical scroll delta to `(x11_button, repeat_steps)`:
/// `dy > 0` -> scroll down (X11 button 5), `dy < 0` -> scroll up (X11 button 4).
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub(crate) fn map_linux_x11_scroll(dy: i16) -> Option<(i32, u16)> {
    let clamped = clamp_mouse_scroll(dy);
    if clamped == 0 {
        return None;
    }
    let button = if clamped > 0 { 5 } else { 4 };
    Some((button, clamped.unsigned_abs()))
}

// ---------------------------------------------------------------------------
// Linux Implementation: Cached libxdo Handle + xdotool Fallback
// ---------------------------------------------------------------------------

#[cfg(target_os = "linux")]
mod linux_xdo {
    use super::{
        map_linux_x11_key, map_linux_x11_mouse_button, map_linux_x11_scroll, MouseButton, NavKey,
    };
    use crate::launcher::chrome::sanitize_child_env;
    use std::ffi::{c_char, c_int, c_uint, c_ulong, c_void, CString};
    use std::ptr;
    use std::sync::{Mutex, OnceLock};
    use std::thread;
    use std::time::Duration;

    type XdoNewFn = unsafe extern "C" fn(*const c_char) -> *mut c_void;
    type XdoFreeFn = unsafe extern "C" fn(*mut c_void);
    type XdoSendKeyseqFn =
        unsafe extern "C" fn(*const c_void, c_ulong, *const c_char, c_uint) -> c_int;
    type XdoMoveMouseRelFn = unsafe extern "C" fn(*const c_void, c_int, c_int) -> c_int;
    type XdoMouseBtnFn = unsafe extern "C" fn(*const c_void, c_ulong, c_int) -> c_int;
    type XdoGetFocusedWindowFn = unsafe extern "C" fn(*const c_void, *mut c_ulong) -> c_int;
    type XdoGetPidWindowFn = unsafe extern "C" fn(*const c_void, c_ulong) -> c_int;

    const CURRENT_WINDOW: c_ulong = 0;
    const CLICK_RELEASE_DELAY: Duration = Duration::from_millis(8);

    struct XdoLibrary {
        _lib_handle: *mut c_void,
        xdo_new: XdoNewFn,
        xdo_free: XdoFreeFn,
        xdo_send_keysequence_window: XdoSendKeyseqFn,
        xdo_move_mouse_relative: XdoMoveMouseRelFn,
        xdo_mouse_down: XdoMouseBtnFn,
        xdo_mouse_up: XdoMouseBtnFn,
        xdo_get_focused_window_sane: Option<XdoGetFocusedWindowFn>,
        xdo_get_pid_window: Option<XdoGetPidWindowFn>,
    }

    // SAFETY: Function pointers and the loaded dynamic library handle are immutable after initialization.
    unsafe impl Send for XdoLibrary {}
    unsafe impl Sync for XdoLibrary {}

    impl XdoLibrary {
        fn load() -> Option<Self> {
            unsafe {
                let mut handle = ptr::null_mut();
                for lib_name in [b"libxdo.so.3\0".as_slice(), b"libxdo.so\0".as_slice()] {
                    handle = libc::dlopen(lib_name.as_ptr().cast::<c_char>(), libc::RTLD_LAZY);
                    if !handle.is_null() {
                        break;
                    }
                }
                if handle.is_null() {
                    return None;
                }

                let sym_new = libc::dlsym(handle, c"xdo_new".as_ptr());
                let sym_free = libc::dlsym(handle, c"xdo_free".as_ptr());
                let sym_send = libc::dlsym(handle, c"xdo_send_keysequence_window".as_ptr());
                let sym_move = libc::dlsym(handle, c"xdo_move_mouse_relative".as_ptr());
                let sym_down = libc::dlsym(handle, c"xdo_mouse_down".as_ptr());
                let sym_up = libc::dlsym(handle, c"xdo_mouse_up".as_ptr());
                let sym_focused = libc::dlsym(handle, c"xdo_get_focused_window_sane".as_ptr());
                let sym_pid_win = libc::dlsym(handle, c"xdo_get_pid_window".as_ptr());

                if sym_new.is_null()
                    || sym_free.is_null()
                    || sym_send.is_null()
                    || sym_move.is_null()
                    || sym_down.is_null()
                    || sym_up.is_null()
                {
                    libc::dlclose(handle);
                    return None;
                }

                Some(Self {
                    _lib_handle: handle,
                    xdo_new: std::mem::transmute::<*mut c_void, XdoNewFn>(sym_new),
                    xdo_free: std::mem::transmute::<*mut c_void, XdoFreeFn>(sym_free),
                    xdo_send_keysequence_window: std::mem::transmute::<*mut c_void, XdoSendKeyseqFn>(
                        sym_send,
                    ),
                    xdo_move_mouse_relative: std::mem::transmute::<*mut c_void, XdoMoveMouseRelFn>(
                        sym_move,
                    ),
                    xdo_mouse_down: std::mem::transmute::<*mut c_void, XdoMouseBtnFn>(sym_down),
                    xdo_mouse_up: std::mem::transmute::<*mut c_void, XdoMouseBtnFn>(sym_up),
                    xdo_get_focused_window_sane: if sym_focused.is_null() {
                        None
                    } else {
                        Some(std::mem::transmute::<*mut c_void, XdoGetFocusedWindowFn>(
                            sym_focused,
                        ))
                    },
                    xdo_get_pid_window: if sym_pid_win.is_null() {
                        None
                    } else {
                        Some(std::mem::transmute::<*mut c_void, XdoGetPidWindowFn>(
                            sym_pid_win,
                        ))
                    },
                })
            }
        }
    }

    struct XdoInstance {
        ptr: *mut c_void,
    }

    // SAFETY: Access to `XdoInstance` is strictly serialized via `XDO_INSTANCE` Mutex.
    unsafe impl Send for XdoInstance {}

    static XDO_LIB: OnceLock<Option<XdoLibrary>> = OnceLock::new();
    static XDO_INSTANCE: Mutex<Option<XdoInstance>> = Mutex::new(None);

    /// Runs an operation using the cached `libxdo` symbols and reused `xdo_t*` display handle.
    /// Avoids repeated `dlopen`/`dlclose` and X11 reconnects during 60fps pointer motion.
    fn with_cached_xdo<F>(op: F) -> bool
    where
        F: FnOnce(&XdoLibrary, *mut c_void) -> c_int,
    {
        let Some(lib) = XDO_LIB.get_or_init(XdoLibrary::load).as_ref() else {
            return false;
        };

        let mut guard = XDO_INSTANCE.lock().unwrap_or_else(|p| p.into_inner());
        let xdo_ptr = if let Some(inst) = guard.as_ref() {
            inst.ptr
        } else {
            let created = unsafe { (lib.xdo_new)(ptr::null()) };
            if created.is_null() {
                return false;
            }
            *guard = Some(XdoInstance { ptr: created });
            created
        };

        let rc = op(lib, xdo_ptr);
        if rc != 0 {
            // Reset handle if the X11 display connection errored so the next call reconnects cleanly.
            if let Some(old) = guard.take() {
                unsafe {
                    (lib.xdo_free)(old.ptr);
                }
            }
            return false;
        }
        true
    }

    /// Verifies in-process via cached libxdo that `target_pid` owns the focused X11 window;
    /// if focus drifted elsewhere (e.g. Openbox after overlay hide), restores focus via `xdotool`.
    pub fn ensure_pid_window_focused(target_pid: u32) {
        let Ok(target_c_pid) = c_int::try_from(target_pid) else {
            return;
        };

        let mut already_focused = false;
        let _ = with_cached_xdo(|lib, xdo| {
            let (Some(get_focused), Some(get_pid)) =
                (lib.xdo_get_focused_window_sane, lib.xdo_get_pid_window)
            else {
                return 0;
            };
            let mut focused_win: c_ulong = 0;
            let rc = unsafe { get_focused(xdo, &mut focused_win) };
            if rc != 0 {
                return 1;
            }
            if focused_win != 0 {
                let focused_pid = unsafe { get_pid(xdo, focused_win) };
                if focused_pid == target_c_pid {
                    already_focused = true;
                }
            }
            0
        });

        if already_focused {
            return;
        }

        let pid_str = target_pid.to_string();
        let mut cmd = std::process::Command::new("xdotool");
        sanitize_child_env(&mut cmd);
        let _ = cmd
            .args([
                "search",
                "--onlyvisible",
                "--pid",
                &pid_str,
                "windowactivate",
                "--sync",
            ])
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status();
    }

    pub fn send_keystroke_to_pid(key: NavKey, target_pid: Option<u32>) {
        let Some(x11_key) = map_linux_x11_key(key) else {
            return;
        };

        if let Some(pid) = target_pid {
            ensure_pid_window_focused(pid);
        }

        let sent = CString::new(x11_key).ok().is_some_and(|c_key| {
            with_cached_xdo(|lib, xdo| unsafe {
                (lib.xdo_send_keysequence_window)(xdo, CURRENT_WINDOW, c_key.as_ptr(), 12_000)
            })
        });
        if sent {
            return;
        }

        // Fallback to `xdotool` CLI if libxdo shared library is unavailable at runtime.
        let mut cmd = std::process::Command::new("xdotool");
        sanitize_child_env(&mut cmd);
        let _ = cmd.args(["key", "--clearmodifiers", x11_key]).status();
    }

    pub fn send_mouse_move(dx: i16, dy: i16) {
        let moved = with_cached_xdo(|lib, xdo| unsafe {
            (lib.xdo_move_mouse_relative)(xdo, c_int::from(dx), c_int::from(dy))
        });
        if moved {
            return;
        }

        let mut cmd = std::process::Command::new("xdotool");
        sanitize_child_env(&mut cmd);
        let _ = cmd
            .args(["mousemove_relative", "--", &dx.to_string(), &dy.to_string()])
            .status();
    }

    pub fn send_mouse_click(button: MouseButton) {
        let btn = map_linux_x11_mouse_button(button);
        let clicked = with_cached_xdo(|lib, xdo| unsafe {
            let down_rc = (lib.xdo_mouse_down)(xdo, CURRENT_WINDOW, btn);
            thread::sleep(CLICK_RELEASE_DELAY);
            let up_rc = (lib.xdo_mouse_up)(xdo, CURRENT_WINDOW, btn);
            if down_rc == 0 && up_rc == 0 {
                0
            } else {
                1
            }
        });
        if clicked {
            return;
        }

        let mut cmd = std::process::Command::new("xdotool");
        sanitize_child_env(&mut cmd);
        let _ = cmd.args(["click", "--", &btn.to_string()]).status();
    }

    pub fn send_mouse_scroll(dy: i16) {
        let Some((btn, steps)) = map_linux_x11_scroll(dy) else {
            return;
        };

        let scrolled = with_cached_xdo(|lib, xdo| unsafe {
            for _ in 0..steps {
                let down_rc = (lib.xdo_mouse_down)(xdo, CURRENT_WINDOW, btn);
                let up_rc = (lib.xdo_mouse_up)(xdo, CURRENT_WINDOW, btn);
                if down_rc != 0 || up_rc != 0 {
                    return 1;
                }
            }
            0
        });
        if scrolled {
            return;
        }

        let mut cmd = std::process::Command::new("xdotool");
        sanitize_child_env(&mut cmd);
        let _ = cmd
            .args([
                "click",
                "--repeat",
                &steps.to_string(),
                "--delay",
                "12",
                "--",
                &btn.to_string(),
            ])
            .status();
    }
}

#[cfg(target_os = "linux")]
fn send_os_keystroke_linux(key: NavKey, target_pid: Option<u32>) {
    linux_xdo::send_keystroke_to_pid(key, target_pid);
}

#[cfg(target_os = "linux")]
fn send_os_mouse_move_linux(dx: i16, dy: i16) {
    linux_xdo::send_mouse_move(dx, dy);
}

#[cfg(target_os = "linux")]
fn send_os_mouse_click_linux(button: MouseButton) {
    linux_xdo::send_mouse_click(button);
}

#[cfg(target_os = "linux")]
fn send_os_mouse_scroll_linux(dy: i16) {
    linux_xdo::send_mouse_scroll(dy);
}

// ---------------------------------------------------------------------------
// macOS Implementation: osascript (Keys) + CoreGraphics FFI (Mouse & Scroll)
// ---------------------------------------------------------------------------

#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub(crate) fn map_macos_key_code(key: NavKey) -> Option<u16> {
    match key {
        NavKey::Up => Some(126),
        NavKey::Down => Some(125),
        NavKey::Left => Some(123),
        NavKey::Right => Some(124),
        NavKey::Select => Some(36),
        NavKey::Back => Some(53),
        NavKey::PlayPause => Some(49),
        NavKey::Home => None,
    }
}

/// Maps `MouseButton` to macOS CoreGraphics `(down_event_type, up_event_type, cg_mouse_button)`.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub(crate) fn map_macos_mouse_events(button: MouseButton) -> (u32, u32, u32) {
    match button {
        // kCGEventLeftMouseDown = 1, kCGEventLeftMouseUp = 2, kCGMouseButtonLeft = 0
        MouseButton::Left => (1, 2, 0),
        // kCGEventRightMouseDown = 3, kCGEventRightMouseUp = 4, kCGMouseButtonRight = 1
        MouseButton::Right => (3, 4, 1),
    }
}

/// Maps protocol scroll delta (`dy > 0` = scroll down) to macOS `CGEventCreateScrollWheelEvent`
/// line units (negative = scroll down, positive = scroll up).
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub(crate) fn map_macos_scroll_wheel_lines(dy: i16) -> i32 {
    -i32::from(clamp_mouse_scroll(dy))
}

#[cfg(target_os = "macos")]
mod macos_cg {
    use super::{map_macos_key_code, map_macos_mouse_events, map_macos_scroll_wheel_lines, MouseButton, NavKey};
    use crate::launcher::chrome::sanitize_child_env;
    use std::ffi::c_void;
    use std::ptr;
    use std::thread;
    use std::time::Duration;

    type CGEventRef = *mut c_void;
    type CGEventSourceRef = *const c_void;
    type CGEventType = u32;
    type CGMouseButton = u32;
    type CGEventTapLocation = u32;
    type CGScrollEventUnit = u32;

    const K_CG_EVENT_MOUSE_MOVED: CGEventType = 5;
    const K_CG_MOUSE_BUTTON_LEFT: CGMouseButton = 0;
    const K_CG_HID_EVENT_TAP: CGEventTapLocation = 0;
    const K_CG_SCROLL_EVENT_UNIT_LINE: CGScrollEventUnit = 1;
    const CLICK_RELEASE_DELAY: Duration = Duration::from_millis(8);

    #[repr(C)]
    #[derive(Debug, Clone, Copy)]
    struct CGPoint {
        x: f64,
        y: f64,
    }

    #[link(name = "CoreGraphics", kind = "framework")]
    extern "C" {
        fn CGEventCreate(source: CGEventSourceRef) -> CGEventRef;
        fn CGEventGetLocation(event: CGEventRef) -> CGPoint;
        fn CGEventCreateMouseEvent(
            source: CGEventSourceRef,
            mouse_type: CGEventType,
            mouse_cursor_position: CGPoint,
            mouse_button: CGMouseButton,
        ) -> CGEventRef;
        fn CGEventCreateScrollWheelEvent(
            source: CGEventSourceRef,
            units: CGScrollEventUnit,
            wheel_count: u32,
            wheel1: i32,
            ...
        ) -> CGEventRef;
        fn CGEventPost(tap: CGEventTapLocation, event: CGEventRef);
    }

    #[link(name = "CoreFoundation", kind = "framework")]
    extern "C" {
        fn CFRelease(cf: *const c_void);
    }

    fn current_cursor_location() -> Option<CGPoint> {
        unsafe {
            let ev = CGEventCreate(ptr::null());
            if ev.is_null() {
                return None;
            }
            let loc = CGEventGetLocation(ev);
            CFRelease(ev.cast_const());
            Some(loc)
        }
    }

    pub fn send_keystroke(key: NavKey) {
        let Some(code) = map_macos_key_code(key) else {
            return;
        };

        let script = format!("tell application \"System Events\" to key code {code}");
        let mut cmd = std::process::Command::new("/usr/bin/osascript");
        sanitize_child_env(&mut cmd);
        let _ = cmd.args(["-e", &script]).status();
    }

    pub fn send_mouse_move(dx: i16, dy: i16) {
        let Some(cur) = current_cursor_location() else {
            return;
        };
        let next = CGPoint {
            x: cur.x + f64::from(dx),
            y: cur.y + f64::from(dy),
        };
        unsafe {
            let ev = CGEventCreateMouseEvent(
                ptr::null(),
                K_CG_EVENT_MOUSE_MOVED,
                next,
                K_CG_MOUSE_BUTTON_LEFT,
            );
            if !ev.is_null() {
                CGEventPost(K_CG_HID_EVENT_TAP, ev);
                CFRelease(ev.cast_const());
            }
        }
    }

    pub fn send_mouse_click(button: MouseButton) {
        let Some(loc) = current_cursor_location() else {
            return;
        };
        let (down_type, up_type, cg_btn) = map_macos_mouse_events(button);
        unsafe {
            let down_ev = CGEventCreateMouseEvent(ptr::null(), down_type, loc, cg_btn);
            if !down_ev.is_null() {
                CGEventPost(K_CG_HID_EVENT_TAP, down_ev);
                CFRelease(down_ev.cast_const());
            }
            thread::sleep(CLICK_RELEASE_DELAY);
            let up_ev = CGEventCreateMouseEvent(ptr::null(), up_type, loc, cg_btn);
            if !up_ev.is_null() {
                CGEventPost(K_CG_HID_EVENT_TAP, up_ev);
                CFRelease(up_ev.cast_const());
            }
        }
    }

    pub fn send_mouse_scroll(dy: i16) {
        let wheel1 = map_macos_scroll_wheel_lines(dy);
        if wheel1 == 0 {
            return;
        }
        unsafe {
            let ev = CGEventCreateScrollWheelEvent(
                ptr::null(),
                K_CG_SCROLL_EVENT_UNIT_LINE,
                1,
                wheel1,
            );
            if !ev.is_null() {
                CGEventPost(K_CG_HID_EVENT_TAP, ev);
                CFRelease(ev.cast_const());
            }
        }
    }
}

#[cfg(target_os = "macos")]
fn send_os_keystroke_macos(key: NavKey) {
    macos_cg::send_keystroke(key);
}

#[cfg(target_os = "macos")]
fn send_os_mouse_move_macos(dx: i16, dy: i16) {
    macos_cg::send_mouse_move(dx, dy);
}

#[cfg(target_os = "macos")]
fn send_os_mouse_click_macos(button: MouseButton) {
    macos_cg::send_mouse_click(button);
}

#[cfg(target_os = "macos")]
fn send_os_mouse_scroll_macos(dy: i16) {
    macos_cg::send_mouse_scroll(dy);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_all_typed_nav_keys_for_linux_and_macos() {
        assert_eq!(map_linux_x11_key(NavKey::Up), Some("Up"));
        assert_eq!(map_linux_x11_key(NavKey::Down), Some("Down"));
        assert_eq!(map_linux_x11_key(NavKey::Left), Some("Left"));
        assert_eq!(map_linux_x11_key(NavKey::Right), Some("Right"));
        assert_eq!(map_linux_x11_key(NavKey::Select), Some("Return"));
        assert_eq!(map_linux_x11_key(NavKey::Back), Some("Escape"));
        assert_eq!(map_linux_x11_key(NavKey::PlayPause), Some("space"));
        assert_eq!(map_linux_x11_key(NavKey::Home), None);

        assert_eq!(map_macos_key_code(NavKey::Up), Some(126));
        assert_eq!(map_macos_key_code(NavKey::Down), Some(125));
        assert_eq!(map_macos_key_code(NavKey::Left), Some(123));
        assert_eq!(map_macos_key_code(NavKey::Right), Some(124));
        assert_eq!(map_macos_key_code(NavKey::Select), Some(36));
        assert_eq!(map_macos_key_code(NavKey::Back), Some(53));
        assert_eq!(map_macos_key_code(NavKey::PlayPause), Some(49));
        assert_eq!(map_macos_key_code(NavKey::Home), None);
    }

    #[test]
    fn maps_mouse_buttons_and_scroll_directions_for_linux_and_macos() {
        assert_eq!(map_linux_x11_mouse_button(MouseButton::Left), 1);
        assert_eq!(map_linux_x11_mouse_button(MouseButton::Right), 3);

        assert_eq!(map_linux_x11_scroll(0), None);
        assert_eq!(map_linux_x11_scroll(4), Some((5, 4))); // down -> X11 button 5
        assert_eq!(map_linux_x11_scroll(-3), Some((4, 3))); // up -> X11 button 4
        assert_eq!(map_linux_x11_scroll(99), Some((5, 15))); // clamped to 15
        assert_eq!(map_linux_x11_scroll(-99), Some((4, 15))); // clamped to 15

        assert_eq!(map_macos_mouse_events(MouseButton::Left), (1, 2, 0));
        assert_eq!(map_macos_mouse_events(MouseButton::Right), (3, 4, 1));

        assert_eq!(map_macos_scroll_wheel_lines(0), 0);
        assert_eq!(map_macos_scroll_wheel_lines(5), -5);
        assert_eq!(map_macos_scroll_wheel_lines(-5), 5);
        assert_eq!(map_macos_scroll_wheel_lines(100), -15);
        assert_eq!(map_macos_scroll_wheel_lines(-100), 15);
    }
}
