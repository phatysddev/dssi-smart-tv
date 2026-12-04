use serde::{Serialize, Serializer};
use std::fmt;

/// Unified application error type for the DSSI Smart TV backend.
///
/// Errors serialized across Tauri IPC emit only safe, user-facing messages
/// without exposing internal stack traces, raw OS error codes, or filesystem paths.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AppError {
    InvalidInput(String),
    NotFound(String),
    Config(String),
    Process(String),
    Audio(String),
    Network(String),
    Bluetooth(String),
    RemoteDisabled,
    RemoteUnavailable,
    Remote(String),
}

pub type AppResult<T> = Result<T, AppError>;

impl AppError {
    /// Returns a safe, sanitized user-facing error message suitable for Tauri IPC.
    pub fn to_user_message(&self) -> String {
        match self {
            Self::InvalidInput(msg)
            | Self::NotFound(msg)
            | Self::Config(msg)
            | Self::Process(msg)
            | Self::Audio(msg)
            | Self::Network(msg)
            | Self::Bluetooth(msg)
            | Self::Remote(msg) => msg.clone(),
            Self::RemoteDisabled => "ฟีเจอร์รีโมทมือถือถูกปิดใช้งานผ่านการตั้งค่าระบบ".to_string(),
            Self::RemoteUnavailable => "เซิร์ฟเวอร์รีโมทมือถือยังไม่พร้อมใช้งาน".to_string(),
        }
    }
}

impl fmt::Display for AppError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.to_user_message())
    }
}

impl std::error::Error for AppError {}

impl Serialize for AppError {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        serializer.serialize_str(&self.to_user_message())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn app_error_serializes_to_plain_user_facing_string() {
        let err = AppError::RemoteUnavailable;
        let json = serde_json::to_value(&err).unwrap();
        assert_eq!(json, serde_json::json!("เซิร์ฟเวอร์รีโมทมือถือยังไม่พร้อมใช้งาน"));

        let disabled = AppError::RemoteDisabled;
        assert_eq!(
            serde_json::to_value(&disabled).unwrap(),
            serde_json::json!("ฟีเจอร์รีโมทมือถือถูกปิดใช้งานผ่านการตั้งค่าระบบ")
        );
    }
}
