<script lang="ts">
  import { onDestroy } from "svelte";
  import { api, isAndroid, isMac } from "./api";
  import BookCard from "./BookCard.svelte";
  import Cover from "./Cover.svelte";
  import Icon from "./Icon.svelte";
  import { byName, duration, lastRead, matches, progress, readingWeek, subtitle } from "./logic";
  import ModePicker from "./ModePicker.svelte";
  import { addFolder, app, attempt, onBack, openBook, openPaths, type Filter, type View } from "./store.svelte";
  import type { Book } from "./types";
  import WindowControls from "./WindowControls.svelte";

  let sort = $state<"name" | "added" | "read">("name");
  let search: HTMLInputElement;
  const books = $derived(app.library.books);
  const usable = $derived(books.filter((b) => !b.error && !b.missing));
  const byRecent = (a: Book, b: Book) => (b.lastReadAt ?? 0) - (a.lastReadAt ?? 0);
  const started = $derived(usable.filter((b) => b.lastReadAt).sort(byRecent));
  const hero = $derived(started.find((b) => !b.finished) ?? null);
  const recent = $derived(started.filter((b) => b.id !== hero?.id).slice(0, 6));
  const fresh = $derived(usable.filter((b) => !b.started && !b.finished).sort((a, b) => b.addedAt - a.addedAt || byName(a, b)).slice(0, 12));
  const shelves = $derived.by(() => {
    const m = new Map<string, Book[]>();
    for (const b of books) if (b.shelf) m.set(b.shelf, [...(m.get(b.shelf) ?? []), b]);
    return [...m].map(([name, list]) => ({ name, list: list.sort(byName) })).sort((a, b) => a.name.localeCompare(b.name));
  });
  const week = $derived(readingWeek(app.library.days));
  const peak = $derived(Math.max(1, ...week.week.map((d) => d.seconds)));
  const filters: [Filter, string][] = [["all", "All"], ["unread", "Unread"], ["reading", "In progress"], ["finished", "Finished"]];
  const shown = $derived(
    books
      .filter((b) => (!app.shelf || b.shelf === app.shelf) && matches(b, app.query))
      .filter((b) => app.filter === "all" || (app.filter === "finished" ? b.finished : app.filter === "reading" ? b.started && !b.finished : !b.started && !b.finished))
      .sort(sort === "name" ? byName : sort === "added" ? (a, b) => b.addedAt - a.addedAt || byName(a, b) : byRecent),
  );
  const searching = $derived(app.query.trim() !== "");
  const view = $derived<View>(searching ? "library" : app.view);
  const go = (v: View) => { app.view = v; app.query = ""; app.shelf = null; app.filter = "all"; };
  const openShelf = (name: string) => { go("library"); app.shelf = name; };
  onDestroy(onBack(() => {
    if (app.settingsOpen) app.settingsOpen = false;
    else if (app.shelf && !searching) go("shelves");
    else if (searching || app.view !== "home") go("home");
    else return false;
    return true;
  }));
  const nav: [View, string][] = [["home", "Home"], ["library", "Library"], ["shelves", "Shelves"]];
</script>

<svelte:window onkeydown={(e) => {
  if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "f") { e.preventDefault(); search.focus(); search.select(); }
  if (e.key === "Escape" && document.activeElement === search) { app.query = ""; search.blur(); }
}} />

