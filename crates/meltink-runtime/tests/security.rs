//! Security regression tests (PROOF.md §6): SSRF, egress, HMAC replay.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::net::IpAddr;

use meltink_runtime::guard;

fn ip(s: &str) -> IpAddr {
    s.parse().unwrap()
}

#[test]
fn ssrf_blocks_all_internal_ranges() {
    for s in [
        "127.0.0.1",
        "10.0.0.1",
        "172.16.5.5",
        "192.168.0.1",
        "169.254.169.254",
        "100.64.0.1",
        "0.0.0.0",
        "192.0.2.1",
        "198.51.100.1",
        "203.0.113.1",
        "224.0.0.1",
        "255.255.255.255",
    ] {
        assert!(guard::is_blocked_ip(ip(s)), "{s} must be blocked");
    }
}

#[test]
fn ssrf_blocks_ipv4_mapped_ipv6() {
    assert!(guard::is_blocked_ip(ip("::ffff:127.0.0.1")));
    assert!(guard::is_blocked_ip(ip("::ffff:169.254.169.254")));
    assert!(guard::is_blocked_ip(ip("::1")));
    assert!(!guard::is_blocked_ip(ip("::ffff:1.1.1.1")));
}

#[test]
fn egress_denies_non_allowlisted() {
    let allow = vec!["api.ok.com".to_string()];
    assert!(guard::check_egress("api.ok.com", &allow).is_ok());
    assert!(guard::check_egress("evil.com", &allow).is_err());
    // No suffix/wildcard leakage.
    assert!(guard::check_egress("sub.api.ok.com", &allow).is_err());
}

#[test]
fn resolved_rejects_any_blocked() {
    // One public + one internal must fail (defends against DNS multi-A).
    let ips = vec![ip("1.1.1.1"), ip("10.0.0.1")];
    assert!(guard::check_resolved(&ips).is_err());
    let ok = vec![ip("1.1.1.1"), ip("8.8.8.8")];
    assert!(guard::check_resolved(&ok).is_ok());
}
