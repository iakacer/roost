import { listen } from "@tauri-apps/api/event";
import { getCurrent, onOpenUrl } from "@tauri-apps/plugin-deep-link";
import {
  listWorkspaces, newSessionId, resetRuns, termKill, termWrite, folderKey, claudeRunning, rexState, rexOpen, rexRehold, rexOnlyWaiting, rexKeys, rexLabel, rexWrite, chatStamp,
  rexHosts, rexRemote, listSubagents, rexShell, rexClose, deleteConversation, type SubAgent, type Workspace, type Running, type RexState, type RexConv, type RexHost, type Remote, type RemoteTerm, type RexNode,
  worktreeOf, gitWorktreeRemove, rexResizePane, rexRemoteWindow, rexMoveBlock, rexOwnTab, setBypass, claudeAgents, claudeAgent, workText, type BgAgent,
} from "./api";
import { Chat } from "./chat.svelte";
import { t } from "./i18n.svelte";
import { prefs } from "./prefs.svelte";

/** Claude's own word (OSC 7501), or ours: starting = launched, not yet reported. */
export type RunState = "starting" | "working" | "blocked" | "done" | "idle" | "error";
export type Status = RunState | "asleep";
export type View = "chat" | "terminal";

/** Where a terminal runs in Rex. */
export type RexIds = { session_id: string; window_id: string; block_id: string };

/** A conversation running in a terminal: Roost's own, or one in Rex that Roost shows. */
export type Run = {
  key: string; // conversation id
  cwd: string;
  argv: string[];
  rex?: RexIds;
  /** On another Rex host (its https:// address); left out for this machine. */
  server?: string;
  /** Its Rex tab is asleep: press Enter there once shown, to resume it. */
  wake?: boolean;
  title: string;
  state: RunState;
  kind?: string; // why it is blocked: permission, question, auth
  since: number; // when the state last changed
  /** Typed into and not sent yet: going to sleep (Ctrl+C) would throw that text away. */
  draft?: boolean;
  /** Claude says an update is installed ("Restart to update"): restarting runs the new version. */
  update?: boolean;
};

/** host: the label of another Rex host, for a terminal shown from there. sub: a sub-agent's
 *  transcript (key `<conversation>/subagents/agent-<id>`), read only. */
export type Open = { key: string; cwd: string; title: string; host?: string; sub?: boolean; shell?: boolean };

/** A plain shell terminal in a workspace (key `sh:<uuid>`). Kept across restarts: in Rex it
 *  keeps running, so Roost shows it again; Roost's own terminal ends with Roost. */
export type Shell = { key: string; cwd: string; title: string; argv: string[]; rex?: RexIds };
export const isShell = (key: string) => key.startsWith("sh:");

/** The main area: panes side by side (row) or stacked (col), split as a tree. */
export type Layout = { pane: string } | { dir: "row" | "col"; a: Layout; b: Layout; ratio: number; rex?: RexDivider };
/** The divider of a Rex tab that a split of a Rex group stands for (to move it there too). */
export type RexDivider = { direction: string; before: string; after: string };

/** A tab split into panes: what shows together, how, and the pane last active. It stays when
 *  something else is shown alone, and clicking one of its conversations shows it all again.
 *  A Rex tab split into panes is one too (id `rex:<window>`), laid out as Rex has it. */
export type Group = { id: string; layout: Layout; panes: Record<string, Open | null>; focus: string; rex?: { server: string | null; session_id: string } };

const paneIds = (n: Layout): string[] => ("pane" in n ? [n.pane] : [...paneIds(n.a), ...paneIds(n.b)]);
/** A layout without the panes for which `drop` is true (the other side takes the room). */
function prune(n: Layout, drop: (pane: string) => boolean): Layout | null {
  if ("pane" in n) return drop(n.pane) ? null : n;
  const a = prune(n.a, drop), b = prune(n.b, drop);
  return a && b ? { ...n, a, b } : a ?? b;
}
const rexBlocks = (n: RexNode): string[] => (n.split ? [...rexBlocks(n.split.before), ...rexBlocks(n.split.after)] : n.block_id ? [n.block_id] : []);
/** A lazy agent tab of another Rex host (claude-tab) waiting for Enter: its Claude has quit. */
export const tabAsleep = (term: RemoteTerm) => Boolean(term.tab && !term.state);
/** Programs that only wait for a command: no Claude in that terminal. */
export const SHELLS = ["bash", "zsh", "fish", "sh", "pwsh", "pwsh.exe", "cmd.exe", "powershell.exe"];
/** A lazy agent tab of another Rex host that Roost closed (hibernated): what opens it again. */
export type Parked = { id: string; session_id: string; label: string; cwd: string; tab: string[] };
/** A terminal's title without Claude's sign for what it is doing (✳, or a turning Braille one):
 *  the light says that. */
const unsigned = (title: string) => title.replace(/^[✳\u2800-\u28ff]\s*/, "");
/** The title of a terminal of another Rex host. */
export const remoteTitle = (term: RemoteTerm) =>
  term.label || unsigned(term.title) || [term.program, term.cwd.split(/[\\/]/).filter(Boolean).pop()].filter(Boolean).join(" ") || t("Terminal");

/** What ran on the other hosts when Roost last looked, so the list has its place from the start:
 *  names only, since what each one does (and whether Enter would wake it) has to be asked. */
function pastRemotes(): Record<string, Remote> {
  const all: Record<string, Remote> = JSON.parse(localStorage.getItem("remotes") ?? "{}");
  for (const r of Object.values(all)) {
    r.online = false;
    r.past = true;
    for (const s of r.sessions) for (const x of s.terms) Object.assign(x, { state: null, since: null, tab: null, title: x.title.replace(/^[\u2800-\u28ff]/, "✳") });
  }
  return all;
}

/** What a state is called on screen (getters: they follow the language). */
export const STATUS_WORDS: Record<Status, string> = {
  get working() { return t("Working"); },
  get blocked() { return t("Waiting for you"); },
  get done() { return t("Done"); },
  get idle() { return t("Idle"); },
  get starting() { return t("Starting"); },
  get error() { return t("Error"); },
  get asleep() { return t("Hibernated (no memory used)"); },
};

/** Where the terminal of a conversation opens: auto is Rex whenever Rex is installed. */
export type TerminalHost = "auto" | "rex" | "roost";

/** A conversation Claude runs outside Roost: in Rex, or anywhere else on this machine. */
export type Away = { where: "rex" | "other" | "sub" | "bg"; state: RunState; kind?: string; rex?: RexConv };

const rexWord = (s: string | null): RunState =>
  s === "working" || s === "blocked" || s === "done" || s === "error" ? s : "idle";

/** A background session's state, as the list shows it. */
const bgWord = (a: BgAgent): RunState =>
  a.status === "busy" || a.state === "working" ? "working" : a.state === "blocked" ? "blocked" : a.state === "done" ? "done" : "idle";

const SUB = "/subagents/agent-";
/** A sub-agent still at work: not finished, and its transcript grew in the last 2 minutes
 *  (one whose conversation was stopped never says it finished). */
export const subRunning = (s: SubAgent) => !s.finished && Date.now() - s.modified < 120_000;

class Store {
  workspaces = $state<Workspace[]>([]);
  /** The list has been read once. */
  ready = $state(false);
  runs = $state<Record<string, Run>>({});
  chats = $state<Record<string, Chat>>({});
  views = $state<Record<string, View>>({});
  /** New conversations not saved to disk yet, so not in the list. */
  fresh = $state<Record<string, { cwd: string; title: string }>>({});
  /** What each pane shows; `open` is the focused pane's. A conversation shows in one pane at a
   *  time (its terminal can only be in one place). */
  panes = $state<Record<string, Open | null>>({ p1: null });
  layout = $state<Layout>({ pane: "p1" });
  focus = $state("p1");
  /** A pane shown alone for now (the others keep their place). */
  zoomed = $state<string | null>(null);
  /** Split tabs not on screen, and the one on screen (`group`: its layout is `layout`). */
  groups = $state<Group[]>(JSON.parse(localStorage.getItem("groups") ?? "[]"));
  group = $state<string | null>(null);
  /** The Rex tab the group on screen is, to keep its dividers in step with every Rex app. */
  private groupRex: Group["rex"] | null = null;
  /** Each pane's stage, where a terminal shown in it goes. */
  stages = $state<Record<string, HTMLElement>>({});
  private paneSeq = Math.max(1, ...this.groups.flatMap((g) => paneIds(g.layout).map((p) => Number(p.slice(1)) || 0)));
  expanded = $state<Record<string, boolean>>(JSON.parse(localStorage.getItem("expanded") ?? "{}"));
  defaultView = $state<View>((localStorage.getItem("view") as View) ?? "chat");
  error = $state("");
  /** Rex, when installed; null until first asked. */
  rex = $state<RexState | null>(null);
  /** Claude processes running on this machine, by conversation (Roost's own included). */
  others = $state<Record<string, Running>>({});
  terminalHost = $state<TerminalHost>((localStorage.getItem("terminalHost") as TerminalHost) ?? "auto");
  /** Conversations kept running: never put to sleep. */
  keep = $state<Record<string, boolean>>(JSON.parse(localStorage.getItem("keep") ?? "{}"));
  /** Being started in Rex (takes a second). */
  launching = $state<Record<string, boolean>>({});
  /** Roost's window is in front (a reply that finished on screen while it is counts as seen). */
  focused = $state(document.hasFocus());
  /** Other Rex hosts, and what runs on each (by label). */
  hosts = $state<RexHost[]>(JSON.parse(localStorage.getItem("hosts") ?? "[]"));
  remotes = $state<Record<string, Remote>>(pastRemotes());
  /** Tabs of other Rex hosts hibernated from Roost, by host: listed under their space. */
  parked = $state<Record<string, Parked[]>>(JSON.parse(localStorage.getItem("parked") ?? "{}"));
  /** Since when each lazy agent tab of another host has been idle (to sleep it). */
  private remoteIdle: Record<string, number> = {};
  private toPark = new Set<string>(); // asked to hibernate: close the tab once Claude has quit
  /** Sub-agents of the conversations in use, by conversation. */
  subs = $state<Record<string, SubAgent[]>>({});
  /** Idle conversations in the background sleep after this many minutes (0: never). */
  sleepMinutes = $state(Number(localStorage.getItem("sleepMinutes") ?? 15));
  /** How long a conversation sleeps in its Rex tab before it hibernates (the tab closes); 0: never. */
  deepMinutes = $state(Number(localStorage.getItem("deepMinutes") ?? 1440));
  /** Since when each Rex tab has been asleep (kept across restarts, for the step to hibernate). */
  private sleptAt: Record<string, number> = JSON.parse(localStorage.getItem("sleptAt") ?? "{}");
  private toHibernate = new Set<string>(); // asked to hibernate: close the tab once Claude has quit
  private subSeen: Record<string, number> = {};
  shells = $state<Record<string, Shell>>(JSON.parse(localStorage.getItem("shells") ?? "{}"));
  /** Folders added by hand (Import folder), shown even with no conversation yet. */
  folders = $state<string[]>(JSON.parse(localStorage.getItem("folders") ?? "[]"));
  /** Conversations taken off the list: Claude's files stay (a running one shows anyway). */
  hidden = $state<string[]>(JSON.parse(localStorage.getItem("hidden") ?? "[]"));
  /** Finished, and seen since: Rex keeps saying "done" until the conversation works again, so
   *  without this it turns blue again once it is off screen. Cleared when it works again. */
  seenDone = $state<Record<string, true>>(JSON.parse(localStorage.getItem("seenDone") ?? "{}"));
  /** Since when each conversation running in Rex (and not shown in Roost) has been idle. */
  private rexIdle: Record<string, number> = {};
  private stamps: Record<string, number> = {};
  /** Tab names asked for, by window (not again while Rex catches up). */
  private labeled: Record<string, string> = {};
  private reheld = new Set<string>(); // asked once: an earlier holder's tab gets this Roost's
  /** Being restarted (store.restart): once Claude has quit, it is resumed. */
  private restarting = new Set<string>();
  private pollingRemotes = false;
  private remoteTicks = 0;
  private ticks = 0;

