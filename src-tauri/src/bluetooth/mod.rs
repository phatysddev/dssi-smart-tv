use crate::config::BLUETOOTH_SCAN_TIMEOUT_SECS;
use crate::error::{AppError, AppResult};
#[cfg(not(target_os = "macos"))]
use crate::launcher::chrome::sanitize_child_env;
use serde::Serialize;
use std::collections::{BTreeMap, HashSet};
#[cfg(not(target_os = "macos"))]
use std::process::Command;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BluetoothDevice {
    pub mac: String,
    pub name: String,
    pub paired: bool,
    pub connected: bool,
    pub device_type: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BluetoothStatus {
    pub supported: bool,
    pub powered: bool,
    pub scanning: bool,
    pub devices: Vec<BluetoothDevice>,
}

/// Strictly validates a Bluetooth MAC address against `^([0-9A-Fa-f]{2}:){5}[0-9A-Fa-f]{2}$`
/// and returns its normalized uppercase form. Blocks all flag/command injection payloads.
pub fn validate_mac_address(mac: &str) -> AppResult<String> {
    let trimmed = mac.trim();
    let bytes = trimmed.as_bytes();
    let is_valid = bytes.len() == 17
        && bytes.iter().enumerate().all(|(idx, &b)| {
            if idx % 3 == 2 {
                b == b':'
            } else {
                b.is_ascii_hexdigit()
            }
        });

    if !is_valid {
        return Err(AppError::InvalidInput(
            "รูปแบบที่อยู่ Bluetooth MAC ไม่ถูกต้อง".to_string(),
        ));
    }

    Ok(trimmed.to_ascii_uppercase())
}

/// Strips ANSI CSI escape sequences defensively before parsing CLI output.
fn strip_ansi_csi(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut chars = input.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '\x1b' && chars.peek() == Some(&'[') {
            chars.next();
            for c in chars.by_ref() {
                if ('@'..='~').contains(&c) {
                    break;
                }
            }
        } else {
            out.push(ch);
        }
    }
    out
}

/// Parses `bluetoothctl show` output into `(powered, discovering)`.
pub fn parse_bluetoothctl_show(output: &str) -> (bool, bool) {
    let clean = strip_ansi_csi(output);
    let mut powered = false;
    let mut discovering = false;

    for line in clean.lines() {
        let trimmed = line.trim();
        if let Some(val) = trimmed.strip_prefix("Powered:") {
            powered = val.trim().eq_ignore_ascii_case("yes");
        } else if let Some(val) = trimmed.strip_prefix("Discovering:") {
            discovering = val.trim().eq_ignore_ascii_case("yes");
        }
    }

    (powered, discovering)
}

/// Parses `bluetoothctl devices ...` lines formatted as `Device AA:BB:CC:DD:EE:FF Device Name`.
pub fn parse_bluetoothctl_devices(output: &str) -> Vec<(String, String)> {
    let clean = strip_ansi_csi(output);
    let mut devices = Vec::new();

    for line in clean.lines() {
        let trimmed = line.trim();
        let Some(rest) = trimmed.strip_prefix("Device ") else {
            continue;
        };
        let mut parts = rest.splitn(2, ' ');
        let Some(raw_mac) = parts.next() else {
            continue;
        };
        let Ok(mac) = validate_mac_address(raw_mac) else {
            continue;
        };
        let raw_name = parts.next().unwrap_or("").trim();
        let name = if raw_name.is_empty() {
            mac.clone()
        } else {
            raw_name.to_string()
        };
        devices.push((mac, name));
    }

    devices
}

/// Classifies a Bluetooth device name into `"audio"`, `"input"`, or `"other"`.
pub fn classify_bt_device_type(name: &str) -> &'static str {
    let lower = name.to_lowercase();
    if lower.contains("speaker")
        || lower.contains("headphone")
        || lower.contains("headset")
        || lower.contains("earbud")
        || lower.contains("airpods")
        || lower.contains("buds")
        || lower.contains("soundbar")
        || lower.contains("onyx")
        || lower.contains("jbl")
        || lower.contains("bose")
        || lower.contains("sony")
        || lower.contains("audio")
    {
        return "audio";
    }
    if lower.contains("keyboard")
        || lower.contains("mouse")
        || lower.contains("remote")
        || lower.contains("controller")
        || lower.contains("gamepad")
    {
        return "input";
    }
    "other"
}

