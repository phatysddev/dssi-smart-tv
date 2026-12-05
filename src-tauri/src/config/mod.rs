use crate::error::{AppError, AppResult};
use std::env;
use std::net::{IpAddr, Ipv4Addr};
use std::path::{Path, PathBuf};
use std::time::Duration;

// ---------------------------------------------------------------------------
// Centralized Defaults & Security/Lifecycle Constants (No Magic Numbers)
// ---------------------------------------------------------------------------

/// Public tunnel mode for exposing the Mobile Web Remote beyond the local LAN.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RemoteTunnelMode {
    Auto,
    Cloudflare,
    Tailscale,
    Off,
}

pub const DEFAULT_REMOTE_ENABLED: bool = true;
pub const DEFAULT_REMOTE_BIND_ADDR: IpAddr = IpAddr::V4(Ipv4Addr::UNSPECIFIED);
pub const DEFAULT_REMOTE_PORT: u16 = 8765;
pub const DEFAULT_REMOTE_MAX_CLIENTS: usize = 4;
pub const MIN_REMOTE_MAX_CLIENTS: usize = 1;
pub const MAX_REMOTE_MAX_CLIENTS: usize = 32;
pub const DEFAULT_REMOTE_TUNNEL: RemoteTunnelMode = RemoteTunnelMode::Auto;

pub const TUNNEL_SIGTERM_TIMEOUT: Duration = Duration::from_millis(1_500);
pub const TUNNEL_SIGTERM_POLL_INTERVAL: Duration = Duration::from_millis(40);
pub const TUNNEL_SIGKILL_TIMEOUT: Duration = Duration::from_millis(500);
pub const TUNNEL_SIGKILL_POLL_INTERVAL: Duration = Duration::from_millis(25);
pub const TUNNEL_STARTUP_TIMEOUT: Duration = Duration::from_secs(18);

pub const DEFAULT_CURSOR_IDLE_MS: u64 = 3_000;
pub const MIN_CURSOR_IDLE_MS: u64 = 500;
pub const DEFAULT_NETFLIX_SPATIAL_NAV: bool = true;

/// DSSI Music Jukebox defaults & lifecycle timing constants.
pub const DEFAULT_MUSIC_PORT: u16 = 27_420;
pub const DEFAULT_MUSIC_AUTO_START: bool = true;
pub const DEFAULT_MUSIC_MPV_SOCKET: &str = "/tmp/mpv-jukebox.sock";
pub const MUSIC_HEALTH_CONNECT_TIMEOUT: Duration = Duration::from_millis(600);
pub const MUSIC_HEALTH_IO_TIMEOUT: Duration = Duration::from_millis(800);
pub const MUSIC_STARTUP_TIMEOUT: Duration = Duration::from_secs(15);
pub const MUSIC_STARTUP_POLL_INTERVAL: Duration = Duration::from_millis(200);
pub const MUSIC_SIGTERM_TIMEOUT: Duration = Duration::from_millis(2_500);
pub const MUSIC_SIGTERM_POLL_INTERVAL: Duration = Duration::from_millis(40);
pub const MUSIC_SIGKILL_TIMEOUT: Duration = Duration::from_millis(500);
pub const MUSIC_SIGKILL_POLL_INTERVAL: Duration = Duration::from_millis(25);
pub const MPV_IPC_IO_TIMEOUT: Duration = Duration::from_millis(400);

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

/// OSD HUD Overlay & System Settings (Wi-Fi / Bluetooth / Remote Text Input) constants.
pub const OSD_HUD_DISPLAY_DURATION: Duration = Duration::from_millis(1_800);
pub const OSD_HUD_FADE_GRACE: Duration = Duration::from_millis(320);
pub const MAX_WIFI_SSID_LEN: usize = 64;
pub const MAX_WIFI_PASSWORD_LEN: usize = 128;
pub const MAX_REMOTE_TEXT_INPUT_LEN: usize = 128;
pub const BLUETOOTH_SCAN_TIMEOUT_SECS: u8 = 6;

