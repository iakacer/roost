<script module lang="ts">
  /** One thing to find: a conversation, an action, a setting. `group` heads it (and is searched);
   *  `checked`: what is chosen now. */
  export type PaletteItem = { group: string; label: string; hint?: string; dot?: string; checked?: boolean; run: () => void };
</script>

<script lang="ts">
  // Search everything (Ctrl+K): conversations, terminals, actions, settings, themes. Every word
  // typed must appear; a match at the start of the name ranks first. +page.svelte gives the items.
  import Icon from "./Icon.svelte";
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
<dialog class="palette float" bind:this={dialog} onclose={() => (open = false)} onclick={(e) => e.target === dialog && (open = false)}>
  <input bind:this={input} bind:value={query} onkeydown={onKey} spellcheck="false"
    placeholder={t("Search conversations, actions and settings")} aria-label={t("Search conversations, actions and settings")} />
  <div class="list scroll" bind:this={list} role="listbox">
    {#each shown as it, i}
      {#if head(i)}<div class="group">{it.group}</div>{/if}
      <button class="item" class:on={i === sel} data-i={i} role="option" aria-selected={i === sel} onmousemove={() => (sel = i)} onclick={() => run(it)}>
        <span class="name">{it.label}</span>
        <span class="meta">{it.hint || (query.trim() ? it.group : "")}</span>
        {#if it.checked}<Icon name="check" size={14} />{/if}
        {#if it.dot}<span class="dot {it.dot}"></span>{/if}
      </button>
    {:else}
      <div class="group">{t("Nothing found")}</div>
    {/each}
  </div>
</dialog>

<style>
  .palette {
    width: 600px;
    max-width: calc(100vw - 32px);
    max-height: min(520px, calc(100vh - 96px));
    margin: 48px auto auto;
    padding: 0;
    overflow: hidden;
    outline: none;
    flex-direction: column;
  }
  .palette[open] {
    display: flex;
  }
  .palette::backdrop {
    background: #0006;
  }
  input {
    flex: none;
    height: 48px;
    padding: 0 16px;
    border: 0;
    outline: none;
    background: none;
    font-size: var(--title);
  }
  input::placeholder {
    color: var(--fg-3);
  }
  .list {
    flex: 1;
    min-height: 0;
    padding: 0 0 8px 8px;
  }
  .group {
    padding: 5px 8px;
    color: var(--fg-3);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .item ~ .group {
    margin-top: 8px;
  }
  .meta {
    max-width: 45%;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  /* Asleep is how most of them are: only what goes on has a light. */
  .dot:is(.asleep, .idle) {
    visibility: hidden;
  }
</style>
