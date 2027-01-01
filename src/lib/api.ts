import { invoke, Channel } from "@tauri-apps/api/core";
import { t, lang } from "./i18n.svelte";

/** said: when Claude said the last thing, if nobody replied since. */
export type Session = { id: string; title: string; modified: number; said?: string | null;
  /** Claude has since written its own recap. */
  recap?: boolean };
export type Workspace = {
  name: string; path: string; saved: boolean; sessions: Session[];
  /** A linked git worktree: the repository's own folder and its branch (store.refresh fills these in). */
  worktreeOf?: string; branch?: string | null;
};

export const listWorkspaces = () => invoke<Workspace[]>("list_workspaces");
export type SubAgent = { id: string; description: string; finished: boolean; modified: number };
export const listSubagents = (ids: string[]) => invoke<Record<string, SubAgent[]>>("list_subagents", { ids });
export const newSessionId = () => invoke<string>("new_session_id");

export function termStart(key: string, cwd: string, argv: string[], cols: number, rows: number,
  onData: (bytes: Uint8Array) => void) {
  const ch = new Channel<ArrayBuffer | number[]>();
  ch.onmessage = (d) => onData(d instanceof ArrayBuffer ? new Uint8Array(d) : Uint8Array.from(d));
  return invoke<void>("term_start", { key, cwd, argv, cols, rows, onData: ch });
}
// One write at a time, so fast typing reaches the program in order.
let writes: Promise<unknown> = Promise.resolve();
export const termWrite = (key: string, data: string) =>
  (writes = writes.then(() => invoke<void>("term_write", { key, data })).catch(() => {}));
export const termResize = (key: string, cols: number, rows: number) => invoke<void>("term_resize", { key, cols, rows });
export const termKill = (key: string) => invoke<void>("term_kill", { key });
/** End Roost's own terminals and chats left from before the page (re)loaded: nothing shows them. */
export const resetRuns = () => invoke<void>("reset_runs");

/** start: byte offset of the oldest line returned (pass it as `before` for earlier ones); 0 at the beginning. */
export const chatHistory = (id: string, before?: number) =>
  invoke<{ lines: string[]; start: number }>("chat_history", { id, before: before ?? null });
export function chatStart(key: string, cwd: string, resume: boolean, opts: { model: string; effort: string; bypass?: boolean }, onEvent: (e: any) => void) {
  const ch = new Channel<any>();
  ch.onmessage = onEvent;
  return invoke<void>("chat_start", { key, cwd, resume, model: opts.model || null, effort: opts.effort || null, bypass: Boolean(opts.bypass), onEvent: ch });
}
/** A Claude Code background session (`claude --bg`, or ← while Claude is busy): runs under
 *  `claude daemon`; `pid` and `status` are gone once it is stopped. */
export type BgAgent = { id: string; session_id: string; cwd: string; name: string; status: string | null; state: string | null; pid: number | null };
export const claudeAgents = () => invoke<BgAgent[]>("claude_agents");
/** stop: its process ends, the conversation stays (attach starts it again); rm: off the list. */
export const claudeAgent = (cmd: "stop" | "rm", id: string) => invoke<void>("claude_agent", { cmd, id });
/** Run a conversation's Claude with its permission checks bypassed from its next start, or not. */
export const setBypass = (id: string, on: boolean) => invoke<void>("set_bypass", { id, on });
export const chatSend = (key: string, obj: unknown) => invoke<void>("chat_send", { key, line: JSON.stringify(obj) });
/** A picked image file as a data URL. */
export const attachImage = (path: string) => invoke<string>("attach_image", { path });
/** An image pasted into a terminal, saved to a temp file: its path. */
export const pasteImage = (data: string) => invoke<string>("paste_image", { data });
export const chatStop = (key: string) => invoke<void>("chat_stop", { key });
/** When the conversation's file last changed (ms); 0 when there is none yet. */
export const chatStamp = (id: string) => invoke<number>("chat_stamp", { id });

/** A Claude process running on this machine (in Roost, Rex, VS Code, a terminal...). */
export type Running = { id: string; pid: number; status: string; cwd: string };
export const claudeRunning = () => invoke<Running[]>("claude_running");

