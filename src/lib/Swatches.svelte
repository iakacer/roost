<script lang="ts">
  // A row of colours to pick from: none first ("": a struck-through circle, or what `none` is in),
  // then these, then any other.
  import Icon from "./Icon.svelte";
  import { t } from "./i18n.svelte";

  let { colors, current, none, plain, onpick, oncustom }: { colors: readonly string[]; current: string; none: string; plain?: string; onpick: (c: string) => void; oncustom?: () => void } = $props();
  const same = (a: string, b: string) => a.toLowerCase() === b.toLowerCase();
  let own = $derived(Boolean(current) && !colors.some((c) => same(c, current)));
</script>

<button class:on={!current} class:none={!plain} style:--c={plain} title={none} aria-label={none} onclick={() => onpick("")}></button>
{#each colors as c}
  <button class:on={same(c, current)} style:--c={c} title={c} aria-label={c} onclick={() => onpick(c)}></button>
{/each}
{#if oncustom}
  <button class="other" class:on={own} style:--c={own ? current : undefined} title={t("Other colour…")} aria-label={t("Other colour…")} onclick={oncustom}><Icon name="plus" size={14} /></button>
{/if}

<style>
  button {
    flex: none;
    display: grid;
    place-items: center;
    width: 20px;
    height: 20px;
    padding: 0;
    border: 0;
    border-radius: 50%;
    background: var(--c, transparent);
    color: var(--fg-2);
  }
  button.on {
    outline: 2px solid var(--fg);
    outline-offset: 2px;
  }
  .none {
    background: linear-gradient(135deg, transparent 46%, var(--fg-3) 46% 54%, transparent 54%);
    box-shadow: inset 0 0 0 1.5px var(--fg-3);
  }
  .other {
    box-shadow: inset 0 0 0 1px var(--fg-3);
  }
</style>