  get open(): Open | null {
    return this.panes[this.focus] ?? null;
  }
  /** What was on screen when Roost was last used. */
  private last: Open | null = JSON.parse(localStorage.getItem("open") ?? "null");
  /** Show that conversation again, also its terminal if it still runs in Rex. Nothing is started for it. */
  again() {
    const o = this.last, s = o && this.workspaces.flatMap((w) => w.sessions).find((x) => x.id === o.key);
    if (!s || this.filled().length) return;
    this.panes[this.focus] = { ...o, title: s.title }; // alone, also when it is in a split: the others would start
    const a = this.away(o.key);
    if (this.viewOf(o.key) === "chat") this.chat(o.key, o.cwd);
    else if (a?.where === "rex" && a.rex) this.adopt(o.key, o.cwd, s.title, a.rex, a.state);
  }
  /** Show something: in the pane that already shows it; with its split tab, when it is in one;
   *  in the focused pane when that is empty or the only one; else alone (the split on screen
   *  stays as its group, to come back to). */
  set open(v: Open | null) {
    if (!v) {
      this.panes[this.focus] = null;
      return;
    }
    let at = this.paneOf(v.key);
    if (!at && !this.placing) {
      const g = this.groupFor(v.key);
      if (g) this.enter(g, v.key);
      at = this.paneOf(v.key);
    }
    if (at) {
      this.focus = at;
      this.panes[at] = v;
      return;
    }
    if (this.filled().length > 1 && this.panes[this.focus]) {
      this.leave();
      this.panes = { p1: v };
      this.layout = { pane: "p1" };
      this.focus = "p1";
      return;
    }
    this.panes[this.focus] = v;
    this.mirrorSplit(this.focus);
    this.keepGroup();
  }
  /** Where a terminal shown here runs in Rex (null server: this machine's). */
  private rexIdsOf(key: string | undefined): (RexIds & { server: string | null }) | null {
    if (!key) return null;
    const m = this.remoteOf(key);
    if (m) return { server: m.host.endpoint, session_id: m.session.session_id, window_id: m.term.window_id, block_id: m.term.block_id };
    const ids = this.runs[key]?.rex ?? this.shells[key]?.rex ?? this.rex?.convs.find((c) => c.id === key);
    return ids ? { server: null, session_id: ids.session_id, window_id: ids.window_id, block_id: ids.block_id } : null;
  }
  /** A pane just filled beside a Rex terminal with another of the same Rex session (and another
   *  tab of it): Rex splits that tab the same way, so every Rex app shows them together too. */
  private mirrorSplit(pane: string) {
    const holds = (n: Layout) => "pane" in n && n.pane === pane;
    const parent = (n: Layout): Layout | null => ("pane" in n ? null : holds(n.a) || holds(n.b) ? n : parent(n.a) ?? parent(n.b));
    const n = parent(this.layout);
    if (!n || "pane" in n) return;
    const first = holds(n.a), other = first ? n.b : n.a;
    if (!("pane" in other)) return;
    const a = this.rexIdsOf(this.panes[other.pane]?.key), b = this.rexIdsOf(this.panes[pane]?.key);
    if (!a || !b || a.server !== b.server || a.session_id !== b.session_id) return;
    // A new split of two, or one more pane of the Rex tab on screen.
    if (this.group ? this.group !== "rex:" + a.window_id : this.filled().length !== 2) return;
    const direction = n.dir === "row" ? "horizontal" : "vertical";
    n.rex = { direction, before: first ? b.block_id : a.block_id, after: first ? a.block_id : b.block_id };
    this.group = "rex:" + a.window_id;
    this.groupRex = { server: a.server, session_id: a.session_id };
    this.pushedAt = Date.now(); // its ratio is ours until Rex has the split
    const key = this.panes[pane]!.key;
    this.mirrored = key;
    const label = this.memberOf(key).title;
    rexMoveBlock(a.server, a.session_id, b.block_id, a.block_id, direction, first ? "before" : "after", n.ratio, label).then(
      () => {
        // It is in the other tab now.
        for (const ids of [this.runs[key]?.rex, this.shells[key]?.rex]) if (ids?.block_id === b.block_id) ids.window_id = a.window_id;
        if (this.shells[key]) this.saveShells();
      },
      (e) => (this.error = `Rex: ${e}`),
    );
  }

  /** Being put in a pane by hand (placeAt): not with its split tab. */
  private placing = false;
  /** Put something in `pane` (`center`), or in a new pane beside it, as dropped there from the
   *  list; `show` shows it as a click would. It leaves the split tab it was in; what the pane
   *  showed stays running. */
  placeAt(pane: string, side: "left" | "right" | "top" | "bottom" | "center", key: string, show: () => void) {
    const was = this.paneOf(key);
    if (was === pane) return;
    if (was) {
      if (this.paneCount < 2) return;
      this.closePane(was); // moved to another place on screen
    }
    const rex = this.rexSplitOf(key);
    const g = this.groupFor(key);
    // Replaced: it leaves the split on screen, and so its Rex tab when that is the one on screen.
    const old = side === "center" ? this.panes[pane]?.key : undefined;
    const oldRex = old && this.group?.startsWith("rex:") && this.rexSplitOf(old)?.split.window_id === this.group.slice(4);
    if (g && g.id !== this.group) this.forget(key);
    if (side === "center") this.panes[pane] = null;
    else this.split(pane, side === "left" || side === "right" ? "row" : "col", side === "left" || side === "top");
    if (side === "center") this.focus = pane;
    this.placing = true;
    this.mirrored = null;
    try {
      show();
    } finally {
      this.placing = false;
    }
    // Out of the Rex tab it was split in, unless Rex has just put it beside its new neighbour.
    if (rex && this.mirrored !== key) this.ownTab(key);
    if (old && oldRex) this.ownTab(old);
  }
  /** What mirrorSplit last moved in Rex. */
  private mirrored: string | null = null;
  /** Take a conversation or terminal out of its split tab: it shows alone from now on (in Rex
   *  too, in a tab of its own). */
  detach(key: string) {
    const g = this.groupFor(key);
    if (!g) return;
    const p = this.paneOf(key);
    if (p && this.group === g.id) this.closePane(p);
    this.forget(key);
    if (this.rexSplitOf(key)) this.ownTab(key);
  }
  /** A Rex terminal moves to a tab of its own, named as Roost names it. */
  private ownTab(key: string) {
    const ids = this.rexIdsOf(key);
    if (!ids) return;
    const title = this.memberOf(key).title;
    const rename = this.renameLeft(key);
    rexOwnTab(ids.server, ids.session_id, ids.block_id, title).then(
      async (win) => {
        for (const r of [this.runs[key]?.rex, this.shells[key]?.rex]) if (r?.block_id === ids.block_id && win) r.window_id = win;
        if (this.shells[key]) this.saveShells();
        await rename();
        if (ids.server) this.pollRemotes();
        else this.pollAway();
      },
      (e) => (this.error = `Rex: ${e}`),
    );
  }
  /** Before `key` leaves its split Rex tab: what gives the one left alone in it its own name
   *  back as the tab's name (the tab's name was the one leaving's, or shared). */
  private renameLeft(key: string) {
    const ids = this.rexIdsOf(key), found = this.rexSplitOf(key);
    const rest = found && ids ? rexBlocks(found.split.layout).filter((b) => b !== ids.block_id) : [];
    const left = rest.length === 1 ? found!.open(rest[0])?.title : undefined;
    return async () => {
      if (left && found && ids) await rexLabel(ids.server, ids.session_id, found.split.window_id, left).catch(() => {});
    };
  }
  /** Show one conversation or terminal of a split tab, as clicking it alone would. */
  openOf(key: string) {
    const o = Object.values(this.groupFor(key)?.panes ?? {}).find((x) => x?.key === key);
    if (o) this.reopen(o);
  }

