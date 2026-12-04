pub mod macos;
pub mod pipewire;
pub mod pulseaudio;
pub mod types;

pub use types::AudioStatus;

use crate::config::MAX_SINK_ID_LEN;
use crate::error::{AppError, AppResult};
use crate::launcher::chrome::sanitize_child_env;
use std::process::Command;

/// Reads current system volume, mute state, and available audio sinks via `wpctl`
/// with a `pactl` fallback on Linux, or `osascript` on macOS (FR-3.2).
pub fn get_audio_status() -> AppResult<AudioStatus> {
    #[cfg(target_os = "macos")]
    {
        macos::get_audio_status()
    }

    #[cfg(not(target_os = "macos"))]
    {
        if let Ok(status) = pipewire::get_audio_status() {
            return Ok(status);
        }
        pulseaudio::get_audio_status()
    }
}

/// Sets system volume (0..=100) and unmutes via `wpctl`/`pactl` on Linux, or `osascript` on macOS.
pub fn set_volume(volume: u8) -> AppResult<()> {
    let clamped = volume.min(100);

    #[cfg(target_os = "macos")]
    {
        macos::set_volume(clamped)
    }

    #[cfg(not(target_os = "macos"))]
    {
        if pipewire::set_volume(clamped).is_ok() {
            return Ok(());
        }
        pulseaudio::set_volume(clamped)
    }
}

/// Sets mute state via `wpctl`/`pactl` on Linux, or `osascript` on macOS.
pub fn set_mute(muted: bool) -> AppResult<()> {
    #[cfg(target_os = "macos")]
    {
        macos::set_mute(muted)
    }

    #[cfg(not(target_os = "macos"))]
    {
        if pipewire::set_mute(muted).is_ok() {
            return Ok(());
        }
        pulseaudio::set_mute(muted)
    }
}

/// Switches the default audio output sink after strict input validation to prevent flag/command injection.
pub fn set_audio_sink(sink_id: &str) -> AppResult<()> {
    #[cfg(target_os = "macos")]
    {
        let validated = validate_macos_sink_id(sink_id)?;
        macos::set_audio_sink(validated)
    }

    #[cfg(not(target_os = "macos"))]
    {
        let validated = validate_linux_sink_id(sink_id)?;
        if pipewire::set_audio_sink(validated).is_ok() {
            return Ok(());
        }
        pulseaudio::set_audio_sink(validated)
    }
}

/// Sets system input (microphone) volume (0..=100) and unmutes via `wpctl`/`pactl` on Linux, or `osascript` on macOS.
pub fn set_input_volume(volume: u8) -> AppResult<()> {
    let clamped = volume.min(100);

    #[cfg(target_os = "macos")]
    {
        macos::set_input_volume(clamped)
    }

    #[cfg(not(target_os = "macos"))]
    {
        if pipewire::set_input_volume(clamped).is_ok() {
            return Ok(());
        }
        pulseaudio::set_input_volume(clamped)
    }
}

/// Sets input (microphone) mute state via `wpctl`/`pactl` on Linux, or `osascript` on macOS.
pub fn set_input_mute(muted: bool) -> AppResult<()> {
    #[cfg(target_os = "macos")]
    {
        macos::set_input_mute(muted)
    }

    #[cfg(not(target_os = "macos"))]
    {
        if pipewire::set_input_mute(muted).is_ok() {
            return Ok(());
        }
        pulseaudio::set_input_mute(muted)
    }
}

/// Switches the default audio input source after strict input validation to prevent flag/command injection.
pub fn set_audio_source(source_id: &str) -> AppResult<()> {
    #[cfg(target_os = "macos")]
    {
        let validated = validate_macos_sink_id(source_id)?;
        macos::set_audio_source(validated)
    }

    #[cfg(not(target_os = "macos"))]
    {
        let validated = validate_linux_sink_id(source_id)?;
        if pipewire::set_audio_source(validated).is_ok() {
            return Ok(());
        }
        pulseaudio::set_audio_source(validated)
    }
}

/// Strict whitelist validator for Linux PipeWire (`wpctl`) / PulseAudio (`pactl`) sink IDs.
///
/// Enforces:
/// - Non-empty, max 128 bytes
/// - Must NOT start with `-` (prevents CLI flag / argument injection)
/// - Strictly `[A-Za-z0-9_.:-]` only
#[cfg_attr(target_os = "macos", allow(dead_code))]
pub fn validate_linux_sink_id(sink_id: &str) -> AppResult<&str> {
    let trimmed = sink_id.trim();
    if trimmed.is_empty() {
        return Err(AppError::InvalidInput("รหัสช่องสัญญาณเสียงว่างเปล่า".to_string()));
    }
    if trimmed.len() > MAX_SINK_ID_LEN {
        return Err(AppError::InvalidInput(
            "รหัสช่องสัญญาณเสียงยาวเกินกว่าที่ระบบกำหนด".to_string(),
        ));
    }
    if trimmed.starts_with('-') {
        return Err(AppError::InvalidInput(
            "รูปแบบรหัสช่องสัญญาณเสียงไม่ถูกต้อง".to_string(),
        ));
    }
    if !trimmed
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b':' | b'-'))
    {
        return Err(AppError::InvalidInput(
            "รหัสช่องสัญญาณเสียงมีอักขระที่ไม่ได้รับอนุญาต".to_string(),
        ));
    }
    Ok(trimmed)
}

