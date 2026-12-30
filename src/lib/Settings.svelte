<script module lang="ts">
  export type SettingsTab = "general" | "notify" | "look" | "rex" | "mods" | "about" | "running" | "inrex" | "usage";
</script>

<script lang="ts">
  // Settings, in tabs: General (language, sleep, how conversations open), Appearance (prefs.svelte.ts)
  // and Rex; then two lists the status bar opens: what runs, and what Rex holds.
  import { getVersion } from "@tauri-apps/api/app";
  import { openUrl } from "@tauri-apps/plugin-opener";
  import { rexActionInstalled, rexInstallAction, rexStart, rexUse } from "./api";
  import { store } from "./store.svelte";
  import { prefs, THEMES, HUES, ZOOMS, RADII, DENSITY, TERM_FONTS, WS_ICONS, type Theme } from "./prefs.svelte";
  import Icon from "./Icon.svelte";
  import Swatches from "./Swatches.svelte";
  import ConvList, { type Conv, type ConvGroup } from "./ConvList.svelte";
  import Menu, { menuAt, type MenuAt, type MenuItem } from "./Menu.svelte";
  import { t, LANGS, lang } from "./i18n.svelte";
  import { update, checkUpdate, available, RELEASES, canInstall } from "./update.svelte";
  import { chime } from "./sound";
  import { mods } from "./mods.svelte";
  import { turn } from "./turn.svelte";
  import { usage, GROUPS, COLORS, sum, cpuSum, bytes, pct } from "./usage.svelte";
  import UsageChart from "./UsageChart.svelte";

  const REPO = "https://github.com/iakacer/roost";

  let {
    open = $bindable(),
    tab = $bindable("general"),
    lists,
    itemsFor,
    onopen,
  }: {
    open: boolean;
    tab: SettingsTab;
    lists: (kind: "running" | "rex") => ConvGroup[];
    itemsFor: (c: Conv) => MenuItem[];
    onopen: (c: Conv) => void;
  } = $props();
  // A conversation's menu, inside the dialog (outside it, the modal dialog would cover it).
  let menu = $state<MenuAt | null>(null);
  let dialog: HTMLDialogElement;
  $effect(() => {
    // The dialog itself takes the focus, so the first tab doesn't show a focus ring on a click.
    if (open && !dialog.open) dialog.showModal(), dialog.focus();
    else if (!open && dialog.open) dialog.close();
  });

  const TABS: [SettingsTab, string][] = [["general", "General"], ["notify", "Notifications"], ["look", "Appearance"], ["rex", "Rex"], ["mods", "Mods"], ["about", "About Roost"]];
  const MODS_DOC = "https://github.com/iakacer/roost/blob/main/docs/mods.md";
  /** What a mod adds, in a few words. */
  const adds = (m: (typeof mods.list)[number]) =>
    [
      m.themes.length && t("Themes: {n}", { n: m.themes.length }),
      (m.sounds.done || m.sounds.input) && t("Sounds"),
      m.commands.length && t("Commands: {n}", { n: m.commands.length }),
      m.panels.length && t("Panels: {n}", { n: m.panels.length }),
      m.hooks.length && t("Hooks: {n}", { n: m.hooks.length }),
    ].filter(Boolean).join(", ");
  const LISTS: [SettingsTab, string][] = [["running", "Running"], ["inrex", "Conversations in Rex"], ["usage", "Resources"]];
  /** The chart's time range, in ms. */
  let range = $state(30 * 60000);

  let version = $state("");
  getVersion().then((v) => (version = v));
  let actionInstalled = $state(true);
  $effect(() => {
    if (open && store.rex?.found) rexActionInstalled().then((v) => (actionInstalled = v));
  });

  let rexPath = $state("");
  let busy = $state(false);
  async function act(f: () => Promise<unknown>) {
    busy = true;
    try {
      await f();
      store.error = "";
      await store.refreshRex();
    } catch (e) {
      store.error = `Rex: ${e}`;
    } finally {
      busy = false;
    }
  }
  async function report(host: string, box: HTMLInputElement) {
    busy = true;
    await turn.setPlugin(host, box.checked).catch((e) => (store.error = String(e)));
    box.checked = turn.plugin[host] === "on";
    busy = false;
  }
  const SLEEP = [[5, "5 min"], [15, "15 min"], [30, "30 min"], [60, "1 hour"], [0, "Never"]] as const;
  const HOST = [["auto", "Auto"], ["rex", "Rex"], ["roost", "Roost"]] as const;
  const SHOW = [["times", "Conversation times"], ["subs", "Subagents"], ["asleepDots", "Hibernated circles"]] as const;
  // Roost's themes, then the ones mods bring (their names aren't translated).
  let themes = $derived([
    ...(Object.entries(THEMES) as [Theme, (typeof THEMES)[Theme]][]).map(([id, th]) => [id, { ...th, name: t(th.name) }] as const),
    ...mods.themes,
  ]);
