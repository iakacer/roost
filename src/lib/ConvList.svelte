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
  <div class="ws">{g.ws}</div>
  {#each g.items as c (c.id)}
    {@const st = store.statusOf(c.id)}
    <button class="row" class:active={store.shown(c.id)} aria-disabled={!c.cwd} onclick={() => c.cwd && onopen(c)} oncontextmenu={(e) => onmenu(e, c)}>
      <span class="dot {st}" class:deep={st === "asleep" && !store.sleepingTab(c.id)}></span><span class="title">{c.title}</span><span class="state">{store.wordOf(c.id)}</span>
    </button>
  {/each}
{:else}
  <div class="empty">{t("None")}</div>
{/each}

<style>
  .ws {
    padding: 6px 8px 2px;
    color: var(--fg-3);
    font-size: 11px;
  }
  .row {
    display: flex;
    align-items: center;
    gap: 8px;
    width: 100%;
    padding: 5px 8px;
    border: 0;
    border-radius: var(--r-sm);
    background: none;
    color: var(--fg);
    text-align: left;
  }
  .row:hover,
  .row.active {
    background: var(--sel);
  }
  .row[aria-disabled="true"] {
    cursor: default;
  }
  .title {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .state {
    flex: none;
    color: var(--fg-3);
    font-size: 12px;
  }
  .dot.asleep.deep {
    opacity: 0.45;
  }
  .empty {
    padding: 6px 8px 8px;
    color: var(--fg-3);
  }
</style>
