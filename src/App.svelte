<script lang="ts">
  import { fade } from "svelte/transition";
  import { api, isAndroid } from "./lib/api";
  import FolderPicker from "./lib/FolderPicker.svelte";
  import { app, saveSettings, setMode, start, toggleReadingMode } from "./lib/store.svelte";
  import type { Mode } from "./lib/types";
  import Reader from "./lib/Reader.svelte";
  import Shell from "./lib/Shell.svelte";

  start();
  $effect(() => { document.documentElement.dataset.mode = app.settings.mode; });
  $effect(() => {
    if (!isAndroid) return;
    void app.settings.mode;
    const look = getComputedStyle(document.documentElement), hex = look.getPropertyValue(app.reading ? "--stage" : "--panel").trim();
    void api.setBars(hex.length === 4 ? hex.replace(/[^#]/g, "$&$&") : hex, look.colorScheme === "light", !!app.reading).catch(() => {});
  });
  let known: number | null = null;
  $effect(() => {
    const b = app.settings.brightness;
    if (app.ready) { if (known !== null && known !== b) saveSettings(); known = b; }
  });
  const byKey: Record<string, Mode> = { 1: "ink", 2: "soft", 3: "night", 4: "sepia", 5: "color" };
  function key(e: KeyboardEvent) {
    if (e.ctrlKey || e.metaKey || e.altKey || (e.target as HTMLElement).matches?.("input:not([type=range]), select")) return;
    if (e.key.toLowerCase() === "r") toggleReadingMode();
    else if (byKey[e.key]) setMode(byKey[e.key]);
    else if (e.key === "Escape") app.settingsOpen = false;
  }
</script>

<svelte:window onkeydown={key} oncontextmenu={(e) => { if (!import.meta.env.DEV) e.preventDefault(); }} />
{#if app.reading}
  {#key app.reading.book.id}<Reader detail={app.reading} />{/key}
{:else}
  <Shell />
{/if}
{#if app.picker}<FolderPicker />{/if}
{#if app.dropping}<div class="drop">Drop comics or a folder to add them</div>{/if}
{#if app.notice}<p class="notice" role="alert" transition:fade={{ duration: 140 }}>{app.notice}</p>{/if}
<div class="dim" style="opacity:{(1 - app.settings.brightness) * 0.95}"></div>

<style>
  .dim { position: fixed; inset: 0; background: #000; pointer-events: none; z-index: 100; }
  .drop { position: fixed; inset: 14px; z-index: 60; display: grid; place-items: center; border: 2px dashed var(--accent); border-radius: 16px; background: color-mix(in srgb, var(--bg) 88%, transparent); font-size: 24px; font-weight: 600; }
  .notice { position: fixed; z-index: 70; left: 50%; top: 82px; translate: -50% 0; max-width: 70ch; background: var(--raised); border: 1px solid var(--line); border-radius: 10px; padding: 12px 18px; box-shadow: var(--shadow); }
</style>
