<script module lang="ts">
  export type SettingsTab = "general" | "notify" | "look" | "rex" | "mods" | "about" | "running" | "inrex" | "usage";
</script>

<script lang="ts">
  // Settings, in tabs: General (language, sleep, how conversations open), Appearance (prefs.svelte.ts)
  // and Rex; then two lists the status bar opens: what runs, and what Rex holds.
  import { getVersion } from "@tauri-apps/api/app";
  import { openUrl } from "@tauri-apps/plugin-opener";
  import { rexActionInstalled, rexInstallAction, rexStart, rexUse, ago } from "./api";
  import { store } from "./store.svelte";
  import { prefs, THEMES, ACCENTS, ZOOMS, RADII, DENSITY, TERM_FONTS, WS_ICONS, type Theme } from "./prefs.svelte";
  import Icon from "./Icon.svelte";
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
    ].filter(Boolean).join(" · ");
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
  const SHOW = [["times", "Conversation times"], ["subs", "Subagents"], ["asleepDots", "Hibernated circles"], ["statusBar", "Status bar"]] as const;
  // Roost's themes, then the ones mods bring (their names aren't translated).
  let themes = $derived([
    ...(Object.entries(THEMES) as [Theme, (typeof THEMES)[Theme]][]).map(([id, th]) => [id, { ...th, name: t(th.name) }] as const),
    ...mods.themes,
  ]);
</script>

