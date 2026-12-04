use crate::error::{AppError, AppResult};
use std::env;
use std::net::{IpAddr, Ipv4Addr};
use std::path::{Path, PathBuf};
use std::time::Duration;

// ---------------------------------------------------------------------------
// Centralized Defaults & Security/Lifecycle Constants (No Magic Numbers)
// ---------------------------------------------------------------------------

pub const DEFAULT_REMOTE_ENABLED: bool = true;
pub const DEFAULT_REMOTE_BIND_ADDR: IpAddr = IpAddr::V4(Ipv4Addr::UNSPECIFIED);
pub const DEFAULT_REMOTE_PORT: u16 = 8765;
pub const DEFAULT_REMOTE_MAX_CLIENTS: usize = 4;
pub const MIN_REMOTE_MAX_CLIENTS: usize = 1;
pub const MAX_REMOTE_MAX_CLIENTS: usize = 32;

pub const DEFAULT_CURSOR_IDLE_MS: u64 = 3_000;
pub const MIN_CURSOR_IDLE_MS: u64 = 500;
pub const DEFAULT_NETFLIX_SPATIAL_NAV: bool = true;

/// Pairing token length (10 chars from 32-char unambiguous alphabet = 50 bits of entropy).
pub const REMOTE_TOKEN_LENGTH: usize = 10;

/// WebSocket hardening limits (DoS, brute-force, and command flood protection).
pub const WS_MAX_MESSAGE_BYTES: usize = 1_024;
pub const WS_MAX_FRAME_BYTES: usize = 1_024;
pub const WS_BROADCAST_CAPACITY: usize = 64;
pub const WS_AUTH_MAX_FAILURES: usize = 5;
pub const WS_AUTH_WINDOW: Duration = Duration::from_secs(60);
pub const WS_AUTH_TRACKED_IP_CAP: usize = 1_024;
pub const WS_CLIENT_MAX_COMMANDS_PER_WINDOW: usize = 20;
pub const WS_CLIENT_COMMAND_WINDOW: Duration = Duration::from_secs(1);
pub const WS_CLIENT_MAX_POINTER_EVENTS_PER_WINDOW: usize = 90;
pub const WS_CLIENT_POINTER_WINDOW: Duration = Duration::from_secs(1);

/// Remote trackpad / mouse protocol safety bounds.
pub const MOUSE_MOVE_DELTA_CLAMP: i16 = 250;
pub const MOUSE_SCROLL_DELTA_CLAMP: i16 = 15;

/// Audio & volume defaults/validation bounds.
pub const DEFAULT_VOLUME_FALLBACK: u8 = 70;
pub const VOLUME_DELTA_CLAMP: i32 = 25;
pub const MAX_SINK_ID_LEN: usize = 128;

/// Process lifecycle, Netflix loopback CDP attachment & window focus timing constants.
pub const CHROME_SIGTERM_TIMEOUT: Duration = Duration::from_millis(2_500);
pub const CHROME_SIGTERM_POLL_INTERVAL: Duration = Duration::from_millis(40);
pub const CHROME_SIGKILL_TIMEOUT: Duration = Duration::from_millis(500);
pub const CHROME_SIGKILL_POLL_INTERVAL: Duration = Duration::from_millis(25);
pub const NETFLIX_CDP_ATTACH_TIMEOUT: Duration = Duration::from_secs(12);
pub const NETFLIX_CDP_POLL_INTERVAL: Duration = Duration::from_millis(80);
pub const NETFLIX_CDP_IO_TIMEOUT: Duration = Duration::from_secs(3);
pub const WINDOW_FOCUS_RETRY_DELAY: Duration = Duration::from_millis(120);
pub const INHIBITOR_SIGTERM_TIMEOUT: Duration = Duration::from_millis(800);
pub const INHIBITOR_POLL_INTERVAL: Duration = Duration::from_millis(30);

/// Prefix for backend-only runtime environment variables (stripped from child processes).
pub const ENV_PREFIX: &str = "DSSI_";

