<script lang="ts">
  // A pull request, an issue or a commit, in a tab of the side panel's editor area. Read only:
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
    <div class="muted pad">…</div>
  {:else if !f.lines.length}
    <div class="muted pad">{t("No text changes (binary, or only renamed)")}</div>
  {:else}
    <pre class="diff">{#each f.lines as l}<span class:add={l[0] === "+"} class:del={l[0] === "-"} class:hunk={l.startsWith("@@")}>{l || " "}</span>{/each}</pre>
  {/if}
{/snippet}

{#snippet fileRow(path: string, add: number, del: number, f: FileDiff | undefined)}
  <button class="file" onclick={() => toggle(path)} title={path}>
    <span class="chev" class:down={shown[path]}><Icon name="chevron" size={11} /></span>
    <span class="f-path">{path}</span>
    <span class="plus">+{add}</span><span class="minus">−{del}</span>
  </button>
  {#if shown[path]}{@render diff(f)}{/if}
{/snippet}

{#snippet body(text: string)}
  {#if text.trim()}
    <div class="md">{@html md(text)}</div>
  {:else}
    <div class="muted">{t("No description")}</div>
  {/if}
{/snippet}

<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
<div class="gv" onclick={onClick}>
  <div class="bar">
    <span class="grow"></span>
    {#if loading}<span class="muted">…</span>{/if}
    <button class="icon" title={t("Refresh")} onclick={load}><Icon name="refresh" size={13} /></button>
    {#if url}<button class="on-gh" onclick={() => openUrl(url!)}>{t("Open on GitHub")}</button>{/if}
  </div>
  {#if error}<div class="err">{ERR[error] ? t(ERR[error]) : error}</div>{/if}

  {#if view.kind === "pr" && pr}
    <h3>{pr.title} <span class="num">#{pr.number}</span></h3>
    <div class="meta">
      <span class="state {stateOf(pr.state, pr.isDraft)}">{t(STATE[stateOf(pr.state, pr.isDraft)] ?? pr.state)}</span>
      <span>{pr.author?.login}</span>
      <span class="ref" title="{pr.headRefName} → {pr.baseRefName}">{pr.headRefName} → {pr.baseRefName}</span>
      <span class="plus">+{pr.additions}</span><span class="minus">−{pr.deletions}</span>
      {#if pr.reviewDecision}<span class="review {pr.reviewDecision.toLowerCase()}">{t(REVIEW[pr.reviewDecision] ?? pr.reviewDecision)}</span>{/if}
    </div>
    {#if pr.labels.length}
      <div class="labels">{#each pr.labels as l}<span class="label"><i style:background={labelColor(l.color)}></i>{l.name}</span>{/each}</div>
    {/if}

    {#if pr.statusCheckRollup?.length}
      {@const sorted = [...pr.statusCheckRollup].sort((a, b) => ORDER.indexOf(checkState(a)) - ORDER.indexOf(checkState(b)))}
      {@const urgent = sorted.filter((c) => ["fail", "wait"].includes(checkState(c)))}
      <button class="sec fold" onclick={() => (allChecks = !allChecks)}>
        <span class="chev" class:down={allChecks}><Icon name="chevron" size={11} /></span>{t("Checks")}
        <span class="sum">{checksText(pr.statusCheckRollup)}</span>
      </button>
      {#each allChecks ? sorted : urgent as c}
        {@const s = checkState(c)}
        <a class="check" href={c.detailsUrl ?? c.targetUrl ?? pr.url} title={checkName(c)}>
          <span class="ck {s}">{#if s === "pass"}<Icon name="check" size={12} />{:else if s === "fail"}<Icon name="close" size={12} />{:else}<i></i>{/if}</span>
          <span class="c-name">{checkName(c)}</span>
        </a>
      {/each}
    {/if}

    <div class="sec">{t("Description")}</div>
    {@render body(pr.body)}

    <div class="sec">{t("Files changed")} <span class="count">{pr.files.length}</span></div>
    {#each pr.files as f (f.path)}
      {@render fileRow(f.path, f.additions, f.deletions, patch === null ? undefined : diffOf(f.path))}
    {/each}
  {:else if view.kind === "issue" && issue}
    <h3>{issue.title} <span class="num">#{issue.number}</span></h3>
    <div class="meta">
      <span class="state {stateOf(issue.state)}">{t(STATE[stateOf(issue.state)] ?? issue.state)}</span>
      <span>{issue.author?.login}</span>
      <span class="muted" title={new Date(issue.createdAt).toLocaleString()}>{ago(Date.parse(issue.createdAt))}</span>
      {#if issue.assignees.length}<span class="muted">→ {issue.assignees.map((a) => a.login).join(", ")}</span>{/if}
    </div>
    {#if issue.labels.length}
      <div class="labels">{#each issue.labels as l}<span class="label"><i style:background={labelColor(l.color)}></i>{l.name}</span>{/each}</div>
    {/if}
    <div class="sec">{t("Description")}</div>
    {@render body(issue.body)}
  {:else if view.kind === "commit" && commit}
    <h3>{commit.subject}</h3>
    <div class="meta">
      <span>{commit.author}</span>
      <span class="muted" title={commit.date}>{new Date(commit.date).toLocaleString()}</span>
      <span class="hash" title={commit.hash}>{commit.hash.slice(0, 10)}</span>
    </div>
    {#if commit.body}<pre class="msg">{commit.body}</pre>{/if}
    <div class="sec">{t("Files changed")} <span class="count">{diffs.length}</span></div>
    {#each diffs as f (f.path)}
      {@render fileRow(f.path, f.add, f.del, f)}
    {/each}
  {/if}

  {#if talk.length}
    <div class="sec">{t("Comments")} <span class="count">{talk.length}</span></div>
    {#each talk as c}
      <div class="note">
        <div class="n-head">
          <b>{c.who}</b>
          {#if c.state && c.state !== "COMMENTED"}<span class="review {c.state.toLowerCase()}">{t(REVIEW[c.state] ?? c.state)}</span>{/if}
          <span class="muted" title={new Date(c.when).toLocaleString()}>{ago(Date.parse(c.when))}</span>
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
    overflow: auto;
    padding: 4px 14px 24px;
    font-size: 13px;
  }
  .bar {
    position: sticky;
    top: -4px;
    z-index: 1;
    display: flex;
    align-items: center;
    gap: 6px;
    margin: -4px -14px 0;
    padding: 6px 14px;
    background: var(--panel);
  }
  .grow {
    flex: 1;
  }
  .icon {
    display: grid;
    place-items: center;
    width: 24px;
    height: 24px;
    padding: 0;
    border: 0;
    border-radius: 5px;
    background: none;
    color: var(--fg-3);
  }
  .icon:hover,
  .on-gh:hover {
    background: var(--hover);
    color: var(--fg);
  }
  .on-gh {
    padding: 3px 10px;
    border: 0;
    border-radius: var(--r-sm);
    background: var(--raised);
    color: var(--fg-2);
    font-size: 12px;
  }
  h3 {
    margin: 4px 0 8px;
    font-size: 15px;
    line-height: 1.35;
  }
  .num {
    color: var(--fg-3);
    font-weight: 400;
  }
  .meta {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px 10px;
    color: var(--fg-2);
    font-size: 12px;
  }
  .ref {
    max-width: 100%;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-family: var(--mono);
    font-size: 11.5px;
  }
  .state,
  .review {
    padding: 1px 8px;
    border-radius: 10px;
    background: var(--raised);
    color: var(--fg);
    font-size: 11.5px;
  }
  .state.open {
    background: color-mix(in srgb, var(--working) 30%, transparent);
  }
  .state.merged {
    background: color-mix(in srgb, var(--accent) 35%, transparent);
  }
  .state.closed,
  .review.changes_requested {
    background: color-mix(in srgb, var(--error) 30%, transparent);
  }
  .review.approved {
    background: color-mix(in srgb, var(--working) 30%, transparent);
  }
  .review.review_required {
    background: color-mix(in srgb, var(--blocked) 28%, transparent);
  }
  .labels {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    margin-top: 8px;
  }
  .label {
    display: flex;
    align-items: center;
    gap: 5px;
    padding: 1px 8px;
    border: 1px solid var(--line-2);
    border-radius: 10px;
    font-size: 11.5px;
    color: var(--fg-2);
  }
  .label i {
    width: 8px;
    height: 8px;
    border-radius: 50%;
  }
  .sec {
    display: flex;
    align-items: center;
    gap: 6px;
    margin: 16px 0 6px;
    font-size: 11px;
    font-weight: 700;
    color: var(--fg-2);
    text-transform: uppercase;
    letter-spacing: 0.04em;
  }
  .sec.fold {
    width: 100%;
    padding: 0;
    border: 0;
    background: none;
    text-align: left;
    cursor: pointer;
  }
  .sum {
    color: var(--fg-3);
    font-weight: 400;
    text-transform: none;
    letter-spacing: 0;
  }
  .count {
    padding: 0 6px;
    border-radius: 8px;
    background: var(--raised);
  }
  .check {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 3px 4px;
    border-radius: 5px;
    color: var(--fg-2);
    text-decoration: none;
  }
  .check:hover {
    background: var(--hover);
    color: var(--fg);
  }
  .c-name {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .ck {
    display: grid;
    place-items: center;
    width: 16px;
    flex: none;
  }
  .ck.pass {
    color: var(--working);
  }
  .ck.fail {
    color: var(--error);
  }
  .ck i {
    width: 7px;
    height: 7px;
    border-radius: 50%;
    background: var(--fg-3);
  }
  .ck.wait i {
    background: var(--blocked);
  }
  .file {
    display: flex;
    align-items: center;
    gap: 6px;
    width: 100%;
    padding: 3px 4px;
    border: 0;
    border-radius: 5px;
    background: none;
    color: var(--fg);
    text-align: left;
  }
  .file:hover {
    background: var(--hover);
  }
  .chev {
    display: grid;
    color: var(--fg-3);
    transition: transform 0.12s;
  }
  .chev.down {
    transform: rotate(90deg);
  }
  .f-path {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    direction: rtl; /* a long path keeps its file name */
    text-align: left;
  }
  .plus {
    color: var(--working);
    font-variant-numeric: tabular-nums;
  }
  .minus {
    color: var(--error);
    font-variant-numeric: tabular-nums;
  }
  .diff,
  .msg {
    margin: 2px 0 8px;
    padding: 6px 0;
    overflow-x: auto;
    border: 1px solid var(--line);
    border-radius: var(--r-sm);
    background: var(--bg);
    font: 12px/1.5 var(--mono);
  }
  .msg {
    padding: 8px 10px;
    white-space: pre-wrap;
  }
  .diff span {
    display: block;
    padding: 0 10px;
    min-width: max-content;
  }
  .diff .add {
    background: color-mix(in srgb, var(--working) 14%, transparent);
  }
  .diff .del {
    background: color-mix(in srgb, var(--error) 14%, transparent);
  }
  .diff .hunk {
    color: var(--fg-3);
  }
  .note {
    margin-bottom: 10px;
    padding: 8px 10px;
    border: 1px solid var(--line);
    border-radius: var(--r-sm);
  }
  .n-head {
    display: flex;
    align-items: center;
    gap: 8px;
    margin-bottom: 4px;
    font-size: 12px;
  }
  .md {
    line-height: 1.55;
    overflow-wrap: anywhere;
  }
  .md :global(pre) {
    overflow-x: auto;
    padding: 8px 10px;
    border-radius: var(--r-sm);
    background: var(--bg);
  }
  .md :global(a) {
    color: var(--accent);
  }
  .md :global(img) {
    max-width: 100%;
  }
  .muted {
    color: var(--fg-3);
  }
  .pad {
    padding: 4px 22px 8px;
  }
  .hash {
    font-family: var(--mono);
    font-size: 11.5px;
    color: var(--fg-3);
  }
  .err {
    margin: 6px 0;
    color: var(--error);
    font-size: 12px;
  }
</style>
