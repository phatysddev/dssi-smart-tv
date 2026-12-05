use crate::config::{
    DEFAULT_GAMES_DIR_CANDIDATES, MAX_GAMES_SCANNED, MAX_GAME_ASSET_BYTES, MAX_GAME_COVER_BYTES,
    MAX_GAME_GENRE_LEN, MAX_GAME_ID_LEN, MAX_GAME_MANIFEST_BYTES, MAX_GAME_PLAYERS,
    MAX_GAME_TEXT_LEN, MAX_PAD_LABEL_LEN,
};
use super::protocol::PadButton;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Component, Path, PathBuf};

pub const GAME_SDK_VERSION: u32 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum StickKind {
    #[default]
    Dpad,
    Joystick,
    None,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ControllerSpec {
    #[serde(default)]
    pub stick: StickKind,
    #[serde(default = "default_buttons")]
    pub buttons: Vec<PadButton>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub labels: BTreeMap<String, String>,
}

fn default_buttons() -> Vec<PadButton> {
    vec![PadButton::A, PadButton::B]
}

impl Default for ControllerSpec {
    fn default() -> Self {
        Self {
            stick: StickKind::Dpad,
            buttons: default_buttons(),
            labels: BTreeMap::new(),
        }
    }
}

impl ControllerSpec {
    /// Normalizes buttons and button labels so manifests and runtime `set_controller` calls are safe.
    pub fn sanitize(mut self) -> Self {
        self.buttons.retain(|b| {
            !matches!(
                b,
                PadButton::Up | PadButton::Down | PadButton::Left | PadButton::Right | PadButton::Start
            )
        });
        let mut deduped = Vec::with_capacity(self.buttons.len());
        for b in self.buttons {
            if !deduped.contains(&b) {
                deduped.push(b);
            }
        }
        self.buttons = deduped.into_iter().take(4).collect();

        let mut clean_labels = BTreeMap::new();
        for (k, v) in self.labels {
            let key = k.trim().to_ascii_lowercase();
            if matches!(key.as_str(), "a" | "b" | "x" | "y") {
                let val: String = v
                    .chars()
                    .filter(|c| !c.is_control())
                    .take(MAX_PAD_LABEL_LEN)
                    .collect();
                let trimmed = val.trim().to_string();
                if !trimmed.is_empty() {
                    clean_labels.insert(key, trimmed);
                }
            }
        }
        self.labels = clean_labels;
        self
    }
}

/// Validated `manifest.json` of one game.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GameManifest {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub genre: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub accent: Option<String>,
    #[serde(default = "one")]
    pub min_players: u8,
    #[serde(default = "two")]
    pub max_players: u8,
    #[serde(default = "default_entry")]
    pub entry: String,
    #[serde(default)]
    pub cover: Option<String>,
    #[serde(default, skip_deserializing, skip_serializing_if = "Option::is_none")]
    pub cover_data_url: Option<String>,
    #[serde(default, skip_deserializing, skip_serializing_if = "Option::is_none")]
    pub best_score: Option<i64>,
    #[serde(default)]
    pub controller: ControllerSpec,
    #[serde(default = "sdk_v")]
    pub sdk: u32,
}

fn one() -> u8 { 1 }
fn two() -> u8 { 2 }
fn sdk_v() -> u32 { GAME_SDK_VERSION }
fn default_entry() -> String { "index.html".to_string() }

pub fn is_valid_game_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= MAX_GAME_ID_LEN
        && !id.starts_with(['-', '_'])
        && id.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_')
}

/// Accepts only plain relative paths (no `..`, root, prefix, backslash, NUL, hidden segments).
pub fn is_safe_relative_path(rel: &str) -> bool {
    if rel.is_empty() || rel.len() > 256 || rel.contains('\\') || rel.contains('\0') {
        return false;
    }
    Path::new(rel).components().all(|c| match c {
        Component::Normal(seg) => seg.to_str().is_some_and(|s| !s.starts_with('.')),
        _ => false,
    })
}

fn sanitize_text(s: &str) -> String {
    s.chars().filter(|c| !c.is_control()).take(MAX_GAME_TEXT_LEN).collect()
}

fn sanitize_genre(raw: Option<String>) -> Option<String> {
    raw.and_then(|s| {
        let clean: String = s
            .chars()
            .filter(|c| !c.is_control())
            .take(MAX_GAME_GENRE_LEN)
            .collect();
        let trimmed = clean.trim().to_string();
        (!trimmed.is_empty()).then_some(trimmed)
    })
}

