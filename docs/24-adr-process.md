# ADR Process & Decision Log

Status: Draft. Owner: TL.

## 1. What is an ADR

Architecture Decision Record: one decision, its context, alternatives, consequences. Immutable once accepted; superseded, never edited.

## 2. Location

`docs/adr/NNNN-title.md`, numbered sequentially. The accepted set is mirrored from `draft-doc.md` §1 on kickoff.

## 3. Lifecycle

```
Proposed → Accepted → (Deprecated | Superseded by NNNN)
```

- **Proposed** — PR with the ADR; discussion in PR.
- **Accepted** — merged by TL; status line updated.
- **Superseded** — a new ADR replaces it; old one links forward.

## 4. Template

```md
# NNNN — <title>

- Status: Proposed | Accepted | Superseded by NNNN
- Date: YYYY-MM-DD
- Deciders: <names/roles>

## Context
<forces at play, constraints>

## Decision
<what we will do>

## Alternatives considered
<option B, C + why rejected>

## Consequences
<positive, negative, risks, follow-ups>
```

## 5. Rules

- One decision per ADR.
- Record *why*, not just *what* (the what is in the code).
- A spike outcome that changes an ADR must be recorded as a superseding ADR.
- Code that contradicts an accepted ADR is a bug until the ADR is superseded.

## 6. Seed ADR log (from `draft-doc.md` §1)

| ADR | Title | Status |
| --- | --- | --- |
| ADR-01 | WASI 0.3-Only MVP (spike-gated) | Proposed (Spike A) |
| ADR-02 | Git-Native Split Files (saphyr CST) | Proposed (Spike B) |
| ADR-03 | Dual-Mode Execution | Proposed |
| ADR-04 | Single Tagged Output Stream | Proposed |
| ADR-05 | Svelte 5 + Svelte Flow | Proposed (Spike C) |
| ADR-06 | Alias-Only Credentials | Proposed |
| ADR-07 | At-Least-Once + Idempotency Keys | Proposed |
| ADR-08 | Per-Node Egress Allowlist | Proposed |
| ADR-09 | Host-Side Deterministic Interpolation (JSONata) | Proposed |

On kickoff, each is expanded to a full ADR file and marked Accepted (or Superseded per spike results).

## 7. Review

- ADRs reviewed by TL (+ Security for ADR-06/07/08).
- Superseding an Accepted ADR requires a new ADR + link, not an edit.
