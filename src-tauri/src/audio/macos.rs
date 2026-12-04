use crate::config::DEFAULT_VOLUME_FALLBACK;
#[cfg(target_os = "macos")]
use super::run_cmd;
#[cfg(target_os = "macos")]
use super::types::{classify_sink_short, AudioSink, AudioStatus};
#[cfg(target_os = "macos")]
use crate::error::{AppError, AppResult};

#[cfg(target_os = "macos")]
const SWITCH_AUDIO_CANDIDATES: [&str; 3] = [
    "SwitchAudioSource",
    "/opt/homebrew/bin/SwitchAudioSource",
    "/usr/local/bin/SwitchAudioSource",
];

#[cfg(target_os = "macos")]
pub fn get_audio_status() -> AppResult<AudioStatus> {
    let vol_out = run_cmd("/usr/bin/osascript", &["-e", "get volume settings"])?;
    let (volume, muted) = parse_osascript_volume(&vol_out);

    let mut sinks = Vec::new();
    for bin in SWITCH_AUDIO_CANDIDATES {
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
    }
}