pub fn build_bluetooth_device_list(
    all_devices: &[(String, String)],
    paired_devices: &[(String, String)],
    connected_devices: &[(String, String)],
) -> Vec<BluetoothDevice> {
    let paired_set: HashSet<&str> = paired_devices.iter().map(|(m, _)| m.as_str()).collect();
    let connected_set: HashSet<&str> = connected_devices.iter().map(|(m, _)| m.as_str()).collect();

    let mut merged: BTreeMap<String, String> = BTreeMap::new();
    for (mac, name) in all_devices
        .iter()
        .chain(paired_devices.iter())
        .chain(connected_devices.iter())
    {
        merged
            .entry(mac.clone())
            .and_modify(|existing| {
                if existing == mac && name != mac {
                    *existing = name.clone();
                }
            })
            .or_insert_with(|| name.clone());
    }

    let mut list: Vec<BluetoothDevice> = merged
        .into_iter()
        .map(|(mac, name)| {
            let connected = connected_set.contains(mac.as_str());
            let paired = connected || paired_set.contains(mac.as_str());
            let device_type = classify_bt_device_type(&name).to_string();
            BluetoothDevice {
                mac,
                name,
                paired,
                connected,
                device_type,
            }
        })
        .collect();

    list.sort_by(|a, b| {
        b.connected
            .cmp(&a.connected)
            .then_with(|| b.paired.cmp(&a.paired))
            .then_with(|| a.name.cmp(&b.name))
    });
    list
}

#[cfg(not(target_os = "macos"))]
fn run_bluetoothctl(args: &[&str]) -> AppResult<String> {
    let mut cmd = Command::new("bluetoothctl");
    sanitize_child_env(&mut cmd);
    let output = cmd
        .args(args)
        .env("LC_ALL", "C.UTF-8")
        .env("LANG", "C.UTF-8")
        .output()
        .map_err(|err| {
            eprintln!("[bluetooth] Failed to invoke bluetoothctl: {err}");
            AppError::Bluetooth("ไม่สามารถเชื่อมต่อระบบจัดการ Bluetooth ได้".to_string())
        })?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        eprintln!(
            "[bluetooth] Command bluetoothctl {:?} failed ({}): {}",
            args,
            output.status,
            stderr.trim()
        );
        return Err(AppError::Bluetooth(
            "ไม่สามารถสั่งงานอุปกรณ์ Bluetooth ได้".to_string(),
        ));
    }

    Ok(String::from_utf8_lossy(&output.stdout).to_string())
}

#[cfg(not(target_os = "macos"))]
fn unblock_bluetooth_rfkill() {
    let mut cmd = Command::new("rfkill");
    sanitize_child_env(&mut cmd);
    let _ = cmd
        .args(["unblock", "bluetooth"])
        .env("LC_ALL", "C.UTF-8")
        .env("LANG", "C.UTF-8")
        .output();
}

pub fn get_bluetooth_status() -> AppResult<BluetoothStatus> {
    #[cfg(target_os = "macos")]
    {
        Ok(BluetoothStatus {
            supported: false,
            powered: false,
            scanning: false,
            devices: Vec::new(),
        })
    }

    #[cfg(not(target_os = "macos"))]
    {
        let show_out = run_bluetoothctl(&["show"])?;
        let (powered, scanning) = parse_bluetoothctl_show(&show_out);

        if !powered {
            return Ok(BluetoothStatus {
                supported: true,
                powered: false,
                scanning: false,
                devices: Vec::new(),
            });
        }

        let all_out = run_bluetoothctl(&["devices"]).unwrap_or_default();
        let all_devices = parse_bluetoothctl_devices(&all_out);

        let paired_out = run_bluetoothctl(&["devices", "Paired"])
            .or_else(|_| run_bluetoothctl(&["paired-devices"]))
            .unwrap_or_default();
        let paired_devices = parse_bluetoothctl_devices(&paired_out);

        let connected_out = run_bluetoothctl(&["devices", "Connected"]).unwrap_or_default();
        let connected_devices = parse_bluetoothctl_devices(&connected_out);

        let devices =
            build_bluetooth_device_list(&all_devices, &paired_devices, &connected_devices);

        Ok(BluetoothStatus {
            supported: true,
            powered,
            scanning,
            devices,
        })
    }
}

pub fn set_bluetooth_power(powered: bool) -> AppResult<()> {
    #[cfg(target_os = "macos")]
    {
        let _ = powered;
        Err(AppError::Bluetooth(
            "การเปิด/ปิด Bluetooth จากแอปพลิเคชันรองรับเฉพาะบน Linux".to_string(),
        ))
    }

    #[cfg(not(target_os = "macos"))]
    {
        if powered {
            unblock_bluetooth_rfkill();
        }
        let state = if powered { "on" } else { "off" };
        run_bluetoothctl(&["power", state])?;
        Ok(())
    }
}

pub fn scan_bluetooth_devices() -> AppResult<BluetoothStatus> {
    #[cfg(target_os = "macos")]
    {
        Err(AppError::Bluetooth(
            "การสแกนอุปกรณ์ Bluetooth จากแอปพลิเคชันรองรับเฉพาะบน Linux".to_string(),
        ))
    }

    #[cfg(not(target_os = "macos"))]
    {
        let timeout_str = BLUETOOTH_SCAN_TIMEOUT_SECS.to_string();
        let _ = run_bluetoothctl(&["--timeout", &timeout_str, "scan", "on"]);
        get_bluetooth_status()
    }
}

