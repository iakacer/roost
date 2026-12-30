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

  /** Two pages of the right-hand panel over one editor: the folder's files, or Git. The lists lie
   *  on the window, what is open under them is a pane. */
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
      { label: t("Show in file manager"), action: () => revealItemInDir(path) },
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
    <button class="item" class:on={!e.dir && files.active === e.path} class:changed={st} style:padding-left="{8 + depth * 16}px" title={e.path}
      onclick={() => (e.dir ? files.toggleDir(e.path) : files.open(e.path))} oncontextmenu={(m) => itemMenu(m, e.path, e.dir)}>
      <span class="fold">{#if e.dir}<span class="chev" class:open={files.expanded[e.path]}><Icon name="chevron" size={14} /></span>{/if}</span>
      <span class="name">{e.name}</span>
      {#if st}<span class="meta" class:conflict={st === "C"} title={word[st] ? t(word[st]) : t("Changes")}>{st}</span>{/if}
    </button>
    {#if e.dir && files.expanded[e.path]}{@render dir(e.path, depth + 1)}{/if}
  {/each}
{/snippet}

{#snippet filesView()}
  {#if found}
    {#each found as path (path)}
      <button class="item" class:on={files.active === path} title={path}
        onclick={() => files.open(path)} oncontextmenu={(m) => itemMenu(m, path)}>
        <span class="file">{baseName(path)}</span>
        <span class="name meta">{parent(path)}</span>
      </button>
    {:else}
      <div class="none">{t("Nothing found")}</div>
    {/each}
  {:else}
    {@render dir(cwd, 0)}
  {/if}
{/snippet}

{#snippet gitView()}
  <GitPanel {cwd} onopen={(kind, ref, name) => files.openView(kind, ref, name)}>
    {#if files.changes?.length}
      <button class="sec" aria-expanded={files.showChanges} onclick={() => (files.showChanges = !files.showChanges)}>
        <span>{t("Changes")}</span><span class="n fill">{files.changes.length}</span><span class="chev" class:open={files.showChanges}><Icon name="chevron" size={14} /></span>
      </button>
      {#if files.showChanges}
        <div class="card">
        {#each files.changes as c (c.path)}
          <button class="item" class:on={files.active === c.path} class:gone={c.status === "D"} disabled={c.status === "D"}
            title="{files.rel(c.path)}&#10;{word[c.status] ? t(word[c.status]) : c.status}" onclick={() => files.open(c.path, true)}
            oncontextmenu={(m) => itemMenu(m, c.path)}>
            <span class="file">{baseName(c.path)}</span>
            <span class="name meta">{parent(c.path)}</span>
            <span class="meta" class:conflict={c.status === "C"}>{c.status}</span>
          </button>
        {/each}
        </div>
      {/if}
    {:else if files.changes}
      <div class="sec">{t("Changes")}</div>
      <div class="none">{t("No changes")}</div>
    {/if}
  </GitPanel>
{/snippet}

<div class="phead">
  <h2>{view === "git" ? "Git" : t("Files")}</h2>
  <button class="btn ghost where" title={t("Open {path} in the file manager", { path: cwd })} onclick={() => revealItemInDir(cwd)}>{baseName(cwd.replace(/[\\/]+$/, "")) || cwd}</button>
</div>
{#if view === "files"}
  <label class="field find">
    <Icon name="search" />
    <input class="fill" placeholder={t("Search files")} bind:value={query} spellcheck="false" onkeydown={(e) => e.key === "Escape" && (query = "")} />
    {#if query}<button class="ib s" title={t("Clear")} aria-label={t("Clear")} onclick={() => (query = "")}><Icon name="close" size={14} /></button>{/if}
  </label>
{/if}
<div class="tree scroll" class:git={view === "git"} class:full={!files.tabs.length} style:height={files.tabs.length ? `${treeH}px` : undefined}>
  {@render (view === "git" ? gitView : filesView)()}
</div>

{#if files.tabs.length}
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div class="splitter y" onpointerdown={dragTree} ondblclick={() => localStorage.setItem("treeH", String((treeH = 260)))} title={t("Drag to change the height, double-click to reset")}></div>
  <div class="pane">
    <div class="phead tabs">
      {#each files.tabs as ft (ft.path)}
        <div class="tab" class:on={ft.path === files.active} title={ft.view ? ft.name : ft.path}>
          <button class="tname" onclick={() => { files.active = ft.path; ft.closing = false; }}>{ft.name}</button>
          {#if ft.closing}
            <button class="discard" onclick={() => files.close(ft.path, true)}>{t("Discard changes?")}</button>
          {:else}
            <button class="ib s" class:dirty={ft.dirty} title={ft.dirty ? t("Not saved") : t("Close")} aria-label={t("Close")} onclick={() => files.close(ft.path)}><Icon name="close" size={14} /></button>
          {/if}
        </div>
      {/each}
      <span class="fill"></span>
      {#if tab && typeof tab.head === "string"}
        <button class="btn ghost" class:on={tab.diff} title={t("Compare with the last commit")} onclick={() => (tab!.diff = !tab!.diff)}>{t("Diff")}</button>
      {/if}
    </div>
    {#if tab?.stale}
      <div class="say">
        <span class="dot blocked"></span>
        <span class="what">{t("The file changed on disk (Claude may have edited it), and you have unsaved changes here.")}</span>
        <span class="do">
          <button class="btn" onclick={() => files.reload(tab!)}>{t("Use the disk version")}</button>
          <button class="btn" onclick={() => files.liveText && files.save(tab!, files.liveText(), true)}>{t("Overwrite with mine")}</button>
        </span>
      </div>
    {:else if tab?.gone}
      <div class="say"><span class="dot blocked"></span><span class="what">{t("This file was deleted on disk. Ctrl+S saves it again.")}</span></div>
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
{#if menu}<Menu at={menu} onclose={() => (menu = null)} />{/if}

<style>
  .phead {
    padding: 0 4px 0 12px;
  }
  .where {
    flex: 0 1 auto;
    min-width: 0;
    display: block;
    padding: 0 8px;
    overflow: hidden;
    text-overflow: ellipsis;
    color: var(--fg-3);
  }
  .find {
    flex: none;
    display: flex;
    align-items: center;
    gap: 8px;
    margin: 8px 8px 8px 0;
    color: var(--fg-3);
  }
  .find input {
    border: 0;
    outline: none;
    background: none;
    color: var(--fg);
  }
  .tree {
    flex: none;
  }
  .tree.git {
    padding-top: 12px;
  }
  .tree.full {
    flex: 1;
    padding-bottom: 16px;
  }
  .fold {
    flex: none;
    width: 16px;
  }
  .fold .chev {
    display: grid;
    width: 14px;
  }
  .item.changed .name {
    color: var(--fg);
  }
  .file {
    overflow: hidden;
    text-overflow: ellipsis;
    color: var(--fg);
  }
  .name.meta {
    flex: 1 1000 0;
  }
  .conflict {
    color: var(--error);
  }
  .gone .file {
    text-decoration: line-through;
  }
  .none {
    padding: 4px 12px;
    color: var(--fg-3);
  }
  .pane {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
  }
  .tabs {
    gap: 4px;
    padding: 0 8px;
    overflow-x: auto;
    scrollbar-width: none;
  }
  .tab {
    flex: none;
    display: flex;
    align-items: center;
    height: 28px;
    padding-right: 4px;
    border-radius: var(--r-sm);
    color: var(--fg-3);
  }
  .tab:hover {
    color: var(--fg);
  }
  .tab.on {
    background: var(--sel);
    color: var(--fg);
  }
  .tname,
  .discard {
    height: 100%;
    padding: 0 4px 0 8px;
    border: 0;
    background: none;
    color: inherit;
  }
  .discard {
    color: var(--error);
  }
  .tab .ib {
    visibility: hidden;
  }
  .tab:hover .ib,
  .tab.on .ib,
  .tab .dirty {
    visibility: visible;
  }
  /* Not saved: a dot in the place of the cross, until the pointer is there. */
  .dirty:not(:hover)::before {
    content: "";
    width: 8px;
    height: 8px;
    border-radius: 50%;
    background: var(--fg-2);
  }
  .dirty:not(:hover) > :global(svg) {
    display: none;
  }
  /* What is up with the open file, and under it what can be done. */
  .say {
    flex: none;
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
    padding: 4px 8px 12px 16px;
    color: var(--fg-2);
  }
  .say .dot {
    margin-top: 5px;
  }
  .say .what {
    width: calc(100% - 16px);
  }
  .do {
    display: flex;
    gap: 8px;
    margin-left: 16px;
  }
  .body {
    flex: 1;
    position: relative;
    min-height: 0;
  }
  .msg {
    padding: 8px 16px;
    color: var(--fg-2);
  }
</style>
