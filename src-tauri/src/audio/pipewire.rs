#[cfg(not(target_os = "macos"))]
use super::run_cmd;
use super::types::{classify_sink_short, classify_source_short, AudioSink};
#[cfg(not(target_os = "macos"))]
use super::types::AudioStatus;
use crate::error::{AppError, AppResult};
use std::collections::HashSet;

#[cfg(not(target_os = "macos"))]
pub fn get_audio_status() -> AppResult<AudioStatus> {
    let vol_out = run_cmd("wpctl", &["get-volume", "@DEFAULT_AUDIO_SINK@"])?;
    let (volume, muted) = parse_wpctl_volume(&vol_out)?;

    let (input_volume, input_muted) = run_cmd("wpctl", &["get-volume", "@DEFAULT_AUDIO_SOURCE@"])
        .ok()
        .and_then(|out| parse_wpctl_volume(&out).ok())
        .unwrap_or((0, true));

    let status_out = run_cmd("wpctl", &["status"])?;
    let (sinks, sources) = parse_wpctl_status_nodes(&status_out);

    Ok(AudioStatus {
        volume,
        muted,
        sinks,
        input_volume,
        input_muted,
        sources,
    })
}

#[cfg(not(target_os = "macos"))]
pub fn set_volume(clamped: u8) -> AppResult<()> {
    let scalar = format!("{:.2}", f32::from(clamped) / 100.0);
    run_cmd("wpctl", &["set-mute", "@DEFAULT_AUDIO_SINK@", "0"])?;
    run_cmd("wpctl", &["set-volume", "@DEFAULT_AUDIO_SINK@", &scalar])?;
    Ok(())
}

#[cfg(not(target_os = "macos"))]
pub fn set_mute(muted: bool) -> AppResult<()> {
    let flag = if muted { "1" } else { "0" };
    run_cmd("wpctl", &["set-mute", "@DEFAULT_AUDIO_SINK@", flag])?;
    Ok(())
}

#[cfg(not(target_os = "macos"))]
pub fn set_audio_sink(sink_id: &str) -> AppResult<()> {
    run_cmd("wpctl", &["set-default", sink_id])?;
    Ok(())
}

#[cfg(not(target_os = "macos"))]
pub fn set_input_volume(clamped: u8) -> AppResult<()> {
    let scalar = format!("{:.2}", f32::from(clamped) / 100.0);
    run_cmd("wpctl", &["set-mute", "@DEFAULT_AUDIO_SOURCE@", "0"])?;
    run_cmd("wpctl", &["set-volume", "@DEFAULT_AUDIO_SOURCE@", &scalar])?;
    Ok(())
}

#[cfg(not(target_os = "macos"))]
pub fn set_input_mute(muted: bool) -> AppResult<()> {
    let flag = if muted { "1" } else { "0" };
    run_cmd("wpctl", &["set-mute", "@DEFAULT_AUDIO_SOURCE@", flag])?;
    Ok(())
}

#[cfg(not(target_os = "macos"))]
pub fn set_audio_source(source_id: &str) -> AppResult<()> {
    run_cmd("wpctl", &["set-default", source_id])?;
    Ok(())
}

/// Parses `wpctl get-volume @DEFAULT_AUDIO_SINK@` output, e.g.:
/// `Volume: 0.70` or `Volume: 0.70 [MUTED]`.
#[cfg_attr(target_os = "macos", allow(dead_code))]
pub fn parse_wpctl_volume(output: &str) -> AppResult<(u8, bool)> {
    let trimmed = output.trim();
    let muted = trimmed.contains("[MUTED]");

    let value_str = trimmed
        .split_whitespace()
        .find_map(|tok| tok.parse::<f32>().ok())
        .ok_or_else(|| {
            AppError::Audio("ไม่สามารถอ่านค่าระดับเสียงจากระบบ PipeWire ได้".to_string())
        })?;

    let pct = (value_str * 100.0).round().clamp(0.0, 100.0) as u8;
    Ok((pct, muted))
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum AudioSubsection {
    None,
    Devices,
    Sinks,
    Sources,
}

fn parse_wpctl_node_line(
    cleaned: &str,
    bluetooth_device_names: &HashSet<String>,
    is_source: bool,
) -> Option<AudioSink> {
    let (is_default, rest) = if let Some(after_star) = cleaned.strip_prefix('*') {
        (true, after_star.trim_start())
    } else {
        (false, cleaned)
    };

    let (id_part, name_part) = rest.split_once('.')?;
    let id = id_part.trim();
    if id.is_empty() || !id.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }

    // Strip trailing "[vol: 0.70]" or "[vol: 0.70 MUTED]"
    let name = match name_part.rfind("[vol:") {
        Some(idx) => name_part[..idx].trim(),
        None => name_part.trim(),
    };
    if name.is_empty() {
        return None;
    }

    let lower_name = name.to_lowercase();
    let is_bt = bluetooth_device_names
        .iter()
        .any(|bt_name| lower_name == *bt_name || lower_name.starts_with(bt_name));
    let short = if is_source {
        classify_source_short(name, is_bt)
    } else {
        classify_sink_short(name, is_bt)
    };

    Some(AudioSink {
        id: id.to_string(),
        short,
        name: name.to_string(),
        is_default,
    })
}

