// The file panel of one folder: its tree (listed folder by folder as they are opened), what git
// says changed, and the files open in the editor. Polled while on screen, so edits Claude makes
// show up without a file watcher.
import type { EditorState } from "@codemirror/state";
import { fsList, fsRead, fsStat, fsWrite, gitStatus, gitHead, folderKey, type Entry, type Change } from "./api";
import { t } from "./i18n.svelte";

export type Tab = {
  path: string;
  name: string;
  saved: string; // the text on disk, without BOM and with \n line ends
  mtime: number;
  bom: boolean;
  crlf: boolean;
  dirty: boolean;
  diff: boolean; // show the changes against the last commit
  head?: string | null; // the last committed text; null: not committed; undefined: not asked
  stale: boolean; // changed on disk while it had unsaved edits
  gone: boolean; // deleted on disk
  closing: boolean; // asked to close with unsaved edits: the next click discards them
  error?: string;
  /** Not a file: a pull request, an issue or a commit shown in this tab (GhView.svelte). */
  view?: { kind: "pr" | "issue" | "commit"; ref: string };
};

const BOM = String.fromCharCode(0xfeff);

function decode(t: string) {
  const bom = t.startsWith(BOM);
  if (bom) t = t.slice(1);
  const crlf = t.includes("\r\n");
  return { text: crlf ? t.replace(/\r\n/g, "\n") : t, bom, crlf };
}
const lf = (t: string | null) => (t == null ? null : decode(t).text);
export const baseName = (p: string) => p.slice(Math.max(p.lastIndexOf("\\"), p.lastIndexOf("/")) + 1);

export class Files {
  children = $state<Record<string, Entry[]>>({});
  expanded = $state<Record<string, boolean>>({});
  changes = $state<Change[] | null>(null);
  tabs = $state<Tab[]>([]);
  active = $state<string | null>(null);
  showChanges = $state(true);
  /** Editor states of open files (keeps each one's undo history). Not reactive. */
  states = new Map<string, EditorState>();
  /** The text in the editor right now (set by the editor while it is on screen). */
  liveText: (() => string) | null = null;
  private lastChanges = "";
  private polling = false;

  constructor(public cwd: string) {}

  /** Change status by folderKey of each changed file; folders holding changes get "•". */
  status = $derived.by(() => {
    const m: Record<string, string> = {};
    const root = folderKey(this.cwd);
    for (const c of this.changes ?? []) {
      let k = folderKey(c.path);
      m[k] = c.status;
      while ((k = k.slice(0, k.lastIndexOf("\\"))).length > root.length) m[k] ??= "•";
    }
    return m;
  });

  get tab() {
    return this.tabs.find((t) => t.path === this.active);
  }

  /** Path relative to the folder, for display. */
  rel(p: string) {
    return folderKey(p).startsWith(folderKey(this.cwd) + "\\") ? p.slice(this.cwd.replace(/[\\/]+$/, "").length + 1) : p;
  }

  async list(dir: string) {
    try {
      const entries = await fsList(dir);
      if (JSON.stringify(entries) !== JSON.stringify(this.children[dir])) this.children[dir] = entries;
    } catch {
      delete this.children[dir];
      delete this.expanded[dir];
    }
  }

  toggleDir(path: string) {
    this.expanded[path] = !this.expanded[path];
    if (this.expanded[path]) this.list(path);
  }

  async open(path: string, diff = false) {
    let tab = this.tabs.find((t) => t.path === path);
    if (!tab) {
      this.tabs.push({ path, name: baseName(path), saved: "", mtime: 0, bom: false, crlf: false, dirty: false, diff, stale: false, gone: false, closing: false });
      tab = this.tabs[this.tabs.length - 1];
      await this.read(tab);
      if (this.changes !== null) tab.head = lf(await gitHead(path));
    }
    if (diff && typeof tab.head === "string") tab.diff = true;
    this.active = path;
  }

