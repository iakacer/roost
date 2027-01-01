// "Your turn": the conversations, on this computer and on the other Rex hosts, where Claude
// spoke last and the person hasn't answered. With Roost's plugin (plugin.rs) Claude itself
// reports each matter that waits for them, and strikes it when it is settled. In a conversation
// without it, Claude Haiku (turn.rs) says from the last message whether it waits for them, in one
// sentence, with a date if there is one. An entry leaves when they answer, tick it, or put it off
// to a day; looking at it changes nothing. What they answer here goes into the conversation by
// itself (answer.svelte.ts).
import { turnRead, turnSort, turnReports, pluginState, pluginSet, type PluginState, type RemoteTerm, type TurnReport } from "./api";
import { store, tabAsleep } from "./store.svelte";
import { work } from "./work.svelte";
import { answers, type Answer } from "./answer.svelte";
import { todos, type Item } from "./todos.svelte";
import { prefs } from "./prefs.svelte";
import { LANGS, lang } from "./i18n.svelte";

/** N: waits for the person. O: finished, worth a look. D: later. */
export type TurnGroup = "N" | "O" | "D";
export type Entry = {
  /** Its own: the conversation's key, with the matter's name if Claude reported it. */
  id: string;
  key: string;
  project: string;
  title: string;
  cwd: string;
  /** Another Rex host's label. */
  host?: string;
  /** What it is about: this very message (its time here, a stamp of its text elsewhere). */
  stamp: string;
  /** When Claude said it (ms), if known. */
  at: number | null;
  /** Claude stopped in the middle, for an answer or a permission. */
  blocked: boolean;
  /** Claude has since written its own recap: it may name something older that is still open. */
  recap: boolean;
  /** Its tab on the other host is closed. */
  gone: boolean;
  group: TurnGroup;
  /** One sentence, else the last paragraph. */
  say: string;
  tail: string;
  /** YYYY-MM-DD: the deadline, or the day it comes back. */
  date: string | null;
  /** Ticked a moment ago: still there, to take it back. */
  ticked: boolean;
  /** Not a conversation: something to be done some day. */
  todo?: Item;
  /** Answers Claude offers, the one it recommends first. */
  pick?: string[];
  /** The conversation's own id, if known (on another host the key names its tab). */
  conv?: string;
};
export type Busy = { key: string; project: string; title: string; cwd: string; host?: string; since: number | null };

type Sorted = { stamp: string; g: string; say: string; d: string | null; tail: string; recap?: boolean; tries: number; t: number };
type Mark = { stamp: string; done?: boolean; until?: string; t: number };
type Far = { host: string; project: string; title: string; cwd: string; stamp: string; text: string; at: number | null; blocked: boolean; recap: boolean };
type Kept = {
  /** Older than this when the list began: left out. */
  since: number;
  sorted: Record<string, Sorted>;
  marks: Record<string, Mark>;
  /** What was last read on other hosts: it stays while they are away. */
  far: Record<string, Far>;
  /** What Claude last reported there, by host. */
  reports: Record<string, TurnReport[]>;
  /** When each host last answered. */
  seen: Record<string, number>;
  /** The plugin wasn't wanted: not offered again (Settings has it). */
  declined?: boolean;
};

const DAY = 86_400_000;
/** A question, and not the ? of an address. */
const ASKS = /[?？](?![\w=&%/])/;
/** What was settled here stays a green light this long. */
const SITTING = 1_800_000;
/** An answer within this time is just talking: not worth sorting. */
const RIPE = 90_000;
const BATCH = 8;

/** A day on this computer's calendar, YYYY-MM-DD. */
export const isoDay = (d: Date | number) => {
  const x = new Date(d);
  return `${x.getFullYear()}-${String(x.getMonth() + 1).padStart(2, "0")}-${String(x.getDate()).padStart(2, "0")}`;
};
/** Days from today to `day` (below 0: past). */
export const daysTo = (day: string, now = Date.now()) => Math.round((Date.parse(day + "T00:00") - Date.parse(isoDay(now) + "T00:00")) / DAY);

const base = (p: string) => p.split(/[\\/]/).filter(Boolean).pop() ?? p;

/** Claude in a terminal of another host. One started by hand reports no state: its title says it
 *  (✳ waiting, a turning Braille sign working). */
