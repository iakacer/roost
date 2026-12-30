<script module lang="ts">
  /** One line of a menu, or "-" for a divider. `checked`: what is on, or the one picked.
   *  `confirm`: the click first asks with this text, a second click does it. A line of `swatches`
   *  picks a colour (`null`: none); `custom` opens a colour picker that outlives the menu. */
  export type MenuItem =
    | { label: string; checked?: boolean; hint?: string; danger?: boolean; confirm?: string; action: () => void }
    | { label: string; swatches: readonly string[]; current?: string; pick: (c: string | null) => void; custom: () => void }
    | "-";
  export type MenuAt = { x: number; y: number; above?: number; items: MenuItem[] };

  /** Where to open a menu: at the pointer (right-click), or under the element clicked (`above` it
   *  where there is no room below). */
  export function menuAt(e: MouseEvent, items: MenuItem[]): MenuAt {
    e.preventDefault();
    e.stopPropagation();
    if (e.type === "contextmenu") return { x: e.clientX, y: e.clientY, items };
    const r = (e.currentTarget as HTMLElement).getBoundingClientRect();
    return { x: r.left, y: r.bottom + 4, above: r.top - 4, items };
  }
</script>

<script lang="ts">
  import Icon from "./Icon.svelte";
  import Swatches from "./Swatches.svelte";
  import { t } from "./i18n.svelte";

  let { at, onclose }: { at: MenuAt; onclose: () => void } = $props();
  let el = $state<HTMLDivElement>();
  let pos = $state({ x: 0, y: 0 });
  let asking = $state(-1);
  /** Room for the check, where there is one. */
  let checks = $derived(at.items.some((it) => it !== "-" && "checked" in it && it.checked !== undefined));

  // Keep it inside the window.
  $effect(() => {
    if (!el) return;
    const { width, height } = el.getBoundingClientRect();
    pos = { x: Math.min(at.x, innerWidth - width - 8), y: at.y + height > innerHeight - 8 ? Math.max(8, (at.above ?? at.y) - height) : at.y };
  });

  function pick(i: number) {
    const it = at.items[i];
    if (it === "-" || !("action" in it)) return;
    if (it.confirm && asking !== i) return void (asking = i);
    onclose();
    it.action();
  }
</script>

<svelte:window
  onkeydown={(e) => e.key === "Escape" && onclose()}
  onpointerdowncapture={(e) => el && !el.contains(e.target as Node) && onclose()}
  onblur={onclose}
  onresize={onclose} />

<div class="menu float" role="menu" bind:this={el} style:left="{pos.x}px" style:top="{pos.y}px">
  {#each at.items as it, i}
    {#if it === "-"}
      <div class="sep"></div>
    {:else if "swatches" in it}
      <div class="swatches" role="group" aria-label={it.label}>
        <span>{it.label}</span>
        <Swatches colors={it.swatches} current={it.current ?? ""} none={t("No colour")} onpick={(c) => (onclose(), it.pick(c || null))} oncustom={() => (onclose(), it.custom())} />
      </div>
    {:else}
      <button class="item" role="menuitem" class:danger={it.danger} class:asking={asking === i} onclick={() => pick(i)}>
        {#if checks}<span class="check">{#if it.checked}<Icon name="check" size={14} />{/if}</span>{/if}
        <span class="name">{asking === i ? it.confirm : it.label}</span>
        {#if it.hint && asking !== i}<span class="meta">{it.hint}</span>{/if}
      </button>
    {/if}
  {/each}
</div>

<style>
  .menu {
    position: fixed;
    z-index: 60;
    min-width: 200px;
    max-width: 340px;
    padding: 4px;
  }
  .sep {
    height: 1px;
    margin: 4px 8px;
    background: var(--line-2);
  }
  .check {
    flex: none;
    width: 14px;
  }
  .danger {
    color: var(--error);
  }
  .asking {
    background: var(--error-bg);
  }
  .swatches {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 6px;
    padding: 5px 8px 8px;
  }
  .swatches > span {
    width: 100%;
    color: var(--fg-3);
    font-size: var(--small);
  }
</style>
