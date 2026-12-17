//! Shared LAN security primitives: private-LAN / loopback IP validation, HTTP Origin
//! verification, constant-time token comparison, payload sanitization, and rate limiting.

use std::collections::{HashMap, VecDeque};
use std::net::IpAddr;
use std::time::{Duration, Instant};

/// Returns `true` only when `ip` is loopback, RFC 1918 private IPv4, link-local,
/// or IPv6 loopback / ULA (`fc00::/7`) / link-local (`fe80::/10`).
pub fn is_private_lan_or_loopback(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => v4.is_loopback() || v4.is_private() || v4.is_link_local(),
        IpAddr::V6(v6) => {
            if let Some(mapped) = v6.to_ipv4_mapped() {
                return mapped.is_loopback() || mapped.is_private() || mapped.is_link_local();
            }
            if v6.is_loopback() {
                return true;
            }
            let segs = v6.segments();
            // Unique Local Address (fc00::/7) or Unicast Link-Local (fe80::/10)
            (segs[0] & 0xfe00) == 0xfc00 || (segs[0] & 0xffc0) == 0xfe80
        }
    }
}

/// Validates an HTTP `Origin` header (when present) to block cross-site requests from
/// public internet origins and `"null"` sandboxed origins.
pub fn validate_http_origin(headers: &HashMap<String, String>) -> Result<(), &'static str> {
    let Some(raw_origin) = headers.get("origin") else {
        return Ok(());
    };
    let origin = raw_origin.trim();
    if origin.is_empty() || origin.eq_ignore_ascii_case("null") {
        return Err("Origin not permitted");
    }
    let rest = origin
        .strip_prefix("http://")
        .or_else(|| origin.strip_prefix("https://"))
        .ok_or("Origin scheme not permitted")?;
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    if authority.is_empty() || authority.contains('@') {
        return Err("Origin not permitted");
    }
    let host = if let Some(bracketed) = authority.strip_prefix('[') {
        bracketed
            .split(']')
            .next()
            .unwrap_or("")
            .to_ascii_lowercase()
    } else {
        authority
            .split(':')
            .next()
            .unwrap_or("")
            .to_ascii_lowercase()
    };
    if host.is_empty() {
        return Err("Origin not permitted");
    }
    if host == "localhost"
        || (host.ends_with(".local")
            && host.len() > 6
            && host
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'.'))
    {
        return Ok(());
    }
    if let Ok(ip) = host.parse::<IpAddr>() {
        if is_private_lan_or_loopback(ip) {
            return Ok(());
        }
    }
    Err("Origin not permitted")
}

/// Constant-time byte comparison for pairing codes and bearer/session tokens.
pub fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    let max_len = a.len().max(b.len());
    let mut diff: u8 = if a.len() == b.len() { 0 } else { 1 };
    for i in 0..max_len {
        let ba = a.get(i).copied().unwrap_or(0);
        let bb = b.get(i).copied().unwrap_or(0);
        diff |= ba ^ bb;
    }
    diff == 0
}

/// Sanitizes an error message before returning it over a network route so local filesystem
/// paths or SQLite internals are never disclosed.
pub fn sanitize_network_error(msg: &str) -> String {
    let trimmed = msg.trim();
    if trimmed.is_empty() {
        return "Request rejected".to_string();
    }
    let lower = trimmed.to_ascii_lowercase();
    if lower.contains(":\\")
        || lower.contains("\\\\")
        || lower.contains("/users/")
        || lower.contains("/home/")
        || lower.contains("sqlite")
        || lower.contains("rusqlite")
    {
        return "Local resource unavailable".to_string();
    }
    trimmed
        .chars()
        .filter(|c| !c.is_control())
        .take(180)
        .collect()
}

/// Strips control characters and clamps a user-supplied text field to `max_chars`.
pub fn sanitize_text_field(raw: &str, max_chars: usize) -> String {
    let cleaned: String = raw
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    cleaned.trim().chars().take(max_chars).collect()
}

/// Bounded sliding-window per-key rate limiter.
pub struct SlidingRateLimiter {
    max_hits: usize,
    window: Duration,
    buckets: HashMap<String, VecDeque<Instant>>,
}