function farState(term: RemoteTerm): "working" | "blocked" | "still" | null {
  if (tabAsleep(term)) return null;
  if (term.state) return term.state === "working" || term.state === "blocked" ? term.state : "still";
  if (term.program !== "claude" && !term.title.startsWith("✳")) return null;
  return /^[\u2800-\u28ff]/.test(term.title) ? "working" : "still";
}

/** What changes when it has something new to say. */
const sigOf = (x: RemoteTerm) => (farState(x) === "working" ? "working" : [farState(x), x.since, x.title].join());

/** The last sign of life in a report. */
const last = (r: TurnReport) => [r.started, r.asked, r.said].sort()[2];

type Open = Omit<Entry, "id" | "group" | "say" | "tail" | "date" | "ticked">;

class Turn {
  private kept = $state<Kept>({
    since: Date.now() - 14 * DAY, sorted: {}, marks: {}, far: {}, reports: {}, seen: {},
    ...JSON.parse(localStorage.getItem("turn") ?? "{}"),
  });
  private now = $state(Date.now());
  private ticked = $state<Record<string, number>>({});
  /** Looked once: an empty list is empty. */
  ready = $state(false);
  /** Haiku is reading. */
  sorting = $state(false);
  /** Why it couldn't, the last time. */
  error = $state("");
  private retryAt = 0;
  private reading = false;
  /** Other hosts' terminals: the state last read, and when. */
  private read: Record<string, { sig: string; at: number }> = {};
  /** Where the plugin was looked for since the host came up. */
  private checked = new Set<string>();
  /** When each host's reports were last read. */
  private readAt: Record<string, number> = {};

  private save() {
    localStorage.setItem("turn", JSON.stringify(this.kept));
  }

  /** Claude's own reports on this computer. */
  private here = $state.raw<TurnReport[]>([]);
  /** Roost's plugin, by host ("": this computer); of one that is away, what it was. */
  plugin = $state<Record<string, PluginState>>({});
  /** By conversation; of several in one terminal of another host, the last one. */
  private reports = $derived.by(() => {
    const out = new Map<string, TurnReport & { host?: string }>(this.here.map((r) => [r.id, r]));
    for (const [host, list] of Object.entries(this.kept.reports))
      for (const r of list) {
        const key = `rex:${host}:${r.block}`, was = out.get(key);
        if (r.block && (!was || last(was) < last(r))) out.set(key, { ...r, host });
      }
    return out;
  });
  /** Claude's report, unless it has gone on without the plugin since. `said`: its last message. */
  private report(key: string, said?: string | null) {
    const r = this.reports.get(key);
    if (!r || (!r.said && !r.items.length)) return;
    return !said || Date.parse(r.said) > Date.parse(said) - 120_000 ? r : undefined;
  }

  /** They spoke, Claude stopped without its hook (the plan's limit, an error) and that is its last
   *  word: then it isn't in the report. */
  private stalled(key: string, said: string | null | undefined) {
    const r = this.reports.get(key);
    return Boolean(said && r && r.asked > r.said && said > r.asked && this.now - Date.parse(said) > 30_000);
  }

