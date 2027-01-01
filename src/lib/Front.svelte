<script module lang="ts">
  /** The one before was dealt with from here: the next one takes over the keys. */
  let keys = false;
</script>

<script lang="ts">
  // The matter on top of "Your turn", to be answered right there: one of Claude's answers, or the
  // person's own words (turn.answer). Made anew for each matter.
  import { onMount, type Snippet } from "svelte";
  import { turn, type Entry } from "./turn.svelte";
  import { todos } from "./todos.svelte";
  import { t } from "./i18n.svelte";
  import Icon from "./Icon.svelte";

  let { e, head, hint, onopen, onstart, onputoff }: {
    e: Entry; head: Snippet<[Entry]>; hint: string; onopen: () => void; onstart: () => void; onputoff: (ev: MouseEvent) => void;
  } = $props();

  let card = $state<HTMLElement>();
  let leaving = $state(false);
  const born = performance.now();
  onMount(() => {
    if (keys) card?.focus({ preventScroll: true });
    keys = false;
  });

  /** Claude stopped for a permission: that is answered in the conversation itself. */
  const asks = $derived(!e.blocked && !e.todo);
  function go(what: () => void) {
    // The second half of a double click was meant for the card before.
    if (leaving || performance.now() - born < 350) return;
    leaving = true;
    keys = Boolean(card?.contains(document.activeElement));
    setTimeout(what, matchMedia("(prefers-reduced-motion: reduce)").matches ? 0 : 160);
  }
  const answer = (text: string) => void (text.trim() && go(() => turn.answer(e, text)));
  function onKey(ev: KeyboardEvent) {
    if (ev.target instanceof HTMLTextAreaElement || ev.ctrlKey || ev.altKey || ev.metaKey || ev.isComposing) return;
    const a = asks && e.pick?.[Number(ev.key) - 1];
    if (!a) return;
    ev.preventDefault();
    answer(a);
  }
</script>

<!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
<section class="card front" class:leaving tabindex="-1" aria-label={e.say} bind:this={card} onkeydown={onKey}>
  {@render head(e)}
  <button class="say" title={hint} onclick={e.todo ? () => (todos.editing = e.id) : onopen}>{e.say || e.title}</button>
  {#if asks}
    {#if e.pick?.length}
      <div class="picks">
        {#each e.pick as a, i (i)}
          <button class="pick-one" class:first={!i} onclick={() => answer(a)}><span>{a}</span><kbd>{i + 1}</kbd></button>
        {/each}
      </div>
    {/if}
    <div class="own field">
      <textarea rows="1" placeholder={t("Your own answer")} aria-label={t("Your own answer")} bind:value={() => turn.drafts[e.id] ?? "", (v) => (turn.drafts[e.id] = v)}
        onkeydown={(ev) => {
          if (ev.key !== "Enter" || ev.shiftKey || ev.isComposing) return;
          ev.preventDefault();
          answer(ev.currentTarget.value);
        }}></textarea>
      {#if turn.drafts[e.id]?.trim()}<button class="ib s" title={t("Send")} aria-label={t("Send")} onclick={() => answer(turn.drafts[e.id])}><Icon name="send" size={14} /></button>{/if}
    </div>
  {:else}
    <div class="picks">
      {#if e.todo}<button class="pick-one first" onclick={() => go(onstart)}>{t("Start it now")}</button>{:else}<button class="pick-one first" onclick={onopen}>{t("Open the conversation")}</button>{/if}
    </div>
  {/if}
  <div class="foot">
    {#if !e.blocked}<button class="btn ghost" onclick={onputoff}>{t("Another day")}</button>{/if}
    {#if asks}<button class="btn ghost" disabled={Boolean(e.host) && e.gone} onclick={onopen}>{t("Open the conversation")}</button>{/if}
    <span class="fill"></span>
    <button class="ib" title={t("Done with it")} aria-label={t("Done with it")} onclick={() => go(() => turn.tick(e))}><Icon name="check" /></button>
  </div>
</section>

<style>
  .front {
    padding: 12px 12px 8px;
    outline: none;
    background: var(--raised);
    box-shadow: inset 0 0 0 1px var(--line-2);
  }
  .front:focus-visible {
    box-shadow: inset 0 0 0 1px var(--fg-3);
  }
  .say {
    display: block;
    width: 100%;
    margin: 8px 0 12px;
    padding: 0;
    border: 0;
    background: none;
    font-size: var(--title);
    font-weight: 600;
    line-height: 23px;
    text-align: left;
    text-wrap: pretty;
    overflow-wrap: anywhere;
    display: -webkit-box;
    -webkit-box-orient: vertical;
    -webkit-line-clamp: 8;
    line-clamp: 8;
    overflow: hidden;
  }
  .picks {
    display: grid;
    gap: 8px;
  }
  .pick-one {
    display: flex;
    align-items: center;
    gap: 8px;
    min-height: 36px;
    padding: 8px 12px;
    border: 0;
    border-radius: var(--r-sm);
    background: color-mix(in srgb, var(--raised), var(--fg) 8%);
    text-align: left;
  }
  .pick-one span {
    flex: 1;
    overflow-wrap: anywhere;
  }
  .pick-one:hover {
    background: color-mix(in srgb, var(--raised), var(--fg) 15%);
  }
  .pick-one.first {
    background: var(--accent);
    color: var(--on-accent);
    font-weight: 600;
  }
  .pick-one.first:hover {
    background: color-mix(in srgb, var(--accent), var(--bg) 14%);
  }
  /* The keys work once the card has them. */
  kbd {
    visibility: hidden;
    font: inherit;
    font-weight: 400;
    font-size: var(--small);
    opacity: 0.6;
  }
  .front:focus-within:not(:has(textarea:focus)) kbd {
    visibility: visible;
  }
  .own {
    display: flex;
    align-items: center;
    gap: 4px;
    height: auto;
    min-height: 36px;
    margin-top: 8px;
    padding: 0 8px 0 11px;
    border-color: var(--line-2);
    background: none;
  }
  .own textarea {
    flex: 1;
    min-width: 0;
    max-height: 200px;
    padding: 8px 0;
    border: 0;
    outline: none;
    resize: none;
    field-sizing: content;
    background: none;
    line-height: 18px;
  }
  .own textarea::placeholder {
    color: var(--fg-3);
  }
  .foot {
    display: flex;
    align-items: center;
    margin: 8px -4px 0;
  }
  .foot .btn {
    padding: 0 8px;
  }
  @media (prefers-reduced-motion: no-preference) {
    .front {
      animation: come 0.22s cubic-bezier(0.1, 0.7, 0.2, 1);
      transition: transform 0.16s ease-in, opacity 0.16s;
    }
    .front.leaving {
      transform: translateY(24px) scale(0.98);
      opacity: 0;
    }
    @keyframes come {
      from {
        transform: translateY(12px);
        opacity: 0;
      }
    }
  }
</style>