pub fn connect_bluetooth_device(mac: &str) -> AppResult<()> {
    let valid_mac = validate_mac_address(mac)?;

    #[cfg(target_os = "macos")]
    {
        let _ = valid_mac;
        Err(AppError::Bluetooth(
            "การเชื่อมต่ออุปกรณ์ Bluetooth จากแอปพลิเคชันรองรับเฉพาะบน Linux".to_string(),
        ))
    }

    #[cfg(not(target_os = "macos"))]
    {
        // Pair and trust best-effort before connecting in case the device was newly discovered.
        let paired_out = run_bluetoothctl(&["devices", "Paired"])
            .or_else(|_| run_bluetoothctl(&["paired-devices"]))
            .unwrap_or_default();
        let already_paired = parse_bluetoothctl_devices(&paired_out)
            .iter()
            .any(|(m, _)| m == &valid_mac);

        if !already_paired {
            let _ = run_bluetoothctl(&["pair", &valid_mac]);
            let _ = run_bluetoothctl(&["trust", &valid_mac]);
        }

        run_bluetoothctl(&["connect", &valid_mac])?;
        Ok(())
    }
}

pub fn disconnect_bluetooth_device(mac: &str) -> AppResult<()> {
    let valid_mac = validate_mac_address(mac)?;

    #[cfg(target_os = "macos")]
    {
        let _ = valid_mac;
        Err(AppError::Bluetooth(
            "การตัดการเชื่อมต่ออุปกรณ์ Bluetooth จากแอปพลิเคชันรองรับเฉพาะบน Linux".to_string(),
        ))
    }

    #[cfg(not(target_os = "macos"))]
    {
        run_bluetoothctl(&["disconnect", &valid_mac])?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_mac_address_strictly_and_blocks_injection() {
        assert_eq!(
            validate_mac_address("78:5e:a2:4b:49:d2").unwrap(),
            "78:5E:A2:4B:49:D2"
        );
        assert_eq!(
            validate_mac_address("  AA:BB:CC:DD:EE:FF ").unwrap(),
            "AA:BB:CC:DD:EE:FF"
        );

        for bad in [
            "",
            "--help",
            "-t",
            "78:5E:A2:4B:49",
            "78:5E:A2:4B:49:D2:00",
            "78-5E-A2-4B-49-D2",
            "GG:5E:A2:4B:49:D2",
            "78:5E:A2:4B:49:D2; id",
            "78:5E:A2:4B:49:D2\nscan on",
        ] {
            assert!(
                validate_mac_address(bad).is_err(),
                "expected validate_mac_address to reject '{bad}'"
            );
        }
    }

    #[test]
    fn parses_bluetoothctl_show_and_devices() {
        let show_out = "\
Controller AA:11:22:33:44:55 (public)
\tName: dssi-tv
\tPowered: yes
\tDiscoverable: no
\tDiscovering: yes
";
        assert_eq!(parse_bluetoothctl_show(show_out), (true, true));

        let devices_out = "\
\x1b[0;94mDevice 78:5e:a2:4b:49:d2 HK Onyx Studio 7\x1b[0m
Device 11:22:33:44:55:66 Living Room Keyboard
Device INVALID_MAC Bad Line
";
        let parsed = parse_bluetoothctl_devices(devices_out);
        assert_eq!(parsed.len(), 2);
        assert_eq!(
            parsed[0],
            ("78:5E:A2:4B:49:D2".to_string(), "HK Onyx Studio 7".to_string())
        );
        assert_eq!(
            parsed[1],
            (
                "11:22:33:44:55:66".to_string(),
                "Living Room Keyboard".to_string()
            )
        );
    }

    #[test]
    fn merges_and_sorts_bluetooth_devices_with_type_classification() {
        let all = vec![
            ("AA:BB:CC:DD:EE:01".to_string(), "New Earbuds".to_string()),
            ("AA:BB:CC:DD:EE:02".to_string(), "Magic Keyboard".to_string()),
            (
                "AA:BB:CC:DD:EE:03".to_string(),
                "HK Onyx Studio 7".to_string(),
            ),
        ];
        let paired = vec![
            ("AA:BB:CC:DD:EE:02".to_string(), "Magic Keyboard".to_string()),
            (
                "AA:BB:CC:DD:EE:03".to_string(),
                "HK Onyx Studio 7".to_string(),
            ),
        ];
        let connected = vec![(
            "AA:BB:CC:DD:EE:03".to_string(),
            "HK Onyx Studio 7".to_string(),
        )];

        let list = build_bluetooth_device_list(&all, &paired, &connected);
        assert_eq!(list.len(), 3);

        assert_eq!(list[0].mac, "AA:BB:CC:DD:EE:03");
        assert!(list[0].connected);
        assert!(list[0].paired);
        assert_eq!(list[0].device_type, "audio");

        assert_eq!(list[1].mac, "AA:BB:CC:DD:EE:02");
        assert!(!list[1].connected);
        assert!(list[1].paired);
        assert_eq!(list[1].device_type, "input");

        assert_eq!(list[2].mac, "AA:BB:CC:DD:EE:01");
        assert!(!list[2].connected);
        assert!(!list[2].paired);
        assert_eq!(list[2].device_type, "audio");
    }
}
