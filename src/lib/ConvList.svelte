<script module lang="ts">
  /** A conversation in one of the lists (status bar, Settings > Running and Rex conversations).
   *  `cwd` is empty for a Rex tab Roost doesn't list. */
  export type Conv = { id: string; title: string; cwd: string; ws: string };
  export type ConvGroup = { ws: string; items: Conv[] };
</script>

<script lang="ts">
  // Conversations grouped by workspace: a click opens one, a right-click shows its menu.
  import { store } from "./store.svelte";
  import { t } from "./i18n.svelte";

  let { groups, onopen, onmenu }: { groups: ConvGroup[]; onopen: (c: Conv) => void; onmenu: (e: MouseEvent, c: Conv) => void } = $props();
</script>

{#each groups as g (g.ws)}
  <div class="ws hint">{g.ws}</div>
  {#each g.items as c (c.id)}
    {@const st = store.statusOf(c.id)}
    <button class="item" class:on={store.shown(c.id)} aria-disabled={!c.cwd} onclick={() => c.cwd && onopen(c)} oncontextmenu={(e) => onmenu(e, c)}>
      <span class="name">{c.title}</span><span class="meta">{store.wordOf(c.id)}</span><span class="dot {st}"></span>
    </button>
  {/each}
{:else}
  <div class="ws hint">{t("None")}</div>
{/each}

<style>
  .ws {
    padding: 5px 8px;
  }
  .item ~ .ws {
    margin-top: 8px;
  }
  .item[aria-disabled="true"] {
    background: none;
    cursor: default;
  }
</style>
