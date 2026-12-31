<script lang="ts">
  // One pane of the main area: its bar (what it shows, where, what can be done to it, and the
  // pane's own buttons: split, maximize, close) and what it shows. A terminal is not
  // drawn here: the page moves it into this pane's stage (Terminal.svelte).
  import { revealItemInDir } from "@tauri-apps/plugin-opener";
  import { store } from "./store.svelte";
  import { prefs } from "./prefs.svelte";
  import ChatView from "./ChatView.svelte";
  import Icon from "./Icon.svelte";
  import Menu, { menuAt, type MenuAt, type MenuItem } from "./Menu.svelte";
  import { t } from "./i18n.svelte";

  /** onproject: open the settings of the conversation's project. */
  let { id, onproject }: { id: string; onproject: (cwd: string) => void } = $props();
  let o = $derived(store.panes[id]);
  let run = $derived(o ? store.runs[o.key] : undefined);
  let view = $derived(o ? store.viewOf(o.key) : "chat");
  let chat = $derived(o ? store.chats[o.key] : undefined);
  let away = $derived(o?.sub ? { where: "sub" as const, state: "idle" as const } : o ? store.away(o.key) : null);
  let status = $derived(o ? store.statusOf(o.key) : "asleep");
  let several = $derived(store.paneCount > 1);
  /** The one Enter goes to: only its button is filled. */
  let front = $derived(store.focus === id);
  let title = $derived(run?.title ?? o?.title ?? "");

  /** A folder as shown in the bar: the home folder as ~. */
  const short = (p: string) => p.replace(/^[A-Za-z]:\\Users\\[^\\]+/, "~").replace(/^\/(Users|home)\/[^/]+/, "~");

  // The bar gives its room to the name: as the pane narrows, the folder goes, then the buttons
  // move into the … menu, the last ones first to come back. Close is always there.
  let width = $state(0);
  type Tool = { icon: "cast" | "shield" | "unshield" | "plug" | "pin" | "refresh" | "moon" | "trash" | "cols" | "rows" | "expand" | "shrink"; name: string; tip: string; on?: boolean; warn?: boolean; action: () => void };
  let tools = $derived.by((): Tool[] => {
    if (!o || o.host || o.sub) return [];
    const key = o.key, bypass = store.bypass[key], keep = store.keep[key];
    if (o.shell) return [{ icon: "trash", name: t("Close terminal"), tip: t("Close this terminal (its Rex tab too)"), action: () => store.closeShell(key) }];
    const out: Tool[] = [];
    if (run?.rex && store.rex?.apps) out.push({ icon: "cast", name: t("Show in Rex"), tip: t("Show in Rex: switch the Rex apps to this terminal too"), action: () => store.showInRexApps(key) });
    // On while this conversation's Claude runs with its permission checks bypassed. Not for a
    // background session: Claude Code started it and keeps its mode.
    if (!store.bg[key])
      out.push({
        icon: bypass ? "unshield" : "shield", warn: bypass, name: bypass ? t("Ask for permission again") : t("Bypass permission checks"),
        tip: bypass ? t("Permission checks bypassed: Claude acts without asking (click to ask again; Claude restarts)") : t("Bypass permission checks: Claude acts without asking (Claude restarts)"),
        action: () => store.toggleBypass(key),
      });
    out.push({ icon: "plug", name: t("Project settings"), tip: t("Project settings: plugins, MCP, skills"), action: () => onproject(o!.cwd) });
    out.push({ icon: "pin", on: keep, name: keep ? t("Stop keeping running") : t("Keep running"), tip: keep ? t("Kept running: won't sleep on its own (click to undo)") : t("Keep running: don't sleep on its own"), action: () => store.toggleKeep(key) });
    if (run || chat?.running) {
      // Claude Code on Windows can't restart itself for an update: this does (store.restart). On
      // once Claude says an update is installed.
      if (!store.bg[key])
        out.push({ icon: "refresh", on: Boolean(run?.update), name: t("Restart Claude Code"), tip: run?.update ? t("Claude Code was updated: restart to use the new version") : t("Restart Claude Code") + " (/restart)", action: () => store.restart(key) });
      out.push({ icon: "moon", name: t("Sleep"), tip: t("Sleep: quit Claude and free its memory (its Rex tab stays); click to pick up again"), action: () => store.sleep(key) });
    }
    return out;
  });
  let splits = $derived<Tool[]>([
    { icon: "cols", name: t("Split left and right"), tip: t("Split left and right"), action: () => store.split(id, "row") },
    { icon: "rows", name: t("Split top and bottom"), tip: t("Split top and bottom"), action: () => store.split(id, "col") },
  ]);
  let zoom = $derived.by((): Tool => {
    const on = store.zoomed === id, name = on ? t("Restore") : t("Maximize this pane");
    return { icon: on ? "shrink" : "expand", name, tip: name, action: () => store.toggleZoom(id) };
  });
  let two = $derived(Boolean(o && !o.host && !o.sub && !o.shell)); // both views, and most of the buttons
  let wide = $derived({ path: width >= (two ? 752 : 480), tools: width >= (two ? 632 : 360), view: width >= 420, splits: width >= 320, zoom: width >= 240 });
  /** The buttons in the bar. The lit shield always is one: that nobody is asked has to stay in sight. */
  let inBar = $derived(wide.tools ? tools : tools.filter((x) => x.warn));
  let menu = $state<MenuAt | null>(null);
  function more(): MenuItem[] {
    const item = (x: Tool): MenuItem => ({ label: x.name, checked: x.on, action: x.action });
    const groups: MenuItem[][] = [
      !wide.view && two ? (["chat", "terminal"] as const).map((v) => ({ label: v === "chat" ? t("Chat") : t("Terminal"), checked: view === v, action: () => store.setView(o!.key, v) })) : [],
      tools.filter((x) => !inBar.includes(x)).map(item),
      [...(wide.splits ? [] : splits), ...(several && !wide.zoom ? [zoom] : [])].map(item),
    ];
    return groups.filter((g) => g.length).flatMap((g, i): MenuItem[] => (i ? ["-", ...g] : g));
  }
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<main class="pane" data-pane={id} class:focused={front && several} bind:clientWidth={width}
  onpointerdowncapture={() => (store.focus = id)} onfocusin={() => (store.focus = id)}>
  <header class="phead">
    {#if o}
      <!-- The state is the light; its words (and where it runs) are in the tooltip, to keep the bar short. -->
      <span class="dot {status}" title={[store.wordOf(o.key), o.sub && t("Subagent"), run?.kind, o.host ? t("On {host}", { host: o.host }) : store.whereText(o.key)].filter(Boolean).join("\n")}></span>
      <span class="title" {title}>{title}</span>
      {#if o.host && wide.zoom}<span class="tag" style:--tint={prefs.p.tints["host:" + o.host]}>{o.host}</span>{/if}
      {#if wide.path}
        {#if o.host}
          <span class="path" title={o.cwd}><bdi>{o.cwd}</bdi></span>
        {:else}
          <button class="btn ghost path" title={t("Open {path} in the file manager", { path: o.cwd })} onclick={() => revealItemInDir(o!.cwd)}><bdi>{short(o.cwd)}</bdi></button>
        {/if}
      {/if}
    {/if}
    <span class="grow"></span>
    {#if two && wide.view}
      <div class="seg">
        <button class:on={view === "chat"} onclick={() => store.setView(o!.key, "chat")}>{t("Chat")}</button>
        <button class:on={view === "terminal"} onclick={() => store.setView(o!.key, "terminal")}>{t("Terminal")}</button>
      </div>
    {/if}
    {#if inBar.length < tools.length || !wide.splits}
      <button class="ib" title={t("More")} aria-label={t("More")} onclick={(e) => (menu = menuAt(e, more()))}><Icon name="more" /></button>
    {/if}
    {#if inBar.length}<div class="btns">{#each inBar as x (x.icon)}{@render button(x)}{/each}</div>{/if}
    <!-- The pane's own buttons: split, maximize, close. -->
    <div class="btns">
      {#if wide.splits}{#each splits as x (x.icon)}{@render button(x)}{/each}{/if}
      {#if several && wide.zoom}{@render button(zoom)}{/if}
      {#if several || o}
        <button class="ib" title={several ? t("Close pane (the conversation keeps running)") : t("Clear pane")} onclick={() => store.closePane(id)}><Icon name="close" /></button>
      {/if}
    </div>
  </header>

  <div class="stage" bind:this={store.stages[id]}>
    {#if o && view === "chat" && chat}
      {#key chat}
        <ChatView {chat} {away} isOpen={() => store.shown(chat!.key) && document.hasFocus()} />
      {/key}
    {:else if o && view === "terminal" && !run && away}
      <div class="center">
        {#if away.where === "rex" && away.rex}
          <span>{t("This conversation runs in Rex")}</span>
          <button class="btn" class:primary={front} onclick={() => store.adopt(o!.key, o!.cwd, o!.title, away!.rex!, away!.state)}>{t("Show its terminal")}</button>
        {:else if away.where === "bg"}
          <span title={t("Claude Code runs it in the background. Roost shows it with claude attach; Sleep stops it, and opening it again starts it.")}>
            {t("Runs in the background (Claude Code)")}
          </span>
          <button class="btn" class:primary={front} onclick={() => store.show(o!.key, o!.cwd, o!.title)}>{t("Show its terminal")}</button>
        {:else}
          <span title={t("Running it in two places at once makes them clash. Close it there, then carry on here; the chat view can follow along meanwhile.")}>
            {t("This conversation is running elsewhere (VS Code or another terminal)")}
          </span>
        {/if}
      </div>
    {:else if o && view === "terminal" && store.launching[o.key]}
      <div class="center"><span class="slow">{t("Starting in Rex…")}</span></div>
    {:else if o?.host && !run && !store.remoteOf(o.key)}
      <div class="center"><span>{store.remotes[o.host]?.online ? t("Its tab is closed") : t("Can't reach it (asleep or offline)")}</span></div>
    {:else if o && view === "terminal" && !run}
      <div class="center">
        {#if !o.shell && !o.host}<span>{store.wordOf(o.key)}</span>{/if}
        <button class="btn" class:primary={front} title="Enter" onclick={() => store.reopen(o!)}>
          {o.host ? t("Show its terminal") : store.useRex ? t("Open in Rex") : o.shell ? t("Open terminal") : t("Resume conversation")}
        </button>
      </div>
    {:else if !o}
      <div class="center">
        <img src="/logo.svg" alt="" />
        <span>{t("Pick a conversation on the left, or click + on a workspace to start a new one")}</span>
      </div>
    {/if}
  </div>
</main>
{#if menu}<Menu at={menu} onclose={() => (menu = null)} />{/if}

{#snippet button(x: Tool)}
  <button class="ib" class:on={x.on} class:warn={x.warn} title={x.tip} aria-label={x.tip} onclick={x.action}><Icon name={x.icon} /></button>
{/snippet}

<style>
  main {
    flex: 1;
    min-width: 0;
    min-height: 0;
    height: 100%;
    display: flex;
    flex-direction: column;
  }
  main.focused {
    outline: 1px solid var(--fg-3);
  }
  header {
    padding: 0 8px 0 16px;
  }
  .title {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-weight: 600;
  }
  /* Gives way before the name does, and from its start: the end says which folder. */
  .path {
    display: block;
    flex: 0 1000 auto;
    min-width: 72px;
    padding: 0 8px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    direction: rtl;
    color: var(--fg-3);
    font-weight: 400;
  }
  .grow {
    flex: 1 0 0;
  }
  .btns {
    flex: none;
    display: flex;
  }
  .warn,
  .warn:hover:not(:disabled) {
    color: var(--error);
  }
  .stage {
    flex: 1;
    position: relative;
    min-height: 0;
  }
  .center {
    position: absolute;
    inset: 0;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 12px;
    padding: 0 24px 40px; /* the bar's height: centred in the whole pane */
    color: var(--fg-2);
    text-align: center;
  }
  .center img {
    width: 56px;
  }
</style>
