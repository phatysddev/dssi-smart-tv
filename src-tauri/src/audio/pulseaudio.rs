#[cfg(not(target_os = "macos"))]
use super::run_cmd;
use super::types::{classify_sink_short, classify_source_short, AudioSink};
#[cfg(not(target_os = "macos"))]
use super::types::AudioStatus;
#[cfg(not(target_os = "macos"))]
use crate::error::AppResult;

#[cfg(not(target_os = "macos"))]
pub fn get_audio_status() -> AppResult<AudioStatus> {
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

    let input_volume = run_cmd("pactl", &["get-source-volume", "@DEFAULT_SOURCE@"])
        .ok()
        .and_then(|out| parse_pactl_volume(&out))
        .unwrap_or(0);
    let input_muted = run_cmd("pactl", &["get-source-mute", "@DEFAULT_SOURCE@"])
        .map(|out| out.to_lowercase().contains("yes"))
        .unwrap_or(true);
    let default_source = run_cmd("pactl", &["get-default-source"])
        .unwrap_or_default()
        .trim()
        .to_string();
    let sources = if let Ok(full_sources_out) = run_cmd("pactl", &["list", "sources"]) {
        parse_pactl_full_sources(&full_sources_out, &default_source)
    } else {
        Vec::new()
    };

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
    let pct = format!("{clamped}%");
    run_cmd("pactl", &["set-sink-mute", "@DEFAULT_SINK@", "0"])?;
    run_cmd("pactl", &["set-sink-volume", "@DEFAULT_SINK@", &pct])?;
    Ok(())
}

#[cfg(not(target_os = "macos"))]
pub fn set_mute(muted: bool) -> AppResult<()> {
    let flag = if muted { "1" } else { "0" };
    run_cmd("pactl", &["set-sink-mute", "@DEFAULT_SINK@", flag])?;
    Ok(())
}

#[cfg(not(target_os = "macos"))]
pub fn set_audio_sink(sink_id: &str) -> AppResult<()> {
    run_cmd("pactl", &["set-default-sink", sink_id])?;
    Ok(())
}

#[cfg(not(target_os = "macos"))]
pub fn set_input_volume(clamped: u8) -> AppResult<()> {
    let pct = format!("{clamped}%");
    run_cmd("pactl", &["set-source-mute", "@DEFAULT_SOURCE@", "0"])?;
    run_cmd("pactl", &["set-source-volume", "@DEFAULT_SOURCE@", &pct])?;
    Ok(())
}

#[cfg(not(target_os = "macos"))]
pub fn set_input_mute(muted: bool) -> AppResult<()> {
    let flag = if muted { "1" } else { "0" };
    run_cmd("pactl", &["set-source-mute", "@DEFAULT_SOURCE@", flag])?;
    Ok(())
}

#[cfg(not(target_os = "macos"))]
pub fn set_audio_source(source_id: &str) -> AppResult<()> {
    run_cmd("pactl", &["set-default-source", source_id])?;
    Ok(())
}

fn parse_pactl_nodes(
    output: &str,
    header_prefix: &str,
    default_id: &str,
    is_source: bool,
) -> Vec<AudioSink> {
    let mut nodes = Vec::new();
    let mut current_id: Option<String> = None;
    let mut current_desc: Option<String> = None;

    let flush_node =
        |nodes: &mut Vec<AudioSink>, id_opt: Option<String>, desc_opt: Option<String>| {
            if let Some(id) = id_opt {
                if is_source && id.ends_with(".monitor") {
                    return;
                }
                let display = desc_opt
                    .filter(|d| !d.is_empty())
                    .unwrap_or_else(|| id.clone());
                let is_bt = id.to_lowercase().contains("bluez");
                let is_default = !default_id.is_empty() && id == default_id;
                let short = if is_source {
                    classify_source_short(&display, is_bt)
                } else {
                    classify_sink_short(&display, is_bt)
                };
                nodes.push(AudioSink {
                    id,
                    short,
                    name: display,
                    is_default,
                });
            }
        };

    for line in output.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with(header_prefix) {
            flush_node(&mut nodes, current_id.take(), current_desc.take());
        } else if let Some(rest) = trimmed.strip_prefix("Name:") {
            current_id = Some(rest.trim().to_string());
        } else if let Some(rest) = trimmed.strip_prefix("Description:") {
            current_desc = Some(rest.trim().to_string());
        }
    }
    flush_node(&mut nodes, current_id.take(), current_desc.take());

    if !nodes.is_empty() && !nodes.iter().any(|s| s.is_default) {
        nodes[0].is_default = true;
    }

    nodes
}

