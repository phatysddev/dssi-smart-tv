use crate::error::{AppError, AppResult};
use crate::network::{self, WifiStatus};

#[tauri::command]
pub async fn get_wifi_status(rescan: Option<bool>) -> AppResult<WifiStatus> {
    let should_rescan = rescan.unwrap_or(false);
    tokio::task::spawn_blocking(move || network::get_wifi_status(should_rescan))
        .await
        .map_err(|_| AppError::Network("ไม่สามารถอ่านสถานะ Wi-Fi ได้".to_string()))?
}

#[tauri::command]
pub async fn set_wifi_enabled(enabled: bool) -> AppResult<()> {
    tokio::task::spawn_blocking(move || network::set_wifi_enabled(enabled))
        .await
        .map_err(|_| AppError::Network("ไม่สามารถเปลี่ยนสถานะ Wi-Fi ได้".to_string()))?
}

#[tauri::command]
pub async fn connect_wifi(ssid: String, password: Option<String>) -> AppResult<()> {
    tokio::task::spawn_blocking(move || network::connect_wifi(&ssid, password.as_deref()))
        .await
        .map_err(|_| AppError::Network("ไม่สามารถเชื่อมต่อ Wi-Fi ได้".to_string()))?
}

#[tauri::command]
pub async fn disconnect_wifi(ssid: String) -> AppResult<()> {
    tokio::task::spawn_blocking(move || network::disconnect_wifi(&ssid))
        .await
        .map_err(|_| AppError::Network("ไม่สามารถตัดการเชื่อมต่อ Wi-Fi ได้".to_string()))?
}
