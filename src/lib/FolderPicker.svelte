<script lang="ts">
  import { onDestroy } from "svelte";
  import { api } from "./api";
  import Icon from "./Icon.svelte";
  import { app, attempt, onBack } from "./store.svelte";
  import type { Listing, Place } from "./types";

  let allowed = $state<boolean | null>(null);
  let roots = $state<Place[]>([]);
  let trail = $state<Place[]>([]);
  let listing = $state<Listing | null>(null);
  const here = $derived(trail[trail.length - 1] ?? null);

  async function check() {
    if (allowed || document.hidden) return;
    allowed = (await attempt(api.storageAccess)) ?? false;
    if (!allowed) return;
    roots = (await attempt(api.storageRoots)) ?? [];
    if (roots.length === 1) await enter(roots[0]);
  }
  async function enter(place: Place) {
    const found = await attempt(() => api.listFolder(place.path));
    if (found) { trail.push(place); listing = found; }
  }
  async function up() {
    trail.pop();
    const place = trail.pop();
    if (place) await enter(place); else listing = null;
  }
  const finish = (path: string | null) => { app.picker?.(path); app.picker = null; };
  const back = () => { if (trail.length > (roots.length > 1 ? 0 : 1)) void up(); else finish(null); return true; };
  onDestroy(onBack(back));
  void check();
</script>

<!-- Coming back from Android's settings page shows the app again. -->
<svelte:document onvisibilitychange={check} />
<div class="picker" role="dialog" aria-label="Choose your comics folder">
  <header>
    <button class="icon" aria-label="Back" onclick={back}><Icon name="back" /></button>
    <h1>{here ? here.name : "Choose your comics folder"}</h1>
  </header>
  {#if allowed === false}
    <section>
      <Icon name="folder" size={48} />
      <h2>Comic Box needs to see your files</h2>
      <p>Android asks you to allow this once. On the next screen, turn on the switch for Comic Box, then come back here. It only looks for comics and never changes your files.</p>
      <button class="primary" onclick={() => attempt(api.askStorage)}>Open settings</button>
    </section>
  {:else if allowed}
    <ul>
      {#each here ? (listing?.folders ?? []) : roots as place (place.path)}
        <li><button onclick={() => enter(place)}><Icon name="folder" /><span>{place.name}</span><Icon name="forward" size={16} /></button></li>
      {:else}<li class="none">No folders inside this one.</li>{/each}
    </ul>
    {#if here}
      <footer>
        <p>{listing?.comics ? `${listing.comics} ${listing.comics === 1 ? "comic" : "comics"} right here. ` : ""}Folders inside are included too.</p>
        <button class="primary" onclick={() => finish(here!.path)}>Use this folder</button>
      </footer>
    {/if}
  {/if}
</div>

<style>
  .picker { position: fixed; inset: 0; z-index: 40; background: var(--bg); display: flex; flex-direction: column; }
  header { display: flex; align-items: center; gap: 8px; padding: 10px 12px; background: var(--panel); border-bottom: 1px solid var(--line); }
  h1 { font-size: 18px; font-weight: 600; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  section { margin: auto; padding: 24px; max-width: 440px; text-align: center; display: grid; justify-items: center; gap: 14px; color: var(--muted); }
  h2 { font-size: 22px; font-weight: 700; color: var(--text); }
  ul { flex: 1; overflow-y: auto; margin: 0; padding: 6px 12px; list-style: none; }
  li button { width: 100%; min-height: 52px; display: flex; align-items: center; gap: 14px; text-align: left; border-bottom: 1px solid var(--line); }
  li span { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .none { color: var(--muted); padding: 24px 0; }
  footer { padding: 14px 16px; background: var(--panel); border-top: 1px solid var(--line); display: grid; gap: 10px; }
  footer p { color: var(--muted); font-size: 13.500px; }
</style>