<!-- More about a setting, on hover: the page stays short. -->
{#snippet tip(text: string)}
  <span class="tip" title={text} role="img" aria-label={text}><Icon name="info" size={13} /></span>
{/snippet}

{#snippet seg<T>(items: readonly (readonly [T, string])[], value: T, pick: (v: T) => void)}
  <div class="seg">
    {#each items as [v, name]}<button class:on={value === v} onclick={() => pick(v)}>{t(name)}</button>{/each}
  </div>
{/snippet}

<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_noninteractive_element_interactions -->
<dialog bind:this={dialog} tabindex="-1" onclose={() => ((open = false), (menu = null))} onclick={(e) => e.target === dialog && (open = false)}
  onkeydowncapture={(e) => menu && e.key === "Escape" && e.preventDefault()}>
  <nav>
    <div class="title">{t("Settings")}</div>
    {#each TABS as [id, name]}
      {#if id !== "rex" || store.rex}
        <button class:on={tab === id} onclick={() => (tab = id)}>{t(name)}</button>
      {/if}
    {/each}
    <div class="sep"></div>
    {#each LISTS as [id, name]}
      {#if id !== "inrex" || store.rex?.running}
        <button class:on={tab === id} onclick={() => (tab = id)}>{t(name)}</button>
      {/if}
    {/each}
    <div class="grow"></div>
    <div class="about">
      <button class="btn ghost" class:new={available(version)} onclick={() => (tab = "about")}>
        {available(version) ? t("Roost {v} is out", { v: update.latest }) : `Roost ${version}`}
      </button>
      <button class="btn ghost" title={REPO} onclick={() => openUrl(REPO)}><Icon name="github" size={14} />GitHub</button>
    </div>
  </nav>

  <div class="body">
    <button class="btn ghost close" title={t("Close")} onclick={() => (open = false)}><Icon name="close" size={14} /></button>

    {#if tab === "general"}
      <h2>{t("General")}</h2>
      <section>
        <div class="line">
          <!-- "Language" stays readable for someone who picked a language they can't read. -->
          <span class="grow">{t("Language")}{lang() === "en" ? "" : " · Language"}</span>
          <select class="field" value={lang()} onchange={(e) => prefs.set("lang", e.currentTarget.value)}>
            {#each Object.entries(LANGS) as [code, name]}<option value={code}>{name}</option>{/each}
          </select>
        </div>
      </section>
      <section>
        <div class="line">
          <span class="grow">{t("Sleep after idle for")}{@render tip(t("Sleeping quits Claude and frees its memory. In Rex its tab stays, waiting, so every Rex app still shows it and Enter picks up again. Conversations marked Keep running, and the ones on screen, never sleep."))}</span>
          {@render seg(SLEEP, store.sleepMinutes, (m) => store.setSleepMinutes(m))}
        </div>
        <div class="line">
          <span class="grow">{t("Hibernate Rex tabs asleep for")}{@render tip(t("Hibernating also closes the tab: nothing of the conversation runs. Click it in Roost to open it again."))}</span>
          {@render seg([[60, "1 hour"], [480, "8 hours"], [1440, "1 day"], [0, "Never"]] as const, store.deepMinutes, (m) => store.setDeepMinutes(m))}
        </div>
      </section>
      <section>
        <div class="line">
          <span class="grow">{t("Open conversations as")}{@render tip(t("Each conversation remembers what you last picked for it."))}</span>
          {@render seg([["chat", "Chat"], ["terminal", "Terminal"]] as const, store.defaultView, (v) => store.setDefaultView(v))}
        </div>
      </section>
      <section>
        <div class="line">
          <span class="grow">{t("Claude reports to \"Your turn\" itself")}{@render tip(t("Adds Roost's plugin to Claude Code on that computer (~/.claude/skills/roost). Claude then lists each open matter in its own words and strikes it once it is settled, from each conversation's next start. Conversations without it are sorted as below."))}</span>
        </div>
        {#each ["", ...store.hosts.map((h) => h.label)] as h (h)}
          <label class="line sub">
            <span class="grow">{h || t("This computer")}</span>
            <input type="checkbox" class="switch" disabled={busy || !turn.plugin[h] || turn.plugin[h] === "other" || Boolean(h && !store.remotes[h]?.online)} checked={turn.plugin[h] === "on" || turn.plugin[h] === "old"} onchange={(e) => report(h, e.currentTarget)} />
          </label>
        {/each}
      </section>
      <section>
        <label class="line">
          <span class="grow">{t("Sort \"Your turn\" with Claude Haiku")}{@render tip(t("When a conversation ends and you don't reply, Haiku reads Claude's last message, decides whether it waits for you, and sums it up in one sentence. It uses your Claude plan, about 2,000 tokens each time. Off: the list shows every unanswered conversation with its last words."))}</span>
          <input type="checkbox" class="switch" checked={prefs.p.turnSort} onchange={(e) => prefs.set("turnSort", e.currentTarget.checked)} />
        </label>
      </section>
      {#if store.hidden.length}
        <section>
          <div class="line">
            <span class="grow">{t("Removed from the list: {n}", { n: store.hidden.length })}</span>
            <button class="btn" onclick={() => (store.setHidden([]), store.refresh())}>{t("Show them again")}</button>
          </div>
        </section>
      {/if}
    {:else if tab === "notify"}
      <h2>{t("Notifications")}</h2>
      <section>
        <div class="line">
          <span class="grow">{t("Sounds")}{@render tip(t("A sound when a conversation finishes or Claude needs an answer, unless you are looking at it."))}</span>
          {@render seg([["all", "Finished and needs you"], ["input", "Needs you"], ["off", "Off"]] as const, prefs.p.sounds,
            (v) => (prefs.set("sounds", v), v !== "off" && chime(v === "all" ? "done" : "input")))}
        </div>
        {#if mods.soundSets.length}
          <div class="line">
            <span class="grow">{t("Sound set")}</span>
            <select class="field" value={prefs.p.soundSet} onchange={(e) => (prefs.set("soundSet", e.currentTarget.value), chime("done"))}>
              <option value="">Roost</option>
              {#each mods.soundSets as m}<option value={m.id}>{m.name}</option>{/each}
            </select>
          </div>
        {/if}
      </section>
      <section>
        <div class="line">
          <span class="grow">{t("Notes beside the sidebar")}</span>
          {@render seg([["all", "Finished and needs you"], ["input", "Needs you"], ["off", "Off"]] as const, prefs.p.notes ? prefs.p.noteKinds : "off",
            (v) => (v === "off" ? prefs.set("notes", false) : (prefs.set("notes", true), prefs.set("noteKinds", v))))}
        </div>
        {#if prefs.p.notes}
          <div class="line">
            <span class="grow">{t("Notes stay for")}{@render tip(t("A line under the note runs out; the pointer on the note pauses it. When its conversation is scrolled out of sight, the note stays at the top or bottom of the list and points up or down."))}</span>
            {@render seg([[3, "3 s"], [6, "6 s"], [10, "10 s"], [0, "Until opened"]] as const, prefs.p.noteSecs, (v) => prefs.set("noteSecs", v))}
          </div>
        {/if}
      </section>
      <section>
        <div class="line">
          <span class="grow">{t("System notifications")}</span>
          {@render seg([[true, "When Roost is in the background"], [false, "Off"]] as const, prefs.p.osNotes, (v) => prefs.set("osNotes", v))}
        </div>
      </section>
    {:else if tab === "about"}
      {@const newer = available(version)}
      <h2>{t("About Roost")}</h2>
      <section class="hero">
        <img src="/logo.svg" alt="" />
        <div>
          <div class="h-name">Roost</div>
          <div class="hint">{t("Version {v}", { v: version })}</div>
          <div class="hint">{t("All your Claude Code conversations, files and terminals in one window")}</div>
        </div>
      </section>
      <section>
        <div class="line">
          <span class="grow">
            {#if update.installing}{t("Installing Roost {v}…", { v: update.latest })}
            {:else if update.pending}{t("Roost {v} installs once nothing is working", { v: update.latest })}
            {:else if update.checking}{t("Checking…")}
            {:else if newer}<b class="new">{t("Roost {v} is out", { v: update.latest })}</b>
            {:else if update.failed}{t("Couldn't reach GitHub")}
            {:else if update.checkedAt}{t("Roost is up to date")}{/if}
            {#if update.checkedAt && !update.checking}<span class="hint meta" title={new Date(update.checkedAt).toLocaleString()}>{t("Checked {when}", { when: ago(update.checkedAt) })}</span>{/if}
          </span>
          {#if newer && !update.installing && !update.pending}
            {#if canInstall}
              <button class="btn" onclick={() => dispatchEvent(new Event("roostupdate"))}>{t("Update now")}</button>
            {/if}
            <button class="btn ghost" onclick={() => openUrl(RELEASES)}>{t("What's new")}</button>
          {/if}
          <button class="btn primary" disabled={update.checking} onclick={() => checkUpdate(true)}>{t("Check for updates")}</button>
        </div>
        <label class="line">
          <span class="grow">{t("Check for updates automatically")}{@render tip(t("Roost asks GitHub for the latest release when it starts and every hour, and shows a link when there is a newer one. Nothing about you or your projects is sent."))}</span>
          <input type="checkbox" class="switch" checked={prefs.p.updates} onchange={(e) => (prefs.set("updates", e.currentTarget.checked), checkUpdate())} />
        </label>
      </section>
      <section>
        <div class="line">
          <button class="btn ghost" title={RELEASES} onclick={() => openUrl(RELEASES)}>{t("Release notes")}</button>
          <button class="btn ghost" title={REPO} onclick={() => openUrl(REPO)}><Icon name="github" size={14} />GitHub</button>
        </div>
      </section>
    {:else if tab === "look"}
      <h2>{t("Appearance")}</h2>
      <section>
        <div class="label">{t("Theme")}</div>
        <div class="themes">
          {#each themes as [id, th]}
            <button class="theme" class:on={prefs.p.theme === id} onclick={() => prefs.set("theme", id)}>
              <span class="preview" style:background={th.bg}>
                <span class="pv-side"><i style:background={th.fg3}></i><i style:background={prefs.p.accent}></i><i style:background={th.fg3}></i></span>
                <span class="pv-card" style:background={th.panel} style:border-color={th.line}><i style:background={th.fg2}></i><i style:background={th.fg3}></i></span>
              </span>
              {th.name}
            </button>
          {/each}
        </div>
        <div class="label">{t("Accent colour")}</div>
        <div class="line">
          {#each ACCENTS as a}
            <button class="swatch" class:on={prefs.p.accent === a} style:background={a} title={a} aria-label={a} onclick={() => prefs.set("accent", a)}></button>
          {/each}
        </div>
      </section>
      <section>
        <div class="line">
          <span class="grow">{t("Zoom")}</span>
          {@render seg(ZOOMS.map((z) => [z, `${Math.round(z * 100)}%`] as const), prefs.p.zoom, (z) => prefs.set("zoom", z))}
        </div>
        <div class="line">
          <span class="grow">{t("Corners")}</span>
          {@render seg(Object.entries(RADII).map(([k, v]) => [Number(k), v[0]] as const), prefs.p.radius, (r) => prefs.set("radius", r as 0))}
        </div>
        <div class="line">
          <span class="grow">{t("Sidebar spacing")}</span>
          {@render seg(Object.entries(DENSITY).map(([k, v]) => [Number(k), v[0]] as const), prefs.p.density, (d) => prefs.set("density", d as 0))}
        </div>
        <div class="line">
          <span class="grow">{t("Workspace icons")}</span>
          {@render seg(WS_ICONS, prefs.p.wsIcon, (v) => prefs.set("wsIcon", v))}
        </div>
        <div class="line">
          <span class="grow">{t("Sidebar width")}</span>
          <input type="range" min="220" max="420" step="10" value={prefs.p.sidebar} oninput={(e) => prefs.set("sidebar", +e.currentTarget.value)} />
          <span class="num">{prefs.p.sidebar}</span>
        </div>
      </section>
      <section>
        <div class="label">{t("Terminal")}</div>
        <div class="line">
          <span class="grow">{t("Font")}{@render tip(t("A font that isn't installed falls back to Cascadia Mono."))}</span>
          <input class="field font" list="term-fonts" value={prefs.p.termFont} spellcheck="false"
            onchange={(e) => prefs.set("termFont", e.currentTarget.value.trim() || "Cascadia Mono")} />
          <datalist id="term-fonts">{#each TERM_FONTS as f}<option value={f}></option>{/each}</datalist>
        </div>
        <div class="line">
          <span class="grow">{t("Font size")}</span>
          <input type="range" min="11" max="20" value={prefs.p.termSize} oninput={(e) => prefs.set("termSize", +e.currentTarget.value)} />
          <span class="num">{prefs.p.termSize}</span>
        </div>
      </section>
      <section>
        <div class="label">{t("Show")}</div>
        {#each SHOW as [k, name]}
          <label class="line">
            <span class="grow">{t(name)}</span>
            <input type="checkbox" class="switch" checked={prefs.p[k]} onchange={(e) => prefs.set(k, e.currentTarget.checked)} />
          </label>
        {/each}
      </section>
      <button class="btn reset" onclick={() => prefs.reset()}>{t("Reset appearance")}</button>
    {:else if tab === "rex" && store.rex}
      <h2>Rex</h2>
      <section>
        <div class="line" title={store.rex.found ? t("rex is at {path}", { path: store.rex.path }) : undefined}>
          <span class="dot {store.rex.running ? 'working still' : 'asleep'}"></span>
          <span class="grow">
            {#if !store.rex.found}{t("rex not found")}{:else if !store.rex.running}{t("The server isn't running")}{:else if store.rex.apps}{t("The server is running and a Rex app is connected")}{:else}{t("The server is running; no Rex app is open")}{/if}
          </span>
          {#if store.rex.found && !store.rex.running}
            <button class="btn" disabled={busy} onclick={() => act(rexStart)}>{t("Start the server")}</button>
          {/if}
        </div>
        {#if !store.rex.found}
          <div class="hint">{t("If Rex Server is installed somewhere unusual, paste the path of rex.exe (or its folder) here:")}</div>
          <form class="line" onsubmit={(e) => (e.preventDefault(), act(() => rexUse(rexPath)).then(() => (rexPath = "")))}>
            <input class="field grow" bind:value={rexPath} placeholder={t("e.g. {path}", { path: "D:\\tools\\rex" })} spellcheck="false" />
            <button class="btn" disabled={busy || !rexPath.trim()}>{t("Use this")}</button>
          </form>
          <div class="hint">{t("Not installed? Rex is a terminal multiplexer by Superlogical: download Rex Server from its website (on a Mac, the Rex app). Roost works without it, with its own terminals.")}</div>
        {/if}
      </section>
      {#if store.rex.found}
        <section>
          <div class="line">
            <span class="grow">{t("Open terminals in")}{@render tip(t("Auto and Rex: terminals run in Rex, keep running when Roost closes, and show in the Rex apps on your phone and Mac. Roost: its own terminals, which stop when Roost closes."))}</span>
            {@render seg(HOST, store.terminalHost, (v) => store.setTerminalHost(v))}
          </div>
        </section>
        <section>
          <div class="line">
            <span class="grow">{t("\"Open in Roost\" in the Rex command palette")}</span>
            {#if actionInstalled}<span class="hint">{t("Added")}</span>{:else}<button class="btn" onclick={() => act(rexInstallAction).then(async () => (actionInstalled = await rexActionInstalled()))}>{t("Add")}</button>{/if}
          </div>
          {#if store.rex.error}<div class="hint">{t("Rex says: {e}", { e: store.rex.error })}</div>{/if}
        </section>
      {/if}
    {:else if tab === "mods"}
      <h2>{t("Mods")}{@render tip(t("A mod adds themes, sounds, menu commands or panels. Each is a folder with a mod.json in the mods folder."))}</h2>
      <div class="line mod-bar">
        <button class="btn" onclick={() => mods.openFolder().catch((e) => (store.error = String(e)))}>{t("Open the mods folder")}</button>
        <button class="btn ghost" onclick={() => mods.load()}>{t("Reload")}</button>
        <span class="grow"></span>
        <button class="btn ghost" title={MODS_DOC} onclick={() => openUrl(MODS_DOC)}>{t("How to make one")}</button>
      </div>
      {#if store.error}<div class="hint err">{store.error}</div>{/if}
      {#each mods.list as m (m.id)}
        <section>
          <label class="line">
            <span class="grow"><span class="label">{m.name}</span><span class="hint meta">{[m.version, m.author].filter(Boolean).join(" · ")}</span></span>
            {#if !m.error}<input type="checkbox" class="switch" checked={mods.enabled(m)} onchange={(e) => mods.setOn(m.id, e.currentTarget.checked)} />{/if}
          </label>
          {#if m.description}<div class="hint">{m.description}</div>{/if}
          {#if m.error}
            <div class="hint err">{t("Can't be used: {e}", { e: m.error })}</div>
          {:else}
            <div class="hint">{adds(m)}{#if m.panels.length}{@render tip(t("Panels show next to Files and Git. Each is the mod's own page, sealed off: no network, no access to Roost or your files."))}{/if}</div>
            {#if m.permissions.includes("conversations")}
              <div class="hint">{t("Its panels may see your conversations (titles, folders, status) and open one.")}</div>
            {/if}
            {#each m.hooks as h}
              {@const label = m.commands.find((c) => c.id === h.command)?.label ?? h.command}
              <div class="hint">
                {h.on.length > 1 ? t("When a conversation finishes or needs you: “{label}”", { label }) : h.on[0] === "done" ? t("When a conversation finishes: “{label}”", { label }) : t("When a conversation needs you: “{label}”", { label })}
              </div>
            {/each}
            {#each m.commands as c (c.id)}
              <div class="hint">{t("“{label}” runs:", { label: c.label })} <code>{c.run.map((a) => (/\s/.test(a) ? JSON.stringify(a) : a)).join(" ")}</code></div>
            {/each}
          {/if}
        </section>
      {:else}
        <section><div class="hint">{t("No mods yet.")}</div></section>
      {/each}
    {:else if tab === "usage"}
      {@const now = usage.samples.at(-1)}
      {@const to = now?.t ?? Date.now()}
      <h2>{t("Resources")}{@render tip(t("What Roost, the Rex server and Claude Code use on this computer, with what they start (the web view, shells, MCP servers, commands). Measured every 5 seconds while this is on; the last two hours are kept."))}</h2>
      <section>
        <label class="line">
          <span class="grow">{t("Measure")}</span>
          <input type="checkbox" class="switch" checked={prefs.p.usage} onchange={(e) => prefs.set("usage", e.currentTarget.checked)} />
        </label>
      </section>
      {#if prefs.p.usage}
        <section>
          <table class="use">
            <thead><tr><th></th><th>{t("Memory")}</th><th>CPU</th></tr></thead>
            <tbody>
              {#each GROUPS as [g, name]}
                <tr>
                  <td><span class="key"><i style:background={COLORS[g]}></i>{name}{#if g === "claude" && now}<span class="hint meta">{t("{n} conversations", { n: now.claude.n })}</span>{/if}</span></td>
                  <td>{now ? bytes(now[g].mem) : "…"}</td><td>{now ? pct(now[g].cpu) : "…"}</td>
                </tr>
              {/each}
              <tr class="all"><td>{t("All three")}</td><td>{now ? bytes(sum(now)) : "…"}</td><td>{now ? pct(cpuSum(now)) : "…"}</td></tr>
            </tbody>
          </table>
          {#if now}<div class="hint">{t("This computer")}: {t("{used} of {total}", { used: bytes(now.used), total: bytes(now.total) })}</div>{/if}
        </section>
        <section>
          <div class="line">
            <span class="grow"></span>
            {@render seg([[5 * 60000, "5 min"], [30 * 60000, "30 min"], [120 * 60000, "2 hours"]] as const, range, (v) => (range = v))}
          </div>
          <UsageChart label={t("Memory")} samples={usage.samples} from={to - range} {to} get={(s, g) => s[g].mem} fmt={bytes} floor={256 * 1048576} />
          <UsageChart label="CPU" samples={usage.samples} from={to - range} {to} get={(s, g) => s[g].cpu} fmt={pct} floor={5} />
        </section>
      {/if}
    {:else if tab === "running" || tab === "inrex"}
      <h2>
        {tab === "running" ? t("Running") : t("Conversations in Rex")}
        {#if tab === "inrex" && store.rex}<span class="h-sub">{store.rex.apps ? t("{n} Rex apps connected", { n: store.rex.apps }) : t("no Rex app open")}</span>{/if}
        {@render tip(t("Click a conversation to open it; right-click it to sleep, hibernate or delete it."))}
      </h2>
      {#if store.error}<div class="hint err">{store.error}</div>{/if}
      <section class="list">
        <ConvList groups={lists(tab === "running" ? "running" : "rex")} {onopen} onmenu={(e, c) => (menu = menuAt(e, itemsFor(c)))} />
      </section>
    {/if}
  </div>
  {#if menu}<Menu at={menu} onclose={() => (menu = null)} />{/if}
</dialog>

<style>
  dialog {
    width: 760px;
    height: 560px;
    max-width: calc(100vw - 48px);
    max-height: calc(100vh - 64px);
    padding: 0;
    background: var(--panel);
    color: var(--fg);
    border: 1px solid var(--line-2);
    border-radius: 12px;
    box-shadow: 0 24px 64px #000a;
  }
  dialog[open] {
    display: flex;
  }
  dialog::backdrop {
    background: #0008;
  }
  nav {
    width: 180px;
    flex: none;
    display: flex;
    flex-direction: column;
    gap: 2px;
    padding: 16px 10px 10px;
    background: var(--bg);
    border-right: 1px solid var(--line);
  }
  .title {
    font-size: 15px;
    font-weight: 600;
    padding: 0 10px 12px;
  }
  nav > button {
    text-align: left;
    padding: 7px 10px;
    border: 0;
    border-radius: var(--r-sm);
    background: none;
    color: var(--fg-2);
  }
  nav > button:hover {
    background: var(--hover);
    color: var(--fg);
  }
  nav > button.on {
    background: var(--sel);
    color: var(--fg);
  }
  .about {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    justify-content: space-between;
    gap: 4px;
    padding-left: 10px;
    color: var(--fg-3);
    font-size: 12px;
  }
  .about .btn {
    padding: 4px 8px;
  }
  .about .new,
  b.new {
    color: var(--accent);
  }
  .hero {
    flex-direction: row;
    align-items: center;
    gap: 16px;
  }
  .hero img {
    width: 44px;
    height: 44px;
  }
  .h-name {
    font-size: 17px;
    font-weight: 700;
  }
  .body {
    flex: 1;
    min-width: 0;
    overflow-y: auto;
    padding: 4px 24px 24px;
    position: relative;
  }
  .close {
    position: sticky;
    top: 8px;
    float: right;
    margin-right: -14px;
    padding: 6px;
  }
  h2 {
    font-size: 15px;
    font-weight: 600;
    margin: 18px 0 14px;
  }
  section {
    margin-bottom: 14px;
    padding: 14px 16px;
    display: flex;
    flex-direction: column;
    gap: 12px;
    background: var(--bg);
    border: 1px solid var(--line);
    border-radius: var(--radius);
  }
  .label {
    font-weight: 600;
  }
  .line {
    display: flex;
    align-items: center;
    gap: 8px;
    margin: 0;
  }
  .grow {
    flex: 1;
    min-width: 0;
  }
  .hint {
    color: var(--fg-3);
    font-size: 12px;
    line-height: 1.5;
  }
  nav .sep {
    height: 1px;
    margin: 8px 10px;
    background: var(--line);
  }
  .h-sub {
    margin-left: 8px;
    color: var(--fg-3);
    font-size: 12px;
    font-weight: 400;
  }
  .use {
    width: 100%;
    border-collapse: collapse;
    font-variant-numeric: tabular-nums;
  }
  .use th {
    color: var(--fg-3);
    font-size: 11.5px;
    font-weight: 500;
    text-align: right;
  }
  .use td {
    padding: 3px 0;
    text-align: right;
  }
  .use td:first-child {
    text-align: left;
  }
  .use .key {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .use .key i {
    width: 12px;
    height: 2px;
    border-radius: 1px;
  }
  .use .all td {
    border-top: 1px solid var(--line);
    padding-top: 6px;
    font-weight: 600;
  }
  .use th:not(:first-child),
  .use td:not(:first-child) {
    width: 90px;
  }
  .tip {
    display: inline-flex;
    vertical-align: -2px;
    margin-left: 6px;
    color: var(--fg-3);
    cursor: help;
  }
  .tip:hover {
    color: var(--fg-2);
  }
  dialog:focus {
    outline: none;
  }
  .err {
    margin-bottom: 12px;
    color: var(--error);
  }
  .meta {
    margin-left: 8px;
  }
  .mod-bar {
    margin-bottom: 14px;
  }
  code {
    font-family: var(--mono);
    color: var(--fg-2);
  }
  section.list {
    gap: 0;
    padding: 6px;
    font-size: 13px;
  }
  .num {
    width: 28px;
    text-align: right;
    color: var(--fg-2);
    font-variant-numeric: tabular-nums;
  }
  input[type="range"] {
    width: 180px;
    accent-color: var(--accent);
  }
  .font {
    width: 200px;
  }
  .themes {
    display: grid;
    grid-template-columns: repeat(5, 1fr);
    gap: 10px;
  }
  .theme {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 6px;
    padding: 0;
    border: 0;
    background: none;
    color: var(--fg-2);
    font-size: 12px;
  }
  .theme.on {
    color: var(--fg);
  }
  .preview {
    width: 100%;
    aspect-ratio: 4 / 3;
    display: flex;
    gap: 4px;
    padding: 6px;
    box-sizing: border-box;
    border-radius: 8px;
    outline: 1px solid var(--line-2);
  }
  .theme.on .preview {
    outline: 2px solid var(--accent);
  }
  .preview i {
    display: block;
    height: 3px;
    border-radius: 2px;
  }
  .pv-side {
    width: 30%;
    display: flex;
    flex-direction: column;
    gap: 4px;
    padding-top: 2px;
  }
  .pv-card {
    flex: 1;
    border: 1px solid;
    border-radius: 4px;
    padding: 5px;
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  .pv-card i:last-child {
    width: 60%;
  }
  .swatch {
    width: 22px;
    height: 22px;
    padding: 0;
    border: 0;
    border-radius: 50%;
  }
  .swatch.on {
    outline: 2px solid var(--fg);
    outline-offset: 2px;
  }
  .reset {
    align-self: flex-start;
  }
</style>