<div class="shell">
  <header class={{ mac: isMac, phone: isAndroid }} data-tauri-drag-region>
    <div class="brand"><Icon name="logo" size={26} /><b>Comic Box</b></div>
    <nav>
      {#each nav as [id, name]}<button aria-current={view === id ? "page" : undefined} onclick={() => go(id)}>{name}</button>{/each}
    </nav>
    <label class="search"><Icon name="search" size={17} /><input bind:this={search} bind:value={app.query} placeholder="Search your comics" aria-label="Search your comics" spellcheck="false" /></label>
    <button class={["icon", { on: app.settingsOpen }]} aria-label="Settings" title="Settings" onclick={() => (app.settingsOpen = !app.settingsOpen)}><Icon name="gear" /></button>
    <WindowControls />
  </header>

  <main>
    {#if app.scan}<p class="scan" role="status">Adding comics: {app.scan.done} of {app.scan.total}</p>{/if}
    {#if app.ready && !books.length && !app.scan}
      <section class="empty">
        <Icon name="folder" size={54} />
        <h1>Where are your comics?</h1>
        <p>Pick the folder you keep them in. Comic Box reads CBZ, CBR and CB7 files and never changes them.{#if !isAndroid} You can also drop files here.{/if}</p>
        <div><button class="primary" onclick={() => addFolder()}>Choose folder</button>{#if !isAndroid}<button class="quiet" onclick={async () => openPaths((await attempt(api.pickFiles)) ?? [])}>Open a file</button>{/if}</div>
      </section>
    {:else if view === "home"}
      <div class={["top", { solo: !week.total || !hero }]}>
        {#if hero}
          <section class="hero">
            <button class="herocover" aria-label="Keep reading {hero.title}" onclick={() => openBook(hero.id)}><Cover book={hero} lazy={false} /></button>
            <div class="info">
              <h1>{hero.title}</h1>
              {#if subtitle(hero)}<p class="sub">{subtitle(hero)}</p>{/if}
              {#if hero.authors}<p class="by">{hero.authors}</p>{/if}
              <div class="bar"><i style="width:{progress(hero) * 100}%"></i></div>
              <p class="by">Page {hero.currentPage + 1} of {hero.pageCount}. {lastRead(hero.lastReadAt)}.</p>
              <button class="primary" onclick={() => openBook(hero.id)}>Keep reading</button>
            </div>
          </section>
        {/if}
        {#if week.total}
          <section class="week">
            <h2>This week</h2>
            <p><strong>{duration(week.total)}</strong> of reading</p>
            <div class="days">
              {#each week.week as d}<div title="{d.label}: {duration(d.seconds)}"><i class={{ none: !d.seconds }} style="height:{d.seconds ? 8 + (d.seconds / peak) * 92 : 3}%"></i><span>{d.label.slice(0, 2)}</span></div>{/each}
            </div>
            {#if week.streak > 1}<p class="by">{week.streak} days in a row</p>{/if}
          </section>
        {/if}
      </div>
      {#if recent.length}<h2 class="head">Recent reads</h2><div class="grid">{#each recent as book (book.id)}<BookCard {book} />{/each}</div>{/if}
      {#if fresh.length}<h2 class="head">Not started yet</h2><div class="grid">{#each fresh as book (book.id)}<BookCard {book} />{/each}</div>{/if}
      {#if shelves.length}
        <div class="chips"><span>Shelves</span>{#each shelves as s}<button class="quiet" onclick={() => openShelf(s.name)}>{s.name} <em>{s.list.length}</em></button>{/each}</div>
      {/if}
    {:else if view === "library"}
      <div class="tools">
        <h1>{searching ? "Search results" : (app.shelf ?? "Library")}</h1>
        <div class="seg" role="group" aria-label="Show">{#each filters as [id, name]}<button aria-pressed={app.filter === id} onclick={() => (app.filter = id)}>{name}</button>{/each}</div>
        <select bind:value={sort} aria-label="Sort by"><option value="name">By name</option><option value="added">Newest first</option><option value="read">Last read</option></select>
      </div>
      {#if shown.length}<div class="grid">{#each shown as book (book.id)}<BookCard {book} />{/each}</div>
      {:else}<p class="nothing">{searching ? `No comics match “${app.query.trim()}”.` : "No comics here yet."}</p>{/if}
    {:else}
      <div class="tools"><h1>Shelves</h1></div>
      {#if shelves.length}
        <div class="shelves">
          {#each shelves as s}
            <button class="shelf" onclick={() => openShelf(s.name)}>
              <div class="fan">{#each s.list.filter((b) => !b.error).slice(0, 3) as book (book.id)}<div><Cover {book} /></div>{/each}</div>
              <b>{s.name}</b><span>{s.list.length} {s.list.length === 1 ? "comic" : "comics"}</span>
            </button>
          {/each}
        </div>
      {:else}<p class="nothing">Shelves come from the folders inside your comics folder. Put comics in a subfolder and it shows up here.</p>{/if}
    {/if}
  </main>
</div>

{#if app.settingsOpen}
  <button class="veil" aria-label="Close settings" onclick={() => (app.settingsOpen = false)}></button>
  <aside aria-label="Settings">
    <h2>Reading mode</h2>
    <ModePicker />
    {#if !isAndroid}<p class="by">Press R to switch between color and your last reading mode.</p>{/if}
    <h2>Brightness</h2>
    <input type="range" min="0.3" max="1" step="0.01" bind:value={app.settings.brightness} aria-label="Brightness" style="--fill:{((app.settings.brightness - 0.3) / 0.7) * 100}%" />
    <h2>Comics folders</h2>
    {#each app.library.folders as f}
      <div class="folder"><span title={f}>{f}</span><button class="icon" aria-label="Remove {f}" title="Remove from library. Files stay where they are." onclick={async () => { await attempt(() => api.removeFolder(f)); app.library = await api.library(); }}><Icon name="close" size={16} /></button></div>
    {:else}<p class="by">None yet.</p>{/each}
    <div class="btns"><button class="quiet" onclick={() => addFolder()}>Add folder</button><button class="quiet" disabled={!app.library.folders.length} onclick={() => attempt(api.rescan)}>Look for new comics</button></div>
  </aside>
{/if}

<style>
  .shell { height: 100%; display: flex; flex-direction: column; }
  header { display: flex; align-items: center; gap: 10px; height: 64px; padding-left: 26px; background: var(--panel); border-bottom: 1px solid var(--line); flex: none; }
  header.mac { padding-left: 92px; padding-right: 16px; }
  header.phone { padding-right: 14px; }
  .brand { display: flex; align-items: center; gap: 11px; font-size: 18px; pointer-events: none; color: var(--accent); white-space: nowrap; }
  .brand b { color: var(--text); font-weight: 700; }
  nav { display: flex; flex: none; margin: 0 auto 0 22px; }
  nav button { padding: 8px 14px; color: var(--muted); position: relative; }
  nav button:hover, nav button[aria-current] { color: var(--text); }
  nav button[aria-current]::after { content: ""; position: absolute; left: 14px; right: 14px; bottom: 0; height: 2px; border-radius: 1px; background: var(--accent); }
  .search { display: flex; align-items: center; gap: 9px; flex: 0 1 340px; min-width: 120px; padding: 0 12px; height: 38px; background: var(--bg); border: 1px solid var(--line); border-radius: 9px; color: var(--muted); }
  .search:focus-within { border-color: var(--accent); }
  .search input { flex: 1; min-width: 0; background: none; border: 0; outline: 0; color: var(--text); }
  .search input::placeholder { color: var(--muted); }
  main { flex: 1; overflow-y: auto; padding: 34px max(34px, calc(50% - 640px)) 50px; }
  .scan { color: var(--muted); margin-bottom: 18px; }
  .top { display: grid; grid-template-columns: 1fr 270px; gap: 18px; }
  .top.solo { grid-template-columns: 1fr; }
  .top.solo .week { max-width: 300px; }
  .hero, .week { background: var(--panel); border: 1px solid var(--line); border-radius: 14px; }
  .hero { display: flex; gap: 36px; padding: 28px; align-items: center; min-width: 0; }
  .herocover { width: 196px; flex: none; border-radius: 7px; }
  .info { flex: 1; min-width: 0; display: flex; flex-direction: column; align-items: flex-start; }
  .info h1 { font-size: 34px; line-height: 1.15; font-weight: 700; letter-spacing: -.02em; overflow-wrap: anywhere; }
  .sub { font-size: 18px; margin-top: 6px; }
  .by { color: var(--muted); font-size: 13.500px; margin-top: 4px; }
  .info .bar { width: 100%; height: 6px; border-radius: 3px; margin: 24px 0 8px; }
  .info .primary { margin-top: 22px; }
  .week { padding: 22px; display: flex; flex-direction: column; }
  .week h2 { color: var(--muted); }
  .week strong { font-size: 22px; font-weight: 700; color: var(--accent); }
  .days { flex: 1; min-height: 90px; display: flex; gap: 8px; margin-top: 16px; }
  .days div { flex: 1; display: flex; flex-direction: column; justify-content: flex-end; align-items: center; gap: 5px; }
  .days i { width: 100%; max-width: 20px; background: var(--accent); border-radius: 4px; }
  .days i.none { background: var(--track); }
  .days span { font-size: 11px; color: var(--muted); }
  .head { font-size: 19px; font-weight: 600; margin: 36px 0 16px; }
  .grid { display: grid; grid-template-columns: repeat(auto-fill, minmax(168px, 1fr)); gap: 28px 24px; }
  .chips { display: flex; flex-wrap: wrap; align-items: center; gap: 9px; margin-top: 40px; padding-top: 22px; border-top: 1px solid var(--line); color: var(--muted); }
  .chips .quiet { padding: 6px 14px; border-radius: 20px; color: var(--text); }
  .chips em { font-style: normal; color: var(--muted); margin-left: 4px; }
  .tools { display: flex; align-items: center; gap: 14px; margin-bottom: 26px; }
  .tools h1 { font-size: 27px; font-weight: 700; letter-spacing: -.01em; margin-right: auto; }
  select { background: var(--panel); border: 1px solid var(--line); border-radius: 9px; padding: 8px 10px; }
  .nothing { color: var(--muted); max-width: 52ch; padding: 40px 0; }
  .shelves { display: grid; grid-template-columns: repeat(auto-fill, minmax(270px, 1fr)); gap: 20px; }
  .shelf { text-align: left; background: var(--panel); border: 1px solid var(--line); border-radius: 14px; padding: 24px; display: grid; }
  .shelf:hover { border-color: var(--accent); }
  .shelf b { font-size: 17px; font-weight: 600; margin-top: 18px; }
  .shelf span { color: var(--muted); }
  .fan { display: flex; height: 168px; }
  .fan div { width: 112px; flex: none; }
  .fan div + div { margin-left: -58px; }
  .fan div:nth-child(1) { z-index: 3; } .fan div:nth-child(2) { z-index: 2; scale: .93; } .fan div:nth-child(3) { z-index: 1; scale: .86; }
  .empty { height: 100%; display: flex; flex-direction: column; align-items: center; justify-content: center; text-align: center; gap: 14px; color: var(--muted); }
  .empty h1 { font-size: 30px; font-weight: 700; color: var(--text); letter-spacing: -.02em; }
  .empty p { max-width: 50ch; }
  .empty div { display: flex; gap: 10px; margin-top: 12px; color: var(--text); }
  .veil { position: fixed; inset: 64px 0 0; z-index: 20; cursor: default; }
  aside { position: fixed; z-index: 21; right: 16px; top: 74px; width: 404px; max-height: calc(100% - 94px); overflow-y: auto; background: var(--panel); border: 1px solid var(--line); border-radius: 14px; padding: 20px; box-shadow: var(--shadow); }
  aside h2 { font-weight: 600; margin: 22px 0 9px; }
  aside h2:first-child { margin-top: 0; }
  aside input { width: 100%; }
  .folder { display: flex; align-items: center; gap: 8px; }
  .folder span { flex: 1; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; color: var(--muted); }
  .btns { display: flex; gap: 8px; margin-top: 12px; }
  .btns button:disabled { opacity: .4; }
  @media (max-width: 1000px) { .top { grid-template-columns: 1fr; } .week { display: none; } .hero { gap: 24px; } .info h1 { font-size: 27px; } }
  @media (max-width: 640px) {
    header, header.mac { flex-wrap: wrap; height: auto; padding: 10px 14px; gap: 10px; }
    .brand { margin-right: auto; }
    .search { order: 3; flex: 1 0 100%; height: 42px; }
    nav { position: fixed; z-index: 15; inset: auto 0 0; margin: 0; background: var(--panel); border-top: 1px solid var(--line); }
    nav button { flex: 1; padding: 17px 0; }
    nav button[aria-current]::after { top: -1px; bottom: auto; left: 25%; right: 25%; }
    main { padding: 18px 14px 84px; }
    .hero { padding: 16px; gap: 16px; align-items: flex-start; }
    .herocover { width: 108px; }
    .info h1 { font-size: 20px; } .sub { font-size: 15px; margin-top: 2px; } .by { font-size: 12.500px; }
    .info .bar { margin: 12px 0 4px; } .info .primary { margin-top: 12px; }
    .head { font-size: 17px; margin: 26px 0 12px; }
    .grid { grid-template-columns: repeat(auto-fill, minmax(98px, 1fr)); gap: 18px 12px; }
    .tools { flex-wrap: wrap; gap: 10px; margin-bottom: 18px; } .tools h1 { font-size: 22px; }
    .tools .seg { order: 3; flex: 1 0 100%; } .tools .seg button { flex: auto; padding: 8px 4px; }
    .veil { inset: 0; }
    aside { left: 12px; right: 12px; top: 12px; width: auto; max-height: calc(100% - 24px); }
    aside input { height: 34px; } .btns button { padding: 12px 14px; }
  }
</style>
