use crate::config::MAX_PAD_HUD_TEXT_LEN;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

pub const GAME_INPUT_EVENT: &str = "game-input";
pub const GAME_PLAYERS_EVENT: &str = "game-players";

/// Whitelisted gamepad buttons.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PadButton {
    Up,
    Down,
    Left,
    Right,
    A,
    B,
    X,
    Y,
    Start,
}

/// Messages accepted from a phone gamepad (strict, unknown fields rejected).
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum PadClientMessage {
    Button { button: PadButton, pressed: bool },
    Axis { x: f32, y: f32 },
}

impl PadClientMessage {
    pub fn is_axis(&self) -> bool {
        matches!(self, Self::Axis { .. })
    }
}

#[derive(Debug, Deserialize)]
pub struct PadWsQuery {
    #[serde(default)]
    pub t: String,
    /// Requested slot (1-based); 0/absent = first free slot.
    #[serde(default)]
    pub s: u8,
}

/// Event emitted to the Game Host WebView (`game-input`).
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GameInputPayload {
    pub slot: u8,
    pub kind: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub button: Option<PadButton>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pressed: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub x: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub y: Option<f32>,
}

/// Clamps an axis value to `[-1, 1]` with 2-decimal quantization; NaN/inf -> 0.
pub fn clamp_axis(v: f32) -> f32 {
    if !v.is_finite() {
        return 0.0;
    }
    (v.clamp(-1.0, 1.0) * 100.0).round() / 100.0
}

impl GameInputPayload {
    pub fn from_pad(slot: u8, msg: PadClientMessage) -> Option<Self> {
        Some(match msg {
            PadClientMessage::Button { button, pressed } => Self {
                slot,
                kind: "button",
                button: Some(button),
                pressed: Some(pressed),
                x: None,
                y: None,
            },
            PadClientMessage::Axis { x, y } => Self {
                slot,
                kind: "axis",
                button: None,
                pressed: None,
                x: Some(clamp_axis(x)),
                y: Some(clamp_axis(y)),
            },
        })
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GamePlayerSlot {
    pub slot: u8,
    pub connected: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GamePlayersPayload {
    pub game_id: Option<String>,
    pub players: Vec<GamePlayerSlot>,
}

/// Live status pill shown on a player's phone gamepad topbar.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PadHudState {
    #[serde(default)]
    pub text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub accent: Option<String>,
}

impl PadHudState {
    pub fn sanitize(text: String, accent: Option<String>) -> Self {
        let clean_text: String = text
            .chars()
            .filter(|c| !c.is_control())
            .take(MAX_PAD_HUD_TEXT_LEN)
            .collect();
        let clean_accent = accent.and_then(|raw| {
            let trimmed = raw.trim();
            let bytes = trimmed.as_bytes();
            if bytes.len() == 7
                && bytes[0] == b'#'
                && bytes[1..].iter().all(|b| b.is_ascii_hexdigit())
            {
                Some(trimmed.to_ascii_lowercase())
            } else {
                None
            }
        });
        Self {
            text: clean_text.trim().to_string(),
            accent: clean_accent,
        }
    }
}

/// Join info returned to the frontend lobby.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GameJoinSlot {
    pub slot: u8,
    pub url: String,
    pub qr_svg: String,
    pub connected: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GameSessionInfo {
    pub game: super::registry::GameManifest,
    /// Loopback-only URL of the game entry for the sandboxed host iframe.
    pub game_url: String,
    /// Exact origin used for `postMessage` target/source validation.
    pub game_origin: String,
    pub slots: Vec<GameJoinSlot>,
    #[serde(default)]
    pub save_data: Map<String, Value>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_unknown_types_fields_and_buttons() {
        assert!(serde_json::from_str::<PadClientMessage>(r#"{"type":"button","button":"a","pressed":true}"#).is_ok());
        assert!(serde_json::from_str::<PadClientMessage>(r#"{"type":"button","button":"z","pressed":true}"#).is_err());
        assert!(serde_json::from_str::<PadClientMessage>(r#"{"type":"axis","x":1,"y":0,"evil":1}"#).is_err());
        assert!(serde_json::from_str::<PadClientMessage>(r#"{"type":"exec"}"#).is_err());
    }

    #[test]
    fn clamps_axis() {
        assert_eq!(clamp_axis(5.0), 1.0);
        assert_eq!(clamp_axis(f32::NAN), 0.0);
        assert_eq!(clamp_axis(-0.123), -0.12);
    }
}
