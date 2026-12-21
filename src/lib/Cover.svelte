<script lang="ts">
  import { api } from "./api";
  import type { Book } from "./types";
  let { book, lazy = true }: { book: Book; lazy?: boolean } = $props();
  let failed = $state(false);
</script>
<div class="cover">
  {#if failed || book.error}
    <span>{book.title}</span>
  {:else}
    <img class="art" src={api.image("cover", book.id)} alt="" loading={lazy ? "lazy" : "eager"} draggable="false" onerror={() => (failed = true)} />
  {/if}
</div>
<style>
  .cover { aspect-ratio: 2 / 3; width: 100%; border-radius: 7px; overflow: hidden; background: var(--raised); box-shadow: var(--shadow); position: relative; display: grid; place-items: center; }
  .cover::after { content: ""; position: absolute; inset: 0; border-radius: inherit; border: 1px solid color-mix(in srgb, var(--text) 12%, transparent); background: linear-gradient(90deg, rgba(0, 0, 0, .22), transparent 3%, rgba(255, 255, 255, .12) 4%, transparent 6%); }
  img { width: 100%; height: 100%; object-fit: cover; position: absolute; inset: 0; }
  span { padding: 14px; text-align: center; color: var(--muted); font-weight: 600; overflow-wrap: anywhere; }
</style>
