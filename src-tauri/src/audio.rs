use serde::Serialize;
use std::collections::HashSet;
use std::process::Command;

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
}

/// Reads current system volume, mute state, and available audio sinks via `wpctl`
/// with a `pactl` fallback on Linux, or `osascript` on macOS (FR-3.2).
pub fn get_audio_status() -> Result<AudioStatus, String> {
    #[cfg(target_os = "macos")]
    {
        return get_audio_status_macos();
    }

    #[cfg(not(target_os = "macos"))]
    {
        if let Ok(status) = get_audio_status_wpctl() {
            return Ok(status);
        }
        get_audio_status_pactl()
    }
}

/// Sets system volume (0..=100) and unmutes via `wpctl`/`pactl` on Linux, or `osascript` on macOS.
pub fn set_volume(volume: u8) -> Result<(), String> {
    let clamped = volume.min(100);

    #[cfg(target_os = "macos")]
    {
        return run_cmd(
            "/usr/bin/osascript",
            &[
                "-e",
                "set volume output muted false",
                "-e",
                &format!("set volume output volume {clamped}"),
            ],
        )
        .map(|_| ());
    }

    #[cfg(not(target_os = "macos"))]
    {
        let scalar = format!("{:.2}", f32::from(clamped) / 100.0);

        if run_cmd("wpctl", &["set-mute", "@DEFAULT_AUDIO_SINK@", "0"]).is_ok()
            && run_cmd("wpctl", &["set-volume", "@DEFAULT_AUDIO_SINK@", &scalar]).is_ok()
        {
            return Ok(());
        }

        let pct = format!("{clamped}%");
        run_cmd("pactl", &["set-sink-mute", "@DEFAULT_SINK@", "0"])?;
        run_cmd("pactl", &["set-sink-volume", "@DEFAULT_SINK@", &pct])?;
        Ok(())
    }
}

/// Sets mute state via `wpctl`/`pactl` on Linux, or `osascript` on macOS.
pub fn set_mute(muted: bool) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        let state = if muted { "true" } else { "false" };
        return run_cmd(
            "/usr/bin/osascript",
            &["-e", &format!("set volume output muted {state}")],
        )
        .map(|_| ());
    }

    #[cfg(not(target_os = "macos"))]
    {
        let flag = if muted { "1" } else { "0" };
        if run_cmd("wpctl", &["set-mute", "@DEFAULT_AUDIO_SINK@", flag]).is_ok() {
            return Ok(());
        }
        run_cmd("pactl", &["set-sink-mute", "@DEFAULT_SINK@", flag])?;
        Ok(())
    }
}

/// Switches the default audio output sink via `wpctl`/`pactl` on Linux, or `SwitchAudioSource` on macOS.
pub fn set_audio_sink(sink_id: &str) -> Result<(), String> {
    let trimmed = sink_id.trim();
    if trimmed.is_empty() {
        return Err("รหัสช่องสัญญาณเสียงว่างเปล่า".to_string());
    }

    #[cfg(target_os = "macos")]
    {
        if trimmed == "macos-default" {
            return Ok(());
        }
        for bin in [
            "SwitchAudioSource",
            "/opt/homebrew/bin/SwitchAudioSource",
            "/usr/local/bin/SwitchAudioSource",
        ] {
            if run_cmd(bin, &["-t", "output", "-s", trimmed]).is_ok() {
                return Ok(());
            }
        }
        return Err(
            "การสลับช่องสัญญาณเสียงบน macOS ต้องติดตั้ง SwitchAudioSource (brew install switchaudio-osx)"
                .to_string(),
        );
    }

    #[cfg(not(target_os = "macos"))]
    {
        if run_cmd("wpctl", &["set-default", trimmed]).is_ok() {
            return Ok(());
        }
        run_cmd("pactl", &["set-default-sink", trimmed])?;
        Ok(())
    }
}

