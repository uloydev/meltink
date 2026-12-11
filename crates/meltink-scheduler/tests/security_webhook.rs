//! Webhook HMAC + dedup regression (PROOF.md §6).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::time::Duration;

use meltink_scheduler::webhook::{DedupStore, VerifyError, sign, verify_hmac};

#[test]
fn forged_signature_rejected() {
    let body = b"{\"event\":\"x\"}";
    let forged = sign(b"attacker", body);
    assert_eq!(
        verify_hmac(b"secret", body, &forged, None, None),
        Err(VerifyError::Mismatch)
    );
}

#[test]
fn replay_is_deduped() {
    let mut d = DedupStore::new(Duration::from_secs(60));
    assert!(d.record("t", "evt"));
    assert!(!d.record("t", "evt"), "replay must be a no-op");
}
