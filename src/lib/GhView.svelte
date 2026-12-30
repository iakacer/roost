<script lang="ts">
  // A pull request, an issue or a commit, in a tab of the side panel's pane. Read only:
  // "Open on GitHub" goes to the browser. What comes from GitHub is untrusted: markdown goes
  // through md() (sanitized, nothing loads from the network), the rest shows as plain text.
  import { untrack } from "svelte";
  import { openUrl } from "@tauri-apps/plugin-opener";
  import { ghRead, gitShow, ago } from "./api";
  import { md } from "./markdown";
  import { checkState, checkCounts, labelColor, type Pr, type Issue, type Check } from "./github.svelte";
  import Icon from "./Icon.svelte";
  import { t } from "./i18n.svelte";

  let { cwd, view }: { cwd: string; view: { kind: "pr" | "issue" | "commit"; ref: string } } = $props();

  type Commit = { hash: string; author: string; date: string; subject: string; body: string };
  type FileDiff = { path: string; lines: string[]; add: number; del: number };
  let pr = $state<Pr | null>(null);
  let issue = $state<Issue | null>(null);
  let commit = $state<Commit | null>(null);
  /** The commit's patch, or the pull request's diff once a file is opened. */
  let patch = $state<string | null>(null);
  let error = $state("");
  let loading = $state(false);
  let shown = $state<Record<string, boolean>>({});

  async function load() {
    loading = true;
    error = "";
    try {
      if (view.kind === "pr") {
        pr = await ghRead<Pr>(cwd, "pr", Number(view.ref));
        if (patch !== null) patch = await ghRead<string>(cwd, "prdiff", Number(view.ref));
      } else if (view.kind === "issue") {
        issue = await ghRead<Issue>(cwd, "issue", Number(view.ref));
      } else {
        const out = await gitShow(cwd, view.ref);
        const at = out.indexOf("\0");
        const [hash, author, date, ...msg] = out.slice(0, at).split("\n");
        const text = msg.join("\n").trim();
        const [subject, ...rest] = text.split("\n");
        commit = { hash, author, date, subject, body: rest.join("\n").trim() };
        patch = out.slice(at + 1).replace(/^\n+/, "");
        // A small commit opens with every file shown.
        const all = split(patch);
        if (all.reduce((n, f) => n + f.lines.length, 0) < 400) shown = Object.fromEntries(all.map((f) => [f.path, true]));
      }
    } catch (e) {
      error = String(e);
    } finally {
      loading = false;
    }
  }
  $effect(() => {
    void view.kind, view.ref;
    untrack(load);
  });

  /** A unified diff, file by file (from `diff --git`), each from its first hunk. */
  function split(p: string): FileDiff[] {
    const out: FileDiff[] = [];
    for (const chunk of p.split(/^(?=diff --git )/m)) {
      if (!chunk.startsWith("diff --git ")) continue;
      const lines = chunk.replace(/\n$/, "").split("\n");
      const path = lines[0].match(/ b\/(.+)$/)?.[1] ?? lines[0].slice(11);
      const first = lines.findIndex((l) => l.startsWith("@@"));
      const body = first < 0 ? [] : lines.slice(first);
      let add = 0, del = 0;
      for (const l of body) l[0] === "+" ? add++ : l[0] === "-" && del++;
      out.push({ path, lines: body, add, del });
    }
    return out;
  }
  let diffs = $derived(patch ? split(patch) : []);
  const diffOf = (path: string) => diffs.find((d) => d.path === path);

  async function toggle(path: string) {
    shown[path] = !shown[path];
    if (view.kind === "pr" && shown[path] && patch === null) {
      try {
        patch = await ghRead<string>(cwd, "prdiff", Number(view.ref));
      } catch (e) {
        error = String(e);
      }
    }
  }

  /** Comments and reviews, oldest first. */
  let talk = $derived.by(() => {
    const out: { who: string; when: string; body: string; state: string }[] = [];
    if (view.kind === "pr" && pr) {
      for (const c of pr.comments) out.push({ who: c.author?.login ?? "", when: c.createdAt, body: c.body, state: "" });
      for (const r of pr.reviews) if (r.body || r.state !== "COMMENTED") out.push({ who: r.author?.login ?? "", when: r.submittedAt, body: r.body, state: r.state });
    } else if (view.kind === "issue" && issue) {
      for (const c of issue.comments) out.push({ who: c.author?.login ?? "", when: c.createdAt, body: c.body, state: "" });
    }
    return out.sort((a, b) => Date.parse(a.when) - Date.parse(b.when));
  });

  const REVIEW: Record<string, string> = { APPROVED: "Approved", CHANGES_REQUESTED: "Changes requested", REVIEW_REQUIRED: "Review required", COMMENTED: "Commented", DISMISSED: "Dismissed" };
  const stateOf = (s: string, draft = false) => (draft ? "draft" : s.toLowerCase());
  const STATE: Record<string, string> = { open: "state: open", draft: "Draft", merged: "Merged", closed: "Closed" };
  /** Failed and running checks show; the rest fold under the summary. */
  let allChecks = $state(false);
  const ORDER = ["fail", "wait", "pass", "skip"];
  function checksText(cs: Check[]) {
    const n = checkCounts(cs);
    return [n.fail && t("{n} failed", { n: n.fail }), n.wait && t("{n} running", { n: n.wait }), n.pass && t("{n} passed", { n: n.pass }), n.skip && t("{n} skipped", { n: n.skip })]
      .filter(Boolean)
      .join(", ");
  }
  const checkName = (c: Check) => [c.workflowName, c.name ?? c.context].filter(Boolean).join(" / ");
  const ERR: Record<string, string> = { nogh: "Install the GitHub CLI (gh) to see GitHub here", auth: "Log in to the GitHub CLI: gh auth login" };

  let url = $derived(view.kind === "pr" ? pr?.url : view.kind === "issue" ? issue?.url : undefined);

  // Links open in the browser, not inside the app window.
  function onClick(e: MouseEvent) {
    const a = (e.target as HTMLElement).closest("a");
    if (a?.href) {
      e.preventDefault();
      if (/^https?:/.test(a.href)) openUrl(a.href);
    }
  }
