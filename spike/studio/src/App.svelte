<script lang="ts">
  import { SvelteFlow, Background, Controls, MiniMap } from '@xyflow/svelte';
  import '@xyflow/svelte/dist/style.css';

  type Status = 'idle' | 'running' | 'ok' | 'error';

  // 20 nodes laid out on a grid, with a status rune for live recolor.
  let nodes = $state(
    Array.from({ length: 20 }, (_, i) => ({
      id: `n${i}`,
      position: { x: (i % 5) * 220, y: Math.floor(i / 5) * 140 },
      data: { label: `node ${i}` },
      class: 'status-idle',
    }))
  );

  let edges = $state(
    Array.from({ length: 19 }, (_, i) => ({
      id: `e${i}`, source: `n${i}`, target: `n${i + 1}`,
    }))
  );

  export function recolor(i: number, status: Status) {
    nodes = nodes.map((n) =>
      n.id === `n${i}` ? { ...n, class: `status-${status}` } : n
    );
  }
</script>

<div style="width:100vw;height:100vh">
  <SvelteFlow {nodes} {edges} fitView>
    <Background />
    <Controls />
    <MiniMap />
  </SvelteFlow>
</div>

<style>
  :global(.status-idle) { border-color: #888; }
  :global(.status-running) { border-color: #d08a00; }
  :global(.status-ok) { border-color: #2e9e4f; }
  :global(.status-error) { border-color: #cc3333; }
</style>