  /** A tab for a pull request, an issue or a commit (its number or hash in `ref`). */
  openView(kind: "pr" | "issue" | "commit", ref: string, name: string) {
    const path = `${kind}:${ref}`;
    if (!this.tabs.some((t) => t.path === path))
      this.tabs.push({ path, name, saved: "", mtime: 0, bom: false, crlf: false, dirty: false, diff: false, stale: false, gone: false, closing: false, view: { kind, ref } });
    this.active = path;
  }

  private async read(tab: Tab) {
    try {
      const r = await fsRead(tab.path);
      const d = decode(r.text);
      Object.assign(tab, { saved: d.text, bom: d.bom, crlf: d.crlf, mtime: r.mtime, dirty: false, stale: false, gone: false, error: undefined });
      if (this.active !== tab.path) this.states.delete(tab.path); // rebuilt from the new text when shown
    } catch (e) {
      tab.error = String(e);
    }
  }

  /** Throw away unsaved edits and take the file from disk. */
  reload(tab: Tab) {
    return this.read(tab);
  }

  close(path: string, force = false) {
    const i = this.tabs.findIndex((t) => t.path === path);
    if (i < 0) return;
    const t = this.tabs[i];
    if (t.dirty && !force && !t.closing) {
      t.closing = true;
      return;
    }
    this.tabs.splice(i, 1);
    this.states.delete(path);
    if (this.active === path) this.active = (this.tabs[i] ?? this.tabs[i - 1])?.path ?? null;
  }

  /** Save the editor's text. With force, overwrite even if the file changed on disk. */
  async save(tab: Tab, text: string, force = false) {
    let out = tab.crlf ? text.replace(/\n/g, "\r\n") : text;
    if (tab.bom) out = BOM + out;
    try {
      tab.mtime = await fsWrite(tab.path, out, force || tab.gone ? null : tab.mtime);
      Object.assign(tab, { saved: text, dirty: false, stale: false, gone: false, closing: false });
      this.poll();
    } catch (e) {
      if (String(e) === "changed") tab.stale = true;
      else tab.error = t("Couldn't save: {e}", { e: String(e) });
    }
  }

  /** Bring tree, git changes and open files up to date with the disk. */
  async poll() {
    if (this.polling) return;
    this.polling = true;
    try {
      const dirs = [this.cwd, ...Object.keys(this.expanded).filter((d) => this.expanded[d])];
      await Promise.all(dirs.map((d) => this.list(d)));

      const changes = await gitStatus(this.cwd);
      const sig = JSON.stringify(changes);
      if (sig !== this.lastChanges) {
        this.lastChanges = sig;
        this.changes = changes;
        // a commit changes the last committed text
        for (const t of this.tabs) if (!t.view) t.head = changes === null ? null : lf(await gitHead(t.path));
      }

      const open = this.tabs.filter((t) => !t.error && !t.view);
      const times = await fsStat(open.map((t) => t.path));
      open.forEach((t, i) => {
        const m = times[i];
        if (m === null) t.gone = true;
        else if (m !== t.mtime) {
          if (t.dirty) t.stale = true;
          else this.read(t);
        }
      });
    } finally {
      this.polling = false;
    }
  }
}

const all: Record<string, Files> = {};
export const filesFor = (cwd: string) => (all[folderKey(cwd)] ??= new Files(cwd));

/** The right-hand panel shows one page at a time: "turn" (every computer's), "files" and "git"
 *  (the open conversation's folder), or a mod's panel (`mod:<key>`). In a window too narrow to
 *  have it beside the conversation (+page.svelte says when) it is folded, and comes over the
 *  conversation while it is asked for. */
const shown = $state({ wide: localStorage.getItem("panel") !== "0", over: false, narrow: false, page: localStorage.getItem("panelPage") ?? "turn" });
export const panel = {
  get open() { return shown.narrow ? shown.over : shown.wide; },
  get page() { return shown.page; },
  get narrow() { return shown.narrow; },
  set narrow(is) { if (is !== shown.narrow) Object.assign(shown, { narrow: is, over: false }); },
};
export function showPanel(open: boolean, page = shown.page) {
  shown.page = page;
  shown[shown.narrow ? "over" : "wide"] = open;
  if (!shown.narrow) localStorage.setItem("panel", open ? "1" : "0");
  localStorage.setItem("panelPage", page);
}