pub const ENV_REMOTE_ENABLED: &str = "DSSI_REMOTE_ENABLED";
pub const ENV_REMOTE_BIND_ADDR: &str = "DSSI_REMOTE_BIND_ADDR";
pub const ENV_REMOTE_PORT: &str = "DSSI_REMOTE_PORT";
pub const ENV_REMOTE_MAX_CLIENTS: &str = "DSSI_REMOTE_MAX_CLIENTS";
pub const ENV_CHROME_BIN: &str = "DSSI_CHROME_BIN";
pub const ENV_CHROME_PROFILE_DIR: &str = "DSSI_CHROME_PROFILE_DIR";
pub const ENV_CURSOR_IDLE_MS: &str = "DSSI_CURSOR_IDLE_MS";
pub const ENV_NETFLIX_SPATIAL_NAV: &str = "DSSI_NETFLIX_SPATIAL_NAV";

/// Validated runtime configuration loaded from `DSSI_*` environment variables.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppConfig {
    pub remote_enabled: bool,
    pub remote_bind_addr: IpAddr,
    pub remote_port: u16,
    pub remote_max_clients: usize,
    pub chrome_bin: Option<PathBuf>,
    pub chrome_profile_dir: Option<PathBuf>,
    pub cursor_idle_ms: u64,
    pub netflix_spatial_nav: bool,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            remote_enabled: DEFAULT_REMOTE_ENABLED,
            remote_bind_addr: DEFAULT_REMOTE_BIND_ADDR,
            remote_port: DEFAULT_REMOTE_PORT,
            remote_max_clients: DEFAULT_REMOTE_MAX_CLIENTS,
            chrome_bin: None,
            chrome_profile_dir: None,
            cursor_idle_ms: DEFAULT_CURSOR_IDLE_MS,
            netflix_spatial_nav: DEFAULT_NETFLIX_SPATIAL_NAV,
        }
    }
}

impl AppConfig {
    /// Loads configuration from process environment variables.
    /// Invalid optional values log a warning and safely fall back to defaults
    /// so the TV launcher remains bootable.
    pub fn load_from_env() -> Self {
        Self::load_with_fallback(|key| env::var(key).ok())
    }

    /// Parses and validates configuration leniently (per-field fallback on error).
    pub fn load_with_fallback<F>(lookup: F) -> Self
    where
        F: Fn(&str) -> Option<String>,
    {
        let mut cfg = Self::default();

        if let Some(raw) = non_empty(&lookup, ENV_REMOTE_ENABLED) {
            match parse_bool(&raw) {
                Some(v) => cfg.remote_enabled = v,
                None => eprintln!(
                    "[config] Warning: invalid {ENV_REMOTE_ENABLED}='{raw}'; using default ({})",
                    cfg.remote_enabled
                ),
            }
        }

        if let Some(raw) = non_empty(&lookup, ENV_REMOTE_BIND_ADDR) {
            match raw.parse::<IpAddr>() {
                Ok(addr) => cfg.remote_bind_addr = addr,
                Err(_) => eprintln!(
                    "[config] Warning: invalid {ENV_REMOTE_BIND_ADDR}='{raw}'; using default ({})",
                    cfg.remote_bind_addr
                ),
            }
        }

        if let Some(raw) = non_empty(&lookup, ENV_REMOTE_PORT) {
            match raw.parse::<u16>() {
                Ok(port) => cfg.remote_port = port,
                Err(_) => eprintln!(
                    "[config] Warning: invalid {ENV_REMOTE_PORT}='{raw}'; using default ({})",
                    cfg.remote_port
                ),
            }
        }

        if let Some(raw) = non_empty(&lookup, ENV_REMOTE_MAX_CLIENTS) {
            match parse_max_clients(&raw) {
                Ok(max) => cfg.remote_max_clients = max,
                Err(_) => eprintln!(
                    "[config] Warning: invalid {ENV_REMOTE_MAX_CLIENTS}='{raw}'; using default ({})",
                    cfg.remote_max_clients
                ),
            }
        }

        if let Some(raw) = non_empty(&lookup, ENV_CHROME_BIN) {
            let path = PathBuf::from(&raw);
            match validate_executable_file(&path) {
                Ok(valid) => cfg.chrome_bin = Some(valid),
                Err(_) => eprintln!(
                    "[config] Warning: {ENV_CHROME_BIN} does not point to an executable file; falling back to auto-detection."
                ),
            }
        }

        if let Some(raw) = non_empty(&lookup, ENV_CHROME_PROFILE_DIR) {
            let path = PathBuf::from(&raw);
            if path.as_os_str().is_empty() || raw.contains('\0') {
                eprintln!(
                    "[config] Warning: invalid {ENV_CHROME_PROFILE_DIR}; falling back to default profile path."
                );
            } else {
                cfg.chrome_profile_dir = Some(path);
            }
        }

        if let Some(raw) = non_empty(&lookup, ENV_CURSOR_IDLE_MS) {
            match parse_cursor_idle_ms(&raw) {
                Ok(ms) => cfg.cursor_idle_ms = ms,
                Err(_) => eprintln!(
                    "[config] Warning: invalid {ENV_CURSOR_IDLE_MS}='{raw}'; using default ({})",
                    cfg.cursor_idle_ms
                ),
            }
        }

        if let Some(raw) = non_empty(&lookup, ENV_NETFLIX_SPATIAL_NAV) {
            match parse_bool(&raw) {
                Some(v) => cfg.netflix_spatial_nav = v,
                None => eprintln!(
                    "[config] Warning: invalid {ENV_NETFLIX_SPATIAL_NAV}='{raw}'; using default ({})",
                    cfg.netflix_spatial_nav
                ),
            }
        }

        cfg
    }