/** held: Roost's holder runs it, so its tab stays while Claude sleeps (asleep). label: the tab's name. */
export type RexConv = {
  id: string; session_id: string; window_id: string; block_id: string; state: string | null; kind: string | null;
  held: boolean; asleep: boolean; label: string;
  old: boolean; // held by an earlier Roost's holder
  cwd: string;
};
export type RexState = {
  found: boolean; // rex is installed
  path: string; // where (empty when not found)
  running: boolean; // its server is up
  coming: boolean; // not yet: its Windows service starts soon
  apps: number; // Rex apps connected that can show a session
  convs: RexConv[]; // conversations running in Rex
  sessions: { session_id: string; label: string; splits: RexSplit[] }[];
  error: string | null;
};
export const rexState = () => invoke<RexState>("rex_state");
/** Show the conversation in Rex, starting it there if it isn't running. shown: Rex apps that show it. */
export type RexOpened = { shown: number; started: boolean; session_id: string; window_id: string; block_id: string };
/** Run a conversation in Rex (its terminal if it runs there already); apps: also show it in every Rex app. */
/** Give an asleep tab held by an earlier Roost's holder this Roost's (rex.rs). */
/** The tab of a conversation asleep in Rex with only the waiting screen in it (rex.rs). */
export const rexOnlyWaiting = (id: string) => invoke<[string, string]>("rex_only_waiting", { id });
export const rexRehold = (id: string) => invoke<void>("rex_rehold", { id });
/** Download the installer, check it, then quit; it installs and starts the new Roost (update.rs). */
export const updateInstall = (url: string, sha256: string, version: string) => invoke<string>("update_install", { url, sha256, version });
export const rexOpen = (id: string, cwd: string, title: string, workspace: string, fresh: boolean, apps: boolean) =>
  invoke<RexOpened>("rex_open", { id, cwd, title, workspace, fresh, apps });
/** Show a Rex terminal in Roost: its screen, then what it prints. Roost takes its size. */
export function rexAttach(key: string, server: string | null, sessionId: string, blockId: string, cols: number, rows: number,
  onData: (bytes: Uint8Array) => void) {
  const ch = new Channel<ArrayBuffer | number[]>();
  ch.onmessage = (d) => onData(d instanceof ArrayBuffer ? new Uint8Array(d) : Uint8Array.from(d));
  return invoke<void>("rex_attach", { key, server, sessionId, blockId, cols, rows, onData: ch });
}
/** Type into a Rex terminal Roost doesn't show. server: null for this machine. */
export const rexClose = (server: string | null, sessionId: string, blockId: string) =>
  invoke<void>("rex_close", { server, sessionId, blockId });
export const rexShell = (cwd: string, title: string, workspace: string, argv: string[], apps: boolean) =>
  invoke<RexOpened>("rex_shell", { cwd, title, workspace, argv, apps });
/** Keep what a conversation about to start in Rex starts with, or forget it (work.rs). */
export const workText = (id: string, text: string | null) => invoke<void>("work_text", { id, text });
/** A new tab on another Rex host where Claude starts on `text`, as conversation `id` (work.rs). */
export const workRemote = (endpoint: string, sessionId: string, label: string, cwd: string, id: string, text: string, bypass: boolean, resume = false) =>
  invoke<RexOpened>("work_remote", { endpoint, sessionId, label, cwd, id, text, bypass, resume });
/** Where a project's repository stands: not committed; committed since `since` and not pushed. null: no repository. */
export type WorkGit = { head: string; dirty: string[]; unpushed: string[] };
export const workGit = (cwd: string, since?: string) => invoke<WorkGit | null>("work_git", { cwd, since });
/** Another Claude compares finished work with what was asked for (work.rs). `tell`: what to put right. */
export type Verdict = { ok: boolean; say: string; tell: string; tokens: number };
export const workCheck = (id: string, cwd: string, request: string, since: string | undefined, files: string[], language: string) =>
  invoke<Verdict>("work_check", { id, cwd, request, since, files, language });
/** To be done some day, without a conversation yet (todo.rs). */
export type Todo = { id: string; at: string; cwd: string; by: string | null; from: string | null; host: string | null; project: string | null; text: string };
export const todoSave = (todo: Todo) => invoke<void>("todo_save", { todo });
export const todoDrop = (endpoint: string | undefined, id: string) => invoke<void>("todo_drop", { endpoint, id });
/** A new tab in a session of another Rex host: `argv` in `cwd` (empty: that host's shell). */
export const rexRemoteWindow = (endpoint: string, sessionId: string, label: string, cwd: string, argv: string[]) =>
  invoke<RexOpened>("rex_remote_window", { endpoint, sessionId, label, cwd, argv });
