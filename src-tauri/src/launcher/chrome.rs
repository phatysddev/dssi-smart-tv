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

/// Preferred Accept-Languages preference written into `<profile_dir>/Default/Preferences`
/// when launching YouTube TV so Thai and English are prioritized.
pub const YOUTUBE_ACCEPT_LANGUAGES: &str = "th-TH,th,en-US,en";

const APP_DATA_DIR_NAME: &str = "smarttv-launcher";
const CHROME_PROFILE_DIR_NAME: &str = "chrome-profile";
const BRAVE_PROFILE_DIR_NAME: &str = "brave-profile";
pub const LINUX_BRAVE_DIRECT_BINARY: &str = "/opt/brave.com/brave/brave";

/// Browser engine selected for launching a streaming app in Hybrid Browser mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BrowserKind {
    Chrome,
    Brave,
}

impl BrowserKind {
    pub fn display_name(self) -> &'static str {
        match self {
            Self::Chrome => "Google Chrome",
            Self::Brave => "Brave Browser",
        }
    }
}

/// Resolved browser engine and validated executable binary path.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedBrowser {
    pub kind: BrowserKind,
    pub binary: PathBuf,
}

/// Builds the isolated browser command-line arguments for a given engine, streaming app, and URL.
///
/// - Includes safe low-overhead kiosk flags (`--disable-sync`, `--disable-default-apps`,
///   `--no-pings`, `--disable-breakpad`) without altering hardware video decoding or Widevine DRM.
/// - For `BrowserKind::Chrome`: also appends `--disable-background-networking`.
/// - For `BrowserKind::Brave`: omits `--disable-background-networking` so Brave Shields can
///   download and update Adblock Filter Lists for YouTube automatically.
/// - On Linux, appends `--password-store=basic` to prevent `gnome-keyring-daemon` / `gcr-prompter`
///   password prompts over auto-login/passwordless kiosk sessions (profile dir stays `0700`).
/// - `StreamingApp::Youtube`: attaches Smart TV Leanback User-Agent, no CDP.
/// - `StreamingApp::Netflix`: preserves standard Chrome UA for Widevine DRM; attaches loopback-only
///   `--remote-debugging-port=0` when `enable_netflix_spatial_nav` is `true`.
/// - `StreamingApp::Music`: preserves standard Chrome UA and omits `--remote-debugging-port`.
pub fn build_browser_args(
    browser: BrowserKind,
    app: StreamingApp,
    target_url: &str,
    user_data_dir: &Path,
    enable_cdp: bool,
) -> Vec<String> {
    let mut args = vec![
        format!("--user-data-dir={}", user_data_dir.display()),
        "--kiosk".to_string(),
        "--no-first-run".to_string(),
        "--no-default-browser-check".to_string(),
        "--disable-session-crashed-bubble".to_string(),
        "--autoplay-policy=no-user-gesture-required".to_string(),
        "--disable-sync".to_string(),
        "--disable-default-apps".to_string(),
        "--no-pings".to_string(),
        "--disable-breakpad".to_string(),
    ];

    if browser == BrowserKind::Chrome {
        args.push("--disable-background-networking".to_string());
    }

    #[cfg(target_os = "linux")]
    {
        // Prevent gnome-keyring-daemon / gcr-prompter password prompts on Ubuntu
        // auto-login / passwordless kiosk users (profile dir remains locked to 0700).
        args.push("--password-store=basic".to_string());
    }

    match app {
        StreamingApp::Youtube => {
            args.push(format!("--user-agent={YOUTUBE_TV_USER_AGENT}"));
            args.push("--lang=th".to_string());
            if enable_cdp {
                args.push("--remote-debugging-port=0".to_string());
            }
        }
        StreamingApp::Netflix => {
            if enable_cdp {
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

/// Non-destructively merges `intl.accept_languages = "th-TH,th,en-US,en"` into
/// `<profile_dir>/Default/Preferences` while preserving all existing settings.
/// Logs warnings on I/O or parse errors without aborting app launch.
pub fn ensure_youtube_language_prefs(profile_dir: &Path) {
    let default_dir = profile_dir.join("Default");
    if let Err(err) = fs::create_dir_all(&default_dir) {
        eprintln!(
            "[launcher] Warning: failed to create Default profile directory '{}': {err}",
            default_dir.display()
        );
        return;
    }

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&default_dir, fs::Permissions::from_mode(0o700));
    }

    let prefs_path = default_dir.join("Preferences");
    let mut root = match fs::read_to_string(&prefs_path) {
        Ok(contents) if !contents.trim().is_empty() => {
            match serde_json::from_str::<serde_json::Value>(&contents) {
                Ok(serde_json::Value::Object(map)) => serde_json::Value::Object(map),
                Ok(_) | Err(_) => {
                    eprintln!(
                        "[launcher] Warning: skipping non-object or corrupt Preferences at '{}'",
                        prefs_path.display()
                    );
                    return;
                }
            }
        }
        Ok(_) | Err(_) => serde_json::json!({}),
    };

    let Some(root_obj) = root.as_object_mut() else {
        return;
    };
    let intl_entry = root_obj
        .entry("intl")
        .or_insert_with(|| serde_json::json!({}));
    if !intl_entry.is_object() {
        *intl_entry = serde_json::json!({});
    }
    if let Some(intl_obj) = intl_entry.as_object_mut() {
        let already_set = intl_obj
            .get("accept_languages")
            .and_then(serde_json::Value::as_str)
            == Some(YOUTUBE_ACCEPT_LANGUAGES);
        if already_set {
            return;
        }
        intl_obj.insert(
            "accept_languages".to_string(),
            serde_json::Value::String(YOUTUBE_ACCEPT_LANGUAGES.to_string()),
        );
    }

    match serde_json::to_string(&root) {
        Ok(serialized) => {
            if let Err(err) = fs::write(&prefs_path, serialized) {
                eprintln!(
                    "[launcher] Warning: failed to write browser Preferences '{}': {err}",
                    prefs_path.display()
                );
            }
        }
        Err(err) => {
            eprintln!("[launcher] Warning: failed to serialize browser Preferences: {err}");
        }
    }
}

/// Resolves the isolated browser profile directory (`chrome-profile` or `brave-profile` under
/// `~/.local/share/smarttv-launcher/`, or the configured override).
pub fn resolve_browser_profile_dir(
    browser: BrowserKind,
    override_dir: Option<&Path>,
) -> AppResult<PathBuf> {
    if let Some(dir) = override_dir {
        return Ok(dir.to_path_buf());
    }

    let home = env::var("HOME")
        .map_err(|_| AppError::Config("ไม่พบตำแหน่งโฟลเดอร์ผู้ใช้ (HOME)".to_string()))?;
    let profile_dir_name = match browser {
        BrowserKind::Chrome => CHROME_PROFILE_DIR_NAME,
        BrowserKind::Brave => BRAVE_PROFILE_DIR_NAME,
    };
    Ok(PathBuf::from(home)
        .join(".local")
        .join("share")
        .join(APP_DATA_DIR_NAME)
        .join(profile_dir_name))
}

/// Creates the isolated browser profile directory and restricts permissions to `0700` on Unix
/// so other local users cannot inspect saved YouTube/Netflix session cookies.
pub fn ensure_secure_profile_dir(profile_dir: &Path) -> AppResult<()> {
    fs::create_dir_all(profile_dir).map_err(|err| {
        eprintln!("[launcher] Failed to create browser profile directory: {err}");
        AppError::Process("ไม่สามารถสร้างโฟลเดอร์โปรไฟล์เบราว์เซอร์ได้".to_string())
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
            eprintln!("[launcher] Failed to set 0700 on browser profile directory: {err}");
            AppError::Process(
                "ไม่สามารถกำหนดสิทธิ์ความปลอดภัยให้โฟลเดอร์โปรไฟล์เบราว์เซอร์ได้".to_string(),
            )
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

/// Resolves the browser engine and binary for `app` using Hybrid Browser policy:
/// - `StreamingApp::Youtube`: prefers Brave Browser for built-in Brave Shields ad-blocking
///   and automatically falls back to Google Chrome if Brave is not installed.
/// - `StreamingApp::Netflix` and `StreamingApp::Music`: always use Google Chrome to guarantee
///   Widevine DRM and existing Kiosk/CDP behavior.
pub fn resolve_browser_for_app(
    app: StreamingApp,
    brave_bin_override: Option<&Path>,
    chrome_bin_override: Option<&Path>,
) -> AppResult<ResolvedBrowser> {
    resolve_browser_for_app_with(
        app,
        || resolve_brave_binary(brave_bin_override),
        || resolve_chrome_binary(chrome_bin_override),
    )
}

pub(crate) fn resolve_browser_for_app_with<FB, FC>(
    app: StreamingApp,
    try_brave: FB,
    try_chrome: FC,
) -> AppResult<ResolvedBrowser>
where
    FB: FnOnce() -> Option<PathBuf>,
    FC: FnOnce() -> AppResult<PathBuf>,
{
    if app == StreamingApp::Youtube {
        if let Some(binary) = try_brave() {
            return Ok(ResolvedBrowser {
                kind: BrowserKind::Brave,
                binary,
            });
        }
        eprintln!(
            "[launcher] Brave Browser not found; falling back to Google Chrome for YouTube."
        );
    }

    let binary = try_chrome()?;
    Ok(ResolvedBrowser {
        kind: BrowserKind::Chrome,
        binary,
    })
}

/// Resolves Brave Browser binary (optional, used for YouTube ad-blocking):
/// 1. Validated `DSSI_BRAVE_BIN` override (if configured)
/// 2. Direct OS binary:
///    - Linux: `/opt/brave.com/brave/brave` (bypasses `/usr/bin/brave-browser` bash wrapper
///      which omits `exec`, ensuring `child.id()`/`child.wait()` tracks Brave directly)
///    - macOS: `/Applications/Brave Browser.app`
/// 3. `brave-browser` or `brave-browser-stable` in `PATH`
pub fn resolve_brave_binary(override_bin: Option<&Path>) -> Option<PathBuf> {
    #[cfg(target_os = "macos")]
    let direct_candidates = {
        let mut mac_candidates = vec![PathBuf::from(
            "/Applications/Brave Browser.app/Contents/MacOS/Brave Browser",
        )];
        if let Ok(home) = env::var("HOME") {
            mac_candidates.push(
                PathBuf::from(home)
                    .join("Applications/Brave Browser.app/Contents/MacOS/Brave Browser"),
            );
        }
        mac_candidates
    };

    #[cfg(target_os = "linux")]
    let direct_candidates = vec![PathBuf::from(LINUX_BRAVE_DIRECT_BINARY)];

    #[cfg(not(any(target_os = "macos", target_os = "linux")))]
    let direct_candidates: Vec<PathBuf> = Vec::new();

    resolve_brave_binary_with(override_bin, &direct_candidates, find_executable_in_path)
}

pub(crate) fn resolve_brave_binary_with<F>(
    override_bin: Option<&Path>,
    direct_candidates: &[PathBuf],
    find_in_path: F,
) -> Option<PathBuf>
where
    F: Fn(&str) -> Option<PathBuf>,
{
    if let Some(custom_path) = override_bin {
        return validate_executable_file(custom_path).ok();
    }

    for path in direct_candidates {
        if validate_executable_file(path).is_ok() {
            return Some(path.clone());
        }
    }

    let candidates = ["brave-browser", "brave-browser-stable"];
    for bin in candidates {
        if let Some(resolved) = find_in_path(bin) {
            return Some(resolved);
        }
    }

    None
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
        let args = build_browser_args(
            BrowserKind::Chrome,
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
        assert!(args.contains(&"--disable-background-networking".to_string()));
        assert!(args
            .iter()
            .any(|a| a.starts_with("--user-agent=") && a.contains("SMART-TV")));
        assert!(args.contains(&"--lang=th".to_string()));
        assert!(args.contains(&"--remote-debugging-port=0".to_string()));
        assert!(!args.iter().any(|a| a.starts_with("--remote-allow-origins")));
        assert_eq!(
            args.last().map(String::as_str),
            Some("https://www.youtube.com/tv")
        );
    }

    #[test]
    fn brave_youtube_args_omit_disable_background_networking_for_shields_and_keep_tv_ua() {
        let dir = PathBuf::from("/home/test/.local/share/smarttv-launcher/brave-profile");
        let args = build_browser_args(
            BrowserKind::Brave,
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
        assert!(args.contains(&"--disable-sync".to_string()));
        assert!(args.contains(&"--disable-default-apps".to_string()));
        assert!(args.contains(&"--no-pings".to_string()));
        assert!(args.contains(&"--disable-breakpad".to_string()));
        // Brave Shields requires background networking to download/update filter lists.
        assert!(!args.contains(&"--disable-background-networking".to_string()));
        assert!(!args.contains(&"--disable-gpu".to_string()));
        assert!(!args.contains(&"--disable-accelerated-video-decode".to_string()));
        assert!(args
            .iter()
            .any(|a| a.starts_with("--user-agent=") && a.contains("SMART-TV")));
        assert!(args.contains(&"--lang=th".to_string()));
        assert!(args.contains(&"--remote-debugging-port=0".to_string()));
        assert!(!args.iter().any(|a| a.starts_with("--remote-allow-origins")));
        #[cfg(target_os = "linux")]
        assert!(args.contains(&"--password-store=basic".to_string()));
        assert_eq!(
            args.last().map(String::as_str),
            Some("https://www.youtube.com/tv")
        );
    }

    #[test]
    fn netflix_args_omit_smart_tv_user_agent_for_widevine_and_toggle_loopback_cdp() {
        let dir = PathBuf::from("/home/test/.local/share/smarttv-launcher/chrome-profile");
        let args_enabled = build_browser_args(
            BrowserKind::Chrome,
            StreamingApp::Netflix,
            "https://www.netflix.com",
            &dir,
            true,
        );

        assert!(args_enabled.contains(&format!("--user-data-dir={}", dir.display())));
        assert!(args_enabled.contains(&"--kiosk".to_string()));
        assert!(args_enabled.contains(&"--remote-debugging-port=0".to_string()));
        assert!(!args_enabled.iter().any(|a| a.starts_with("--user-agent=")));
        assert!(!args_enabled.contains(&"--lang=th".to_string()));
        assert!(!args_enabled.iter().any(|a| a.starts_with("--remote-allow-origins")));
        assert_eq!(
            args_enabled.last().map(String::as_str),
            Some("https://www.netflix.com")
        );

        let args_disabled = build_browser_args(
            BrowserKind::Chrome,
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
        let args = build_browser_args(
            BrowserKind::Chrome,
            StreamingApp::Music,
            lan_url,
            &dir,
            true,
        );

        assert!(args.contains(&format!("--user-data-dir={}", dir.display())));
        assert!(args.contains(&"--kiosk".to_string()));
        assert!(args.contains(&"--no-first-run".to_string()));
        assert!(args.contains(&"--no-default-browser-check".to_string()));
        assert!(args.contains(&"--disable-session-crashed-bubble".to_string()));
        assert!(args.contains(&"--autoplay-policy=no-user-gesture-required".to_string()));
        assert!(!args.iter().any(|a| a.starts_with("--user-agent=")));
        assert!(!args.contains(&"--lang=th".to_string()));
        assert!(!args.iter().any(|a| a.starts_with("--remote-debugging-port=")));
        assert!(!args.iter().any(|a| a.starts_with("--remote-allow-origins")));
        assert_eq!(args.last().map(String::as_str), Some(lan_url));
    }

    #[test]
    fn linux_args_include_basic_password_store_for_all_apps() {
        let dir = PathBuf::from("/home/test/.local/share/smarttv-launcher/chrome-profile");
        let cases = [
            (
                BrowserKind::Brave,
                StreamingApp::Youtube,
                "https://www.youtube.com/tv",
                true,
            ),
            (
                BrowserKind::Chrome,
                StreamingApp::Youtube,
                "https://www.youtube.com/tv",
                true,
            ),
            (
                BrowserKind::Chrome,
                StreamingApp::Netflix,
                "https://www.netflix.com",
                true,
            ),
            (
                BrowserKind::Chrome,
                StreamingApp::Netflix,
                "https://www.netflix.com",
                false,
            ),
            (
                BrowserKind::Chrome,
                StreamingApp::Music,
                "http://192.168.1.42:27420/tv",
                true,
            ),
        ];

        for (browser, app, url, enable_nav) in cases {
            let args = build_browser_args(browser, app, url, &dir, enable_nav);
            let has_basic_store = args.contains(&"--password-store=basic".to_string());
            #[cfg(target_os = "linux")]
            assert!(
                has_basic_store,
                "expected --password-store=basic for {browser:?}/{app:?} on Linux"
            );
            #[cfg(not(target_os = "linux"))]
            assert!(
                !has_basic_store,
                "did not expect --password-store=basic for {browser:?}/{app:?} off Linux"
            );
        }
    }

    #[test]
    fn chrome_kiosk_args_include_low_overhead_flags_without_breaking_drm_or_hw_decode() {
        let dir = PathBuf::from("/home/test/.local/share/smarttv-launcher/chrome-profile");
        let expected_flags = [
            "--disable-sync",
            "--disable-background-networking",
            "--disable-default-apps",
            "--no-pings",
            "--disable-breakpad",
        ];
        let forbidden_flags = [
            "--disable-gpu",
            "--disable-accelerated-video-decode",
            "--disable-software-rasterizer",
            "--disable-component-update",
        ];
        let cases = [
            (StreamingApp::Youtube, "https://www.youtube.com/tv", true),
            (StreamingApp::Netflix, "https://www.netflix.com", true),
            (StreamingApp::Netflix, "https://www.netflix.com", false),
            (StreamingApp::Music, "http://192.168.1.42:27420/tv", true),
        ];

        for (app, url, enable_nav) in cases {
            let args = build_browser_args(BrowserKind::Chrome, app, url, &dir, enable_nav);
            for flag in expected_flags {
                assert!(
                    args.iter().any(|a| a == flag),
                    "expected low-overhead flag {flag} for {app:?}"
                );
            }
            for forbidden in forbidden_flags {
                assert!(
                    !args.iter().any(|a| a == forbidden),
                    "forbidden flag {forbidden} must not be set for {app:?}"
                );
            }
            if app == StreamingApp::Netflix {
                assert!(!args.iter().any(|a| a.starts_with("--user-agent=")));
            }
            assert_eq!(args.last().map(String::as_str), Some(url));
        }
    }

    #[test]
    fn resolve_browser_for_app_prefers_brave_for_youtube_falls_back_to_chrome_and_pins_netflix_music_to_chrome(
    ) {
        let brave_path = PathBuf::from("/usr/bin/brave-browser");
        let chrome_path = PathBuf::from("/usr/bin/google-chrome-stable");

        // 1. YouTube + Brave available -> Brave
        let yt_brave = resolve_browser_for_app_with(
            StreamingApp::Youtube,
            || Some(brave_path.clone()),
            || Ok(chrome_path.clone()),
        )
        .unwrap();
        assert_eq!(yt_brave.kind, BrowserKind::Brave);
        assert_eq!(yt_brave.binary, brave_path);

        // 2. YouTube + Brave missing -> fallback to Chrome
        let yt_fallback = resolve_browser_for_app_with(
            StreamingApp::Youtube,
            || None,
            || Ok(chrome_path.clone()),
        )
        .unwrap();
        assert_eq!(yt_fallback.kind, BrowserKind::Chrome);
        assert_eq!(yt_fallback.binary, chrome_path);

        // 3. Netflix -> always Chrome (never invokes Brave lookup)
        let nf = resolve_browser_for_app_with(
            StreamingApp::Netflix,
            || panic!("Brave must never be selected for Netflix"),
            || Ok(chrome_path.clone()),
        )
        .unwrap();
        assert_eq!(nf.kind, BrowserKind::Chrome);
        assert_eq!(nf.binary, chrome_path);

        // 4. Music -> always Chrome (never invokes Brave lookup)
        let music = resolve_browser_for_app_with(
            StreamingApp::Music,
            || panic!("Brave must never be selected for DSSI Music"),
            || Ok(chrome_path.clone()),
        )
        .unwrap();
        assert_eq!(music.kind, BrowserKind::Chrome);
        assert_eq!(music.binary, chrome_path);
    }

    #[test]
    fn collect_dssi_env_keys_filters_only_backend_env_vars() {
        let keys = vec![
            "PATH".to_string(),
            "HOME".to_string(),
            "DSSI_REMOTE_PORT".to_string(),
            "DSSI_CHROME_BIN".to_string(),
            "DSSI_BRAVE_BIN".to_string(),
            "DSSI_BRAVE_PROFILE_DIR".to_string(),
            "OTHER_DSSI_VAR".to_string(),
        ];
        let stripped = collect_dssi_env_keys(keys.clone());
        assert_eq!(
            stripped,
            vec![
                "DSSI_REMOTE_PORT".to_string(),
                "DSSI_CHROME_BIN".to_string(),
                "DSSI_BRAVE_BIN".to_string(),
                "DSSI_BRAVE_PROFILE_DIR".to_string(),
            ]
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
        assert!(removed.contains(&"DSSI_BRAVE_BIN".to_string()));
        assert!(removed.contains(&"DSSI_BRAVE_PROFILE_DIR".to_string()));
        assert!(!removed.contains(&"PATH".to_string()));
    }

    #[cfg(unix)]
    #[test]
    fn resolve_browser_profile_dir_separates_brave_and_chrome_profiles_with_0700() {
        use std::os::unix::fs::PermissionsExt;

        let chrome_default = resolve_browser_profile_dir(BrowserKind::Chrome, None).unwrap();
        let brave_default = resolve_browser_profile_dir(BrowserKind::Brave, None).unwrap();
        assert_ne!(chrome_default, brave_default);
        assert!(chrome_default.ends_with("smarttv-launcher/chrome-profile"));
        assert!(brave_default.ends_with("smarttv-launcher/brave-profile"));

        let custom = PathBuf::from("/tmp/custom-brave-profile");
        assert_eq!(
            resolve_browser_profile_dir(BrowserKind::Brave, Some(&custom)).unwrap(),
            custom
        );

        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let base = env::temp_dir().join(format!("dssi_perm_test_{nanos}"));
        let app_dir = base.join("smarttv-launcher");
        let chrome_profile = app_dir.join("chrome-profile");
        let brave_profile = app_dir.join("brave-profile");

        ensure_secure_profile_dir(&chrome_profile).unwrap();
        ensure_secure_profile_dir(&brave_profile).unwrap();

        let app_mode = fs::metadata(&app_dir).unwrap().permissions().mode() & 0o777;
        let chrome_mode = fs::metadata(&chrome_profile).unwrap().permissions().mode() & 0o777;
        let brave_mode = fs::metadata(&brave_profile).unwrap().permissions().mode() & 0o777;

        assert_eq!(app_mode, 0o700);
        assert_eq!(chrome_mode, 0o700);
        assert_eq!(brave_mode, 0o700);

        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn resolve_brave_binary_prefers_override_then_direct_binary_then_path_fallback() {
        assert_eq!(LINUX_BRAVE_DIRECT_BINARY, "/opt/brave.com/brave/brave");

        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let base = env::temp_dir().join(format!("dssi_brave_resolve_{nanos}"));
        fs::create_dir_all(&base).unwrap();

        let override_bin = base.join("override-brave");
        let direct_bin = base.join("direct-brave");
        let path_bin = base.join("path-brave");
        for bin in [&override_bin, &direct_bin, &path_bin] {
            fs::write(bin, b"#!/bin/sh\n").unwrap();
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                fs::set_permissions(bin, fs::Permissions::from_mode(0o755)).unwrap();
            }
        }

        // 1. DSSI_BRAVE_BIN override wins over direct candidate and PATH
        let resolved_override = resolve_brave_binary_with(
            Some(&override_bin),
            std::slice::from_ref(&direct_bin),
            |_| Some(path_bin.clone()),
        );
        assert_eq!(resolved_override, Some(override_bin.clone()));

        // 2. Direct binary wins over PATH wrapper
        let resolved_direct = resolve_brave_binary_with(
            None,
            std::slice::from_ref(&direct_bin),
            |_| Some(path_bin.clone()),
        );
        assert_eq!(resolved_direct, Some(direct_bin.clone()));

        // 3. Missing direct binary falls back to PATH (`brave-browser` / `brave-browser-stable`)
        let missing_direct = base.join("missing-direct-brave");
        let resolved_path = resolve_brave_binary_with(
            None,
            std::slice::from_ref(&missing_direct),
            |name| {
                if name == "brave-browser-stable" {
                    Some(path_bin.clone())
                } else {
                    None
                }
            },
        );
        assert_eq!(resolved_path, Some(path_bin.clone()));

        // 4. Missing direct binary and missing PATH returns None
        let resolved_none = resolve_brave_binary_with(None, &[missing_direct], |_| None);
        assert_eq!(resolved_none, None);

        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn ensure_youtube_language_prefs_merges_accept_languages_preserving_existing_prefs() {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let profile = env::temp_dir().join(format!("dssi_yt_prefs_{nanos}"));
        let default_dir = profile.join("Default");
        fs::create_dir_all(&default_dir).unwrap();

        let prefs_path = default_dir.join("Preferences");
        fs::write(
            &prefs_path,
            r#"{"brave":{"shields_enabled":true},"intl":{"selected_languages":"en-US"}}"#,
        )
        .unwrap();

        ensure_youtube_language_prefs(&profile);

        let updated: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(&prefs_path).unwrap()).unwrap();
        assert_eq!(updated["brave"]["shields_enabled"], true);
        assert_eq!(updated["intl"]["selected_languages"], "en-US");
        assert_eq!(updated["intl"]["accept_languages"], YOUTUBE_ACCEPT_LANGUAGES);

        // Corrupt JSON must be left untouched rather than wiped.
        fs::write(&prefs_path, "{corrupt json").unwrap();
        ensure_youtube_language_prefs(&profile);
        assert_eq!(fs::read_to_string(&prefs_path).unwrap(), "{corrupt json");

        let _ = fs::remove_dir_all(&profile);
    }
}
