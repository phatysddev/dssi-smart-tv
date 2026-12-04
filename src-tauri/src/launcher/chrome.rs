use crate::config::{validate_executable_file, ENV_PREFIX};
use crate::error::{AppError, AppResult};
use crate::launcher::StreamingApp;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

/// Smart TV User-Agent used exclusively for YouTube TV Leanback mode (FR-2.2).
/// Must NOT be used for Netflix (FR-2.3), which requires standard Chrome UA for Widevine DRM.
pub const YOUTUBE_TV_USER_AGENT: &str =
    "Mozilla/5.0 (SMART-TV; LINUX; Tizen 6.5) AppleWebKit/537.36 (KHTML, like Gecko) 85.0.4183.93/6.5 TV Safari/537.36";

const APP_DATA_DIR_NAME: &str = "smarttv-launcher";
const PROFILE_DIR_NAME: &str = "chrome-profile";

/// Builds the isolated Chrome command-line arguments for a given streaming app and target URL.
///
/// - On Linux, appends `--password-store=basic` to prevent `gnome-keyring-daemon` / `gcr-prompter`
///   password prompts over auto-login/passwordless kiosk sessions (profile dir stays `0700`).
/// - `StreamingApp::Youtube`: attaches Smart TV Leanback User-Agent, no CDP.
/// - `StreamingApp::Netflix`: preserves standard Chrome UA for Widevine DRM; attaches loopback-only
///   `--remote-debugging-port=0` when `enable_netflix_spatial_nav` is `true`.
/// - `StreamingApp::Music`: preserves standard Chrome UA and omits `--remote-debugging-port`.
pub fn build_chrome_args(
    app: StreamingApp,
    target_url: &str,
    user_data_dir: &Path,
    enable_netflix_spatial_nav: bool,
) -> Vec<String> {
    let mut args = vec![
        format!("--user-data-dir={}", user_data_dir.display()),
        "--kiosk".to_string(),
        "--no-first-run".to_string(),
        "--no-default-browser-check".to_string(),
        "--disable-session-crashed-bubble".to_string(),
        "--autoplay-policy=no-user-gesture-required".to_string(),
    ];

    #[cfg(target_os = "linux")]
    {
        // Prevent gnome-keyring-daemon / gcr-prompter password prompts on Ubuntu
        // auto-login / passwordless kiosk users (profile dir remains locked to 0700).
        args.push("--password-store=basic".to_string());
    }

    match app {
        StreamingApp::Youtube => {
            args.push(format!("--user-agent={YOUTUBE_TV_USER_AGENT}"));
        }
        StreamingApp::Netflix => {
            if enable_netflix_spatial_nav {
                args.push("--remote-debugging-port=0".to_string());
            }
        }
        StreamingApp::Music => {
            // Standard Chrome UA + no remote debugging port for local LAN TV Kiosk mode.
        }
    }

    args.push(target_url.to_string());
    args
}

/// Resolves the isolated Chrome profile directory (custom override or `~/.local/share/smarttv-launcher/chrome-profile`).
pub fn resolve_chrome_profile_dir(override_dir: Option<&Path>) -> AppResult<PathBuf> {
    if let Some(dir) = override_dir {
        return Ok(dir.to_path_buf());
    }

    let home = env::var("HOME")
        .map_err(|_| AppError::Config("ไม่พบตำแหน่งโฟลเดอร์ผู้ใช้ (HOME)".to_string()))?;
    Ok(PathBuf::from(home)
        .join(".local")
        .join("share")
        .join(APP_DATA_DIR_NAME)
        .join(PROFILE_DIR_NAME))
}

/// Creates the Chrome profile directory and restricts permissions to `0700` on Unix
/// so other local users cannot inspect saved YouTube/Netflix session cookies.
pub fn ensure_secure_profile_dir(profile_dir: &Path) -> AppResult<()> {
    fs::create_dir_all(profile_dir).map_err(|err| {
        eprintln!("[launcher] Failed to create Chrome profile directory: {err}");
        AppError::Process("ไม่สามารถสร้างโฟลเดอร์โปรไฟล์ Chrome ได้".to_string())
    })?;

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;

        let owner_only = fs::Permissions::from_mode(0o700);
        if let Some(parent) = profile_dir.parent() {
            if parent.file_name().and_then(|n| n.to_str()) == Some(APP_DATA_DIR_NAME) {
                if let Err(err) = fs::set_permissions(parent, owner_only.clone()) {
                    eprintln!("[launcher] Warning: failed to set 0700 on app data dir: {err}");
                }
            }
        }

        fs::set_permissions(profile_dir, owner_only).map_err(|err| {
            eprintln!("[launcher] Failed to set 0700 on Chrome profile directory: {err}");
            AppError::Process("ไม่สามารถกำหนดสิทธิ์ความปลอดภัยให้โฟลเดอร์โปรไฟล์ Chrome ได้".to_string())
        })?;
    }

    Ok(())
}