impl SlidingRateLimiter {
    pub fn new(max_hits: usize, window: Duration) -> Self {
        Self {
            max_hits: max_hits.max(1),
            window,
            buckets: HashMap::new(),
        }
    }

    /// Records an attempt for `key` at `now`. Returns `true` if allowed, `false` if rate-limited.
    pub fn allow(&mut self, key: &str, now: Instant) -> bool {
        if self.buckets.len() > 1024 {
            let window = self.window;
            self.buckets.retain(|_, q| {
                while let Some(&front) = q.front() {
                    if now.saturating_duration_since(front) > window {
                        q.pop_front();
                    } else {
                        break;
                    }
                }
                !q.is_empty()
            });
        }

        let q = self.buckets.entry(key.to_string()).or_default();
        while let Some(&front) = q.front() {
            if now.saturating_duration_since(front) > self.window {
                q.pop_front();
            } else {
                break;
            }
        }
        if q.len() >= self.max_hits {
            return false;
        }
        q.push_back(now);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::{Ipv4Addr, Ipv6Addr};

    #[test]
    fn private_lan_check_allows_rfc1918_and_blocks_public_ips() {
        assert!(is_private_lan_or_loopback(IpAddr::V4(Ipv4Addr::LOCALHOST)));
        assert!(is_private_lan_or_loopback(IpAddr::V4(Ipv4Addr::new(192, 168, 1, 42))));
        assert!(is_private_lan_or_loopback(IpAddr::V4(Ipv4Addr::new(10, 0, 0, 5))));
        assert!(is_private_lan_or_loopback(IpAddr::V4(Ipv4Addr::new(172, 16, 4, 9))));
        assert!(is_private_lan_or_loopback(IpAddr::V4(Ipv4Addr::new(169, 254, 1, 2))));
        assert!(is_private_lan_or_loopback(IpAddr::V6(Ipv6Addr::LOCALHOST)));
        assert!(is_private_lan_or_loopback(IpAddr::V6("fd12:3456:789a::1".parse().unwrap())));
        assert!(is_private_lan_or_loopback(IpAddr::V6("fe80::1".parse().unwrap())));

        assert!(!is_private_lan_or_loopback(IpAddr::V4(Ipv4Addr::new(8, 8, 8, 8))));
        assert!(!is_private_lan_or_loopback(IpAddr::V4(Ipv4Addr::new(1, 1, 1, 1))));
        assert!(!is_private_lan_or_loopback(IpAddr::V4(Ipv4Addr::UNSPECIFIED)));
        assert!(!is_private_lan_or_loopback(IpAddr::V6("2001:4860:4860::8888".parse().unwrap())));
    }

    #[test]
    fn origin_check_allows_local_and_rejects_public_or_null() {
        let mut h = HashMap::new();
        assert!(validate_http_origin(&h).is_ok());

        h.insert("origin".into(), "http://localhost:47450".into());
        assert!(validate_http_origin(&h).is_ok());

        h.insert("origin".into(), "http://192.168.1.25:47450".into());
        assert!(validate_http_origin(&h).is_ok());

        h.insert("origin".into(), "http://booth.local:47450".into());
        assert!(validate_http_origin(&h).is_ok());

        h.insert("origin".into(), "https://evil.example".into());
        assert!(validate_http_origin(&h).is_err());

        h.insert("origin".into(), "null".into());
        assert!(validate_http_origin(&h).is_err());

        h.insert("origin".into(), "file:///C:/test.html".into());
        assert!(validate_http_origin(&h).is_err());
    }

    #[test]
    fn rate_limiter_blocks_burst_and_recovers_after_window() {
        let mut rl = SlidingRateLimiter::new(2, Duration::from_millis(100));
        let t0 = Instant::now();
        assert!(rl.allow("192.168.1.10", t0));
        assert!(rl.allow("192.168.1.10", t0 + Duration::from_millis(10)));
        assert!(!rl.allow("192.168.1.10", t0 + Duration::from_millis(20)));
        assert!(rl.allow("192.168.1.11", t0 + Duration::from_millis(20)));
        assert!(rl.allow("192.168.1.10", t0 + Duration::from_millis(120)));
    }
}
