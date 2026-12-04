use crate::config::{MAX_WIFI_PASSWORD_LEN, MAX_WIFI_SSID_LEN};
use crate::error::{AppError, AppResult};
#[cfg(not(target_os = "macos"))]
use crate::launcher::chrome::sanitize_child_env;
use crate::remote::server::detect_local_ipv4;
use serde::Serialize;
use std::collections::{HashMap, HashSet};
#[cfg(not(target_os = "macos"))]
use std::process::Command;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WifiNetwork {
    pub ssid: String,
    pub bssid: String,
    pub signal: u8,
    pub bars: u8,
    pub security: String,
    pub secured: bool,
    pub connected: bool,
    pub saved: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WifiStatus {
    pub supported: bool,
    pub enabled: bool,
    pub current_ssid: Option<String>,
    pub ip_address: Option<String>,
    pub networks: Vec<WifiNetwork>,
}

/// Strict SSID validator preventing flag/argument injection and control-character smuggling.
pub fn validate_ssid(ssid: &str) -> AppResult<&str> {
    let trimmed = ssid.trim();
    if trimmed.is_empty() {
        return Err(AppError::InvalidInput("ชื่อเครือข่าย Wi-Fi ว่างเปล่า".to_string()));
    }
    if trimmed.len() > MAX_WIFI_SSID_LEN {
        return Err(AppError::InvalidInput(
            "ชื่อเครือข่าย Wi-Fi ยาวเกินกว่าที่ระบบกำหนด".to_string(),
        ));
    }
    if trimmed.starts_with('-') {
        return Err(AppError::InvalidInput(
            "ชื่อเครือข่าย Wi-Fi ไม่สามารถขึ้นต้นด้วยเครื่องหมาย - ได้".to_string(),
        ));
    }
    if trimmed.chars().any(|c| c.is_control()) {
        return Err(AppError::InvalidInput(
            "ชื่อเครือข่าย Wi-Fi มีอักขระที่ไม่ได้รับอนุญาต".to_string(),
        ));
    }
    Ok(trimmed)
}

/// Validates a Wi-Fi passphrase without logging or echoing its contents.
pub fn validate_wifi_password(password: &str) -> AppResult<&str> {
    if password.is_empty() {
        return Err(AppError::InvalidInput("กรุณากรอกรหัสผ่าน Wi-Fi".to_string()));
    }
    if password.len() > MAX_WIFI_PASSWORD_LEN {
        return Err(AppError::InvalidInput(
            "รหัสผ่าน Wi-Fi ยาวเกินกว่าที่ระบบกำหนด".to_string(),
        ));
    }
    if password.chars().any(|c| c.is_control()) {
        return Err(AppError::InvalidInput(
            "รหัสผ่าน Wi-Fi มีอักขระที่ไม่ได้รับอนุญาต".to_string(),
        ));
    }
    Ok(password)
}

/// Maps 0..=100 Wi-Fi signal percentage to 1..=4 SVG signal bars.
pub fn signal_to_bars(signal: u8) -> u8 {
    match signal {
        0..=24 => 1,
        25..=49 => 2,
        50..=74 => 3,
        _ => 4,
    }
}

/// Splits a single line produced by `nmcli -t -e yes` (where `:` and `\` inside field values
/// are backslash-escaped as `\:` and `\\`).
pub fn split_nmcli_terse_fields(line: &str) -> Vec<String> {
    let mut fields = Vec::new();
    let mut current = String::new();
    let mut chars = line.chars();

    while let Some(ch) = chars.next() {
        if ch == '\\' {
            match chars.next() {
                Some(escaped) => current.push(escaped),
                None => current.push('\\'),
            }
        } else if ch == ':' {
            fields.push(std::mem::take(&mut current));
        } else {
            current.push(ch);
        }
    }
    fields.push(current);
    fields
}

/// Parses `nmcli -t -e yes -f NAME,TYPE connection show` output into a set of saved Wi-Fi SSIDs/profiles.
pub fn parse_nmcli_saved_wifi_connections(output: &str) -> HashSet<String> {
    let mut saved = HashSet::new();
    for line in output.lines() {
        if line.trim().is_empty() {
            continue;
        }
        let fields = split_nmcli_terse_fields(line);
        if fields.len() >= 2 && fields[1].trim() == "802-11-wireless" {
            let name = fields[0].trim();
            if !name.is_empty() {
                saved.insert(name.to_string());
            }
        }
    }
    saved
}

/// Parses `nmcli -t -e yes -f IN-USE,SSID,BSSID,SIGNAL,SECURITY device wifi list` output,
/// deduplicating BSSIDs per SSID (keeping connected or strongest signal) and sorting consistently.
pub fn parse_nmcli_wifi_list(output: &str, saved_ssids: &HashSet<String>) -> Vec<WifiNetwork> {
    let mut by_ssid: HashMap<String, WifiNetwork> = HashMap::new();

    for line in output.lines() {
        if line.trim().is_empty() {
            continue;
        }
        let fields = split_nmcli_terse_fields(line);
        if fields.len() < 5 {
            continue;
        }

        let connected = fields[0].trim() == "*";
        let ssid = fields[1].trim().to_string();
        if ssid.is_empty() {
            continue;
        }

        let bssid = fields[2].trim().to_string();
        let signal = fields[3].trim().parse::<u8>().unwrap_or(0).min(100);
        let raw_security = fields[4].trim();
        let secured = !raw_security.is_empty() && raw_security != "--";
        let security = if secured {
            raw_security.to_string()
        } else {
            "Open".to_string()
        };
        let saved = connected || saved_ssids.contains(&ssid);

        let candidate = WifiNetwork {
            ssid: ssid.clone(),
            bssid,
            signal,
            bars: signal_to_bars(signal),
            security,
            secured,
            connected,
            saved,
        };

        match by_ssid.get(&ssid) {
            Some(existing) => {
                let replace = (!existing.connected && candidate.connected)
                    || (existing.connected == candidate.connected
                        && candidate.signal > existing.signal);
                if replace {
                    by_ssid.insert(ssid, candidate);
                }
            }
            None => {
                by_ssid.insert(ssid, candidate);
            }
        }
    }

    let mut networks: Vec<WifiNetwork> = by_ssid.into_values().collect();
    networks.sort_by(|a, b| {
        b.connected
            .cmp(&a.connected)
            .then_with(|| b.saved.cmp(&a.saved))
            .then_with(|| b.signal.cmp(&a.signal))
            .then_with(|| a.ssid.cmp(&b.ssid))
    });
    networks
}

#[cfg(not(target_os = "macos"))]
fn run_nmcli(args: &[&str], sensitive: bool) -> AppResult<String> {
    let mut cmd = Command::new("nmcli");
    sanitize_child_env(&mut cmd);
    let output = cmd
        .args(args)
        .env("LC_ALL", "C.UTF-8")
        .env("LANG", "C.UTF-8")
        .output()
        .map_err(|err| {
            eprintln!("[network] Failed to invoke nmcli: {err}");
            AppError::Network("ไม่สามารถเชื่อมต่อระบบจัดการ Wi-Fi (nmcli) ได้".to_string())
        })?;

    if !output.status.success() {
        if sensitive {
            eprintln!(
                "[network] Sensitive nmcli command failed ({}) — details redacted",
                output.status
            );
            return Err(AppError::Network(
                "ไม่สามารถเชื่อมต่อ Wi-Fi ได้ (รหัสผ่านไม่ถูกต้องหรือเครือข่ายไม่ตอบสนอง)"
                    .to_string(),
            ));
        } else {
            let stderr = String::from_utf8_lossy(&output.stderr);
            eprintln!(
                "[network] Command nmcli {:?} failed ({}): {}",
                args,
                output.status,
                stderr.trim()
            );
            return Err(AppError::Network("ไม่สามารถดำเนินการกับระบบ Wi-Fi ได้".to_string()));
        }
    }

    Ok(String::from_utf8_lossy(&output.stdout).to_string())
}

pub fn get_wifi_status(rescan: bool) -> AppResult<WifiStatus> {
    #[cfg(target_os = "macos")]
    {
        let _ = rescan;
        let ip = detect_local_ipv4();
        Ok(WifiStatus {
            supported: false,
            enabled: ip != "127.0.0.1",
            current_ssid: None,
            ip_address: if ip == "127.0.0.1" { None } else { Some(ip) },
            networks: Vec::new(),
        })
    }

    #[cfg(not(target_os = "macos"))]
    {
        let radio_out = run_nmcli(&["radio", "wifi"], false)?;
        let enabled = radio_out.trim().eq_ignore_ascii_case("enabled");

        if !enabled {
            return Ok(WifiStatus {
                supported: true,
                enabled: false,
                current_ssid: None,
                ip_address: None,
                networks: Vec::new(),
            });
        }

        let saved_out = run_nmcli(
            &["-t", "-e", "yes", "-f", "NAME,TYPE", "connection", "show"],
            false,
        )
        .unwrap_or_default();
        let saved_ssids = parse_nmcli_saved_wifi_connections(&saved_out);

        let rescan_flag = if rescan { "yes" } else { "auto" };
        let list_out = run_nmcli(
            &[
                "-t",
                "-e",
                "yes",
                "-f",
                "IN-USE,SSID,BSSID,SIGNAL,SECURITY",
                "device",
                "wifi",
                "list",
                "--rescan",
                rescan_flag,
            ],
            false,
        )
        .unwrap_or_default();

        let networks = parse_nmcli_wifi_list(&list_out, &saved_ssids);
        let current_ssid = networks
            .iter()
            .find(|n| n.connected)
            .map(|n| n.ssid.clone());

        let ip = detect_local_ipv4();
        let ip_address = if current_ssid.is_some() && ip != "127.0.0.1" {
            Some(ip)
        } else {
            None
        };

        Ok(WifiStatus {
            supported: true,
            enabled,
            current_ssid,
            ip_address,
            networks,
        })
    }
}

pub fn set_wifi_enabled(enabled: bool) -> AppResult<()> {
    #[cfg(target_os = "macos")]
    {
        let _ = enabled;
        Err(AppError::Network(
            "การเปิด/ปิด Wi-Fi จากแอปพลิเคชันรองรับเฉพาะบน Linux".to_string(),
        ))
    }

    #[cfg(not(target_os = "macos"))]
    {
        let state = if enabled { "on" } else { "off" };
        run_nmcli(&["radio", "wifi", state], false)?;
        Ok(())
    }
}

pub fn connect_wifi(ssid: &str, password: Option<&str>) -> AppResult<()> {
    let valid_ssid = validate_ssid(ssid)?;

    #[cfg(target_os = "macos")]
    {
        if let Some(pw) = password {
            validate_wifi_password(pw)?;
        }
        let _ = valid_ssid;
        Err(AppError::Network(
            "การเชื่อมต่อ Wi-Fi จากแอปพลิเคชันรองรับเฉพาะบน Linux".to_string(),
        ))
    }

    #[cfg(not(target_os = "macos"))]
    {
        if let Some(raw_pw) = password {
            let valid_pw = validate_wifi_password(raw_pw)?;
            // `sensitive = true` guarantees passphrase and stderr are never logged.
            run_nmcli(
                &["device", "wifi", "connect", valid_ssid, "password", valid_pw],
                true,
            )?;
            return Ok(());
        }

        // No password supplied: prefer saved profile activation first, then open-network connect.
        if run_nmcli(&["connection", "up", "id", valid_ssid], false).is_ok() {
            return Ok(());
        }
        run_nmcli(&["device", "wifi", "connect", valid_ssid], false)?;
        Ok(())
    }
}

pub fn disconnect_wifi(ssid: &str) -> AppResult<()> {
    let valid_ssid = validate_ssid(ssid)?;

    #[cfg(target_os = "macos")]
    {
        let _ = valid_ssid;
        Err(AppError::Network(
            "การตัดการเชื่อมต่อ Wi-Fi จากแอปพลิเคชันรองรับเฉพาะบน Linux".to_string(),
        ))
    }

    #[cfg(not(target_os = "macos"))]
    {
        run_nmcli(&["connection", "down", "id", valid_ssid], false)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_nmcli_terse_fields_preserving_escaped_colons() {
        let line = r"*:Office\:5G:AA\:BB\:CC\:DD\:EE\:FF:84:WPA2";
        let fields = split_nmcli_terse_fields(line);
        assert_eq!(
            fields,
            vec!["*", "Office:5G", "AA:BB:CC:DD:EE:FF", "84", "WPA2"]
        );

        let backslash_line = r" :Back\\Slash:11\:22\:33\:44\:55\:66:45:--";
        let fields2 = split_nmcli_terse_fields(backslash_line);
        assert_eq!(
            fields2,
            vec![" ", r"Back\Slash", "11:22:33:44:55:66", "45", "--"]
        );
    }

    #[test]
    fn parses_nmcli_wifi_list_deduplicates_and_sorts_correctly() {
        let saved_raw = "HomeNet:802-11-wireless\nWired connection 1:802-3-ethernet\nCafeFree:802-11-wireless\n";
        let saved = parse_nmcli_saved_wifi_connections(saved_raw);
        assert!(saved.contains("HomeNet"));
        assert!(saved.contains("CafeFree"));
        assert!(!saved.contains("Wired connection 1"));

        let list_raw = "\
 :Neighbor5G:10\\:20\\:30\\:40\\:50\\:01:92:WPA2 WPA3
 :HomeNet:10\\:20\\:30\\:40\\:50\\:02:60:WPA2
*:HomeNet:10\\:20\\:30\\:40\\:50\\:03:54:WPA2
 :CafeFree:10\\:20\\:30\\:40\\:50\\:04:38:--
 : :10\\:20\\:30\\:40\\:50\\:05:80:WPA2
";
        let nets = parse_nmcli_wifi_list(list_raw, &saved);
        assert_eq!(nets.len(), 3);

        // Connected network comes first even if another BSSID had slightly higher signal
        assert_eq!(nets[0].ssid, "HomeNet");
        assert!(nets[0].connected);
        assert!(nets[0].saved);
        assert_eq!(nets[0].signal, 54);
        assert_eq!(nets[0].bars, 3);
        assert!(nets[0].secured);

        // Saved network comes before unsaved stronger network
        assert_eq!(nets[1].ssid, "CafeFree");
        assert!(!nets[1].connected);
        assert!(nets[1].saved);
        assert!(!nets[1].secured);
        assert_eq!(nets[1].security, "Open");
        assert_eq!(nets[1].bars, 2);

        // Unsaved network sorted by signal
        assert_eq!(nets[2].ssid, "Neighbor5G");
        assert!(!nets[2].saved);
        assert_eq!(nets[2].bars, 4);
    }

    #[test]
    fn validates_ssid_and_blocks_flag_or_control_injection() {
        assert_eq!(validate_ssid("Living Room 5G").unwrap(), "Living Room 5G");
        assert_eq!(validate_ssid("DSSI-TV_2.4G").unwrap(), "DSSI-TV_2.4G");

        assert!(validate_ssid("").is_err());
        assert!(validate_ssid("   ").is_err());
        assert!(validate_ssid("-flag").is_err());
        assert!(validate_ssid("--help").is_err());
        assert!(validate_ssid("wifi\npassword").is_err());
        assert!(validate_ssid("wifi\0null").is_err());
        assert!(validate_ssid(&"a".repeat(65)).is_err());
    }

    #[test]
    fn validates_wifi_password_bounds_and_control_chars() {
        assert_eq!(validate_wifi_password("secret1234").unwrap(), "secret1234");
        assert!(validate_wifi_password("").is_err());
        assert!(validate_wifi_password("bad\npass").is_err());
        assert!(validate_wifi_password(&"x".repeat(129)).is_err());
    }
}
