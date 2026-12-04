use crate::config::REMOTE_TOKEN_LENGTH;
use axum::http::{header, HeaderMap};
use rand::rngs::OsRng;
use rand::Rng;
use std::hint::black_box;
use std::net::IpAddr;

/// Unambiguous uppercase/digit alphabet (32 symbols -> 5 bits per char, 50 bits for 10 chars).
pub const TOKEN_ALPHABET: &[u8] = b"ABCDEFGHJKLMNPQRSTUVWXYZ23456789";

/// Generates a cryptographically secure session pairing token using the OS CSPRNG (`OsRng`).
pub fn generate_session_token() -> String {
    let mut rng = OsRng;
    (0..REMOTE_TOKEN_LENGTH)
        .map(|_| {
            let idx = rng.gen_range(0..TOKEN_ALPHABET.len());
            TOKEN_ALPHABET[idx] as char
        })
        .collect()
}

/// Constant-time byte-slice comparison to prevent timing side-channel attacks on token verification.
///
/// Always evaluates every position up to `max(a.len(), b.len())` with bitwise XOR accumulation
/// and never short-circuits on mismatching bytes.
pub fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    let max_len = a.len().max(b.len());
    let mut diff: usize = a.len() ^ b.len();

    for i in 0..max_len {
        let left = a.get(i).copied().unwrap_or(0);
        let right = b.get(i).copied().unwrap_or(0);
        diff |= usize::from(left ^ right);
    }

    black_box(diff) == 0
}

/// Validates the HTTP `Host` header against expected local server hosts (DNS Rebinding protection).
pub fn validate_host_header(
    headers: &HeaderMap,
    server_ip: &str,
    bind_addr: IpAddr,
    port: u16,
) -> bool {
    let Some(raw_host) = headers.get(header::HOST).and_then(|v| v.to_str().ok()) else {
        return false;
    };
    let host = raw_host.trim();
    if host.is_empty() {
        return false;
    }

    allowed_host_authorities(server_ip, bind_addr, port)
        .iter()
        .any(|allowed| host.eq_ignore_ascii_case(allowed))
}

/// Validates the `Origin` header on WebSocket upgrades to mitigate Cross-Site WebSocket Hijacking (CSWSH).
///
/// - If `Origin` is absent (non-browser clients), returns `true`.
/// - If `Origin` is present (all browsers send it), it MUST strictly match `http://<allowed_host>`.
pub fn validate_ws_origin(
    headers: &HeaderMap,
    server_ip: &str,
    bind_addr: IpAddr,
    port: u16,
) -> bool {
    let Some(origin_header) = headers.get(header::ORIGIN) else {
        return true;
    };
    let Ok(raw_origin) = origin_header.to_str() else {
        return false;
    };
    let origin = raw_origin.trim();
    if origin.is_empty() {
        return false;
    }

    allowed_host_authorities(server_ip, bind_addr, port)
        .iter()
        .any(|authority| origin.eq_ignore_ascii_case(&format!("http://{authority}")))
}

