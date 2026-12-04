use serde::Serialize;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AudioSink {
    pub id: String,
    pub name: String,
    pub short: String,
    pub is_default: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AudioStatus {
    pub volume: u8,
    pub muted: bool,
    pub sinks: Vec<AudioSink>,
    pub input_volume: u8,
    pub input_muted: bool,
    pub sources: Vec<AudioSink>,
}

/// Produces a concise label for the topbar audio pill (e.g., `HDMI`, `Speakers`, `Bluetooth`).
pub fn classify_sink_short(name: &str, is_bluetooth_device: bool) -> String {
    let lower = name.to_lowercase();
    if lower.contains("hdmi") || lower.contains("displayport") || lower.contains("dp-") {
        return "HDMI".to_string();
    }
    if lower.contains("soundbar") {
        return "Soundbar".to_string();
    }
    if lower.contains("headphone") || lower.contains("headset") || lower.contains("earbud") {
        return "Headphones".to_string();
    }
    if is_bluetooth_device || lower.contains("bluetooth") || lower.contains("bluez") {
        return "Bluetooth".to_string();
    }
    if lower.contains("usb") || lower.contains("spdif") || lower.contains("iec958") {
        return "Digital".to_string();
    }
    if lower.contains("speaker")
        || lower.contains("built-in")
        || lower.contains("analog")
        || lower.contains("internal")
        || lower.contains("ลำโพง")
    {
        return "Speakers".to_string();
    }

    let char_count = name.chars().count();
    if char_count <= 14 {
        return name.trim().to_string();
    }
    let truncated: String = name.chars().take(12).collect();
    format!("{}…", truncated.trim_end())
}

/// Produces a concise label for audio input devices (e.g., `Headset`, `Bluetooth`, `USB Mic`, `Built-in Mic`).
#[cfg_attr(target_os = "macos", allow(dead_code))]
pub fn classify_source_short(name: &str, is_bluetooth_device: bool) -> String {
    let lower = name.to_lowercase();
    if lower.contains("headset") || lower.contains("handsfree") {
        return "Headset".to_string();
    }
    if is_bluetooth_device || lower.contains("bluetooth") || lower.contains("bluez") {
        return "Bluetooth".to_string();
    }
    if lower.contains("usb") {
        return "USB Mic".to_string();
    }
    if lower.contains("webcam") || lower.contains("camera") {
        return "Webcam".to_string();
    }
    if lower.contains("digital")
        || lower.contains("built-in")
        || lower.contains("internal")
        || lower.contains("analog")
        || lower.contains("microphone")
        || lower.contains("mic")
    {
        return "Built-in Mic".to_string();
    }

    let char_count = name.chars().count();
    if char_count <= 14 {
        return name.trim().to_string();
    }
    let truncated: String = name.chars().take(12).collect();
    format!("{}…", truncated.trim_end())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn audio_status_serializes_to_expected_camel_case_ipc_contract() {
        let status = AudioStatus {
            volume: 65,
            muted: false,
            sinks: vec![AudioSink {
                id: "55".to_string(),
                name: "HDMI Output".to_string(),
                short: "HDMI".to_string(),
                is_default: true,
            }],
            input_volume: 80,
            input_muted: false,
            sources: vec![AudioSink {
                id: "59".to_string(),
                name: "Built-in Digital Microphone".to_string(),
                short: "Built-in Mic".to_string(),
                is_default: true,
            }],
        };
        let val = serde_json::to_value(&status).unwrap();
        assert_eq!(
            val,
            serde_json::json!({
                "volume": 65,
                "muted": false,
                "sinks": [{
                    "id": "55",
                    "name": "HDMI Output",
                    "short": "HDMI",
                    "isDefault": true
                }],
                "inputVolume": 80,
                "inputMuted": false,
                "sources": [{
                    "id": "59",
                    "name": "Built-in Digital Microphone",
                    "short": "Built-in Mic",
                    "isDefault": true
                }]
            })
        );
    }
}
