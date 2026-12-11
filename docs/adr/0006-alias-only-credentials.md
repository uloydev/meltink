# ADR-06 — Alias-Only Credentials

- Status: Proposed
- Date: 2026-12-08
- Deciders: TL, Security

## Context

Compromised or untrusted wasm plugins must never touch raw OAuth client secrets or refresh tokens. Workflows need to reference secrets without embedding them.

## Decision

Workflows reference `$cred.<vault-alias>`. The host resolves secrets and performs OAuth refresh outside wasm. Guests receive secrets only for node-local aliases declared in `node.credentials`; undeclared aliases return `cred-error::unauthorized`.

## Alternatives considered

- **Inject secrets into guest config** — leaks raw secrets into untrusted code. Rejected.
- **Env vars** — no scoping, easy to exfiltrate. Rejected.

## Consequences

- Positive: guests never see raw long-lived secrets; OAuth handled host-side.
- Negative: host must maintain a vault + refresh worker.
- Limitation: alias-only limits *read* scope, not *exfiltration* — a malicious plugin could read a declared secret and POST it out. Closed by ADR-08 (egress allowlist).
