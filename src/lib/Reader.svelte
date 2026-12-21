<script lang="ts">
  import { onDestroy, tick, untrack } from "svelte";
  import { api, isAndroid, isMac } from "./api";
  import Cover from "./Cover.svelte";
  import Icon from "./Icon.svelte";
  import { buildSpreads, dayKey, nextInSeries, spreadOf, subtitle, wheelTurner } from "./logic";
  import ModePicker from "./ModePicker.svelte";
  import { app, attempt, closeBook, notify, onBack, openBook, patch, saveSettings } from "./store.svelte";
  import type { BookDetail, Layout, Rect } from "./types";
  import WindowControls from "./WindowControls.svelte";

  let { detail }: { detail: BookDetail } = $props();
  const id = untrack(() => detail.book.id);
  const book = $derived(detail.book);
  let pages = $state(untrack(() => detail.pages.map((p) => ({ ...p }))));
  const last = $derived(pages.length - 1);
  const startAt = untrack(() => (detail.book.finished && detail.book.currentPage >= detail.pages.length - 1 ? 0 : Math.min(detail.book.currentPage, detail.pages.length - 1)));

  let page = $state(Math.max(0, startAt));
  let zoom = $state(1);
  let guided = $state(false);
  let ended = $state(false);
  let drawer = $state(false);
  let fullscreen = $state(false);
  let awake = $state(true);
  let overControls = $state(false);
  let preview = $state<number | null>(null);
  let stage: HTMLElement;
  let W = $state(1);
  let H = $state(1);

  // Held upright, a screen has no room for two pages.
  const upright = $derived(isAndroid && W < H);
  const layout = $derived(app.settings.layout === "double" && upright ? "single" : app.settings.layout);
  const fit = $derived(app.settings.fit);
  const rtl = $derived(app.settings.rtl[id] ?? book.manga);
  const spreads = $derived(buildSpreads(pages, layout === "double"));
  const at = $derived(spreadOf(spreads, page));
  const spread = $derived(spreads[at] ?? []);
  const ratio = (i: number) => (pages[i]?.width && pages[i]?.height ? pages[i].width / pages[i].height : 2 / 3);
  const size = $derived.by(() => {
    const total = spread.reduce((s, i) => s + ratio(i), 0) || 1;
    const h = (fit === "width" ? W / total : Math.min(H, W / total)) * zoom;
    return { h, w: h * total };
  });
  const label = $derived.by(() => {
    const s = layout === "double" && !guided ? spreads[spreadOf(spreads, preview ?? page)] : [preview ?? page];
    return s.length > 1 ? `${s[0] + 1}–${s[1] + 1}` : `${s[0] + 1}`;
  });
  const marked = $derived(spread.some((i) => book.bookmarks.includes(i)));
  const upNext = $derived(nextInSeries(app.library.books, book));
  const shown = $derived(awake || overControls || drawer || ended);

  /* Moving around */
  function go(p: number) {
    ended = false;
    page = Math.max(0, Math.min(last, p));
    if (layout === "double" && !guided) page = spreads[spreadOf(spreads, page)][0];
    if (layout === "scroll" && !guided) stage.scrollTop = tops[page];
    else { void tick().then(() => { stage.scrollTop = 0; stage.scrollLeft = rtl ? stage.scrollWidth : 0; }); }
  }
  function turn(step: 1 | -1) {
    if (guided) return void movePanel(step);
    if (ended) { if (step < 0) ended = false; return; }
    if (layout === "scroll") {
      if (step > 0 && stage.scrollTop + H >= stage.scrollHeight - 2) ended = true;
      else stage.scrollBy({ top: step * H * 0.85, behavior: "smooth" });
      return;
    }
    const target = spreads[at + step];
    if (target) go(target[0]);
    else if (step > 0) ended = true;
  }
  /** Space reads down a tall page first, then turns it. */
  function advance(step: 1 | -1) {
    const room = step > 0 ? stage.scrollHeight - H - stage.scrollTop : stage.scrollTop;
    if (!guided && layout !== "scroll" && room > 4) stage.scrollBy({ top: step * H * 0.85, behavior: "smooth" });
    else turn(step);
  }

  /* Scroll layout: every page has a slot, only the ones nearby hold an image. */
  const column = $derived(Math.min(W, fit === "width" ? W : 860) * zoom);
  const tops = $derived.by(() => {
    let y = 0;
    return pages.map((_, i) => { const t = y; y += column / ratio(i) + 8; return t; });
  });
  function onscroll() {
    if (layout !== "scroll" || guided) return;
    const mid = stage.scrollTop + H * 0.4;
    let i = tops.findIndex((t) => t > mid);
    page = i === -1 ? last : Math.max(0, i - 1);
    if (stage.scrollTop + H >= stage.scrollHeight - 2) page = last;
  }
  function setLayout(l: Layout) {
    app.settings.layout = l; zoom = 1; guided = false; playing = false; saveSettings();
    void tick().then(() => go(page));
  }
  function learnSize(i: number, e: Event) {
    const im = e.currentTarget as HTMLImageElement;
    if (!pages[i].width && im.naturalWidth) pages[i] = { width: im.naturalWidth, height: im.naturalHeight };
  }

  /* Neighbours are decoded ahead so a page turn is instant. */
  const kept = new Map<number, HTMLImageElement>();
  $effect(() => {
    const want = new Set([-1, 1, 2].flatMap((d) => spreads[at + d] ?? []).concat(spread));
    for (const k of kept.keys()) if (!want.has(k)) kept.delete(k);
    for (const i of want) if (!kept.has(i)) { const im = new Image(); im.src = api.image("page", id, i); im.decode().catch(() => {}); kept.set(i, im); }
  });

  /* Guided view */
  const whole: Rect = { x: 0, y: 0, w: 1, h: 1 };
  const found = new Map<string, Promise<Rect[]>>();
  let panels = $state<Rect[]>([whole]);
  let panel = $state(0);
  let playing = $state(false);
  let guideTurn = 0;
  function findPanels(p: number) {
    const key = `${p}:${rtl}`;
    let job = found.get(key);
    if (!job) { job = api.panels(id, p, rtl).then((r) => (r.length ? r : [whole]), () => [whole]); found.set(key, job); }
    return job;
  }
  async function showGuided(p: number, from: "first" | "last" = "first") {
    const mine = ++guideTurn;
    const r = await findPanels(p);
    if (mine !== guideTurn) return;
    page = p; panels = r; panel = from === "first" ? 0 : r.length - 1;
    if (p < last) void findPanels(p + 1);
  }
  async function movePanel(step: 1 | -1) {
    if (ended) { if (step < 0) ended = false; return; }
    if (panels[panel + step]) panel += step;
    else if (step > 0 && page === last) { ended = true; playing = false; }
    else if (step > 0 || page > 0) await showGuided(page + step, step > 0 ? "first" : "last");
  }
  async function toggleGuided() {
    playing = false;
    if (guided) { guided = false; await tick(); go(page); }
    else { zoom = 1; panels = [whole]; panel = 0; guided = true; await showGuided(page); }
  }
  $effect(() => {
    if (!guided || !playing) return;
    void panel; void page;
    const t = setTimeout(() => void movePanel(1), app.settings.pace * 1000);
    return () => clearTimeout(t);
  });
  const focus = $derived.by(() => {
    const r = panels[panel] ?? whole, a = ratio(page);
    const ph = Math.min(H, W / a), pw = ph * a;
    const s = r === whole || r.w * r.h > 0.95 ? 1 : Math.min((W * 0.9) / (r.w * pw), (H * 0.8) / (r.h * ph), 5);
    return { pw, ph, s, x: W / 2 - (r.x + r.w / 2) * pw * s, y: H / 2 - (r.y + r.h / 2) * ph * s, r };
  });

  /* Zoom */
  function zoomTo(z: number, cx = W / 2, cy = H / 2) {
    if (guided) return;
    z = Math.max(1, Math.min(5, z));
    const k = z / zoom, x = stage.scrollLeft, y = stage.scrollTop;
    zoom = z;
    void tick().then(() => { stage.scrollLeft = (x + cx) * k - cx; stage.scrollTop = (y + cy) * k - cy; });
  }
  let lastWheel = 0;
  const wheel = wheelTurner();
  function onwheel(e: WheelEvent) {
    if (e.ctrlKey || e.metaKey) { e.preventDefault(); zoomTo(zoom * Math.exp(-e.deltaY / 400), e.clientX, e.clientY); return; }
    const freshPush = e.timeStamp - lastWheel > 350; // not the tail of the scroll that got here
    lastWheel = e.timeStamp;
    const fits = stage.scrollHeight <= H + 2;
    if (layout === "scroll" && !guided) { if (freshPush && e.deltaY > 0 && stage.scrollTop + H >= stage.scrollHeight - 2) ended = true; return; }
    if (guided || fits) { const step = wheel(e.deltaY, e.timeStamp); if (step) turn(step); }
  }
  let pinch = 1;
  const pinchStart = (e: Event) => { e.preventDefault(); pinch = zoom; };
  const pinchMove = (e: Event) => { e.preventDefault(); zoomTo(pinch * (e as Event & { scale: number }).scale); };
  $effect(() => {
    // Trackpad pinch on a Mac arrives as WebKit's own gesture events.
    stage.addEventListener("wheel", onwheel, { passive: false });
    stage.addEventListener("gesturestart", pinchStart);
    stage.addEventListener("gesturechange", pinchMove);
  });

  /* Touch: swipe to turn, pinch to zoom. The screen itself scrolls zoomed pages and the scroll layout. */
  let slide = $state(0);
  const canSwipe = $derived(guided || (layout !== "scroll" && zoom === 1));
  const touchAction = $derived(guided ? "none" : zoom > 1 ? "pan-x pan-y" : "pan-y");
  const rest = () => { clearTimeout(sleepTimer); awake = false; overControls = false; };
  let spreadFrom = 0, spreadZoom = 1;
  const gap = (t: TouchList) => Math.hypot(t[0].clientX - t[1].clientX, t[0].clientY - t[1].clientY);
  function touchStart(e: TouchEvent) { if (e.touches.length === 2) { grab = null; slide = 0; spreadFrom = gap(e.touches); spreadZoom = zoom; } }
  function touchMove(e: TouchEvent) {
    if (e.touches.length !== 2 || !spreadFrom) return;
    if (e.cancelable) e.preventDefault();
    const [a, b] = [e.touches[0], e.touches[1]];
    zoomTo((spreadZoom * gap(e.touches)) / spreadFrom, (a.clientX + b.clientX) / 2, (a.clientY + b.clientY) / 2);
  }
  $effect(() => {
    stage.addEventListener("touchstart", touchStart, { passive: true });
    stage.addEventListener("touchmove", touchMove, { passive: false });
  });
  onDestroy(onBack(() => {
    if (drawer) drawer = false;
    else if (ended) ended = false;
    else if (guided) void toggleGuided();
    else void leave();
    return true;
  }));

  /* Mouse: drag to move, click the sides to turn, click the middle to show or hide controls */
  let grab: { x: number; y: number; l: number; t: number; moved: boolean } | null = null;
  function down(e: PointerEvent) {
    if (e.button !== 0 || !e.isPrimary) return;
    grab = { x: e.clientX, y: e.clientY, l: stage.scrollLeft, t: stage.scrollTop, moved: false };
    stage.setPointerCapture(e.pointerId);
  }
  function move(e: PointerEvent) {
    if (!grab) return;
    const dx = e.clientX - grab.x, dy = e.clientY - grab.y;
    if (Math.hypot(dx, dy) > 5) grab.moved = true;
    if (e.pointerType === "touch") { if (grab.moved && canSwipe && !guided) slide = dx; }
    else if (grab.moved && !guided) { stage.scrollLeft = grab.l - dx; stage.scrollTop = grab.t - dy; }
  }
  function up(e: PointerEvent) {
    const g = grab; grab = null; slide = 0;
    if (!g) return;
    const touch = e.pointerType === "touch", dx = e.clientX - g.x, dy = e.clientY - g.y;
    if (g.moved) {
      if (touch && canSwipe && Math.abs(dx) > 40 && Math.abs(dx) > Math.abs(dy)) { rest(); turn((dx < 0) === !rtl ? 1 : -1); }
      return;
    }
    if (drawer) { drawer = false; return; }
    const side = e.clientX / W;
    const turns = layout !== "scroll" || guided;
    if (turns && side < 0.3) { if (touch) rest(); turn(rtl ? 1 : -1); }
    else if (turns && side > 0.7) { if (touch) rest(); turn(rtl ? -1 : 1); }
    else if (touch) { clearTimeout(sleepTimer); awake = !shown; overControls = false; lastActive = Date.now(); }
    else { awake = !awake; if (awake) wake(); }
  }
  function dbl(e: MouseEvent) {
    const side = e.clientX / W;
    if (!guided && (layout === "scroll" || (side > 0.3 && side < 0.7))) zoomTo(zoom > 1 ? 1 : 2, e.clientX, e.clientY);
  }
  let sleepTimer = 0, lastActive = Date.now(), lastX = -1, lastY = -1;
  function wake(e?: PointerEvent) {
    if (e) { if (e.pointerType === "touch") return; if (e.clientX === lastX && e.clientY === lastY) return; lastX = e.clientX; lastY = e.clientY; }
    awake = true; lastActive = Date.now();
    clearTimeout(sleepTimer);
    sleepTimer = window.setTimeout(() => (awake = false), 2600);
  }
  wake();

  /* Remembering the place */
  let saveTimer = 0, saved = -1;
  async function savePlace() {
    clearTimeout(saveTimer);
    const reached = !guided && layout === "double" && spread.includes(last) ? last : page;
    if (reached === saved) return;
    saved = reached;
    try { patch(await api.saveProgress(id, reached)); } catch (e) { saved = -1; notify(e); }
  }
  $effect(() => {
    void page;
    lastActive = Date.now();
    saveTimer = window.setTimeout(() => void savePlace(), 350);
    return () => clearTimeout(saveTimer);
  });
  const STEP = 15;
  const clock = setInterval(() => {
    const playingNow = guided && playing;
    if (document.hasFocus() && (playingNow || Date.now() - lastActive < 180_000)) void api.logReading(dayKey(new Date()), STEP).catch(() => {});
  }, STEP * 1000);
  onDestroy(() => { clearInterval(clock); clearTimeout(sleepTimer); });

  async function leave() { await savePlace(); if (fullscreen) await setFull(false); await closeBook(); }
  async function setFull(on: boolean) { await attempt(() => api.setFullscreen(on)); fullscreen = on; }
  if (!isAndroid) void api.isFullscreen().then((on) => (fullscreen = on)).catch(() => {});
  const bookmark = () => attempt(async () => patch(await api.toggleBookmark(id, spread.find((i) => book.bookmarks.includes(i)) ?? page)));
  function flipDirection() { app.settings.rtl[id] = !rtl; saveSettings(); if (guided) void showGuided(page); }
  async function readNext() { if (!upNext) return; await savePlace(); await openBook(upNext.id); }

  function key(e: KeyboardEvent) {
    if (e.ctrlKey || e.metaKey || e.altKey) return;
    const slider = (e.target as HTMLElement).matches?.("input[type=range]");
    const k = e.key.length === 1 ? e.key.toLowerCase() : e.key;
    if (slider && k.startsWith("Arrow")) return;
    lastActive = Date.now();
    const acts: Record<string, () => unknown> = {
      ArrowRight: () => turn(rtl ? -1 : 1), ArrowLeft: () => turn(rtl ? 1 : -1),
      ArrowDown: () => (guided ? turn(1) : stage.scrollBy({ top: 90 })), ArrowUp: () => (guided ? turn(-1) : stage.scrollBy({ top: -90 })),
      PageDown: () => turn(1), PageUp: () => turn(-1), " ": () => advance(e.shiftKey ? -1 : 1),
      Home: () => (guided ? showGuided(0) : go(0)), End: () => (guided ? showGuided(last) : go(last)),
      f: () => setFull(!fullscreen), F11: () => setFull(!fullscreen), g: toggleGuided, b: bookmark, m: flipDirection,
      d: () => setLayout(layout === "double" ? "single" : "double"), s: () => setLayout(layout === "scroll" ? "single" : "scroll"),
      p: () => { if (guided) playing = !playing; },
      "+": () => zoomTo(zoom * 1.25), "=": () => zoomTo(zoom * 1.25), "-": () => zoomTo(zoom / 1.25), "0": () => zoomTo(1),
      Escape: () => (drawer ? (drawer = false) : fullscreen ? setFull(false) : guided ? toggleGuided() : leave()),
    };
    if (!acts[k]) return;
    if (k === " " && (e.target as HTMLElement).matches?.("button")) return;
    e.preventDefault();
    void acts[k]();
  }
  /** Mouse clicks shouldn't leave focus on a button, or Space would press it again. */
  const letGo = (e: MouseEvent) => { if (e.detail > 0 && !(e.target as HTMLElement).matches("select")) (document.activeElement as HTMLElement | null)?.blur(); };

  const strip = $derived.by(() => {
    const c = preview ?? page, n = 13;
    return Array.from({ length: Math.min(last, c + n) - Math.max(0, c - n) + 1 }, (_, i) => i + Math.max(0, c - n));
  });
  const jump = (p: number) => (guided ? void showGuided(p) : go(p));
  $effect(() => { if (layout === "scroll" && H > 1) untrack(() => { if (page) stage.scrollTop = tops[page]; }); });
