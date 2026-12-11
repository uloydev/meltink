# Performance Budget

Status: Draft. Owner: TL. Targets are CI-enforced where feasible.

## 1. Targets

| Metric | Target | Where measured |
| --- | --- | --- |
| Idle RSS (single binary, no executions) | < 30 MB | `meltink serve` + `/metrics` |
| Cold start (process → `/readyz`) | < 500 ms | startup test |
| Webhook → first node dispatch (warm) | p95 < 50 ms | trace span |
| Node dispatch overhead, **stream mode** (host) | < 2 ms per item | scheduler benchmark |
| Node dispatch overhead, **durable mode** (host + checkpoint) | < 7 ms per item | scheduler benchmark |
| Canvas sync latency | p95 < 15 ms | e2e test |
| `meltink test` 10 cases (stream-mode fixtures, in-memory storage) | < 100 ms | CI |
| Durable resume after crash | < 5 s | kill -9 test |
| Checkpoint write (single item) | < 5 ms p95 | storage bench |
| Binary size (stripped, embedded UI) | < 25 MB | release build |
| AOT cache hit (per node start) | < 5 ms | runtime bench |

> The 100 ms `meltink test` budget applies to **stream-mode fixtures with in-memory storage** (no wasm cold start per case; AOT cache warm). Durable-mode fixtures checkpoint per item and use the durable budget instead.

## 2. Throughput reference (stream mode, single node)

- Target: ≥ 5k items/s for a pass-through `core/log` pipeline on a modern laptop (benchmark, informational).
- **Memory caps are independent** (`draft-doc.md` §2.2): `max_items_in_flight` bounds concurrency, `max_total_memory_bytes` bounds aggregate memory; whichever binds first wins. With 64 KiB average items, 10_000 in flight ≈ 640 MiB, so the 512 MiB byte cap typically binds first — expected, not a bug.

## 3. Benchmark suite

- `benches/scheduler.rs` — fan-out, overflow policies, channel depth.
- `benches/storage.rs` — checkpoint write/read, GC.
- `benches/expr.rs` — JSONata eval.
- `benches/startup.rs` — cold start, AOT load.

Run on CI nightly; regressions > 15% fail the job.

## 4. Memory discipline

- One bounded channel per node; one per upstream port on Merge/Zip.
- `Arc<Item>` shared across fan-out branches (no payload copy).
- Store dropped immediately on `Wait`.
- AOT cache prevents per-execution compile.

## 5. Budget ownership

- `meltink-runtime`: cold start, wasm memory, AOT.
- `meltink-scheduler`: dispatch overhead, channel depth, backpressure.
- `meltink-storage`: checkpoint latency, WAL growth.
- `studio/`: bundle size, sync latency.

## 6. Regressions

A PR that exceeds a budget by > 15% must justify in the PR or be rejected. Budget changes require an ADR update.
