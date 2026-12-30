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
      for (const u of list.querySelectorAll<HTMLElement>(":scope > .user")) {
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
  <div class="list" bind:this={list} onscroll={onScroll} onclick={onClick}>
    {#if !chat.loaded}
      <div class="hint">{t("Reading the conversation…")}</div>
    {:else if !chat.messages.length}
      <div class="hint">{chat.isNew ? t("New conversation: type the first message below") : t("This conversation has no messages yet")}</div>
    {/if}
    {#if chat.loaded && chat.earlier > 0}
      <button class="earlier" disabled={chat.loadingEarlier} onclick={earlier}>
        {chat.loadingEarlier ? t("Loading…") : t("Load earlier messages")}
      </button>
    {/if}
    {#each chat.messages as m (m)}
      {#if m.role === "user"}
        {@const imgs = m.blocks.filter((b) => b.kind === "image")}
        <div class="user">{#if imgs.length}<div class="uimgs">{#each imgs as b}<img src={b.src} alt="" />{/each}</div>{/if}{m.blocks.map((b) => (b.kind === "text" ? b.text : "")).filter(Boolean).join("\n")}</div>
      {:else if m.role === "note"}
        <div class="note">— {(m.blocks[0] as any).text} —</div>
      {:else}
        <div class="assistant">
          {#each m.blocks as b}
            {#if b.kind === "text"}
              <div class="md" use:hl={b.text}>{@html md(b.text)}</div>
            {:else if b.kind === "thinking"}
              <details class="thinking"><summary>{t("Thinking")}</summary><div class="pre">{b.text}</div></details>
            {:else if b.kind === "tool"}
              <details class="tool" class:err={b.isError}>
                <summary>
                  <span class="tname">{b.name}</span>
                  {#if fileOf(b)}
                    <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
                    <span class="tsum file" title={t("Open {path} in the file panel", { path: fileOf(b) ?? "" })} onclick={(e) => openFile(e, b)}>{summary(b)}</span>
                  {:else}
                    <span class="tsum">{summary(b)}</span>
                  {/if}
                  {#if b.result === undefined}<span class="spin">…</span>{/if}
                </summary>
                {#if b.name === "Edit" && b.input?.old_string !== undefined}
                  <div class="diff"><div class="del">{b.input.old_string}</div><div class="add">{b.input.new_string}</div></div>
                {:else if b.name === "Write"}
                  <div class="pre">{clip(b.input?.content, 3000)}</div>
                {:else}
                  <div class="pre">{JSON.stringify(b.input, null, 2)}</div>
                {/if}
                {#if b.result !== undefined}<div class="pre result">{clip(b.result)}</div>{/if}
              </details>
            {/if}
          {/each}
        </div>
      {/if}
    {/each}
    {#if chat.draft}
      <div class="assistant"><div class="md">{@html draftHtml}</div></div>
    {:else if chat.busy && !chat.ask}
      <div class="working">{t("Claude is working…")}</div>
    {/if}
    {#if chat.error}<div class="error">{chat.error}</div>{/if}
  </div>

  {#if chat.ask}
    {@const a = chat.ask}
    <div class="ask">
      <div class="ask-title">{t("Claude wants to use")} <b>{a.tool}</b>{a.description ? `: ${a.description}` : ""}</div>
      <div class="pre ask-input">{clip(a.input?.command ?? a.input?.file_path ?? JSON.stringify(a.input, null, 2), 1500)}</div>
      <!-- What a file tool would write: allowing it blind is how a bad edit gets in. -->
      {#if a.name === "Write" && typeof a.input?.content === "string"}
        <div class="pre ask-input">{clip(a.input.content, 3000)}</div>
      {:else if (a.name === "Edit" || a.name === "MultiEdit") && a.input}
        <div class="ask-edits">
          {#each a.input.edits ?? [a.input] as ed}
            <div class="diff"><div class="del">{clip(ed.old_string, 1500)}</div><div class="add">{clip(ed.new_string, 1500)}</div></div>
          {/each}
        </div>
      {/if}
      <div class="ask-btns">
        <button class="btn primary" onclick={() => chat.answer(true)}>{t("Allow")}</button>
        {#if a.suggestions?.length}<button class="btn" onclick={() => chat.answer(true, true)}>{t("Allow for this conversation")}</button>{/if}
        <button class="btn danger" onclick={() => chat.answer(false)}>{t("Deny")}</button>
      </div>
      {#if a.suggestions?.length && remembers(a.suggestions)}<div class="ask-rule">{t("\"Allow for this conversation\" remembers: {rules}", { rules: remembers(a.suggestions) })}</div>{/if}
    </div>
  {/if}

  {#if away}
    <div class="awaybar">
      {#if away.where === "rex"}
        <span class="away-text" title={t("This conversation is running in Rex; it shows here read-only.")}>{t("Read-only: running in Rex")}</span>
        <button class="btn on" onclick={() => store.setView(chat.key, "terminal")}>{t("Open its terminal")}</button>
      {:else if away.where === "bg"}
        <span class="away-text" title={t("Claude Code runs it in the background. Roost shows it with claude attach; Sleep stops it, and opening it again starts it.")}>{t("Read-only: running in the background")}</span>
        <button class="btn on" onclick={() => store.setView(chat.key, "terminal")}>{t("Open its terminal")}</button>
      {:else if away.where === "sub"}
        <span class="away-text" title={t("What a subagent did (read-only). It is a helper the conversation sent out, so you can't chat with it on its own.")}>{t("Read-only: a subagent's work")}</span>
      {:else}
        <span class="away-text" title={t("This conversation is running elsewhere (VS Code or another terminal); it shows here read-only.")}>{t("Read-only: running elsewhere")}</span>
      {/if}
    </div>
  {/if}
  {#if away?.where !== "sub"}
  <div class="composer" class:dropping>
    {#if att.length}
      <div class="atts">
        {#each att as a, i}
          <span class="att" title={"path" in a ? a.path : a.name}>
            {#if "image" in a}<img src={a.image} alt="" />{:else}<Icon name="files" size={14} />{/if}
            <span class="att-name">{a.name}</span>
            <button title={t("Remove")} onclick={() => att.splice(i, 1)}><Icon name="close" size={12} /></button>
          </span>
        {/each}
      </div>
    {/if}
    <textarea bind:this={box} bind:value={text} rows="1" disabled={Boolean(away)}
      placeholder={away ? t("Reply where it is running") : t("Message Claude")}
      title={away ? undefined : t("Message Claude (Enter to send, Shift+Enter for a new line)")}
      onkeydown={onKey} oninput={autosize} onpaste={onPaste}></textarea>
    <div class="bar">
      <button class="plus" title={t("Attach files or images (or paste or drop them here)")} disabled={Boolean(away)} onclick={pick}><Icon name="plus" size={16} /></button>
      <select class="opt" title={t("Model")} disabled={Boolean(away)} value={prefs.p.chatModel} onchange={(e) => setOpt("chatModel", e.currentTarget.value)}>
        <option value="">{chat.model && !prefs.p.chatModel ? pretty(chat.model) : t("Default model")}</option>
        {#each MODELS as [v, n]}<option value={v}>{n}</option>{/each}
      </select>
      <select class="opt" title={t("Effort")} disabled={Boolean(away)} value={prefs.p.chatEffort} onchange={(e) => setOpt("chatEffort", e.currentTarget.value)}>
        <option value="">{t("Default effort")}</option>
        {#each EFFORTS as [v, n]}<option value={v}>{t(n)}</option>{/each}
      </select>
      <span class="grow"></span>
      {#if chat.busy}
        <button class="btn danger" onclick={() => chat.interrupt()}>{t("Stop")}</button>
      {:else}
        <button class="btn primary" disabled={(!text.trim() && !att.length) || Boolean(away)} onclick={send}>{t("Send")}</button>
      {/if}
    </div>
  </div>
  {/if}
</div>

<style>
  .chat { position: absolute; inset: 0; display: flex; flex-direction: column; }
  .list { flex: 1; overflow-y: auto; padding: 16px 24px; user-select: text; position: relative; }
  .pinbar { padding-left: 24px; }
  .earlier { display: block; margin: 0 auto 8px; background: var(--raised); color: var(--accent); border: 0;
    border-radius: 12px; padding: 3px 14px; font-size: 12px; }
  .hint { color: var(--fg-3); text-align: center; margin-top: 40px; }
  .user { margin: 16px 0 16px auto; max-width: 75%; width: fit-content; background: var(--accent-bg); color: var(--fg);
    padding: 8px 12px; border-radius: 12px 12px 4px 12px; white-space: pre-wrap; word-break: break-word; }
  .note { color: var(--fg-3); text-align: center; margin: 12px 0; font-size: 12px; }
  .assistant { margin: 8px 0; line-height: 1.6; color: var(--fg); }
  .md :global(p) { margin: 6px 0; }
  .md :global(pre) { background: var(--bg); border: 1px solid var(--line); padding: 10px 12px; border-radius: var(--r-sm); overflow-x: auto; }
  .md :global(code) { font-family: var(--mono); font-size: 12.5px; }
  .md :global(:not(pre) > code) { background: var(--raised); padding: 1px 5px; border-radius: 4px; }
  .md :global(a) { color: var(--accent); }
  .md :global(.tok-keyword) { color: #c792ea; }
  .md :global(.tok-string), .md :global(.tok-string2) { color: #c3e88d; }
  .md :global(.tok-number), .md :global(.tok-bool), .md :global(.tok-atom) { color: #f78c6c; }
  .md :global(.tok-comment) { color: #6b6b75; font-style: italic; }
  .md :global(.tok-typeName), .md :global(.tok-className), .md :global(.tok-namespace) { color: #ffcb6b; }
  .md :global(.tok-variableName.tok-definition), .md :global(.tok-macroName) { color: #82aaff; }
  .md :global(.tok-variableName), .md :global(.tok-variableName2), .md :global(.tok-propertyName) { color: #e2e2e6; }
  .md :global(.tok-operator), .md :global(.tok-punctuation) { color: #89ddff; }
  .md :global(.tok-meta), .md :global(.tok-labelName) { color: #c792ea; }
  .md :global(.tok-heading), .md :global(.tok-strong) { color: #82aaff; font-weight: 600; }
  .md :global(.tok-inserted) { color: #c3e88d; }
  .md :global(.tok-deleted), .md :global(.tok-invalid) { color: #f07178; }
  .md :global(.tok-link), .md :global(.tok-url) { color: var(--accent); }
  .md :global(table) { border-collapse: collapse; margin: 8px 0; }
  .md :global(th), .md :global(td) { border: 1px solid var(--line-2); padding: 4px 8px; }
  .md :global(blockquote) { border-left: 3px solid var(--line-2); margin: 6px 0; padding-left: 10px; color: var(--fg-2); }
  details { margin: 4px 0; }
  summary { cursor: pointer; list-style: none; }
  summary::-webkit-details-marker { display: none; }
  .tool summary { display: flex; gap: 8px; align-items: center; padding: 4px 10px; background: var(--raised); border-radius: var(--r-sm);
    font-family: var(--mono); font-size: 12px; width: fit-content; max-width: 100%; box-sizing: border-box; }
  .tool summary:hover { background: var(--sel); }
  .tname { color: var(--accent); flex: none; }
  .tsum { color: var(--fg-2); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .tsum.file { color: var(--fg); text-decoration: underline dotted var(--fg-3); text-underline-offset: 3px; }
  .tsum.file:hover { text-decoration-color: var(--fg-2); }
  .tool.err .tname { color: var(--error); }
  .spin { color: var(--working); animation: pulse 1s steps(3) infinite; }
  .thinking summary { color: var(--fg-3); font-size: 12px; }
  .pre { white-space: pre-wrap; word-break: break-word; font-family: var(--mono); font-size: 12px;
    background: var(--bg); border: 1px solid var(--line); border-radius: var(--r-sm); padding: 8px 10px; margin-top: 4px; max-height: 360px; overflow: auto; color: var(--fg-2); }
  .tool.err .result { color: var(--error); }
  .diff { font-family: var(--mono); font-size: 12px; margin-top: 4px; white-space: pre-wrap; }
  .del { background: var(--error-bg); color: #f5a3a3; padding: 6px 10px; border-radius: var(--r-sm) var(--r-sm) 0 0; }
  .add { background: var(--add-bg); color: #9fe3b5; padding: 6px 10px; border-radius: 0 0 var(--r-sm) var(--r-sm); }
  .working { color: var(--working); margin: 8px 0; animation: pulse 1.2s steps(3) infinite; }
  .error { color: var(--error); background: var(--error-bg); padding: 8px 10px; border-radius: var(--r-sm); margin: 8px 0; white-space: pre-wrap; }
  .ask { margin: 0 16px 8px; border: 1px solid #f2a33a66; border-radius: var(--radius); padding: 12px; background: #f2a33a12; }
  .ask-title { color: #ffd08a; margin-bottom: 4px; }
  .ask-input { max-height: 160px; }
  .ask-edits { max-height: 220px; overflow: auto; }
  .ask-btns { display: flex; gap: 8px; margin-top: 10px; }
  .ask-rule { margin-top: 6px; color: var(--fg-3); font-size: 12px; font-family: var(--mono); word-break: break-all; }
  .awaybar { margin: 0 16px 8px; padding: 7px 12px; border-radius: var(--r-sm);
    background: var(--accent-bg); color: var(--fg-2); font-size: 12.5px; }
  .awaybar :global(b) { color: var(--fg); }
  .awaybar .btn { margin-left: 8px; padding: 2px 10px; }
  .away-text { cursor: help; }
  .composer { display: flex; flex-direction: column; gap: 4px; margin: 0 16px 16px; padding: 8px 8px 6px 12px;
    background: var(--raised); border: 1px solid var(--line-2); border-radius: 12px; }
  .composer:focus-within, .composer.dropping { border-color: var(--accent); }
  .composer.dropping { background: var(--accent-bg); }
  .bar { display: flex; align-items: center; gap: 4px; margin-left: -6px; }
  .grow { flex: 1; }
  .plus { display: grid; place-items: center; width: 28px; height: 28px; border: 0; background: none; border-radius: var(--r-sm); color: var(--fg-2); }
  .plus:hover:not(:disabled), .opt:hover:not(:disabled) { background: var(--sel); color: var(--fg); }
  .opt { field-sizing: content; appearance: none; background: none; border: 0; color: var(--fg-2); font-size: 12px; padding: 4px 8px; border-radius: var(--r-sm); cursor: pointer; outline: none; }
  .opt option { background: var(--raised); color: var(--fg); }
  .atts { display: flex; flex-wrap: wrap; gap: 6px; padding-top: 2px; }
  .att { display: flex; align-items: center; gap: 6px; max-width: 220px; padding: 3px 4px 3px 3px; border: 1px solid var(--line-2); border-radius: var(--r-sm); background: var(--panel); font-size: 12px; color: var(--fg-2); }
  .att img { width: 28px; height: 28px; object-fit: cover; border-radius: 4px; }
  .att :global(svg) { flex: none; }
  .att-name { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .att button { display: grid; place-items: center; width: 18px; height: 18px; border: 0; background: none; border-radius: 4px; color: var(--fg-3); }
  .att button:hover { background: var(--sel); color: var(--fg); }
  .uimgs { display: flex; flex-wrap: wrap; gap: 6px; margin-bottom: 6px; }
  .uimgs img { max-width: 180px; max-height: 140px; border-radius: 6px; display: block; }
  .uimgs:last-child { margin-bottom: 0; }
  textarea { flex: 1; resize: none; background: none; border: 0; padding: 5px 0; font-size: 13.5px; outline: none; max-height: 240px; overflow-y: hidden; line-height: 1.5; }
  textarea::placeholder { color: var(--fg-3); }
  textarea:disabled { opacity: 0.5; }
  .composer .btn { padding: 6px 14px; }
</style>
