use crate::bluetooth::{self, BluetoothStatus};
use crate::error::{AppError, AppResult};

#[tauri::command]
pub async fn get_bluetooth_status() -> AppResult<BluetoothStatus> {
    tokio::task::spawn_blocking(bluetooth::get_bluetooth_status)
        .await
        .map_err(|_| AppError::Bluetooth("ไม่สามารถอ่านสถานะ Bluetooth ได้".to_string()))?
}

#[tauri::command]
pub async fn set_bluetooth_power(powered: bool) -> AppResult<()> {
    tokio::task::spawn_blocking(move || bluetooth::set_bluetooth_power(powered))
        .await
        .map_err(|_| AppError::Bluetooth("ไม่สามารถเปลี่ยนสถานะ Bluetooth ได้".to_string()))?
}

#[tauri::command]
pub async fn scan_bluetooth_devices() -> AppResult<BluetoothStatus> {
    tokio::task::spawn_blocking(bluetooth::scan_bluetooth_devices)
        .await
        .map_err(|_| AppError::Bluetooth("ไม่สามารถสแกนอุปกรณ์ Bluetooth ได้".to_string()))?
}

#[tauri::command]
pub async fn connect_bluetooth_device(mac: String) -> AppResult<()> {
    tokio::task::spawn_blocking(move || bluetooth::connect_bluetooth_device(&mac))
        .await
        .map_err(|_| AppError::Bluetooth("ไม่สามารถเชื่อมต่ออุปกรณ์ Bluetooth ได้".to_string()))?
}

#[tauri::command]
pub async fn disconnect_bluetooth_device(mac: String) -> AppResult<()> {
    tokio::task::spawn_blocking(move || bluetooth::disconnect_bluetooth_device(&mac))
        .await
        .map_err(|_| {
            AppError::Bluetooth("ไม่สามารถตัดการเชื่อมต่ออุปกรณ์ Bluetooth ได้".to_string())
        })?
}
