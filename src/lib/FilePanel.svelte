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

  /** Two pages of the right-hand panel over one editor: the folder's files, or Git. */
  let { cwd, view }: { cwd: string; view: "files" | "git" } = $props();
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
    <h2>{view === "git" ? "Git" : t("Files")}</h2>
    <span class="fill"></span>
    <button class="chip" title={t("Open {path} in the file manager", { path: cwd })} onclick={() => revealItemInDir(cwd)}>
      <Icon name="folder" size={12} />{baseName(cwd.replace(/[\\/]+$/, "")) || cwd}
    </button>
  </div>
  <div class="tree" class:full={!files.tabs.length} style:height={files.tabs.length ? `${treeH}px` : undefined}>
    {@render (view === "git" ? gitView : filesView)()}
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
  .head { display: flex; align-items: center; gap: 8px; height: 38px; flex: none; padding: 0 12px; border-bottom: 1px solid var(--line); }
  h2 { margin: 0; font-size: 13px; font-weight: 600; }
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
  .find-wrap { position: sticky; top: -6px; z-index: 1; margin: -6px -6px 6px; padding: 6px 6px 0; background: var(--panel); }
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
