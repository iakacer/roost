<script lang="ts">
  // The Git tab of the side panel: branch and upstream, this branch's pull request, the changes
  // (passed in as children), GitHub's open pull requests and issues, worktrees (start a
  // conversation in one, make one, remove one) and the latest commits. A pull request, an issue
  // or a commit opens in a tab below (onopen, GhView.svelte).
  import type { Snippet } from "svelte";
  import { gitInfo, gitWorktreeAdd, ago, type GitInfo } from "./api";
  import { githubFor, checksOverall, checkCounts, labelColor, type Check } from "./github.svelte";
  import { store } from "./store.svelte";
  import Icon from "./Icon.svelte";
  import { t } from "./i18n.svelte";

  let { cwd, children, onopen }: { cwd: string; children: Snippet; onopen: (kind: "pr" | "issue" | "commit", ref: string, name: string) => void } = $props();
  let gh = $derived(githubFor(cwd));
  $effect(() => {
    const g = gh;
    g.load();
    const id = setInterval(() => document.hasFocus() && g.load(), 60_000);
    return () => clearInterval(id);
  });
  /** Folded GitHub lists, remembered. */
  let folded = $state<Record<string, boolean>>(JSON.parse(localStorage.getItem("ghFolded") ?? "{}"));
  const fold = (k: string) => localStorage.setItem("ghFolded", JSON.stringify((folded = { ...folded, [k]: !folded[k] })));
  const REVIEW: Record<string, string> = { APPROVED: "Approved", CHANGES_REQUESTED: "Changes requested", REVIEW_REQUIRED: "Review required" };
  /** "3 passed, 1 failed, 2 running" for a tooltip. */
  function checksText(cs: Check[]) {
    const n = checkCounts(cs);
    return [n.pass && t("{n} passed", { n: n.pass }), n.fail && t("{n} failed", { n: n.fail }), n.wait && t("{n} running", { n: n.wait }), n.skip && t("{n} skipped", { n: n.skip })]
      .filter(Boolean)
      .join(", ");
  }
  const GH_HINT: Record<string, string> = {
    nogh: "Install the GitHub CLI (gh) to see pull requests and issues here",
    auth: "Log in to the GitHub CLI to see pull requests and issues: gh auth login",
  };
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
    <button class="icon" title={t("Refresh")} onclick={() => (load(), gh.load(true))}><Icon name="refresh" size={13} /></button>
  </div>

  {#if gh.branch}
    {@const b = gh.branch}
    {@const ck = checksOverall(b.statusCheckRollup)}
    <button class="pr-card" title={b.title} onclick={() => onopen("pr", String(b.number), `#${b.number}`)}>
      <Icon name="pr" size={13} />
      <span class="pr-num">#{b.number}</span>
      <span class="pr-title">{b.title}</span>
      {#if b.isDraft}<span class="chip">{t("Draft")}</span>{/if}
      {#if b.reviewDecision}<span class="chip {b.reviewDecision.toLowerCase()}">{t(REVIEW[b.reviewDecision] ?? b.reviewDecision)}</span>{/if}
      {#if ck}<span class="ck {ck}" title={checksText(b.statusCheckRollup)}></span>{/if}
    </button>
  {/if}

  {@render children()}

  {#if gh.state === "ok"}
    {#each [["prs", "Pull requests", gh.prs.length], ["issues", "Issues", gh.issues.length]] as const as [k, name, n]}
      <button class="sec fold" onclick={() => fold(k)}>
        <span class="chev" class:open={!folded[k]}><Icon name="chevron" size={11} /></span>{t(name)} <span class="count">{n}</span>
      </button>
      {#if !folded[k]}
        {#if k === "prs"}
          {#each gh.prs as p (p.number)}
            {@const ck = checksOverall(p.statusCheckRollup)}
            <button class="gh-row" title="{p.title}&#10;{p.author?.login} · {p.headRefName}" onclick={() => onopen("pr", String(p.number), `#${p.number}`)}>
              <span class="pr-ic" class:draft={p.isDraft}><Icon name="pr" size={12} /></span>
              <span class="g-num">#{p.number}</span>
              <span class="g-title">{p.title}</span>
              {#if gh.wantsMe(p)}<span class="chip review_required" title={t("Waiting for your review")}>{t("You")}</span>{/if}
              {#if ck}<span class="ck {ck}" title={checksText(p.statusCheckRollup)}></span>{/if}
              <span class="when">{ago(Date.parse(p.updatedAt))}</span>
            </button>
          {:else}
            <div class="note">{t("None")}</div>
          {/each}
        {:else}
          {#each gh.issues as i (i.number)}
            <button class="gh-row" title="{i.title}&#10;{i.author?.login}{i.labels.length ? ' · ' + i.labels.map((l) => l.name).join(', ') : ''}" onclick={() => onopen("issue", String(i.number), `#${i.number}`)}>
              <span class="is-ic"><Icon name="issue" size={12} /></span>
              <span class="g-num">#{i.number}</span>
              <span class="g-title">{i.title}</span>
              {#each i.labels.slice(0, 3) as l}<i class="lbl" style:background={labelColor(l.color)}></i>{/each}
              <span class="when">{ago(Date.parse(i.updatedAt))}</span>
            </button>
          {:else}
            <div class="note">{t("None")}</div>
          {/each}
        {/if}
      {/if}
    {/each}
  {:else if GH_HINT[gh.state]}
    <div class="note">{t(GH_HINT[gh.state])}</div>
  {/if}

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
      <button class="commit" title="{c.hash} {c.subject}" onclick={() => onopen("commit", c.hash, c.hash.slice(0, 7))}>
        <span class="hash">{c.hash}</span>
        <span class="subject">{c.subject}</span>
        <span class="when">{c.when}</span>
      </button>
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
  .commit,
  .gh-row,
  .pr-card {
    display: flex;
    align-items: center;
    gap: 6px;
    width: 100%;
    box-sizing: border-box;
    padding: 4px 6px;
    border: 0;
    border-radius: 5px;
    background: none;
    color: var(--fg-2);
    font: inherit;
    text-align: left;
    white-space: nowrap;
  }
  .wt:hover,
  .commit:hover,
  .gh-row:hover {
    background: var(--hover);
    color: var(--fg);
  }
  /* This branch's pull request, right under the branch. */
  .pr-card {
    margin: -2px 0 4px;
    padding: 6px 8px;
    border: 1px solid var(--line);
    border-radius: var(--r-sm);
    background: var(--raised);
    color: var(--fg);
  }
  .pr-card:hover {
    border-color: var(--line-2);
  }
  .pr-num,
  .g-num {
    color: var(--fg-3);
    font-variant-numeric: tabular-nums;
  }
  .pr-title,
  .g-title {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .pr-ic {
    display: grid;
    color: var(--working);
  }
  .pr-ic.draft {
    color: var(--fg-3);
  }
  .is-ic {
    display: grid;
    color: var(--working);
  }
  .chip {
    flex: none;
    padding: 0 6px;
    border-radius: 8px;
    background: var(--hover);
    color: var(--fg-2);
    font-size: 11px;
  }
  .chip.approved {
    background: color-mix(in srgb, var(--working) 28%, transparent);
    color: var(--fg);
  }
  .chip.changes_requested {
    background: color-mix(in srgb, var(--error) 28%, transparent);
    color: var(--fg);
  }
  .chip.review_required {
    background: color-mix(in srgb, var(--blocked) 26%, transparent);
    color: var(--fg);
  }
  /* All checks in one light: passed, failed, still running. */
  .ck {
    flex: none;
    width: 7px;
    height: 7px;
    border-radius: 50%;
    background: var(--fg-3);
  }
  .ck.pass {
    background: var(--working);
  }
  .ck.fail {
    background: var(--error);
  }
  .ck.wait {
    background: var(--blocked);
  }
  .lbl {
    flex: none;
    width: 6px;
    height: 6px;
    border-radius: 50%;
  }
  .sec.fold {
    width: 100%;
    border: 0;
    background: none;
    text-align: left;
    cursor: pointer;
  }
  .chev {
    display: grid;
    color: var(--fg-3);
    transition: transform 0.12s;
  }
  .chev.open {
    transform: rotate(90deg);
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