  /** What Claude reported: one entry for each open matter; without any, the finished work. */
  private told = $derived.by(() => {
    const out: Omit<Entry, "ticked">[] = [];
    const add = (e: Pick<Entry, "key" | "project" | "title" | "cwd" | "host" | "gone">, r: TurnReport, working: boolean, said: string | null) => {
      const all = { ...e, blocked: false, recap: false };
      for (const m of r.items) {
        // They have answered something and Claude is at it: it may be settled in a moment.
        if (working && r.asked > m.at) continue;
        out.push({ ...all, id: `${e.key}#${m.name}`, stamp: m.at, at: Date.parse(m.at), group: m.later ? "D" : "N", say: m.say, tail: "", date: m.by, pick: m.pick ?? [], conv: r.id });
      }
      // Work of its own in the background may bring it back in a moment (or it is a server that
      // stays on).
      if (working || !said || (r.busy && this.now - Date.parse(said) < 3_600_000)) return;
      // They have spoken since: what Claude said last is answered (stalled() has the exception).
      if (r.asked > r.said) return;
      // What it left in this turn is above. Else what it came to; without that its last words, which
      // may ask something after all (also next to an older matter).
      if (r.items.some((m) => m.at >= r.asked)) return;
      const ok = r.ok && r.ok_at >= r.asked ? r.ok : "", asks = !ok && ASKS.test(r.tail);
      if (!ok && !asks && r.items.some((m) => !m.later)) return;
      out.push({ ...all, id: e.key, stamp: said, at: Date.parse(said), group: asks ? "N" : "O", say: ok || r.tail, tail: "", date: null, conv: r.id });
    };
    for (const w of store.workspaces)
      for (const s of w.sessions) {
        const r = this.report(s.id, s.said), st = store.statusOf(s.id);
        if (r && st !== "blocked") add({ key: s.id, project: w.name, title: s.title, cwd: w.path, gone: false }, r, st === "working" || st === "starting", s.said ?? null);
      }
    for (const [key, { host }] of this.reports) {
      const r = host && this.report(key);
      if (!r) continue;
      const term = store.remoteOf(key)?.term, st = term && farState(term);
      if (st === "blocked") continue;
      const title = (term && this.farTitle(host, term)) || base(r.cwd);
      add({ key, host, project: base(r.cwd), title, cwd: r.cwd, gone: !term && Boolean(store.remotes[host]?.online) }, r, st === "working", r.said > r.asked ? r.said : null);
    }
    return out;
  });

  /** Every other unanswered message, sorted or not. */
  private open = $derived.by(() => {
    const out: Open[] = [];
    for (const w of store.workspaces)
      for (const s of w.sessions) {
        const st = store.statusOf(s.id);
        if (st === "working" || st === "starting" || (!s.said && st !== "blocked")) continue;
        if (st !== "blocked" && this.report(s.id, s.said) && !this.stalled(s.id, s.said)) continue;
        const at = s.said ? Date.parse(s.said) : null;
        if (st !== "blocked" && at! < this.kept.since) continue;
        out.push({ key: s.id, project: w.name, title: s.title, cwd: w.path, stamp: s.said ?? "", at, blocked: st === "blocked", recap: Boolean(s.recap), gone: false });
      }
    for (const [key, f] of Object.entries(this.kept.far)) {
      if (f.at && f.at < this.kept.since) continue;
      const term = store.remoteOf(key)?.term;
      if (term && farState(term) === "working") continue;
      if (this.report(key) && !(f.blocked && term && farState(term) === "blocked")) continue;
      const gone = !term && Boolean(store.remotes[f.host]?.online);
      out.push({ key, project: f.project, title: f.title, cwd: f.cwd, host: f.host, stamp: f.stamp, at: f.at, blocked: f.blocked, recap: f.recap, gone });
    }
    return out;
  });

  private entries = $derived.by(() => {
    const today = isoDay(this.now);
    const out: Entry[] = [];
    const all: Omit<Entry, "ticked">[] = [...this.told];
    for (const x of todos.list) {
      const { host, project, cwd } = todos.place(x), id = `todo:${x.id}`;
      all.push({ id, key: id, project, title: "", cwd, host, stamp: x.at, at: Date.parse(x.at), blocked: false, recap: false, gone: false, group: "D", say: x.text, tail: "", date: x.by, todo: x });
    }
    for (const e of this.open) {
      const s = this.kept.sorted[e.key]?.stamp === e.stamp ? this.kept.sorted[e.key] : undefined;
      if (!s && !e.blocked && this.kept.marks[e.key]?.stamp !== e.stamp) continue;
      const group = s?.g === "O" || s?.g === "F" ? "O" : s?.g === "D" ? "D" : "N";
      // Nothing left to do there: its name says more than a sentence that says just that.
      const say = (s?.g === "F" && e.title) || s?.say || s?.tail || "";
      all.push({ ...e, id: e.key, group, say, tail: s?.tail ?? "", date: s?.d ?? null });
    }
    for (const e of all) {
      const m = this.kept.marks[e.id]?.stamp === e.stamp ? this.kept.marks[e.id] : undefined;
      const ticked = e.id in this.ticked;
      if (m?.done && !ticked) continue;
      const date = m?.until ?? e.date;
      let group = e.group;
      if (e.blocked) group = "N";
      else if (m?.until || group === "D") group = date && date <= today ? "N" : "D";
      if (e.gone && group === "O") continue;
      // Finished things are news for a few days.
      if (group === "O" && e.at && e.at < this.now - 3 * DAY) continue;
      out.push({ ...e, group, date: group === "O" ? null : date, ticked });
    }
    return out;
  });