#[cfg(target_os = "macos")]
fn get_audio_status_macos() -> Result<AudioStatus, String> {
    let vol_out = run_cmd("/usr/bin/osascript", &["-e", "get volume settings"])?;
    let (volume, muted) = parse_osascript_volume(&vol_out);

    let mut sinks = Vec::new();
    for bin in [
        "SwitchAudioSource",
        "/opt/homebrew/bin/SwitchAudioSource",
        "/usr/local/bin/SwitchAudioSource",
    ] {
        if let (Ok(all_out), Ok(cur_out)) = (
            run_cmd(bin, &["-a", "-t", "output"]),
            run_cmd(bin, &["-c", "-t", "output"]),
        ) {
            let current = cur_out.trim();
            for line in all_out.lines() {
                let name = line.trim();
                if !name.is_empty() {
                    sinks.push(AudioSink {
                        id: name.to_string(),
                        short: classify_sink_short(name, false),
                        name: name.to_string(),
                        is_default: name == current,
                    });
                }
            }
            break;
        }
    }

    if sinks.is_empty() {
        sinks.push(AudioSink {
            id: "macos-default".to_string(),
            name: "macOS System Audio Output".to_string(),
            short: "Mac".to_string(),
            is_default: true,
        });
    }

    Ok(AudioStatus {
        volume,
        muted,
        sinks,
    })
}

/// Parses `osascript -e "get volume settings"`, e.g.:
/// `output volume:70, input volume:50, alert volume:100, output muted:false`
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub fn parse_osascript_volume(output: &str) -> (u8, bool) {
    let mut volume = 70u8;
    let mut muted = false;
    for part in output.trim().split(',') {
        let kv = part.trim();
        if let Some(val) = kv.strip_prefix("output volume:") {
            if let Ok(parsed) = val.trim().parse::<u16>() {
                volume = parsed.min(100) as u8;
            }
        } else if let Some(val) = kv.strip_prefix("output muted:") {
            muted = val.trim().eq_ignore_ascii_case("true");
        }
    }
    (volume, muted)
}

fn run_cmd(program: &str, args: &[&str]) -> Result<String, String> {
    let output = Command::new(program)
        .args(args)
        // Force C.UTF-8 so decimal separators (0.70) and English keywords (Audio, Sinks:, Mute: yes)
        // remain consistent regardless of the user's Ubuntu display locale (e.g., th_TH.UTF-8),
        // while preserving UTF-8 device names and box-drawing characters.
        .env("LC_ALL", "C.UTF-8")
        .env("LANG", "C.UTF-8")
        .output()
        .map_err(|e| format!("ไม่สามารถเรียกคำสั่ง {program} ได้: {e}"))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        return Err(format!(
            "คำสั่ง {program} ล้มเหลว: {}",
            if stderr.is_empty() {
                output.status.to_string()
            } else {
                stderr
            }
        ));
    }

    Ok(String::from_utf8_lossy(&output.stdout).to_string())
}

#[cfg(not(target_os = "macos"))]
fn get_audio_status_wpctl() -> Result<AudioStatus, String> {
    let vol_out = run_cmd("wpctl", &["get-volume", "@DEFAULT_AUDIO_SINK@"])?;
    let (volume, muted) = parse_wpctl_volume(&vol_out)?;

    let status_out = run_cmd("wpctl", &["status"])?;
    let sinks = parse_wpctl_sinks(&status_out);

    Ok(AudioStatus {
        volume,
        muted,
        sinks,
    })
}

#[cfg(not(target_os = "macos"))]
fn get_audio_status_pactl() -> Result<AudioStatus, String> {
    let vol_out = run_cmd("pactl", &["get-sink-volume", "@DEFAULT_SINK@"])?;
    let mute_out = run_cmd("pactl", &["get-sink-mute", "@DEFAULT_SINK@"])?;
    let default_sink = run_cmd("pactl", &["get-default-sink"])
        .unwrap_or_default()
        .trim()
        .to_string();

    let volume = parse_pactl_volume(&vol_out).unwrap_or(50);
    let muted = mute_out.to_lowercase().contains("yes");

    let mut sinks = if let Ok(full_sinks_out) = run_cmd("pactl", &["list", "sinks"]) {
        parse_pactl_full_sinks(&full_sinks_out, &default_sink)
    } else {
        Vec::new()
    };

    if sinks.is_empty() {
        let sinks_out = run_cmd("pactl", &["list", "short", "sinks"]).unwrap_or_default();
        for line in sinks_out.lines() {
            let parts: Vec<&str> = line.split('\t').collect();
            if parts.len() >= 2 {
                let id = parts[1].trim().to_string();
                if !id.is_empty() {
                    let is_default = id == default_sink;
                    let is_bt = id.to_lowercase().contains("bluez");
                    sinks.push(AudioSink {
                        short: classify_sink_short(&id, is_bt),
                        name: id.clone(),
                        id,
                        is_default,
                    });
                }
            }
        }
    }

    Ok(AudioStatus {
        volume,
        muted,
        sinks,
    })
}