/// Strips all `DSSI_*` environment variables from a child `Command` so internal
/// backend configuration is never exposed to spawned browser or helper processes.
pub fn sanitize_child_env(cmd: &mut Command) {
    sanitize_child_env_from_keys(cmd, env::vars().map(|(k, _)| k));
}

pub(crate) fn sanitize_child_env_from_keys<I>(cmd: &mut Command, keys: I)
where
    I: IntoIterator<Item = String>,
{
    for key in collect_dssi_env_keys(keys) {
        cmd.env_remove(key);
    }
}

/// Collects environment variable keys that start with `DSSI_` (case-sensitive prefix).
pub fn collect_dssi_env_keys<I>(keys: I) -> Vec<String>
where
    I: IntoIterator<Item = String>,
{
    keys.into_iter()
        .filter(|k| k.starts_with(ENV_PREFIX))
        .collect()
}

/// Resolves Google Chrome binary:
/// 1. Validated `DSSI_CHROME_BIN` override (if configured)
/// 2. macOS `/Applications/Google Chrome.app` (on macOS)
/// 3. `google-chrome-stable` or `google-chrome` in `PATH`
///
/// Never uses Chromium because Netflix requires Widevine DRM.
pub fn resolve_chrome_binary(override_bin: Option<&Path>) -> AppResult<PathBuf> {
    if let Some(custom_path) = override_bin {
        return validate_executable_file(custom_path);
    }

    #[cfg(target_os = "macos")]
    {
        let mut mac_candidates = vec![PathBuf::from(
            "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
        )];
        if let Ok(home) = env::var("HOME") {
            mac_candidates.push(
                PathBuf::from(home)
                    .join("Applications/Google Chrome.app/Contents/MacOS/Google Chrome"),
            );
        }
        for path in mac_candidates {
            if validate_executable_file(&path).is_ok() {
                return Ok(path);
            }
        }
    }

    let candidates = ["google-chrome-stable", "google-chrome"];
    for bin in candidates {
        if let Some(resolved) = find_executable_in_path(bin) {
            return Ok(resolved);
        }
    }

    Err(AppError::NotFound(
        "ไม่พบ Google Chrome ในระบบ กรุณาติดตั้ง Google Chrome ก่อนใช้งาน".to_string(),
    ))
}