export const listShells = () => invoke<[string, string[]][]>("list_shells");
export const deleteConversation = (id: string) => invoke<void>("delete_conversation", { id });
export type Worktree = { path: string; branch: string | null; current: boolean };
export type GitInfo = {
  root: string; branch: string | null; upstream: string | null; ahead: number; behind: number;
  worktrees: Worktree[]; log: { hash: string; subject: string; /** Seconds. */ when: number }[];
};
/** Files under `dir` matching the words of `query` (absolute paths, best first). */
export const fsFind = (dir: string, query: string) => invoke<string[]>("fs_find", { dir, query });
export const gitInfo = (cwd: string) => invoke<GitInfo | null>("git_info", { cwd });
export const gitWorktreeAdd = (cwd: string, branch: string) => invoke<string>("git_worktree_add", { cwd, branch });
/** Fails with "dirty" when it has changes not committed (then `force` removes them too). */
export const gitWorktreeRemove = (cwd: string, path: string, force: boolean) => invoke<void>("git_worktree_remove", { cwd, path, force });
export const worktreeOf = (paths: string[]) => invoke<({ main: string; branch: string | null } | null)[]>("worktree_of", { paths });
export const rexKeys = (server: string | null, sessionId: string, blockId: string, data: string) =>
  invoke<void>("rex_keys", { server, sessionId, blockId, data });
/** Name a Rex tab. */
/** Move the divider between two panes of a Rex tab (`ratio`: the share of `before`). */
export const rexResizePane = (server: string | null, sessionId: string, direction: string, before: string, after: string, ratio: number) =>
  invoke<void>("rex_resize_pane", { server, sessionId, direction, before, after, ratio });
/** Put a Rex terminal beside another of its session (`side`: before = left or top). */
export const rexMoveBlock = (server: string | null, sessionId: string, blockId: string, anchor: string, direction: string, side: string, ratio: number, label: string) =>
  invoke<void>("rex_move_block", { server, sessionId, blockId, anchor, direction, side, ratio, label });
/** A Rex terminal of a split tab moves to a tab of its own, named `label`. */
export const rexOwnTab = (server: string | null, sessionId: string, blockId: string, label: string) =>
  invoke<string>("rex_own_tab", { server, sessionId, blockId, label });
export const rexLabel = (server: string | null, sessionId: string, windowId: string, label: string) =>
  invoke<void>("rex_label", { server, sessionId, windowId, label });
/** Other Rex hosts (`rex hosts`), such as the Mac's server. */
export type RexHost = { label: string; endpoint: string };
export const rexHosts = () => invoke<RexHost[]>("rex_hosts");
export type RemoteTerm = { block_id: string; window_id: string; title: string; label: string; cwd: string; program: string; state: string | null; kind: string | null;
  /** When Claude reported that state. */
  since?: string | null;
  /** A lazy agent tab (claude-tab): the command that starts it again. No state: it waits for Enter. */
  tab: string[] | null;
  /** The pane's own name ("shell": none given). */
  block_label: string };
/** past: as it was last, not asked yet. */
export type Remote = { online: boolean; past?: boolean; sessions: { session_id: string; label: string; terms: RemoteTerm[]; splits: RexSplit[] }[]; error: string | null };
/** A Rex tab split into panes, as Rex lays it out: `split` nodes (direction, ratio, before,
 *  after) down to `block_id`s. `focused`: the pane last active. */
export type RexNode = { block_id?: string; rect?: number[]; split?: { direction: string; ratio: number; before: RexNode; after: RexNode } };
export type RexSplit = { window_id: string; focused?: string; layout: RexNode };
export const rexRemote = (endpoint: string) => invoke<Remote>("rex_remote", { endpoint });
/** What Claude said last on another host's terminal (`asking`: the question it shows), with a stamp of that text. */
export const turnRead = (endpoint: string, block: string, asking: boolean) => invoke<{ text: string; stamp: string; recap: boolean } | null>("turn_read", { endpoint, block, asking });
export type TurnItem = { id?: string; text?: string; written?: string };
export type TurnSorted = { tail: string; group: string | null; say: string; date: string | null };
/** One conversation's report by Claude itself (Roost's plugin, plugin.rs). Times: that computer's, ISO. */
export type TurnReport = {
  id: string; cwd: string; block: string; started: string; asked: string; said: string; tail: string; busy: boolean;
  ok: string; ok_at: string;
  items: { name: string; later: boolean; by: string | null; at: string; say: string; pick: string[] }[];
};
/** `endpoint`: another Rex host; else this computer. */
export const turnReports = (endpoint?: string) => invoke<{ turns: TurnReport[]; todos: Todo[] }>("turn_reports", { endpoint });
/** Roost's plugin there: none, on, old (this Roost has a newer one), off, other (a folder of that name that isn't it). */
export type PluginState = "none" | "on" | "old" | "off" | "other";
export const pluginState = (endpoint?: string) => invoke<PluginState>("plugin_state", { endpoint });
export const pluginSet = (endpoint: string | undefined, on: boolean) => invoke<void>("plugin_set", { endpoint, on });