fn sanitize_accent(raw: Option<String>) -> Option<String> {
    raw.and_then(|s| {
        let trimmed = s.trim();
        let bytes = trimmed.as_bytes();
        if bytes.len() == 7
            && bytes[0] == b'#'
            && bytes[1..].iter().all(|b| b.is_ascii_hexdigit())
        {
            Some(trimmed.to_ascii_lowercase())
        } else {
            None
        }
    })
}

/// RFC 4648 base64 encoder for embedding validated local cover artwork into strict-CSP `data:` URIs.
pub fn base64_encode(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    for chunk in input.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = chunk.get(1).copied().unwrap_or(0) as u32;
        let b2 = chunk.get(2).copied().unwrap_or(0) as u32;
        let triple = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((triple >> 18) & 0x3f) as usize] as char);
        out.push(TABLE[((triple >> 12) & 0x3f) as usize] as char);
        out.push(if chunk.len() > 1 {
            TABLE[((triple >> 6) & 0x3f) as usize] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            TABLE[(triple & 0x3f) as usize] as char
        } else {
            '='
        });
    }
    out
}

fn cover_mime_for(path: &Path) -> Option<&'static str> {
    match path
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)
        .as_deref()
    {
        Some("webp") => Some("image/webp"),
        Some("png") => Some("image/png"),
        Some("jpg" | "jpeg") => Some("image/jpeg"),
        Some("gif") => Some("image/gif"),
        Some("svg") => Some("image/svg+xml"),
        _ => None,
    }
}

fn load_cover_data_url(dir: &Path, rel: &str) -> Option<String> {
    if !is_safe_relative_path(rel) {
        return None;
    }
    let root = dir.canonicalize().ok()?;
    let full = root.join(rel).canonicalize().ok()?;
    if !full.starts_with(&root) {
        return None;
    }
    let mime = cover_mime_for(&full)?;
    let meta = fs::metadata(&full).ok()?;
    if !meta.is_file() || meta.len() > MAX_GAME_COVER_BYTES {
        return None;
    }
    let bytes = fs::read(&full).ok()?;
    Some(format!("data:{mime};base64,{}", base64_encode(&bytes)))
}

fn detect_default_cover(dir: &Path) -> Option<String> {
    ["cover.webp", "cover.png", "cover.jpg", "cover.jpeg", "cover.svg"]
        .into_iter()
        .find(|name| dir.join(name).is_file())
        .map(str::to_string)
}

fn validate(mut m: GameManifest, folder_name: &str, dir: &Path) -> Option<GameManifest> {
    if !is_valid_game_id(&m.id) || m.id != folder_name {
        return None;
    }
    if m.sdk > GAME_SDK_VERSION || !is_safe_relative_path(&m.entry) || !dir.join(&m.entry).is_file() {
        return None;
    }
    if m.cover.is_none() {
        m.cover = detect_default_cover(dir);
    }
    m.cover_data_url = m
        .cover
        .as_deref()
        .and_then(|rel| load_cover_data_url(dir, rel));
    if m.cover_data_url.is_none() {
        m.cover = None;
    }
    m.genre = sanitize_genre(m.genre);
    m.accent = sanitize_accent(m.accent);
    m.best_score = None;
    m.max_players = m.max_players.clamp(1, MAX_GAME_PLAYERS);
    m.min_players = m.min_players.clamp(1, m.max_players);
    m.name = sanitize_text(&m.name);
    m.description = sanitize_text(&m.description);
    if m.name.trim().is_empty() {
        return None;
    }
    m.controller = m.controller.sanitize();
    Some(m)
}

const USER_APP_DATA_DIR: &str = "smarttv-launcher";
const GAMES_SUBDIR: &str = "games";

fn push_unique_dir(out: &mut Vec<PathBuf>, candidate: PathBuf) {
    if let Ok(canon) = candidate.canonicalize() {
        if canon.is_dir() && !out.contains(&canon) {
            out.push(canon);
        }
    }
}

/// Ensures `~/.local/share/smarttv-launcher/games` exists so users can install custom games
/// without root privileges after installing a `.deb` / `.AppImage` / `.dmg` package.
fn ensure_user_games_dir() -> Option<PathBuf> {
    let home = std::env::var("HOME").ok().filter(|s| !s.trim().is_empty())?;
    let dir = PathBuf::from(home)
        .join(".local")
        .join("share")
        .join(USER_APP_DATA_DIR)
        .join(GAMES_SUBDIR);
    let _ = fs::create_dir_all(&dir);
    Some(dir)
}