    /// Strict parser that returns `Err(AppError::Config(_))` on any invalid `DSSI_*` setting.
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn try_from_lookup<F>(lookup: F) -> AppResult<Self>
    where
        F: Fn(&str) -> Option<String>,
    {
        let mut cfg = Self::default();

        if let Some(raw) = non_empty(&lookup, ENV_REMOTE_ENABLED) {
            cfg.remote_enabled = parse_bool(&raw).ok_or_else(|| {
                AppError::Config(format!("ค่าคอนฟิก {ENV_REMOTE_ENABLED} ไม่ถูกต้อง"))
            })?;
        }

        if let Some(raw) = non_empty(&lookup, ENV_REMOTE_BIND_ADDR) {
            cfg.remote_bind_addr = raw.parse::<IpAddr>().map_err(|_| {
                AppError::Config(format!("ค่าคอนฟิก {ENV_REMOTE_BIND_ADDR} ไม่ถูกต้อง"))
            })?;
        }

        if let Some(raw) = non_empty(&lookup, ENV_REMOTE_PORT) {
            cfg.remote_port = raw.parse::<u16>().map_err(|_| {
                AppError::Config(format!("ค่าคอนฟิก {ENV_REMOTE_PORT} ไม่ถูกต้อง"))
            })?;
        }

        if let Some(raw) = non_empty(&lookup, ENV_REMOTE_MAX_CLIENTS) {
            cfg.remote_max_clients = parse_max_clients(&raw)?;
        }

        if let Some(raw) = non_empty(&lookup, ENV_CHROME_BIN) {
            cfg.chrome_bin = Some(validate_executable_file(Path::new(&raw))?);
        }

        if let Some(raw) = non_empty(&lookup, ENV_CHROME_PROFILE_DIR) {
            if raw.contains('\0') {
                return Err(AppError::Config(format!(
                    "ค่าคอนฟิก {ENV_CHROME_PROFILE_DIR} ไม่ถูกต้อง"
                )));
            }
            cfg.chrome_profile_dir = Some(PathBuf::from(raw));
        }

        if let Some(raw) = non_empty(&lookup, ENV_CURSOR_IDLE_MS) {
            cfg.cursor_idle_ms = parse_cursor_idle_ms(&raw)?;
        }

        if let Some(raw) = non_empty(&lookup, ENV_NETFLIX_SPATIAL_NAV) {
            cfg.netflix_spatial_nav = parse_bool(&raw).ok_or_else(|| {
                AppError::Config(format!("ค่าคอนฟิก {ENV_NETFLIX_SPATIAL_NAV} ไม่ถูกต้อง"))
            })?;
        }

        Ok(cfg)
    }
}