</script>

<svelte:window onkeydown={key} />
<!-- svelte-ignore a11y_no_static_element_interactions -->
<div class={["reader", { hidden: !shown }]} onclickcapture={letGo} onpointermove={wake} onkeydown={() => {}}>
  <div class={["stage", { pan: zoom > 1, locked: guided }]} bind:this={stage} bind:clientWidth={W} bind:clientHeight={H}
    {onscroll} onpointerdown={down} onpointermove={move} onpointerup={up} style="touch-action:{touchAction}" onpointercancel={() => { grab = null; slide = 0; }} ondblclick={dbl}>
    {#if guided}
      <div class="guide" style="width:{focus.pw}px;height:{focus.ph}px;transform:translate({focus.x}px,{focus.y}px) scale({focus.s})">
        {#key page}<img class="art" src={api.image("page", id, page)} alt="Page {page + 1}" draggable="false" onload={(e) => learnSize(page, e)} />{/key}
        <div class={["light", { off: focus.s === 1 }]} style="left:{focus.r.x * 100}%;top:{focus.r.y * 100}%;width:{focus.r.w * 100}%;height:{focus.r.h * 100}%"></div>
      </div>
    {:else if layout === "scroll"}
      <div class="column" style="width:{column}px">
        {#each pages as _, i (i)}
          <div style="height:{column / ratio(i)}px">
            {#if Math.abs(i - page) < 5}<img class="art" src={api.image("page", id, i)} alt="Page {i + 1}" draggable="false" onload={(e) => learnSize(i, e)} />{/if}
          </div>
        {/each}
      </div>
    {:else}
      <div class={["sheet", { pair: spread.length > 1, rtl }]} style="width:{size.w}px;height:{size.h}px;transform:{slide ? `translateX(${slide}px)` : 'none'}">
        {#each spread as i (i)}<img class="art" decoding="sync" src={api.image("page", id, i)} alt="Page {i + 1}" draggable="false" style="width:{size.h * ratio(i)}px" onload={(e) => learnSize(i, e)} />{/each}
      </div>
    {/if}
  </div>

  {#if drawer}
    <aside aria-label="Bookmarks">
      <h2>Bookmarks</h2>
      {#each book.bookmarks as b}
        <button onclick={() => { drawer = false; jump(b); }}><img class="art" src={api.image("thumb", id, b)} alt="" />Page {b + 1}</button>
      {:else}<p>No bookmarks yet. {isAndroid ? "Tap the bookmark at the top" : "Press B"} to mark the page you're on.</p>{/each}
    </aside>
  {/if}

  {#if ended}
    <div class="end">
      <h1>{book.title} {subtitle(book)}</h1>
      <p>That was the last page.</p>
      {#if upNext}
        <div class="next"><Cover book={upNext} lazy={false} /></div>
        <button class="primary" onclick={readNext}>Read {subtitle(upNext) || upNext.title}</button>
      {/if}
      <div class="more"><button class="quiet" onclick={() => (ended = false)}>Back to the last page</button><button class="quiet" onclick={leave}>Go to library</button></div>
    </div>
  {/if}

  <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
  <header class={{ mac: isMac && !fullscreen, phone: isAndroid }} data-tauri-drag-region onpointerenter={() => (overControls = true)} onpointerleave={() => (overControls = false)}>
    <button class="icon" aria-label="Back to library" title="Back to library (Esc)" onclick={leave}><Icon name="back" /></button>
    <p class="name"><b>{book.title}</b> {subtitle(book)}</p>
    <button class={["icon", { on: marked }]} aria-pressed={marked} aria-label="Bookmark this page" title="Bookmark this page (B)" onclick={bookmark}><Icon name="bookmark" fill={marked} /></button>
    <button class={["icon", { on: drawer }]} aria-label="Show bookmarks" title="Show bookmarks" onclick={() => (drawer = !drawer)}><Icon name="list" /></button>
    <button class={["icon", { on: rtl }]} aria-pressed={rtl} aria-label="Read right to left" title={rtl ? "Reading right to left (M)" : "Reading left to right (M)"} onclick={flipDirection}><Icon name="swap" /></button>
    {#if !isAndroid}<button class={["icon", { on: fullscreen }]} aria-label="Fullscreen" title="Fullscreen (F)" onclick={() => setFull(!fullscreen)}><Icon name="full" /></button>{/if}
    <WindowControls />
  </header>

  <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
  <section class="hud" aria-label="Reading controls" onpointerdown={(e) => { if (e.pointerType === "touch") { clearTimeout(sleepTimer); awake = true; } }} onpointerenter={() => (overControls = true)} onpointerleave={() => (overControls = false)}>
    <div class="line">
      <ModePicker />
      <label class="sun" title="Brightness"><Icon name="sun" size={17} /><input type="range" min="0.3" max="1" step="0.01" bind:value={app.settings.brightness} aria-label="Brightness" style="--fill:{((app.settings.brightness - 0.3) / 0.7) * 100}%" /></label>
      {#if guided}
        <div class="group">
          <button class="icon" aria-label="Previous panel" title="Previous panel" onclick={() => movePanel(-1)}><Icon name={rtl ? "forward" : "back"} /></button>
          <button class={["icon", { on: playing }]} aria-label={playing ? "Pause" : "Play panels"} title="Move by itself (P)" onclick={() => (playing = !playing)}><Icon name={playing ? "pause" : "play"} /></button>
          <button class="icon" aria-label="Next panel" title="Next panel (Space)" onclick={() => movePanel(1)}><Icon name={rtl ? "back" : "forward"} /></button>
          <span class="count">{panels.length > 1 ? `Panel ${panel + 1} of ${panels.length}` : "Whole page"}</span>
          <select aria-label="Time per panel" bind:value={app.settings.pace} onchange={saveSettings}>{#each [3, 5, 8, 12] as s}<option value={s}>{s} s</option>{/each}</select>
        </div>
      {:else}
        <div class="group zooms">
          <button class="icon" aria-label="Zoom out" title="Zoom out (-)" disabled={zoom <= 1} onclick={() => zoomTo(zoom / 1.25)}><Icon name="minus" /></button>
          <button class="pct" title="Back to 100% (0)" onclick={() => zoomTo(1)}>{Math.round(zoom * 100)}%</button>
          <button class="icon" aria-label="Zoom in" title="Zoom in (+)" disabled={zoom >= 5} onclick={() => zoomTo(zoom * 1.25)}><Icon name="plus" /></button>
          <button class={["icon", { on: fit === "width" }]} aria-pressed={fit === "width"} aria-label="Fit to width" title="Fit to width" onclick={() => { app.settings.fit = fit === "width" ? "page" : "width"; zoom = 1; saveSettings(); }}><Icon name="fitwidth" /></button>
        </div>
      {/if}
      <div class="group">
        <button class={["icon", { on: !guided && layout === "single" }]} aria-label="One page" title="One page (D)" onclick={() => setLayout("single")}><Icon name="single" /></button>
        {#if !upright}<button class={["icon", { on: !guided && layout === "double" }]} aria-label="Two pages" title="Two pages (D)" onclick={() => setLayout("double")}><Icon name="double" /></button>{/if}
        <button class={["icon", { on: !guided && layout === "scroll" }]} aria-label="Scroll down" title="Scroll down (S)" onclick={() => setLayout("scroll")}><Icon name="scroll" /></button>
        <button class={["icon", { on: guided }]} aria-label="Panel by panel" title="Panel by panel (G)" onclick={toggleGuided}><Icon name="guided" /></button>
      </div>
    </div>
    <div class="line">
      <input class="pages" type="range" min="0" max={last} value={preview ?? page} aria-label="Page" aria-valuetext="Page {page + 1}" style="direction:{rtl ? 'rtl' : 'ltr'};--dir:{rtl ? 'left' : 'right'};--fill:{((preview ?? page) / Math.max(1, last)) * 100}%"
        oninput={(e) => (preview = +e.currentTarget.value)} onchange={(e) => { const p = +e.currentTarget.value; preview = null; jump(p); e.currentTarget.blur(); }} />
      <span class="count">{label} of {pages.length}</span>
    </div>
    <div class={["strip", { rtl }]}>
      {#each strip as i (i)}
        <button class={{ here: preview === null ? (guided || layout !== "double" ? i === page : spread.includes(i)) : i === preview }} tabindex="-1" aria-label="Go to page {i + 1}" onclick={() => jump(i)}>
          <img class="art" src={api.image("thumb", id, i)} alt="" draggable="false" />{#if book.bookmarks.includes(i)}<i></i>{/if}
        </button>
      {/each}
    </div>
  </section>
</div>

<style>
  .reader { position: fixed; inset: 0; background: var(--stage); }
  .hidden { cursor: none; }
  .stage { position: absolute; inset: 0; overflow: auto; display: flex; scrollbar-width: none; }
  .stage::-webkit-scrollbar { display: none; }
  .stage.pan { cursor: grab; } .stage.pan:active { cursor: grabbing; }
  .stage.locked { overflow: hidden; display: block; }
  .hidden .stage.pan { cursor: none; }
  .sheet { margin: auto; display: flex; flex: none; position: relative; }
  .sheet.rtl { flex-direction: row-reverse; }
  .sheet img { height: 100%; flex: none; }
  .sheet.pair::after { content: ""; position: absolute; inset: 0; pointer-events: none; background: linear-gradient(90deg, transparent 46%, rgba(0, 0, 0, .05) 48.500%, rgba(0, 0, 0, .24) 50%, rgba(0, 0, 0, .05) 51.500%, transparent 54%); }
  .column { margin: 0 auto; flex: none; }
  .column div { margin-bottom: 8px; background: var(--panel); }
  .column img { width: 100%; height: 100%; }
  .guide { position: absolute; left: 0; top: 0; transform-origin: 0 0; transition: transform .5s cubic-bezier(.3, .1, .2, 1); }
  .guide img { width: 100%; height: 100%; }
  .light { position: absolute; box-shadow: 0 0 0 4000px color-mix(in srgb, var(--stage) 86%, transparent); transition: all .5s cubic-bezier(.3, .1, .2, 1); border-radius: 3px; }
  .light.off { box-shadow: 0 0 0 4000px transparent; }
  header, .hud { transition: opacity .22s ease, transform .22s ease; z-index: 10; }
  header { position: absolute; inset: 0 0 auto; height: 50px; display: flex; align-items: center; gap: 4px; padding-left: 10px; background: var(--hud); border-bottom: 1px solid var(--line); }
  header.mac { padding-left: 84px; padding-right: 10px; }
  header.phone { padding-right: 10px; }
  .hidden header { opacity: 0; transform: translateY(-100%); pointer-events: none; }
  .hidden .hud { opacity: 0; transform: translate(-50%, 24px); pointer-events: none; }
  .name { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; color: var(--muted); pointer-events: none; }
  .name b { color: var(--text); font-weight: 600; margin-right: 6px; }
  .hud { position: absolute; left: 50%; bottom: 20px; transform: translate(-50%, 0); width: min(980px, calc(100% - 32px)); padding: 12px 16px; background: var(--hud); border: 1px solid var(--line); border-radius: 16px; box-shadow: var(--shadow); -webkit-backdrop-filter: blur(14px); backdrop-filter: blur(14px); }
  .line { display: flex; align-items: center; gap: 14px; }
  .group { display: flex; align-items: center; gap: 2px; }
  .line > .group:last-child { margin-left: auto; }
  .sun { display: flex; align-items: center; gap: 8px; color: var(--muted); }
  .sun input { width: 84px; }
  .count, .pct { color: var(--muted); font-size: 13.500px; font-variant-numeric: tabular-nums; white-space: nowrap; }
  .pct { width: 48px; text-align: center; }
  .group .count { padding: 0 10px; min-width: 104px; }
  select { background: var(--raised); border: 1px solid var(--line); border-radius: 7px; padding: 4px 6px; font-size: 13px; }
  .pages { flex: 1; min-width: 0; }
  .line + .line { margin-top: 6px; }
  .strip { display: flex; justify-content: center; gap: 6px; height: 62px; align-items: center; overflow: hidden; margin-top: 4px; -webkit-mask: linear-gradient(90deg, transparent, #000 8%, #000 92%, transparent); mask: linear-gradient(90deg, transparent, #000 8%, #000 92%, transparent); }
  .strip.rtl { flex-direction: row-reverse; }
  .strip button { position: relative; width: 34px; height: 50px; flex: none; border-radius: 4px; overflow: hidden; background: var(--track); opacity: .62; }
  .strip button:hover { opacity: 1; }
  .strip button.here { opacity: 1; width: 38px; height: 56px; box-shadow: inset 0 0 0 2px var(--accent); }
  .strip button.here img { inset: 3px; width: calc(100% - 6px); height: calc(100% - 6px); }
  .strip img { position: absolute; inset: 0; width: 100%; height: 100%; object-fit: cover; }
  .strip i { position: absolute; right: 3px; top: 0; width: 7px; height: 12px; background: var(--accent); clip-path: polygon(0 0, 100% 0, 100% 100%, 50% 70%, 0 100%); }
  aside { position: absolute; z-index: 11; left: 14px; top: 64px; width: 220px; max-height: calc(100% - 250px); overflow-y: auto; background: var(--panel); border: 1px solid var(--line); border-radius: 14px; padding: 16px; box-shadow: var(--shadow); }
  aside h2 { font-weight: 600; margin-bottom: 10px; }
  aside p { color: var(--muted); font-size: 13.500px; }
  aside button { display: flex; width: 100%; align-items: center; gap: 12px; padding: 6px; border-radius: 8px; }
  aside button:hover { background: var(--raised); }
  aside img { height: 62px; width: 42px; object-fit: cover; border-radius: 4px; }
  .end { position: absolute; inset: 0; z-index: 9; display: flex; flex-direction: column; align-items: center; justify-content: center; gap: 12px; text-align: center; padding: 60px 20px 190px; background: color-mix(in srgb, var(--stage) 97%, transparent); }
  .end h1 { font-size: 27px; font-weight: 700; letter-spacing: -.01em; }
  .end p { color: var(--muted); }
  .next { width: min(170px, 20vh); margin: 14px 0 8px; }
  .more { display: flex; gap: 10px; margin-top: 8px; }
  @media (max-width: 960px) { .sun { display: none; } .line { gap: 8px; } }
  @media (max-width: 640px) {
    .hud { left: 0; bottom: 0; width: 100%; transform: none; padding: 12px; border-width: 1px 0 0; border-radius: 16px 16px 0 0; }
    .hidden .hud { transform: translateY(24px); }
    .line { flex-wrap: wrap; } .line .icon { width: 42px; height: 42px; }
    .group .count { min-width: 0; padding: 0 4px; } .pages { height: 34px; }
    .strip button { width: 38px; }
    aside { max-height: calc(100% - 330px); } .end { padding-bottom: 60px; }
  }
  @media (max-height: 480px) { .strip { display: none; } .hud { bottom: 8px; padding: 8px 14px; } .end { padding: 56px 20px 12px; } .next { width: 80px; margin: 0; } }
</style>
