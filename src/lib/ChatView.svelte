<script lang="ts">
  import { tick } from "svelte";
  import { openUrl } from "@tauri-apps/plugin-opener";
  import type { Chat, Block } from "./chat.svelte";
  import { filesFor, showPanel } from "./files.svelte";
  import { highlightBlocks } from "./highlight";
  import { store, type Away } from "./store.svelte";
  import { t } from "./i18n.svelte";
  import { md } from "./markdown";
  import { open as pickFiles } from "@tauri-apps/plugin-dialog";
  import { getCurrentWebview } from "@tauri-apps/api/webview";
  import Icon from "./Icon.svelte";
  import { prefs } from "./prefs.svelte";
  import { fromFiles, fromPaths, type Attachment } from "./attach";

  /** away: Claude runs this conversation outside Roost; then this view only follows along. */
  let { chat, isOpen, away = null }: { chat: Chat; isOpen: () => boolean; away?: Away | null } = $props();
  let text = $state("");
  let list: HTMLDivElement;
  let col: HTMLDivElement;
  let box = $state<HTMLTextAreaElement>();
  let stick = true; // keep following new output while the person is at the bottom
  let att = $state<Attachment[]>([]);
  let dropping = $state(false);
  let root: HTMLDivElement;

  const MODELS = [["fable", "Fable"], ["opus", "Opus"], ["sonnet", "Sonnet"], ["haiku", "Haiku"]];
  const EFFORTS = [["low", "Low effort"], ["medium", "Medium effort"], ["high", "High effort"], ["xhigh", "Extra high effort"], ["max", "Max effort"]];
  /** claude-opus-5-5 → Opus 5.5 */
  function pretty(id: string) {
    const m = id.match(/claude-([a-z]+)-(\d+)(?:-(\d{1,2})(?!\d))?/);
    return m ? `${m[1][0].toUpperCase()}${m[1].slice(1)} ${m[2]}${m[3] ? "." + m[3] : ""}` : id;
  }
  function setOpt(k: "chatModel" | "chatEffort", v: string) {
    prefs.set(k, v);
    const note = t("Takes effect with your next message");
    const last = chat.messages[chat.messages.length - 1];
    if (chat.running && !(last?.role === "note" && (last.blocks[0] as any).text === note)) chat.messages.push({ role: "note", blocks: [{ kind: "text", text: note }] });
  }

  async function add(p: Promise<Attachment[]>) {
    try {
      att.push(...(await p));
      box?.focus();
    } catch (e) {
      chat.error = t("Couldn't attach: {e}", { e: String(e) });
    }
  }
  async function pick() {
    const paths = await pickFiles({ multiple: true });
    if (paths?.length) add(fromPaths(paths));
  }
  function onPaste(e: ClipboardEvent) {
    const images = [...(e.clipboardData?.files ?? [])].filter((f) => f.type.startsWith("image/"));
    if (!images.length) return;
    e.preventDefault();
    add(fromFiles(images));
  }
  // Files dropped on the window come with their paths (the webview's own drop, not the page's).
  $effect(() => {
    const inside = (p: { x: number; y: number }) => {
      const r = root?.getBoundingClientRect(), x = p.x / devicePixelRatio, y = p.y / devicePixelRatio;
      // On screen is enough: while dragging from Explorer, Explorer has the focus, not Roost.
      return Boolean(r && store.shown(chat.key) && !away && x >= r.left && x <= r.right && y >= r.top && y <= r.bottom);
    };
    const off = getCurrentWebview().onDragDropEvent(({ payload: d }) => {
      if (d.type === "over") dropping = inside(d.position);
      else if (d.type === "drop") {
        if (inside(d.position)) add(fromPaths(d.paths));
        dropping = false;
      } else if (d.type === "leave") dropping = false;
    });
    return () => void off.then((f) => f());
  });

  /** Colour the code blocks of a finished reply (not the one still streaming in). */
  function hl(node: HTMLElement, _text: string) {
    highlightBlocks(node);
    return { update: () => highlightBlocks(node) };
  }

  const base = (p: string) => String(p ?? "").split(/[\\/]/).pop();
  /** Claude keeping its part of "Your turn" (Roost's plugin): the panel shows what it says. */
  const listKeeping = (b: Extract<Block, { kind: "tool" }>) => b.name === "Bash" && !b.isError && /^\s*roost (need|later|done|ok|todo|list)\b/.test(b.input?.command ?? "");
  function summary(b: Extract<Block, { kind: "tool" }>) {
    const i = b.input ?? {};
    switch (b.name) {
      case "Bash": case "PowerShell": return i.command;
      case "Read": case "Write": case "Edit": case "MultiEdit": case "NotebookEdit": return base(i.file_path ?? i.notebook_path);
      case "Grep": return `${i.pattern}${i.path ? "  in " + base(i.path) : ""}`;
      case "Glob": return i.pattern;
      case "WebFetch": return i.url;
      case "WebSearch": return i.query;
      case "Task": case "Agent": return i.description;
      case "TodoWrite": return t("{n} items", { n: (i.todos ?? []).length });
      default: return JSON.stringify(i).slice(0, 120);
    }
  }
  /** All of what a tool was given, when its line is opened. */
  function detail(b: Extract<Block, { kind: "tool" }>): string {
    const i = b.input ?? {};
    switch (b.name) {
      case "Write": return i.content ?? "";
      case "Read": return i.file_path ?? "";
      case "Task": case "Agent": return i.prompt ?? i.description ?? "";
      case "TodoWrite": return (i.todos ?? []).map((x: any) => `${x.status === "completed" ? "✓" : " "} ${x.content}`).join("\n");
      case "Bash": case "PowerShell": case "Glob": case "WebSearch": return summary(b) ?? "";
      default: return JSON.stringify(i, null, 2);
    }
  }
  /** The file a tool read or changed, if any. */
  const fileOf = (b: Extract<Block, { kind: "tool" }>): string | undefined =>
    ["Read", "Write", "Edit", "MultiEdit", "NotebookEdit"].includes(b.name) ? b.input?.file_path ?? b.input?.notebook_path : undefined;
  function openFile(e: MouseEvent, b: Extract<Block, { kind: "tool" }>) {
    e.preventDefault(); // don't fold the tool open
    showPanel(true, "files");
    filesFor(chat.cwd).open(fileOf(b)!, b.name !== "Read");
  }
  /** What "Allow for this conversation" would remember, from Claude's permission suggestions. */
  const remembers = (sug: any[] = []) =>
    sug
      .flatMap((x) =>
        x.type === "addRules" || x.type === "replaceRules"
          ? (x.rules ?? []).map((r: any) => (r.ruleContent ? `${r.toolName}(${r.ruleContent})` : r.toolName))
          : x.type === "setMode" ? [t("mode {mode}", { mode: x.mode })]
          : x.type === "addDirectories" ? (x.directories ?? []).map((d: string) => t("folder {path}", { path: d }))
          : [],
      )
      .join(t(", "));
  const clip = (s = "", n = 4000) => (s.length > n ? s.slice(0, n) + "\n… " + t("({n} more characters)", { n: s.length - n }) : s);

  async function earlier() {
    const before = list.scrollHeight;
    stick = false;
    await chat.loadEarlier();
    await tick();
    list.scrollTop += list.scrollHeight - before; // stay on the message that was on top
  }

  // The question the part on screen answers: the last message of the person's that has
  // scrolled out above the top. Shown in one line over the list; a click goes back to it.
  let pinned = $state<HTMLElement | null>(null);
  let pinQueued = false;
  function updatePin() {
    if (pinQueued) return;
    pinQueued = true;
    requestAnimationFrame(() => {
      pinQueued = false;
      if (!list) return;
      const top = list.scrollTop;
      let last: HTMLElement | null = null;
      for (const u of col.querySelectorAll<HTMLElement>(":scope > .user")) {
        if (u.offsetTop + u.offsetHeight > top + 4) break;
        last = u;
      }
      pinned = last;
    });
  }

  function onScroll() {
    stick = list.scrollHeight - list.scrollTop - list.clientHeight < 40;
    updatePin();
  }
  $effect(() => {
    // follow new messages, streamed text and permission cards
    void chat.messages.length, chat.draft, chat.ask, chat.loaded;
    if (stick) tick().then(() => list && (list.scrollTop = list.scrollHeight));
    tick().then(updatePin);
  });

  function send() {
    if ((!text.trim() && !att.length) || chat.busy || away) return;
    // Claude Code has no /restart in chat mode (nor on Windows at all): stop it, and the next
    // message starts the newest Claude Code installed.
    if (/^\/(restart|update)$/.test(text.trim())) {
      chat.stop();
      chat.messages.push({ role: "note", blocks: [{ kind: "text", text: t("Claude Code starts again with your next message") }] });
      text = "";
      return;
    }
    // A new conversation shows up in the list with its title once Claude has saved it.
    if (chat.isNew) for (const ms of [2500, 8000]) setTimeout(() => store.refresh(), ms);
    chat.send(text, isOpen, { model: prefs.p.chatModel, effort: prefs.p.chatEffort, bypass: Boolean(store.bypass[chat.key]) }, att);
    text = "";
    att = [];
    stick = true;
    tick().then(autosize);
  }
  function onKey(e: KeyboardEvent) {
    if (e.key === "Enter" && !e.shiftKey && !e.isComposing) {
      e.preventDefault();
      send();
    }
  }
  function autosize() {
    if (!box) return;
    box.style.height = "auto";
    box.style.height = Math.min(box.scrollHeight, 240) + "px";
    box.style.overflowY = box.scrollHeight > 240 ? "auto" : "hidden";
  }
  // Links open in the browser, not inside the app window.
  function onClick(e: MouseEvent) {
    const a = (e.target as HTMLElement).closest("a");
    if (a?.href) {
      e.preventDefault();
      openUrl(a.href);
    }
  }
  // Only in the focused pane: a pane shown again (after a split, say) must not take the focus.
  $effect(() => {
    if (isOpen() && box && store.paneOf(chat.key) === store.focus) box.focus();
  });
  // The reply streaming in is markdown read again from its start: at most every 100 ms, not on
  // every piece of text (a long reply would get slower and slower).
  let draftHtml = $state("");
  let draftTimer: ReturnType<typeof setTimeout> | undefined;
  $effect(() => {
    if (!chat.draft) return void (clearTimeout(draftTimer), (draftTimer = undefined), (draftHtml = ""));
    draftTimer ??= setTimeout(() => ((draftTimer = undefined), (draftHtml = md(chat.draft))), 100);
  });
