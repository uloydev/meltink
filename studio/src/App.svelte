<script lang="ts">
  import { SvelteFlow, Background, Controls, MiniMap } from '@xyflow/svelte';
  import { onMount } from 'svelte';

  type NodeIR = { id: string; uses: string; with?: unknown };
  type EdgeIR = { from: string; to: string; port?: string | null };
  type GraphIR = { name: string; trigger: NodeIR; nodes: NodeIR[]; edges: EdgeIR[] };
  type FlowNode = { id: string; position: { x: number; y: number }; data: { label: string }; class: string };
  type FlowEdge = { id: string; source: string; target: string; label?: string };
  type Tap = { node: string; port: string; count: number };

  let nodes = $state<FlowNode[]>([]);
  let edges = $state<FlowEdge[]>([]);
  let workflows = $state<string[]>([]);
  let current = $state<string | null>(null);
  let status = $state<string>('connecting');
  let error = $state<string | null>(null);
  let runId = $state<string | null>(null);
  let runState = $state<string>('idle');
  let taps = $state<Tap[]>([]);
  let nodeStatus = $state<Record<string, string>>({});
  let busy = $state(false);
  let selected = $state<string | null>(null);
  let editKey = $state('message');
  let editValue = $state('');
  let saveMsg = $state<string | null>(null);
  let rev = $state<string | null>(null);

  function layout(g: GraphIR): { nodes: FlowNode[]; edges: FlowEdge[] } {
    const depth = new Map<string, number>();
    depth.set(g.trigger.id, 0);
    for (const n of g.nodes) depth.set(n.id, 1);
    for (let i = 0; i < g.nodes.length; i++) {
      for (const e of g.edges) {
        const d = (depth.get(e.from) ?? 0) + 1;
        if (d > (depth.get(e.to) ?? 0)) depth.set(e.to, d);
      }
    }
    const rowOf = new Map<number, number>();
    const fn: FlowNode[] = [];
    const place = (n: NodeIR) => {
      const d = depth.get(n.id) ?? 0;
      const row = rowOf.get(d) ?? 0;
      rowOf.set(d, row + 1);
      fn.push({
        id: n.id,
        position: { x: d * 240, y: row * 120 },
        data: { label: `${n.id}\n${n.uses.split('@')[0]}` },
        class: n.id === g.trigger.id ? 'node-trigger' : 'node-action',
      });
    };
    place(g.trigger);
    for (const n of g.nodes) place(n);
    const fe: FlowEdge[] = g.edges.map((e, i) => ({ id: `e${i}`, source: e.from, target: e.to, label: e.port ?? undefined }));
    return { nodes: fn, edges: fe };
  }

  function applyStatusClasses() {
    nodes = nodes.map((n) => {
      const s = nodeStatus[n.id];
      const base = n.id === current ? 'node-trigger' : 'node-action';
      const cls = s ? `${base} st-${s}` : base;
      return { ...n, class: cls };
    });
  }

  function applyGraph(g: GraphIR) {
    const l = layout(g);
    nodes = l.nodes;
    edges = l.edges;
    current = g.name;
    error = null;
    nodeStatus = {};
    taps = [];
  }

  async function loadWorkflow(name: string) {
    try {
      const r = await fetch(`/api/workflows/${encodeURIComponent(name)}`);
      if (!r.ok) throw new Error(`HTTP ${r.status}`);
      const data = await r.json();
      rev = data.rev ?? null;
      applyGraph(data.graph as GraphIR);
    } catch (e) {
      error = String(e);
    }
  }

  async function runCurrent() {
    if (!current || busy) return;
    busy = true;
    runState = 'running';
    taps = [];
    nodeStatus = {};
    try {
      const r = await fetch(`/api/workflows/${encodeURIComponent(current)}/run`, {
        method: 'POST',
        headers: { 'content-type': 'application/json' },
        body: JSON.stringify({ payload: {} }),
      });
      const data = await r.json();
      if (!r.ok) throw new Error(data.error ?? `HTTP ${r.status}`);
      runId = data.executionId ?? null;
    } catch (e) {
      error = String(e);
      runState = 'failed';
    } finally {
      busy = false;
    }
  }

  async function savePatch() {
    if (!current || !selected || !rev) return;
    const patch = { ops: [{ op: 'set_node_field', nodeId: selected, path: editKey, value: editValue }] };
    try {
      wsSend({ type: 'graph.patch_logic', workflow: current, baseRev: rev, patch });
      saveMsg = 'saving…';
    } catch (e) {
      saveMsg = String(e);
    }
  }

  let wsRef: WebSocket | null = null;
  function wsSend(obj: unknown) {
    if (wsRef && wsRef.readyState === 1) wsRef.send(JSON.stringify(obj));
  }

  onMount(async () => {
    try {
      const r = await fetch('/api/workflows');
      const data = await r.json();
      workflows = data.workflows ?? [];
      if (workflows.length > 0) await loadWorkflow(workflows[0]);
    } catch (e) {
      error = String(e);
    }

    const proto = location.protocol === 'https:' ? 'wss' : 'ws';
    const ws = new WebSocket(`${proto}://${location.host}/api/ws/sync`);
    wsRef = ws;
    ws.onopen = () => (status = 'live');
    ws.onclose = () => (status = 'disconnected');
    ws.onerror = () => (status = 'error');
    ws.onmessage = (ev) => {
      try {
        const msg = JSON.parse(ev.data);
        switch (msg.type) {
          case 'graph.loaded':
            if (!current || msg.workflow === current) {
              if (msg.rev) rev = msg.rev;
              applyGraph(msg.graph as GraphIR);
            }
            break;
          case 'graph.error':
            error = msg.message;
            break;
          case 'exec.started':
            runId = msg.executionId;
            runState = 'running';
            break;
          case 'exec.item_tapped':
            taps = [...taps, { node: msg.fromNode, port: msg.port, count: msg.count }];
            break;
          case 'exec.node_status':
            nodeStatus = { ...nodeStatus, [msg.nodeId]: msg.status };
            applyStatusClasses();
            break;
          case 'exec.finished':
            runState = msg.status;
            break;
          case 'graph.saved':
            saveMsg = 'saved';
            break;
          case 'graph.patch_rejected':
            saveMsg = 'rejected: ' + (msg.detail ?? msg.reason);
            break;
        }
      } catch {
        /* ignore malformed */
      }
    };
  });
