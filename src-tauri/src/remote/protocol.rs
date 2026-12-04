use crate::config::{MOUSE_MOVE_DELTA_CLAMP, MOUSE_SCROLL_DELTA_CLAMP};
use serde::{Deserialize, Serialize};

pub const REMOTE_CLIENTS_CHANGED_EVENT: &str = "remote-clients-changed";
pub const REMOTE_INFO_CHANGED_EVENT: &str = "remote-info-changed";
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
    Music,
}

impl LaunchAppId {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Youtube => "youtube",
            Self::Netflix => "netflix",
            Self::Music => "music",
        }
    }
}

/// Strictly typed mouse buttons accepted over the Mobile Remote WebSocket.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum MouseButton {
    Left,
    Right,
}

/// Strict client-to-server WebSocket command protocol (no raw strings for keys, buttons, or apps).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ClientMessage {
    Nav {
        key: NavKey,
    },
    Volume {
        delta: i32,
    },
    MuteToggle,
    SettingsToggle,
    TextInput {
        text: String,
    },
    Launch {
        #[serde(rename = "appId")]
        app_id: LaunchAppId,
    },
    MouseMove {
        dx: i16,
        dy: i16,
    },
    MouseClick {
        button: MouseButton,
    },
    MouseScroll {
        dy: i16,
    },
}

impl ClientMessage {
    /// Returns `true` for high-frequency trackpad stream messages (`mouse_move`, `mouse_scroll`)
    /// that use a dedicated per-client rate limiter bucket independent of discrete key commands.
    pub fn is_pointer_stream(&self) -> bool {
        matches!(self, Self::MouseMove { .. } | Self::MouseScroll { .. })
    }
}

/// Clamps relative pointer motion deltas to safe bounds (`-250..=250` per event).
pub fn clamp_mouse_delta(dx: i16, dy: i16) -> (i16, i16) {
    (
        dx.clamp(-MOUSE_MOVE_DELTA_CLAMP, MOUSE_MOVE_DELTA_CLAMP),
        dy.clamp(-MOUSE_MOVE_DELTA_CLAMP, MOUSE_MOVE_DELTA_CLAMP),
    )
}

/// Clamps vertical scroll wheel steps to safe bounds (`-15..=15` per event).
pub fn clamp_mouse_scroll(dy: i16) -> i16 {
    dy.clamp(-MOUSE_SCROLL_DELTA_CLAMP, MOUSE_SCROLL_DELTA_CLAMP)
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
    pub public_url: Option<String>,
    pub local_url: String,
    pub tunnel_provider: Option<String>,
    pub tunnel_status: String,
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
    #[serde(default)]
    pub settings_open: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteStateMessage {
    #[serde(rename = "type")]
    pub msg_type: &'static str,
    pub active_app: Option<String>,
    pub volume: u8,
    pub muted: bool,
    pub settings_open: bool,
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

        let launch_music: ClientMessage =
            serde_json::from_str(r#"{"type":"launch","appId":"music"}"#).unwrap();
        assert_eq!(
            launch_music,
            ClientMessage::Launch {
                app_id: LaunchAppId::Music
            }
        );
        assert_eq!(LaunchAppId::Music.as_str(), "music");

        let mmove: ClientMessage =
            serde_json::from_str(r#"{"type":"mouse_move","dx":18,"dy":-24}"#).unwrap();
        assert_eq!(mmove, ClientMessage::MouseMove { dx: 18, dy: -24 });
        assert!(mmove.is_pointer_stream());

        let mclick: ClientMessage =
            serde_json::from_str(r#"{"type":"mouse_click","button":"left"}"#).unwrap();
        assert_eq!(
            mclick,
            ClientMessage::MouseClick {
                button: MouseButton::Left
            }
        );
        assert!(!mclick.is_pointer_stream());

        let mscroll: ClientMessage =
            serde_json::from_str(r#"{"type":"mouse_scroll","dy":3}"#).unwrap();
        assert_eq!(mscroll, ClientMessage::MouseScroll { dy: 3 });
        assert!(mscroll.is_pointer_stream());

        let settings: ClientMessage =
            serde_json::from_str(r#"{"type":"settings_toggle"}"#).unwrap();
        assert_eq!(settings, ClientMessage::SettingsToggle);
        assert!(!settings.is_pointer_stream());

        let text_in: ClientMessage =
            serde_json::from_str(r#"{"type":"text_input","text":"WifiPass123"}"#).unwrap();
        assert_eq!(
            text_in,
            ClientMessage::TextInput {
                text: "WifiPass123".to_string()
            }
        );
        assert!(!text_in.is_pointer_stream());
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
        assert!(serde_json::from_str::<ClientMessage>(
            r#"{"type":"mouse_click","button":"middle"}"#
        )
        .is_err());
        assert!(serde_json::from_str::<ClientMessage>(
            r#"{"type":"mouse_move","dx":99999,"dy":0}"#
        )
        .is_err());
        assert!(serde_json::from_str::<ClientMessage>(r#"{"type":"exec","cmd":"id"}"#).is_err());
    }

    #[test]
    fn mouse_clamping_enforces_safe_bounds() {
        assert_eq!(clamp_mouse_delta(12, -34), (12, -34));
        assert_eq!(clamp_mouse_delta(1000, -1000), (250, -250));
        assert_eq!(clamp_mouse_delta(i16::MAX, i16::MIN), (250, -250));

        assert_eq!(clamp_mouse_scroll(0), 0);
        assert_eq!(clamp_mouse_scroll(5), 5);
        assert_eq!(clamp_mouse_scroll(-5), -5);
        assert_eq!(clamp_mouse_scroll(100), 15);
        assert_eq!(clamp_mouse_scroll(-100), -15);
        assert_eq!(clamp_mouse_scroll(i16::MAX), 15);
        assert_eq!(clamp_mouse_scroll(i16::MIN), -15);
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
