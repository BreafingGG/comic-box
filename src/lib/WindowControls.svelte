<script lang="ts">
  import { api, isAndroid, isMac } from "./api";
  import Icon from "./Icon.svelte";
</script>
{#if !isMac && !isAndroid}
  <div class="wc">
    <button aria-label="Minimize" tabindex="-1" onclick={() => api.minimize()}><Icon name="min" size={16} /></button>
    <button aria-label="Maximize" tabindex="-1" onclick={() => api.toggleMaximize()}><Icon name="max" size={16} /></button>
    <button aria-label="Close" tabindex="-1" class="x" onclick={() => api.close()}><Icon name="close" size={16} /></button>
  </div>
{/if}
<style>
  .wc { display: flex; flex: none; align-self: stretch; margin-left: 6px; }
  button { width: 46px; display: grid; place-items: center; color: var(--muted); }
  button:hover { background: var(--raised); color: var(--text); }
  .x:hover { background: var(--accent); color: var(--on-accent); }
</style>