</script>

<div class="chat" bind:this={root}>
  {#if pinned}
    <button class="pinbar" title={pinned.textContent} onclick={() => pinned && list.scrollTo({ top: pinned.offsetTop - 36 })}>
      {pinned.textContent}
    </button>
  {/if}
  <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
  <div class="list scroll" bind:this={list} onscroll={onScroll} onclick={onClick}>
    <div class="col" bind:this={col}>
      {#if !chat.loaded}
        <div class="hint slow">{t("Reading the conversation…")}</div>
      {:else if !chat.messages.length && !chat.isNew}
        <div class="hint">{t("This conversation has no messages yet")}</div>
      {/if}
      {#if chat.loaded && chat.earlier > 0}
        <button class="btn earlier" disabled={chat.loadingEarlier} onclick={earlier}>{t("Load earlier messages")}</button>
      {/if}
      {#each chat.messages as m (m)}
        {#if m.role === "user"}
          {@const imgs = m.blocks.filter((b) => b.kind === "image")}
          <div class="user">
            {#if imgs.length}<div class="imgs">{#each imgs as b}<img src={b.src} alt="" />{/each}</div>{/if}
            {#each m.blocks as b}
              {#if b.kind === "text"}<div class="said">{b.text}</div>{:else if b.kind === "file"}<div class="file"><Icon name="files" size={14} />{b.name}</div>{/if}
            {/each}
          </div>
        {:else if m.role === "note"}
          <div class="hint">{(m.blocks[0] as any).text}</div>
        {:else}
          {#each m.blocks as b}
            {#if b.kind === "text"}
              <div class="md" use:hl={b.text}>{@html md(b.text)}</div>
            {:else if b.kind === "thinking"}
              <details class="step"><summary><span class="what">{t("Thinking")}</span></summary><div class="pre words">{b.text}</div></details>
            {:else if b.kind === "tool" && !listKeeping(b)}
              <details class="step" class:err={b.isError}>
                <summary>
                  <span class="what">{b.name}</span>
                  {#if fileOf(b)}
                    <button class="on file" title={t("Open {path} in the file panel", { path: fileOf(b) ?? "" })} onclick={(e) => openFile(e, b)}>{summary(b)}</button>
                  {:else}
                    <span class="on">{summary(b)}</span>
                  {/if}
                  {#if b.result === undefined && chat.busy}<span class="dot working"></span>{/if}
                </summary>
                {#if b.name === "Edit" && b.input?.old_string !== undefined}
                  {@render diff(b.input.old_string, b.input.new_string)}
                {:else}
                  <div class="pre">{clip(detail(b))}</div>
                {/if}
                {#if b.result}<div class="pre result">{clip(b.result)}</div>{/if}
              </details>
            {/if}
          {/each}
        {/if}
      {/each}
      {#if chat.draft}
        <div class="md">{@html draftHtml}</div>
      {:else if chat.busy && !chat.ask}
        <div class="busy"><span class="dot working"></span>{t("Claude is working…")}</div>
      {/if}
      {#if chat.error}<div class="error">{chat.error}</div>{/if}
    </div>
  </div>

  {#if chat.ask}
    {@const a = chat.ask}
    <div class="ask foot">
      <div class="ask-title"><span class="dot blocked"></span><span>{t("Claude wants to use")} <b>{a.tool}</b>{a.description ? `: ${a.description}` : ""}</span></div>
      <div class="ask-what">
        <div class="pre">{clip(a.input?.command ?? a.input?.file_path ?? JSON.stringify(a.input, null, 2), 1500)}</div>
        <!-- What a file tool would write: allowing it blind is how a bad edit gets in. -->
        {#if a.name === "Write" && typeof a.input?.content === "string"}
          <div class="pre">{clip(a.input.content, 3000)}</div>
        {:else if (a.name === "Edit" || a.name === "MultiEdit") && a.input}
          {#each a.input.edits ?? [a.input] as ed}{@render diff(clip(ed.old_string, 1500), clip(ed.new_string, 1500))}{/each}
        {/if}
      </div>
      <div class="ask-btns">
        <button class="btn primary" onclick={() => chat.answer(true)}>{t("Allow")}</button>
        {#if a.suggestions?.length}
          <button class="btn" title={remembers(a.suggestions) ? t("\"Allow for this conversation\" remembers: {rules}", { rules: remembers(a.suggestions) }) : undefined} onclick={() => chat.answer(true, true)}>{t("Allow for this conversation")}</button>
        {/if}
        <button class="btn ghost" onclick={() => chat.answer(false)}>{t("Deny")}</button>
      </div>
    </div>
  {/if}

  {#if away}
    <!-- Claude runs it somewhere else: this view follows along, and says where to answer. -->
    <div class="away foot">
      {#if away.where === "rex"}
        <span class="fill" title={t("This conversation is running in Rex; it shows here read-only.")}>{t("Read-only: running in Rex")}</span>
      {:else if away.where === "bg"}
        <span class="fill" title={t("Claude Code runs it in the background. Roost shows it with claude attach; Sleep stops it, and opening it again starts it.")}>{t("Read-only: running in the background")}</span>
      {:else if away.where === "sub"}
        <span class="fill" title={t("What a subagent did (read-only). It is a helper the conversation sent out, so you can't chat with it on its own.")}>{t("Read-only: a subagent's work")}</span>
      {:else}
        <span class="fill" title={t("This conversation is running elsewhere (VS Code or another terminal); it shows here read-only.")}>{t("Read-only: running elsewhere")}</span>
      {/if}
      {#if away.where === "rex" || away.where === "bg"}<button class="btn" onclick={() => store.setView(chat.key, "terminal")}>{t("Open its terminal")}</button>{/if}
    </div>
  {:else}
    <div class="composer foot" class:dropping>
      {#if att.length}
        <div class="atts">
          {#each att as a, i}
            <span class="att" title={"path" in a ? a.path : a.name}>
              {#if "image" in a}<img src={a.image} alt="" />{:else}<Icon name="files" size={14} />{/if}
              <span class="name">{a.name}</span>
              <button class="ib s" title={t("Remove")} aria-label={t("Remove")} onclick={() => att.splice(i, 1)}><Icon name="close" size={14} /></button>
            </span>
          {/each}
        </div>
      {/if}
      <textarea bind:this={box} bind:value={text} rows="1" placeholder={t("Message Claude")} title={t("Message Claude (Enter to send, Shift+Enter for a new line)")}
        onkeydown={onKey} oninput={autosize} onpaste={onPaste}></textarea>
      <div class="bar">
        <button class="ib" title={t("Attach files or images (or paste or drop them here)")} onclick={pick}><Icon name="plus" /></button>
        <select class="btn ghost" title={t("Model")} value={prefs.p.chatModel} onchange={(e) => setOpt("chatModel", e.currentTarget.value)}>
          <button><selectedcontent></selectedcontent></button>
          <option value="">{chat.model && !prefs.p.chatModel ? pretty(chat.model) : t("Default model")}</option>
          {#each MODELS as [v, n]}<option value={v}>{n}</option>{/each}
        </select>
        <select class="btn ghost" title={t("Effort")} value={prefs.p.chatEffort} onchange={(e) => setOpt("chatEffort", e.currentTarget.value)}>
          <button><selectedcontent></selectedcontent></button>
          <option value="">{t("Default effort")}</option>
          {#each EFFORTS as [v, n]}<option value={v}>{t(n)}</option>{/each}
        </select>
        <span class="fill"></span>
        {#if chat.busy}
          <button class="btn" onclick={() => chat.interrupt()}>{t("Stop")}</button>
        {:else}
          <button class="btn primary" disabled={!text.trim() && !att.length} onclick={send}>{t("Send")}</button>
        {/if}
      </div>
    </div>
  {/if}
</div>

{#snippet diff(was: string, is: string)}
  <div class="pre diff"><div class="del">{was}</div><div class="add">{is}</div></div>
{/snippet}

<style>
  .chat {
    position: absolute;
    inset: 0;
    display: flex;
    flex-direction: column;
  }
  /* One column, as wide as is good to read: 744 px of text. The question, the box to answer in and
     what is pinned on top share its edges; only a step's hover reaches 8 px further out. */
  .list {
    flex: 1;
    position: relative;
    padding-left: 8px; /* as much as the scrollbar takes at the right */
    user-select: text;
  }
  .col {
    box-sizing: border-box;
    max-width: 760px;
    margin: 0 auto;
    padding: 16px 8px 24px;
    font-size: var(--read);
    line-height: 22px;
  }
  .foot {
    flex: none;
    box-sizing: border-box;
    width: min(744px, calc(100% - 32px));
    margin: 8px auto 16px;
    border-radius: var(--radius);
    background: var(--raised);
  }
  .chat > .pinbar {
    padding: 0 max(16px, calc(50% - 372px));
  }
  .col > :global(* + *) {
    margin-top: 12px;
  }
  .earlier {
    display: flex;
    margin: 0 auto;
    font-size: var(--text);
  }
  .user {
    width: fit-content;
    max-width: 85%;
    margin: 0 0 0 auto;
    padding: 8px 12px;
    border-radius: var(--radius);
    background: var(--raised);
  }
  .col > :global(* + .user),
  .col > :global(.user + *) {
    margin-top: 24px;
  }
  .said {
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }
  .file {
    display: flex;
    align-items: center;
    gap: 6px;
    color: var(--fg-2);
  }
  .imgs {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
    margin: 4px 0;
  }
  .imgs img {
    display: block;
    max-width: 180px;
    max-height: 140px;
    border-radius: var(--r-sm);
  }
  /* What Claude did on the way: one quiet line each, opened by a click. Their text starts where
     the reply's does. */
  .step {
    margin-inline: -8px;
    font-size: var(--text);
  }
  .col > :global(.step + .step) {
    margin-top: 0;
  }
  .col > :global(.step + .md),
  .col > :global(.md + .step) {
    margin-top: 6px;
  }
  summary {
    display: flex;
    align-items: center;
    gap: 8px;
    min-height: 28px;
    padding: 0 8px;
    border-radius: var(--r-sm);
    list-style: none;
    cursor: pointer;
  }
  summary::-webkit-details-marker {
    display: none;
  }
  summary:hover {
    background: var(--hover);
  }
  .what {
    flex: none;
    color: var(--fg-2);
  }
  .on {
    min-width: 0;
    padding: 0;
    border: 0;
    background: none;
    color: var(--fg-3);
    font-family: var(--mono);
    font-size: var(--small);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .on.file:hover {
    color: var(--fg);
    text-decoration: underline;
    text-underline-offset: 3px;
  }
  summary > .dot {
    margin-left: auto;
  }
  .err .what {
    color: var(--error);
  }
  .pre {
    max-height: 360px;
    margin: 4px 8px 8px;
    padding: 8px 12px;
    overflow: auto;
    border-radius: var(--r-sm);
    background: var(--bg);
    color: var(--fg-2);
    font-family: var(--mono);
    font-size: var(--small);
    line-height: 18px;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }
  .words {
    font: inherit;
  }
  .diff {
    padding: 0;
  }
  .diff > div {
    padding: 8px 12px;
  }
  .busy {
    display: flex;
    align-items: center;
    gap: 8px;
    color: var(--fg-3);
  }
  .error {
    padding: 8px 12px;
    border-radius: var(--r-sm);
    background: var(--error-bg);
    font-size: var(--text);
    line-height: 18px;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }

  .ask {
    display: flex;
    flex-direction: column;
    gap: 12px;
    padding: 12px;
  }
  .ask-title {
    display: flex;
    align-items: baseline;
    gap: 8px;
  }
  .ask-title b {
    font-weight: 600;
  }
  .ask-what {
    display: flex;
    flex-direction: column;
    gap: 4px;
    max-height: 240px;
    overflow: auto;
  }
  .ask .pre {
    flex: none;
    max-height: none;
    margin: 0;
  }
  .ask-btns {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
  }
  .ask .btn:not(.primary, .ghost),
  .composer .btn:not(.primary, .ghost),
  .away .btn {
    background: var(--line-2);
  }
  .away {
    display: flex;
    align-items: center;
    gap: 8px;
    min-height: 40px;
    padding: 4px 6px 4px 12px;
    color: var(--fg-2);
  }
  .composer {
    container-type: inline-size;
    padding: 4px;
    border: 1px solid transparent;
  }
  .composer:focus-within {
    border-color: var(--line-2);
  }
  .composer.dropping {
    border-color: var(--accent);
    background: color-mix(in srgb, var(--accent) 14%, var(--raised));
  }
  textarea {
    display: block;
    box-sizing: border-box;
    width: 100%;
    max-height: 240px;
    padding: 6px;
    border: 0;
    outline: none;
    resize: none;
    overflow-y: hidden;
    background: none;
    font-size: var(--read);
    line-height: 22px;
  }
  textarea::placeholder {
    color: var(--fg-3);
  }
  .bar {
    display: flex;
    align-items: center;
  }
  @container (max-width: 200px) {
    .bar select {
      display: none;
    }
  }
  .bar select {
    flex: 0 1 auto;
    min-width: 0;
    padding: 0 8px;
  }
  .bar selectedcontent {
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .atts {
    display: flex;
    flex-wrap: wrap;
    gap: 4px;
  }
  .att {
    display: flex;
    align-items: center;
    gap: 6px;
    max-width: 220px;
    height: 32px;
    padding: 0 6px;
    border-radius: var(--r-sm);
    background: var(--line-2);
    color: var(--fg-2);
    font-size: var(--small);
  }
  .att img {
    width: 24px;
    height: 24px;
    object-fit: cover;
    border-radius: var(--r-in);
  }
</style>
