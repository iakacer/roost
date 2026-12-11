<script lang="ts">
  import { filesFor, baseName } from "./files.svelte";
  import { folderKey, fsFind } from "./api";
  import { revealItemInDir } from "@tauri-apps/plugin-opener";
  import Menu, { menuAt, type MenuAt, type MenuItem } from "./Menu.svelte";
  import Editor from "./Editor.svelte";
  import Icon from "./Icon.svelte";
  import GitPanel from "./GitPanel.svelte";
  import GhView from "./GhView.svelte";
  import { drag } from "./drag";
  import { t } from "./i18n.svelte";
  import { mods } from "./mods.svelte";

  /** The panel's two views, as tabs or both at once (side by side, or one over the other).
   *  Drag a view's name to place it: onto a side to split, onto the middle to make tabs. */
  type View = "files" | "git";
  const NAMES: Record<View, string> = { files: "Files", git: "Git" };
  type Lay = { mode: "tabs" | "cols" | "rows"; first: View; ratio: number };
  let view = $state<View>((localStorage.getItem("panelView") as View) ?? "files");
  let lay = $state<Lay>({ mode: "tabs", first: "files", ratio: 0.5, ...JSON.parse(localStorage.getItem("panelLayout") ?? "{}") });
  const pick = (v: View) => localStorage.setItem("panelView", (view = v));
  const saveLay = () => localStorage.setItem("panelLayout", JSON.stringify(lay));
  const other = (v: View): View => (v === "files" ? "git" : "files");

  type Zone = "left" | "right" | "top" | "bottom" | "center";
  let region = $state<HTMLDivElement>();
  let moving = $state<{ what: View; zone: Zone | null } | null>(null);
  let dragged = false;
  function zoneAt(m: PointerEvent): Zone | null {
    const r = region!.getBoundingClientRect();
    const x = (m.clientX - r.left) / r.width, y = (m.clientY - r.top) / r.height;
    if (x < 0 || x > 1 || y < 0 || y > 1) return null;
    return x < 0.3 ? "left" : x > 0.7 ? "right" : y < 0.3 ? "top" : y > 0.7 ? "bottom" : "center";
  }
  function startMove(e: PointerEvent, what: View) {
    if (e.button !== 0) return;
    const [sx, sy] = [e.clientX, e.clientY];
    dragged = false;
    const onMove = (m: PointerEvent) => {
      if (!moving && Math.hypot(m.clientX - sx, m.clientY - sy) < 6) return;
      dragged = true;
      document.body.classList.add("dragging");
      moving = { what, zone: zoneAt(m) };
    };
    const onUp = () => {
      window.removeEventListener("pointermove", onMove);
      document.body.classList.remove("dragging");
      const z = moving?.zone;
      if (z === "center") (lay.mode = "tabs"), pick(what);
      else if (z) {
        lay.mode = z === "left" || z === "right" ? "cols" : "rows";
        lay.first = z === "left" || z === "top" ? what : other(what);
      }
      if (z) saveLay();
      moving = null;
      window.dispatchEvent(new Event("roost-relayout"));
    };
    window.addEventListener("pointermove", onMove);
    window.addEventListener("pointerup", onUp, { once: true });
  }
  const ZONE_WORDS: Record<Zone, string> = { left: "Place left", right: "Place right", top: "Place on top", bottom: "Place below", center: "Make tabs" };
  const dragSplit = (e: PointerEvent) => {
    const box = region!.getBoundingClientRect();
    drag(e, (m) => {
      const r = lay.mode === "cols" ? (m.clientX - box.left) / box.width : (m.clientY - box.top) / box.height;
      lay.ratio = Math.max(0.2, Math.min(0.8, r));
    }, saveLay);
  };

  let { cwd }: { cwd: string } = $props();
  let files = $derived(filesFor(cwd));
  let tab = $derived(files.tab);
  let treeH = $state(Number(localStorage.getItem("treeH")) || 260);

  /** Search: every file under the folder (git's ignore rules apply), not only what is open. */
  let query = $state("");
  let found = $state<string[] | null>(null);
  $effect(() => {
    const q = query.trim();
    if (!q) return void (found = null);
    const timer = setTimeout(() => fsFind(cwd, q).then((r) => query.trim() === q && (found = r)), 120);
    return () => clearTimeout(timer);
  });

  /** Right-click on a file or folder. */
  let menu = $state<MenuAt | null>(null);
  const itemMenu = (e: MouseEvent, path: string, isDir = false) => {
    const items: MenuItem[] = [
      ...(isDir ? [] : [{ label: t("Open"), action: () => files.open(path) } as MenuItem]),
      { label: t("Show in file manager"), icon: "folder", action: () => revealItemInDir(path) },
      "-",
      { label: t("Copy path"), action: () => navigator.clipboard.writeText(path) },
      { label: t("Copy relative path"), action: () => navigator.clipboard.writeText(files.rel(path)) },
    ];
    menu = menuAt(e, items);
  };

  // Up to date while on screen: every 3 s with the window in front, and on coming back to it.
  $effect(() => {
    const f = files;
    f.poll();
    const id = setInterval(() => document.hasFocus() && f.poll(), 3000);
    const onFocus = () => f.poll();
    window.addEventListener("focus", onFocus);
    return () => {
      clearInterval(id);
      window.removeEventListener("focus", onFocus);
    };
  });

  const stOf = (p: string) => files.status[folderKey(p)];
  const parent = (p: string) => {
    const r = files.rel(p);
    return r.slice(0, Math.max(r.lastIndexOf("\\"), r.lastIndexOf("/")) + 1).replace(/[\\/]$/, "");
  };
  const word: Record<string, string> = { M: "Modified", A: "Added file", U: "New file, not tracked by git yet", D: "Deleted", R: "Renamed", C: "Conflict" };

  const dragTree = (e: PointerEvent) => {
    const top = (e.currentTarget as HTMLElement).previousElementSibling!.getBoundingClientRect().top;
    const room = (e.currentTarget as HTMLElement).parentElement!.clientHeight;
    drag(e, (m) => (treeH = Math.max(80, Math.min(m.clientY - top, room - 120))), () => localStorage.setItem("treeH", String(treeH)));
  };