  private filled() {
    return Object.values(this.panes).filter((o): o is Open => Boolean(o));
  }
  /** Keep the split on screen as its group (two or more shown together), or let it go. */
  keepGroup() {
    const shown = this.filled();
    let id = this.group;
    if (shown.length < 2) {
      if (id) this.groups = this.groups.filter((g) => g.id !== id);
      this.group = null;
    } else {
      id ??= `g${Date.now()}`;
      const g = $state.snapshot({ id, layout: this.layout, panes: this.panes, focus: this.focus }) as Group;
      // A conversation is in one group: the others let it go.
      const keys = new Set(shown.map((o) => o.key));
      const rest = this.groups.filter((x) => x.id !== id).map((x) => this.without(x, keys)).filter((x): x is Group => Boolean(x));
      this.groups = id.startsWith("rex:") ? rest : [...rest, g];
      this.group = id;
    }
    localStorage.setItem("groups", JSON.stringify(this.groups));
  }
  /** A group without these conversations, or null when fewer than two are left. */
  private without(g: Group, keys: Set<string>): Group | null {
    const gone = (p: string) => !g.panes[p] || keys.has(g.panes[p]!.key);
    const layout = prune(g.layout, gone);
    if (!layout || paneIds(layout).length < 2) return paneIds(g.layout).some(gone) ? null : g;
    const panes = Object.fromEntries(paneIds(layout).map((p) => [p, g.panes[p]]));
    return { ...g, layout, panes, focus: panes[g.focus] ? g.focus : paneIds(layout)[0] };
  }
  /** A divider of a Rex group moved here: move it in the Rex tab too. */
  pushRatio(n: Layout) {
    const r = this.groupRex;
    if (!r || "pane" in n || !n.rex) return;
    this.pushedAt = Date.now();
    rexResizePane(r.server, r.session_id, n.rex.direction, n.rex.before, n.rex.after, n.ratio).catch((e) => (this.error = `Rex: ${e}`));
  }
  private pushedAt = 0;
  /** A divider moved in a Rex app: follow it in the Rex group on screen (not while one is
   *  being dragged here). */
  private pullRatios() {
    // Not while a divider is dragged here, nor until Rex has the one just moved.
    if (!this.group?.startsWith("rex:") || document.body.classList.contains("dragging") || Date.now() - this.pushedAt < 8000) return;
    const key = this.filled()[0]?.key;
    const g = key ? this.rexGroup(key) : null;
    if (!g || g.id !== this.group) return;
    const walk = (mine: Layout, theirs: Layout) => {
      if ("pane" in mine || "pane" in theirs) return;
      if (mine.rex && theirs.rex && mine.rex.before === theirs.rex.before && mine.rex.after === theirs.rex.after) {
        if (Math.abs(mine.ratio - theirs.ratio) > 0.005) mine.ratio = theirs.ratio;
      }
      walk(mine.a, theirs.a);
      walk(mine.b, theirs.b);
    };
    walk(this.layout, g.layout);
  }
  /** Gone for good (deleted, closed): out of every group. */
  forget(key: string) {
    const keys = new Set([key]);
    this.groups = this.groups.map((g) => this.without(g, keys)).filter((g): g is Group => Boolean(g));
    localStorage.setItem("groups", JSON.stringify(this.groups));
  }
  /** Leaving the split on screen: keep it as its group. */
  private leave() {
    this.keepGroup();
    this.group = null;
    this.groupRex = null;
    this.zoomed = null;
  }
  /** Show a group as it was left, `key`'s pane focused; each of its conversations starts as
   *  clicking it would (terminals attach, chats load). */
  private enter(g: Group, key: string) {
    this.leave();
    const c = $state.snapshot(g) as Group;
    this.paneSeq = Math.max(this.paneSeq, ...paneIds(c.layout).map((p) => Number(p.slice(1)) || 0));
    this.layout = c.layout;
    this.panes = c.panes;
    this.group = c.id;
    this.groupRex = c.rex ?? null;
    for (const o of Object.values(c.panes)) if (o && o.key !== key) this.reopen(o);
    this.focus = this.paneOf(key) ?? c.focus;
  }
  /** Start what a pane shows again, as clicking it in the list would. */
  reopen(o: Open) {
    if (o.shell) return this.showShell(o.key);
    if (o.sub) return void (this.views[o.key] = "chat", this.chat(o.key, o.cwd));
    if (o.host) {
      const h = this.hosts.find((x) => x.label === o.host);
      const block = o.key.slice(`rex:${o.host}:`.length);
      for (const s of this.remotes[o.host]?.sessions ?? []) {
        const term = s.terms.find((x) => x.block_id === block);
        if (h && term) return this.showRemote(h, s.session_id, term);
      }
      return;
    }
    this.show(o.key, o.cwd, o.title);
  }
  /** Show one of a split tab's conversations: the whole tab, that one in front. */
  reveal(key: string) {
    const at = this.paneOf(key);
    if (at) return void (this.focus = at);
    const o = Object.values(this.groupFor(key)?.panes ?? {}).find((x) => x?.key === key);
    if (o) this.reopen(o);
  }
  /** A terminal of another Rex host, by name. Every pane of a Rex tab has the tab's name: a
   *  pane Roost split in keeps its own (its tab's before, as its block's label); of the others,
   *  the tab's first Claude (else first pane) gets the tab's name, the rest their own title or
   *  program ("node"), so each keeps its name whichever is in front. */
  remoteName(host: string, term: RemoteTerm) {
    // By id: `term` may be a copy (a new snapshot) of what the list holds.
    const s = this.remotes[host]?.sessions.find((x) => x.terms.some((y) => y.block_id === term.block_id));
    const tab = s?.terms.filter((x) => x.window_id === term.window_id) ?? [];
    if (tab.length < 2) return remoteTitle(term);
    const own = (x: RemoteTerm) => (x.block_label && x.block_label !== "shell" && !/^block\b/i.test(x.block_label) ? x.block_label : "");
    if (own(term)) return own(term);
    const rest = tab.filter((x) => !own(x));
    const first = rest.find((x) => x.state || x.tab) ?? rest[0];
    if (first?.block_id === term.block_id) return remoteTitle(term);
    return unsigned(term.title) || term.program || remoteTitle(term);
  }
  /** What the list shows for a conversation or terminal of a split tab. */
  memberOf(key: string): { title: string; shell: boolean; term?: RemoteTerm } {
    if (key.startsWith("rex:")) {
      const host = key.split(":")[1], block = key.slice(`rex:${host}:`.length);
      const term = this.remotes[host]?.sessions.flatMap((s) => s.terms).find((x) => x.block_id === block);
      return { title: term ? this.remoteName(host, term) : t("Terminal"), shell: !term?.state && !term?.tab, term };
    }
    const sh = this.shells[key];
    if (sh) return { title: sh.title, shell: true };
    return { title: this.titleOf(key) ?? this.fresh[key]?.title ?? t("New conversation"), shell: false };
  }
  /** The group `key` is in, when not on screen: its Rex tab's when that is split, else one kept. */
  groupFor(key: string): Group | null {
    return this.rexGroup(key) ?? this.groups.find((g) => Object.values(g.panes).some((o) => o?.key === key)) ?? null;
  }
  /** The Rex tab of `key`, when it is split into panes: as a group laid out as Rex has it, with
   *  the panes Roost lists (a pane it doesn't is left out). */
  private rexGroup(key: string): Group | null {
    const found = this.rexSplitOf(key);
    if (!found) return null;
    const { split, open, server, session_id } = found;
    const panes: Record<string, Open | null> = {};
    let focus = "";
    const conv = (n: RexNode): Layout | null => {
      if (n.split) {
        const a = conv(n.split.before), b = conv(n.split.after);
        if (!a || !b) return a ?? b;
        const [ra, rb] = [n.split.before.rect, n.split.after.rect];
        const col = ra && rb ? rb[1] > ra[1] + 1e-6 : n.split.direction === "vertical";
        const rex = { direction: n.split.direction, before: rexBlocks(n.split.before).at(-1)!, after: rexBlocks(n.split.after)[0] };
        return { dir: col ? "col" : "row", a, b, ratio: Math.max(0.15, Math.min(0.85, n.split.ratio || 0.5)), rex };
      }
      const o = n.block_id ? open(n.block_id) : null;
      if (!o) return null;
      const id = `p${++this.paneSeq}`;
      panes[id] = o;
      if (n.block_id === split.focused || !focus) focus = id;
      return { pane: id };
    };
    const layout = conv(split.layout);
    if (!layout || "pane" in layout) return null;
    return { id: "rex:" + split.window_id, layout, panes, focus, rex: { server, session_id } };
  }
  /** The split Rex tab `key` is in, and what each of its blocks is in Roost. */
  private rexSplitOf(key: string) {
    if (key.startsWith("rex:")) {
      const host = key.split(":")[1], block = key.slice(`rex:${host}:`.length);
      for (const s of this.remotes[host]?.sessions ?? []) {
        const split = s.splits?.find((x) => rexBlocks(x.layout).includes(block));
        if (!split) continue;
        const server = this.hosts.find((h) => h.label === host)?.endpoint ?? null, session_id = s.session_id;
        const open = (b: string): Open | null => {
          const term = s.terms.find((x) => x.block_id === b);
          return term ? { key: `rex:${host}:${b}`, cwd: term.cwd, title: this.remoteName(host, term), host } : null;
        };
        return { split, open, server, session_id };
      }
      return null;
    }
    const ids = this.runs[key]?.rex ?? this.shells[key]?.rex ?? this.rex?.convs.find((c) => c.id === key);
    if (!ids || !this.rex) return null;
    const split = this.rex.sessions.find((s) => s.session_id === ids.session_id)?.splits?.find((x) => rexBlocks(x.layout).includes(ids.block_id));
    if (!split) return null;
    const open = (b: string): Open | null => {
      const sh = Object.values(this.shells).find((x) => x.rex?.block_id === b);
      if (sh) return { key: sh.key, cwd: sh.cwd, title: sh.title, shell: true };
      const c = this.rex!.convs.find((x) => x.block_id === b);
      return c ? { key: c.id, cwd: c.cwd, title: this.titleOf(c.id) ?? c.label ?? t("Conversation") } : null;
    };
    return { split, open, server: null, session_id: ids.session_id };
  }
  /** Conversations shown together in a split tab, by each of them: the one in front (on screen
   *  in the focused pane, else last active) first. For the list's stacks. */
  get stacks() {
    const out = new Map<string, string[]>();
    const add = (g: Group, focus: string) => {
      const keys = paneIds(g.layout).map((p) => g.panes[p]?.key).filter((k): k is string => Boolean(k));
      const front = g.panes[focus]?.key;
      const order = front ? [front, ...keys.filter((k) => k !== front)] : keys;
      if (order.length > 1) for (const k of order) if (!out.has(k)) out.set(k, order);
    };
    if (this.filled().length > 1) add({ id: "", layout: this.layout, panes: this.panes, focus: this.focus }, this.focus);
    for (const g of this.groups) add(g, g.focus);
    const rexKeys = [
      ...Object.entries(this.remotes).flatMap(([h, r]) => (r.sessions ?? []).flatMap((s) => s.terms.map((x) => `rex:${h}:${x.block_id}`))),
      ...(this.rex?.convs.map((c) => c.id) ?? []),
      ...Object.values(this.shells).filter((s) => s.rex).map((s) => s.key),
    ];
    for (const k of rexKeys) {
      if (out.has(k)) continue;
      const g = this.rexSplitOf(k) && this.rexGroup(k);
      if (g) add(g, g.focus);
    }
    return out;
  }
  /** Where it runs, for titles: "In Rex" and so on; "" for nowhere. */
  whereText(key: string) {
    const a = this.away(key);
    if (!this.runs[key] && this.sleepingTab(key)) return t("Tab kept in Rex");
    if (a?.where === "bg" || (this.runs[key] && this.bg[key])) return t("In the background (Claude Code)");
    return this.runs[key]?.rex || a?.where === "rex" ? t("In Rex") : a ? t("Running elsewhere") : "";
  }
  paneOf(key: string) {
    return Object.keys(this.panes).find((p) => this.panes[p]?.key === key);
  }
  /** On screen in some pane. */
  shown(key: string) {
    return Boolean(this.paneOf(key));
  }
  /** Take it off every pane. */
  unshow(key: string) {
    for (const p of Object.keys(this.panes)) if (this.panes[p]?.key === key) this.panes[p] = null;
    this.keepGroup();
  }
  private shownOpens() {
    return Object.values(this.panes).filter((o): o is Open => Boolean(o));
  }