/// Parses `pactl list sinks` to extract both technical `Name:` (as `id`) and human-readable `Description:` (as `name`).
pub fn parse_pactl_full_sinks(output: &str, default_sink: &str) -> Vec<AudioSink> {
    let mut sinks = Vec::new();
    let mut current_id: Option<String> = None;
    let mut current_desc: Option<String> = None;

    let flush_sink =
        |sinks: &mut Vec<AudioSink>, id_opt: Option<String>, desc_opt: Option<String>| {
            if let Some(id) = id_opt {
                let display = desc_opt.filter(|d| !d.is_empty()).unwrap_or_else(|| id.clone());
                let is_bt = id.to_lowercase().contains("bluez");
                let is_default = !default_sink.is_empty() && id == default_sink;
                sinks.push(AudioSink {
                    id,
                    short: classify_sink_short(&display, is_bt),
                    name: display,
                    is_default,
                });
            }
        };

    for line in output.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("Sink #") {
            flush_sink(&mut sinks, current_id.take(), current_desc.take());
        } else if let Some(rest) = trimmed.strip_prefix("Name:") {
            current_id = Some(rest.trim().to_string());
        } else if let Some(rest) = trimmed.strip_prefix("Description:") {
            current_desc = Some(rest.trim().to_string());
        }
    }
    flush_sink(&mut sinks, current_id.take(), current_desc.take());

    if !sinks.is_empty() && !sinks.iter().any(|s| s.is_default) {
        sinks[0].is_default = true;
    }

    sinks
}

