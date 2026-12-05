use crate::config::{
    DEFAULT_GAMES_DIR_CANDIDATES, MAX_GAMES_SCANNED, MAX_GAME_ASSET_BYTES, MAX_GAME_ID_LEN,
    MAX_GAME_MANIFEST_BYTES, MAX_GAME_PLAYERS, MAX_GAME_TEXT_LEN,
};
use super::protocol::PadButton;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Component, Path, PathBuf};

pub const GAME_SDK_VERSION: u32 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum StickKind {
    #[default]
    Dpad,
    Joystick,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ControllerSpec {
    #[serde(default)]
    pub stick: StickKind,
    #[serde(default = "default_buttons")]
    pub buttons: Vec<PadButton>,
}

fn default_buttons() -> Vec<PadButton> {
    vec![PadButton::A, PadButton::B]
}

impl Default for ControllerSpec {
    fn default() -> Self {
        Self { stick: StickKind::Dpad, buttons: default_buttons() }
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
    #[serde(default = "one")]
    pub min_players: u8,
    #[serde(default = "two")]
    pub max_players: u8,
    #[serde(default = "default_entry")]
    pub entry: String,
    #[serde(default)]
    pub cover: Option<String>,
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

fn validate(mut m: GameManifest, folder_name: &str, dir: &Path) -> Option<GameManifest> {
    if !is_valid_game_id(&m.id) || m.id != folder_name {
        return None;
    }
    if m.sdk > GAME_SDK_VERSION || !is_safe_relative_path(&m.entry) || !dir.join(&m.entry).is_file() {
        return None;
    }
    if let Some(cover) = &m.cover {
        if !is_safe_relative_path(cover) {
            m.cover = None;
        }
    }
    m.max_players = m.max_players.clamp(1, MAX_GAME_PLAYERS);
    m.min_players = m.min_players.clamp(1, m.max_players);
    m.name = sanitize_text(&m.name);
    m.description = sanitize_text(&m.description);
    if m.name.trim().is_empty() {
        return None;
    }
    m.controller.buttons.retain(|b| {
        !matches!(b, PadButton::Up | PadButton::Down | PadButton::Left | PadButton::Right | PadButton::Start)
    });
    m.controller.buttons.dedup();
    Some(m)
}

/// Resolves the games folder: explicit config, else first existing default candidate.
pub fn resolve_games_dir(configured: Option<PathBuf>) -> Option<PathBuf> {
    configured.or_else(|| {
        DEFAULT_GAMES_DIR_CANDIDATES
            .iter()
            .map(PathBuf::from)
            .find(|p| p.is_dir())
    })
    .and_then(|p| p.canonicalize().ok())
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
}