  /** Split a pane in two: the new, empty one (right or below, or with `before` left or above)
   *  gets the focus. */
  split(pane: string, dir: "row" | "col", before = false) {
    const id = `p${++this.paneSeq}`;
    const swap = (n: Layout): Layout =>
      "pane" in n
        ? n.pane === pane
          ? { dir, a: before ? { pane: id } : n, b: before ? n : { pane: id }, ratio: 0.5 }
          : n
        : { ...n, a: swap(n.a), b: swap(n.b) };
    this.layout = swap(this.layout);
    this.panes[id] = null;
    this.focus = id;
    this.zoomed = null;
    this.keepGroup();
  }
  /** Close a pane (what it showed keeps running); the last one only empties. */
  closePane(pane: string) {
    if ("pane" in this.layout) return void (this.panes[pane] = null);
    const drop = (n: Layout): Layout =>
      "pane" in n ? n : "pane" in n.a && n.a.pane === pane ? n.b : "pane" in n.b && n.b.pane === pane ? n.a : { ...n, a: drop(n.a), b: drop(n.b) };
    this.layout = drop(this.layout);
    delete this.panes[pane];
    delete this.stages[pane];
    if (this.zoomed === pane) this.zoomed = null;
    if (this.focus === pane) {
      const first = (n: Layout): string => ("pane" in n ? n.pane : first(n.a));
      this.focus = first(this.layout);
    }
    this.keepGroup();
  }
  toggleZoom(pane: string) {
    this.zoomed = this.zoomed === pane ? null : pane;
  }
  get paneCount() {
    return Object.keys(this.panes).length;
  }

  async refresh() {
    try {
      const ws = await listWorkspaces();
      const have = new Set(ws.map((w) => folderKey(w.path)));
      for (const f of this.folders) {
        if (!have.has(folderKey(f))) ws.push({ name: f.split(/[\\/]/).filter(Boolean).pop() ?? f, path: f, saved: false, sessions: [] });
      }
      if (this.hidden.length) {
        const hide = new Set(this.hidden);
        for (const w of ws) w.sessions = w.sessions.filter((s) => !hide.has(s.id) || this.awake(s.id) || this.away(s.id));
      }
      // An empty folder that isn't in Project Manager or imported came only from conversations
      // now taken off the list (a worktree removed, say): nothing left to show.
      const kept = ws.filter((w) => w.sessions.length || w.saved || this.folders.some((f) => folderKey(f) === folderKey(w.path)));
      this.workspaces = await this.withWorktrees(kept);
      const listed = new Set(this.workspaces.flatMap((w) => w.sessions.map((s) => s.id)));
      for (const k of Object.keys(this.fresh)) if (listed.has(k)) delete this.fresh[k];
      // A new conversation gets its title from its first message: show it in the header too.
      const sessions = this.workspaces.flatMap((w) => w.sessions);
      for (const [p, o] of Object.entries(this.panes)) {
        const t = o && sessions.find((s) => s.id === o.key)?.title;
        if (o && t && t !== o.title) this.panes[p] = { ...o, title: t };
      }
    } catch (e) {
      this.error = String(e);
    }
  }

  /** Mark linked git worktrees (their repository and branch) and put each right after its
   *  repository, when that is listed too. */
  private async withWorktrees(ws: Workspace[]) {
    const info = await worktreeOf(ws.map((w) => w.path)).catch(() => []);
    ws.forEach((w, i) => info[i] && Object.assign(w, { worktreeOf: info[i]!.main, branch: info[i]!.branch }));
    const out = ws.filter((w) => !w.worktreeOf || !ws.some((m) => folderKey(m.path) === folderKey(w.worktreeOf!)));
    for (const w of ws.filter((x) => !out.includes(x))) {
      const at = out.findIndex((m) => folderKey(m.path) === folderKey(w.worktreeOf!));
      let end = at + 1;
      while (end < out.length && out[end].worktreeOf && folderKey(out[end].worktreeOf!) === folderKey(w.worktreeOf!)) end++;
      out.splice(end, 0, w);
    }
    return out;
  }

  /** Remove a git worktree (`git worktree remove`), and take its conversations off the list
   *  (Claude's files stay). Not while anything runs in it: Windows can't delete a folder a
   *  program is in. "dirty": it has changes not committed; ask, then call again with `force`. */
  async removeWorktree(repo: string, path: string, force = false): Promise<"dirty" | "busy" | void> {
    const k = folderKey(path);
    const inside = (p: string) => folderKey(p) === k || folderKey(p).startsWith(k + "\\");
    const ids = this.workspaces.filter((w) => inside(w.path)).flatMap((w) => w.sessions.map((s) => s.id));
    const running =
      ids.some((id) => this.canSleep(id) || this.sleepingTab(id)) ||
      Object.values(this.runs).some((r) => inside(r.cwd)) ||
      Object.values(this.shells).some((s) => inside(s.cwd));
    if (running) return "busy";
    try {
      await gitWorktreeRemove(repo, path, force);
    } catch (e) {
      if (String(e) === "dirty") return "dirty";
      throw e;
    }
    for (const id of ids) this.unshow(id);
    this.setHidden([...this.hidden.filter((x) => !ids.includes(x)), ...ids]);
    if (this.folders.some((f) => folderKey(f) === k)) this.removeFolder(path);
    await this.refresh();
  }

  toggle(path: string) {
    this.expanded[folderKey(path)] = !this.expanded[folderKey(path)];
    localStorage.setItem("expanded", JSON.stringify(this.expanded));
  }

  isExpanded(path: string) {
    return Boolean(this.expanded[folderKey(path)]);
  }

  viewOf(key: string): View {
    return this.views[key] ?? this.defaultView;
  }

  /** Roost runs it itself, in its terminal or its chat. */
  mine(key: string) {
    return Boolean(this.runs[key] || this.chats[key]?.running);
  }

  away(key: string): Away | null {
    if (this.mine(key)) return null;
    const b = this.bg[key];
    if (b?.pid) {
      let state = bgWord(b);
      if (state === "done" && (this.seenDone[key] || (this.shown(key) && this.focused))) state = "idle";
      return { where: "bg", state };
    }
    const r = this.rex?.convs.find((c) => c.id === key && !c.asleep);
    if (r) {
      let state = rexWord(r.state);
      if (state === "done" && (this.seenDone[key] || (this.shown(key) && this.focused))) state = "idle";
      return { where: "rex", state, kind: r.kind ?? undefined, rex: r };
    }
    const o = this.others[key];
    if (o) return { where: "other", state: o.status === "busy" ? "working" : o.status === "idle" ? "idle" : "blocked" };
    return null;
  }

  /** Terminals run in Rex (they keep running when Roost closes) unless Roost's own are chosen. */
  get useRex() {
    return Boolean(this.rex?.found && this.terminalHost !== "roost");
  }

  toggleKeep(key: string) {
    if (this.keep[key]) delete this.keep[key];
    else this.keep[key] = true;
    localStorage.setItem("keep", JSON.stringify(this.keep));
  }

  setTerminalHost(h: TerminalHost) {
    this.terminalHost = h;
    localStorage.setItem("terminalHost", h);
  }

  /** The word for its state: a conversation asleep in a Rex tab sleeps; one with nothing left
   *  running anywhere is hibernated. */
  wordOf(key: string) {
    const s = this.statusOf(key);
    return s === "asleep" && (key.startsWith("rex:") || this.sleepingTab(key)) ? t("Asleep") : STATUS_WORDS[s];
  }

  /** Its tab in Rex, asleep (Claude quit, the tab waits for Enter). */
  sleepingTab(key: string) {
    return this.rex?.found ? this.rex.convs.find((c) => c.id === key && c.asleep) : undefined;
  }

  /** A conversation's title, as the list has it. */
  titleOf(key: string) {
    return this.fresh[key]?.title ?? this.workspaces.flatMap((w) => w.sessions).find((s) => s.id === key)?.title;
  }

  statusOf(key: string): Status {
    if (key.includes(SUB)) {
      const [parent, id] = key.split(SUB);
      const s = this.subs[parent]?.find((x) => x.id === id);
      return s && subRunning(s) ? "working" : "idle";
    }
    const r = this.runs[key];
    if (r?.rex && this.sleepingTab(key)?.block_id === r.rex.block_id) return "asleep";
    const far = this.remoteOf(key)?.term;
    if (far && tabAsleep(far)) return "asleep";
    if (r) return r.state;
    if (far) {
      // On another Rex host: Claude's state if it reports one, else it just runs. A shell, or
      // Roost's holder, with no Claude in it: a tab waiting for Enter.
      const s = far.state;
      if (s === "working" || s === "blocked" || s === "done" || s === "error") return s;
      return !s && (SHELLS.includes(far.program) || far.program.startsWith("roost-hold")) ? "asleep" : "idle";
    }
    const c = this.chats[key];
    if (c?.running) return c.ask ? "blocked" : c.busy ? "working" : c.unseen ? "done" : "idle";
    const a = this.away(key);
    if (a) return a.state;
    if (c?.unseen) return "done";
    return "asleep";
  }

  workspaceName(cwd: string) {
    return this.workspaces.find((w) => folderKey(w.path) === folderKey(cwd))?.name ?? cwd.split(/[\\/]/).filter(Boolean).pop() ?? "Claude";
  }

  /** Run the conversation in Rex (a new terminal there, or the one it runs in) and show that
   *  terminal here. */
  async runInRex(key: string, cwd: string, title: string, fresh = false) {
    if (this.runs[key] || this.launching[key]) return;
    this.launching[key] = true;
    try {
      const r = await rexOpen(key, cwd, title, this.workspaceName(cwd), fresh, false);
      this.adopt(key, cwd, title, r);
    } catch (e) {
      this.error = `Rex: ${e}`;
    } finally {
      delete this.launching[key];
    }
  }