/// Parses `wpctl get-volume @DEFAULT_AUDIO_SINK@` output, e.g.:
/// `Volume: 0.70` or `Volume: 0.70 [MUTED]`.
pub fn parse_wpctl_volume(output: &str) -> Result<(u8, bool), String> {
    let trimmed = output.trim();
    let muted = trimmed.contains("[MUTED]");

    let value_str = trimmed
        .split_whitespace()
        .find_map(|tok| tok.parse::<f32>().ok())
        .ok_or_else(|| format!("ไม่สามารถอ่านค่าระดับเสียงจาก wpctl ได้: {trimmed}"))?;

    let pct = (value_str * 100.0).round().clamp(0.0, 100.0) as u8;
    Ok((pct, muted))
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum AudioSubsection {
    None,
    Devices,
    Sinks,
}

/// Parses the `Sinks:` section under `Audio` from `wpctl status` output,
/// cross-referencing `[bluez5]` entries from `Devices:` so Bluetooth speakers
/// without "Bluetooth" in their marketing name (e.g. `HK Onyx Studio 7`) are labeled `Bluetooth`.
pub fn parse_wpctl_sinks(output: &str) -> Vec<AudioSink> {
    let mut sinks = Vec::new();
    let mut bluetooth_device_names: HashSet<String> = HashSet::new();
    let mut in_audio = false;
    let mut subsection = AudioSubsection::None;

    for raw_line in output.lines() {
        let trimmed = raw_line.trim();
        if trimmed == "Audio" {
            in_audio = true;
            subsection = AudioSubsection::None;
            continue;
        }

        // Any subsequent top-level section header (no leading indentation/tree chars, e.g. "Video", "Settings")
        // terminates the Audio block so `Video -> Sinks:` never pollutes audio sinks.
        if in_audio
            && !trimmed.is_empty()
            && !raw_line.starts_with(|c: char| c.is_whitespace() || matches!(c, '│' | '├' | '└' | '─' | '|'))
        {
            break;
        }
        if !in_audio {
            continue;
        }

        // Strip tree-drawing characters (│, ├, └, ─) and whitespace
        let cleaned = raw_line.trim_start_matches(['│', '├', '└', '─', '|', ' ', '\t']);

        if cleaned.starts_with("Devices:") {
            subsection = AudioSubsection::Devices;
            continue;
        }
        if cleaned.starts_with("Sinks:") {
            subsection = AudioSubsection::Sinks;
            continue;
        }
        if cleaned.is_empty()
            || cleaned.starts_with("Sources:")
            || cleaned.starts_with("Filters:")
            || cleaned.starts_with("Streams:")
            || cleaned.starts_with("Endpoints:")
        {
            subsection = AudioSubsection::None;
            continue;
        }

        match subsection {
            AudioSubsection::None => {}
            AudioSubsection::Devices => {
                // Example: `96. HK Onyx Studio 7                    [bluez5]`
                let rest = cleaned.strip_prefix('*').map_or(cleaned, str::trim_start);
                if let Some((_id, name_and_driver)) = rest.split_once('.') {
                    if let Some(bracket_idx) = name_and_driver.rfind('[') {
                        let driver = name_and_driver[bracket_idx..].to_lowercase();
                        if driver.contains("bluez") || driver.contains("bluetooth") {
                            let dev_name = name_and_driver[..bracket_idx].trim().to_lowercase();
                            if !dev_name.is_empty() {
                                bluetooth_device_names.insert(dev_name);
                            }
                        }
                    }
                }
            }
            AudioSubsection::Sinks => {
                let (is_default, rest) = if let Some(after_star) = cleaned.strip_prefix('*') {
                    (true, after_star.trim_start())
                } else {
                    (false, cleaned)
                };

                let Some((id_part, name_part)) = rest.split_once('.') else {
                    continue;
                };

                let id = id_part.trim();
                if id.is_empty() || !id.chars().all(|c| c.is_ascii_digit()) {
                    continue;
                }

                // Strip trailing "[vol: 0.70]" or "[vol: 0.70 MUTED]"
                let name = match name_part.rfind("[vol:") {
                    Some(idx) => name_part[..idx].trim(),
                    None => name_part.trim(),
                };

                if !name.is_empty() {
                    let lower_name = name.to_lowercase();
                    let is_bt = bluetooth_device_names
                        .iter()
                        .any(|bt_name| lower_name == *bt_name || lower_name.starts_with(bt_name));
                    sinks.push(AudioSink {
                        id: id.to_string(),
                        short: classify_sink_short(name, is_bt),
                        name: name.to_string(),
                        is_default,
                    });
                }
            }
        }
    }

    sinks
}

#[cfg_attr(target_os = "macos", allow(dead_code))]
fn parse_pactl_volume(output: &str) -> Option<u8> {
    for tok in output.split_whitespace() {
        if let Some(num_str) = tok.strip_suffix('%') {
            if let Ok(val) = num_str.parse::<u16>() {
                return Some(val.min(100) as u8);
            }
        }
    }
    None
}

/// Produces a concise label for the topbar audio pill (e.g., `HDMI`, `Speakers`, `Bluetooth`).
fn classify_sink_short(name: &str, is_bluetooth_device: bool) -> String {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_wpctl_volume_normal_and_muted() {
        assert_eq!(parse_wpctl_volume("Volume: 0.70\n").unwrap(), (70, false));
        assert_eq!(parse_wpctl_volume("Volume: 0.19\n").unwrap(), (19, false));
        assert_eq!(
            parse_wpctl_volume("Volume: 0.45 [MUTED]\n").unwrap(),
            (45, true)
        );
        assert_eq!(parse_wpctl_volume("Volume: 1.25").unwrap(), (100, false));
        assert!(parse_wpctl_volume("invalid output").is_err());
    }

    #[test]
    fn parses_wpctl_status_sinks_accurately() {
        let sample = r#"
PipeWire 'pipewire-0' [1.0.5, user@host, cookie:12345]

Audio
 ├─ Devices:
 │      42. Built-in Audio                      [alsa]
 │
 ├─ Sinks:
 │  *   48. HDMI / DisplayPort — Living Room TV [vol: 0.70]
 │      52. Built-in Audio Analog Stereo        [vol: 0.55 MUTED]
 │      61. Bluetooth Soundbar                  [vol: 0.80]
 │
 ├─ Sources:
 │  *   53. Built-in Audio Microphone           [vol: 1.00]
 │
 └─ Streams:

Video
 └─ Sinks:
        99. Dummy Video Sink
"#;

        let sinks = parse_wpctl_sinks(sample);
        assert_eq!(sinks.len(), 3);

        assert_eq!(sinks[0].id, "48");
        assert_eq!(sinks[0].name, "HDMI / DisplayPort — Living Room TV");
        assert_eq!(sinks[0].short, "HDMI");
        assert!(sinks[0].is_default);

        assert_eq!(sinks[1].id, "52");
        assert_eq!(sinks[1].name, "Built-in Audio Analog Stereo");
        assert_eq!(sinks[1].short, "Speakers");
        assert!(!sinks[1].is_default);

        assert_eq!(sinks[2].id, "61");
        assert_eq!(sinks[2].name, "Bluetooth Soundbar");
        assert_eq!(sinks[2].short, "Soundbar");
        assert!(!sinks[2].is_default);
    }

    #[test]
    fn parses_real_ubuntu_pipewire_1_6_output_with_bluez_and_multi_hdmi() {
        let real_machine_output = r#"PipeWire 'pipewire-0' [1.6.2, phatysd@PhatYSD, cookie:3117948241]
 └─ Clients:
        33. WirePlumber                         [1.6.2, phatysd@PhatYSD, pid:5616]

Audio
 ├─ Devices:
 │      51. Comet Lake PCH-LP cAVS              [alsa]
 │      96. HK Onyx Studio 7                    [bluez5]
 │  
 ├─ Sinks:
 │      55. Comet Lake PCH-LP cAVS HDMI / DisplayPort 3 Output [vol: 1.00]
 │      56. Comet Lake PCH-LP cAVS HDMI / DisplayPort 2 Output [vol: 1.00]
 │      57. Comet Lake PCH-LP cAVS HDMI / DisplayPort 1 Output [vol: 0.62]
 │      58. Comet Lake PCH-LP cAVS Speakers     [vol: 0.29]
 │  *   88. HK Onyx Studio 7                    [vol: 0.19]
 │  
 ├─ Sources:
 │  *   59. Comet Lake PCH-LP cAVS Digital Microphone [vol: 2.00]
 │      60. Comet Lake PCH-LP cAVS Headset Microphone [vol: 1.00]
 │  
 ├─ Filters:
 │  
 └─ Streams:
       101. Firefox                                                     
            100. output_FL       > HK Onyx Studio 7:playback_FL	[init]

Video
 ├─ Devices:
 │      40. HD Camera: HD Camera                [libcamera]
 │  
 ├─ Sinks:
 │  
 ├─ Sources:
 │  *   79. HD Camera (V4L2)                   
"#;

        let sinks = parse_wpctl_sinks(real_machine_output);
        assert_eq!(sinks.len(), 5);

        assert_eq!(sinks[0].id, "55");
        assert_eq!(sinks[0].short, "HDMI");
        assert!(!sinks[0].is_default);

        assert_eq!(sinks[3].id, "58");
        assert_eq!(sinks[3].name, "Comet Lake PCH-LP cAVS Speakers");
        assert_eq!(sinks[3].short, "Speakers");
        assert!(!sinks[3].is_default);

        // Matched `[bluez5]` from Devices -> labeled `Bluetooth` instead of awkward truncation!
        assert_eq!(sinks[4].id, "88");
        assert_eq!(sinks[4].name, "HK Onyx Studio 7");
        assert_eq!(sinks[4].short, "Bluetooth");
        assert!(sinks[4].is_default);
    }

    #[test]
    fn parses_pactl_full_sinks_descriptions_and_default() {
        let pactl_sample = r#"Sink #57
	State: SUSPENDED
	Name: alsa_output.pci-0000_00_1f.3-platform-sof-essx8336.HiFi__HDMI1__sink
	Description: Comet Lake PCH-LP cAVS HDMI / DisplayPort 1 Output
	Mute: no
Sink #86505
	State: RUNNING
	Name: bluez_output.78_5E_A2_4B_49_D2.1
	Description: HK Onyx Studio 7
	Mute: no
"#;
        let sinks = parse_pactl_full_sinks(pactl_sample, "bluez_output.78_5E_A2_4B_49_D2.1");
        assert_eq!(sinks.len(), 2);
        assert_eq!(sinks[0].name, "Comet Lake PCH-LP cAVS HDMI / DisplayPort 1 Output");
        assert_eq!(sinks[0].short, "HDMI");
        assert!(!sinks[0].is_default);

        assert_eq!(sinks[1].id, "bluez_output.78_5E_A2_4B_49_D2.1");
        assert_eq!(sinks[1].name, "HK Onyx Studio 7");
        assert_eq!(sinks[1].short, "Bluetooth");
        assert!(sinks[1].is_default);
    }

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
                }]
            })
        );
    }

    #[test]
    fn parses_macos_osascript_volume_settings() {
        assert_eq!(
            parse_osascript_volume(
                "output volume:65, input volume:50, alert volume:100, output muted:false\n"
            ),
            (65, false)
        );
        assert_eq!(
            parse_osascript_volume(
                "output volume:0, input volume:50, alert volume:100, output muted:true\n"
            ),
            (0, true)
        );
    }
}
