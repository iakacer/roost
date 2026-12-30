<script lang="ts">
  // The first page of the right-hand panel, over every computer: what waits for the person, what
  // Claude works on, what is finished, what comes back later (turn.svelte.ts). A click opens the
  // conversation and leaves this list where it is.
  import { turn, daysTo, isoDay, type Entry, type Busy } from "./turn.svelte";
  import { store } from "./store.svelte";
  import { ago } from "./api";
  import { t, lang } from "./i18n.svelte";
  import Icon from "./Icon.svelte";
  import Menu, { menuAt, type MenuAt } from "./Menu.svelte";

  const SHOWN = 6;
  let all = $state(false);
  /** Finished and later start folded: only their numbers. */
  let unfolded = $state<Record<string, boolean>>(JSON.parse(localStorage.getItem("turnUnfolded") ?? "{}"));
  const fold = (k: string) => localStorage.setItem("turnUnfolded", JSON.stringify((unfolded = { ...unfolded, [k]: !unfolded[k] })));

  let menu = $state<MenuAt | null>(null);
  let picker = $state<HTMLInputElement>();
  let picking: Entry | null = null;
  function putOff(ev: MouseEvent, e: Entry) {
    const inDays = (n: number) => { const d = new Date(); d.setDate(d.getDate() + n); return d; };
    const day = (d: Date) => d.toLocaleDateString(lang(), { weekday: "short", month: "short", day: "numeric" });
    const option = (label: string, d: Date) => ({ label, hint: day(d), action: () => turn.putOff(e, isoDay(d)) });
    const monday = (8 - new Date().getDay()) % 7 || 7;
    const at = menuAt(ev, [
      option(t("Tomorrow"), inDays(1)),
      option(t("In 3 days"), inDays(3)),
      option(t("Next Monday"), inDays(monday)),
      "-",
      { label: t("Pick a day…"), action: () => {
        picking = e;
        picker!.min = isoDay(inDays(1));
        picker!.value = e.date && e.date > isoDay(Date.now()) ? e.date : isoDay(inDays(7));
        picker!.style.left = `${at.x}px`;
        picker!.style.top = `${at.y}px`;
        picker!.showPicker();
      } },
    ]);
    menu = at;
  }

  let turningOn = $state(false);
  async function turnOn() {
    turningOn = true;
    try {
      for (const h of turn.offer) await turn.setPlugin(h, true);
    } catch (e) {
      store.error = String(e);
    }
    turningOn = false;
  }

  /** The right end of a row: the day it is about, else how long it has waited. */
  function when(e: Entry): { text: string; tone: "" | "late" | "soon" } {
    if (e.date) {
      const n = daysTo(e.date);
      if (e.group === "D") return { text: n < 7 ? t("in {n} days", { n }) : new Date(e.date + "T00:00").toLocaleDateString(lang(), { month: "short", day: "numeric" }), tone: "" };
      if (n < 0) return { text: t("{n} days overdue", { n: -n }), tone: "late" };
      if (n === 0) return { text: t("Today"), tone: "soon" };
      if (n <= 7) return { text: t("{n} days left", { n }), tone: "soon" };
    }
    return { text: e.at ? ago(e.at) : "", tone: "" };
  }
  const say = (e: Entry) => e.say || (e.blocked ? t("Waiting for you") : e.title);
  const hint = (e: Entry) => [e.title, e.gone ? t("Its tab is closed") : "", e.tail && e.tail !== e.say ? `\n${e.tail}` : ""].filter(Boolean).join("\n");
</script>

