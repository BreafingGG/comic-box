<script lang="ts">
  import { api, isAndroid } from "./api";
  import Cover from "./Cover.svelte";
  import Icon from "./Icon.svelte";
  import { progress, subtitle } from "./logic";
  import { app, attempt, notify, openBook, patch } from "./store.svelte";
  import type { Book } from "./types";
  let { book }: { book: Book } = $props();
  let menu = $state(false);
  let root: HTMLElement;
  const problem = $derived(book.error ?? (book.missing ? "File not found. Is the drive connected?" : ""));
  const open = () => (problem ? notify(problem) : openBook(book.id));
  const act = (f: () => Promise<unknown>) => { menu = false; void attempt(f); };
</script>
<svelte:window onpointerdown={(e) => { if (menu && !root.contains(e.target as Node)) menu = false; }} onkeydown={(e) => { if (e.key === "Escape") menu = false; }} />
<article class={{ problem: !!problem }} bind:this={root} oncontextmenu={(e) => { e.preventDefault(); menu = true; }}>
  <button class="open" onclick={open} aria-label="Read {book.title} {subtitle(book)}">
    <Cover {book} />
    {#if book.finished}<span class="done" title="Finished"><Icon name="check" size={15} /></span>{/if}
  </button>
  <div class="row">
    <div class="text">
      <h3 title={book.path}>{book.title}</h3>
      <p>{problem || subtitle(book) || `${book.pageCount} pages`}</p>
    </div>
    <button class="icon" aria-label="More for {book.title}" aria-expanded={menu} onclick={() => (menu = !menu)}><Icon name="more" size={18} /></button>
  </div>
  {#if !problem}<div class="bar" title="{Math.round(progress(book) * 100)}% read"><i style="width:{progress(book) * 100}%"></i></div>{/if}
  {#if menu}
    <div class="menu">
      {#if !problem}
        {#if !book.finished}<button onclick={() => act(async () => patch(await api.setFinished(book.id, true)))}>Mark as finished</button>{/if}
        {#if book.started || book.finished}<button onclick={() => act(async () => patch(await api.setFinished(book.id, false)))}>Start over</button>{/if}
      {/if}
      <button onclick={() => act(async () => { await api.removeBook(book.id); app.library = await api.library(); })}>Remove from library</button>
      <small>The file stays on your {isAndroid ? "phone" : "computer"}.</small>
    </div>
  {/if}
</article>
<style>
  article { position: relative; min-width: 0; }
  .open { display: block; width: 100%; position: relative; border-radius: 7px; transition: transform .16s ease; }
  .open:hover { transform: translateY(-4px); }
  .problem .open { opacity: .55; }
  .done { position: absolute; right: 8px; top: 8px; width: 26px; height: 26px; border-radius: 50%; display: grid; place-items: center; background: var(--accent); color: var(--on-accent); box-shadow: 0 0 0 2px var(--bg); }
  .row { display: flex; align-items: center; margin: 11px 0 8px; }
  .text { min-width: 0; flex: 1; }
  h3 { font-weight: 600; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  p { color: var(--muted); font-size: 13px; overflow: hidden; display: -webkit-box; -webkit-line-clamp: 2; line-clamp: 2; -webkit-box-orient: vertical; }
  .icon { width: 28px; height: 28px; opacity: 0; color: var(--muted); }
  article:hover .icon, .icon:focus-visible, .icon[aria-expanded="true"] { opacity: 1; }
  .menu { position: absolute; z-index: 5; right: 0; bottom: 52px; min-width: 200px; background: var(--panel); border: 1px solid var(--line); border-radius: 10px; padding: 5px; box-shadow: var(--shadow); }
  .menu button { display: block; width: 100%; text-align: left; padding: 8px 11px; border-radius: 6px; }
  .menu button:hover { background: var(--raised); }
  @media (hover: none) { .icon { opacity: 1; } .open:hover { transform: none; } }
  @media (max-width: 640px) { .menu { position: fixed; z-index: 30; left: 12px; right: 12px; bottom: 70px; } .menu button { padding: 13px 12px; } h3 { font-size: 13.500px; } p { font-size: 12px; } .row { margin: 8px 0 6px; } }
  small { display: block; padding: 2px 11px 7px; color: var(--muted); font-size: 12px; }
</style>
