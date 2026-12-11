# Security Runbook & Threat Model

Status: Draft. Owner: TL + Security. Expands `draft-doc.md` §7.

## 1. Trust boundaries

| Zone | Trust | Notes |
| --- | --- | --- |
| Host (`meltink` binary) | Trusted | Holds secrets, network, DB. |
| Guest (wasm plugin) | Untrusted | Sandboxed; only host-imported capabilities. |
| Inbound webhooks | Untrusted | Verified via HMAC; deduped. |
| Studio client | Semi-trusted | Localhost by default; token when remote. |
| Vault | Trusted | Secrets never enter guest raw. |

## 2. Threat model

| Threat | Vector | Mitigation |
| --- | --- | --- |
| Memory exhaustion | Guest allocates unbounded | `StoreLimits.memory_size(64MB)` default; `core/code-js` overrides to 256MB; global `max_total_memory_bytes` admission. |
| CPU spin | Infinite loop | `epoch_interruption`, 10ms ticker, per-call `set_epoch_deadline`. |
| SSRF | guest `http.fetch` to internal IP | Host implements `meltink:engine/http` (ADR-10); post-DNS IP validation + full blocklist; connect to pinned IP. |
| DNS rebinding | Resolve to public then rebind to internal | Validate resolved IP, pin for request lifetime, ignore TTL. |
| Redirect SSRF | 302 to internal | `max_redirects=0` default; revalidate each hop if enabled. |
| Secret exfiltration | Malicious pinned plugin reads secret, POSTs out | Egress allowlist (ADR-08); alias-only read scope. |
| Credential overreach | Guest reads undeclared alias | `node.credentials` whitelist; else `cred-error::unauthorized`. |
| Webhook forgery | Forged POST | HMAC-SHA256 verify + tolerance window. |
| Replay | Duplicate webhook | `inbound_dedup` on event id. |
| Supply chain | Tampered `.wasm` | `meltink.lock` SHA-256; `serve` refuses mismatch. |
| Unauthorized Studio access | Remote bind without auth | Token required for non-loopback; localhost default. |
| Secret leakage in logs | `runtime.log` fields | Host scrubs known secret values before persist. |
| Path traversal | Layout/workflow paths | Paths validated under project root; no `..`. |

## 3. SSRF blocklist (exact)

Block (IPv4): `0.0.0.0/8`, `10.0.0.0/8`, `100.64.0.0/10`, `127.0.0.0/8`, `169.254.0.0/16`, `172.16.0.0/12`, `192.0.0.0/24`, `192.0.2.0/24`, `192.88.99.0/24`, `192.168.0.0/16`, `198.18.0.0/15`, `198.51.100.0/24`, `203.0.113.0/24`, `224.0.0.0/4`, `240.0.0.0/4`.
Block (IPv6): `::1`, `::`, `fe80::/10`, `fc00::/7`, `ff00::/8`, and **IPv4-mapped** `::ffff:0:0/96` (unwrap to v4, re-check).

Egress allowlist check runs **before** DNS; post-DNS IP check runs after. The post-interpolation URL host (not the template) is what is checked.

## 4. Secrets

- Vault backend: OS keyring (`keyring` crate) or encrypted file (age) fallback.
- Secrets never logged; scrubber replaces known values with `[REDACTED]` in logs and `fields-json`.
- OAuth refresh in a host worker; guests get short-lived `oauth-token`.
- Rotation: re-run `meltink cred set <alias>`; running executions pick up new value on next read.

## 5. Incident response

1. **Detect** — alert on repeated `auth-failed`, egress denials, SSRF blocks, digest mismatch.
2. **Contain** — `meltink serve` can `--disable-egress` / stop accepting triggers; cancel affected executions.
3. **Eradicate** — revoke vault entries, rotate tokens, re-pin `meltink.lock`.
4. **Recover** — restart; durable executions resume from checkpoints.
5. **Review** — post-incident: update this doc + ADRs.

## 6. Reporting a vulnerability

Private disclosure to the maintainers (security contact in `SECURITY.md`). Do not open public issues for exploitable bugs.

## 7. Secure defaults

- `mode` must be explicit (no silent default).
- `max_redirects=0`.
- Non-loopback bind requires token.
- Egress allowlist required for `core/http`/`core/webhook` outbound.
- Digest mismatch fails closed in `serve`.

## 8. Out of scope (MVP)

- Multi-tenant isolation.
- Per-user authz (single operator).
- Encrypted-at-rest for the whole DB (only secrets are protected).