/// Parses `pactl list sinks` to extract both technical `Name:` (as `id`) and human-readable `Description:` (as `name`).
#[cfg_attr(target_os = "macos", allow(dead_code))]
pub fn parse_pactl_full_sinks(output: &str, default_sink: &str) -> Vec<AudioSink> {
    parse_pactl_nodes(output, "Sink #", default_sink, false)
}

/// Parses `pactl list sources` while filtering out `.monitor` loopback sources.
#[cfg_attr(target_os = "macos", allow(dead_code))]
pub fn parse_pactl_full_sources(output: &str, default_source: &str) -> Vec<AudioSink> {
    parse_pactl_nodes(output, "Source #", default_source, true)
}

#[cfg_attr(target_os = "macos", allow(dead_code))]
pub fn parse_pactl_volume(output: &str) -> Option<u8> {
    for tok in output.split_whitespace() {
        if let Some(num_str) = tok.strip_suffix('%') {
            if let Ok(val) = num_str.parse::<u16>() {
                return Some(val.min(100) as u8);
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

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
        assert_eq!(
            sinks[0].name,
            "Comet Lake PCH-LP cAVS HDMI / DisplayPort 1 Output"
        );
        assert_eq!(sinks[0].short, "HDMI");
        assert!(!sinks[0].is_default);

        assert_eq!(sinks[1].id, "bluez_output.78_5E_A2_4B_49_D2.1");
        assert_eq!(sinks[1].name, "HK Onyx Studio 7");
        assert_eq!(sinks[1].short, "Bluetooth");
        assert!(sinks[1].is_default);
    }

    #[test]
    fn parses_pactl_full_sources_filters_monitors() {
        let sample = r#"Source #40
	State: SUSPENDED
	Name: alsa_output.pci-0000_00_1f.3.analog-stereo.monitor
	Description: Monitor of Built-in Audio Analog Stereo
Source #41
	State: RUNNING
	Name: alsa_input.pci-0000_00_1f.3.analog-stereo
	Description: Built-in Audio Analog Microphone
Source #42
	State: SUSPENDED
	Name: bluez_input.78_5E_A2_4B_49_D2.0
	Description: HK Onyx Studio 7 Handsfree
"#;
        let sources = parse_pactl_full_sources(sample, "alsa_input.pci-0000_00_1f.3.analog-stereo");
        assert_eq!(sources.len(), 2);
        assert_eq!(sources[0].id, "alsa_input.pci-0000_00_1f.3.analog-stereo");
        assert_eq!(sources[0].short, "Built-in Mic");
        assert!(sources[0].is_default);
        assert_eq!(sources[1].id, "bluez_input.78_5E_A2_4B_49_D2.0");
        assert_eq!(sources[1].short, "Headset");
        assert!(!sources[1].is_default);
    }

    #[test]
    fn parses_pactl_volume_percentage() {
        let sample = "Volume: front-left: 45875 /  70% / -9.29 dB,   front-right: 45875 /  70% / -9.29 dB";
        assert_eq!(parse_pactl_volume(sample), Some(70));
        assert_eq!(parse_pactl_volume("Volume: 150%"), Some(100));
        assert_eq!(parse_pactl_volume("no volume here"), None);
    }
}
