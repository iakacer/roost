<script lang="ts">
  // The Git page of the side panel: branch and upstream, this branch's pull request, the changes
  // (passed in as children), GitHub's open pull requests and issues, worktrees (start a
  // conversation in one, make one, remove one) and the latest commits. A pull request, an issue
  // or a commit opens in a tab below (onopen, GhView.svelte).
  import type { Snippet } from "svelte";
  import { gitInfo, gitWorktreeAdd, ago, type GitInfo } from "./api";
  import { githubFor, checksOverall, checkCounts, type Check } from "./github.svelte";
  import Menu, { menuAt, type MenuAt } from "./Menu.svelte";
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

  /** Its form opens at the end of a list scrolled further up: into sight, ready to type. */
  function ready(form: HTMLFormElement) {
    form.querySelector("input")!.focus({ preventScroll: true });
    form.scrollIntoView({ block: "nearest" });
  }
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

  /** What can be done with another worktree. Removing one asks first; with changes not committed
   *  git refuses, and the next time it is "Remove anyway". */
  let menu = $state<MenuAt | null>(null);
  let dirty = $state("");
  const wtMenu = (e: MouseEvent, path: string, own: boolean) =>
    (menu = menuAt(e, [
      { label: t("New conversation"), action: () => store.newConversation(path) },
      { label: t("Add to sidebar"), action: () => store.addFolder(path) },
      // The first is the repository's own folder: git doesn't remove that one.
      ...(own ? [] : ["-" as const, { label: dirty === path ? t("Remove anyway") : t("Remove"), hint: t("the branch stays"), danger: true, confirm: t("Click again to remove"), action: () => remove(path) }]),
    ]));
  async function remove(path: string) {
    busy = true;
    try {
      const r = await store.removeWorktree(cwd, path, dirty === path);
      dirty = r === "dirty" ? path : "";
      if (r === "dirty") store.error = t("This worktree has changes not committed: click Remove anyway to lose them.");
      else if (r === "busy") store.error = t("Something still runs in this worktree: hibernate its conversations and close its terminals first.");
      else await load();
    } catch (e) {
      store.error = `git worktree: ${e}`;
    } finally {
      busy = false;
    }
  }
</script>

