<script lang="ts">
  // The first page of the right-hand panel, over every computer: what waits for the person, what
  // Claude works on, what is finished, what comes back later (turn.svelte.ts). A click opens the
  // conversation and leaves this list where it is.
  import { turn, daysTo, isoDay, type Entry, type Busy } from "./turn.svelte";
  import { work, type Given, type Job } from "./work.svelte";
  import { todos } from "./todos.svelte";
  import { store } from "./store.svelte";
  import { prefs } from "./prefs.svelte";
  import { panel, showPanel } from "./files.svelte";
  import { ago } from "./api";
  import { t, lang } from "./i18n.svelte";
  import Icon from "./Icon.svelte";
  import HandOut from "./HandOut.svelte";
  import Menu, { menuAt, type MenuAt } from "./Menu.svelte";

  const SHOWN = 6;
  let all = $state<Record<string, boolean>>({});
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

  /** A kept one: Claude starts on it as it stands. */
  function start(e: Entry) {
    if (work.hand(e.say, todos.place(e.todo!), false, false)) todos.drop(e.todo!);
    else todos.editing = e.id; // its box says what is wrong
  }

  /** Over the conversation (a narrow window) the list makes way for what it opens. */
  function show(e: Entry | Busy) {
    turn.show(e);
    if (panel.narrow) showPanel(false);
  }

  function showJob(j: Job) {
    work.show(j);
    if (panel.narrow) showPanel(false);
  }
  function showGiven(g: Given) {
    store.show(g.id, g.cwd, g.title);
    if (panel.narrow) showPanel(false);
  }
  /** What is known about finished work that was handed out here: its check, and what it left. */
  function known(e: Entry) {
    const g = e.group === "O" ? work.given(e.key) : undefined;
    if (!g) return null;
    const said = g.stage === "ok" ? t("Checked") : g.stage === "back" ? t("Sent back once") : g.stage === "failed" ? t("Couldn't check it") : "";
    const files = g.files?.length && t("Not committed: {n}", { n: g.files.length }), commits = g.commits?.length && t("Not pushed: {n}", { n: g.commits.length });
    const text = [said, files, commits].filter(Boolean).join(" · ");
    const more = [g.say, g.tokens && t("The check used {n} tokens", { n: g.tokens.toLocaleString(lang()) }), files && `${files}\n${g.files!.slice(0, 12).join("\n")}`, commits];
    return text ? { g, text, more: more.filter(Boolean).join("\n\n"), ok: g.stage === "ok" } : null;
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
      if (n <= 7) return { text: t("{n} days left", { n }), tone: n < 2 ? "soon" : "" };
    }
    return { text: e.at ? ago(e.at) : "", tone: "" };
  }
  const say = (e: Entry) => e.say || (e.blocked ? t("Waiting for you") : e.title);
  const hint = (e: Entry) => [e.title, e.gone ? t("Its tab is closed") : "", e.tail && e.tail !== e.say ? `\n${e.tail}` : ""].filter(Boolean).join("\n");
</script>