fn find_executable_in_path(bin: &str) -> Option<PathBuf> {
    let path_var = env::var_os("PATH")?;
    for dir in env::split_paths(&path_var) {
        let candidate = dir.join(bin);
        if validate_executable_file(&candidate).is_ok() {
            return Some(candidate);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn youtube_args_include_isolated_profile_kiosk_and_smart_tv_ua() {
        let dir = PathBuf::from("/home/test/.local/share/smarttv-launcher/chrome-profile");
        let args = build_chrome_args(
            StreamingApp::Youtube,
            "https://www.youtube.com/tv",
            &dir,
            true,
        );

        assert!(args.contains(&format!("--user-data-dir={}", dir.display())));
        assert!(args.contains(&"--kiosk".to_string()));
        assert!(args.contains(&"--no-first-run".to_string()));
        assert!(args.contains(&"--no-default-browser-check".to_string()));
        assert!(args.contains(&"--disable-session-crashed-bubble".to_string()));
        assert!(args.contains(&"--autoplay-policy=no-user-gesture-required".to_string()));
        assert!(args
            .iter()
            .any(|a| a.starts_with("--user-agent=") && a.contains("SMART-TV")));
        assert!(!args.iter().any(|a| a.starts_with("--remote-debugging-port=")));
        assert_eq!(
            args.last().map(String::as_str),
            Some("https://www.youtube.com/tv")
        );
    }

    #[test]
    fn netflix_args_omit_smart_tv_user_agent_for_widevine_and_toggle_loopback_cdp() {
        let dir = PathBuf::from("/home/test/.local/share/smarttv-launcher/chrome-profile");
        let args_enabled = build_chrome_args(
            StreamingApp::Netflix,
            "https://www.netflix.com",
            &dir,
            true,
        );

        assert!(args_enabled.contains(&format!("--user-data-dir={}", dir.display())));
        assert!(args_enabled.contains(&"--kiosk".to_string()));
        assert!(args_enabled.contains(&"--remote-debugging-port=0".to_string()));
        assert!(!args_enabled.iter().any(|a| a.starts_with("--user-agent=")));
        assert!(!args_enabled.iter().any(|a| a.starts_with("--remote-allow-origins")));
        assert_eq!(
            args_enabled.last().map(String::as_str),
            Some("https://www.netflix.com")
        );

        let args_disabled = build_chrome_args(
            StreamingApp::Netflix,
            "https://www.netflix.com",
            &dir,
            false,
        );
        assert!(!args_disabled
            .iter()
            .any(|a| a.starts_with("--remote-debugging-port=")));
        assert!(!args_disabled.iter().any(|a| a.starts_with("--user-agent=")));
    }

    #[test]
    fn music_args_use_kiosk_lan_url_without_spoofed_ua_or_cdp() {
        let dir = PathBuf::from("/home/test/.local/share/smarttv-launcher/chrome-profile");
        let lan_url = "http://192.168.1.42:27420/tv";
        let args = build_chrome_args(StreamingApp::Music, lan_url, &dir, true);

        assert!(args.contains(&format!("--user-data-dir={}", dir.display())));
        assert!(args.contains(&"--kiosk".to_string()));
        assert!(args.contains(&"--no-first-run".to_string()));
        assert!(args.contains(&"--no-default-browser-check".to_string()));
        assert!(args.contains(&"--disable-session-crashed-bubble".to_string()));
        assert!(args.contains(&"--autoplay-policy=no-user-gesture-required".to_string()));
        assert!(!args.iter().any(|a| a.starts_with("--user-agent=")));
        assert!(!args.iter().any(|a| a.starts_with("--remote-debugging-port=")));
        assert!(!args.iter().any(|a| a.starts_with("--remote-allow-origins")));
        assert_eq!(args.last().map(String::as_str), Some(lan_url));
    }

    #[test]
    fn linux_args_include_basic_password_store_for_all_apps() {
        let dir = PathBuf::from("/home/test/.local/share/smarttv-launcher/chrome-profile");
        let cases = [
            (StreamingApp::Youtube, "https://www.youtube.com/tv", true),
            (StreamingApp::Netflix, "https://www.netflix.com", true),
            (StreamingApp::Netflix, "https://www.netflix.com", false),
            (StreamingApp::Music, "http://192.168.1.42:27420/tv", true),
        ];

        for (app, url, enable_nav) in cases {
            let args = build_chrome_args(app, url, &dir, enable_nav);
            let has_basic_store = args.contains(&"--password-store=basic".to_string());
            #[cfg(target_os = "linux")]
            assert!(
                has_basic_store,
                "expected --password-store=basic for {app:?} on Linux"
            );
            #[cfg(not(target_os = "linux"))]
            assert!(
                !has_basic_store,
                "did not expect --password-store=basic for {app:?} off Linux"
            );
        }
    }

    #[test]
    fn collect_dssi_env_keys_filters_only_backend_env_vars() {
        let keys = vec![
            "PATH".to_string(),
            "HOME".to_string(),
            "DSSI_REMOTE_PORT".to_string(),
            "DSSI_CHROME_BIN".to_string(),
            "OTHER_DSSI_VAR".to_string(),
        ];
        let stripped = collect_dssi_env_keys(keys.clone());
        assert_eq!(
            stripped,
            vec!["DSSI_REMOTE_PORT".to_string(), "DSSI_CHROME_BIN".to_string()]
        );

        let mut cmd = Command::new("true");
        sanitize_child_env_from_keys(&mut cmd, keys);
        let removed: Vec<String> = cmd
            .get_envs()
            .filter_map(|(k, v)| {
                if v.is_none() {
                    Some(k.to_string_lossy().into_owned())
                } else {
                    None
                }
            })
            .collect();
        assert!(removed.contains(&"DSSI_REMOTE_PORT".to_string()));
        assert!(removed.contains(&"DSSI_CHROME_BIN".to_string()));
        assert!(!removed.contains(&"PATH".to_string()));
    }

    #[cfg(unix)]
    #[test]
    fn ensure_secure_profile_dir_enforces_0700_permissions() {
        use std::os::unix::fs::PermissionsExt;

        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let base = env::temp_dir().join(format!("dssi_perm_test_{nanos}"));
        let app_dir = base.join("smarttv-launcher");
        let profile_dir = app_dir.join("chrome-profile");

        ensure_secure_profile_dir(&profile_dir).unwrap();

        let app_mode = fs::metadata(&app_dir).unwrap().permissions().mode() & 0o777;
        let profile_mode = fs::metadata(&profile_dir).unwrap().permissions().mode() & 0o777;

        assert_eq!(app_mode, 0o700);
        assert_eq!(profile_mode, 0o700);

        let _ = fs::remove_dir_all(&base);
    }
}