  /** Resume a conversation in its sleeping Rex tab (Enter, as on its screen). */
  wake(key: string, cwd: string, title: string) {
    const tab = this.sleepingTab(key);
    if (!tab || this.runs[key]) return;
    if (tab.old && this.bypass[key]) return void this.renew(key, cwd, title);
    this.adopt(key, cwd, title, tab, "starting", true);
  }

  /** Show a terminal that runs in Rex. */
  adopt(key: string, cwd: string, title: string, ids: RexIds, state: RunState = "starting", wake = false) {
    if (this.runs[key]) return;
    const rex = { session_id: ids.session_id, window_id: ids.window_id, block_id: ids.block_id };
    this.runs[key] = { key, cwd, argv: [], rex, title, state, since: Date.now(), wake };
  }

  /** Show a terminal of another Rex host. Its conversation lives on that machine, so only the
   *  terminal view: no chat, no files. */
  showRemote(host: RexHost, sessionId: string, term: RemoteTerm) {
    const key = `rex:${host.label}:${term.block_id}`;
    const title = this.remoteName(host.label, term);
    // Asleep in its tab: Enter resumes it, as on its screen.
    if (tabAsleep(term)) rexKeys(host.endpoint, sessionId, term.block_id, "\r").catch(() => {});
    this.toPark.delete(key);
    this.views[key] = "terminal";
    this.open = { key, cwd: term.cwd, title, host: host.label };
    if (!this.runs[key]) {
      const rex = { session_id: sessionId, window_id: term.window_id, block_id: term.block_id };
      this.runs[key] = { key, cwd: term.cwd, argv: [], rex, server: host.endpoint, title, state: term.state ? rexWord(term.state) : "idle", since: Date.now() };
    }
  }

  /** What runs on the other Rex hosts. */
  async pollRemotes() {
    if (this.pollingRemotes) return; // an offline host takes a while to give up
    this.pollingRemotes = true;
    const tick = this.remoteTicks++;
    await Promise.all(
      this.hosts.map(async (h) => {
        if (this.remotes[h.label]?.online === false && tick % 6) return; // offline: every 30 s
        const r = await rexRemote(h.endpoint).catch(() => null);
        if (!r) return;
        if (JSON.stringify(r) !== JSON.stringify(this.remotes[h.label])) {
          this.remotes[h.label] = r;
          if (r.online) localStorage.setItem("remotes", JSON.stringify(this.remotes));
        }
        for (const s of r.sessions)
          for (const t of s.terms) {
            const key = `rex:${h.label}:${t.block_id}`;
            if (this.runs[key] && t.state) this.setState(key, rexWord(t.state), t.kind ?? undefined);
            const word = t.state && rexWord(t.state);
            if (t.tab && (word === "idle" || word === "done")) this.remoteIdle[key] ??= Date.now();
            else delete this.remoteIdle[key];
            if (this.toPark.has(key) && tabAsleep(t)) this.park(h, s.session_id, t);
          }
      }),
    );
    this.pollingRemotes = false;
    this.pullRatios();
  }

  /** A terminal of another Rex host, by key. */
  remoteOf(key: string) {
    if (!key.startsWith("rex:")) return;
    const label = key.split(":")[1], block = key.slice(`rex:${label}:`.length);
    const host = this.hosts.find((h) => h.label === label);
    for (const s of this.remotes[label]?.sessions ?? []) {
      const term = s.terms.find((x) => x.block_id === block);
      if (host && term) return { host, session: s, term };
    }
  }

  /** A new tab in a space of another Rex host, shown here: Claude Code (typed into its shell,
   *  so that machine's own `claude` setup applies) or the shell alone. */
  async newRemote(host: RexHost, sessionId: string, claude: boolean) {
    const s = this.remotes[host.label]?.sessions.find((x) => x.session_id === sessionId);
    const cwd = s?.terms.find((x) => x.cwd)?.cwd ?? "";
    const label = claude ? t("New conversation") : t("Terminal");
    try {
      const r = await rexRemoteWindow(host.endpoint, sessionId, label, cwd, []);
      if (claude) await rexKeys(host.endpoint, sessionId, r.block_id, "claude\r");
      const term: RemoteTerm = { block_id: r.block_id, window_id: r.window_id, title: "", label, cwd, program: "", state: null, kind: null, tab: null, block_label: "" };
      this.showRemote(host, sessionId, term);
      this.pollRemotes();
    } catch (e) {
      this.error = `Rex: ${e}`;
    }
  }

  /** Claude in a lazy agent tab of another host quits (Ctrl+C twice); the tab waits for Enter. */
  sleepRemote(key: string) {
    const r = this.remoteOf(key);
    if (!r?.term.tab || !r.term.state) return;
    const { host, session, term } = r;
    delete this.remoteIdle[key];
    rexKeys(host.endpoint, session.session_id, term.block_id, "\x03").catch(() => {});
    setTimeout(() => rexKeys(host.endpoint, session.session_id, term.block_id, "\x03").catch(() => {}), 150);
  }
  /** A lazy agent tab Roost may close: not the last terminal of its space (the space would go
   *  too). One pane of a split goes alone; the others fill its tab. */
  canPark(key: string) {
    const r = this.remoteOf(key);
    return Boolean(r?.term.tab && r.session.terms.length > 1);
  }
  /** Close a terminal of another Rex host: what runs in it stops (a conversation's file stays
   *  on that machine). Its space goes too when it was the last. */
  async closeRemote(key: string) {
    const r = this.remoteOf(key);
    if (!r) return;
    const rename = this.renameLeft(key);
    try {
      await rexClose(r.host.endpoint, r.session.session_id, r.term.block_id);
    } catch (e) {
      return void (this.error = `Rex: ${e}`);
    }
    await rename();
    delete this.runs[key];
    delete this.remoteIdle[key];
    this.drop(key);
    this.forget(key);
    this.pollRemotes();
  }
  /** Off the screen: its pane closes when others are left, else it empties. */
  private drop(key: string) {
    const p = this.paneOf(key);
    if (p && this.paneCount > 1) this.closePane(p);
    else this.unshow(key);
  }
  /** Hibernate a lazy agent tab of another host: Claude quits, then the tab closes. It stays
   *  listed under its space, and opens again from there. */
  hibernateRemote(key: string) {
    const r = this.remoteOf(key);
    if (!r || !this.canPark(key)) return;
    if (tabAsleep(r.term)) return void this.park(r.host, r.session.session_id, r.term);
    this.toPark.add(key);
    this.sleepRemote(key);
  }
  private async park(host: RexHost, sessionId: string, term: RemoteTerm) {
    const key = `rex:${host.label}:${term.block_id}`;
    this.toPark.delete(key);
    if (!term.tab) return;
    const rename = this.renameLeft(key);
    const name = this.remoteName(host.label, term);
    try {
      await rexClose(host.endpoint, sessionId, term.block_id);
    } catch {
      return; // it woke, or the host is gone: leave it
    }
    await rename();
    const p: Parked = { id: term.tab[1] ?? term.block_id, session_id: sessionId, label: name, cwd: term.cwd, tab: term.tab };
    this.setParked(host.label, [...(this.parked[host.label] ?? []).filter((x) => x.id !== p.id), p]);
    delete this.runs[key];
    this.drop(key);
    this.forget(key);
    this.pollRemotes();
  }
  /** Open a hibernated tab again where it was, and resume its conversation. */
  async unpark(host: RexHost, p: Parked) {
    try {
      const r = await rexRemoteWindow(host.endpoint, p.session_id, p.label, p.cwd, p.tab);
      this.setParked(host.label, (this.parked[host.label] ?? []).filter((x) => x.id !== p.id));
      const term: RemoteTerm = { block_id: r.block_id, window_id: r.window_id, title: "", label: p.label, cwd: p.cwd, program: "", state: null, kind: null, tab: p.tab, block_label: "" };
      this.showRemote(host, p.session_id, term); // asleep: Enter resumes it
      this.pollRemotes();
    } catch (e) {
      this.error = `Rex: ${e}`;
    }
  }
  setParked(host: string, list: Parked[]) {
    this.parked[host] = list;
    localStorage.setItem("parked", JSON.stringify(this.parked));
  }

  /** Ask every connected Rex app (Rex for Mac) to show this conversation's terminal too. */
  async showInRexApps(key: string) {
    const r = this.runs[key];
    if (!r?.rex) return;
    try {
      const o = await rexOpen(key, r.cwd, r.title, this.workspaceName(r.cwd), false, true);
      if (!o.shown) this.error = t("No Rex app is connected");
    } catch (e) {
      this.error = `Rex: ${e}`;
    }
  }

  /** Ask Rex again now (after its place was set or its server started). */
  async refreshRex() {
    this.rex = await rexState().catch(() => this.rex);
  }

  /** What runs where outside Roost; and keep an open conversation that runs elsewhere in step
   *  with its file. */
  async pollAway() {
    try {
      const askRex = !this.rex || this.rex.found || this.ticks++ % 10 === 0;
      const [running, rex] = await Promise.all([claudeRunning(), askRex ? rexState() : Promise.resolve(this.rex!)]);
      const others = Object.fromEntries(running.map((r) => [r.id, r]));
      if (JSON.stringify(others) !== JSON.stringify(this.others)) this.others = others;
      if (JSON.stringify(rex) !== JSON.stringify(this.rex)) this.rex = rex;
      this.pullRatios();
      const now = Date.now();
      for (const c of rex.convs ?? []) {
        const run = this.runs[c.id];
        // Rex knows the state of the terminals Roost shows from it as well.
        if (run?.rex?.block_id === c.block_id && c.state) this.setState(c.id, rexWord(c.state), c.kind ?? undefined);
        else if (!run && c.state) {
          // Shown from Rex without a terminal of Roost's (a chat, or not open): same rule.
          const st = rexWord(c.state);
          if (st === "done" && this.shown(c.id) && this.focused) this.seenMark(c.id, true);
          else if (st !== "done" && st !== "idle") this.seenMark(c.id, false);
        }
        // Asleep in its tab and not on screen, or on screen as a chat: stop showing the terminal
        // (its tab stays in Rex).
        if (run?.rex?.block_id === c.block_id && c.asleep && !run.wake && (!this.shown(c.id) || this.viewOf(c.id) === "chat")) delete this.runs[c.id];
        if (run || c.asleep || (c.state !== "idle" && c.state !== "done")) delete this.rexIdle[c.id];
        else this.rexIdle[c.id] ??= now;
        if (c.asleep && c.held && !(c.id in this.sleptAt)) {
          this.sleptAt[c.id] = now;
          localStorage.setItem("sleptAt", JSON.stringify(this.sleptAt));
        } else if (!c.asleep) this.forgetSlept(c.id);
        if (c.asleep && this.toHibernate.has(c.id)) this.closeSleeping(c.id);
        // After an update, an asleep tab still waiting in an earlier Roost's holder gets this one's
        // (not while Roost shows it: its terminal is attached).
        if (c.old && c.asleep && !run && !this.shown(c.id) && !this.reheld.has(c.id)) {
          this.reheld.add(c.id);
          rexRehold(c.id).catch(() => {});
        }
        // Roost's tabs carry the conversation's name, also once a new one gets its title.
        const title = this.titleOf(c.id);
        if (c.held && title && c.label !== title && this.labeled[c.window_id] !== title) {
          this.labeled[c.window_id] = title;
          rexLabel(null, c.session_id, c.window_id, title).catch(() => delete this.labeled[c.window_id]);
        }
      }
    } catch {
      /* try again next time */
    }
    for (const o of this.shownOpens()) {
      if (!this.away(o.key) || this.chats[o.key]?.running) continue;
      const stamp = await chatStamp(o.key).catch(() => 0);
      if (this.stamps[o.key] !== undefined && stamp !== this.stamps[o.key] && this.chats[o.key]) {
        delete this.chats[o.key]; // read it again: the chat view follows what happens there
        if (this.viewOf(o.key) === "chat") this.chat(o.key, o.cwd);
      }
      this.stamps[o.key] = stamp;
    }
  }