{#snippet checks(cs: Check[])}
  {@const all = checksOverall(cs)}
  {#if all}<span class="checks {all}" title={checksText(cs)}><Icon name={all === "fail" ? "close" : all === "wait" ? "clock" : "check"} size={14} /></span>{/if}
{/snippet}

{#if info === null}
  <div class="none" title={t("Not a git repository: no branches, changes or diffs.")}>{t("Not a git repository")}</div>
{:else if info}
  <div class="card">
  <div class="branch">
    <Icon name="branch" />
    <b>{info.branch ?? t("(detached HEAD)")}</b>
    {#if info.upstream && (info.ahead || info.behind)}
      <span class="meta" title={t("Against {upstream}: {ahead} ahead, {behind} behind", { upstream: info.upstream, ahead: info.ahead, behind: info.behind })}>{info.ahead ? `↑${info.ahead}` : ""} {info.behind ? `↓${info.behind}` : ""}</span>
    {/if}
    <span class="fill"></span>
    <button class="ib s" title={t("Refresh")} aria-label={t("Refresh")} onclick={() => (load(), gh.load(true))}><Icon name="refresh" size={14} /></button>
  </div>

  {#if gh.branch}
    {@const b = gh.branch}
    <!-- This branch's pull request. -->
    <button class="item" title={b.title} onclick={() => onopen("pr", String(b.number), `#${b.number}`)}>
      <span class="ic"><Icon name="pr" /></span>
      <span class="name"><span class="num">#{b.number}</span> {b.title}</span>
      {#if b.isDraft}<span class="meta">{t("Draft")}</span>{/if}
      {#if b.reviewDecision}<span class="meta" class:bad={b.reviewDecision === "CHANGES_REQUESTED"}>{t(REVIEW[b.reviewDecision] ?? b.reviewDecision)}</span>{/if}
      {@render checks(b.statusCheckRollup)}
    </button>
  {/if}
  </div>

  {@render children()}

  {#if gh.state === "ok"}
    {#each [["prs", "Pull requests", gh.prs.length], ["issues", "Issues", gh.issues.length]] as const as [k, name, n]}
      <button class="sec" aria-expanded={!folded[k]} onclick={() => fold(k)}>
        <span>{t(name)}</span><span class="n fill">{n}</span><span class="chev" class:open={!folded[k]}><Icon name="chevron" size={14} /></span>
      </button>
      {#if !folded[k]}
        <div class="card">
        {#if k === "prs"}
          {#each gh.prs as p (p.number)}
            <button class="item" class:draft={p.isDraft} title="{p.title}&#10;{p.author?.login}, {p.headRefName}{p.isDraft ? `, ${t('Draft')}` : ''}" onclick={() => onopen("pr", String(p.number), `#${p.number}`)}>
              <span class="num">#{p.number}</span>
              <span class="name">{p.title}</span>
              {@render checks(p.statusCheckRollup)}
              <span class="meta">{ago(Date.parse(p.updatedAt))}</span>
              {#if gh.wantsMe(p)}<span class="dot blocked" title={t("Waiting for your review")}></span>{/if}
            </button>
          {:else}
            <div class="none">{t("None")}</div>
          {/each}
        {:else}
          {#each gh.issues as i (i.number)}
            {@const labels = i.labels.map((l) => l.name).join(", ")}
            <button class="item" title="{i.title}&#10;{i.author?.login}{labels ? `, ${labels}` : ''}" onclick={() => onopen("issue", String(i.number), `#${i.number}`)}>
              <span class="num">#{i.number}</span>
              <span class="name">{i.title}</span>
              {#if labels}<span class="meta labels">{labels}</span>{/if}
              <span class="meta">{ago(Date.parse(i.updatedAt))}</span>
            </button>
          {:else}
            <div class="none">{t("None")}</div>
          {/each}
        {/if}
        </div>
      {/if}
    {/each}
  {:else if GH_HINT[gh.state]}
    <div class="none gh">{t(GH_HINT[gh.state])}</div>
  {/if}

  <div class="sec">
    <span class="fill">{t("Worktrees")}</span>
    <button class="ib s" class:on={adding} title={t("New worktree")} aria-label={t("New worktree")} onclick={() => (adding = !adding)}><Icon name="plus" size={14} /></button>
  </div>
  {#if adding}
    <form class="add-wt" use:ready onsubmit={(e) => (e.preventDefault(), addWorktree(true))}>
      <input class="field" bind:value={branch} placeholder={t("Branch name")}
        title={t("Branch name (made from the current commit if it doesn't exist)")} spellcheck="false" />
      <button class="btn primary" disabled={busy || !branch.trim()}>{t("Create and start a conversation")}</button>
      <button type="button" class="btn" disabled={busy || !branch.trim()} onclick={() => addWorktree()}>{t("Create")}</button>
    </form>
  {/if}
  {#if info.worktrees.length > 1}
    <div class="card">
    {#each info.worktrees as w, i (w.path)}
      <button class="item" title={w.path} disabled={busy || w.current} onclick={(e) => wtMenu(e, w.path, i === 0)} oncontextmenu={(e) => wtMenu(e, w.path, i === 0)}>
        <span class="file">{base(w.path)}</span>
        <span class="name meta">{w.branch ?? t("detached")}</span>
        {#if w.current}<span class="meta">{t("Current")}</span>{:else}<span class="ic"><Icon name="more" /></span>{/if}
      </button>
    {/each}
    </div>
  {/if}

  {#if info.log.length}
    <div class="sec">{t("Recent commits")}</div>
    <div class="card">
    {#each info.log as c (c.hash)}
      <button class="item" title="{c.hash} {c.subject}" onclick={() => onopen("commit", c.hash, c.hash.slice(0, 7))}>
        <span class="num hash">{c.hash}</span>
        <span class="name">{c.subject}</span>
        <span class="meta">{ago(c.when * 1000)}</span>
      </button>
    {/each}
    </div>
  {/if}
{/if}
{#if menu}<Menu at={menu} onclose={() => (menu = null)} />{/if}

<style>
  .none {
    padding: 5px 8px;
    color: var(--fg-3);
  }
  .none.gh {
    margin-top: 16px;
    padding: 0 12px;
  }
  .branch {
    display: flex;
    align-items: center;
    gap: 8px;
    min-height: var(--row);
    padding: 0 8px;
  }
  /* Their icons end where the arrows and the times do. */
  .branch .ib,
  .sec .ib {
    margin-right: -3px;
  }
  .branch > :global(svg),
  .ic,
  .num {
    flex: none;
    color: var(--fg-3);
    font-variant-numeric: tabular-nums;
  }
  b {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-weight: 600;
  }
  .hash {
    font-family: var(--mono);
    font-size: var(--small);
  }
  .draft .name {
    color: var(--fg-3);
  }
  .checks {
    flex: none;
    color: var(--fg-3);
  }
  .checks.fail,
  .bad {
    color: var(--error);
  }
  .labels {
    flex: 0 1 auto;
    max-width: 30%;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .file {
    overflow: hidden;
    text-overflow: ellipsis;
    color: var(--fg);
  }
  .name.meta {
    flex: 1 1000 0;
  }
  .item:disabled {
    opacity: 1;
    background: none;
  }
  .add-wt {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
    padding: 4px 8px 8px;
  }
  .add-wt .field {
    flex: 1 1 100%;
    min-width: 0;
  }
</style>