</script>

{#snippet diff(f: FileDiff | undefined)}
  {#if !f}
    <div class="hint slow">{t("Loading…")}</div>
  {:else if !f.lines.length}
    <div class="hint">{t("No text changes (binary, or only renamed)")}</div>
  {:else}
    <pre class="diff">{#each f.lines as l}<span class:add={l[0] === "+"} class:del={l[0] === "-"} class:hunk={l.startsWith("@@")}>{l || " "}</span>{/each}</pre>
  {/if}
{/snippet}

{#snippet fileRow(path: string, add: number, del: number, f: FileDiff | undefined)}
  <button class="item" onclick={() => toggle(path)} title={path} aria-expanded={Boolean(shown[path])}>
    <span class="chev" class:open={shown[path]}><Icon name="chevron" size={14} /></span>
    <span class="name path"><bdi>{path}</bdi></span>
    <span class="meta n-add">{add ? `+${add}` : ""}</span><span class="meta n-del">{del ? `−${del}` : ""}</span>
  </button>
  {#if shown[path]}{@render diff(f)}{/if}
{/snippet}

{#snippet body(text: string)}
  {#if text.trim()}
    <div class="md">{@html md(text)}</div>
  {:else}
    <div class="hint">{t("No description")}</div>
  {/if}
{/snippet}

{#snippet labels(list: { name: string; color: string }[])}
  {#if list.length}<div class="facts">{#each list as l}<span class="tag" style:--tint={labelColor(l.color)}>{l.name}</span>{/each}</div>{/if}
{/snippet}

<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
<div class="gv scroll" onclick={onClick}>
  <div class="head">
    <h2>{view.kind === "pr" ? pr?.title : view.kind === "issue" ? issue?.title : commit?.subject}</h2>
    <button class="ib" title={t("Refresh")} aria-label={t("Refresh")} disabled={loading} onclick={load}><Icon name="refresh" /></button>
    {#if url}<button class="btn" onclick={() => openUrl(url!)}>{t("Open on GitHub")}</button>{/if}
  </div>
  {#if error}<div class="err">{ERR[error] ? t(ERR[error]) : error}</div>{:else if loading && !pr && !issue && !commit}<div class="hint slow">{t("Loading…")}</div>{/if}

  {#if view.kind === "pr" && pr}
    <div class="facts">
      <b>{t(STATE[stateOf(pr.state, pr.isDraft)] ?? pr.state)}</b>
      <span>#{pr.number}</span>
      <span>{pr.author?.login}</span>
      <span class="ref" title="{pr.headRefName} → {pr.baseRefName}">{pr.headRefName} → {pr.baseRefName}</span>
      {#if pr.reviewDecision}<span class:bad={pr.reviewDecision === "CHANGES_REQUESTED"}>{t(REVIEW[pr.reviewDecision] ?? pr.reviewDecision)}</span>{/if}
    </div>
    {@render labels(pr.labels)}
    <div class="text">{@render body(pr.body)}</div>

    {#if pr.statusCheckRollup?.length}
      {@const sorted = [...pr.statusCheckRollup].sort((a, b) => ORDER.indexOf(checkState(a)) - ORDER.indexOf(checkState(b)))}
      {@const urgent = sorted.filter((c) => ["fail", "wait"].includes(checkState(c)))}
      <button class="sec" aria-expanded={allChecks} onclick={() => (allChecks = !allChecks)}>
        <span class="fill">{t("Checks")}</span><span class="n">{checksText(pr.statusCheckRollup)}</span><span class="chev" class:open={allChecks}><Icon name="chevron" size={14} /></span>
      </button>
      {#each allChecks ? sorted : urgent as c}
        {@const s = checkState(c)}
        <a class="item" href={c.detailsUrl ?? c.targetUrl ?? pr.url} title={checkName(c)}>
          <span class="ck" class:bad={s === "fail"}><Icon name={s === "fail" ? "close" : s === "wait" ? "clock" : "check"} size={14} /></span>
          <span class="name">{checkName(c)}</span>
        </a>
      {/each}
    {/if}

    <div class="sec"><span class="fill">{t("Files changed")}</span><span class="n">{pr.files.length}</span></div>
    {#each pr.files as f (f.path)}
      {@render fileRow(f.path, f.additions, f.deletions, patch === null ? undefined : diffOf(f.path))}
    {/each}
  {:else if view.kind === "issue" && issue}
    <div class="facts">
      <b>{t(STATE[stateOf(issue.state)] ?? issue.state)}</b>
      <span>#{issue.number}</span>
      <span>{issue.author?.login}</span>
      <span title={new Date(issue.createdAt).toLocaleString()}>{ago(Date.parse(issue.createdAt))}</span>
      {#if issue.assignees.length}<span>{t("Assigned to {name}", { name: issue.assignees.map((a) => a.login).join(", ") })}</span>{/if}
    </div>
    {@render labels(issue.labels)}
    <div class="text">{@render body(issue.body)}</div>
  {:else if view.kind === "commit" && commit}
    <div class="facts">
      <span>{commit.author}</span>
      <span>{new Date(commit.date).toLocaleString()}</span>
      <span class="ref" title={commit.hash}>{commit.hash.slice(0, 10)}</span>
    </div>
    {#if commit.body}<div class="text msg">{commit.body}</div>{/if}
    <div class="sec"><span class="fill">{t("Files changed")}</span><span class="n">{diffs.length}</span></div>
    {#each diffs as f (f.path)}
      {@render fileRow(f.path, f.add, f.del, f)}
    {/each}
  {/if}

  {#if talk.length}
    <div class="sec"><span class="fill">{t("Comments")}</span><span class="n">{talk.length}</span></div>
    {#each talk as c}
      <div class="talk">
        <div class="facts">
          <b>{c.who}</b>
          {#if c.state && c.state !== "COMMENTED"}<span class:bad={c.state === "CHANGES_REQUESTED"}>{t(REVIEW[c.state] ?? c.state)}</span>{/if}
          <span title={new Date(c.when).toLocaleString()}>{ago(Date.parse(c.when))}</span>
        </div>
        {#if c.body.trim()}<div class="md">{@html md(c.body)}</div>{/if}
      </div>
    {/each}
  {/if}
</div>

<style>
  .gv {
    position: absolute;
    inset: 0;
    padding: 4px 0 24px 8px;
  }
  .head,
  .facts,
  .text,
  .hint,
  .err,
  .talk {
    padding: 0 8px;
  }
  .head {
    display: flex;
    align-items: flex-start;
    gap: 4px;
  }
  .head .btn {
    margin-right: -4px;
  }
  h2 {
    flex: 1;
    min-width: 0;
    padding: 4px 0;
    font-size: var(--title);
    line-height: 20px;
    overflow-wrap: anywhere;
  }
  .facts {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 4px 16px;
    margin-top: 4px;
    color: var(--fg-3);
    font-size: var(--small);
  }
  .facts b {
    color: var(--fg);
    font-weight: 600;
  }
  .facts:has(> .tag) {
    gap: 4px;
    margin-top: 8px;
  }
  .ref {
    max-width: 100%;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-family: var(--mono);
  }
  .bad,
  .err {
    color: var(--error);
  }
  .text {
    margin-top: 16px;
    line-height: 20px;
    user-select: text;
  }
  .msg {
    color: var(--fg-2);
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }
  .sec {
    margin-top: 24px;
    padding: 0 8px;
  }
  .talk {
    margin-top: 8px;
    line-height: 20px;
    user-select: text;
  }
  .talk + .talk {
    margin-top: 20px;
  }
  .talk .facts {
    padding: 0;
    margin: 0 0 4px;
  }
  a.item {
    text-decoration: none;
  }
  .ck {
    color: var(--fg-3);
  }
  .ck.bad {
    color: var(--error);
  }
  /* From its start: the end is the file's name. */
  .path {
    direction: rtl;
    text-align: left;
  }
  .n-add,
  .n-del {
    min-width: 32px;
    text-align: right;
  }
  .n-add {
    color: var(--working);
  }
  .n-del {
    color: var(--error);
  }
  pre {
    margin: 4px 8px 8px;
    padding: 8px 0;
    overflow-x: auto;
    border-radius: var(--r-sm);
    background: var(--bg);
    color: var(--fg-2);
    font: var(--small) / 18px var(--mono);
    user-select: text;
  }
  pre span {
    display: block;
    min-width: max-content;
    padding: 0 12px;
  }
  .hunk {
    color: var(--fg-3);
  }
</style>
