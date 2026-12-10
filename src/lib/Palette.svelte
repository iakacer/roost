<script module lang="ts">
  /** One thing to find: a conversation, an action, a setting. `group` heads it (and is searched). */
  export type PaletteItem = { group: string; label: string; hint?: string; dot?: string; run: () => void };
</script>

<script lang="ts">
  // Search everything (Ctrl+K): conversations, terminals, actions, settings, themes. Every word
  // typed must appear; a match at the start of the name ranks first. +page.svelte gives the items.
  import { t } from "./i18n.svelte";

  let { open = $bindable(), items }: { open: boolean; items: () => PaletteItem[] } = $props();
  let dialog: HTMLDialogElement;
  let input = $state<HTMLInputElement>();
  let list = $state<HTMLDivElement>();
  let query = $state("");
  let sel = $state(0);
  let all = $state<PaletteItem[]>([]);

  $effect(() => {
    if (open && !dialog.open) {
      all = items();
      query = "";
      sel = 0;
      dialog.showModal();
      input?.focus();
    } else if (!open && dialog.open) dialog.close();
  });

  function score(it: PaletteItem, words: string[]) {
    const label = it.label.toLowerCase(), rest = `${it.hint ?? ""} ${it.group}`.toLowerCase();
    let s = 0;
    for (const w of words) {
      const i = label.indexOf(w);
      if (i === 0) s += 100;
      else if (i > 0) s += /[\s\-_/·:(]/.test(label[i - 1]) ? 50 : 20;
      else if (rest.includes(w)) s += 5;
      else return -1;
    }
    return s;
  }
  let shown = $derived.by(() => {
    const words = query.trim().toLowerCase().split(/\s+/).filter(Boolean);
    if (!words.length) return all.slice(0, 60);
    return all
      .map((it, i) => ({ it, i, s: score(it, words) }))
      .filter((x) => x.s >= 0)
      .sort((a, b) => b.s - a.s || a.i - b.i)
      .slice(0, 60)
      .map((x) => x.it);
  });
  $effect(() => {
    void query;
    sel = 0;
  });
  $effect(() => {
    list?.querySelector(`[data-i="${sel}"]`)?.scrollIntoView({ block: "nearest" });
  });

  function run(it: PaletteItem | undefined) {
    if (!it) return;
    open = false;
    it.run();
  }
  function onKey(e: KeyboardEvent) {
    const n = shown.length;
    if (e.key === "ArrowDown") (sel = n ? (sel + 1) % n : 0), e.preventDefault();
    else if (e.key === "ArrowUp") (sel = n ? (sel - 1 + n) % n : 0), e.preventDefault();
    else if (e.key === "Enter") run(shown[sel]), e.preventDefault();
  }
  /** A heading above the first item of each group (when nothing is typed, the groups stay together). */
  const head = (i: number) => !query.trim() && (i === 0 || shown[i - 1].group !== shown[i].group);
</script>

<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_noninteractive_element_interactions -->
<dialog class="palette" bind:this={dialog} onclose={() => (open = false)} onclick={(e) => e.target === dialog && (open = false)}>
  <input class="q" bind:this={input} bind:value={query} onkeydown={onKey} spellcheck="false"
    placeholder={t("Search conversations, actions and settings")} aria-label={t("Search conversations, actions and settings")} />
  <div class="list" bind:this={list} role="listbox">
    {#each shown as it, i}
      {#if head(i)}<div class="group">{it.group}</div>{/if}
      <button class="item" class:on={i === sel} data-i={i} role="option" aria-selected={i === sel} onmousemove={() => (sel = i)} onclick={() => run(it)}>
        {#if it.dot}<span class="dot {it.dot}"></span>{:else}<span class="gap"></span>{/if}
        <span class="label">{it.label}</span>
        <span class="hint">{query.trim() ? [it.hint, it.group].filter(Boolean).join(" · ") : (it.hint ?? "")}</span>
      </button>
    {:else}
      <div class="none">{t("Nothing found")}</div>
    {/each}
  </div>
  <div class="foot">
    <span><kbd>↑</kbd><kbd>↓</kbd> {t("choose")}</span><span><kbd>Enter</kbd> {t("open")}</span><span><kbd>Esc</kbd> {t("close")}</span>
    <span class="grow"></span><span>{t("In a terminal: Ctrl+Shift+K")}</span>
  </div>
</dialog>

<style>
  .palette {
    width: 600px;
    max-width: calc(100vw - 48px);
    max-height: min(520px, calc(100vh - 120px));
    margin: 72px auto auto;
    padding: 0;
    display: none;
    flex-direction: column;
    background: var(--panel);
    color: var(--fg);
    border: 1px solid var(--line-2);
    border-radius: 12px;
    box-shadow: 0 24px 64px #000a;
  }
  .palette[open] {
    display: flex;
  }
  .palette::backdrop {
    background: #0006;
  }
  .q {
    flex: none;
    margin: 0;
    padding: 14px 16px;
    border: 0;
    border-bottom: 1px solid var(--line);
    outline: none;
    background: none;
    font-size: 15px;
  }
  .q::placeholder {
    color: var(--fg-3);
  }
  .list {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    padding: 6px;
  }
  .group {
    padding: 8px 10px 4px;
    color: var(--fg-3);
    font-size: 11px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .item {
    display: flex;
    align-items: center;
    gap: 10px;
    width: 100%;
    padding: 7px 10px;
    border: 0;
    border-radius: var(--r-sm);
    background: none;
    text-align: left;
  }
  .item.on {
    background: var(--sel);
  }
  .gap {
    width: 8px;
    flex: none;
  }
  .label {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .hint {
    flex: none;
    max-width: 45%;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    color: var(--fg-3);
    font-size: 12px;
  }
  .none {
    padding: 14px 10px;
    color: var(--fg-3);
  }
  .foot {
    flex: none;
    display: flex;
    gap: 14px;
    padding: 8px 14px;
    border-top: 1px solid var(--line);
    color: var(--fg-3);
    font-size: 11.5px;
  }
  .foot .grow {
    flex: 1;
  }
  kbd {
    margin-right: 2px;
  }
</style>