  /** Waits for the person: a day that has come or is near first, then the newest (no time known:
   *  before those, so it doesn't sink out of sight). */
  mine = $derived.by(() => {
    const due = (e: Entry) => (e.date && daysTo(e.date, this.now) <= 7 ? daysTo(e.date, this.now) : 1000);
    return this.entries.filter((e) => e.group === "N").sort((a, b) => due(a) - due(b) || Number(b.blocked) - Number(a.blocked) || (b.at ?? this.now) - (a.at ?? this.now));
  });
  /** The one on top: it stays there until it is dealt with, whatever comes in. */
  private top = $state("");
  front = $derived(this.mine.find((e) => e.id === this.top && !e.ticked) ?? this.mine.find((e) => !e.ticked));
  next = $derived(this.mine.filter((e) => e !== this.front));
  bring(id: string) {
    this.top = id;
  }
  /** When each thing was settled here in this sitting. */
  private settled = $state<Record<string, number>>({});
  cleared = $derived(Object.values(this.settled).filter((t) => this.now - t < SITTING).length);
  /** What is being written to each, by entry. */
  drafts = $state<Record<string, string>>({});

  /** The person's words for Claude, into that conversation. */
  answer(e: Entry, said: string) {
    said = said.replace(/[\x00-\x08\x0b-\x1f\x7f]/g, "").trim(); // it may be typed into a terminal
    if (!said) return;
    // Others are open there too: Claude has to know which one this is about. And what Claude offered
    // as an answer is never a command of Claude Code's (!, /).
    const command = e.pick?.includes(said) && /^[!/]/.test(said);
    const many = e.id !== e.key && this.entries.filter((x) => x.key === e.key && x.group !== "O" && !x.ticked).length > 1;
    const { id, key, conv, cwd, title, project, host } = e;
    answers.add({ id, key, conv: conv ?? (host ? undefined : key), cwd, title, project, host, said, text: many || command ? `> ${e.say}\n\n${said}` : said });
    this.kept.marks[id] = { stamp: e.stamp, done: true, t: Date.now() };
    this.now = Date.now();
    if (e.group === "N") this.settled[id] = this.now;
    delete this.drafts[id];
    this.save();
  }
  /** Not sent, or it couldn't be: back on the list, with what was written. */
  takeBack(a: Answer) {
    answers.drop(a);
    delete this.kept.marks[a.id];
    delete this.settled[a.id];
    this.drafts[a.id] = a.said;
    this.top = a.id;
    this.save();
  }

  private done = $derived(this.entries.filter((e) => e.group === "O").sort((a, b) => (b.at ?? 0) - (a.at ?? 0)));
  /** Without what is being checked, or was found wrong: that has a card of its own. */
  finished = $derived(this.done.filter((e) => ![...work.checking, ...work.returned].some((g) => g.id === e.key)));
  later = $derived(this.entries.filter((e) => e.group === "D").sort((a, b) => (a.date ?? "9").localeCompare(b.date ?? "9") || (b.at ?? 0) - (a.at ?? 0)));
  /** Without the ones ticked a moment ago; with handed out work that didn't start or isn't right. */
  count = $derived(this.mine.filter((e) => !e.ticked).length + work.stopped.length + work.returned.length + answers.stopped.length);

  busy = $derived.by(() => {
    const out: Busy[] = [];
    for (const w of store.workspaces)
      for (const s of w.sessions)
        if (["working", "starting"].includes(store.statusOf(s.id))) out.push({ key: s.id, project: w.name, title: s.title, cwd: w.path, since: store.runs[s.id]?.since ?? null });
    for (const h of store.hosts)
      for (const s of store.remotes[h.label]?.sessions ?? [])
        for (const x of s.terms)
          if (farState(x) === "working")
            out.push({ key: `rex:${h.label}:${x.block_id}`, project: base(x.cwd), title: this.farTitle(h.label, x), cwd: x.cwd, host: h.label, since: x.since ? Date.parse(x.since) : null });
    return out;
  });

