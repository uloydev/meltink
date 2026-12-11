# Testing Strategy

Status: Draft. Owner: TL. Applies to all crates, plugins, and Studio.

## 1. Test pyramid

| Layer | What | Tooling | Speed target |
| --- | --- | --- | --- |
| Unit | Pure functions: validator, CST ops, JSONata, error mapping | `cargo test` | < 10 ms each |
| Component | Single crate with fakes (scheduler w/ mock executor) | `cargo test` + `tokio::test` | < 100 ms |
| Integration | Full workflow run via `meltink run` against mocked hosts | `meltink-test` | < 1 s |
| Fixture (golden) | `.test.yaml` cases, deterministic assertions | `meltink test` | < 100 ms / 10 cases |
| E2E | Binary + Studio + WS sync | Playwright (`studio/`) | seconds |
| Fuzz | YAML parser, validator, expression engine | `cargo-fuzz` | nightly CI |

## 2. Fixture format

`tests/<name>.test.yaml` (`draft-doc.md` §3.4):

```yaml
workflow: ../workflows/stripe-onboarding.meltink.yaml
cases:
  - name: routes enterprise customer to log_enterprise
    trigger_payload: { body: { email: "cto@acme.com" } }
    mocks:
      enrich_customer:
        http: { status: 200, body: { company: { name: "Acme Corp", employees: 1200 } } }
    assertions:
      - node: route_tier
        port: enterprise
        count: 1
      - node: log_enterprise
        called: true
```

Supported mocks: `http`, `clock` (fixed time), `credentials`, `state`. All must be deterministic.

## 3. Determinism rules

- No real network, clock, or randomness in tests. Inject via `meltink-test` host mocks.
- Fixtures run against a fixed clock (`clock.mock_now`).
- Any nondeterminism (jitter in backoff) is seeded and fixed in tests.

## 4. Required coverage by crate

| Crate | Must test |
| --- | --- |
| `meltink-core` | YAML round-trip, Kahn acyclicity, expression type-check, GraphIR invariants |
| `meltink-runtime` | StoreLimits, epoch trap, SSRF blocklist (incl. IPv4-mapped), egress deny, AOT load |
| `meltink-scheduler` | Stream fan-out, per-edge overflow, mid-stream error = failure, cancellation, graceful shutdown |
| `meltink-storage` | Migrations up/down, checkpoint idempotency, timer XOR, dedup, GC jobs |
| `meltink-scripting` | JSONata bindings, type rules, error cases |
| `meltink-test` | Mock fidelity |
| `meltink-cli` | API auth, rev conflict, echo suppression, resume ingress |

## 5. Critical regression tests (must exist before release)

1. **Mid-stream error** — node emits 5 items then errors ⇒ execution `failed`, not `completed`.
2. **Fan-out head-of-line** — slow lossy branch (`drop-oldest`) never stalls a fast branch.
3. **Durable crash** — `kill -9` mid-workflow ⇒ resume, zero lost items.
4. **Idempotency** — replayed delivery does not double-fire a side effect.
5. **SSRF** — request to `::ffff:127.0.0.1`, `169.254.x`, `100.64.x` all blocked.
6. **Egress** — non-allowlisted host rejected pre-flight.
7. **Webhook** — bad HMAC ⇒ 401; replay ⇒ no new execution.
8. **Rev conflict** — stale `baseRev` patch rejected; fresh snapshot sent.

## 6. CI matrix

`.github/workflows/ci.yml`:
- `cargo fmt --check`, `cargo clippy -- -D warnings`.
- `cargo test --workspace`.
- `wasm32-wasip3` plugin builds + `wasm-tools` validation.
- `wasm-tools component wit` on `wit/`.
- `meltink test` on fixtures (fail if > 100 ms for 10 cases).
- Studio: `vite build` + Playwright smoke.
- Fuzz (nightly job only).

## 7. Coverage

- Line coverage target: 80% for `meltink-core`, `meltink-scheduler`, `meltink-storage`.
- No coverage gate on `meltink-runtime` (exercise via integration tests instead).

## 8. Flake policy

- Any test that flakes twice in a week is quarantined and fixed; not retried silently.
- Goroutine/task leaks: use `tokio` task-leak detection in scheduler tests.