/// Validator for macOS CoreAudio sink names passed to `SwitchAudioSource -s <name>`.
/// Rejects leading `-`, control characters, shell metacharacters, and overly long strings.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub fn validate_macos_sink_id(sink_id: &str) -> AppResult<&str> {
    let trimmed = sink_id.trim();
    if trimmed.is_empty() {
        return Err(AppError::InvalidInput("รหัสช่องสัญญาณเสียงว่างเปล่า".to_string()));
    }
    if trimmed.len() > MAX_SINK_ID_LEN {
        return Err(AppError::InvalidInput(
            "รหัสช่องสัญญาณเสียงยาวเกินกว่าที่ระบบกำหนด".to_string(),
        ));
    }
    if trimmed.starts_with('-') {
        return Err(AppError::InvalidInput(
            "รูปแบบรหัสช่องสัญญาณเสียงไม่ถูกต้อง".to_string(),
        ));
    }
    if trimmed.chars().any(|c| {
        c.is_control()
            || matches!(
                c,
                '`' | '$' | ';' | '|' | '&' | '<' | '>' | '\\' | '"' | '\''
            )
    }) {
        return Err(AppError::InvalidInput(
            "รหัสช่องสัญญาณเสียงมีอักขระที่ไม่ได้รับอนุญาต".to_string(),
        ));
    }
    Ok(trimmed)
}

pub(crate) fn run_cmd(program: &str, args: &[&str]) -> AppResult<String> {
    let mut cmd = Command::new(program);
    sanitize_child_env(&mut cmd);
    let output = cmd
        .args(args)
        // Force C.UTF-8 so decimal separators (0.70) and English keywords (Audio, Sinks:, Mute: yes)
        // remain consistent regardless of the user's display locale (e.g., th_TH.UTF-8),
        // while preserving UTF-8 device names and box-drawing characters.
        .env("LC_ALL", "C.UTF-8")
        .env("LANG", "C.UTF-8")
        .output()
        .map_err(|err| {
            eprintln!("[audio] Failed to invoke {program}: {err}");
            AppError::Audio("ไม่สามารถเชื่อมต่อระบบจัดการเสียงของเครื่องได้".to_string())
        })?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        eprintln!(
            "[audio] Command {program} failed ({}): {}",
            output.status,
            stderr.trim()
        );
        return Err(AppError::Audio("ไม่สามารถสั่งปรับแต่งระบบเสียงได้".to_string()));
    }

    Ok(String::from_utf8_lossy(&output.stdout).to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn linux_sink_id_accepts_valid_pipewire_and_pulseaudio_identifiers() {
        assert_eq!(validate_linux_sink_id("55").unwrap(), "55");
        assert_eq!(
            validate_linux_sink_id("bluez_output.78_5E_A2_4B_49_D2.1").unwrap(),
            "bluez_output.78_5E_A2_4B_49_D2.1"
        );
        assert_eq!(
            validate_linux_sink_id(
                "alsa_output.pci-0000_00_1f.3-platform-sof-essx8336.HiFi__HDMI1__sink"
            )
            .unwrap(),
            "alsa_output.pci-0000_00_1f.3-platform-sof-essx8336.HiFi__HDMI1__sink"
        );
        assert_eq!(
            validate_linux_sink_id("sink:hdmi-0.1").unwrap(),
            "sink:hdmi-0.1"
        );
    }

    #[test]
    fn linux_sink_id_blocks_flag_and_command_injection() {
        assert!(validate_linux_sink_id("").is_err());
        assert!(validate_linux_sink_id("   ").is_err());
        assert!(validate_linux_sink_id("-malicious").is_err());
        assert!(validate_linux_sink_id("--help").is_err());
        assert!(validate_linux_sink_id("55; rm -rf /").is_err());
        assert!(validate_linux_sink_id("55 $(id)").is_err());
        assert!(validate_linux_sink_id("55`whoami`").is_err());
        assert!(validate_linux_sink_id("sink/../../etc/passwd").is_err());
        assert!(validate_linux_sink_id("sink\n56").is_err());
        assert!(validate_linux_sink_id(&"a".repeat(129)).is_err());
    }

    #[test]
    fn macos_sink_id_allows_normal_device_names_and_blocks_flags_or_metachars() {
        assert_eq!(
            validate_macos_sink_id("MacBook Pro Speakers").unwrap(),
            "MacBook Pro Speakers"
        );
        assert_eq!(
            validate_macos_sink_id("LG TV (HDMI)").unwrap(),
            "LG TV (HDMI)"
        );
        assert!(validate_macos_sink_id("-malicious").is_err());
        assert!(validate_macos_sink_id("--output").is_err());
        assert!(validate_macos_sink_id("TV; open -a Calculator").is_err());
        assert!(validate_macos_sink_id("TV$(whoami)").is_err());
        assert!(validate_macos_sink_id(&"x".repeat(129)).is_err());
    }
}
