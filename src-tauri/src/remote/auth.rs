use crate::config::REMOTE_TOKEN_LENGTH;
use axum::http::{header, HeaderMap};
use rand::rngs::OsRng;
use rand::Rng;
use std::hint::black_box;
use std::net::{IpAddr, SocketAddr};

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

/// Parses `(scheme_lower, authority)` from a validated public URL (e.g. `https://tv.trycloudflare.com`).
pub(crate) fn parse_public_origin(public_url: &str) -> Option<(String, String)> {
    let trimmed = public_url.trim();
    let (scheme, rest) = if trimmed.len() > 8 && trimmed[..8].eq_ignore_ascii_case("https://") {
        ("https".to_string(), &trimmed[8..])
    } else if trimmed.len() > 7 && trimmed[..7].eq_ignore_ascii_case("http://") {
        ("http".to_string(), &trimmed[7..])
    } else {
        return None;
    };
    let auth_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let authority = rest[..auth_end].trim();
    if authority.is_empty() {
        return None;
    }
    Some((scheme, authority.to_string()))
}

/// Resolves the effective client IP for auth brute-force rate limiting.
///
/// Only trusts `CF-Connecting-IP` or `X-Forwarded-For` when a public tunnel is active
/// AND the direct TCP peer is loopback (from local `cloudflared` / `tailscale` proxy).
/// Direct LAN clients can never spoof these headers.
pub fn client_ip_for_rate_limit(
    peer_addr: SocketAddr,
    headers: &HeaderMap,
    has_public_tunnel: bool,
) -> IpAddr {
    if has_public_tunnel && peer_addr.ip().is_loopback() {
        if let Some(cf_ip) = headers
            .get("cf-connecting-ip")
            .and_then(|v| v.to_str().ok())
            .and_then(|s| s.trim().parse::<IpAddr>().ok())
        {
            return cf_ip;
        }
        if let Some(xff_ip) = headers
            .get("x-forwarded-for")
            .and_then(|v| v.to_str().ok())
            .and_then(|s| s.split(',').next())
            .and_then(|s| s.trim().parse::<IpAddr>().ok())
        {
            return xff_ip;
        }
    }
    peer_addr.ip()
}

/// Validates the HTTP `Host` header against expected local server hosts and optional active public tunnel host
/// (DNS Rebinding protection).
pub fn validate_host_header(
    headers: &HeaderMap,
    server_ip: &str,
    bind_addr: IpAddr,
    port: u16,
    public_url: Option<&str>,
) -> bool {
    let Some(raw_host) = headers.get(header::HOST).and_then(|v| v.to_str().ok()) else {
        return false;
    };
    let host = raw_host.trim();
    if host.is_empty() {
        return false;
    }

    if allowed_host_authorities(server_ip, bind_addr, port)
        .iter()
        .any(|allowed| host.eq_ignore_ascii_case(allowed))
    {
        return true;
    }

    if let Some((scheme, authority)) = public_url.and_then(parse_public_origin) {
        if host.eq_ignore_ascii_case(&authority) {
            return true;
        }
        if !authority.contains(':') {
            let default_port = if scheme == "https" { 443 } else { 80 };
            if host.eq_ignore_ascii_case(&format!("{authority}:{default_port}")) {
                return true;
            }
        } else if let Some((authority_host, _)) = authority.rsplit_once(':') {
            if host.eq_ignore_ascii_case(authority_host) {
                return true;
            }
        }
    }

    false
}

/// Returns `true` when `raw_host` is a strict Tailscale Funnel hostname (`<node>.ts.net[:port]`).
pub(crate) fn is_tailscale_funnel_host_header(raw_host: &str) -> bool {
    let trimmed = raw_host.trim();
    if trimmed.is_empty() || trimmed.contains('/') || trimmed.contains('@') {
        return false;
    }
    let (raw_name, port_opt) = match trimmed.rsplit_once(':') {
        Some((h, p)) => (h, Some(p)),
        None => (trimmed, None),
    };
    let valid_port = port_opt.is_none_or(|p| p.parse::<u16>().is_ok_and(|n| n > 0));
    let host = raw_name.to_ascii_lowercase();
    valid_port
        && host.ends_with(".ts.net")
        && host.len() > ".ts.net".len()
        && !host.starts_with('.')
        && !host.starts_with('-')
        && !host.contains("..")
        && host
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-'))
}