/// Resolves ordered game search directories (highest priority first):
/// 1. Explicit `DSSI_GAMES_DIR`
/// 2. User data directory (`~/.local/share/smarttv-launcher/games`)
/// 3. Tauri bundled resource directory (`<resource_dir>/games`, e.g. `/usr/lib/DSSI Smart TV/games`)
/// 4. Executable-relative fallback paths
/// 5. Workspace development directories (`./games`, `../games`)
pub fn resolve_games_dirs(
    configured: Option<PathBuf>,
    resource_dir: Option<PathBuf>,
) -> Vec<PathBuf> {
    let mut dirs = Vec::new();

    if let Some(cfg) = configured {
        push_unique_dir(&mut dirs, cfg);
    }

    if let Some(user_dir) = ensure_user_games_dir() {
        push_unique_dir(&mut dirs, user_dir);
    }

    if let Some(res) = resource_dir {
        push_unique_dir(&mut dirs, res.join(GAMES_SUBDIR));
        push_unique_dir(&mut dirs, res.join("_up_").join(GAMES_SUBDIR));
    }

    if let Ok(exe) = std::env::current_exe() {
        if let Some(bin_dir) = exe.parent() {
            push_unique_dir(&mut dirs, bin_dir.join(GAMES_SUBDIR));
            if let Some(prefix) = bin_dir.parent() {
                push_unique_dir(&mut dirs, prefix.join("lib").join("DSSI Smart TV").join(GAMES_SUBDIR));
                push_unique_dir(&mut dirs, prefix.join("lib").join("dssi-smart-tv").join(GAMES_SUBDIR));
                push_unique_dir(&mut dirs, prefix.join("Resources").join(GAMES_SUBDIR));
            }
        }
    }

    for rel in DEFAULT_GAMES_DIR_CANDIDATES {
        push_unique_dir(&mut dirs, PathBuf::from(rel));
    }

    dirs
}

pub fn scan_games(dir: &Path) -> Vec<GameManifest> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut games: Vec<GameManifest> = entries
        .flatten()
        .take(MAX_GAMES_SCANNED)
        .filter_map(|e| {
            let path = e.path();
            let folder = e.file_name().to_str()?.to_string();
            if !path.is_dir() || !is_valid_game_id(&folder) {
                return None;
            }
            let manifest_path = path.join("manifest.json");
            let meta = fs::metadata(&manifest_path).ok()?;
            if !meta.is_file() || meta.len() > MAX_GAME_MANIFEST_BYTES {
                return None;
            }
            let raw = fs::read_to_string(&manifest_path).ok()?;
            match serde_json::from_str::<GameManifest>(&raw) {
                Ok(m) => validate(m, &folder, &path),
                Err(err) => {
                    eprintln!("[game] Ignoring invalid manifest in '{folder}': {err}");
                    None
                }
            }
        })
        .collect();
    games.sort_by(|a, b| a.name.cmp(&b.name));
    games
}

/// Scans multiple game directories in priority order, deduplicating by `game.id`
/// and returning each manifest paired with the directory it lives in.
pub fn scan_games_in_dirs(dirs: &[PathBuf]) -> Vec<(GameManifest, PathBuf)> {
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::new();
    for dir in dirs {
        for game in scan_games(dir) {
            if seen.insert(game.id.clone()) {
                out.push((game, dir.clone()));
                if out.len() >= MAX_GAMES_SCANNED {
                    break;
                }
            }
        }
        if out.len() >= MAX_GAMES_SCANNED {
            break;
        }
    }
    out.sort_by(|a, b| a.0.name.cmp(&b.0.name));
    out
}

/// Safely resolves an asset inside `<games_dir>/<id>/`, rejecting traversal & symlink escape.
pub fn resolve_asset(games_dir: &Path, game_id: &str, rel: &str) -> Option<PathBuf> {
    if !is_valid_game_id(game_id) || !is_safe_relative_path(rel) {
        return None;
    }
    let root = games_dir.join(game_id).canonicalize().ok()?;
    let full = root.join(rel).canonicalize().ok()?;
    if !full.starts_with(&root) {
        return None;
    }
    let meta = fs::metadata(&full).ok()?;
    (meta.is_file() && meta.len() <= MAX_GAME_ASSET_BYTES).then_some(full)
}