</script>

{#snippet dir(path: string, depth: number)}
  {#each files.children[path] ?? [] as e (e.path)}
    {@const st = stOf(e.path)}
    <button class="row st-{st === '•' ? 'dot' : st}" class:active={!e.dir && files.active === e.path}
      style:padding-left="{6 + depth * 14}px" title={e.path}
      onclick={() => (e.dir ? files.toggleDir(e.path) : files.open(e.path))} oncontextmenu={(m) => itemMenu(m, e.path, e.dir)}>
      <span class="chev" class:open={files.expanded[e.path]}>{#if e.dir}<Icon name="chevron" size={12} />{/if}</span>
      <span class="name">{e.name}</span>
      {#if st}<span class="st">{st}</span>{/if}
    </button>
    {#if e.dir && files.expanded[e.path]}{@render dir(e.path, depth + 1)}{/if}
  {/each}
{/snippet}

{#snippet name(v: View)}
  {t(NAMES[v])}{#if v === "git" && files.changes?.length}<span class="count">{files.changes.length}</span>{/if}
{/snippet}

{#snippet filesView()}
  <div class="find-wrap">
    <label class="find">
      <Icon name="search" size={13} />
      <input placeholder={t("Search files")} bind:value={query} spellcheck="false" onkeydown={(e) => e.key === "Escape" && (query = "")} />
      {#if query}<button title={t("Clear")} onclick={() => (query = "")}><Icon name="close" size={12} /></button>{/if}
    </label>
  </div>
  {#if found}
    {#each found as path (path)}
      <button class="row" class:active={files.active === path} title={path}
        onclick={() => files.open(path)} oncontextmenu={(m) => itemMenu(m, path)}>
        <span class="name">{baseName(path)}</span>
        <span class="dir">{parent(path)}</span>
      </button>
    {:else}
      <div class="note">{t("Nothing found")}</div>
    {/each}
  {:else}
    {@render dir(cwd, 0)}
  {/if}
{/snippet}

{#snippet gitView()}
  <GitPanel {cwd} onopen={(kind, ref, name) => files.openView(kind, ref, name)}>
    {#if files.changes?.length}
      <button class="sec" onclick={() => (files.showChanges = !files.showChanges)}>
        <span class="chev" class:open={files.showChanges}><Icon name="chevron" size={12} /></span>{t("Changes")} <span class="count">{files.changes.length}</span>
      </button>
      {#if files.showChanges}
        {#each files.changes as c (c.path)}
          <button class="row st-{c.status}" class:active={files.active === c.path} disabled={c.status === "D"}
            title="{files.rel(c.path)} · {word[c.status] ? t(word[c.status]) : c.status}" onclick={() => files.open(c.path, true)}
            oncontextmenu={(m) => itemMenu(m, c.path)}>
            <span class="chev"></span>
            <span class="name">{baseName(c.path)}</span>
            <span class="dir">{parent(c.path)}</span>
            <span class="st">{c.status}</span>
          </button>
        {/each}
      {/if}
    {:else if files.changes}
      <div class="note">{t("No changes")}</div>
    {/if}
  </GitPanel>
{/snippet}

<div class="panel">
  <div class="head">
    {#if lay.mode === "tabs"}
      {#each ["files", "git"] as const as v}
        <button class="vtab" class:on={view === v} title={t("Click to switch; drag to a side of the panel to show both")}
          onpointerdown={(e) => startMove(e, v)} onclick={() => !dragged && pick(v)}>
          {@render name(v)}
        </button>
      {/each}
    {:else}
      <!-- Both views on screen: one click back to tabs (dragging a name to the middle does it too). -->
      <button class="vtab merge" title={t("Drag a name to the middle to make tabs")}
        onclick={() => ((lay.mode = "tabs"), saveLay(), window.dispatchEvent(new Event("roost-relayout")))}>{t("Make tabs")}</button>
    {/if}
    <!-- Panels of mods (ModPanel.svelte), shown instead of Files and Git. -->
    {#each mods.panels as p (p.key)}
      <button class="vtab mod" title={p.mod.name} onclick={() => mods.show(p.key)}>{p.panel.title}</button>
    {/each}
    <span class="fill"></span>
    <button class="chip" title={t("Open {path} in the file manager", { path: cwd })} onclick={() => revealItemInDir(cwd)}>
      <Icon name="folder" size={12} />{baseName(cwd.replace(/[\\/]+$/, "")) || cwd}
    </button>
  </div>
  <div class="tree" class:split={lay.mode !== "tabs"} class:full={!files.tabs.length} bind:this={region}
    style:height={files.tabs.length ? `${treeH}px` : undefined}>
    {#if lay.mode === "tabs"}
      {@render (view === "git" ? gitView : filesView)()}
    {:else}
      <div class="halves {lay.mode}">
        {#each [lay.first, other(lay.first)] as v, i (v)}
          {#if i === 1}
            <!-- svelte-ignore a11y_no_static_element_interactions -->
            <div class="splitter" class:y={lay.mode === "rows"} onpointerdown={dragSplit}
              ondblclick={() => ((lay.ratio = 0.5), saveLay())} title={t("Drag to resize, double-click to split evenly")}></div>
          {/if}
          <section style:flex="{i ? 1 - lay.ratio : lay.ratio} 1 0">
            <!-- svelte-ignore a11y_no_static_element_interactions -->
            <div class="sec-head" title={t("Drag to move; drag to the middle to make tabs")} onpointerdown={(e) => startMove(e, v)}>{@render name(v)}</div>
            <div class="sec-body">{@render (v === "git" ? gitView : filesView)()}</div>
          </section>
        {/each}
      </div>
    {/if}
    {#if moving?.zone}
      <div class="drop {moving.zone}"><span>{t(NAMES[moving.what])} · {t(ZONE_WORDS[moving.zone])}</span></div>
    {/if}
  </div>

  {#if files.tabs.length}
    <!-- svelte-ignore a11y_no_static_element_interactions -->
    <div class="splitter y" onpointerdown={dragTree} ondblclick={() => localStorage.setItem("treeH", String((treeH = 260)))} title={t("Drag to change the height, double-click to reset")}></div>
    <div class="area">
      <div class="tabs">
        {#each files.tabs as ft (ft.path)}
          <div class="tab" class:on={ft.path === files.active} title={ft.view ? ft.name : ft.path}>
            <button class="tname" onclick={() => { files.active = ft.path; ft.closing = false; }}>{ft.name}</button>
            {#if ft.closing}
              <button class="discard" onclick={() => files.close(ft.path, true)}>{t("Discard changes?")}</button>
            {:else}
              <button class="x" class:dirty={ft.dirty} title={ft.dirty ? t("Not saved") : t("Close")} onclick={() => files.close(ft.path)}>
                <span class="dotc">●</span><span class="xc">×</span>
              </button>
            {/if}
          </div>
        {/each}
        <span class="fill"></span>
        {#if tab && typeof tab.head === "string"}
          <button class="dbtn" class:on={tab.diff} title={t("Compare with the last commit")} onclick={() => (tab!.diff = !tab!.diff)}>{t("Diff")}</button>
        {/if}
      </div>
      {#if tab?.stale}
        <div class="bar">{t("The file changed on disk (Claude may have edited it), and you have unsaved changes here.")}
          <button onclick={() => files.reload(tab!)}>{t("Use the disk version")}</button>
          <button onclick={() => files.liveText && files.save(tab!, files.liveText(), true)}>{t("Overwrite with mine")}</button>
        </div>
      {:else if tab?.gone}
        <div class="bar">{t("This file was deleted on disk. Ctrl+S saves it again.")}</div>
      {/if}
      <div class="body">
        {#if tab?.error}
          <div class="msg">{tab.error}</div>
        {:else if tab?.view}
          {#key tab.path}<GhView {cwd} view={tab.view} />{/key}
        {:else if tab}
          <Editor {files} {tab} />
        {/if}
      </div>
    </div>
  {/if}
</div>
{#if menu}<Menu at={menu} onclose={() => (menu = null)} />{/if}

<style>
  .panel { position: absolute; inset: 0; display: flex; flex-direction: column; }
  .head { display: flex; align-items: center; gap: 2px; height: 38px; flex: none; padding: 0 12px; border-bottom: 1px solid var(--line); }
  .vtab { display: flex; align-items: center; gap: 6px; padding: 4px 10px; cursor: grab; border-radius: var(--r-sm); color: var(--fg-2); font-weight: 600; }
  .vtab:hover { background: var(--hover); color: var(--fg); }
  .vtab.on { background: var(--raised); color: var(--fg); }
  .vtab.mod,
  .vtab.merge { cursor: pointer; }
  .vtab.merge { padding: 3px 10px; background: var(--raised); font-size: 12px; font-weight: 500; }
  .chip { display: flex; align-items: center; gap: 5px; min-width: 0; padding: 2px 8px; border-radius: 5px; background: var(--raised);
    color: var(--fg-2); font-size: 12px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .chip:hover { color: var(--fg); }
  .find { display: flex; align-items: center; gap: 6px; margin: 0; padding: 0 8px; border-radius: var(--r-sm);
    background: var(--raised); color: var(--fg-3); border: 1px solid transparent; flex: none; }
  .find:focus-within { border-color: var(--accent); }
  .find input { flex: 1; min-width: 0; border: 0; outline: none; background: none; padding: 5px 0; }
  .find input::placeholder { color: var(--fg-3); }
  .find button { display: grid; place-items: center; color: var(--fg-3); }
  .tree { overflow: auto; flex: none; padding: 6px; position: relative; }
  .tree.split { overflow: hidden; padding: 0; display: flex; }
  .halves { flex: 1; min-width: 0; min-height: 0; display: flex; }
  .halves.rows { flex-direction: column; }
  .halves section { min-width: 0; min-height: 0; display: flex; flex-direction: column; }
  .sec-head { flex: none; padding: 6px 10px; font-weight: 600; color: var(--fg-2); cursor: grab; border-bottom: 1px solid var(--line);
    display: flex; align-items: center; gap: 6px; }
  .sec-head:hover { color: var(--fg); }
  .sec-body { flex: 1; min-height: 0; overflow: auto; padding: 6px; }
  .find-wrap { position: sticky; top: -6px; z-index: 1; margin: -6px -6px 6px; padding: 6px 6px 0; background: var(--panel); }
  .drop { position: absolute; z-index: 5; display: grid; place-items: center; pointer-events: none; border-radius: var(--r-sm);
    background: var(--accent-bg); outline: 2px solid var(--accent); outline-offset: -2px; transition: all 0.08s; }
  .drop span { padding: 3px 10px; border-radius: 10px; background: var(--accent); color: var(--on-accent); font-size: 12px; font-weight: 600; }
  .drop.left { inset: 4px 50% 4px 4px; }
  .drop.right { inset: 4px 4px 4px 50%; }
  .drop.top { inset: 4px 4px 50% 4px; }
  .drop.bottom { inset: 50% 4px 4px 4px; }
  .drop.center { inset: 4px; }
  .tree.full { flex: 1; }
  button { background: none; border: 0; text-align: left; }
  .sec, .row { box-sizing: border-box; display: flex; align-items: center; gap: 4px; width: 100%; border-radius: 5px; }
  .sec { padding: 4px 6px; font-size: 11px; font-weight: 700; color: var(--fg-2); text-transform: uppercase; letter-spacing: 0.04em; }
  .count { background: var(--raised); border-radius: 8px; padding: 0 6px; font-weight: 600; }
  .row { padding: 3px 6px; white-space: nowrap; color: var(--fg-2); }
  .row:hover { background: var(--hover); color: var(--fg); }
  .row.active { background: var(--sel); color: var(--fg); }
  .row:disabled { text-decoration: line-through; }
  .chev { width: 12px; flex: none; color: var(--fg-3); transition: transform 0.15s; }
  .chev.open { transform: rotate(90deg); }
  .name { overflow: hidden; text-overflow: ellipsis; }
  .dir { color: var(--fg-3); font-size: 11px; overflow: hidden; text-overflow: ellipsis; flex: 1; min-width: 0; }
  .st { margin-left: auto; padding-left: 6px; font-size: 11px; font-weight: 600; }
  .st-M, .st-M .name { color: #e2c08d; }
  .st-A, .st-U, .st-R, .st-U .name, .st-A .name { color: #73c991; }
  .st-D { color: #e06c5a; }
  .st-C { color: var(--error); }
  .st-dot .st { color: #b0a080; }
  .note { padding: 8px 6px; color: var(--fg-3); font-size: 12px; }
  .splitter.y { border-top: 1px solid var(--line); }
  .area { flex: 1; min-height: 0; display: flex; flex-direction: column; }
  .tabs { display: flex; align-items: center; gap: 2px; flex: none; overflow-x: auto; padding: 4px 6px; border-bottom: 1px solid var(--line); }
  .tabs::-webkit-scrollbar { height: 3px; }
  .tab { display: flex; align-items: center; border-radius: 5px; color: var(--fg-3); flex: none; }
  .tab:hover { color: var(--fg-2); }
  .tab.on { background: var(--raised); color: var(--fg); }
  .tname { padding: 3px 2px 3px 10px; }
  .x { width: 22px; padding: 0; text-align: center; color: var(--fg-3); }
  .x .dotc, .x.dirty:hover .dotc { display: none; }
  .x .xc { visibility: hidden; }
  .x.dirty .dotc { display: inline; }
  .x.dirty .xc { display: none; }
  .x.dirty:hover .xc { display: inline; visibility: visible; }
  .tab:hover .x .xc, .tab.on .x .xc { visibility: visible; }
  .discard { color: var(--error); padding: 0 8px; font-size: 12px; }
  .fill { flex: 1; }
  .dbtn { padding: 2px 10px; border-radius: 5px; font-size: 12px; color: var(--fg-2); }
  .dbtn:hover { background: var(--hover); }
  .dbtn.on { background: var(--accent-bg); color: var(--accent); }
  .bar { flex: none; padding: 6px 10px; background: #f2a33a1a; color: #ffd08a; font-size: 12px; }
  .bar button { margin-left: 8px; padding: 1px 8px; border: 1px solid #f2a33a66; border-radius: 4px; }
  .body { flex: 1; position: relative; min-height: 0; }
  .msg { padding: 20px; color: var(--fg-2); }
</style>
