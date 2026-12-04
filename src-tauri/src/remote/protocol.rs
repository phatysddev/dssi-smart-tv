use serde::{Deserialize, Serialize};

pub const REMOTE_CLIENTS_CHANGED_EVENT: &str = "remote-clients-changed";
pub const REMOTE_COMMAND_EVENT: &str = "remote-command";
pub const AUDIO_STATE_CHANGED_EVENT: &str = "audio-state-changed";

/// Strictly typed navigation & media keys accepted over the Mobile Remote WebSocket.
/// Unknown strings are rejected at Serde deserialization time before reaching any OS router.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum NavKey {
    Up,
    Down,
    Left,
    Right,
    Select,
    Back,
    Home,
    PlayPause,
}

/// Strictly typed streaming app IDs accepted over the Mobile Remote WebSocket.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum LaunchAppId {
    Youtube,
    Netflix,
}

impl LaunchAppId {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Youtube => "youtube",
            Self::Netflix => "netflix",
        }
    }
}

/// Strict client-to-server WebSocket command protocol (no raw strings for keys or apps).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ClientMessage {
    Nav {
        key: NavKey,
    },
    Volume {
        delta: i32,
    },
    MuteToggle,
    Launch {
        #[serde(rename = "appId")]
        app_id: LaunchAppId,
    },
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RemoteServerInfo {
    pub url: String,
    pub qr_svg: String,
    pub ip: String,
    pub port: u16,
    pub token: String,
    pub connected_count: usize,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteClientsChangedPayload {
    pub connected_count: usize,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteCommandPayload {
    pub action: NavKey,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RemoteStateSnapshot {
    pub active_app: Option<String>,
    pub volume: u8,
    pub muted: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteStateMessage {
    #[serde(rename = "type")]
    pub msg_type: &'static str,
    pub active_app: Option<String>,
    pub volume: u8,
    pub muted: bool,
    pub connected_count: usize,
}

#[derive(Debug, Deserialize)]
pub struct WsQuery {
    #[serde(default)]
    pub t: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn client_message_parses_valid_typed_commands() {
        let nav: ClientMessage = serde_json::from_str(r#"{"type":"nav","key":"play_pause"}"#).unwrap();
        assert_eq!(nav, ClientMessage::Nav { key: NavKey::PlayPause });

        let vol: ClientMessage = serde_json::from_str(r#"{"type":"volume","delta":-5}"#).unwrap();
        assert_eq!(vol, ClientMessage::Volume { delta: -5 });

        let mute: ClientMessage = serde_json::from_str(r#"{"type":"mute_toggle"}"#).unwrap();
        assert_eq!(mute, ClientMessage::MuteToggle);

        let launch: ClientMessage =
            serde_json::from_str(r#"{"type":"launch","appId":"netflix"}"#).unwrap();
        assert_eq!(
            launch,
            ClientMessage::Launch {
                app_id: LaunchAppId::Netflix
            }
        );
    }

    #[test]
    fn client_message_rejects_arbitrary_or_malicious_key_and_app_strings() {
        assert!(serde_json::from_str::<ClientMessage>(
            r#"{"type":"nav","key":"Return; rm -rf /"}"#
        )
        .is_err());
        assert!(serde_json::from_str::<ClientMessage>(
            r#"{"type":"nav","key":"--clearmodifiers"}"#
        )
        .is_err());
        assert!(serde_json::from_str::<ClientMessage>(
            r#"{"type":"launch","appId":"chromium"}"#
        )
        .is_err());
        assert!(serde_json::from_str::<ClientMessage>(r#"{"type":"exec","cmd":"id"}"#).is_err());
    }

    #[test]
    fn remote_command_payload_serializes_action_as_snake_case() {
        let payload = RemoteCommandPayload {
            action: NavKey::PlayPause,
        };
        assert_eq!(
            serde_json::to_value(&payload).unwrap(),
            serde_json::json!({ "action": "play_pause" })
        );
    }
}
