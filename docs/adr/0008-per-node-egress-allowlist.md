# ADR-08 — Per-Node Egress Allowlist

- Status: Proposed
- Date: 2026-12-08
- Deciders: TL, Security

## Context

Alias-only credentials (ADR-06) prevent secret *read* escalation but not *exfiltration*: a pinned-but-malicious plugin can read a declared secret and POST it (plus item data) to any public host via `wasi:http`. The SSRF filter only blocks *internal* IPs.

## Decision

Each node declares allowed outbound hosts (`egress`). `meltink-runtime` rejects any `wasi:http` request to a host not in `node.egress` ∩ project `[egress].allow`. Checked before DNS; combined with post-DNS IP validation.

## Alternatives considered

- **Global egress allowlist only** — coarse; a compromised plugin reaches any allowed host. Rejected.
- **No egress control** — leaves the exfiltration hole. Rejected.

## Consequences

- Positive: closes exfiltration; least-privilege network.
- Negative: authors must enumerate egress hosts; `meltink dev` suggests them from a dry run.