{#snippet from(e: Pick<Entry, "project" | "host">)}
  <span class="project">{e.project}</span>
  {#if e.host}
    {@const last = turn.lastSeen(e.host)}
    <span class="tag" class:off={last} style:--tint={last ? undefined : prefs.p.tints["host:" + e.host]} title={last ? t("Not connected, last seen: {when}", { when: ago(last) }) : undefined}>{e.host}</span>
  {/if}
  <span class="fill"></span>
{/snippet}

{#snippet row(e: Entry)}
  {#if e.todo && todos.editing === e.id}
    <HandOut item={e.todo} onclose={() => todos.editing === e.id && (todos.editing = "")} />
  {:else}{@render entry(e)}{/if}
{/snippet}

{#snippet entry(e: Entry)}
  {@const w = when(e)}
  {@const k = known(e)}
  <div class="card it" class:on={store.open?.key === e.key} class:ticked={e.ticked}>
    <button class="go" title={e.todo ? e.say : [hint(e), k?.more].filter(Boolean).join("\n\n")} disabled={!e.todo && Boolean(e.host) && !store.remoteOf(e.key)} onclick={() => (e.todo ? (todos.editing = e.id) : show(e))}>
      <span class="say">{(k?.ok && k.g.say) || say(e)}</span>{#if e.blocked}<span class="dot blocked"></span>{/if}
    </button>
    {#if k}<div class="why" class:ok={k.ok}>{k.text}</div>{/if}
    <div class="from">
      {@render from(e)}
      <span class="acts">
        {#if k?.g.stage === "failed"}<button class="ib s" title={t("Try again")} aria-label={t("Try again")} onclick={() => work.checkAgain(k.g)}><Icon name="refresh" size={14} /></button>{/if}
        {#if !e.ticked && !e.blocked}
          <button class="ib s" title={t("Another day")} aria-label={t("Another day")} onclick={(ev) => putOff(ev, e)}><Icon name="clock" size={14} /></button>
        {/if}
        <button class="ib s" class:on={e.ticked} title={e.ticked ? t("Undo") : t("Done with it")} aria-label={e.ticked ? t("Undo") : t("Done with it")} onclick={() => turn.tick(e)}><Icon name="check" size={14} /></button>
      </span>
      {#if e.todo?.from}<span class="by" title={t("Claude noted it down in: {name}", { name: store.titleOf(e.todo.from) ?? "?" })}>Claude</span>{/if}
      <span class="when {w.tone}">{w.text}</span>
      {#if e.todo && !e.ticked}<button class="ib s send" title={t("Start it now")} aria-label={t("Start it now")} onclick={() => start(e)}><Icon name="send" size={14} /></button>{/if}
    </div>
  </div>
{/snippet}

<!-- Handed out, and not in the lists by itself yet: it waits for its computer, or starts, or something
     is in its way (`off`). -->
{#snippet job(j: Job, off: boolean)}
  {@const here = work.there(j.host)}
  <div class="card it">
    <button class="go" title={j.text} disabled={!work.terminal(j)} onclick={() => showJob(j)}><span class="say">{j.title}</span>{#if !off && here}<span class="dot starting"></span>{/if}</button>
    {#if j.error}<div class="why">{j.error}</div>{/if}
    <div class="from">
      {@render from(j)}
      <span class="acts" class:stay={off}>
        {#if off}<button class="ib s" title={t("Try again")} aria-label={t("Try again")} onclick={() => work.retry(j)}><Icon name="refresh" size={14} /></button>{/if}
        {#if off || !here}<button class="ib s" title={t("Remove")} aria-label={t("Remove")} onclick={() => work.drop(j)}><Icon name="close" size={14} /></button>{/if}
      </span>
      <span class="when" class:late={off}>{off ? t("Hasn't started") : here ? t("Starting") : j.host ? t("Starts when it is back") : t("Waits for Rex")}</span>
    </div>
  </div>
{/snippet}

<!-- Checked and not right, and its conversation couldn't be told by itself. -->
{#snippet wrong(g: Given)}
  <div class="card it" class:on={store.open?.key === g.id}>
    <button class="go" title={g.tell} onclick={() => showGiven(g)}><span class="say">{g.say}</span></button>
    <div class="why">{t("The check found something: {name}", { name: g.title })}</div>
    <div class="from">
      {@render from(g)}
      <span class="acts stay">
        <button class="ib s" title={t("Send it back")} aria-label={t("Send it back")} onclick={() => work.sendBackNow(g)}><Icon name="send" size={14} /></button>
        <button class="ib s" title={t("Fine as it is")} aria-label={t("Fine as it is")} onclick={() => work.accept(g)}><Icon name="check" size={14} /></button>
      </span>
    </div>
  </div>
{/snippet}

{#snippet more(k: string, n: number)}
  {#if n > SHOWN}<button class="item more" onclick={() => (all[k] = !all[k])}>{all[k] ? t("Show less") : t("Show all {n}", { n })}</button>{/if}
{/snippet}

<!-- What asks for nothing: cards without a ground of their own. -->
{#snippet folded(k: string, name: string, list: Entry[])}
  {#if list.length}
    <button class="sec" aria-expanded={Boolean(unfolded[k])} onclick={() => fold(k)}>
      <span>{name}</span><span class="n fill">{list.length}</span><span class="chev" class:open={unfolded[k]}><Icon name="chevron" size={14} /></span>
    </button>
    {#if unfolded[k] || list.some((e) => e.id === todos.editing)}
      {#each list.filter((e, i) => all[k] || i < SHOWN || e.id === todos.editing) as e (e.id)}{@render row(e)}{/each}
      {@render more(k, list.length)}
    {/if}
  {/if}
{/snippet}

<div class="phead"><h2>{t("Your turn")}{#if turn.count}<span class="n">{turn.count}</span>{/if}</h2></div>
<div class="turn scroll">
  <HandOut />
  {#each work.stopped as j (j.id)}{@render job(j, true)}{/each}
  {#each work.returned as g (g.id)}{@render wrong(g)}{/each}
  {#each turn.mine.filter((e, i) => all.mine || i < SHOWN || e.id === todos.editing) as e (e.id)}
    {@render row(e)}
  {:else}
    {#if store.ready && turn.ready && !work.stopped.length && !work.returned.length}<div class="none">{turn.sorting ? t("Reading what is new…") : t("Nothing waits for you")}</div>{/if}
  {/each}
  {@render more("mine", turn.mine.length)}
  {#if turn.error}
    <div class="none" title={turn.error}>{t("Claude can't sort these now; they show their own last words")}</div>
  {/if}

  {#if turn.offer.length}
    {@const on = turn.offer.map((h) => h || t("This computer")).join(", ")}
    <div class="offer">
      <span class="fill">{t("Let Claude list here itself what waits for you")}</span>
      <button class="btn" disabled={turningOn} title={t("Adds Roost's plugin to Claude Code on: {list}. Works from each conversation's next start.", { list: on })} onclick={turnOn}>{t("Turn on")}</button>
      <button class="ib" title={t("Not now")} aria-label={t("Not now")} onclick={() => turn.decline()}><Icon name="close" /></button>
    </div>
  {/if}

  {#if turn.busy.length || work.waiting.length || work.checking.length}
    <h2 class="sec"><span>{t("Working")}</span><span class="n">{turn.busy.length + work.waiting.length + work.checking.length}</span></h2>
    {#each work.checking as g (g.id)}
      <div class="card it" class:on={store.open?.key === g.id}>
        <button class="go" onclick={() => showGiven(g)}><span class="say">{g.title}</span><span class="dot working"></span></button>
        <div class="from">{@render from(g)}<span class="when">{t("Being checked")}</span></div>
      </div>
    {/each}
    {#each work.waiting as j (j.id)}{@render job(j, false)}{/each}
    {#each turn.busy as b (b.key)}
      <div class="card it" class:on={store.open?.key === b.key}>
        <button class="go" onclick={() => show(b)}><span class="say">{b.title}</span><span class="dot working"></span></button>
        <div class="from">{@render from(b)}<span class="when">{b.since ? ago(b.since) : ""}</span></div>
      </div>
    {/each}
  {/if}

  {@render folded("finished", t("Finished, take a look"), turn.finished)}
  {@render folded("later", t("Later"), turn.later)}
  <input class="picker" type="date" tabindex="-1" aria-hidden="true" bind:this={picker} onchange={() => picking && picker!.value > isoDay(Date.now()) && turn.putOff(picking, picker!.value)} />
</div>
{#if menu}<Menu at={menu} onclose={() => (menu = null)} />{/if}

<style>
  .phead {
    padding: 0 12px;
  }
  .phead .n {
    margin-left: 8px;
  }
  .turn {
    flex: 1;
    padding: 12px 0 16px;
  }
  .sec {
    margin-top: 24px;
  }
  /* One matter, one card: what Claude says, then which project it is about, on which computer, since when. All of it is
     the button (.go::after). What else can be done comes up before the time. */
  .it {
    position: relative;
    padding: 10px 12px 8px;
  }
  .it + .it {
    margin-top: 8px;
  }
  .sec ~ .it {
    background: none;
  }
  .turn .it:is(:hover, :focus-within) {
    background: color-mix(in srgb, var(--panel), var(--fg) 4%);
  }
  .turn .it.on {
    background: var(--raised);
    box-shadow: inset 0 0 0 1px var(--line-2);
  }
  .go {
    display: flex;
    gap: 8px;
    width: 100%;
    padding: 0;
    border: 0;
    outline: none;
    background: none;
    text-align: left;
  }
  .go::after {
    content: "";
    position: absolute;
    inset: 0;
    border-radius: var(--radius);
  }
  .go:focus-visible::after {
    outline: 2px solid var(--accent);
    outline-offset: -2px;
  }
  /* What asks for nothing is quieter. */
  .go:disabled,
  .sec ~ .it .go {
    opacity: 1;
    color: var(--fg-2);
  }
  .it:hover .go:enabled {
    color: var(--fg);
  }
  .say {
    flex: 1;
    min-width: 0;
    display: -webkit-box;
    -webkit-box-orient: vertical;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    overflow: hidden;
    overflow-wrap: anywhere;
  }
  .go > .dot {
    margin-top: 5px;
  }
  .from {
    display: flex;
    align-items: center;
    gap: 8px;
    height: 20px;
    margin-top: 4px;
    color: var(--fg-3);
    font-size: var(--small);
  }
  .project {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .when {
    flex: none;
    font-variant-numeric: tabular-nums;
  }
  .when.soon {
    color: var(--blocked);
  }
  .when.late {
    color: var(--error);
  }
  .by,
  .tag.off {
    position: relative; /* over the button, for its tooltip */
    z-index: 1;
  }
  .tag.off {
    background: var(--raised);
    color: var(--fg-3);
  }
  .acts {
    position: relative;
    z-index: 1;
    display: none;
    gap: 4px;
  }
  .it:hover .acts,
  .it:focus-within .acts,
  .ticked .acts,
  .acts.stay {
    display: flex;
  }
  .why {
    margin-top: 4px;
    color: var(--fg-3);
    font-size: var(--small);
    overflow-wrap: anywhere;
  }
  .why.ok {
    color: var(--done);
  }
  .send {
    position: relative;
    z-index: 1;
    margin-right: -4px;
  }
  .ticked .say {
    color: var(--fg-3);
    text-decoration: line-through;
  }
  .none {
    padding: 4px 12px;
    color: var(--fg-3);
  }
  .more {
    margin-top: 4px;
    padding: 0 12px;
    font-size: var(--small);
  }
  .more:not(:hover) {
    color: var(--fg-3);
  }
  .offer {
    display: flex;
    align-items: center;
    gap: 4px;
    margin-top: 16px;
    padding: 0 0 0 12px;
    color: var(--fg-3);
    font-size: var(--small);
  }
  .picker {
    position: fixed;
    width: 1px;
    height: 1px;
    padding: 0;
    border: 0;
    opacity: 0;
    pointer-events: none;
  }
</style>
