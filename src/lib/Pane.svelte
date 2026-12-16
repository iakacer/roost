<script lang="ts">
  // One pane of the main area: its bar (what it shows, where, what can be done to it, and the
  // pane's own buttons: split, maximize, close) and what it shows. A terminal is not
  // drawn here: the page moves it into this pane's stage (Terminal.svelte).
  import { revealItemInDir } from "@tauri-apps/plugin-opener";
  import { store, STATUS_WORDS as label } from "./store.svelte";
  import ChatView from "./ChatView.svelte";
  import Icon from "./Icon.svelte";
  import { t } from "./i18n.svelte";

  let { id }: { id: string } = $props();
  let o = $derived(store.panes[id]);
  let run = $derived(o ? store.runs[o.key] : undefined);
  let view = $derived(o ? store.viewOf(o.key) : "chat");
  let chat = $derived(o ? store.chats[o.key] : undefined);
  let away = $derived(o?.sub ? { where: "sub" as const, state: "idle" as const } : o ? store.away(o.key) : null);
  let status = $derived(o ? store.statusOf(o.key) : "asleep");
  let focused = $derived(store.focus === id);
  let several = $derived(store.paneCount > 1);

  /** A folder as shown in the bar: the home folder as ~. */
  const short = (p: string) => p.replace(/^[A-Za-z]:\\Users\\[^\\]+/, "~").replace(/^\/(Users|home)\/[^/]+/, "~");
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<main class="card" data-pane={id} class:focused={focused && several} onpointerdowncapture={() => (store.focus = id)} onfocusin={() => (store.focus = id)}>
  <header>
    {#if o}
      <!-- The state is the dot's colour; its words (and where it runs) are in the tooltip, to keep the bar short. -->
      <span class="dot {status}" title={store.wordOf(o.key) + (o.sub ? " · " + t("Subagent") : "") + (run?.kind ? ` · ${run.kind}` : "") + (o.host ? " · " + t("On {host}", { host: o.host }) : store.whereText(o.key))}></span>
      <span class="h-title" title={run?.title ?? o.title}>{run?.title ?? o.title}</span>
      {#if o.host}
        <span class="h-path" title={o.cwd}>{o.cwd}</span>
      {:else}
        <button class="h-path link" title={t("Open {path} in the file manager", { path: o.cwd })} onclick={() => revealItemInDir(o!.cwd)}>
          <Icon name="folder" size={13} /><span>{short(o.cwd)}</span>
        </button>
      {/if}
    {:else}
      <span class="h-empty">{t("Empty")}</span>
    {/if}
    <span class="grow"></span>
    {#if o && !o.host && !o.sub && !o.shell}
      <div class="seg">
        <button class:on={view === "chat"} onclick={() => store.setView(o!.key, "chat")}>{t("Chat")}</button>
        <button class:on={view === "terminal"} onclick={() => store.setView(o!.key, "terminal")}>{t("Terminal")}</button>
      </div>
      {#if run?.rex && store.rex?.apps}
        <button class="btn ghost ic" title={t("Show in Rex: switch the Rex apps to this terminal too")} onclick={() => store.showInRexApps(o!.key)}><Icon name="cast" size={15} /></button>
      {/if}
      <!-- Lit while this conversation's Claude runs with its permission checks bypassed.
           Not for a background session: Claude Code started it and keeps its mode. -->
      {#if !store.bg[o.key]}
      <button class="btn ghost ic" class:warn={store.bypass[o.key]}
        title={store.bypass[o.key] ? t("Permission checks bypassed: Claude acts without asking (click to ask again; Claude restarts)") : t("Bypass permission checks: Claude acts without asking (Claude restarts)")}
        onclick={() => store.toggleBypass(o!.key)}><Icon name={store.bypass[o.key] ? "unshield" : "shield"} size={15} /></button>
      {/if}
      <button class="btn ghost ic" class:on={store.keep[o.key]} title={store.keep[o.key] ? t("Kept running: won't sleep on its own (click to undo)") : t("Keep running: don't sleep on its own")} onclick={() => store.toggleKeep(o!.key)}>
        <Icon name="pin" size={15} />
      </button>
      {#if run || chat?.running}
        <!-- Claude Code on Windows can't restart itself for an update: this does (store.restart). Lit
             once Claude says an update is installed. -->
        {#if !store.bg[o.key]}
          <button class="btn ghost ic" class:lit={run?.update} title={run?.update ? t("Claude Code was updated: restart to use the new version") : t("Restart Claude Code") + " (/restart)"} onclick={() => store.restart(o!.key)}><Icon name="refresh" size={15} /></button>
        {/if}
        <button class="btn ghost ic" title={t("Sleep: quit Claude and free its memory (its Rex tab stays); click to pick up again")} onclick={() => store.sleep(o!.key)}><Icon name="moon" size={15} /></button>
      {/if}
    {/if}
    {#if o?.shell}
      <button class="btn ghost ic" title={t("Close this terminal (its Rex tab too)")} onclick={() => store.closeShell(o!.key)}><Icon name="close" size={15} /></button>
    {/if}
    <!-- The pane's own buttons: split, maximize, close. -->
    <div class="pane-btns">
      <button title={t("Split left and right")} onclick={() => store.split(id, "row")}><Icon name="cols" size={14} /></button>
      <button title={t("Split top and bottom")} onclick={() => store.split(id, "col")}><Icon name="rows" size={14} /></button>
      {#if several}
        <button title={store.zoomed === id ? t("Restore") : t("Maximize this pane")} onclick={() => store.toggleZoom(id)}>
          <Icon name={store.zoomed === id ? "shrink" : "expand"} size={14} />
        </button>
      {/if}
      {#if several || o}
        <button title={several ? t("Close pane (the conversation keeps running)") : t("Clear pane")} onclick={() => store.closePane(id)}><Icon name="close" size={14} /></button>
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
        <div class="c-title">{o.title}</div>
        {#if away.where === "rex" && away.rex}
          <div class="c-sub">{t("This conversation runs in Rex")} · {label[away.state]}</div>
          <button class="btn primary" onclick={() => store.adopt(o!.key, o!.cwd, o!.title, away!.rex!, away!.state)}>{t("Show its terminal")}</button>
        {:else if away.where === "bg"}
          <div class="c-sub" title={t("Claude Code runs it in the background. Roost shows it with claude attach; Sleep stops it, and opening it again starts it.")}>
            {t("Runs in the background (Claude Code)")} · {label[away.state]}
          </div>
          <button class="btn primary" onclick={() => store.show(o!.key, o!.cwd, o!.title)}>{t("Show its terminal")}</button>
        {:else}
          <div class="c-sub" title={t("Running it in two places at once makes them clash. Close it there, then carry on here; the chat view can follow along meanwhile.")}>
            {t("This conversation is running elsewhere (VS Code or another terminal)")} · {label[away.state]}
          </div>
        {/if}
      </div>
    {:else if o && view === "terminal" && store.launching[o.key]}
      <div class="center"><div class="c-sub">{t("Starting in Rex…")}</div></div>
    {:else if o && view === "terminal" && !run}
      <div class="center">
        <Icon name={o.shell ? "rex" : "moon"} size={26} />
        <div class="c-title">{o.title}</div>
        <div class="c-sub one" title={o.shell ? o.cwd : `${o.cwd}\n${o.key}`}>{o.cwd}</div>
        <button class="btn primary" title="Enter" onclick={() => (o!.shell ? store.showShell(o!.key) : store.show(o!.key, o!.cwd, o!.title))}>
          {store.useRex ? t("Open in Rex") : o.shell ? t("Open terminal") : t("Resume conversation")}
        </button>
      </div>
    {:else if !o}
      <div class="center">
        <img class="c-logo" src="/logo.svg" alt="" />
        <div class="c-sub">{t("Pick a conversation on the left, or click + on a workspace to start a new one")}</div>
      </div>
    {/if}
  </div>
</main>

<style>
  main {
    flex: 1;
    min-width: 0;
    min-height: 0;
    height: 100%;
    box-sizing: border-box;
    display: flex;
    flex-direction: column;
    container-type: inline-size;
  }
  main.focused {
    border-color: color-mix(in srgb, var(--accent) 45%, var(--line));
  }
  header {
    height: 38px;
    flex: none;
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 0 6px 0 14px;
    border-bottom: 1px solid var(--line);
  }
  .grow {
    flex: 1;
  }
  .h-title {
    font-weight: 600;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    min-width: 40px;
    flex: 0 1 auto;
  }
  .h-empty {
    color: var(--fg-3);
  }
  .h-path {
    display: flex;
    align-items: center;
    gap: 5px;
    min-width: 90px;
    flex: 0 1 auto;
    color: var(--fg-3);
    white-space: nowrap;
    overflow: hidden;
  }
  .h-path span,
  span.h-path {
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .h-path.link {
    padding: 2px 6px;
    border: 0;
    border-radius: var(--r-sm);
    background: none;
    font-size: 12.5px;
  }
  .h-path.link:hover {
    background: var(--hover);
    color: var(--fg);
  }
  .ic.warn,
  .ic.warn:hover:not(:disabled) {
    color: var(--blocked);
    background: color-mix(in srgb, var(--blocked) 16%, transparent);
  }
  .ic.lit {
    color: var(--accent);
    background: var(--accent-bg);
  }
  .ic {
    width: 28px;
    height: 28px;
    padding: 0;
    justify-content: center;
  }
  .pane-btns {
    display: flex;
    gap: 1px;
    padding-left: 4px;
    margin-left: 2px;
    border-left: 1px solid var(--line);
  }
  .pane-btns button {
    display: grid;
    place-items: center;
    width: 26px;
    height: 26px;
    padding: 0;
    border: 0;
    border-radius: var(--r-sm);
    background: none;
    color: var(--fg-3);
  }
  .pane-btns button:hover {
    background: var(--hover);
    color: var(--fg);
  }
  /* A narrower pane drops the state words first (the dot says it), then the folder: the name
     stays. */
  @container (max-width: 860px) {
    .h-state {
      display: none;
    }
  }
  @container (max-width: 420px) {
    .h-path {
      display: none;
    }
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
    gap: 8px;
    color: var(--fg-3);
    text-align: center;
    padding: 0 24px;
  }
  .c-title {
    font-size: 16px;
    font-weight: 600;
    color: var(--fg);
  }
  .c-sub {
    color: var(--fg-2);
  }
  .c-sub.one {
    max-width: 100%;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .center :global(.btn.primary) {
    margin-top: 8px;
  }
  .c-logo {
    width: 96px;
    margin-bottom: 8px;
    opacity: 0.9;
  }
</style>
