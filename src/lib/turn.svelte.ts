// "Your turn": the conversations, on this computer and on the other Rex hosts, where Claude
// spoke last and the person hasn't answered. Claude Haiku (turn.rs) says for each whether it
// waits for them, in one sentence, with a date if there is one. An entry leaves when they
// answer, tick it, or put it off to a day; looking at it changes nothing.
import { turnRead, turnSort, type RexHost, type RemoteTerm } from "./api";
import { store, tabAsleep } from "./store.svelte";
import { prefs } from "./prefs.svelte";
import { LANGS, lang } from "./i18n.svelte";

/** N: waits for the person. O: finished, worth a look. D: later. */
export type TurnGroup = "N" | "O" | "D";
export type Entry = {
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
  /** When each host last answered. */
  seen: Record<string, number>;
};

const DAY = 86_400_000;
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

class Turn {
  private kept = $state<Kept>({
    since: Date.now() - 14 * DAY, sorted: {}, marks: {}, far: {}, seen: {},
    ...JSON.parse(localStorage.getItem("turn") ?? "{}"),
  });
  private now = $state(Date.now());
  private ticked = $state<Record<string, number>>({});
  /** Haiku is reading. */
  sorting = $state(false);
  /** Why it couldn't, the last time. */
  error = $state("");
  private retryAt = 0;
  private reading = false;
  /** Other hosts' terminals: the state last read, and when. */
  private read: Record<string, { sig: string; at: number }> = {};

  private save() {
    localStorage.setItem("turn", JSON.stringify(this.kept));
  }

  /** Every unanswered message, sorted or not. */
  private open = $derived.by(() => {
    const out: Omit<Entry, "group" | "say" | "tail" | "date" | "ticked">[] = [];
    for (const w of store.workspaces)
      for (const s of w.sessions) {
        const st = store.statusOf(s.id);
        if (st === "working" || st === "starting" || (!s.said && st !== "blocked")) continue;
        const at = s.said ? Date.parse(s.said) : null;
        if (st !== "blocked" && at! < this.kept.since) continue;
        out.push({ key: s.id, project: w.name, title: s.title, cwd: w.path, stamp: s.said ?? "", at, blocked: st === "blocked", recap: Boolean(s.recap), gone: false });
      }
    for (const [key, f] of Object.entries(this.kept.far)) {
      if (f.at && f.at < this.kept.since) continue;
      const term = store.remoteOf(key)?.term;
      if (term && farState(term) === "working") continue;
      const gone = !term && Boolean(store.remotes[f.host]?.online);
      out.push({ key, project: f.project, title: f.title, cwd: f.cwd, host: f.host, stamp: f.stamp, at: f.at, blocked: f.blocked, recap: f.recap, gone });
    }
    return out;
  });

  private entries = $derived.by(() => {
    const today = isoDay(this.now);
    const out: Entry[] = [];
    for (const e of this.open) {
      const s = this.kept.sorted[e.key]?.stamp === e.stamp ? this.kept.sorted[e.key] : undefined;
      const m = this.kept.marks[e.key]?.stamp === e.stamp ? this.kept.marks[e.key] : undefined;
      const ticked = e.key in this.ticked;
      if ((m?.done && !ticked) || (!s && !m && !e.blocked)) continue;
      const date = m?.until ?? s?.d ?? null;
      let group: TurnGroup = s?.g === "O" || s?.g === "F" ? "O" : s?.g === "D" ? "D" : "N";
      if (e.blocked) group = "N";
      else if (m?.until || group === "D") group = date && date <= today ? "N" : "D";
      if (e.gone && group === "O") continue;
      // Finished things are news for a few days.
      if (group === "O" && e.at && e.at < this.now - 3 * DAY) continue;
      out.push({ ...e, group, say: s?.say || s?.tail || "", tail: s?.tail ?? "", date: group === "O" ? null : date, ticked });
    }
    return out;
  });