/// Parses both `Sinks:` and `Sources:` under `Audio` from `wpctl status` output,
/// cross-referencing `[bluez5]` entries from `Devices:` and ignoring `Video` sections.
#[cfg_attr(target_os = "macos", allow(dead_code))]
pub fn parse_wpctl_status_nodes(output: &str) -> (Vec<AudioSink>, Vec<AudioSink>) {
    let mut sinks = Vec::new();
    let mut sources = Vec::new();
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

        // Any subsequent top-level section header (e.g. "Video", "Settings") terminates Audio.
        if in_audio
            && !trimmed.is_empty()
            && !raw_line
                .starts_with(|c: char| c.is_whitespace() || matches!(c, '│' | '├' | '└' | '─' | '|'))
        {
            break;
        }
        if !in_audio {
            continue;
        }

        let cleaned = raw_line.trim_start_matches(['│', '├', '└', '─', '|', ' ', '\t']);

        if cleaned.starts_with("Devices:") {
            subsection = AudioSubsection::Devices;
            continue;
        }
        if cleaned.starts_with("Sinks:") {
            subsection = AudioSubsection::Sinks;
            continue;
        }
        if cleaned.starts_with("Sources:") {
            subsection = AudioSubsection::Sources;
            continue;
        }
        if cleaned.is_empty()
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
                if let Some(node) = parse_wpctl_node_line(cleaned, &bluetooth_device_names, false) {
                    sinks.push(node);
                }
            }
            AudioSubsection::Sources => {
                if let Some(node) = parse_wpctl_node_line(cleaned, &bluetooth_device_names, true) {
                    sources.push(node);
                }
            }
        }
    }

    (sinks, sources)
}

/// Parses the `Sinks:` section under `Audio` from `wpctl status` output.
#[cfg(test)]
pub fn parse_wpctl_sinks(output: &str) -> Vec<AudioSink> {
    parse_wpctl_status_nodes(output).0
}

/// Parses the `Sources:` section under `Audio` from `wpctl status` output.
#[cfg(test)]
pub fn parse_wpctl_sources(output: &str) -> Vec<AudioSink> {
    parse_wpctl_status_nodes(output).1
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

        assert_eq!(sinks[4].id, "88");
        assert_eq!(sinks[4].name, "HK Onyx Studio 7");
        assert_eq!(sinks[4].short, "Bluetooth");
        assert!(sinks[4].is_default);

        let sources = parse_wpctl_sources(real_machine_output);
        assert_eq!(sources.len(), 2);
        assert_eq!(sources[0].id, "59");
        assert_eq!(sources[0].name, "Comet Lake PCH-LP cAVS Digital Microphone");
        assert_eq!(sources[0].short, "Built-in Mic");
        assert!(sources[0].is_default);

        assert_eq!(sources[1].id, "60");
        assert_eq!(sources[1].name, "Comet Lake PCH-LP cAVS Headset Microphone");
        assert_eq!(sources[1].short, "Headset");
        assert!(!sources[1].is_default);
    }

    #[test]
    fn parses_wpctl_sources_ignoring_video_sources_and_tagging_bluez_mic() {
        let sample = r#"
Audio
 ├─ Devices:
 │      96. WH-1000XM5                           [bluez5]
 ├─ Sinks:
 │  *   88. WH-1000XM5                           [vol: 0.60]
 ├─ Sources:
 │      97. WH-1000XM5                           [vol: 0.85]
 │  *   98. USB Condenser Microphone             [vol: 0.90 MUTED]
 └─ Streams:

Video
 ├─ Sources:
 │  *   79. HD Camera (V4L2)
"#;
        let sources = parse_wpctl_sources(sample);
        assert_eq!(sources.len(), 2);
        assert_eq!(sources[0].id, "97");
        assert_eq!(sources[0].short, "Bluetooth");
        assert!(!sources[0].is_default);
        assert_eq!(sources[1].id, "98");
        assert_eq!(sources[1].short, "USB Mic");
        assert!(sources[1].is_default);
    }
}
