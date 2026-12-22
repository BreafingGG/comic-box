<script lang="ts">
  import { app, setMode } from "./store.svelte";
  import type { Mode } from "./types";
  const modes: [Mode, string, string][] = [
    ["ink", "Ink", "Sharp black on white (1)"], ["soft", "Soft gray", "Low contrast, easy on sore eyes (2)"],
    ["night", "Night", "Black screen, dimmed page (3)"], ["sepia", "Sepia", "Warm paper (4)"], ["color", "Color", "Original colors (5)"],
  ];
</script>
<div class="seg" role="group" aria-label="Reading mode">
  {#each modes as [id, name, tip]}
    <button title={tip} aria-pressed={app.settings.mode === id} onclick={() => setMode(id)}>{name}</button>
  {/each}
</div>
<style>
  @media (max-width: 640px) { .seg { width: 100%; } .seg button { flex: auto; padding: 9px 4px; font-size: 12.500px; } }
</style>
