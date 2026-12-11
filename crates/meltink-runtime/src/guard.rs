//! SSRF and egress guards for host-provided HTTP (ADR-10, docs/14).

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

/// Why a request was rejected.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GuardError {
    /// The host is not in the node's egress allowlist.
    EgressDenied(String),
    /// The URL is malformed or has no host.
    BadUrl(String),
    /// The resolved IP is in a blocked range (SSRF).
    BlockedIp(IpAddr),
    /// DNS resolution failed.
    Dns(String),
}

impl std::fmt::Display for GuardError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            GuardError::EgressDenied(h) => write!(f, "egress to '{h}' is not allowlisted"),
            GuardError::BadUrl(u) => write!(f, "invalid URL: {u}"),
            GuardError::BlockedIp(ip) => write!(f, "request to blocked address {ip}"),
            GuardError::Dns(e) => write!(f, "DNS resolution failed: {e}"),
        }
    }
}

/// Extract the host from an absolute URL (`scheme://host[:port]/path`).
///
/// # Errors
/// Returns [`GuardError::BadUrl`] if the scheme or host is missing.
pub fn url_host(url: &str) -> Result<String, GuardError> {
    let (scheme, rest) = url
        .split_once("://")
        .ok_or_else(|| GuardError::BadUrl(url.to_string()))?;
    if scheme != "http" && scheme != "https" {
        return Err(GuardError::BadUrl(url.to_string()));
    }
    let authority = rest
        .split(['/', '?', '#'])
        .next()
        .ok_or_else(|| GuardError::BadUrl(url.to_string()))?;
    // Strip userinfo.
    let host_port = authority.rsplit('@').next().unwrap_or(authority);
    let host = if host_port.starts_with('[') {
        // IPv6 literal: [::1]:8080
        let end = host_port
            .find(']')
            .ok_or_else(|| GuardError::BadUrl(url.to_string()))?;
        &host_port[1..end]
    } else {
        host_port.split(':').next().unwrap_or(host_port)
    };
    if host.is_empty() {
        return Err(GuardError::BadUrl(url.to_string()));
    }
    Ok(host.to_string())
}

/// Pre-DNS egress check: the host must be in the allowlist (exact match).
///
/// # Errors
/// Returns [`GuardError::EgressDenied`] if not allowed.
pub fn check_egress(host: &str, allow: &[String]) -> Result<(), GuardError> {
    if allow.iter().any(|a| a == host) {
        Ok(())
    } else {
        Err(GuardError::EgressDenied(host.to_string()))
    }
}

/// True if `ip` is in a blocked (internal/special) range.
#[must_use]
pub fn is_blocked_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => is_blocked_v4(v4),
        IpAddr::V6(v6) => is_blocked_v6(v6),
    }
}

fn is_blocked_v4(ip: Ipv4Addr) -> bool {
    let o = ip.octets();
    // 0.0.0.0/8
    o[0] == 0
        // 10.0.0.0/8
        || o[0] == 10
        // 100.64.0.0/10 (CGNAT)
        || (o[0] == 100 && (64..=127).contains(&o[1]))
        // 127.0.0.0/8
        || o[0] == 127
        // 169.254.0.0/16 (link-local)
        || (o[0] == 169 && o[1] == 254)
        // 172.16.0.0/12
        || (o[0] == 172 && (16..=31).contains(&o[1]))
        // 192.0.0.0/24
        || (o[0] == 192 && o[1] == 0 && o[2] == 0)
        // 192.0.2.0/24 (TEST-NET-1)
        || (o[0] == 192 && o[1] == 0 && o[2] == 2)
        // 192.88.99.0/24
        || (o[0] == 192 && o[1] == 88 && o[2] == 99)
        // 192.168.0.0/16
        || (o[0] == 192 && o[1] == 168)
        // 198.18.0.0/15
        || (o[0] == 198 && (18..=19).contains(&o[1]))
        // 198.51.100.0/24 (TEST-NET-2)
        || (o[0] == 198 && o[1] == 51 && o[2] == 100)
        // 203.0.113.0/24 (TEST-NET-3)
        || (o[0] == 203 && o[1] == 0 && o[2] == 113)
        // 224.0.0.0/4 (multicast)
        || (224..=239).contains(&o[0])
        // 240.0.0.0/4 (reserved)
        || o[0] >= 240
}

