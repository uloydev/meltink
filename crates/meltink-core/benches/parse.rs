//! Parse + validate benchmark. Budget: see docs/23-performance-budget.md.
#![allow(clippy::unwrap_used, clippy::expect_used, missing_docs)]
use criterion::{Criterion, criterion_group, criterion_main};

const WF: &str = include_str!("../../../examples/stripe-onboarding.meltink.yaml");

/// Benchmark parsing and validating the example workflow.
fn bench_parse_validate(c: &mut Criterion) {
    c.bench_function("parse+validate stripe-onboarding", |b| {
        b.iter(|| {
            let g = meltink_core::parse_workflow(WF).expect("parse");
            let _ = meltink_core::validate_all(
                &g,
                &["api.clearbit.com".into(), "api.stripe.com".into()],
            );
        });
    });
}

criterion_group!(benches, bench_parse_validate);
criterion_main!(benches);