</script>

<div class="shell">
  <aside class="sidebar">
    <h1>Meltink</h1>
    <div class="status" data-status={status}>{status}</div>
    <button class="run" onclick={runCurrent} disabled={busy || !current}>
      {busy ? 'Running…' : 'Run'}
    </button>
    {#if runId}<div class="runid" title={runId}>run: {runId.slice(-8)} · {runState}</div>{/if}
    <ul>
      {#each workflows as w}
        <li><button class:active={w === current} onclick={() => loadWorkflow(w)}>{w}</button></li>
      {/each}
    </ul>
    {#if selected}
      <div class="inspector">
        <div class="ins-title">Edit: <code>{selected}</code></div>
        <label>field <input bind:value={editKey} /></label>
        <label>value <input bind:value={editValue} /></label>
        <button onclick={savePatch} disabled={!rev}>Save</button>
        {#if saveMsg}<div class="save-msg">{saveMsg}</div>{/if}
      </div>
    {/if}
    {#if error}<div class="error">{error}</div>{/if}
  </aside>

  <main class="canvas">
    {#if nodes.length > 0}
      <SvelteFlow {nodes} {edges} fitView onnodeclick={(e) => { selected = e.node.id; }}>
      
        <Background />
        <Controls />
        <MiniMap />
      </SvelteFlow>
    {:else}
      <div class="empty">
        {error ? 'Failed to load workflow.' : 'No workflows yet. Create a .meltink.yaml file.'}
      </div>
    {/if}
  </main>

  <section class="drawer" aria-label="Run output">
    <header>Run output {#if taps.length}<span class="badge">{taps.reduce((a, t) => a + t.count, 0)} items</span>{/if}</header>
    {#if taps.length === 0}
      <div class="drawer-empty">Run a workflow to see item counts per node.</div>
    {:else}
      <ul>
        {#each taps as t}
          <li><code>{t.node}</code> → <code>{t.port}</code> <span class="count">{t.count}</span></li>
        {/each}
      </ul>
    {/if}
  </section>
</div>

<style>
  :global(html, body) { margin: 0; height: 100%; font-family: system-ui, sans-serif; }
  .shell { display: grid; grid-template-columns: 240px 1fr; grid-template-rows: 1fr 180px;
    grid-template-areas: "side canvas" "side drawer"; height: 100vh; }
  .sidebar { grid-area: side; border-right: 1px solid #ddd; padding: 12px; overflow-y: auto; }
  .canvas { grid-area: canvas; }
  .drawer { grid-area: drawer; border-top: 1px solid #ddd; padding: 8px 12px; overflow-y: auto; }
  .drawer header { font-size: 12px; font-weight: 600; color: #444; margin-bottom: 6px; }
  .drawer-empty { font-size: 12px; color: #888; }
  .drawer ul { list-style: none; padding: 0; margin: 0; font-size: 12px; }
  .drawer li { padding: 2px 0; }
  .count { background: #eef; border-radius: 8px; padding: 0 6px; }
  .badge { background: #2e9e4f; color: white; border-radius: 8px; padding: 0 6px; margin-left: 6px; font-weight: 400; }
  .sidebar h1 { font-size: 16px; margin: 0 0 8px; }
  .status { font-size: 12px; color: #555; margin-bottom: 8px; }
  .status[data-status='live'] { color: #2e9e4f; }
  .status[data-status='error'], .status[data-status='disconnected'] { color: #cc3333; }
  .run { width: 100%; padding: 6px; margin-bottom: 8px; border: 1px solid #99c; background: #eef;
    border-radius: 4px; cursor: pointer; font-size: 13px; }
  .run:disabled { opacity: 0.5; cursor: default; }
  .runid { font-size: 11px; color: #666; margin-bottom: 8px; font-family: monospace; }
  .sidebar ul { list-style: none; padding: 0; margin: 0; }
  .sidebar li button { width: 100%; text-align: left; padding: 6px 8px; border: 1px solid transparent;
    background: none; border-radius: 4px; cursor: pointer; font-size: 13px; }
  .sidebar button:hover { background: #f2f2f2; }
  .sidebar button.active { background: #eef; border-color: #99c; }
  .error { color: #cc3333; font-size: 12px; margin-top: 12px; white-space: pre-wrap; }
  .inspector { border-top: 1px solid #eee; margin-top: 12px; padding-top: 8px; font-size: 12px; }
  .ins-title { margin-bottom: 6px; }
  .inspector label { display: block; margin: 4px 0; }
  .inspector input { width: 100%; box-sizing: border-box; font-size: 12px; padding: 2px 4px; }
  .inspector button { margin-top: 4px; padding: 4px 10px; }
  .save-msg { color: #2e9e4f; margin-top: 4px; }
  .empty { padding: 40px; color: #666; }
  :global(.node-trigger) { border-color: #2e9e4f; border-width: 2px; }
  :global(.node-action) { border-color: #888; }
  :global(.st-running) { border-color: #d08a00; }
  :global(.st-ok) { border-color: #2e9e4f; }
  :global(.st-failed), :global(.st-error) { border-color: #cc3333; }
</style>