  /** The conversation's name, which Claude writes in the terminal's title, else the tab's. */
  private farTitle = (host: string, x: RemoteTerm) => x.title.match(/^[✳\u2800-\u28ff]\s*(.+)/)?.[1] ?? store.remoteName(host, x);

  /** When a host that has been away for a while last answered. */
  lastSeen(host: string): number | null {
    const at = this.kept.seen[host];
    return store.remotes[host]?.online || !at || this.now - at < 180_000 ? null : at;
  }

  tick(e: Entry) {
    if (e.ticked) {
      delete this.ticked[e.id];
      delete this.kept.marks[e.id];
      delete this.settled[e.id];
      return this.save();
    }
    if (e.group === "N") this.settled[e.id] = Date.now();
    if (!e.todo) this.kept.marks[e.id] = { stamp: e.stamp, done: true, t: Date.now() };
    const t = (this.ticked[e.id] = Date.now());
    setTimeout(() => {
      if (this.ticked[e.id] !== t) return;
      if (e.todo) todos.drop(e.todo);
      delete this.ticked[e.id];
    }, 4000);
    this.save();
  }
  putOff(e: Entry, until: string) {
    if (e.todo) return todos.change(e.todo, { by: until });
    this.kept.marks[e.id] = { stamp: e.stamp, until, t: Date.now() };
    this.save();
  }

  show(e: Entry | Busy) {
    if (!e.host) return void store.show(e.key, e.cwd, e.title);
    const r = store.remoteOf(e.key);
    if (r) store.showRemote(r.host, r.session.session_id, r.term);
  }

  start() {
    // What hasn't come up for three months is over.
    const old = Date.now() - 100 * DAY; // longer than Claude's reports are kept (90)
    for (const list of [this.kept.sorted, this.kept.marks]) for (const [k, v] of Object.entries(list)) if (v.t < old) delete list[k];
    this.checkPlugin("");
    answers.asked = (key, conv) => (this.reports.get(key) ?? [...this.reports.values()].find((r) => conv && r.id === conv))?.asked ?? "";
    answers.start();
    const look = async () => {
      this.now = Date.now();
      this.readFar();
      // Claude's own reports first: what is in them needs no sorting.
      const asked = Date.now();
      await turnReports().then((r) => ((this.here = r.turns), todos.read("", r.todos, asked)), () => {});
      work.finished(this.done.filter((e) => !e.host && !e.ticked).map((e) => ({ key: e.key, stamp: e.stamp, at: e.at ?? 0 })));
      this.sort();
      this.ready = true;
    };
    look();
    setInterval(look, 5000);
  }

  /** Is the plugin on that computer? An earlier one than this Roost's is brought up to date. */
  private async checkPlugin(host: string) {
    const at = store.hosts.find((h) => h.label === host)?.endpoint;
    try {
      this.plugin[host] = await pluginState(at);
      this.checked.add(host);
      if (this.plugin[host] === "old") await this.setPlugin(host, true);
    } catch {} // asked again when the host comes back
  }
  /** Have Claude report on that computer, from each conversation's next start, or no more (then it
   *  isn't offered again either). */
  async setPlugin(host: string, on: boolean) {
    await pluginSet(store.hosts.find((h) => h.label === host)?.endpoint, on);
    this.plugin[host] = on ? "on" : "off";
    if (!on) this.decline();
  }

  /** The computers it could be on and isn't: the offer to turn it on, until declined. */
  offer = $derived(this.kept.declined ? [] : ["", ...store.hosts.map((h) => h.label)].filter((h) => this.plugin[h] === "none" && (!h || store.remotes[h]?.online)));
  decline() {
    this.kept.declined = true;
    this.save();
  }

