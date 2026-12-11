# RFC Template

Status: Draft. Owner: TL. Use for post-freeze changes to frozen contracts (GraphIR, WIT, LogicPatch, storage schema) and any cross-crate design.

## When to use

- Changing a frozen contract.
- New cross-cutting subsystem.
- New node category or capability import.
- Anything needing design review before implementation.

For pure decisions, use an ADR (`24-adr-process.md`) instead.

## Template

```md
# RFC NNNN — <title>

- Status: Draft | Review | Accepted | Rejected | Withdrawn
- Author:
- Date:
- Affected: <crates / docs / contracts>

## Summary
<one paragraph>

## Motivation
<problem, use case, why now>

## Guide-level explanation
<how a user/contributor experiences this>

## Reference-level explanation
<exact schema/API/WIT changes, error cases>

## Drawbacks
<costs, risks>

## Alternatives
<other options + why not>

## Migration / compatibility
<workflow schema, storage schema, WIT version, deprecation plan>

## Unresolved questions
<open items>

## Test plan
<how we verify>

## Rollout
<flags, phases, cut line impact>
```

## Review process

1. Open PR with the RFC file under `docs/rfc/NNNN-title.md`.
2. Review by TL + affected owners.
3. Accept → implement; update ADR log if a decision is recorded.
4. Reject → document reason; close.

## Frozen contracts requiring an RFC

- `wit/meltink-engine.wit`
- GraphIR / LogicPatch (`06-graph-ir-and-logicpatch.md`)
- Storage schema (`draft-doc.md` §5)
- `meltink.toml` / `meltink.lock` formats
- WS message envelopes (`07-api-reference.md`)