  /** Waits for the person: a day that has come or is near first, then the newest (no time known:
   *  before those, so it doesn't sink out of sight). */
  mine = $derived.by(() => {
    const due = (e: Entry) => (e.date && daysTo(e.date, this.now) <= 7 ? daysTo(e.date, this.now) : 1000);
    return this.entries.filter((e) => e.group === "N").sort((a, b) => due(a) - due(b) || Number(b.blocked) - Number(a.blocked) || (b.at ?? this.now) - (a.at ?? this.now));
  });
  finished = $derived(this.entries.filter((e) => e.group === "O").sort((a, b) => (b.at ?? 0) - (a.at ?? 0)));
  later = $derived(this.entries.filter((e) => e.group === "D").sort((a, b) => (a.date ?? "9").localeCompare(b.date ?? "9")));
  /** Without the ones ticked a moment ago. */
  count = $derived(this.mine.filter((e) => !e.ticked).length);

  busy = $derived.by(() => {
    const out: Busy[] = [];
    for (const w of store.workspaces)
      for (const s of w.sessions)
        if (["working", "starting"].includes(store.statusOf(s.id))) out.push({ key: s.id, project: w.name, title: s.title, cwd: w.path, since: store.runs[s.id]?.since ?? null });
    for (const h of store.hosts)
      for (const s of store.remotes[h.label]?.sessions ?? [])
        for (const x of s.terms)
          if (farState(x) === "working")
            out.push({ key: `rex:${h.label}:${x.block_id}`, project: base(x.cwd), title: this.farTitle(h, x), cwd: x.cwd, host: h.label, since: x.since ? Date.parse(x.since) : null });
    return out;
  });

  /** The conversation's name, which Claude writes in the terminal's title, else the tab's. */
  private farTitle = (h: RexHost, x: RemoteTerm) => x.title.match(/^[✳\u2800-\u28ff]\s*(.+)/)?.[1] ?? store.remoteName(h.label, x);

  /** When a host that has been away for a while last answered. */
  lastSeen(host: string): number | null {
    const at = this.kept.seen[host];
    return store.remotes[host]?.online || !at || this.now - at < 180_000 ? null : at;
  }

  tick(e: Entry) {
    if (e.ticked) {
      delete this.ticked[e.key];
      delete this.kept.marks[e.key];
      return this.save();
    }
    this.kept.marks[e.key] = { stamp: e.stamp, done: true, t: Date.now() };
    const t = (this.ticked[e.key] = Date.now());
    setTimeout(() => this.ticked[e.key] === t && delete this.ticked[e.key], 4000);
    this.save();
  }
  putOff(e: Entry, until: string) {
    this.kept.marks[e.key] = { stamp: e.stamp, until, t: Date.now() };
    this.save();
  }

  show(e: Entry | Busy) {
    if (!e.host) return void store.show(e.key, e.cwd, e.title);
    const r = store.remoteOf(e.key);
    if (r) store.showRemote(r.host, r.session.session_id, r.term);
  }

  start() {
    // What hasn't come up for two months is over.
    const old = Date.now() - 60 * DAY;
    for (const list of [this.kept.sorted, this.kept.marks]) for (const [k, v] of Object.entries(list)) if (v.t < old) delete list[k];
    setInterval(() => {
      this.now = Date.now();
      this.readFar();
      this.sort();
    }, 5000);
  }

  /** Read the other hosts' terminals where something changed since the last time. */
  private async readFar() {
    if (this.reading) return;
    this.reading = true;
    let changed = false;
    for (const h of store.hosts) {
      const r = store.remotes[h.label];
      if (!r?.online) continue;
      if (Date.now() - (this.kept.seen[h.label] ?? 0) > 60_000) (this.kept.seen[h.label] = Date.now()), (changed = true);
      for (const x of r.sessions.flatMap((s) => s.terms)) {
        const key = `rex:${h.label}:${x.block_id}`, st = farState(x), was = this.read[key];
        if (!st) continue;
        const sig = st === "working" ? st : [st, x.since, x.title].join();
        // Again now and then: a short turn can pass between two looks.
        if (was?.sig === sig && (st === "working" || Date.now() - was.at < 300_000)) continue;
        this.read[key] = { sig, at: Date.now() };
        if (st === "working") continue;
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
          this.kept.far[key] = { host: h.label, project: base(x.cwd), title: this.farTitle(h, x), cwd: x.cwd, ...now, at, blocked: st === "blocked" };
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