fn allowed_host_authorities(server_ip: &str, bind_addr: IpAddr, port: u16) -> Vec<String> {
    let mut hosts = vec![
        format!("{server_ip}:{port}"),
        format!("127.0.0.1:{port}"),
        format!("localhost:{port}"),
        format!("[::1]:{port}"),
    ];

    if !bind_addr.is_unspecified() {
        let formatted = match bind_addr {
            IpAddr::V4(v4) => format!("{v4}:{port}"),
            IpAddr::V6(v6) => format!("[{v6}]:{port}"),
        };
        if !hosts.iter().any(|h| h.eq_ignore_ascii_case(&formatted)) {
            hosts.push(formatted);
        }
    }

    if port == 80 {
        hosts.push(server_ip.to_string());
        hosts.push("127.0.0.1".to_string());
        hosts.push("localhost".to_string());
        hosts.push("[::1]".to_string());
    }

    hosts
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::http::HeaderValue;
    use std::net::Ipv4Addr;

    #[test]
    fn generates_csprng_session_tokens_of_expected_length_and_alphabet() {
        let mut prev = String::new();
        for _ in 0..32 {
            let token = generate_session_token();
            assert_eq!(token.len(), REMOTE_TOKEN_LENGTH);
            assert!(token.len() >= 8 && token.len() <= 12);
            assert!(token.bytes().all(|b| TOKEN_ALPHABET.contains(&b)));
            assert_ne!(token, prev);
            prev = token;
        }
    }

    #[test]
    fn constant_time_eq_compares_correctly() {
        assert!(constant_time_eq(b"A7K9M2P4Q8", b"A7K9M2P4Q8"));
        assert!(!constant_time_eq(b"A7K9M2P4Q8", b"A7K9M2P4Q9"));
        assert!(!constant_time_eq(b"A7K9M2P4Q8", b"A7K9M2"));
        assert!(!constant_time_eq(b"", b"A7K9M2P4Q8"));
        assert!(constant_time_eq(b"", b""));
    }

    #[test]
    fn host_header_blocks_dns_rebinding_domains() {
        let bind = IpAddr::V4(Ipv4Addr::UNSPECIFIED);

        let mut ok_headers = HeaderMap::new();
        ok_headers.insert(header::HOST, HeaderValue::from_static("192.168.1.45:8765"));
        assert!(validate_host_header(&ok_headers, "192.168.1.45", bind, 8765));

        let mut local_headers = HeaderMap::new();
        local_headers.insert(header::HOST, HeaderValue::from_static("localhost:8765"));
        assert!(validate_host_header(
            &local_headers,
            "192.168.1.45",
            bind,
            8765
        ));

        let mut evil_headers = HeaderMap::new();
        evil_headers.insert(header::HOST, HeaderValue::from_static("evil.attacker.com:8765"));
        assert!(!validate_host_header(
            &evil_headers,
            "192.168.1.45",
            bind,
            8765
        ));

        let empty_headers = HeaderMap::new();
        assert!(!validate_host_header(
            &empty_headers,
            "192.168.1.45",
            bind,
            8765
        ));
    }

    #[test]
    fn ws_origin_check_allows_matching_origin_and_blocks_cross_site_origins() {
        let bind = IpAddr::V4(Ipv4Addr::UNSPECIFIED);

        // No Origin header (native/non-browser client) -> allowed
        let no_origin = HeaderMap::new();
        assert!(validate_ws_origin(&no_origin, "192.168.1.45", bind, 8765));

        // Exact matching LAN IP origin -> allowed
        let mut lan_origin = HeaderMap::new();
        lan_origin.insert(
            header::ORIGIN,
            HeaderValue::from_static("http://192.168.1.45:8765"),
        );
        assert!(validate_ws_origin(&lan_origin, "192.168.1.45", bind, 8765));

        // Exact matching localhost origin -> allowed
        let mut local_origin = HeaderMap::new();
        local_origin.insert(
            header::ORIGIN,
            HeaderValue::from_static("http://localhost:8765"),
        );
        assert!(validate_ws_origin(
            &local_origin,
            "192.168.1.45",
            bind,
            8765
        ));

        // Malicious cross-site origin -> blocked (CSWSH defense)
        let mut evil_origin = HeaderMap::new();
        evil_origin.insert(header::ORIGIN, HeaderValue::from_static("https://evil.example"));
        assert!(!validate_ws_origin(&evil_origin, "192.168.1.45", bind, 8765));

        // Wrong port -> blocked
        let mut wrong_port = HeaderMap::new();
        wrong_port.insert(
            header::ORIGIN,
            HeaderValue::from_static("http://192.168.1.45:9999"),
        );
        assert!(!validate_ws_origin(&wrong_port, "192.168.1.45", bind, 8765));
    }
}
