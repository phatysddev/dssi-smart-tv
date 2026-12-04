use std::ffi::CStr;
use std::fs;
use std::path::Path;

/// Removes stale Chromium `SingletonLock` / `SingletonSocket` / `SingletonCookie` entries
/// if the owning process is no longer alive on this host.
pub fn cleanup_stale_chrome_locks(profile_dir: &Path) {
    let lock_path = profile_dir.join("SingletonLock");
    if fs::symlink_metadata(&lock_path).is_err() {
        return;
    }

    let is_live_owner = match fs::read_link(&lock_path) {
        Ok(target) => {
            let target_str = target.to_string_lossy();
            is_singleton_lock_target_alive(&target_str, &current_hostname())
        }
        Err(_) => false,
    };

    if !is_live_owner {
        for name in ["SingletonLock", "SingletonSocket", "SingletonCookie"] {
            let _ = fs::remove_file(profile_dir.join(name));
        }
    }
}

fn is_singleton_lock_target_alive(target: &str, local_hostname: &str) -> bool {
    let Some((host, pid_str)) = target.rsplit_once('-') else {
        return false;
    };
    if !local_hostname.is_empty() && host != local_hostname {
        return false;
    }
    let Ok(pid) = pid_str.parse::<i32>() else {
        return false;
    };
    if pid <= 0 {
        return false;
    }

    unsafe {
        let rc = libc::kill(pid as libc::pid_t, 0);
        if rc == 0 {
            return true;
        }
        std::io::Error::last_os_error().raw_os_error() == Some(libc::EPERM)
    }
}

pub(crate) fn current_hostname() -> String {
    let mut buf = [0 as libc::c_char; 256];
    let rc = unsafe { libc::gethostname(buf.as_mut_ptr(), buf.len() - 1) };
    if rc != 0 {
        return String::new();
    }
    unsafe { CStr::from_ptr(buf.as_ptr()) }
        .to_string_lossy()
        .into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::env;
    use std::os::unix::fs::symlink;
    use std::path::PathBuf;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn make_temp_dir(prefix: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = env::temp_dir().join(format!("dssi_tv_lock_test_{prefix}_{nanos}"));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn cleanup_stale_chrome_locks_removes_dead_lock_and_preserves_live_lock() {
        // 1. Dead PID lock -> must be cleaned up along with SingletonSocket & SingletonCookie
        let dead_dir = make_temp_dir("dead_lock");
        let host = current_hostname();
        symlink(format!("{host}-99999999"), dead_dir.join("SingletonLock")).unwrap();
        symlink("socket-target", dead_dir.join("SingletonSocket")).unwrap();
        symlink("cookie-target", dead_dir.join("SingletonCookie")).unwrap();

        cleanup_stale_chrome_locks(&dead_dir);
        assert!(fs::symlink_metadata(dead_dir.join("SingletonLock")).is_err());
        assert!(fs::symlink_metadata(dead_dir.join("SingletonSocket")).is_err());
        assert!(fs::symlink_metadata(dead_dir.join("SingletonCookie")).is_err());
        let _ = fs::remove_dir_all(&dead_dir);

        // 2. Current live PID lock -> must be preserved
        let live_dir = make_temp_dir("live_lock");
        let self_pid = std::process::id();
        symlink(format!("{host}-{self_pid}"), live_dir.join("SingletonLock")).unwrap();

        cleanup_stale_chrome_locks(&live_dir);
        assert!(fs::symlink_metadata(live_dir.join("SingletonLock")).is_ok());
        let _ = fs::remove_dir_all(&live_dir);
    }
}