pub fn content_type_for(path: &Path) -> &'static str {
    match path.extension().and_then(|e| e.to_str()).map(str::to_ascii_lowercase).as_deref() {
        Some("html" | "htm") => "text/html; charset=utf-8",
        Some("js" | "mjs") => "text/javascript; charset=utf-8",
        Some("css") => "text/css; charset=utf-8",
        Some("json") => "application/json",
        Some("png") => "image/png",
        Some("jpg" | "jpeg") => "image/jpeg",
        Some("gif") => "image/gif",
        Some("webp") => "image/webp",
        Some("svg") => "image/svg+xml",
        Some("wav") => "audio/wav",
        Some("mp3") => "audio/mpeg",
        Some("ogg") => "audio/ogg",
        Some("woff2") => "font/woff2",
        Some("wasm") => "application/wasm",
        Some("pck") => "application/octet-stream",
        _ => "application/octet-stream",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_ids_and_paths() {
        assert!(is_valid_game_id("pong"));
        assert!(is_valid_game_id("snake-2"));
        assert!(!is_valid_game_id("../x"));
        assert!(!is_valid_game_id("Pong"));
        assert!(is_safe_relative_path("assets/a.png"));
        assert!(!is_safe_relative_path("../secret"));
        assert!(!is_safe_relative_path("/etc/passwd"));
        assert!(!is_safe_relative_path(".git/config"));
        assert!(!is_safe_relative_path("a\\b"));
    }

    #[test]
    fn merges_user_and_resource_game_dirs_with_priority_dedup() {
        let base = std::env::temp_dir().join(format!(
            "dssi-multi-games-{}",
            crate::remote::auth::generate_session_token()
        ));
        let user_games = base.join("user-games");
        let res_root = base.join("res");
        let bundled_games = res_root.join("games");

        // Bundled has pong + snake; user overrides pong and adds custom
        for (root, id, name) in [
            (&bundled_games, "pong", "Bundled Pong"),
            (&bundled_games, "snake", "Bundled Snake"),
            (&user_games, "pong", "Custom Pong"),
            (&user_games, "tetris", "Tetris"),
        ] {
            let g = root.join(id);
            fs::create_dir_all(&g).unwrap();
            fs::write(g.join("index.html"), "<html></html>").unwrap();
            fs::write(
                g.join("manifest.json"),
                format!(r#"{{"id":"{id}","name":"{name}","entry":"index.html"}}"#),
            )
            .unwrap();
        }

        let resolved = resolve_games_dirs(Some(user_games.clone()), Some(res_root));
        assert!(resolved.contains(&user_games.canonicalize().unwrap()));
        assert!(resolved.contains(&bundled_games.canonicalize().unwrap()));

        let scanned = scan_games_in_dirs(&[
            user_games.canonicalize().unwrap(),
            bundled_games.canonicalize().unwrap(),
        ]);
        assert_eq!(scanned.len(), 3);
        let pong = scanned.iter().find(|(g, _)| g.id == "pong").unwrap();
        assert_eq!(pong.0.name, "Custom Pong");
        assert_eq!(pong.1, user_games.canonicalize().unwrap());

        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn encodes_rfc4648_base64_and_embeds_safe_game_covers() {
        assert_eq!(base64_encode(b""), "");
        assert_eq!(base64_encode(b"f"), "Zg==");
        assert_eq!(base64_encode(b"fo"), "Zm8=");
        assert_eq!(base64_encode(b"foo"), "Zm9v");
        assert_eq!(base64_encode(b"foobar"), "Zm9vYmFy");

        let base = std::env::temp_dir().join(format!(
            "dssi-cover-{}",
            crate::remote::auth::generate_session_token()
        ));
        let g = base.join("demo");
        fs::create_dir_all(&g).unwrap();
        fs::write(g.join("index.html"), "<html></html>").unwrap();
        fs::write(
            g.join("cover.svg"),
            r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10"><rect width="10" height="10"/></svg>"#,
        )
        .unwrap();
        fs::write(
            g.join("manifest.json"),
            r##"{"id":"demo","name":"Demo","genre":"Arcade","accent":"#4F9DFF"}"##,
        )
        .unwrap();

        let games = scan_games(&base);
        assert_eq!(games.len(), 1);
        assert_eq!(games[0].cover.as_deref(), Some("cover.svg"));
        assert_eq!(games[0].genre.as_deref(), Some("Arcade"));
        assert_eq!(games[0].accent.as_deref(), Some("#4f9dff"));
        assert!(games[0]
            .cover_data_url
            .as_deref()
            .is_some_and(|u| u.starts_with("data:image/svg+xml;base64,")));

        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn workspace_games_include_pong_and_snake_with_webp_covers_and_skip_template() {
        let workspace_games = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap()
            .join("games");
        let games = scan_games(&workspace_games);
        let ids: Vec<&str> = games.iter().map(|g| g.id.as_str()).collect();
        assert!(ids.contains(&"pong"));
        assert!(ids.contains(&"snake"));
        assert!(!ids.contains(&"_template"));
        for g in games {
            if g.id == "pong" || g.id == "snake" {
                assert!(
                    g.cover_data_url
                        .as_deref()
                        .is_some_and(|u| u.starts_with("data:image/webp;base64,")),
                    "expected embedded WebP cover for {}",
                    g.id
                );
            }
        }
    }
}