  /** Read the other hosts' terminals where something changed since the last time. */
  private async readFar() {
    if (this.reading) return;
    this.reading = true;
    let changed = false;
    for (const h of store.hosts) {
      const r = store.remotes[h.label];
      if (!r?.online) {
        this.checked.delete(h.label);
        continue;
      }
      if (!this.checked.has(h.label)) await this.checkPlugin(h.label);
      if (Date.now() - (this.kept.seen[h.label] ?? 0) > 60_000) (this.kept.seen[h.label] = Date.now()), (changed = true);
      const terms = r.sessions.flatMap((s) => s.terms);
      // Claude's reports: when something there changed, and now and then (a short turn can pass
      // between two looks).
      const moved = terms.some((x) => farState(x) && this.read[`rex:${h.label}:${x.block_id}`]?.sig !== sigOf(x));
      if (moved || Date.now() - (this.readAt[h.label] ?? 0) > 60_000) {
        try {
          const asked = Date.now(), { turns: now, todos: some } = await turnReports(h.endpoint);
          todos.read(h.label, some, asked);
          if (JSON.stringify(now) !== JSON.stringify(this.kept.reports[h.label] ?? [])) (this.kept.reports[h.label] = now), (changed = true);
          // Once more in a moment after a change: Claude's hook may still have been writing.
          this.readAt[h.label] = Date.now() - (moved ? 57_000 : 0);
        } catch {} // gone again: next time
      }
      for (const x of terms) {
        const key = `rex:${h.label}:${x.block_id}`, st = farState(x), was = this.read[key];
        if (!st) continue;
        const sig = sigOf(x);
        // Again now and then: a short turn can pass between two looks.
        if (was?.sig === sig && (st === "working" || Date.now() - was.at < 300_000)) continue;
        this.read[key] = { sig, at: Date.now() };
        if (st === "working" || (st !== "blocked" && this.report(key))) continue;
        try {
          const now = await turnRead(h.endpoint, x.block_id, st === "blocked");
          const old = this.kept.far[key];
          if (!now) {
            if (old) delete this.kept.far[key], (changed = true);
            continue;
          }
          if (old?.stamp === now.stamp && old.blocked === (st === "blocked")) {
            if (now.recap && !old.recap) Object.assign(old, { text: now.text, recap: true }), (changed = true);
            continue;
          }
          // Found at start, with no time on it: unknown, rather than "now".
          const at = x.since ? Date.parse(x.since) : was || old ? Date.now() : null;
          this.kept.far[key] = { host: h.label, project: base(x.cwd), title: this.farTitle(h.label, x), cwd: x.cwd, ...now, at, blocked: st === "blocked" };
          changed = true;
        } catch {
          delete this.read[key]; // gone again: next time
        }
      }
    }
    if (changed) this.save();
    this.reading = false;
  }

  /** Have what is new sorted, a few at a time, the newest first. */
  private async sort() {
    if (this.sorting) return;
    const ask = prefs.p.turnSort, now = Date.now();
    const todo = this.open
      .filter((e) => {
        if (!e.stamp || (this.kept.marks[e.key]?.stamp === e.stamp && this.kept.marks[e.key].done)) return false;
        if (!e.blocked && e.at && now - e.at < RIPE) return false;
        const s = this.kept.sorted[e.key];
        if (s?.stamp !== e.stamp) return true;
        if (!ask || now <= this.retryAt) return false;
        return s.g ? s.g !== "N" && e.recap && !s.recap : s.tries < 4;
      })
      .sort((a, b) => (b.at ?? now) - (a.at ?? now))
      .slice(0, BATCH);
    if (!todo.length) return;
    this.sorting = true;
    const asking = ask && now > this.retryAt;
    const r = await turnSort(
      todo.map((e) => ({ ...(e.host ? { text: this.kept.far[e.key]?.text ?? "" } : { id: e.key }), written: e.at ? isoDay(e.at) : undefined })),
      isoDay(now), LANGS[lang()], asking,
    ).catch((e) => ({ items: [], error: String(e) }));
    // Not logged in, or the plan's limit is reached: their own last words until it works again.
    this.error = asking ? (r.error ?? "") : this.error;
    if (r.error) this.retryAt = Date.now() + 600_000;
    todo.forEach((e, i) => {
      const x = r.items[i], was = this.kept.sorted[e.key];
      if (!x?.group && was?.stamp === e.stamp && was.g) {
        if (!r.error) was.recap = true; // a second look that said nothing: the first one stands
        return;
      }
      const tries = (was?.stamp === e.stamp ? was.tries : 0) + (asking && !r.error ? 1 : 0);
      this.kept.sorted[e.key] = { stamp: e.stamp, g: x?.group ?? "", say: x?.say ?? "", d: x?.date ?? null, tail: x?.tail ?? "", recap: e.recap, tries, t: Date.now() };
    });
    this.save();
    this.sorting = false;
    if (!r.error) this.sort();
  }
}

export const turn = new Turn();