fn is_blocked_v6(ip: Ipv6Addr) -> bool {
    if ip.is_loopback() || ip.is_unspecified() {
        return true;
    }
    let seg = ip.segments();
    // fe80::/10 link-local
    if seg[0] & 0xffc0 == 0xfe80 {
        return true;
    }
    // fc00::/7 unique-local
    if seg[0] & 0xfe00 == 0xfc00 {
        return true;
    }
    // ff00::/8 multicast
    if seg[0] & 0xff00 == 0xff00 {
        return true;
    }
    // IPv4-mapped ::ffff:0:0/96 -> unwrap and re-check.
    if let Some(v4) = ip.to_ipv4_mapped() {
        return is_blocked_v4(v4);
    }
    false
}

/// Post-DNS check: every resolved IP must be unblocked.
///
/// # Errors
/// Returns [`GuardError::BlockedIp`] for the first blocked address.
pub fn check_resolved(ips: &[IpAddr]) -> Result<(), GuardError> {
    if ips.is_empty() {
        return Err(GuardError::Dns("no addresses".into()));
    }
    for ip in ips {
        if is_blocked_ip(*ip) {
            return Err(GuardError::BlockedIp(*ip));
        }
    }
    Ok(())
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;

    fn ip(s: &str) -> IpAddr {
        s.parse().unwrap()
    }

    #[test]
    fn blocks_internal_v4() {
        for s in [
            "127.0.0.1",
            "10.1.2.3",
            "172.16.0.1",
            "192.168.1.1",
            "169.254.169.254",
            "100.64.0.1",
            "0.0.0.0",
            "192.0.2.1",
            "198.18.0.1",
            "203.0.113.5",
            "224.0.0.1",
            "240.0.0.1",
        ] {
            assert!(is_blocked_ip(ip(s)), "{s} should be blocked");
        }
    }

    #[test]
    fn allows_public_v4() {
        for s in ["1.1.1.1", "8.8.8.8", "93.184.216.34"] {
            assert!(!is_blocked_ip(ip(s)), "{s} should be allowed");
        }
    }

    #[test]
    fn blocks_ipv4_mapped() {
        assert!(is_blocked_ip(ip("::ffff:127.0.0.1")));
        assert!(is_blocked_ip(ip("::ffff:10.0.0.1")));
        assert!(!is_blocked_ip(ip("::ffff:1.1.1.1")));
    }

    #[test]
    fn blocks_internal_v6() {
        for s in ["::1", "::", "fe80::1", "fc00::1", "ff02::1"] {
            assert!(is_blocked_ip(ip(s)), "{s} should be blocked");
        }
    }

    #[test]
    fn extracts_host() {
        assert_eq!(
            url_host("https://api.example.com/x?y=1").unwrap(),
            "api.example.com"
        );
        assert_eq!(url_host("http://h:8080/p").unwrap(), "h");
        assert_eq!(url_host("https://[::1]:9000/p").unwrap(), "::1");
        assert_eq!(url_host("https://user:pw@h/p").unwrap(), "h");
        assert!(url_host("ftp://x").is_err());
        assert!(url_host("no-scheme").is_err());
    }

    #[test]
    fn egress_exact_match() {
        let allow = vec!["api.example.com".to_string()];
        assert!(check_egress("api.example.com", &allow).is_ok());
        assert!(check_egress("evil.example.com", &allow).is_err());
        assert!(check_egress("sub.api.example.com", &allow).is_err());
    }
}
