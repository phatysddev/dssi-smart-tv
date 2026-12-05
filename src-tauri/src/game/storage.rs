//! Atomic, bounded per-game JSON storage under `~/.local/share/smarttv-launcher/game-data/`.

use crate::config::{MAX_GAME_SAVE_BYTES, MAX_GAME_SAVE_KEYS};
use crate::error::{AppError, AppResult};
use crate::game::registry::is_valid_game_id;
use serde_json::{Map, Value};
use std::fs;
use std::path::{Path, PathBuf};

const USER_APP_DATA_DIR: &str = "smarttv-launcher";
const GAME_DATA_SUBDIR: &str = "game-data";

/// Resolves `~/.local/share/smarttv-launcher/game-data`, creating it with `0700` permissions.
pub fn resolve_game_data_dir() -> Option<PathBuf> {
    let home = std::env::var("HOME").ok().filter(|s| !s.trim().is_empty())?;
    let base = PathBuf::from(home).join(".local").join("share").join(USER_APP_DATA_DIR);
    let dir = base.join(GAME_DATA_SUBDIR);
    if fs::create_dir_all(&dir).is_err() {
        return None;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&base, fs::Permissions::from_mode(0o700));
        let _ = fs::set_permissions(&dir, fs::Permissions::from_mode(0o700));
    }
    Some(dir)
}

fn save_file_path(data_dir: &Path, game_id: &str) -> AppResult<PathBuf> {
    if !is_valid_game_id(game_id) {
        return Err(AppError::InvalidInput("รหัสเกมไม่ถูกต้อง".to_string()));
    }
    Ok(data_dir.join(format!("{game_id}.json")))
}

/// Loads saved key-value data for `game_id`, returning an empty map if missing or invalid.
pub fn load_game_data(data_dir: &Path, game_id: &str) -> Map<String, Value> {
    let Ok(path) = save_file_path(data_dir, game_id) else {
        return Map::new();
    };
    let Ok(meta) = fs::metadata(&path) else {
        return Map::new();
    };
    if !meta.is_file() || meta.len() > MAX_GAME_SAVE_BYTES as u64 {
        return Map::new();
    }
    let Ok(raw) = fs::read_to_string(&path) else {
        return Map::new();
    };
    serde_json::from_str::<Map<String, Value>>(&raw)
        .ok()
        .filter(|m| m.len() <= MAX_GAME_SAVE_KEYS)
        .unwrap_or_default()
}

/// Atomically writes per-game key-value data (`<= MAX_GAME_SAVE_KEYS`, `<= MAX_GAME_SAVE_BYTES`).
pub fn save_game_data(data_dir: &Path, game_id: &str, data: &Map<String, Value>) -> AppResult<()> {
    let path = save_file_path(data_dir, game_id)?;
    if data.len() > MAX_GAME_SAVE_KEYS {
        return Err(AppError::InvalidInput("ข้อมูลบันทึกมีจำนวนคีย์เกินกำหนด".to_string()));
    }
    let json = serde_json::to_vec(data)
        .map_err(|_| AppError::InvalidInput("รูปแบบข้อมูลบันทึกไม่ถูกต้อง".to_string()))?;
    if json.len() > MAX_GAME_SAVE_BYTES {
        return Err(AppError::InvalidInput("ขนาดข้อมูลบันทึกเกิน 64 KB".to_string()));
    }

    fs::create_dir_all(data_dir).map_err(|err| {
        eprintln!("[game-storage] Failed to create data dir: {err}");
        AppError::Process("ไม่สามารถสร้างโฟลเดอร์บันทึกข้อมูลเกมได้".to_string())
    })?;

    let tmp_path = data_dir.join(format!("{game_id}.json.tmp"));
    fs::write(&tmp_path, &json).map_err(|err| {
        eprintln!("[game-storage] Failed to write temp save file: {err}");
        AppError::Process("ไม่สามารถบันทึกข้อมูลเกมได้".to_string())
    })?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&tmp_path, fs::Permissions::from_mode(0o600));
    }
    fs::rename(&tmp_path, &path).map_err(|err| {
        let _ = fs::remove_file(&tmp_path);
        eprintln!("[game-storage] Failed to rename temp save file: {err}");
        AppError::Process("ไม่สามารถบันทึกข้อมูลเกมได้".to_string())
    })?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::remote::auth::generate_session_token;

    #[test]
    fn saves_loads_and_enforces_limits_and_safe_ids() {
        let dir = std::env::temp_dir().join(format!("dssi-save-{}", generate_session_token()));
        fs::create_dir_all(&dir).unwrap();

        let mut map = Map::new();
        map.insert("bestScore".to_string(), Value::from(420));
        map.insert("skin".to_string(), Value::from("azure"));
        save_game_data(&dir, "snake", &map).unwrap();

        let loaded = load_game_data(&dir, "snake");
        assert_eq!(loaded.get("bestScore").and_then(|v| v.as_i64()), Some(420));
        assert_eq!(loaded.get("skin").and_then(|v| v.as_str()), Some("azure"));

        // Invalid / traversal IDs rejected
        assert!(save_game_data(&dir, "../evil", &map).is_err());
        assert!(load_game_data(&dir, "../evil").is_empty());

        // Oversized key count rejected
        let mut too_many = Map::new();
        for i in 0..=MAX_GAME_SAVE_KEYS {
            too_many.insert(format!("k{i}"), Value::from(i as u64));
        }
        assert!(save_game_data(&dir, "snake", &too_many).is_err());

        // Oversized payload rejected
        let mut too_big = Map::new();
        too_big.insert("blob".to_string(), Value::from("x".repeat(MAX_GAME_SAVE_BYTES + 10)));
        assert!(save_game_data(&dir, "snake", &too_big).is_err());

        let _ = fs::remove_dir_all(&dir);
    }
}