/// Process lifecycle, Netflix loopback CDP attachment & window focus timing constants.
pub const CHROME_SIGTERM_TIMEOUT: Duration = Duration::from_millis(2_500);
pub const CHROME_SIGTERM_POLL_INTERVAL: Duration = Duration::from_millis(40);
pub const CHROME_SIGKILL_TIMEOUT: Duration = Duration::from_millis(500);
pub const CHROME_SIGKILL_POLL_INTERVAL: Duration = Duration::from_millis(25);
pub const NETFLIX_CDP_ATTACH_TIMEOUT: Duration = Duration::from_secs(12);
pub const NETFLIX_CDP_POLL_INTERVAL: Duration = Duration::from_millis(80);
pub const NETFLIX_CDP_IO_TIMEOUT: Duration = Duration::from_secs(3);
pub const WINDOW_FOCUS_RETRY_DELAY: Duration = Duration::from_millis(120);
#[cfg_attr(target_os = "linux", allow(dead_code))]
pub const WINDOW_HIDE_AFTER_LAUNCH_DELAY: Duration = Duration::from_millis(400);
pub const INHIBITOR_SIGTERM_TIMEOUT: Duration = Duration::from_millis(800);
pub const INHIBITOR_POLL_INTERVAL: Duration = Duration::from_millis(30);

/// Prefix for backend-only runtime environment variables (stripped from child processes).
pub const ENV_PREFIX: &str = "DSSI_";

pub const ENV_REMOTE_ENABLED: &str = "DSSI_REMOTE_ENABLED";
pub const ENV_REMOTE_BIND_ADDR: &str = "DSSI_REMOTE_BIND_ADDR";
pub const ENV_REMOTE_PORT: &str = "DSSI_REMOTE_PORT";
pub const ENV_REMOTE_MAX_CLIENTS: &str = "DSSI_REMOTE_MAX_CLIENTS";
pub const ENV_REMOTE_TUNNEL: &str = "DSSI_REMOTE_TUNNEL";
pub const ENV_REMOTE_PUBLIC_URL: &str = "DSSI_REMOTE_PUBLIC_URL";
pub const ENV_CHROME_BIN: &str = "DSSI_CHROME_BIN";
pub const ENV_CHROME_PROFILE_DIR: &str = "DSSI_CHROME_PROFILE_DIR";
pub const ENV_BRAVE_BIN: &str = "DSSI_BRAVE_BIN";
pub const ENV_BRAVE_PROFILE_DIR: &str = "DSSI_BRAVE_PROFILE_DIR";
pub const ENV_CURSOR_IDLE_MS: &str = "DSSI_CURSOR_IDLE_MS";
pub const ENV_NETFLIX_SPATIAL_NAV: &str = "DSSI_NETFLIX_SPATIAL_NAV";
pub const ENV_MUSIC_URL: &str = "DSSI_MUSIC_URL";
pub const ENV_MUSIC_DIR: &str = "DSSI_MUSIC_DIR";
pub const ENV_MUSIC_PORT: &str = "DSSI_MUSIC_PORT";
pub const ENV_MUSIC_AUTO_START: &str = "DSSI_MUSIC_AUTO_START";
pub const ENV_GAMES_DIR: &str = "DSSI_GAMES_DIR";

// DSSI Game Hub (phone-as-gamepad) limits
/// Maximum simultaneous players per game session (P1..Pn).
pub const MAX_GAME_PLAYERS: u8 = 2;
/// Default folder names probed (relative to CWD) when `DSSI_GAMES_DIR` is unset.
pub const DEFAULT_GAMES_DIR_CANDIDATES: [&str; 2] = ["games", "../games"];
/// Maximum number of game manifests scanned from the games directory.
pub const MAX_GAMES_SCANNED: usize = 64;
/// Maximum size of a single `manifest.json` file.
pub const MAX_GAME_MANIFEST_BYTES: u64 = 16 * 1024;
/// Maximum size of a single game asset served to the Game Host iframe.
pub const MAX_GAME_ASSET_BYTES: u64 = 64 * 1024 * 1024;
/// Maximum length of a game id (`[a-z0-9-_]`).
pub const MAX_GAME_ID_LEN: usize = 32;
/// Maximum length of game display strings (name/description).
pub const MAX_GAME_TEXT_LEN: usize = 160;
/// Gamepad button events (press + release) allowed per second per pad.
pub const GAME_PAD_MAX_BUTTON_EVENTS_PER_SEC: usize = 60;
/// Gamepad analog axis events allowed per second per pad.
pub const GAME_PAD_MAX_AXIS_EVENTS_PER_SEC: usize = 90;
/// Maximum vibration duration requested by a game (ms).
pub const GAME_PAD_MAX_VIBRATE_MS: u16 = 600;
/// Maximum number of steps in a single vibration pattern.
pub const MAX_VIBRATE_PATTERN_STEPS: usize = 8;
/// Maximum length of a per-button label on the phone gamepad.
pub const MAX_PAD_LABEL_LEN: usize = 12;
/// Maximum length of the live HUD status text on the phone gamepad.
pub const MAX_PAD_HUD_TEXT_LEN: usize = 40;
/// Maximum serialized byte size of per-game persistent save data.
pub const MAX_GAME_SAVE_BYTES: usize = 64 * 1024;
/// Maximum top-level key count in per-game persistent save data.
pub const MAX_GAME_SAVE_KEYS: usize = 128;
/// Maximum file size for a game cover image embedded as a data URI (2 MB).
pub const MAX_GAME_COVER_BYTES: u64 = 2 * 1024 * 1024;
/// Maximum length of a game's genre tag.
pub const MAX_GAME_GENRE_LEN: usize = 32;

