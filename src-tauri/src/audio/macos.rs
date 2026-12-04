use crate::config::DEFAULT_VOLUME_FALLBACK;
#[cfg(target_os = "macos")]
use super::run_cmd;
#[cfg(target_os = "macos")]
use super::types::{classify_sink_short, classify_source_short, AudioSink, AudioStatus};
#[cfg(target_os = "macos")]
use crate::error::{AppError, AppResult};

#[cfg(target_os = "macos")]
const SWITCH_AUDIO_CANDIDATES: [&str; 3] = [
    "SwitchAudioSource",
    "/opt/homebrew/bin/SwitchAudioSource",
    "/usr/local/bin/SwitchAudioSource",
];

#[cfg(target_os = "macos")]
fn query_switch_audio_nodes(kind: &str, is_source: bool) -> Vec<AudioSink> {
    let mut nodes = Vec::new();
    for bin in SWITCH_AUDIO_CANDIDATES {
        if let (Ok(all_out), Ok(cur_out)) = (
            run_cmd(bin, &["-a", "-t", kind]),
            run_cmd(bin, &["-c", "-t", kind]),
        ) {
            let current = cur_out.trim();
            for line in all_out.lines() {
                let name = line.trim();
                if !name.is_empty() {
                    let short = if is_source {
                        classify_source_short(name, false)
                    } else {
                        classify_sink_short(name, false)
                    };
                    nodes.push(AudioSink {
                        id: name.to_string(),
                        short,
                        name: name.to_string(),
                        is_default: name == current,
                    });
                }
            }
            break;
        }
    }
    nodes
}

#[cfg(target_os = "macos")]
pub fn get_audio_status() -> AppResult<AudioStatus> {
    let vol_out = run_cmd("/usr/bin/osascript", &["-e", "get volume settings"])?;
    let (volume, muted) = parse_osascript_volume(&vol_out);
    let input_volume = parse_osascript_input_volume(&vol_out);

    let mut sinks = query_switch_audio_nodes("output", false);
    if sinks.is_empty() {
        sinks.push(AudioSink {
            id: "macos-default".to_string(),
            name: "macOS System Audio Output".to_string(),
            short: "Mac".to_string(),
            is_default: true,
        });
    }

    let mut sources = query_switch_audio_nodes("input", true);
    if sources.is_empty() {
        sources.push(AudioSink {
            id: "macos-default-input".to_string(),
            name: "macOS System Microphone".to_string(),
            short: "Built-in Mic".to_string(),
            is_default: true,
        });
    }

    Ok(AudioStatus {
        volume,
        muted,
        sinks,
        input_volume,
        input_muted: input_volume == 0,
        sources,
    })
}

#[cfg(target_os = "macos")]
pub fn set_volume(clamped: u8) -> AppResult<()> {
    run_cmd(
        "/usr/bin/osascript",
        &[
            "-e",
            "set volume output muted false",
            "-e",
            &format!("set volume output volume {clamped}"),
        ],
    )?;
    Ok(())
}

#[cfg(target_os = "macos")]
pub fn set_mute(muted: bool) -> AppResult<()> {
    let state = if muted { "true" } else { "false" };
    run_cmd(
        "/usr/bin/osascript",
        &["-e", &format!("set volume output muted {state}")],
    )?;
    Ok(())
}

#[cfg(target_os = "macos")]
pub fn set_audio_sink(sink_id: &str) -> AppResult<()> {
    if sink_id == "macos-default" {
        return Ok(());
    }
    for bin in SWITCH_AUDIO_CANDIDATES {
        if run_cmd(bin, &["-t", "output", "-s", sink_id]).is_ok() {
            return Ok(());
        }
    }
    Err(AppError::Audio(
        "การสลับช่องสัญญาณเสียงบน macOS ต้องติดตั้ง SwitchAudioSource (brew install switchaudio-osx)"
            .to_string(),
    ))
}

#[cfg(target_os = "macos")]
pub fn set_input_volume(clamped: u8) -> AppResult<()> {
    run_cmd(
        "/usr/bin/osascript",
        &["-e", &format!("set volume input volume {clamped}")],
    )?;
    Ok(())
}

#[cfg(target_os = "macos")]
pub fn set_input_mute(muted: bool) -> AppResult<()> {
    let target = if muted { 0 } else { DEFAULT_VOLUME_FALLBACK };
    set_input_volume(target)
}

#[cfg(target_os = "macos")]
pub fn set_audio_source(source_id: &str) -> AppResult<()> {
    if source_id == "macos-default-input" {
        return Ok(());
    }
    for bin in SWITCH_AUDIO_CANDIDATES {
        if run_cmd(bin, &["-t", "input", "-s", source_id]).is_ok() {
            return Ok(());
        }
    }
    Err(AppError::Audio(
        "การสลับไมโครโฟนบน macOS ต้องติดตั้ง SwitchAudioSource (brew install switchaudio-osx)"
            .to_string(),
    ))
}

/// Parses `osascript -e "get volume settings"`, e.g.:
/// `output volume:70, input volume:50, alert volume:100, output muted:false`
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub fn parse_osascript_volume(output: &str) -> (u8, bool) {
    let mut volume = DEFAULT_VOLUME_FALLBACK;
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

/// Parses `input volume:<N>` from `osascript -e "get volume settings"`.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub fn parse_osascript_input_volume(output: &str) -> u8 {
    for part in output.trim().split(',') {
        let kv = part.trim();
        if let Some(val) = kv.strip_prefix("input volume:") {
            if let Ok(parsed) = val.trim().parse::<u16>() {
                return parsed.min(100) as u8;
            }
        }
    }
    DEFAULT_VOLUME_FALLBACK
}

#[cfg(test)]
mod tests {
    use super::*;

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
        assert_eq!(
            parse_osascript_input_volume(
                "output volume:65, input volume:42, alert volume:100, output muted:false\n"
            ),
            42
        );
    }
}