/// Validates that `path` points to an existing regular file with executable permission.
pub fn validate_executable_file(path: &Path) -> AppResult<PathBuf> {
    if !path.is_file() {
        return Err(AppError::Config(
            "ไม่พบไฟล์โปรแกรม Google Chrome ตามเส้นทางที่กำหนด".to_string(),
        ));
    }

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let meta = std::fs::metadata(path).map_err(|_| {
            AppError::Config("ไม่สามารถตรวจสอบสิทธิ์ไฟล์ Google Chrome ได้".to_string())
        })?;
        if meta.permissions().mode() & 0o111 == 0 {
            return Err(AppError::Config(
                "ไฟล์ Google Chrome ที่กำหนดไม่มีสิทธิ์ในการรัน (executable)".to_string(),
            ));
        }
    }

    Ok(path.to_path_buf())
}

fn non_empty<F>(lookup: &F, key: &str) -> Option<String>
where
    F: Fn(&str) -> Option<String>,
{
    lookup(key)
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
}

fn parse_bool(raw: &str) -> Option<bool> {
    match raw.to_ascii_lowercase().as_str() {
        "true" | "1" | "yes" | "on" => Some(true),
        "false" | "0" | "no" | "off" => Some(false),
        _ => None,
    }
}

fn parse_max_clients(raw: &str) -> AppResult<usize> {
    let val = raw.parse::<usize>().map_err(|_| {
        AppError::Config(format!("ค่าคอนฟิก {ENV_REMOTE_MAX_CLIENTS} ไม่ถูกต้อง"))
    })?;
    if !(MIN_REMOTE_MAX_CLIENTS..=MAX_REMOTE_MAX_CLIENTS).contains(&val) {
        return Err(AppError::Config(format!(
            "ค่าคอนฟิก {ENV_REMOTE_MAX_CLIENTS} ต้องอยู่ระหว่าง {MIN_REMOTE_MAX_CLIENTS}-{MAX_REMOTE_MAX_CLIENTS}"
        )));
    }
    Ok(val)
}

