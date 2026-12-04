use crate::remote::protocol::NavKey;

/// Sends a synthetic OS-level keystroke to the currently focused streaming app window (FR-4.4).
///
/// Accepts ONLY the strictly typed `NavKey` enum — never arbitrary strings — eliminating
/// any possibility of command or key-sequence injection into `libxdo`, `xdotool`, or `osascript`.
pub fn send_os_keystroke(key: NavKey) {
    #[cfg(target_os = "linux")]
    {
        send_os_keystroke_linux(key);
    }

    #[cfg(target_os = "macos")]
    {
        send_os_keystroke_macos(key);
    }

    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
    {
        let _ = key;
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

#[cfg(target_os = "linux")]
fn send_os_keystroke_linux(key: NavKey) {
    use crate::launcher::chrome::sanitize_child_env;

    let Some(x11_key) = map_linux_x11_key(key) else {
        return;
    };

    if send_key_via_libxdo(x11_key) {
        return;
    }

    // Fallback to `xdotool` CLI if libxdo shared library is unavailable at runtime.
    let mut cmd = std::process::Command::new("xdotool");
    sanitize_child_env(&mut cmd);
    let _ = cmd.args(["key", "--clearmodifiers", x11_key]).status();
}

#[cfg(target_os = "linux")]
fn send_key_via_libxdo(x11_key: &str) -> bool {
    use std::ffi::{c_char, c_int, c_uint, c_ulong, c_void, CString};
    use std::ptr;

    type XdoNewFn = unsafe extern "C" fn(*const c_char) -> *mut c_void;
    type XdoSendKeyseqFn =
        unsafe extern "C" fn(*const c_void, c_ulong, *const c_char, c_uint) -> c_int;
    type XdoFreeFn = unsafe extern "C" fn(*mut c_void);

    const CURRENT_WINDOW: c_ulong = 0;

    let Ok(c_key) = CString::new(x11_key) else {
        return false;
    };

    unsafe {
        let mut handle = ptr::null_mut();
        for lib_name in [b"libxdo.so.3\0".as_slice(), b"libxdo.so\0".as_slice()] {
            handle = libc::dlopen(lib_name.as_ptr().cast::<c_char>(), libc::RTLD_LAZY);
            if !handle.is_null() {
                break;
            }
        }
        if handle.is_null() {
            return false;
        }

        let sym_new = libc::dlsym(handle, c"xdo_new".as_ptr());
        let sym_send = libc::dlsym(handle, c"xdo_send_keysequence_window".as_ptr());
        let sym_free = libc::dlsym(handle, c"xdo_free".as_ptr());

        if sym_new.is_null() || sym_send.is_null() || sym_free.is_null() {
            libc::dlclose(handle);
            return false;
        }

        let xdo_new: XdoNewFn = std::mem::transmute(sym_new);
        let xdo_send: XdoSendKeyseqFn = std::mem::transmute(sym_send);
        let xdo_free: XdoFreeFn = std::mem::transmute(sym_free);

        let xdo = xdo_new(ptr::null());
        if xdo.is_null() {
            libc::dlclose(handle);
            return false;
        }

        let rc = xdo_send(xdo, CURRENT_WINDOW, c_key.as_ptr(), 12_000);
        xdo_free(xdo);
        libc::dlclose(handle);
        rc == 0
    }
}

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

#[cfg(target_os = "macos")]
fn send_os_keystroke_macos(key: NavKey) {
    use crate::launcher::chrome::sanitize_child_env;

    let Some(code) = map_macos_key_code(key) else {
        return;
    };

    let script = format!("tell application \"System Events\" to key code {code}");
    let mut cmd = std::process::Command::new("/usr/bin/osascript");
    sanitize_child_env(&mut cmd);
    let _ = cmd.args(["-e", &script]).status();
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
}