</script>

<!-- More about a setting, on hover: the page stays short. -->
{#snippet tip(text: string)}
  <span class="tip" title={text} role="img" aria-label={text}><Icon name="info" size={14} /></span>
{/snippet}

{#snippet seg<T>(items: readonly (readonly [T, string])[], value: T, pick: (v: T) => void)}
  <div class="seg">
    {#each items as [v, name]}<button class:on={value === v} aria-pressed={value === v} onclick={() => pick(v)}>{t(name)}</button>{/each}
  </div>
{/snippet}

{#snippet toggle(on: boolean, set: (on: boolean) => void)}
  <input type="checkbox" class="switch" checked={on} onchange={(e) => set(e.currentTarget.checked)} />
{/snippet}

{#snippet slider(min: number, max: number, step: number, value: number, set: (v: number) => void)}
  <input type="range" {min} {max} {step} {value} oninput={(e) => set(+e.currentTarget.value)} /><span class="num">{value}</span>
{/snippet}

<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_noninteractive_element_interactions -->
<dialog bind:this={dialog} tabindex="-1" onclose={() => ((open = false), (menu = null))} onclick={(e) => e.target === dialog && (open = false)}
  onkeydowncapture={(e) => menu && e.key === "Escape" && e.preventDefault()}>
  <nav>
    <h2>{t("Settings")}</h2>
    {#each TABS as [id, name]}
      {#if id !== "rex" || store.rex}
        <button class="item" class:on={tab === id} onclick={() => (tab = id)}>
          <span class="name">{t(name)}</span>
          {#if id === "about"}<span class="meta" class:new={available(version)}>{available(version) ? update.latest : version}</span>{/if}
        </button>
      {/if}
    {/each}
    <span class="gap"></span>
    {#each LISTS as [id, name]}
      {#if id !== "inrex" || store.rex?.running}
        <button class="item" class:on={tab === id} onclick={() => (tab = id)}><span class="name">{t(name)}</span></button>
      {/if}
    {/each}
  </nav>

  <div class="main">
    <header>
      <h2>{t([...TABS, ...LISTS].find(([id]) => id === tab)![1])}</h2>
      {#if tab === "mods"}{@render tip(t("A mod adds themes, sounds, menu commands or panels. Each is a folder with a mod.json in the mods folder."))}
      {:else if tab === "usage"}{@render tip(t("What Roost, the Rex server and Claude Code use on this computer, with what they start (the web view, shells, MCP servers, commands). Measured every 5 seconds while this is on; the last two hours are kept."))}
      {:else if tab === "running" || tab === "inrex"}{@render tip(t("Click a conversation to open it; right-click it to sleep, hibernate or delete it."))}{/if}
      <span class="fill"></span>
      <button class="ib" title={t("Close")} aria-label={t("Close")} onclick={() => (open = false)}><Icon name="close" /></button>
    </header>

    {#key tab}
    <div class="body scroll">
    {#if tab === "general"}
      <section>
        <div class="line">
          <!-- "Language" stays readable for someone who picked a language they can't read. -->
          <span class="what">{t("Language")}{lang() === "en" ? "" : " (Language)"}</span>
          <span class="field pick">
            <select value={lang()} onchange={(e) => prefs.set("lang", e.currentTarget.value)}>
              {#each Object.entries(LANGS) as [code, name]}<option value={code}>{name}</option>{/each}
            </select><Icon name="chevron" size={14} />
          </span>
        </div>
        <div class="line">
          <span class="what">{t("Open conversations as")}{@render tip(t("Each conversation remembers what you last picked for it."))}</span>
          {@render seg([["chat", "Chat"], ["terminal", "Terminal"]] as const, store.defaultView, (v) => store.setDefaultView(v))}
        </div>
      </section>
      <section>
        <h3>{t("Sleep")}</h3>
        <div class="line">
          <span class="what">{t("Sleep after idle for")}{@render tip(t("Sleeping quits Claude and frees its memory. In Rex its tab stays, waiting, so every Rex app still shows it and Enter picks up again. Conversations marked Keep running, and the ones on screen, never sleep."))}</span>
          {@render seg(SLEEP, store.sleepMinutes, (m) => store.setSleepMinutes(m))}
        </div>
        <div class="line">
          <span class="what">{t("Hibernate Rex tabs asleep for")}{@render tip(t("Hibernating also closes the tab: nothing of the conversation runs. Click it in Roost to open it again."))}</span>
          {@render seg([[60, "1 hour"], [480, "8 hours"], [1440, "1 day"], [0, "Never"]] as const, store.deepMinutes, (m) => store.setDeepMinutes(m))}
        </div>
      </section>
      <section>
        <h3>{t("Your turn")}</h3>
        {#each ["", ...store.hosts.map((h) => h.label)] as h, i (h)}
          <label class="line">
            <span class="what">{t("Claude reports here itself ({name})", { name: h || t("This computer") })}{#if !i}{@render tip(t("Adds Roost's plugin to Claude Code on that computer (~/.claude/skills/roost). Claude then lists each open matter in its own words and strikes it once it is settled, from each conversation's next start. Conversations without it are sorted as below."))}{/if}</span>
            <input type="checkbox" class="switch" disabled={busy || !turn.plugin[h] || turn.plugin[h] === "other" || Boolean(h && !store.remotes[h]?.online)} checked={turn.plugin[h] === "on" || turn.plugin[h] === "old"} onchange={(e) => report(h, e.currentTarget)} />
          </label>
        {/each}
        <label class="line">
          <span class="what">{t("Claude Haiku sorts the rest")}{@render tip(t("When a conversation ends and you don't reply, Haiku reads Claude's last message, decides whether it waits for you, and sums it up in one sentence. It uses your Claude plan, about 2,000 tokens each time. Off: the list shows every unanswered conversation with its last words."))}</span>
          {@render toggle(prefs.p.turnSort, (v) => prefs.set("turnSort", v))}
        </label>
      </section>
      {#if store.hidden.length}
        <section>
          <div class="line">
            <span class="what">{t("Removed from the list: {n}", { n: store.hidden.length })}</span>
            <button class="btn" onclick={() => (store.setHidden([]), store.refresh())}>{t("Show them again")}</button>
          </div>
        </section>
      {/if}
    {:else if tab === "notify"}
      <section>
        <div class="line">
          <span class="what">{t("Sounds")}{@render tip(t("A sound when a conversation finishes or Claude needs an answer, unless you are looking at it."))}</span>
          {@render seg([["all", "Finished and needs you"], ["input", "Needs you"], ["off", "Off"]] as const, prefs.p.sounds,
            (v) => (prefs.set("sounds", v), v !== "off" && chime(v === "all" ? "done" : "input")))}
        </div>
        {#if mods.soundSets.length}
          <div class="line">
            <span class="what">{t("Sound set")}</span>
            <span class="field pick">
              <select value={prefs.p.soundSet} onchange={(e) => (prefs.set("soundSet", e.currentTarget.value), chime("done"))}>
                <option value="">Roost</option>
                {#each mods.soundSets as m}<option value={m.id}>{m.name}</option>{/each}
              </select><Icon name="chevron" size={14} />
            </span>
          </div>
        {/if}
        <div class="line">
          <span class="what">{t("Notes beside the sidebar")}</span>
          {@render seg([["all", "Finished and needs you"], ["input", "Needs you"], ["off", "Off"]] as const, prefs.p.notes ? prefs.p.noteKinds : "off",
            (v) => (v === "off" ? prefs.set("notes", false) : (prefs.set("notes", true), prefs.set("noteKinds", v))))}
        </div>
        {#if prefs.p.notes}
          <div class="line">
            <span class="what">{t("Notes stay for")}{@render tip(t("A line under the note runs out; the pointer on the note pauses it. When its conversation is scrolled out of sight, the note stays at the top or bottom of the list and points up or down."))}</span>
            {@render seg([[3, "3 s"], [6, "6 s"], [10, "10 s"], [0, "Until opened"]] as const, prefs.p.noteSecs, (v) => prefs.set("noteSecs", v))}
          </div>
        {/if}
        <label class="line">
          <span class="what">{t("System notifications")}{@render tip(t("When Roost is in the background"))}</span>
          {@render toggle(prefs.p.osNotes, (v) => prefs.set("osNotes", v))}
        </label>
      </section>
    {:else if tab === "about"}
      {@const newer = available(version)}
      <section class="hero">
        <img src="/logo.svg" alt="" />
        <div><h2>Roost</h2><span class="hint">{t("Version {v}", { v: version })}</span></div>
      </section>
      <section>
        <div class="line">
          <span class="what" title={update.checkedAt ? t("Checked {when}", { when: new Date(update.checkedAt).toLocaleString(lang()) }) : undefined}>
            {#if update.installing}{t("Installing Roost {v}…", { v: update.latest })}
            {:else if update.pending}{t("Roost {v} installs once nothing is working", { v: update.latest })}
            {:else if update.checking}{t("Checking…")}
            {:else if newer}{t("Roost {v} is out", { v: update.latest })}
            {:else if update.failed}{t("Couldn't reach GitHub")}
            {:else if update.checkedAt}{t("Roost is up to date")}{/if}
          </span>
          {#if newer && !update.installing && !update.pending}
            <button class="btn" onclick={() => openUrl(RELEASES)}>{t("What's new")}</button>
          {/if}
          {#if newer && canInstall && !update.installing && !update.pending}
            <button class="btn primary" onclick={() => dispatchEvent(new Event("roostupdate"))}>{t("Update now")}</button>
          {:else}
            <button class="btn primary" disabled={update.checking || update.installing} onclick={() => checkUpdate(true)}>{t("Check for updates")}</button>
          {/if}
        </div>
        <label class="line">
          <span class="what">{t("Check for updates automatically")}{@render tip(t("Roost asks GitHub for the latest release when it starts and every hour, and shows a link when there is a newer one. Nothing about you or your projects is sent."))}</span>
          {@render toggle(prefs.p.updates, (v) => (prefs.set("updates", v), checkUpdate()))}
        </label>
      </section>
      <section class="links">
        <button class="btn" title={RELEASES} onclick={() => openUrl(RELEASES)}>{t("Release notes")}</button>
        <button class="btn" title={REPO} onclick={() => openUrl(REPO)}><Icon name="github" />GitHub</button>
      </section>
    {:else if tab === "look"}
      <section>
        <div class="themes" role="group" aria-label={t("Theme")}>
          {#each themes as [id, th]}
            <button class:on={prefs.p.theme === id} aria-pressed={prefs.p.theme === id} onclick={() => prefs.set("theme", id)}>
              <span class="mini" style:background={th.bg}>
                <span style:--c={th.fg3}><i></i><i></i><i></i></span>
                <span style:--c={th.fg2} style:background={th.panel}><i></i><i></i></span>
              </span>
              {th.name}
            </button>
          {/each}
        </div>
        <div class="line">
          <span class="what">{t("Accent colour")}</span>
          <Swatches colors={HUES} current={prefs.p.accent} none={t("The text's own colour")} plain={prefs.colors.fg} onpick={(c) => prefs.set("accent", c)} />
        </div>
        <div class="line">
          <span class="what">{t("Zoom")}</span>
          {@render seg(ZOOMS.map((z) => [z, `${Math.round(z * 100)}%`] as const), prefs.p.zoom, (z) => prefs.set("zoom", z))}
        </div>
        <div class="line">
          <span class="what">{t("Corners")}</span>
          {@render seg(Object.entries(RADII).map(([k, v]) => [Number(k), v[0]] as const), prefs.p.radius, (r) => prefs.set("radius", r as 0))}
        </div>
        <label class="line">
          <span class="what">{t("Status bar")}</span>
          {@render toggle(prefs.p.statusBar, (v) => prefs.set("statusBar", v))}
        </label>
      </section>
      <section>
        <h3>{t("Sidebar")}</h3>
        <div class="line">
          <span class="what">{t("Sidebar spacing")}</span>
          {@render seg(Object.entries(DENSITY).map(([k, v]) => [Number(k), v[0]] as const), prefs.p.density, (d) => prefs.set("density", d as 0))}
        </div>
        <label class="line">
          <span class="what">{t("Sidebar width")}</span>
          {@render slider(220, 420, 10, prefs.p.sidebar, (v) => prefs.set("sidebar", v))}
        </label>
        <div class="line">
          <span class="what">{t("Workspace icons")}</span>
          {@render seg(WS_ICONS, prefs.p.wsIcon, (v) => prefs.set("wsIcon", v))}
        </div>
        {#each SHOW as [k, name]}
          <label class="line">
            <span class="what">{t(name)}</span>
            {@render toggle(prefs.p[k], (v) => prefs.set(k, v))}
          </label>
        {/each}
      </section>
      <section>
        <h3>{t("Terminal")}</h3>
        <label class="line">
          <span class="what">{t("Font")}{@render tip(t("A font that isn't installed falls back to Cascadia Mono."))}</span>
          <input class="field font" list="term-fonts" value={prefs.p.termFont} spellcheck="false"
            onchange={(e) => prefs.set("termFont", e.currentTarget.value.trim() || "Cascadia Mono")} />
          <datalist id="term-fonts">{#each TERM_FONTS as f}<option value={f}></option>{/each}</datalist>
        </label>
        <label class="line">
          <span class="what">{t("Font size")}</span>
          {@render slider(11, 20, 1, prefs.p.termSize, (v) => prefs.set("termSize", v))}
        </label>
      </section>
      <section><button class="btn" onclick={() => prefs.reset()}>{t("Reset appearance")}</button></section>
    {:else if tab === "rex" && store.rex}
      <section>
        <div class="line" title={store.rex.found ? t("rex is at {path}", { path: store.rex.path }) : undefined}>
          <span class="what">
            {#if !store.rex.found}{t("rex not found")}{:else if !store.rex.running}{t("The server isn't running")}{:else if store.rex.apps}{t("The server is running and a Rex app is connected")}{:else}{t("The server is running; no Rex app is open")}{/if}
          </span>
          {#if store.rex.found && !store.rex.running}
            <button class="btn" disabled={busy} onclick={() => act(rexStart)}>{t("Start the server")}</button>
          {/if}
        </div>
        {#if !store.rex.found}
          <p class="hint">{t("If Rex Server is installed somewhere unusual, paste the path of rex.exe (or its folder) here:")}</p>
          <form class="line" onsubmit={(e) => (e.preventDefault(), act(() => rexUse(rexPath)).then(() => (rexPath = "")))}>
            <input class="field fill" bind:value={rexPath} placeholder={t("e.g. {path}", { path: "D:\\tools\\rex" })} spellcheck="false" />
            <button class="btn" disabled={busy || !rexPath.trim()}>{t("Use this")}</button>
          </form>
          <p class="hint">{t("Not installed? Rex is a terminal multiplexer by Superlogical: download Rex Server from its website (on a Mac, the Rex app). Roost works without it, with its own terminals.")}</p>
        {/if}
        {#if store.rex.error}<p class="hint">{t("Rex says: {e}", { e: store.rex.error })}</p>{/if}
      </section>
      {#if store.rex.found}
        <section>
          <div class="line">
            <span class="what">{t("Open terminals in")}{@render tip(t("Auto and Rex: terminals run in Rex, keep running when Roost closes, and show in the Rex apps on your phone and Mac. Roost: its own terminals, which stop when Roost closes."))}</span>
            {@render seg(HOST, store.terminalHost, (v) => store.setTerminalHost(v))}
          </div>
          <div class="line">
            <span class="what">{t("\"Open in Roost\" in the Rex command palette")}</span>
            {#if actionInstalled}<span class="hint">{t("Added")}</span>{:else}<button class="btn" onclick={() => act(rexInstallAction).then(async () => (actionInstalled = await rexActionInstalled()))}>{t("Add")}</button>{/if}
          </div>
        </section>
      {/if}
    {:else if tab === "mods"}
      <section class="links">
        <button class="btn" onclick={() => mods.openFolder().catch((e) => (store.error = String(e)))}>{t("Open the mods folder")}</button>
        <button class="btn" onclick={() => mods.load()}>{t("Reload")}</button>
        <button class="btn" title={MODS_DOC} onclick={() => openUrl(MODS_DOC)}>{t("How to make one")}</button>
      </section>
      {#if store.error}<p class="err">{store.error}</p>{/if}
      {#each mods.list as m (m.id)}
        <section class="mod">
          <label class="line">
            <span class="what"><h3>{m.name}</h3><span class="meta">{m.version}</span><span class="meta">{m.author}</span></span>
            {#if !m.error}{@render toggle(mods.enabled(m), (v) => mods.setOn(m.id, v))}{/if}
          </label>
          {#if m.description}<p>{m.description}</p>{/if}
          {#if m.error}
            <p class="err">{t("Can't be used: {e}", { e: m.error })}</p>
          {:else}
            <p>{adds(m)}{#if m.panels.length}{@render tip(t("Panels show next to Files and Git. Each is the mod's own page, sealed off: no network, no access to Roost or your files."))}{/if}</p>
            {#if m.permissions.includes("conversations")}<p>{t("Its panels may see your conversations (titles, folders, status) and open one.")}</p>{/if}
            {#each m.hooks as h}
              {@const label = m.commands.find((c) => c.id === h.command)?.label ?? h.command}
              <p>{h.on.length > 1 ? t("When a conversation finishes or needs you: “{label}”", { label }) : h.on[0] === "done" ? t("When a conversation finishes: “{label}”", { label }) : t("When a conversation needs you: “{label}”", { label })}</p>
            {/each}
            {#each m.commands as c (c.id)}
              <p>{t("“{label}” runs:", { label: c.label })} <code>{c.run.map((a) => (/\s/.test(a) ? JSON.stringify(a) : a)).join(" ")}</code></p>
            {/each}
          {/if}
        </section>
      {:else}
        <p class="hint">{t("No mods yet.")}</p>
      {/each}
    {:else if tab === "usage"}
      {@const now = usage.samples.at(-1)}
      {@const to = now?.t ?? Date.now()}
      <section>
        <label class="line">
          <span class="what">{t("Measure")}</span>
          {@render toggle(prefs.p.usage, (v) => prefs.set("usage", v))}
        </label>
      </section>
      {#if prefs.p.usage}
        <section>
          <table>
            <thead><tr><th></th><th>{t("Memory")}</th><th>CPU</th></tr></thead>
            <tbody>
              {#each GROUPS as [g, name]}
                <tr><td><i style:background={COLORS[g]}></i>{name}</td><td>{now ? bytes(now[g].mem) : ""}</td><td>{now ? pct(now[g].cpu) : ""}</td></tr>
              {/each}
              <tr class="all"><td>{t("All three")}</td><td>{now ? bytes(sum(now)) : ""}</td><td>{now ? pct(cpuSum(now)) : ""}</td></tr>
              <tr class="hint"><td>{t("This computer")}</td><td colspan="2">{now ? t("{used} of {total}", { used: bytes(now.used), total: bytes(now.total) }) : ""}</td></tr>
            </tbody>
          </table>
        </section>
        <section>
          <div class="line">
            <span class="fill"></span>
            {@render seg([[5 * 60000, "5 min"], [30 * 60000, "30 min"], [120 * 60000, "2 hours"]] as const, range, (v) => (range = v))}
          </div>
          <UsageChart label={t("Memory")} samples={usage.samples} from={to - range} {to} get={(s, g) => s[g].mem} fmt={bytes} floor={256 * 1048576} />
          <UsageChart label="CPU" samples={usage.samples} from={to - range} {to} get={(s, g) => s[g].cpu} fmt={pct} floor={5} />
        </section>
      {/if}
    {:else if tab === "running" || tab === "inrex"}
      {#if store.error}<p class="err">{store.error}</p>{/if}
      <section class="list">
        <ConvList groups={lists(tab === "running" ? "running" : "rex")} {onopen} onmenu={(e, c) => (menu = menuAt(e, itemsFor(c)))} />
      </section>
    {/if}
    </div>
    {/key}
  </div>
  {#if menu}<Menu at={menu} onclose={() => (menu = null)} />{/if}
</dialog>

<style>
  dialog {
    width: 800px;
    height: 600px;
    max-width: calc(100vw - 32px);
    max-height: calc(100vh - 32px);
    padding: 0;
    overflow: hidden;
    border: 1px solid var(--line-2);
    border-radius: var(--radius);
    outline: none;
    background: var(--panel);
    color: var(--fg);
    box-shadow: 0 16px 48px #000a;
  }
  dialog[open] {
    display: flex;
  }
  dialog::backdrop {
    background: #0008;
  }
  h2 {
    font-size: var(--title);
  }
  nav {
    flex: none;
    box-sizing: border-box;
    width: 184px;
    overflow-y: auto;
    padding: 0 8px 8px;
    background: var(--bg);
  }
  nav h2 {
    padding: 0 8px;
    line-height: 48px;
  }
  .gap {
    display: block;
    height: 16px;
  }
  .meta.new {
    color: var(--fg);
  }
  .main {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
  }
  header {
    flex: none;
    display: flex;
    align-items: center;
    height: 48px;
    padding: 0 18px 0 24px;
  }
  .body {
    --under: var(--panel);
    flex: 1;
    padding: 4px 16px 24px 24px;
  }
  /* One setting to a line: what it is on the left, what it is set to on the right, all ending on
     the same edge. */
  section + section {
    margin-top: 24px;
  }
  h3 {
    margin-bottom: 4px;
  }
  .line {
    display: flex;
    align-items: center;
    gap: 8px;
    min-height: 36px;
  }
  .what {
    flex: 1;
    min-width: 0;
    color: var(--fg-2);
  }
  .tip {
    display: inline-flex;
    vertical-align: -2px;
    margin-left: 6px;
    color: var(--fg-3);
    cursor: help;
  }
  .tip:hover {
    color: var(--fg);
  }
  p {
    margin: 4px 0;
  }
  .err {
    color: var(--error);
    overflow-wrap: anywhere;
  }
  .font {
    width: 200px;
  }
  .num {
    width: 24px;
    color: var(--fg-2);
    font-variant-numeric: tabular-nums;
    text-align: right;
  }
  input[type="range"] {
    width: 168px;
    accent-color: var(--accent);
  }
  .links {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
  }
  .hero {
    display: flex;
    align-items: center;
    gap: 16px;
    padding: 8px 0;
  }
  .hero img {
    width: 56px;
  }
  .mod .what {
    display: flex;
    align-items: baseline;
    gap: 8px;
  }
  .mod h3 {
    margin: 0;
    color: var(--fg);
  }
  .mod p:not(.err) {
    margin: 2px 0;
    color: var(--fg-3);
  }
  code {
    color: var(--fg-2);
    font-family: var(--mono);
    font-size: var(--small);
    overflow-wrap: anywhere;
  }
  /* A theme, as the window it makes. */
  .themes {
    display: grid;
    grid-template-columns: repeat(5, 1fr);
    gap: 12px;
    margin-bottom: 12px;
  }
  .themes button {
    display: grid;
    gap: 6px;
    justify-items: center;
    padding: 0;
    border: 0;
    background: none;
    color: var(--fg-3);
  }
  .themes .on {
    color: var(--fg);
  }
  .mini {
    box-sizing: border-box;
    display: flex;
    gap: 4px;
    width: 100%;
    aspect-ratio: 3 / 2;
    padding: 6px;
    border-radius: var(--r-sm);
    outline: 1px solid var(--line-2);
  }
  .on .mini {
    outline: 2px solid var(--fg);
    outline-offset: 1px;
  }
  .mini > span {
    flex: 1;
    display: flex;
    flex-direction: column;
    gap: 4px;
    padding: 4px 2px;
    border-radius: var(--r-in);
  }
  .mini > span + span {
    flex: 2;
    padding: 4px;
  }
  .mini i {
    height: 2px;
    background: var(--c);
  }
  .mini i:last-child {
    width: 60%;
  }
  table {
    width: 100%;
    border-spacing: 0;
    font-variant-numeric: tabular-nums;
  }
  th,
  td {
    padding: 5px 0;
    text-align: right;
  }
  th {
    color: var(--fg-3);
    font-weight: 400;
  }
  th + th,
  td + td {
    width: 96px;
  }
  td:first-child {
    color: var(--fg-2);
    text-align: left;
  }
  td i {
    display: inline-block;
    width: 12px;
    height: 2px;
    margin-right: 8px;
    vertical-align: 3px;
  }
  .all > td {
    color: var(--fg);
    font-weight: 600;
  }
  .hint > td {
    color: var(--fg-3);
  }
  .list {
    margin: 0 -8px;
  }
</style>