/** Have Claude Haiku sort these (turn.rs); `ask` off: only each one's last paragraph. */
export const turnSort = (items: TurnItem[], today: string, language: string, ask: boolean) =>
  invoke<{ items: TurnSorted[]; error: string | null }>("turn_sort", { items, today, language, ask });
export const rexDetach = (key: string) => invoke<void>("rex_detach", { key });
let rexWrites: Promise<unknown> = Promise.resolve();
export const rexWrite = (key: string, data: string) =>
  (rexWrites = rexWrites.then(() => invoke<void>("rex_write", { key, data })).catch(() => {}));
export const rexResize = (key: string, cols: number, rows: number) => invoke<void>("rex_resize", { key, cols, rows }).catch(() => {});
export const rexActionInstalled = () => invoke<boolean>("rex_action_installed");
export const rexInstallAction = () => invoke<void>("rex_install_action");
/** Use the rex at this path (file or folder) from now on; answers its version. "" forgets it. */
export const rexUse = (path: string) => invoke<string>("rex_use", { path });
export const rexStart = () => invoke<void>("rex_start");

export type Entry = { name: string; path: string; dir: boolean };
/** status: M modified, A added, D deleted, R renamed, U untracked, C conflict. */
export type Change = { path: string; status: string };
export const fsList = (dir: string) => invoke<Entry[]>("fs_list", { dir });
export const fsRead = (path: string) => invoke<{ text: string; mtime: number }>("fs_read", { path });
export const fsStat = (paths: string[]) => invoke<(number | null)[]>("fs_stat", { paths });
/** Open a file in its app, or show it in its folder (`reveal`, and any type that could run). */
export const openFile = (path: string, reveal: boolean) => invoke<void>("open_file", { path, reveal });
/** Rejects with "changed" when the file changed on disk since `expected`. */
export const fsWrite = (path: string, text: string, expected: number | null) =>
  invoke<number>("fs_write", { path, text, expected });
/** A plugin, MCP server or skill of Claude Code and its switch (setup.rs). `holds`: a plugin's
 *  skills, agents and commands, and whether it has hooks and MCP servers. */
export type SetupItem = {
  kind: "plugin" | "mcp" | "skill"; name: string; ids: string[]; about: string; from: string[];
  holds: [number, number, number, boolean, boolean]; on: boolean; default: boolean; locked: string | null;
  /** When one of its skills was last used (ms), 0: never, null: it has none. */
  used: number | null;
};
/** How many tokens a new conversation there starts with, and each item that is on (by its first id),
 *  as Claude Code counts them. Takes a few seconds and asks no model. null: it can't tell. */
export const setupMeasure = (cwd?: string) => invoke<{ total: number; each: Record<string, number> } | null>("setup_measure", { cwd });
/** Without a folder: the switches for every project. */
export const setupRead = (cwd?: string) => invoke<SetupItem[]>("setup_read", { cwd });
export const setupSet = (cwd: string | undefined, kind: string, ids: string[], on: boolean) => invoke<void>("setup_set", { cwd, kind, ids, on });
/** null: the folder is not in a git repo. */
/** One fixed read from GitHub through the GitHub CLI (github.rs). */
export const ghRead = <T>(cwd: string, what: string, n?: number) => invoke<T>("gh_read", { cwd, what, n });
/** A commit's author, date and message (before a NUL), then its patch. */
export const gitShow = (cwd: string, hash: string) => invoke<string>("git_show", { cwd, hash });
export const gitStatus = (cwd: string) => invoke<Change[] | null>("git_status", { cwd });
/** null: the file is not in the last commit. */
export const gitHead = (path: string) => invoke<string | null>("git_head", { path });

/** Same folder, whatever the case or slash style. */
export const folderKey = (p: string) => p.replace(/\//g, "\\").replace(/\\+$/, "").toLowerCase();

export function ago(ms: number) {
  const s = (Date.now() - ms) / 1000;
  if (s < 60) return t("now");
  if (s < 3600) return t("{n}m", { n: Math.floor(s / 60) });
  if (s < 86400) return t("{n}h", { n: Math.floor(s / 3600) });
  if (s < 86400 * 30) return t("{n}d", { n: Math.floor(s / 86400) });
  return new Date(ms).toLocaleDateString(lang());
}
