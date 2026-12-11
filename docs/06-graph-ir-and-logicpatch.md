# Graph IR & LogicPatch

Status: Draft. Owner: TL. Frozen before Week 1. Consumed by `meltink-core`, `meltink-scheduler`, and `studio/`.

## 1. GraphIR

Compiled, topologically ordered, produced by `meltink-core` from `.meltink.yaml`.

```ts
type GraphIR = {
  version: 1;
  name: string;
  mode: "stream" | "durable";
  settings: {
    timeout_ms: number;
    default_buffer_size: number;
    default_overflow: Overflow;
    retry_policy: RetryPolicy;
  };
  trigger: NodeIR;
  nodes: NodeIR[];       // topologically ordered, excludes trigger
  edges: EdgeIR[];
};

type NodeIR = {
  id: string;                 // ^[a-z][a-z0-9_]*$
  uses: string;               // "core/http@0.1.0"
  with: Record<string, unknown>;
  credentials: Record<string, string>; // node-local alias -> $cred.vault_alias
  egress: string[];
  overflow?: Overflow;        // consumer-node policy for its inbound channels
  join?: "merge" | "zip";     // only meaningful when >1 inbound edge; default "merge"
};

type EdgeIR = {
  from: string;               // node id
  to: string;                 // node id
  port?: string;              // source port; default "out"
  overflow: Overflow;         // DERIVED: target.overflow ?? settings.default_overflow
};

type Overflow = "backpressure" | "drop-oldest" | "drop-newest" | "fail";

type RetryPolicy = {
  max_attempts: number;
  initial_backoff_ms: number;
  multiplier: number;
  retry_on: ErrorKind[];      // subset of error-kind
};
```

Invariants (enforced by `meltink-core`):
- Exactly one `trigger`; `nodes` non-empty.
- Every `edge.from`/`edge.to` resolves to a known node or the trigger.
- Edges are **derived** from each node's `from` (string or list) + optional port; `EdgeIR.overflow` is derived from the target node, never authored per-edge.
- DAG acyclic (Kahn's algorithm).
- Every node reachable from the trigger.
- `switch` ports referenced by edges exist in the node's declared output ports.
- `retry_on` ⊆ known `error-kind`s.
- `join: zip` requires ≥2 inbound edges with distinct ports.

## 2. LayoutFile

Mirrors `.layout/<name>.layout.json` (`draft-doc.md` §3.3).

```ts
type LayoutFile = {
  version: 1;
  viewport: { x: number; y: number; zoom: number };
  nodes: Record<string, { x: number; y: number }>;
  notes: { id: string; x: number; y: number; text: string }[];
};
```

## 3. LogicPatch (canvas → logic edits)

Typed operations applied to the **YAML CST** (not JSON Patch — must preserve comments and key order).

```ts
type LogicPatch = { ops: LogicOp[] };

type LogicOp =
  | { op: "add_node"; node: NodeIR }
  | { op: "remove_node"; nodeId: string }
  | { op: "set_node_field"; nodeId: string; path: string; value: unknown }
  | { op: "add_edge"; edge: EdgeIR }
  | { op: "remove_edge"; from: string; to: string; port?: string };

// add_edge/remove_edge mutate the *target* node's `from` list; edge.overflow is ignored on input (derived).
```

Semantics:
- `path` is a dot-path into the node's `with` object (e.g. `"method"`, `"cases"`).
- `remove_node` **cascades**: it removes the node and every inbound edge (entries in other nodes' `from`) and outbound edge that references it. Canvas must still re-validate after.
- Ops apply in order; a failed op aborts the whole patch (atomic).
- After applying, `meltink-core` re-validates the GraphIR; if invalid, the patch is rejected and nothing is written.
- Write is atomic: serialize to temp file, `fsync`, `rename`.

## 4. Revision & Echo protocol

- **`rev`** = hex SHA-256 of the current `.meltink.yaml` bytes.
- A `graph.patch_logic` carries `baseRev`. If `baseRev ≠ current rev`, the server rejects and sends `graph.patch_rejected { reason, baseRev, currentRev }` followed by a fresh `graph.loaded`.
- **Echo suppression:** when the server writes a patch, it records the new `rev` in an in-memory ignore set for a short TTL; the `notify` watcher skips events whose hash is in the set, preventing a write→reload→broadcast loop.
- **Layout** writes are separate (`graph.save_layout`), debounced 300 ms client-side; layout never triggers a logic reload.
- **Invalid YAML on save:** if a `graph.patch_logic` would produce a graph that fails validation, the write is refused, the on-disk file and last-good GraphIR are unchanged, and the client receives `graph.patch_rejected { reason: "invalid_graph", detail }`. A hand-edited on-disk file that fails to parse emits `graph.error` and keeps the last-good GraphIR loaded (read-only) until fixed.

## 5. Serialization guarantees

- `.meltink.yaml` is the single source of truth for logic; `.layout.json` for geometry.
- Comments and key order preserved across `LogicPatch` application (Spike B).
- Unknown keys in a node's `with` are preserved (forward compatibility) unless removed explicitly.

## 6. Example round-trip

Input patch:
```json
{ "ops": [ { "op": "set_node_field", "nodeId": "enrich_customer", "path": "method", "value": "POST" } ] }
```

Effect: only the `method:` line under `enrich_customer` changes; all comments and ordering intact. New `rev` broadcast; other clients reload.
