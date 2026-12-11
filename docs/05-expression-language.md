# Expression Language (`{{ ... }}`)

Status: Draft. Owner: TL. The single source of truth for interpolation. Referenced by `draft-doc.md` §3.5.

## Engine

- **JSONata** via `jsonata-rs`. Evaluated **host-side** in `meltink-scripting` (ADR-09).
- **No JS eval on the host.** Arbitrary JS only runs inside `node-code-js` (wasm sandbox).
- Deterministic: JSONata has no side effects, clock, or randomness. Same input ⇒ same output.

## Where it applies

Config fields marked as interpolatable: node `with.*` string fields, `core/http.url`, `core/log.message`/`fields`. **Not** applied to credentials, ports, node ids, or **`core/switch.cases[*].when`** (those are JSONata expressions the switch node evaluates per item in-guest; see `04-node-catalog.md`). Interpolation is a dispatch-time, whole-config evaluation; switch conditions are per-item and stay in the node.

## Syntax rules

| Form | Meaning | Result type |
| --- | --- | --- |
| `"{{ expr }}"` (whole string is one expression) | Evaluate expression | Native type preserved (number, bool, object, array) |
| `"pre {{ expr }} post"` | Interpolate into string | String (expression coerced) |
| No `{{` | Literal | Literal |

Escaping: `\{{` yields a literal `{{`. `}}` inside an expression must be balanced.

## Bindings (context)

| Binding | Type | Description |
| --- | --- | --- |
| `$item` | object | Current item: `{ id, "content-type", body, headers }`. `body` parsed if JSON, else raw string/bytes. |
| `$exec` | object | `{ workflow-id, execution-id, node-id, attempt }` |
| `$state` | object | Read-only snapshot of execution-scoped node state, captured **once at node invocation start** (not re-read per item). |

Headers are an array of `[name, value]` pairs to preserve duplicates. `$header(name)` is a **host-registered JSONata function** (not a binding): it returns the first header value matching `name`, or `null`. This is the only host function injected; the full allowlist is: `$header`, and nothing else.

## Type rules

- Whole-string form preserves native type: `"{{ $item.body.company.employees >= 500 }}"` ⇒ boolean.
- Substring form coerces: `"n={{ 1+1 }}"` ⇒ `"n=2"`. Objects/arrays coerce via JSON.
- `null`/missing in substring ⇒ empty string; in whole-string ⇒ `null`.

## Errors

| Situation | Behavior |
| --- | --- |
| Syntax error at load | Workflow fails to compile; `meltink dev`/`meltink test` report line + column. (This is a *parse* check plus binding-existence check; JSONata is dynamically typed, so this is **not** full static type-checking.) |
| Undefined path at runtime (e.g. `$item.body.missing.x`) | Whole-string ⇒ `null`; substring ⇒ empty. No throw. |
| Type error at runtime (e.g. calling method on null) | Whole-string ⇒ `null` + a `warn` log; substring ⇒ empty. |
| Expression yields function | Rejected at compile. |

## Forbidden

- No host function injection beyond the documented `$header` (see bindings). No `$eval` or arbitrary host functions.
- No access to filesystem, network, clock, or env.

## Examples

```yaml
url: 'https://api.clearbit.com/v2/people/find?email={{ $item.body.email }}'
cases:
  enterprise: '$item.body.company.employees >= 500'
message: 'Signup: {{ $item.body.company.name }} ({{ $item.body.company.employees }} seats)'
```

## Testing

Every expression in a workflow is parsed and type-checked at load. `meltink test` fixtures may assert the evaluated output of specific fields (see `10-testing-strategy.md`).

## Versioning

The supported JSONata subset and binding set are versioned with the engine (`engine_version`). Additions are backward compatible; removals require an engine major bump.