  /** roost://open?id=<conversation> or ?pid=<Claude's process>: show that conversation. */
  async openLink(link: string) {
    let url: URL;
    try {
      url = new URL(link);
    } catch {
      return;
    }
    let id = url.searchParams.get("id");
    let cwd = "";
    const pid = Number(url.searchParams.get("pid"));
    if (!id && pid) {
      const r = (await claudeRunning()).find((x) => x.pid === pid);
      if (!r) return void (this.error = t("Roost can't find this Claude conversation (it may have just ended)"));
      id = r.id;
      cwd = r.cwd;
    }
    if (!id) return;
    const find = () => this.workspaces.find((w) => w.sessions.some((s) => s.id === id));
    if (!find()) await this.refresh();
    const w = find();
    const title = w?.sessions.find((s) => s.id === id)?.title ?? t("Conversation");
    cwd = w?.path ?? cwd;
    if (!cwd) return;
    this.expanded[folderKey(cwd)] = true;
    this.views[id] = "chat"; // from elsewhere: the chat view mirrors it, next to its files
    await this.pollAway();
    this.show(id, cwd, title);
  }

  private chat(key: string, cwd: string, isNew = false) {
    if (!this.chats[key]) {
      this.chats[key] = new Chat(key, cwd, isNew);
      this.chats[key].load();
    }
    return this.chats[key];
  }

  /** How a conversation opens when it has no view of its own yet. */
  setDefaultView(v: View) {
    this.defaultView = v;
    localStorage.setItem("view", v);
  }

  setSleepMinutes(m: number) {
    this.sleepMinutes = m;
    localStorage.setItem("sleepMinutes", String(m));
  }
  setDeepMinutes(m: number) {
    this.deepMinutes = m;
    localStorage.setItem("deepMinutes", String(m));
  }

  /** Idle long enough to sleep. */
  private dozed(since: number) {
    return this.sleepMinutes > 0 && Date.now() - since > this.sleepMinutes * 60_000;
  }

  /** Show what a sub-agent did (read only: it can't be resumed). */
  showSub(parent: string, cwd: string, s: SubAgent) {
    const key = parent + SUB + s.id;
    this.open = { key, cwd, title: s.description, sub: true };
    this.views[key] = "chat";
    this.subSeen[key] = s.modified;
    this.chat(key, cwd);
  }

  /** Sub-agents of the open conversation and of every one running; the open sub-agent's
   *  transcript is read again when it grows. */
  async pollSubs() {
    const ids = new Set([
      ...Object.keys(this.runs),
      ...Object.values(this.chats).filter((c) => c.running).map((c) => c.key),
      ...Object.keys(this.others),
      ...(this.rex?.convs ?? []).map((c) => c.id),
    ]);
    const opens = this.shownOpens();
    for (const o of opens) if (!o.host) ids.add(o.key.split(SUB)[0]);
    const subs = await listSubagents([...ids].filter((k) => !k.includes(":"))).catch(() => null);
    if (!subs) return;
    if (JSON.stringify(subs) !== JSON.stringify(this.subs)) this.subs = subs;
    for (const o of opens) {
      if (!o.sub) continue;
      const [parent, id] = o.key.split(SUB);
      const s = subs[parent]?.find((x) => x.id === id);
      if (s && s.modified !== this.subSeen[o.key]) {
        this.subSeen[o.key] = s.modified;
        delete this.chats[o.key];
        this.chat(o.key, o.cwd);
      }
    }
  }

  addFolder(path: string) {
    if (!this.folders.some((f) => folderKey(f) === folderKey(path))) this.folders.push(path);
    localStorage.setItem("folders", JSON.stringify(this.folders));
    this.expanded[folderKey(path)] = true;
    this.refresh();
  }
  removeFolder(path: string) {
    this.folders = this.folders.filter((f) => folderKey(f) !== folderKey(path));
    localStorage.setItem("folders", JSON.stringify(this.folders));
    this.refresh();
  }

  private saveShells() {
    localStorage.setItem("shells", JSON.stringify(this.shells));
  }
  /** A new shell terminal (in Rex when Rex is used) in a workspace. */
  async newShell(cwd: string, name: string, argv: string[]) {
    const key = "sh:" + (await newSessionId());
    this.expanded[folderKey(cwd)] = true;
    this.shells[key] = { key, cwd, title: name, argv };
    this.saveShells();
    this.showShell(key);
  }
  showShell(key: string) {
    const sh = this.shells[key];
    if (!sh) return;
    this.open = { key, cwd: sh.cwd, title: sh.title, shell: true };
    this.views[key] = "terminal";
    if (this.runs[key] || this.launching[key]) return;
    if (sh.rex) return void this.adopt(key, sh.cwd, sh.title, sh.rex, "idle");
    if (!this.useRex) return this.startTerminal(key, sh.cwd, sh.title, sh.argv, "idle"); // a shell never reports a state
    this.launching[key] = true;
    rexShell(sh.cwd, sh.title, this.workspaceName(sh.cwd), sh.argv, false)
      .then((ids) => {
        sh.rex = { session_id: ids.session_id, window_id: ids.window_id, block_id: ids.block_id };
        this.saveShells();
        this.adopt(key, sh.cwd, sh.title, sh.rex, "idle");
      })
      .catch((e) => (this.error = `Rex: ${e}`))
      .finally(() => delete this.launching[key]);
  }
  /** Close a shell terminal (its Rex tab too). */
  closeShell(key: string) {
    const sh = this.shells[key];
    if (sh?.rex) rexClose(null, sh.rex.session_id, sh.rex.block_id).catch(() => {});
    else if (this.runs[key]) termKill(key);
    this.dropShell(key);
  }
  /** Forget a shell that ended. */
  dropShell(key: string) {
    delete this.shells[key];
    delete this.runs[key];
    this.saveShells();
    this.unshow(key);
    this.forget(key);
  }

  /** Hibernate these: Claude quits and, in Rex, its tab closes too, so nothing of it runs (it
   *  opens again from Roost). Only the waiting screen may be left in a tab that closes. */
  hibernateAll(keys: string[]) {
    for (const key of keys) {
      if (isShell(key)) continue;
      if (this.bg[key]?.pid) {
        this.stopBg(key);
        continue;
      }
      if (this.sleepingTab(key)) this.closeSleeping(key);
      else if (this.awake(key) || this.away(key)?.where === "rex") {
        if (this.rex?.convs.some((c) => c.id === key) || this.runs[key]?.rex) this.toHibernate.add(key);
        this.sleepAll([key]);
      }
    }
  }
  private async closeSleeping(key: string) {
    this.toHibernate.delete(key);
    try {
      const [session, block] = await rexOnlyWaiting(key);
      delete this.runs[key];
      await rexClose(null, session, block);
      this.forgetSlept(key);
      this.refreshRex();
    } catch {
      /* not only waiting (a shell runs in it, or it woke): leave it */
    }
  }
  private forgetSlept(key: string) {
    if (!(key in this.sleptAt)) return;
    delete this.sleptAt[key];
    localStorage.setItem("sleptAt", JSON.stringify(this.sleptAt));
  }

  /** Put these conversations to sleep, wherever they run. */
  sleepAll(keys: string[]) {
    for (const key of keys) {
      if (isShell(key)) continue;
      if (this.bg[key]?.pid) {
        this.stopBg(key);
        continue;
      }
      const c = this.rex?.convs.find((x) => x.id === key && !x.asleep);
      if (this.runs[key] || this.chats[key]?.running) this.sleep(key);
      else if (c) {
        rexKeys(null, c.session_id, c.block_id, "\x03").catch(() => {});
        setTimeout(() => rexKeys(null, c.session_id, c.block_id, "\x03").catch(() => {}), 150);
      }
    }
  }
  /** Running where Roost can put it to sleep: its own terminal or chat, or a Rex tab (not a
   *  Claude someone started in VS Code or a terminal: Roost leaves those alone). */
  canSleep(key: string) {
    return !!(this.runs[key] || this.chats[key]?.running || this.bg[key]?.pid || this.rex?.convs.some((c) => c.id === key && !c.asleep));
  }
  /** Running in Roost, in Rex or anywhere else on this machine. */
  awake(key: string) {
    const s = this.statusOf(key);
    return s !== "asleep";
  }

  /** Move a conversation to the Recycle Bin. Only once it no longer runs. */
  /** Move a conversation's file to the Recycle Bin, and close the tab Rex keeps for it. One never
   *  sent has no file yet: it only leaves the list. */
  async deleteConversation(key: string) {
    if (this.awake(key) || this.away(key)) return void (this.error = t("This conversation is still running. Put it to sleep first, then delete it."));
    try {
      const tab = this.sleepingTab(key);
      if (this.bg[key]) await claudeAgent("rm", this.bg[key].id).catch(() => {}); // stopped: off Claude's list too
      if (!this.fresh[key])
        await deleteConversation(key).catch((e) => {
          // A Rex tab whose conversation was never sent has no file: closing the tab deletes it.
          if (!(tab && String(e).includes("Can't find this conversation's file"))) throw e;
        });
      if (tab) await rexClose(null, tab.session_id, tab.block_id).then(() => this.refreshRex(), () => {});
      delete this.fresh[key];
      delete this.chats[key];
      if (this.bypass[key]) this.toggleBypass(key);
      this.unshow(key);
      this.forget(key);
      this.setHidden(this.hidden.filter((k) => k !== key));
      await this.refresh();
    } catch (e) {
      this.error = t("Couldn't delete: {e}", { e: String(e) });
    }
  }

