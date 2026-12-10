<script lang="ts">
  // The Git tab of the side panel: branch and upstream, the changes (passed in as children),
  // worktrees (start a conversation in one, make one, remove one) and the latest commits.
  import type { Snippet } from "svelte";
  import { gitInfo, gitWorktreeAdd, type GitInfo } from "./api";
  import { store } from "./store.svelte";
  import Icon from "./Icon.svelte";
  import { t } from "./i18n.svelte";

  let { cwd, children }: { cwd: string; children: Snippet } = $props();
  let info = $state<GitInfo | null | undefined>(undefined);
  let adding = $state(false);
  let branch = $state("");
  let busy = $state(false);

  const load = async () => (info = await gitInfo(cwd).catch(() => null));
  $effect(() => {
    load();
    const id = setInterval(() => document.hasFocus() && load(), 5000);
    return () => clearInterval(id);
  });

  /** Make a worktree for the branch typed; `talk`: start a conversation in it right away. */
  async function addWorktree(talk = false) {
    if (!branch.trim()) return;
    busy = true;
    try {
      const path = await gitWorktreeAdd(cwd, branch);
      store.addFolder(path);
      branch = "";
      adding = false;
      await load();
      if (talk) store.newConversation(path);
    } catch (e) {
      store.error = `git worktree: ${e}`;
    } finally {
      busy = false;
    }
  }
  const base = (p: string) => p.split(/[\\/]/).filter(Boolean).pop() ?? p;

  /** Removing one: a first click asks; "dirty" (changes not committed) asks again, then forces. */
  let removing = $state<Record<string, "ask" | "dirty">>({});
  async function remove(path: string) {
    const step = removing[path];
    if (!step) return void (removing = { [path]: "ask" });
    busy = true;
    try {
      const r = await store.removeWorktree(cwd, path, step === "dirty");
      if (r === "dirty") {
        store.error = t("This worktree has changes not committed: click Remove anyway to lose them.");
        return void (removing = { [path]: "dirty" });
      }
      if (r === "busy") store.error = t("Something still runs in this worktree: hibernate its conversations and close its terminals first.");
      removing = {};
      await load();
    } catch (e) {
      store.error = `git worktree: ${e}`;
      removing = {};
    } finally {
      busy = false;
    }
  }
</script>

