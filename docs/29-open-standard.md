# Open Standard (`.meltink.yaml` + WIT)

Status: Draft. Owner: TL. The 100/10 seed: publish the format, keep the runtime. If others implement the spec, Meltink becomes the reference — standards outlive products.

## 1. What is standardized vs. what is ours

| Open (this spec) | Meltink-owned (open-core) |
| --- | --- |
| `.meltink.yaml` workflow schema | Reference runtime (`meltink` binary) |
| `.layout.json` geometry schema | Studio UI |
| WIT contract (`meltink:engine`) | Scheduler, storage impl |
| `meltink.lock` lockfile schema | Registry (v0.3) |
| `meltink.toml` manifest schema | Hosted team/cloud tiers |

Anyone may implement a compatible engine from this spec. Meltink wins by being the best reference implementation and the ecosystem hub.

## 2. Normative schemas

- Workflow: `draft-doc.md` §3.2; frozen in `06-graph-ir-and-logicpatch.md`.
- Layout: `draft-doc.md` §3.3.
- WIT: `draft-doc.md` §4 (`wit/meltink-engine.wit`).
- Lockfile: `draft-doc.md` §7.6.
- Manifest: `draft-doc.md` §3.1.

These are the normative source. Implementations MUST match them.

## 3. Conformance levels

| Level | Requirements |
| --- | --- |
| **Reader** | Parses `.meltink.yaml`, validates GraphIR invariants (`06` §1). |
| **Stream engine** | Executes `mode: stream` per WIT, honors ports/overflow/errors (`08`). |
| **Durable engine** | Adds checkpoint/dispatch/ack + at-least-once + idempotency (`13`). |
| **Studio** | Renders GraphIR + layout; optionally writes via `LogicPatch` (`06` §3). |

An implementation may claim "Meltink spec — Stream engine" etc. This lets partial implementations exist and grow.

## 4. Compatibility rules

- Workflow `version` is integer; additive fields are backward compatible; removals bump major.
- WIT package version follows semver; engines declare supported WIT major.
- See `19-release-versioning.md` for the compatibility matrix.

## 5. Governance (lightweight)

- Spec versioned independently of the product.
- Changes via RFC (`25-rfc-template.md`); RFCs touching normative schemas are public.
- Reference implementation tracks the spec; the spec does not track a private roadmap.

## 6. Why this is the 100/10 move

- **Distribution:** a file format spreads without a sales team; git commits advertise it.
- **Lock-in by default:** if the format is standard, the reference implementation is the safe choice.
- **Ecosystem:** third-party nodes, runtimes, and tooling build on the spec, not on our goodwill.
- **Defensibility:** competitors can copy features; they cannot easily unseat a standard they implement.

## 7. Risk

- A big player forks the spec and out-markets us. Mitigation: be the fastest, most-compatible reference + own the registry + community.
- Spec churn scares adopters. Mitigation: freeze at v1.0, additive-only thereafter.
- Over-standardizing too early locks in mistakes. Mitigation: publish the spec *after* the v0.2 shape is proven by design partners, not before.