fn parse_cursor_idle_ms(raw: &str) -> AppResult<u64> {
    let val = raw.parse::<u64>().map_err(|_| {
        AppError::Config(format!("ค่าคอนฟิก {ENV_CURSOR_IDLE_MS} ไม่ถูกต้อง"))
    })?;
    if val < MIN_CURSOR_IDLE_MS {
        return Err(AppError::Config(format!(
            "ค่าคอนฟิก {ENV_CURSOR_IDLE_MS} ต้องไม่น้อยกว่า {MIN_CURSOR_IDLE_MS} ms"
        )));
    }
    Ok(val)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;
    use std::fs;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn lookup_from<'a>(map: &'a HashMap<&'a str, &'a str>) -> impl Fn(&str) -> Option<String> + 'a {
        move |k| map.get(k).map(|v| (*v).to_string())
    }

    #[test]
    fn loads_safe_defaults_when_env_is_empty() {
        let map = HashMap::new();
        let cfg = AppConfig::try_from_lookup(lookup_from(&map)).unwrap();
        assert!(cfg.remote_enabled);
        assert_eq!(cfg.remote_bind_addr, IpAddr::V4(Ipv4Addr::UNSPECIFIED));
        assert_eq!(cfg.remote_port, 8765);
        assert_eq!(cfg.remote_max_clients, 4);
        assert_eq!(cfg.chrome_bin, None);
        assert_eq!(cfg.chrome_profile_dir, None);
        assert_eq!(cfg.cursor_idle_ms, 3000);
        assert!(cfg.netflix_spatial_nav);
    }

    #[test]
    fn parses_valid_dssi_environment_overrides() {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let fake_bin = env::temp_dir().join(format!("dssi_cfg_test_chrome_{nanos}"));
        fs::write(&fake_bin, b"#!/bin/sh\n").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&fake_bin, fs::Permissions::from_mode(0o755)).unwrap();
        }

        let fake_bin_str = fake_bin.to_string_lossy().into_owned();
        let mut map = HashMap::new();
        map.insert("DSSI_REMOTE_ENABLED", "false");
        map.insert("DSSI_REMOTE_BIND_ADDR", "127.0.0.1");
        map.insert("DSSI_REMOTE_PORT", "9100");
        map.insert("DSSI_REMOTE_MAX_CLIENTS", "8");
        map.insert("DSSI_CHROME_BIN", fake_bin_str.as_str());
        map.insert("DSSI_CHROME_PROFILE_DIR", "/tmp/dssi-profile-test");
        map.insert("DSSI_CURSOR_IDLE_MS", "5000");
        map.insert("DSSI_NETFLIX_SPATIAL_NAV", "false");

        let cfg = AppConfig::try_from_lookup(lookup_from(&map)).unwrap();
        assert!(!cfg.remote_enabled);
        assert_eq!(cfg.remote_bind_addr, IpAddr::V4(Ipv4Addr::LOCALHOST));
        assert_eq!(cfg.remote_port, 9100);
        assert_eq!(cfg.remote_max_clients, 8);
        assert_eq!(cfg.chrome_bin.as_deref(), Some(fake_bin.as_path()));
        assert_eq!(
            cfg.chrome_profile_dir.as_deref(),
            Some(Path::new("/tmp/dssi-profile-test"))
        );
        assert_eq!(cfg.cursor_idle_ms, 5000);
        assert!(!cfg.netflix_spatial_nav);

        let _ = fs::remove_file(&fake_bin);
    }

    #[test]
    fn rejects_non_executable_chrome_bin_and_out_of_range_values() {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let non_exec = env::temp_dir().join(format!("dssi_cfg_non_exec_{nanos}"));
        fs::write(&non_exec, b"not executable").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&non_exec, fs::Permissions::from_mode(0o644)).unwrap();
        }
        let non_exec_str = non_exec.to_string_lossy().into_owned();

        let mut map = HashMap::new();
        map.insert("DSSI_CHROME_BIN", non_exec_str.as_str());
        assert!(AppConfig::try_from_lookup(lookup_from(&map)).is_err());
        let _ = fs::remove_file(&non_exec);

        let mut bad_clients = HashMap::new();
        bad_clients.insert("DSSI_REMOTE_MAX_CLIENTS", "0");
        assert!(AppConfig::try_from_lookup(lookup_from(&bad_clients)).is_err());

        let mut too_many_clients = HashMap::new();
        too_many_clients.insert("DSSI_REMOTE_MAX_CLIENTS", "999");
        assert!(AppConfig::try_from_lookup(lookup_from(&too_many_clients)).is_err());

        let mut bad_addr = HashMap::new();
        bad_addr.insert("DSSI_REMOTE_BIND_ADDR", "not-an-ip");
        assert!(AppConfig::try_from_lookup(lookup_from(&bad_addr)).is_err());
    }

    #[test]
    fn lenient_loader_falls_back_to_safe_defaults_on_invalid_values() {
        let mut map = HashMap::new();
        map.insert("DSSI_REMOTE_ENABLED", "maybe");
        map.insert("DSSI_REMOTE_BIND_ADDR", "bad-ip");
        map.insert("DSSI_REMOTE_PORT", "99999");
        map.insert("DSSI_REMOTE_MAX_CLIENTS", "0");
        map.insert("DSSI_CHROME_BIN", "/nonexistent/chrome/binary");
        map.insert("DSSI_CURSOR_IDLE_MS", "50");
        map.insert("DSSI_NETFLIX_SPATIAL_NAV", "invalid-bool");

        let cfg = AppConfig::load_with_fallback(lookup_from(&map));
        assert_eq!(cfg, AppConfig::default());
    }
}