/// Validates the `Origin` header on WebSocket upgrades to mitigate Cross-Site WebSocket Hijacking (CSWSH).
///
/// - If `Origin` is absent (non-browser clients), returns `true`.
/// - If `Origin` is present (all browsers send it), it MUST strictly match `http://<allowed_host>`
///   or the exact active public tunnel origin (`https://<tunnel_host>`).
pub fn validate_ws_origin(
    headers: &HeaderMap,
    server_ip: &str,
    bind_addr: IpAddr,
    port: u16,
    public_url: Option<&str>,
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

    if allowed_host_authorities(server_ip, bind_addr, port)
        .iter()
        .any(|authority| origin.eq_ignore_ascii_case(&format!("http://{authority}")))
    {
        return true;
    }

    if let Some((scheme, authority)) = public_url.and_then(parse_public_origin) {
        if origin.eq_ignore_ascii_case(&format!("{scheme}://{authority}")) {
            return true;
        }
    }

    false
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
        assert!(validate_host_header(
            &ok_headers,
            "192.168.1.45",
            bind,
            8765,
            None
        ));

        let mut local_headers = HeaderMap::new();
        local_headers.insert(header::HOST, HeaderValue::from_static("localhost:8765"));
        assert!(validate_host_header(
            &local_headers,
            "192.168.1.45",
            bind,
            8765,
            None
        ));

        let mut evil_headers = HeaderMap::new();
        evil_headers.insert(header::HOST, HeaderValue::from_static("evil.attacker.com:8765"));
        assert!(!validate_host_header(
            &evil_headers,
            "192.168.1.45",
            bind,
            8765,
            None
        ));

        let empty_headers = HeaderMap::new();
        assert!(!validate_host_header(
            &empty_headers,
            "192.168.1.45",
            bind,
            8765,
            None
        ));

        // Public tunnel host allowed only when matching active public URL
        let mut tunnel_headers = HeaderMap::new();
        tunnel_headers.insert(
            header::HOST,
            HeaderValue::from_static("abc-123.trycloudflare.com"),
        );
        assert!(!validate_host_header(
            &tunnel_headers,
            "192.168.1.45",
            bind,
            8765,
            None
        ));
        assert!(validate_host_header(
            &tunnel_headers,
            "192.168.1.45",
            bind,
            8765,
            Some("https://abc-123.trycloudflare.com")
        ));
        assert!(!validate_host_header(
            &evil_headers,
            "192.168.1.45",
            bind,
            8765,
            Some("https://abc-123.trycloudflare.com")
        ));

        // Explicit-port Tailscale Funnel URL accepts both `<host>:<port>` and stripped `<host>`,
        // while still rejecting other `.ts.net` hosts or spoofing suffixes.
        let mut ts_port_headers = HeaderMap::new();
        ts_port_headers.insert(
            header::HOST,
            HeaderValue::from_static("tv.tail1234.ts.net:8443"),
        );
        let mut ts_plain_headers = HeaderMap::new();
        ts_plain_headers.insert(header::HOST, HeaderValue::from_static("tv.tail1234.ts.net"));
        let mut ts_evil_headers = HeaderMap::new();
        ts_evil_headers.insert(header::HOST, HeaderValue::from_static("evil.ts.net"));
        let mut ts_spoof_headers = HeaderMap::new();
        ts_spoof_headers.insert(
            header::HOST,
            HeaderValue::from_static("tv.tail1234.ts.net.evil.com"),
        );

        assert!(validate_host_header(
            &ts_port_headers,
            "192.168.1.45",
            bind,
            8765,
            Some("https://tv.tail1234.ts.net:8443")
        ));
        assert!(validate_host_header(
            &ts_plain_headers,
            "192.168.1.45",
            bind,
            8765,
            Some("https://tv.tail1234.ts.net:8443")
        ));
        assert!(!validate_host_header(
            &ts_evil_headers,
            "192.168.1.45",
            bind,
            8765,
            Some("https://tv.tail1234.ts.net:8443")
        ));
        assert!(!validate_host_header(
            &ts_spoof_headers,
            "192.168.1.45",
            bind,
            8765,
            Some("https://tv.tail1234.ts.net:8443")
        ));
    }

    #[test]
    fn ws_origin_check_allows_matching_origin_and_blocks_cross_site_origins() {
        let bind = IpAddr::V4(Ipv4Addr::UNSPECIFIED);

        // No Origin header (native/non-browser client) -> allowed
        let no_origin = HeaderMap::new();
        assert!(validate_ws_origin(
            &no_origin,
            "192.168.1.45",
            bind,
            8765,
            None
        ));

        // Exact matching LAN IP origin -> allowed
        let mut lan_origin = HeaderMap::new();
        lan_origin.insert(
            header::ORIGIN,
            HeaderValue::from_static("http://192.168.1.45:8765"),
        );
        assert!(validate_ws_origin(
            &lan_origin,
            "192.168.1.45",
            bind,
            8765,
            None
        ));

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
            8765,
            None
        ));

        // Malicious cross-site origin -> blocked (CSWSH defense)
        let mut evil_origin = HeaderMap::new();
        evil_origin.insert(header::ORIGIN, HeaderValue::from_static("https://evil.example"));
        assert!(!validate_ws_origin(
            &evil_origin,
            "192.168.1.45",
            bind,
            8765,
            None
        ));

        // Wrong port -> blocked
        let mut wrong_port = HeaderMap::new();
        wrong_port.insert(
            header::ORIGIN,
            HeaderValue::from_static("http://192.168.1.45:9999"),
        );
        assert!(!validate_ws_origin(
            &wrong_port,
            "192.168.1.45",
            bind,
            8765,
            None
        ));

        // Public tunnel HTTPS origin allowed only when active public URL matches
        let mut tunnel_origin = HeaderMap::new();
        tunnel_origin.insert(
            header::ORIGIN,
            HeaderValue::from_static("https://tv.tail123.ts.net"),
        );
        assert!(!validate_ws_origin(
            &tunnel_origin,
            "192.168.1.45",
            bind,
            8765,
            None
        ));
        assert!(validate_ws_origin(
            &tunnel_origin,
            "192.168.1.45",
            bind,
            8765,
            Some("https://tv.tail123.ts.net")
        ));
        assert!(!validate_ws_origin(
            &evil_origin,
            "192.168.1.45",
            bind,
            8765,
            Some("https://tv.tail123.ts.net")
        ));
    }

    #[test]
    fn client_ip_for_rate_limit_trusts_forwarded_headers_only_from_loopback_tunnel() {
        let mut headers = HeaderMap::new();
        headers.insert("cf-connecting-ip", HeaderValue::from_static("203.0.113.10"));
        headers.insert(
            "x-forwarded-for",
            HeaderValue::from_static("198.51.100.7, 127.0.0.1"),
        );

        let loopback = SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 54321);
        let lan_peer = SocketAddr::new(IpAddr::V4(Ipv4Addr::new(192, 168, 1, 88)), 54321);

        assert_eq!(
            client_ip_for_rate_limit(loopback, &headers, true),
            IpAddr::V4(Ipv4Addr::new(203, 0, 113, 10))
        );
        assert_eq!(
            client_ip_for_rate_limit(loopback, &headers, false),
            IpAddr::V4(Ipv4Addr::LOCALHOST)
        );
        // Non-loopback LAN client cannot spoof CF-Connecting-IP even when tunnel is active
        assert_eq!(
            client_ip_for_rate_limit(lan_peer, &headers, true),
            IpAddr::V4(Ipv4Addr::new(192, 168, 1, 88))
        );
    }
}