  /** Take a conversation off Roost's list; Claude's file stays (VS Code, a terminal or "Show
   *  them again" in Settings still find it). */
  async hide(key: string) {
    if (this.fresh[key]) return this.deleteConversation(key);
    this.setHidden([...this.hidden.filter((k) => k !== key), key]);
    if (!this.awake(key) && !this.away(key)) this.unshow(key);
    await this.refresh();
  }
  setHidden(keys: string[]) {
    this.hidden = keys;
    localStorage.setItem("hidden", JSON.stringify(keys));
  }

  /** Show a conversation. Chat view shows its history without starting Claude (that waits for
   *  the first message); terminal view starts Claude at once. */
  show(key: string, cwd: string, title: string) {
    this.open = { key, cwd, title };
    this.markSeen(key);
    if (this.viewOf(key) === "terminal") {
      const a = this.away(key);
      if (!this.runs[key] && this.bg[key]) return void this.attachBg(key, cwd, title);
      if (this.runs[key]) {
        if (this.runs[key].state === "done") this.setState(key, "idle");
      } else if (a?.where === "rex" && a.rex) {
        this.adopt(key, cwd, title, a.rex, a.state);
      } else if (!a && this.sleepingTab(key)) {
        this.wake(key, cwd, title);
      } else if (!a && this.useRex) {
        this.runInRex(key, cwd, title);
      } else if (!a) {
        this.startTerminal(key, cwd, title, this.claudeArgv(key, false));
      }
    } else {
      this.chat(key, cwd).unseen = false;
    }
  }

  async newConversation(cwd: string) {
    const key = await newSessionId();
    this.expanded[folderKey(cwd)] = true;
    const title = t("New conversation");
    this.fresh[key] = { cwd, title };
    this.open = { key, cwd, title };
    if (this.viewOf(key) !== "terminal") this.chat(key, cwd, true);
    else if (this.useRex) this.runInRex(key, cwd, title, true);
    else this.startTerminal(key, cwd, title, this.claudeArgv(key, true));
  }

  /** A new conversation that starts on `text` by itself, behind what is on screen: in Rex, where it
   *  goes on when Roost closes, else as a chat. */
  async handOut(key: string, cwd: string, title: string, text: string, bypass: boolean) {
    if (bypass !== Boolean(this.bypass[key])) await this.keepBypass(key, bypass);
    this.fresh[key] = { cwd, title };
    this.views[key] = this.useRex ? "terminal" : "chat";
    if (!this.useRex) {
      const c = this.chat(key, cwd, true);
      await c.send(text, () => this.shown(key), { model: prefs.p.chatModel, effort: prefs.p.chatEffort, bypass });
      if (c.error) throw c.error;
      return;
    }
    await workText(key, text);
    const r = await rexOpen(key, cwd, title, this.workspaceName(cwd), true, false);
    // Tried before, and its tab waits: Enter starts it.
    if (!r.started && this.sleepingTab(key)) await rexKeys(null, r.session_id, r.block_id, "\r");
  }

  /** Send a message into a conversation behind what is on screen, as if it had been typed there.
   *  False: not now (Claude is at work or asks something, something unsent is typed there, or the
   *  conversation isn't open). */
  async tell(key: string, cwd: string, text: string): Promise<boolean> {
    const r = this.runs[key], away = this.away(key);
    if (["working", "starting", "blocked", "asleep"].includes(this.statusOf(key)) || r?.draft || r?.server || this.bg[key]) return false;
    const tab = r?.rex ?? (away?.where === "rex" ? away.rex : undefined);
    if (tab || r) {
      const keys = (d: string) => (tab ? rexKeys(null, tab.session_id, tab.block_id, d) : Promise.resolve(termWrite(key, d)));
      await keys(`\x1b[200~${text}\x1b[201~`); // pasted: its line ends don't send it
      await new Promise((done) => setTimeout(done, 500));
      await keys("\r");
      return true;
    }
    if (away || this.useRex && this.viewOf(key) !== "chat") return false;
    const c = this.chat(key, cwd);
    await c.load();
    await c.send(text, () => this.shown(key), { model: prefs.p.chatModel, effort: prefs.p.chatEffort, bypass: Boolean(this.bypass[key]) });
    return !c.error;
  }

  /** Wake a conversation that is asleep or hibernated on a message, behind what is on screen. */
  async wakeWith(key: string, cwd: string, title: string, text: string) {
    if (!this.useRex || this.viewOf(key) === "chat") {
      this.views[key] = "chat";
      const c = this.chat(key, cwd);
      await c.load();
      await c.send(text, () => this.shown(key), { model: prefs.p.chatModel, effort: prefs.p.chatEffort, bypass: Boolean(this.bypass[key]) });
      if (c.error) throw c.error;
      return;
    }
    // Its holder starts Claude on what is in the file (hold.rs); an earlier Roost's doesn't look.
    await workText(key, text);
    const tab = this.sleepingTab(key);
    if (tab && !tab.old) return rexKeys(null, tab.session_id, tab.block_id, "\r");
    if (tab) {
      const [session, block] = await rexOnlyWaiting(key);
      const on = Boolean(this.runs[key]);
      delete this.runs[key];
      await rexClose(null, session, block);
      await this.refreshRex();
      const r = await rexOpen(key, cwd, title, this.workspaceName(cwd), false, false);
      if (on) this.adopt(key, cwd, title, r);
      return;
    }
    await rexOpen(key, cwd, title, this.workspaceName(cwd), false, false);
  }

  /** Switch a conversation between chat and terminal. Only one runs it at a time. */
  setView(key: string, view: View) {
    if (this.viewOf(key) === view || !this.open) return;
    this.views[key] = view;
    this.defaultView = view;
    localStorage.setItem("view", view);
    const { cwd, title } = this.open;
    if (view === "terminal") {
      if (this.bg[key]) {
        this.chats[key]?.stop();
        delete this.chats[key];
        return void this.attachBg(key, cwd, title);
      }
      const a = this.away(key);
      if (a) return void (a.where === "rex" && a.rex && this.adopt(key, cwd, title, a.rex, a.state));
      if (this.sleepingTab(key)) {
        this.chats[key]?.stop();
        delete this.chats[key];
        return void this.wake(key, cwd, title);
      }
      const c = this.chats[key];
      const unsaved = Boolean(c?.isNew || (this.fresh[key] && !c));
      c?.stop();
      delete this.chats[key];
      if (this.useRex) this.runInRex(key, cwd, title, unsaved);
      else this.startTerminal(key, cwd, title, this.claudeArgv(key, unsaved));
    } else if (this.runs[key]) {
      // The terminal's Claude quits; the chat shows the conversation at once, and reads it again
      // once Roost's own terminal has gone (term-exit). In Rex the tab stays, waiting (pollAway).
      this.sleep(key);
      this.chat(key, cwd);
    } else {
      this.chat(key, cwd);
    }
  }

  /** Claude Code's background sessions (running or stopped), by conversation. Claude runs them,
   *  not a terminal: Roost shows one with `claude attach`, never `--resume` (that would copy it). */
  bg = $state<Record<string, BgAgent>>({});
  /** Since when each running background session has been idle (to sleep it). */
  private bgIdle: Record<string, number> = {};
  async pollBg() {
    const list = await claudeAgents().catch(() => null);
    if (!list) return;
    const bg = Object.fromEntries(list.map((a) => [a.session_id, a]));
    if (JSON.stringify(bg) !== JSON.stringify(this.bg)) this.bg = bg;
    for (const a of list) {
      const key = a.session_id, word = bgWord(a);
      if (this.runs[key] && a.pid) this.setState(key, word);
      if (a.pid && (word === "idle" || word === "done")) this.bgIdle[key] ??= Date.now();
      else delete this.bgIdle[key];
    }
  }
  /** Show a background session in a terminal: `claude attach` (which starts a stopped one again). */
  private async attachBg(key: string, cwd: string, title: string) {
    const b = this.bg[key];
    if (!b || this.runs[key] || this.launching[key]) return;
    const argv = ["claude", "attach", b.id];
    if (!this.useRex) return this.startTerminal(key, cwd, title, argv);
    this.launching[key] = true;
    try {
      this.adopt(key, cwd, title, await rexShell(cwd, title, this.workspaceName(cwd), argv, false));
    } catch (e) {
      this.error = `Rex: ${e}`;
    } finally {
      delete this.launching[key];
    }
  }
  /** Sleep a background session: its process ends, the conversation stays (opening it starts it again). */
  private stopBg(key: string) {
    const b = this.bg[key];
    if (!b?.pid) return;
    delete this.bgIdle[key];
    claudeAgent("stop", b.id).then(() => this.pollBg(), (e) => (this.error = String(e)));
  }

  /** Conversations whose Claude runs with its permission checks bypassed (toggleBypass). */
  bypass = $state<Record<string, true>>(JSON.parse(localStorage.getItem("bypass") ?? "{}"));
  /** How Roost's own terminal starts a conversation's Claude. */
  private claudeArgv(key: string, fresh: boolean) {
    return ["claude", fresh ? "--session-id" : "--resume", key, ...(this.bypass[key] ? ["--dangerously-skip-permissions"] : [])];
  }
  /** Bypass a conversation's permission checks, or check again: Claude runs that way from its
   *  next start, so a running one starts again now (chat: with the next message). */
  async toggleBypass(key: string) {
    try {
      await this.keepBypass(key, !this.bypass[key]);
    } catch (e) {
      return void (this.error = String(e));
    }
    if (this.runs[key] && !this.runs[key].server) this.restart(key);
  }

  private async keepBypass(key: string, on: boolean) {
    await setBypass(key, on); // for its Rex tab's holder
    if (on) this.bypass[key] = true;
    else delete this.bypass[key];
    localStorage.setItem("bypass", JSON.stringify(this.bypass));
  }

  startTerminal(key: string, cwd: string, title: string, argv: string[], state: RunState = "starting") {
    this.runs[key] = { key, cwd, argv, title, state, since: Date.now() };
  }

