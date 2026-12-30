<script lang="ts">
  // The box on top of "Your turn": what to do, in which project; Claude starts on it by itself
  // (work.svelte.ts). The shield is for this one piece of work: off again after it.
  import { work, placeKey, LONGEST } from "./work.svelte";
  import { store } from "./store.svelte";
  import { prefs } from "./prefs.svelte";
  import { t } from "./i18n.svelte";
  import Icon from "./Icon.svelte";

  let bypass = $state(false);
  /** Every choice leads back to the box, so Enter hands it out. */
  let box = $state<HTMLTextAreaElement>();
  const long = $derived(work.draft.trim().length > LONGEST);
  function hand() {
    if (!work.draft.trim() || long) return;
    work.hand(bypass);
    bypass = false;
  }
  function onKey(e: KeyboardEvent) {
    if (e.key === "Enter" && !e.shiftKey && !e.isComposing) {
      e.preventDefault();
      hand();
    }
  }
</script>

{#if work.place}
  <div class="card hand">
    <textarea bind:this={box} bind:value={work.draft} rows="1" placeholder={t("Hand out work")} aria-label={t("Hand out work")}
      title={t("Claude starts on it in a new conversation (Enter to send, Shift+Enter for a new line)")} onkeydown={onKey}></textarea>
    <div class="bar">
      <span class="pick"><select title={work.place.cwd} aria-label={t("Project")} value={placeKey(work.place)} onchange={(e) => (work.setPlace(e.currentTarget.value), box?.focus())}>
        <button><selectedcontent></selectedcontent></button>
        {#each work.places as g (g.host)}
          {#if store.hosts.length}
            <optgroup label={g.host || t("This computer")}>
              {#each g.list as p (placeKey(p))}<option value={placeKey(p)}>{p.project}</option>{/each}
            </optgroup>
          {:else}
            {#each g.list as p (placeKey(p))}<option value={placeKey(p)}>{p.project}</option>{/each}
          {/if}
        {/each}
      </select><Icon name="chevron" size={14} /></span>
      {#if work.place.host}<span class="tag" class:off={!work.there(work.place.host)} style:--tint={work.there(work.place.host) ? prefs.p.tints["host:" + work.place.host] : undefined}>{work.place.host}</span>{/if}
      <span class="fill"></span>
      <button class="ib" class:warn={bypass} aria-pressed={bypass} aria-label={t("Bypass permission checks")}
        title={bypass ? t("Permission checks bypassed: Claude acts without asking") : t("Bypass permission checks")} onclick={() => ((bypass = !bypass), box?.focus())}><Icon name={bypass ? "unshield" : "shield"} /></button>
      <button class="btn primary" disabled={!work.draft.trim() || long} title={long ? t("Too long") : undefined} onclick={hand}>{t("Send")}</button>
    </div>
  </div>
{/if}

<style>
  .hand {
    margin-bottom: 16px;
  }
  .hand:focus-within {
    box-shadow: inset 0 0 0 1px var(--line-2);
  }
  textarea {
    display: block;
    box-sizing: border-box;
    width: 100%;
    max-height: 200px;
    padding: 6px 8px;
    border: 0;
    outline: none;
    resize: none;
    field-sizing: content;
    scrollbar-width: thin;
    scrollbar-color: var(--line-2) transparent;
    background: none;
    line-height: 20px;
  }
  textarea::placeholder {
    color: var(--fg-3);
  }
  .bar {
    display: flex;
    align-items: center;
    gap: 4px;
  }
  .pick {
    flex: 0 1 auto;
    min-width: 0;
  }
  select {
    min-width: 0;
  }
  select::picker(select) {
    position-area: block-end span-inline-end;
  }
  selectedcontent {
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .tag.off {
    background: var(--raised);
    color: var(--fg-3);
  }
  .ib.warn {
    color: var(--blocked);
  }
</style>
