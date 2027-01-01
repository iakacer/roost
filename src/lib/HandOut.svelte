<script lang="ts">
  // The box at the foot of "Your turn": what to do, in which project; Claude starts on it by itself
  // (work.svelte.ts), or it is kept for later (todos.svelte.ts). The shield and the check are for
  // this one piece of work: off again after it. With an `item` it is one of those kept: changed
  // here, handed out from here.
  import { onDestroy } from "svelte";
  import { work, placeKey, LONGEST, type Place } from "./work.svelte";
  import { todos, type Item } from "./todos.svelte";
  import { store } from "./store.svelte";
  import { prefs } from "./prefs.svelte";
  import { t } from "./i18n.svelte";
  import Icon from "./Icon.svelte";

  let { item, onclose }: { item?: Item; onclose?: () => void } = $props();
  // svelte-ignore state_referenced_locally: it is made anew for each one
  let own = $state(item && { text: item.text, place: todos.place(item) });
  const text = $derived(own ? own.text : work.draft);
  const place = $derived(own ? own.place : work.place);

  let bypass = $state(false);
  let check = $state(false);
  /** Every choice leads back to the box, so Enter hands it out. */
  let box = $state<HTMLTextAreaElement>();
  let card = $state<HTMLElement>();
  const long = $derived(text.trim().length > LONGEST);
  const ready = $derived(Boolean(text.trim()) && !long);
  /** A place that isn't in the lists now (Claude noted it down in another folder) stands first. */
  const known = $derived(work.places.flatMap((g) => g.list).some((p) => placeKey(p) === placeKey(place!)));

  function setPlace(key: string) {
    if (!own) work.setPlace(key);
    else own.place = work.places.flatMap((g) => g.list).find((p) => placeKey(p) === key) ?? own.place;
    box?.focus();
  }
  function hand() {
    if (!ready || !place) return;
    work.hand(text, place, bypass, check);
    bypass = check = false;
    if (!item) return void (work.draft = "");
    own = undefined;
    todos.drop(item);
    onclose?.();
  }
  function later() {
    if (!ready || !place) return;
    todos.add(text, place);
    work.draft = "";
    box?.focus();
  }
  /** What was changed in a kept one. */
  function keep() {
    if (!item || !own || !own.text.trim()) return;
    const p: Place = own.place, was = todos.place(item);
    if (own.text.trim() !== item.text || placeKey(p) !== placeKey(was)) todos.change(item, { text: own.text.trim(), cwd: p.cwd, host: p.host ?? null, project: p.project });
  }
  onDestroy(keep);
  $effect(() => {
    if (!item || !box) return;
    box.focus();
    box.setSelectionRange(box.value.length, box.value.length);
    card?.scrollIntoView({ block: "nearest" });
  });
  function onKey(e: KeyboardEvent) {
    if (e.key === "Enter" && !e.shiftKey && !e.isComposing) {
      e.preventDefault();
      hand();
    } else if (e.key === "Escape" && item && !e.isComposing) {
      e.stopPropagation();
      onclose?.();
    }
  }
</script>

<!-- A click elsewhere is done with it; the one that opened it was on something that is gone now. -->
<svelte:window onclick={(e) => item && (e.target as Node).isConnected && !card?.contains(e.target as Node) && onclose?.()} onbeforeunload={keep} />

{#if place}
  <div class="card hand" class:kept={item} class:used={item || text} bind:this={card}>
    <textarea bind:this={box} bind:value={() => text, (v) => (own ? (own.text = v) : (work.draft = v))} rows="1" placeholder={t("Hand out work")} aria-label={t("Hand out work")}
      title={t("Claude starts on it in a new conversation (Enter to send, Shift+Enter for a new line)")} onkeydown={onKey}></textarea>
    <div class="bar">
      <span class="pick"><select title={place.cwd} aria-label={t("Project")} value={placeKey(place)} onchange={(e) => setPlace(e.currentTarget.value)}>
        <button><selectedcontent></selectedcontent></button>
        {#if !known}<option value={placeKey(place)}>{place.project}</option>{/if}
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
      {#if place.host}<span class="tag" class:off={!work.there(place.host)} style:--tint={work.there(place.host) ? prefs.p.tints["host:" + place.host] : undefined}>{place.host}</span>{/if}
      <span class="fill"></span>
      {#if !place.host}
        <button class="ib" class:on={check} aria-pressed={check} aria-label={t("Check it when it is finished")}
          title={t("When it is finished, a second Claude compares it with what you asked for (from about 12,000 tokens). Not right: it goes back by itself, once.")} onclick={() => ((check = !check), box?.focus())}><Icon name="verify" /></button>
      {/if}
      <button class="ib" class:warn={bypass} aria-pressed={bypass} aria-label={t("Bypass permission checks")}
        title={bypass ? t("Permission checks bypassed: Claude acts without asking") : t("Bypass permission checks")} onclick={() => ((bypass = !bypass), box?.focus())}><Icon name={bypass ? "unshield" : "shield"} /></button>
      {#if !item}
        <button class="ib" disabled={!ready} aria-label={t("Keep it for later")} title={t("Keep it for later")} onclick={later}><Icon name="clock" /></button>
      {/if}
      <button class="btn primary" disabled={!ready} title={long ? t("Too long") : undefined} onclick={hand}>{t("Send")}</button>
    </div>
  </div>
{/if}

<style>
  /* One line until it is used. */
  .hand:not(.used, :focus-within) .bar {
    display: none;
  }
  :global(.it) + .hand.kept,
  .hand.kept + :global(.it) {
    margin-top: 8px;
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