  /** Terminal: quit Claude the normal way (Ctrl+C twice), forcing it after 4 s (in Rex: closing
   *  its terminal). Chat: stop it. */
  sleep(key: string) {
    if (this.bg[key]) return this.stopBg(key); // Ctrl+C in `claude attach` would reach the session itself
    const rex = this.runs[key]?.rex;
    if (rex) {
      const { since } = this.runs[key];
      // Claude quits; its tab stays in Rex with the conversation's name, Enter resumes it there.
      const quit = () => {
        rexWrite(key, "\x03");
        setTimeout(() => rexWrite(key, "\x03"), 150);
      };
      quit();
      // Text in its input took the first. Not if it was woken again meanwhile (its state changed).
      setTimeout(() => this.runs[key]?.since === since && this.statusOf(key) !== "asleep" && quit(), 4000);
    } else if (this.runs[key]) {
      const run = this.runs[key];
      termWrite(key, "\x03");
      setTimeout(() => termWrite(key, "\x03"), 150);
      // Only this terminal: it may have been started again meanwhile.
      setTimeout(() => this.runs[key] === run && termKill(key), 4000);
    } else {
      this.chats[key]?.stop();
    }
  }

  /** Keys typed into a terminal: text without Enter is a draft, Enter sends it. */
  typed(key: string, data: string) {
    const r = this.runs[key];
    if (!r) return;
    if (data.includes("\r") || data === "\x03") r.draft = false; // Enter sends it, Ctrl+C clears it
    else if (!data.startsWith("\x1b") && /[^\x00-\x1f\x7f]/.test(data)) r.draft = true;
  }

  /** Quit Claude and resume the conversation at once: it starts again with the newest Claude Code
   *  installed. On Windows Claude Code has no /restart, so Roost does it (typed: the person typed
   *  /restart into Claude's input, which is cleared first). Chat: the next message starts it. */
  restart(key: string, typed = false) {
    const r = this.runs[key];
    if (this.bg[key]) return; // Claude's background session: `claude respawn` is Claude Code's
    if (!r || r.server || isShell(key)) {
      if (this.chats[key]?.running) this.chats[key].stop();
      return;
    }
    this.restarting.add(key);
    r.draft = false;
    const keys = (d: string) => (r.rex ? rexWrite(key, d) : termWrite(key, d));
    const quit = () => (keys("\x03"), setTimeout(() => keys("\x03"), 150)); // Ctrl+C twice
    if (typed) keys("\x03"); // clears "/restart" from Claude's input
    setTimeout(quit, typed ? 200 : 0);
    if (!r.rex) {
      // Roost's own terminal: started again once it exits (term-exit); forced if Claude won't quit.
      return void setTimeout(() => this.runs[key] === r && termKill(key), 4000);
    }
    // In Rex the tab stays, waiting for Enter once Claude has quit (hold.rs): press it.
    const started = Date.now();
    let again = false;
    const wait = setInterval(() => {
      if (this.runs[key] !== r || Date.now() - started > 20_000) return void (clearInterval(wait), this.restarting.delete(key));
      if (this.statusOf(key) !== "asleep") {
        if (!again && Date.now() - started > 4000) (again = true), quit(); // text in its input took the first
        return;
      }
      clearInterval(wait);
      this.restarting.delete(key);
      if (this.sleepingTab(key)?.old && this.bypass[key]) return void this.renew(key, r.cwd, r.title);
      rexWrite(key, "\r");
      this.setState(key, "starting");
    }, 500);
  }
  /** Resume a conversation asleep in a tab of an earlier Roost's holder: that holder doesn't
   *  know this Roost's options (bypass), so the tab makes way for one with this Roost's holder,
   *  which starts Claude as asked. Something running in it (the shell `q` opens): Enter there. */
  private async renew(key: string, cwd: string, title: string) {
    const run = this.runs[key];
    try {
      const [session, block] = await rexOnlyWaiting(key);
      delete this.runs[key];
      await rexClose(null, session, block);
      await this.refreshRex();
      await this.runInRex(key, cwd, title);
    } catch {
      if (run && this.runs[key] === run) rexWrite(key, "\r");
    }
  }

  setState(key: string, state: RunState, kind?: string) {
    const r = this.runs[key];
    if (!r) return;
    // "done" means it finished while nobody was looking: if it is on screen, or was since, it is
    // just idle.
    if (state === "done" && this.shown(key) && document.hasFocus()) this.seenMark(key, true);
    else if (state !== "done" && state !== "idle") this.seenMark(key, false);
    if (state === "done" && this.seenDone[key]) state = "idle";
    if (r.state !== state || r.kind !== kind) Object.assign(r, { state, kind, since: Date.now() });
  }

  /** Back in Roost: the conversation on screen has now been seen. */
  private seen() {
    for (const o of this.shownOpens()) {
      const c = this.chats[o.key];
      if (c?.unseen && this.viewOf(o.key) === "chat") c.unseen = false;
      this.markSeen(o.key);
    }
  }

  /** If it says it finished, that has now been seen: idle until it works again. */
  private markSeen(key: string) {
    const r = this.runs[key];
    const raw = r ? r.state : this.rex?.convs.find((c) => c.id === key && !c.asleep)?.state;
    if (!raw || (r ? raw !== "done" : rexWord(raw) !== "done")) return;
    this.seenMark(key, true);
    if (r) Object.assign(r, { state: "idle", since: Date.now() });
  }

  private seenMark(key: string, on: boolean) {
    if (Boolean(this.seenDone[key]) === on) return;
    if (on) this.seenDone[key] = true;
    else delete this.seenDone[key];
    localStorage.setItem("seenDone", JSON.stringify(this.seenDone));
  }

  async init() {
    await resetRuns().catch(() => {});
    window.addEventListener("focus", () => {
      this.focused = true;
      this.seen();
      if (this.ready) this.pollBg();
    });
    window.addEventListener("blur", () => (this.focused = false));
    // A splitter moved since: the group on screen keeps its new sizes.
    window.addEventListener("pagehide", () => this.group && this.keepGroup());
    window.addEventListener("roost-relayout", () => this.group && this.keepGroup());
    await this.refresh();
    this.ready = true;
    await listen<{ key: string; fields: Record<string, string> }>("term-status", ({ payload }) => {
      const st = payload.fields.state as RunState | undefined;
      if (st) this.setState(payload.key, st, payload.fields.kind);
    });
    await listen<{ key: string; resume: string | null }>("term-exit", ({ payload }) => {
      if (isShell(payload.key)) return this.dropShell(payload.key);
      const run = this.runs[payload.key];
      delete this.runs[payload.key];
      if (run?.server) return this.unshow(payload.key);
      if (run && this.restarting.delete(payload.key)) {
        // After the terminal is gone from the page, so a new one starts (not the old one kept).
        return void setTimeout(() => this.startTerminal(run.key, run.cwd, run.title, this.claudeArgv(run.key, false)), 50);
      }
      let key = payload.key;
      // Inside Claude the person may have switched to another conversation: follow it.
      const pane = this.paneOf(key);
      if (pane && payload.resume && payload.resume !== key) {
        key = payload.resume;
        this.panes[pane] = { ...this.panes[pane]!, key };
      }
      if (run && this.shown(key) && this.viewOf(payload.key) === "chat") {
        this.views[key] = "chat";
        delete this.chats[key];
        this.chat(key, run.cwd);
      }
      this.refresh();
    });
    await listen<{ key: string; error: string | null }>("chat-exit", ({ payload }) => {
      this.chats[payload.key]?.exited(payload.error);
      this.refresh();
    });
    setInterval(() => this.refresh(), 20_000);
    await this.pollBg();
    await this.pollAway();
    setInterval(() => this.pollAway(), 3000);
    // Each look starts Claude Code for a moment: with none of its background sessions running, now and
    // then is enough, and when the person comes back to the window.
    let looks = 0;
    setInterval(() => (Object.values(this.bg).some((b) => b.pid) || ++looks % 6 === 0) && this.pollBg(), 5000);
    setInterval(() => this.pollSubs(), 4000);
    const hosts = async () => {
      this.hosts = await rexHosts().catch(() => []);
      localStorage.setItem("hosts", JSON.stringify(this.hosts));
      await this.pollRemotes();
    };
    hosts();
    setInterval(hosts, 60_000);
    setInterval(() => this.pollRemotes(), 5000);
    // Links from Rex's "Open in Roost" (and any roost:// link), at launch and later.
    const links = (urls: string[] | null) => urls?.forEach((u) => this.openLink(u));
    links(await getCurrent().catch(() => null));
    await onOpenUrl(links).catch(() => {});
    setInterval(() => {
      for (const r of Object.values(this.runs)) {
        // Another host's terminals stay: Roost couldn't start them again.
        if (!r.server && !isShell(r.key) && !this.shown(r.key) && !this.keep[r.key] && !r.draft && (r.state === "idle" || r.state === "done") && this.dozed(r.since)) {
          this.sleep(r.key);
        }
      }
      for (const c of Object.values(this.chats)) {
        if (c.running && !c.busy && !c.ask && !this.shown(c.key) && !this.keep[c.key] && this.dozed(c.lastActive)) c.stop();
      }
      // Conversations in Rex that Roost doesn't show (started in a Rex app, or before Roost
      // started): the same rule.
      for (const c of this.rex?.convs ?? []) {
        const since = this.rexIdle[c.id];
        if (since && !this.runs[c.id] && !this.shown(c.id) && !this.keep[c.id] && this.dozed(since)) {
          delete this.rexIdle[c.id];
          rexKeys(null, c.session_id, c.block_id, "\x03").catch(() => {});
          setTimeout(() => rexKeys(null, c.session_id, c.block_id, "\x03").catch(() => {}), 150);
        }
        // Asleep in its tab long enough: hibernate (the tab closes).
        const slept = this.sleptAt[c.id];
        if (c.asleep && slept && this.deepMinutes > 0 && Date.now() - slept > this.deepMinutes * 60_000 && !this.shown(c.id) && !this.keep[c.id]) this.closeSleeping(c.id);
      }
      // Claude's background sessions: the same rule.
      for (const [key, since] of Object.entries(this.bgIdle)) {
        if (!this.shown(key) && !this.keep[key] && this.dozed(since)) this.stopBg(key);
      }
      // Lazy agent tabs on other hosts: they sleep the same way, but never hibernate on their
      // own (that machine's Rex app would lose the tab, its only way back to the conversation).
      for (const [key, since] of Object.entries(this.remoteIdle)) {
        if (!this.shown(key) && !this.keep[key] && this.dozed(since)) this.sleepRemote(key);
      }
    }, 60_000);
  }
}

export const store = new Store();
