<script module lang="ts">
  /** One line of a menu, or "-" for a divider. `confirm`: the click first asks with this text,
   *  a second click does it. */
  export type MenuItem =
    | { label: string; icon?: string; hint?: string; danger?: boolean; confirm?: string; action: () => void }
    | "-";
  export type MenuAt = { x: number; y: number; items: MenuItem[] };

  /** Where to open a menu: at the pointer (right-click), or under the element clicked. */
  export function menuAt(e: MouseEvent, items: MenuItem[]): MenuAt {
    e.preventDefault();
    e.stopPropagation();
    if (e.type === "contextmenu") return { x: e.clientX, y: e.clientY, items };
    const r = (e.currentTarget as HTMLElement).getBoundingClientRect();
    return { x: r.left, y: r.bottom + 4, items };
  }
</script>

<script lang="ts">
  import Icon from "./Icon.svelte";

  let { at, onclose }: { at: MenuAt; onclose: () => void } = $props();
  let el = $state<HTMLDivElement>();
  let pos = $state({ x: 0, y: 0 });
  let asking = $state(-1);

  // Keep it inside the window.
  $effect(() => {
    if (!el) return;
    const { width, height } = el.getBoundingClientRect();
    pos = { x: Math.min(at.x, innerWidth - width - 8), y: at.y + height > innerHeight - 8 ? Math.max(8, at.y - height) : at.y };
  });

  function pick(i: number) {
    const it = at.items[i];
    if (it === "-") return;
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

<div class="menu" role="menu" bind:this={el} style:left="{pos.x}px" style:top="{pos.y}px">
  {#each at.items as it, i}
    {#if it === "-"}
      <div class="sep"></div>
    {:else}
      <button role="menuitem" class:danger={it.danger} class:asking={asking === i} onclick={() => pick(i)}>
        <span class="ic">{#if it.icon}<Icon name={it.icon as any} size={14} />{/if}</span>
        <span class="label">{asking === i ? it.confirm : it.label}</span>
        {#if it.hint}<span class="hint">{it.hint}</span>{/if}
      </button>
    {/if}
  {/each}
</div>

<style>
  .menu {
    position: fixed;
    z-index: 50;
    min-width: 200px;
    max-width: 320px;
    padding: 4px;
    background: var(--panel);
    border: 1px solid var(--line-2);
    border-radius: var(--radius);
    box-shadow: 0 12px 32px #0009;
    animation: pop 0.08s ease-out;
  }
  @keyframes pop {
    from {
      opacity: 0;
      transform: translateY(-3px);
    }
  }
  button {
    display: flex;
    align-items: center;
    gap: 8px;
    width: 100%;
    padding: 6px 8px;
    border: 0;
    border-radius: var(--r-sm);
    background: none;
    color: var(--fg);
    text-align: left;
  }
  button:hover {
    background: var(--sel);
  }
  .ic {
    width: 14px;
    flex: none;
    color: var(--fg-2);
  }
  .label {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .hint {
    color: var(--fg-3);
    font-size: 12px;
  }
  .danger,
  .danger .ic {
    color: var(--error);
  }
  .asking {
    background: var(--error-bg);
  }
  .sep {
    height: 1px;
    margin: 4px 6px;
    background: var(--line);
  }
</style>