{#if info === null}
  <div class="note" title={t("Not a git repository: no branches, changes or diffs.")}>{t("Not a git repository")}</div>
{:else if info}
  <div class="branch">
    <Icon name="branch" size={14} />
    <span class="b-name">{info.branch ?? t("(detached HEAD)")}</span>
    {#if info.upstream}
      <span class="sync" title={t("Against {upstream}: {ahead} ahead, {behind} behind", { upstream: info.upstream, ahead: info.ahead, behind: info.behind })}>↑{info.ahead} ↓{info.behind}</span>
    {/if}
    <button class="icon" title={t("Refresh")} onclick={load}><Icon name="refresh" size={13} /></button>
  </div>

  {@render children()}

  <div class="sec">
    {t("Worktrees")} <span class="count">{info.worktrees.length}</span>
    <span class="fill"></span>
    <button class="icon" title={t("New worktree")} onclick={() => (adding = !adding)}><Icon name="plus" size={13} /></button>
  </div>
  {#if adding}
    <form class="add" onsubmit={(e) => (e.preventDefault(), addWorktree(true))}>
      <!-- svelte-ignore a11y_autofocus -->
      <input class="field" bind:value={branch} placeholder={t("Branch name")}
        title={t("Branch name (made from the current commit if it doesn't exist)")} spellcheck="false" autofocus />
      <button class="btn primary" disabled={busy || !branch.trim()}>{busy ? "…" : t("Create and start a conversation")}</button>
      <button type="button" class="btn" disabled={busy || !branch.trim()} onclick={() => addWorktree()}>{t("Create")}</button>
    </form>
  {/if}
  {#each info.worktrees as w, i (w.path)}
    <div class="wt" class:current={w.current} title={w.path}>
      <Icon name="folder" size={13} />
      <span class="wt-name">{base(w.path)}</span>
      <span class="wt-branch">{w.branch ?? t("detached")}</span>
      {#if !w.current}
        <span class="wt-acts">
          <button title={t("Start a new Claude conversation in this worktree")} onclick={() => store.newConversation(w.path)}>{t("New conversation")}</button>
          <button title={t("Add to the workspace list on the left")} onclick={() => store.addFolder(w.path)}>{t("Add to sidebar")}</button>
          {#if i > 0}
            <!-- The first is the repository's own folder: git doesn't remove that one. -->
            <button class="danger" class:asking={removing[w.path]} disabled={busy} onmouseleave={() => removing[w.path] === "ask" && (removing = {})}
              title={t("git worktree remove: the folder goes; the branch and its commits stay")} onclick={() => remove(w.path)}>
              {removing[w.path] === "dirty" ? t("Remove anyway") : removing[w.path] ? t("Click again to remove") : t("Remove")}
            </button>
          {/if}
        </span>
      {:else}
        <span class="here">{t("Current")}</span>
      {/if}
    </div>
  {/each}

  {#if info.log.length}
    <div class="sec">{t("Recent commits")}</div>
    {#each info.log as c (c.hash)}
      <div class="commit" title="{c.hash} {c.subject}">
        <span class="hash">{c.hash}</span>
        <span class="subject">{c.subject}</span>
        <span class="when">{c.when}</span>
      </div>
    {/each}
  {/if}
{/if}

<style>
  .note {
    padding: 8px 6px;
    color: var(--fg-3);
    font-size: 12px;
  }
  .branch {
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 4px 6px 8px;
    color: var(--fg-2);
  }
  .b-name {
    color: var(--fg);
    font-weight: 600;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .sync {
    color: var(--fg-3);
    font-size: 12px;
    font-variant-numeric: tabular-nums;
  }
  .icon {
    margin-left: auto;
    display: grid;
    place-items: center;
    width: 22px;
    height: 22px;
    padding: 0;
    border: 0;
    border-radius: 5px;
    background: none;
    color: var(--fg-3);
  }
  .icon:hover {
    background: var(--hover);
    color: var(--fg);
  }
  .sec {
    display: flex;
    align-items: center;
    gap: 4px;
    margin-top: 10px;
    padding: 4px 6px;
    font-size: 11px;
    font-weight: 700;
    color: var(--fg-2);
    text-transform: uppercase;
    letter-spacing: 0.04em;
  }
  .count {
    background: var(--raised);
    border-radius: 8px;
    padding: 0 6px;
  }
  .fill {
    flex: 1;
  }
  .add {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    padding: 2px 6px 6px;
  }
  .add .field {
    flex: 1 1 100%;
    min-width: 0;
    padding: 4px 8px;
  }
  .wt,
  .commit {
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 4px 6px;
    border-radius: 5px;
    color: var(--fg-2);
    white-space: nowrap;
  }
  .wt:hover,
  .commit:hover {
    background: var(--hover);
  }
  .wt.current {
    color: var(--fg);
  }
  .wt-name {
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .wt-branch {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    color: var(--fg-3);
    font-size: 12px;
  }
  .here {
    color: var(--accent);
    font-size: 11px;
  }
  .wt-acts {
    display: none;
    gap: 2px;
  }
  .wt:hover .wt-acts {
    display: flex;
  }
  .wt-acts button {
    padding: 1px 7px;
    border: 0;
    border-radius: 4px;
    background: var(--raised);
    color: var(--fg-2);
    font-size: 11.5px;
  }
  .wt-acts button:hover {
    color: var(--fg);
  }
  .wt-acts button.danger:hover,
  .wt-acts button.asking {
    color: var(--error);
  }
  /* Asking to remove: keep the buttons up even when the pointer leaves the row. */
  .wt:has(.asking) .wt-acts {
    display: flex;
  }
  .hash {
    font-family: var(--mono);
    font-size: 11.5px;
    color: var(--accent);
  }
  .subject {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .when {
    color: var(--fg-3);
    font-size: 11px;
  }
</style>
