//! Storage semantics: migrations, checkpoint idempotency, atomic boundary,
//! timer claim-once, resume, scoped state, dedup, GC.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use meltink_storage::{Checkpoint, Delivery, ResumeOutcome, SqliteBackend, StateScope, Timer};

fn backend() -> SqliteBackend {
    SqliteBackend::open_in_memory().unwrap()
}

fn cp(exec: &str, node: &str, item: &str) -> Checkpoint {
    Checkpoint {
        execution_id: exec.into(),
        node_id: node.into(),
        port: "out".into(),
        item_id: item.into(),
        idempotency_key: item.into(),
        content_type: "application/json".into(),
        payload: b"{}".to_vec(),
        headers_json: "[]".into(),
    }
}

#[test]
fn migrates_to_current_version() {
    let b = backend();
    assert_eq!(b.schema_version().unwrap(), 1);
    // idempotent
    b.migrate().unwrap();
    assert_eq!(b.schema_version().unwrap(), 1);
}

#[test]
fn checkpoint_insert_is_idempotent() {
    let b = backend();
    let c = cp("e", "n", "i1");
    b.put_checkpoint(&c).unwrap();
    b.put_checkpoint(&c).unwrap(); // no error, no duplicate
}

#[test]
fn complete_boundary_writes_checkpoints_and_deliveries() {
    let mut b = backend();
    let cps = vec![cp("e", "n", "i1"), cp("e", "n", "i2")];
    let ds = vec![
        Delivery {
            execution_id: "e".into(),
            node_id: "n".into(),
            idempotency_key: "i1".into(),
        },
        Delivery {
            execution_id: "e".into(),
            node_id: "n".into(),
            idempotency_key: "i2".into(),
        },
    ];
    b.complete_boundary(&cps, &ds).unwrap();
    let pending = b.pending_deliveries("e").unwrap();
    assert_eq!(pending.len(), 2);
    b.ack_delivery("e", "n", "i1").unwrap();
    let pending = b.pending_deliveries("e").unwrap();
    assert_eq!(pending.len(), 1);
    assert_eq!(pending[0].idempotency_key, "i2");
}

#[test]
fn timer_claimed_once() {
    let mut b = backend();
    b.put_timer(&Timer {
        id: "t1".into(),
        execution_id: "e".into(),
        node_id: "n".into(),
        wake_at: Some(1000),
        resume_token: None,
    })
    .unwrap();
    let first = b.claim_due_timer(2000).unwrap();
    assert!(first.is_some(), "due timer should be claimed");
    let second = b.claim_due_timer(2000).unwrap();
    assert!(second.is_none(), "timer must fire only once");
}

#[test]
fn resume_claim_transitions_once() {
    let mut b = backend();
    b.put_timer(&Timer {
        id: "t2".into(),
        execution_id: "e".into(),
        node_id: "n".into(),
        wake_at: None,
        resume_token: Some("tok".into()),
    })
    .unwrap();
    assert!(matches!(
        b.claim_resume("tok").unwrap(),
        ResumeOutcome::Claimed(_)
    ));
    assert_eq!(b.claim_resume("tok").unwrap(), ResumeOutcome::AlreadyFired);
    assert_eq!(b.claim_resume("nope").unwrap(), ResumeOutcome::NotFound);
}

#[test]
fn state_is_scoped() {
    let b = backend();
    b.set_state(StateScope::Execution, "exec-1", "n", "k", b"v1", None)
        .unwrap();
    b.set_state(StateScope::Execution, "exec-2", "n", "k", b"v2", None)
        .unwrap();
    assert_eq!(
        b.get_state(StateScope::Execution, "exec-1", "n", "k")
            .unwrap()
            .unwrap(),
        b"v1"
    );
    assert_eq!(
        b.get_state(StateScope::Execution, "exec-2", "n", "k")
            .unwrap()
            .unwrap(),
        b"v2"
    );
    assert!(
        b.get_state(StateScope::Execution, "exec-3", "n", "k")
            .unwrap()
            .is_none()
    );
}

#[test]
fn inbound_dedup_blocks_replay() {
    let b = backend();
    assert!(
        b.record_inbound("trig", "evt", "exec-1", 3600)
            .unwrap()
            .is_none()
    );
    assert_eq!(
        b.record_inbound("trig", "evt", "exec-2", 3600)
            .unwrap()
            .as_deref(),
        Some("exec-1")
    );
}

#[test]
fn gc_removes_expired() {
    let b = backend();
    b.set_state(StateScope::Execution, "e", "n", "k", b"v", Some(0))
        .unwrap();
    // expires_at ~ now; gc far in the future clears it.
    let future = i64::MAX / 2;
    let (state, _dedup, _timers) = b.gc(future).unwrap();
    assert!(state >= 1, "expired state should be collected");
}