{#snippet from(e: Entry | Busy)}
  <b>{e.project}</b>
  {#if e.host}
    {@const last = turn.lastSeen(e.host)}
    <span class="host" class:off={last} title={last ? t("Not connected, last seen: {when}", { when: ago(last) }) : undefined}>{e.host}{#if last}&nbsp;· {ago(last)}{/if}</span>
  {/if}
{/snippet}

{#snippet row(e: Entry)}
  {@const w = when(e)}
  <div class="it" class:on={store.open?.key === e.key} class:ticked={e.ticked}>
    <button class="go" title={hint(e)} disabled={Boolean(e.host) && !store.remoteOf(e.key)} onclick={() => turn.show(e)}>
      <span class="l">{@render from(e)}<span class="t {w.tone}">{w.text}</span></span>
      <span class="s">{say(e)}</span>
    </button>
    <span class="acts">
      <button class="act" class:on={e.ticked} title={e.ticked ? t("Undo") : t("Done with it")} aria-label={e.ticked ? t("Undo") : t("Done with it")} onclick={() => turn.tick(e)}><Icon name="check" size={14} /></button>
      {#if !e.ticked && !e.blocked}
        <button class="act" title={t("Another day")} aria-label={t("Another day")} onclick={(ev) => putOff(ev, e)}><Icon name="clock" size={14} /></button>
      {/if}
    </span>
  </div>
{/snippet}

{#snippet folded(k: string, name: string, list: Entry[])}
  {#if list.length}
    <button class="sec q" aria-expanded={Boolean(unfolded[k])} onclick={() => fold(k)}>
      {name}<span class="n">{list.length}</span><span class="chev" class:open={unfolded[k]}><Icon name="chevron" size={12} /></span>
    </button>
    {#if unfolded[k]}
      {#each list as e (e.id)}{@render row(e)}{/each}
    {/if}
  {/if}
{/snippet}

<div class="turn">
  <h2 class="sec mine">{t("Your turn")}{#if turn.count}<span class="n">{turn.count}</span>{/if}{#if turn.sorting}<span class="reading" title={t("Reading what is new…")}></span>{/if}</h2>
  {#each all ? turn.mine : turn.mine.slice(0, SHOWN) as e (e.id)}
    {@render row(e)}
  {:else}
    <div class="none"><Icon name="check" size={14} />{t("Nothing waits for you")}</div>
  {/each}
  {#if turn.mine.length > SHOWN}
    <button class="more" onclick={() => (all = !all)}>{all ? t("Show less") : t("{n} more", { n: turn.mine.length - SHOWN })}</button>
  {/if}
  {#if turn.error}
    <div class="none" title={turn.error}><Icon name="info" size={14} />{t("Claude can't sort these now; they show their own last words")}</div>
  {/if}

  {#if turn.offer.length}
    {@const on = turn.offer.map((h) => h || t("This computer")).join(", ")}
    <div class="offer">
      <span>{t("Let Claude list here itself what waits for you")}</span>
      <button class="yes" disabled={turningOn} title={t("Adds Roost's plugin to Claude Code on: {list}. Works from each conversation's next start.", { list: on })} onclick={turnOn}>{t("Turn on")}</button>
      <button class="no" title={t("Not now")} aria-label={t("Not now")} onclick={() => turn.decline()}><Icon name="close" size={12} /></button>
    </div>
  {/if}

  {#if turn.busy.length}
    <h2 class="sec work">{t("Working")}<span class="n">{turn.busy.length}</span></h2>
    {#each turn.busy as b (b.key)}
      <div class="it" class:on={store.open?.key === b.key}>
        <button class="go" title={b.title} onclick={() => turn.show(b)}>
          <span class="l">{@render from(b)}<span class="t">{b.since ? ago(b.since) : ""}</span></span>
          <span class="s">{b.title}</span>
        </button>
      </div>
    {/each}
  {/if}

  <div class="rest">
    {@render folded("finished", t("Finished, take a look"), turn.finished)}
    {@render folded("later", t("Later"), turn.later)}
  </div>
  <input class="picker" type="date" tabindex="-1" aria-hidden="true" bind:this={picker} onchange={() => picking && picker!.value > isoDay(Date.now()) && turn.putOff(picking, picker!.value)} />
</div>
{#if menu}<Menu at={menu} onclose={() => (menu = null)} />{/if}

<style>
  .turn { height: 100%; overflow-y: auto; padding: 8px; box-sizing: border-box; }
  button { border: 0; background: none; text-align: left; }
  .sec { display: flex; align-items: center; gap: 8px; width: 100%; box-sizing: border-box; margin: 0; padding: 5px 10px; font-size: 13px; font-weight: 600; }
  .n { padding: 0 7px; border-radius: 9px; font-size: 11px; font-weight: 600; background: var(--raised); }
  .mine { color: #f2b765; }
  .mine .n { background: #f2a33a2b; }
  .work { margin-top: 10px; color: #7fd6a0; }
  .work .n { background: #4cc47a2b; }
  .rest { margin-top: 10px; }
  .q { border-radius: var(--r-sm); color: var(--fg-3); font-weight: 500; }
  .q:hover { background: var(--hover); color: var(--fg-2); }
  .chev { margin-left: auto; color: var(--fg-3); transition: transform 0.15s; }
  .chev.open { transform: rotate(90deg); }
  .it { position: relative; border-radius: var(--r-sm); }
  .it + .it::before { content: ""; position: absolute; top: 0; left: 10px; right: 10px; border-top: 1px solid var(--line); opacity: 0.5; }
  .it:hover, .it:focus-within { background: var(--hover); }
  .it.on { background: var(--sel); }
  .go { display: block; width: 100%; padding: 7px 10px; border-radius: inherit; color: var(--fg); }
  .go:disabled { color: var(--fg-2); }
  .l { display: flex; align-items: center; gap: 7px; font-size: 12px; color: var(--fg-3); white-space: nowrap; }
  .l b { min-width: 0; overflow: hidden; text-overflow: ellipsis; font-weight: 500; color: var(--fg-2); }
  .host { flex: none; padding: 0 6px; border-radius: 5px; font-size: 11px; background: var(--accent-bg); color: var(--accent); }
  .host.off { background: var(--raised); color: var(--fg-3); }
  .t { flex: none; margin-left: auto; padding-left: 6px; font-variant-numeric: tabular-nums; }
  .t.late { color: #f06b6b; font-weight: 600; }
  .t.soon { color: #f2a33a; font-weight: 600; }
  .s { display: -webkit-box; -webkit-box-orient: vertical; -webkit-line-clamp: 2; line-clamp: 2; overflow: hidden; margin-top: 1px; overflow-wrap: anywhere; }
  .acts { position: absolute; right: 8px; bottom: 6px; display: flex; gap: 5px; opacity: 0; }
  .it:hover .acts, .it:focus-within .acts, .ticked .acts { opacity: 1; }
  .act { display: grid; place-items: center; width: 27px; height: 24px; padding: 0; border: 1px solid var(--line-2); border-radius: 6px; background: var(--raised); color: var(--fg-2); }
  .act:hover { color: var(--fg); border-color: var(--fg-3); }
  .act.on { background: #4cc47a; border-color: #4cc47a; color: #10130f; }
  .ticked .s { color: var(--fg-3); text-decoration: line-through; }
  .none { display: flex; align-items: center; gap: 7px; padding: 7px 10px; font-size: 12px; color: var(--fg-3); }
  .offer { display: flex; align-items: center; gap: 8px; margin: 8px 2px 0; padding: 7px 6px 7px 10px; border-radius: var(--r-sm); font-size: 12px; background: var(--raised); color: var(--fg-2); }
  .offer span { flex: 1; min-width: 0; }
  .yes { flex: none; padding: 4px 9px; border-radius: 6px; font-size: 12px; background: var(--accent-bg); color: var(--accent); }
  .yes:disabled { opacity: 0.5; }
  .no { flex: none; display: grid; place-items: center; width: 22px; height: 22px; padding: 0; border-radius: 6px; color: var(--fg-3); }
  .no:hover, .yes:hover { color: var(--fg); }
  .more { width: 100%; padding: 6px 10px; border-radius: var(--r-sm); font-size: 12px; color: var(--fg-3); }
  .more:hover { background: var(--hover); color: var(--fg-2); }
  .reading { width: 6px; height: 6px; border-radius: 50%; background: currentColor; animation: reading 1.2s ease-in-out infinite; }
  @keyframes reading { 50% { opacity: 0.2; } }
  @media (prefers-reduced-motion: reduce) { .reading { animation: none; } }
  .picker { position: fixed; width: 1px; height: 1px; padding: 0; border: 0; opacity: 0; pointer-events: none; }
</style>
