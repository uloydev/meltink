//! Host-side webhook authenticity and idempotency (docs/14, ADR-08).
//!
//! HMAC verification and dedup happen in the host before any execution is
//! dispatched, so forged or replayed webhooks never start a run.

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use hmac::{Hmac, Mac};
use sha2::Sha256;

type HmacSha256 = Hmac<Sha256>;

/// Outcome of verifying a webhook signature.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VerifyError {
    /// The signature header was missing.
    MissingSignature,
    /// The signature did not match the computed HMAC.
    Mismatch,
    /// The signature was malformed (not hex).
    Malformed,
    /// The request timestamp was outside the tolerance window.
    Stale,
}

impl std::fmt::Display for VerifyError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            VerifyError::MissingSignature => write!(f, "missing signature"),
            VerifyError::Mismatch => write!(f, "signature mismatch"),
            VerifyError::Malformed => write!(f, "malformed signature"),
            VerifyError::Stale => write!(f, "timestamp outside tolerance"),
        }
    }
}

/// Verify an HMAC-SHA256 signature over `body`.
///
/// `signature` is the hex digest from the signature header. `timestamp` is the
/// request timestamp in seconds; if `tolerance` is set, requests older than it
/// are rejected (replay window).
///
/// # Errors
/// Returns [`VerifyError`] on any failure.
pub fn verify_hmac(
    secret: &[u8],
    body: &[u8],
    signature: &str,
    timestamp: Option<i64>,
    tolerance: Option<Duration>,
) -> Result<(), VerifyError> {
    if let (Some(ts), Some(tol)) = (timestamp, tolerance) {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0);
        if (now - ts).unsigned_abs() > tol.as_secs() {
            return Err(VerifyError::Stale);
        }
    }

    let provided = hex::decode(signature.trim()).map_err(|_| VerifyError::Malformed)?;
    let mut mac = HmacSha256::new_from_slice(secret).map_err(|_| VerifyError::Malformed)?;
    mac.update(body);
    mac.verify_slice(&provided)
        .map_err(|_| VerifyError::Mismatch)
}

/// Compute the hex HMAC-SHA256 of `body` (for tests and signing tools).
#[must_use]
pub fn sign(secret: &[u8], body: &[u8]) -> String {
    // HMAC accepts keys of any length, so new_from_slice cannot fail here.
    match HmacSha256::new_from_slice(secret) {
        Ok(mut mac) => {
            mac.update(body);
            hex::encode(mac.finalize().into_bytes())
        }
        Err(_) => String::new(),
    }
}

/// An in-memory dedup store keyed by (trigger, dedup-key) with a TTL.
#[derive(Debug)]
pub struct DedupStore {
    ttl: Duration,
    seen: BTreeMap<(String, String), Instant>,
}

impl DedupStore {
    /// Create a dedup store with the given retention.
    #[must_use]
    pub fn new(ttl: Duration) -> Self {
        Self {
            ttl,
            seen: BTreeMap::new(),
        }
    }

    /// Record `key` for `trigger`. Returns `true` if it is new (first sight),
    /// `false` if it was seen within the TTL (a replay).
    pub fn record(&mut self, trigger: &str, key: &str) -> bool {
        self.gc();
        let k = (trigger.to_string(), key.to_string());
        if let Some(first) = self.seen.get(&k)
            && first.elapsed() < self.ttl
        {
            return false;
        }
        self.seen.insert(k, Instant::now());
        true
    }

    fn gc(&mut self) {
        let ttl = self.ttl;
        self.seen.retain(|_, t| t.elapsed() < ttl);
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;

    #[test]
    fn valid_signature_passes() {
        let body = br#"{"event":"checkout"}"#;
        let sig = sign(b"secret", body);
        assert!(verify_hmac(b"secret", body, &sig, None, None).is_ok());
    }

    #[test]
    fn bad_signature_rejected() {
        let body = b"payload";
        let sig = sign(b"wrong", body);
        assert_eq!(
            verify_hmac(b"secret", body, &sig, None, None),
            Err(VerifyError::Mismatch)
        );
    }

    #[test]
    fn malformed_signature_rejected() {
        assert_eq!(
            verify_hmac(b"secret", b"x", "not-hex", None, None),
            Err(VerifyError::Malformed)
        );
    }

    #[test]
    fn stale_timestamp_rejected() {
        let body = b"x";
        let sig = sign(b"secret", body);
        let old = 1_000_000; // far in the past
        assert_eq!(
            verify_hmac(
                b"secret",
                body,
                &sig,
                Some(old),
                Some(Duration::from_secs(300))
            ),
            Err(VerifyError::Stale)
        );
    }

    #[test]
    fn dedup_blocks_replay() {
        let mut d = DedupStore::new(Duration::from_secs(60));
        assert!(d.record("on_checkout", "evt_1"), "first sight is new");
        assert!(!d.record("on_checkout", "evt_1"), "replay is blocked");
        assert!(d.record("on_checkout", "evt_2"), "different key is new");
        assert!(d.record("other", "evt_1"), "per-trigger scoping");
    }
}