/// Validated runtime configuration loaded from `DSSI_*` environment variables.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppConfig {
    pub remote_enabled: bool,
    pub remote_bind_addr: IpAddr,
    pub remote_port: u16,
    pub remote_max_clients: usize,
    pub remote_tunnel: RemoteTunnelMode,
    pub remote_public_url: Option<String>,
    pub chrome_bin: Option<PathBuf>,
    pub chrome_profile_dir: Option<PathBuf>,
    pub brave_bin: Option<PathBuf>,
    pub brave_profile_dir: Option<PathBuf>,
    pub cursor_idle_ms: u64,
    pub netflix_spatial_nav: bool,
    pub music_url: Option<String>,
    pub music_dir: Option<PathBuf>,
    pub music_port: u16,
    pub music_auto_start: bool,
    pub games_dir: Option<PathBuf>,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            remote_enabled: DEFAULT_REMOTE_ENABLED,
            remote_bind_addr: DEFAULT_REMOTE_BIND_ADDR,
            remote_port: DEFAULT_REMOTE_PORT,
            remote_max_clients: DEFAULT_REMOTE_MAX_CLIENTS,
            remote_tunnel: DEFAULT_REMOTE_TUNNEL,
            remote_public_url: None,
            chrome_bin: None,
            chrome_profile_dir: None,
            brave_bin: None,
            brave_profile_dir: None,
            cursor_idle_ms: DEFAULT_CURSOR_IDLE_MS,
            netflix_spatial_nav: DEFAULT_NETFLIX_SPATIAL_NAV,
            music_url: None,
            music_dir: None,
            music_port: DEFAULT_MUSIC_PORT,
            music_auto_start: DEFAULT_MUSIC_AUTO_START,
            games_dir: None,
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

        if let Some(raw) = non_empty(&lookup, ENV_REMOTE_TUNNEL) {
            match parse_remote_tunnel_mode(&raw) {
                Some(mode) => cfg.remote_tunnel = mode,
                None => eprintln!(
                    "[config] Warning: invalid {ENV_REMOTE_TUNNEL}='{raw}'; using default ({:?})",
                    cfg.remote_tunnel
                ),
            }
        }

        if let Some(raw) = non_empty(&lookup, ENV_REMOTE_PUBLIC_URL) {
            match validate_remote_public_url(&raw) {
                Ok(valid) => cfg.remote_public_url = Some(valid),
                Err(_) => eprintln!(
                    "[config] Warning: invalid {ENV_REMOTE_PUBLIC_URL}; ignoring and falling back to tunnel/LAN."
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

        if let Some(raw) = non_empty(&lookup, ENV_BRAVE_BIN) {
            let path = PathBuf::from(&raw);
            match validate_executable_file(&path) {
                Ok(valid) => cfg.brave_bin = Some(valid),
                Err(_) => eprintln!(
                    "[config] Warning: {ENV_BRAVE_BIN} does not point to an executable file; falling back to auto-detection."
                ),
            }
        }

        if let Some(raw) = non_empty(&lookup, ENV_BRAVE_PROFILE_DIR) {
            let path = PathBuf::from(&raw);
            if path.as_os_str().is_empty() || raw.contains('\0') {
                eprintln!(
                    "[config] Warning: invalid {ENV_BRAVE_PROFILE_DIR}; falling back to default profile path."
                );
            } else {
                cfg.brave_profile_dir = Some(path);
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

        if let Some(raw) = non_empty(&lookup, ENV_MUSIC_URL) {
            match validate_music_url(&raw) {
                Ok(valid) => cfg.music_url = Some(valid),
                Err(_) => eprintln!(
                    "[config] Warning: invalid {ENV_MUSIC_URL}; ignoring and falling back to local LAN discovery."
                ),
            }
        }

        if let Some(raw) = non_empty(&lookup, ENV_MUSIC_DIR) {
            let path = PathBuf::from(&raw);
            if path.as_os_str().is_empty() || raw.contains('\0') {
                eprintln!(
                    "[config] Warning: invalid {ENV_MUSIC_DIR}; falling back to auto-discovery."
                );
            } else {
                cfg.music_dir = Some(path);
            }
        }

        if let Some(raw) = non_empty(&lookup, ENV_MUSIC_PORT) {
            match parse_music_port(&raw) {
                Ok(port) => cfg.music_port = port,
                Err(_) => eprintln!(
                    "[config] Warning: invalid {ENV_MUSIC_PORT}='{raw}'; using default ({})",
                    cfg.music_port
                ),
            }
        }

        if let Some(raw) = non_empty(&lookup, ENV_MUSIC_AUTO_START) {
            match parse_bool(&raw) {
                Some(v) => cfg.music_auto_start = v,
                None => eprintln!(
                    "[config] Warning: invalid {ENV_MUSIC_AUTO_START}='{raw}'; using default ({})",
                    cfg.music_auto_start
                ),
            }
        }

        if let Some(raw) = non_empty(&lookup, ENV_GAMES_DIR) {
            let path = PathBuf::from(&raw);
            if path.is_dir() {
                cfg.games_dir = Some(path);
            } else {
                eprintln!("[config] Warning: {ENV_GAMES_DIR} is not a directory; using default games folder");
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

        if let Some(raw) = non_empty(&lookup, ENV_REMOTE_TUNNEL) {
            cfg.remote_tunnel = parse_remote_tunnel_mode(&raw).ok_or_else(|| {
                AppError::Config(format!("ค่าคอนฟิก {ENV_REMOTE_TUNNEL} ไม่ถูกต้อง"))
            })?;
        }

        if let Some(raw) = non_empty(&lookup, ENV_REMOTE_PUBLIC_URL) {
            cfg.remote_public_url = Some(validate_remote_public_url(&raw)?);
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

        if let Some(raw) = non_empty(&lookup, ENV_BRAVE_BIN) {
            cfg.brave_bin = Some(validate_executable_file(Path::new(&raw))?);
        }

        if let Some(raw) = non_empty(&lookup, ENV_BRAVE_PROFILE_DIR) {
            if raw.contains('\0') {
                return Err(AppError::Config(format!(
                    "ค่าคอนฟิก {ENV_BRAVE_PROFILE_DIR} ไม่ถูกต้อง"
                )));
            }
            cfg.brave_profile_dir = Some(PathBuf::from(raw));
        }

        if let Some(raw) = non_empty(&lookup, ENV_CURSOR_IDLE_MS) {
            cfg.cursor_idle_ms = parse_cursor_idle_ms(&raw)?;
        }

        if let Some(raw) = non_empty(&lookup, ENV_NETFLIX_SPATIAL_NAV) {
            cfg.netflix_spatial_nav = parse_bool(&raw).ok_or_else(|| {
                AppError::Config(format!("ค่าคอนฟิก {ENV_NETFLIX_SPATIAL_NAV} ไม่ถูกต้อง"))
            })?;
        }

        if let Some(raw) = non_empty(&lookup, ENV_MUSIC_URL) {
            cfg.music_url = Some(validate_music_url(&raw)?);
        }

        if let Some(raw) = non_empty(&lookup, ENV_MUSIC_DIR) {
            if raw.contains('\0') {
                return Err(AppError::Config(format!(
                    "ค่าคอนฟิก {ENV_MUSIC_DIR} ไม่ถูกต้อง"
                )));
            }
            cfg.music_dir = Some(PathBuf::from(raw));
        }

        if let Some(raw) = non_empty(&lookup, ENV_MUSIC_PORT) {
            cfg.music_port = parse_music_port(&raw)?;
        }

        if let Some(raw) = non_empty(&lookup, ENV_MUSIC_AUTO_START) {
            cfg.music_auto_start = parse_bool(&raw).ok_or_else(|| {
                AppError::Config(format!("ค่าคอนฟิก {ENV_MUSIC_AUTO_START} ไม่ถูกต้อง"))
            })?;
        }

        Ok(cfg)
    }
}

/// Validates that `path` points to an existing regular file with executable permission.
pub fn validate_executable_file(path: &Path) -> AppResult<PathBuf> {
    if !path.is_file() {
        return Err(AppError::Config(
            "ไม่พบไฟล์โปรแกรมตามเส้นทางที่กำหนด".to_string(),
        ));
    }

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let meta = std::fs::metadata(path).map_err(|_| {
            AppError::Config("ไม่สามารถตรวจสอบสิทธิ์ไฟล์โปรแกรมได้".to_string())
        })?;
        if meta.permissions().mode() & 0o111 == 0 {
            return Err(AppError::Config(
                "ไฟล์โปรแกรมที่กำหนดไม่มีสิทธิ์ในการรัน (executable)".to_string(),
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

pub fn parse_remote_tunnel_mode(raw: &str) -> Option<RemoteTunnelMode> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "auto" => Some(RemoteTunnelMode::Auto),
        "cloudflare" | "cf" => Some(RemoteTunnelMode::Cloudflare),
        "tailscale" | "ts" => Some(RemoteTunnelMode::Tailscale),
        "off" | "none" | "false" | "0" => Some(RemoteTunnelMode::Off),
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

fn parse_music_port(raw: &str) -> AppResult<u16> {
    let port = raw.parse::<u16>().map_err(|_| {
        AppError::Config(format!("ค่าคอนฟิก {ENV_MUSIC_PORT} ไม่ถูกต้อง"))
    })?;
    if port == 0 {
        return Err(AppError::Config(format!(
            "ค่าคอนฟิก {ENV_MUSIC_PORT} ต้องอยู่ระหว่าง 1-65535"
        )));
    }
    Ok(port)
}

/// Validates an explicit `DSSI_MUSIC_URL` override.
///
/// Strictly allows ONLY `http://` or `https://` URLs with a valid authority/host
/// and rejects dangerous schemes (`file://`, `javascript:`, `data:`, `chrome://`, etc.),
/// whitespace, control characters, or userinfo (`@`) injection.
pub fn validate_music_url(raw: &str) -> AppResult<String> {
    validate_http_origin_url(raw, ENV_MUSIC_URL)
}

/// Validates an explicit `DSSI_REMOTE_PUBLIC_URL` override using the same strict HTTP(S) checks.
pub fn validate_remote_public_url(raw: &str) -> AppResult<String> {
    validate_http_origin_url(raw, ENV_REMOTE_PUBLIC_URL)
}

fn validate_http_origin_url(raw: &str, env_name: &str) -> AppResult<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || trimmed
            .chars()
            .any(|c| c.is_control() || c.is_whitespace())
    {
        return Err(AppError::Config(format!(
            "ค่าคอนฟิก {env_name} ไม่ถูกต้อง (ต้องเป็น http:// หรือ https://)"
        )));
    }

    let (scheme, rest) = if trimmed.len() > 7 && trimmed[..7].eq_ignore_ascii_case("http://") {
        ("http://", &trimmed[7..])
    } else if trimmed.len() > 8 && trimmed[..8].eq_ignore_ascii_case("https://") {
        ("https://", &trimmed[8..])
    } else {
        return Err(AppError::Config(format!(
            "ค่าคอนฟิก {env_name} อนุญาตเฉพาะ URL ที่ขึ้นต้นด้วย http:// หรือ https:// เท่านั้น"
        )));
    };

    // Split authority from optional path/query/fragment
    let auth_end = rest
        .find(['/', '?', '#'])
        .unwrap_or(rest.len());
    let authority = &rest[..auth_end];
    let remainder = &rest[auth_end..];

    if authority.is_empty() || authority.contains('@') {
        return Err(AppError::Config(format!(
            "ค่าคอนฟิก {env_name} มีรูปแบบโฮสต์ไม่ถูกต้อง"
        )));
    }

    // Validate host[:port]
    if authority.starts_with('[') {
        let Some(close_bracket) = authority.find(']') else {
            return Err(AppError::Config(format!(
                "ค่าคอนฟิก {env_name} มีรูปแบบ IPv6 ไม่ถูกต้อง"
            )));
        };
        let ipv6_host = &authority[1..close_bracket];
        if ipv6_host.parse::<std::net::Ipv6Addr>().is_err() {
            return Err(AppError::Config(format!(
                "ค่าคอนฟิก {env_name} มีรูปแบบ IPv6 ไม่ถูกต้อง"
            )));
        }
        let after_bracket = &authority[close_bracket + 1..];
        if !after_bracket.is_empty() {
            let Some(port_str) = after_bracket.strip_prefix(':') else {
                return Err(AppError::Config(format!(
                    "ค่าคอนฟิก {env_name} มีรูปแบบพอร์ตไม่ถูกต้อง"
                )));
            };
            parse_music_port(port_str)?;
        }
    } else {
        let (host, port_opt) = match authority.rsplit_once(':') {
            Some((h, p)) => (h, Some(p)),
            None => (authority, None),
        };
        if host.is_empty()
            || host.starts_with('.')
            || host.ends_with('.')
            || host.contains("..")
            || !host
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-'))
        {
            return Err(AppError::Config(format!(
                "ค่าคอนฟิก {env_name} มีรูปแบบโฮสต์ไม่ถูกต้อง"
            )));
        }
        if let Some(port_str) = port_opt {
            parse_music_port(port_str)?;
        }
    }

    // Disallow query/fragment tricks on configured base URL
    if remainder.contains('?') || remainder.contains('#') {
        return Err(AppError::Config(format!(
            "ค่าคอนฟิก {env_name} ไม่ควรมี query string หรือ fragment"
        )));
    }

    let normalized_path = remainder.trim_end_matches('/');
    Ok(format!("{scheme}{authority}{normalized_path}"))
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
        assert_eq!(cfg.remote_tunnel, RemoteTunnelMode::Auto);
        assert_eq!(cfg.remote_public_url, None);
        assert_eq!(cfg.chrome_bin, None);
        assert_eq!(cfg.chrome_profile_dir, None);
        assert_eq!(cfg.brave_bin, None);
        assert_eq!(cfg.brave_profile_dir, None);
        assert_eq!(cfg.cursor_idle_ms, 3000);
        assert!(cfg.netflix_spatial_nav);
        assert_eq!(cfg.music_url, None);
        assert_eq!(cfg.music_dir, None);
        assert_eq!(cfg.music_port, 27420);
        assert!(cfg.music_auto_start);
    }

    #[test]
    fn parses_valid_dssi_environment_overrides() {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let fake_bin = env::temp_dir().join(format!("dssi_cfg_test_chrome_{nanos}"));
        let fake_brave_bin = env::temp_dir().join(format!("dssi_cfg_test_brave_{nanos}"));
        fs::write(&fake_bin, b"#!/bin/sh\n").unwrap();
        fs::write(&fake_brave_bin, b"#!/bin/sh\n").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&fake_bin, fs::Permissions::from_mode(0o755)).unwrap();
            fs::set_permissions(&fake_brave_bin, fs::Permissions::from_mode(0o755)).unwrap();
        }

        let fake_bin_str = fake_bin.to_string_lossy().into_owned();
        let fake_brave_bin_str = fake_brave_bin.to_string_lossy().into_owned();
        let mut map = HashMap::new();
        map.insert("DSSI_REMOTE_ENABLED", "false");
        map.insert("DSSI_REMOTE_BIND_ADDR", "127.0.0.1");
        map.insert("DSSI_REMOTE_PORT", "9100");
        map.insert("DSSI_REMOTE_MAX_CLIENTS", "8");
        map.insert("DSSI_REMOTE_TUNNEL", "cloudflare");
        map.insert("DSSI_REMOTE_PUBLIC_URL", "https://tv.example.com/");
        map.insert("DSSI_CHROME_BIN", fake_bin_str.as_str());
        map.insert("DSSI_CHROME_PROFILE_DIR", "/tmp/dssi-profile-test");
        map.insert("DSSI_BRAVE_BIN", fake_brave_bin_str.as_str());
        map.insert("DSSI_BRAVE_PROFILE_DIR", "/tmp/dssi-brave-profile-test");
        map.insert("DSSI_CURSOR_IDLE_MS", "5000");
        map.insert("DSSI_NETFLIX_SPATIAL_NAV", "false");
        map.insert("DSSI_MUSIC_URL", "https://music.example.com/");
        map.insert("DSSI_MUSIC_DIR", "/opt/dssi-music");
        map.insert("DSSI_MUSIC_PORT", "28000");
        map.insert("DSSI_MUSIC_AUTO_START", "false");

        let cfg = AppConfig::try_from_lookup(lookup_from(&map)).unwrap();
        assert!(!cfg.remote_enabled);
        assert_eq!(cfg.remote_bind_addr, IpAddr::V4(Ipv4Addr::LOCALHOST));
        assert_eq!(cfg.remote_port, 9100);
        assert_eq!(cfg.remote_max_clients, 8);
        assert_eq!(cfg.remote_tunnel, RemoteTunnelMode::Cloudflare);
        assert_eq!(
            cfg.remote_public_url.as_deref(),
            Some("https://tv.example.com")
        );
        assert_eq!(cfg.chrome_bin.as_deref(), Some(fake_bin.as_path()));
        assert_eq!(
            cfg.chrome_profile_dir.as_deref(),
            Some(Path::new("/tmp/dssi-profile-test"))
        );
        assert_eq!(cfg.brave_bin.as_deref(), Some(fake_brave_bin.as_path()));
        assert_eq!(
            cfg.brave_profile_dir.as_deref(),
            Some(Path::new("/tmp/dssi-brave-profile-test"))
        );
        assert_eq!(cfg.cursor_idle_ms, 5000);
        assert!(!cfg.netflix_spatial_nav);
        assert_eq!(
            cfg.music_url.as_deref(),
            Some("https://music.example.com")
        );
        assert_eq!(cfg.music_dir.as_deref(), Some(Path::new("/opt/dssi-music")));
        assert_eq!(cfg.music_port, 28000);
        assert!(!cfg.music_auto_start);

        let _ = fs::remove_file(&fake_bin);
        let _ = fs::remove_file(&fake_brave_bin);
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

        let mut bad_brave = HashMap::new();
        bad_brave.insert("DSSI_BRAVE_BIN", non_exec_str.as_str());
        assert!(AppConfig::try_from_lookup(lookup_from(&bad_brave)).is_err());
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
        map.insert("DSSI_REMOTE_TUNNEL", "ngrok");
        map.insert("DSSI_REMOTE_PUBLIC_URL", "javascript:alert(1)");
        map.insert("DSSI_CHROME_BIN", "/nonexistent/chrome/binary");
        map.insert("DSSI_BRAVE_BIN", "/nonexistent/brave/binary");
        map.insert("DSSI_CURSOR_IDLE_MS", "50");
        map.insert("DSSI_NETFLIX_SPATIAL_NAV", "invalid-bool");
        map.insert("DSSI_MUSIC_URL", "javascript:alert(1)");
        map.insert("DSSI_MUSIC_PORT", "0");
        map.insert("DSSI_MUSIC_AUTO_START", "nah");

        let cfg = AppConfig::load_with_fallback(lookup_from(&map));
        assert_eq!(cfg, AppConfig::default());
    }

    #[test]
    fn validates_music_url_and_blocks_dangerous_schemes() {
        assert_eq!(
            validate_music_url("http://192.168.1.50:27420/").unwrap(),
            "http://192.168.1.50:27420"
        );
        assert_eq!(
            validate_music_url("https://music.dssi.example/tv/").unwrap(),
            "https://music.dssi.example/tv"
        );
        assert_eq!(
            validate_music_url("HTTP://192.168.1.50:8080").unwrap(),
            "http://192.168.1.50:8080"
        );
        assert_eq!(
            validate_music_url("http://[::1]:27420").unwrap(),
            "http://[::1]:27420"
        );

        // Dangerous schemes & malformed URLs must be rejected
        for bad in [
            "file:///etc/passwd",
            "javascript:alert(1)",
            "data:text/html,<script>alert(1)</script>",
            "chrome://settings",
            "ftp://192.168.1.10/music",
            "http://user:pass@192.168.1.10:27420",
            "http://192.168.1.10:0",
            "http://192.168.1.10:99999",
            "http://",
            "https://bad host/tv",
            "http://192.168.1.10:27420/tv?x=1",
            "http://192.168.1.10:27420/tv#frag",
            "http://192.168.1.10\r\n/tv",
        ] {
            assert!(
                validate_music_url(bad).is_err(),
                "expected validate_music_url to reject '{bad}'"
            );
            assert!(
                validate_remote_public_url(bad).is_err(),
                "expected validate_remote_public_url to reject '{bad}'"
            );
        }
        assert_eq!(
            validate_remote_public_url("https://tv.example.com/").unwrap(),
            "https://tv.example.com"
        );
    }
}
