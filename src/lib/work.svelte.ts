// Work handed out in "Your turn": written there, it starts by itself in a new conversation of a
// project, on this computer or on another Rex host, and leaves the screen as it is. Until that
// conversation shows up in the lists by itself (turn.svelte.ts), this keeps track of it: a host
// that is asleep gets its work when it is back, and what didn't start says so.
import { rexRemote, workRemote, workText } from "./api";
import { store } from "./store.svelte";
import { t } from "./i18n.svelte";

export type Job = {
  /** The conversation's id from the start: Claude refuses one in use, so nothing runs twice. */
  id: string;
  /** Another Rex host's label. */
  host?: string;
  /** The project's name (there: its Rex space) and folder. */
  project: string;
  cwd: string;
  title: string;
  text: string;
  bypass: boolean;
  started?: number;
  /** Its terminal on the other host. */
  block?: string;
  error?: string;
};
/** Where work can go. */
export type Place = { host?: string; project: string; cwd: string };
type Kept = { jobs: Job[]; draft: string; place: string; spaces: Record<string, Place[]> };

/** Claude is up and at work within this time, or something is in its way. */
const SOON = 45_000;
/** What fits a program's command line on Windows. */
export const LONGEST = 30_000;

export const placeKey = (p: Place) => [p.host ?? "", p.project, p.cwd].join("\n");
const base = (p: string) => p.split(/[\\/]/).filter(Boolean).pop() ?? p;

class Work {
  private kept = $state<Kept>({ jobs: [], draft: "", place: "", spaces: {}, ...JSON.parse(localStorage.getItem("work") ?? "{}") });
  private now = $state(Date.now());

  constructor() {
    // Cut off while starting: again (see Job.id).
    for (const j of this.kept.jobs) if (!j.block && !j.error) delete j.started;
  }

  private save() {
    localStorage.setItem("work", JSON.stringify(this.kept));
  }

  get draft() {
    return this.kept.draft;
  }
  set draft(text: string) {
    this.kept.draft = text;
    this.save();
  }

  /** The projects here, then the spaces of each other host (of one that is away, as they were). */
  places = $derived([
    { host: "", list: store.workspaces.map((w): Place => ({ project: w.name, cwd: w.path })) },
    ...store.hosts.map((h) => ({ host: h.label, list: this.kept.spaces[h.label] ?? [] })),
  ].filter((g) => g.list.length));
  place = $derived.by(() => {
    const all = this.places.flatMap((g) => g.list);
    return all.find((p) => placeKey(p) === this.kept.place) ?? all[0];
  });
  setPlace(key: string) {
    this.kept.place = key;
    this.save();
  }
  /** Is that computer there now? */
  there = (host?: string) => !host || Boolean(store.remotes[host]?.online);

  /** Didn't start, or not yet: something may ask there first (is this folder trusted, say). */
  private stuck = (j: Job) => Boolean(j.error) || (Boolean(j.started) && this.there(j.host) && this.now - j.started! > SOON);
  stopped = $derived(this.kept.jobs.filter(this.stuck));
  waiting = $derived(this.kept.jobs.filter((j) => !this.stuck(j)));

  hand(bypass: boolean) {
    const text = this.kept.draft.trim(), p = this.place;
    if (!text || !p || text.length > LONGEST) return;
    this.kept.draft = "";
    const title = text.split("\n")[0].replace(/^[-\s]+/, "").slice(0, 60).trim() || "Claude";
    this.kept.jobs.push({ id: crypto.randomUUID(), ...p, title, text, bypass });
    this.kept.place = placeKey(p);
    this.save();
    this.look();
  }
  retry(j: Job) {
    delete j.error;
    delete j.block;
    delete j.started;
    this.save();
    this.look();
  }
  /** Off the list. What never ran goes back into the box. */
  drop(j: Job) {
    this.kept.jobs = this.kept.jobs.filter((x) => x.id !== j.id);
    if (!this.terminal(j)) {
      this.kept.draft = [j.text, this.kept.draft].filter(Boolean).join("\n\n");
      this.kept.place = placeKey(j);
      if (!j.host) {
        delete store.fresh[j.id];
        workText(j.id, null).catch(() => {});
      }
    }
    this.save();
  }

  /** Is there something to open for it? */
  terminal(j: Job) {
    if (j.host) return Boolean(j.block && store.remoteOf(`rex:${j.host}:${j.block}`));
    return Boolean(store.runs[j.id] || store.chats[j.id]?.running || store.away(j.id) || store.sleepingTab(j.id));
  }
  show(j: Job) {
    if (!j.host) return store.show(j.id, j.cwd, j.title);
    const r = store.remoteOf(`rex:${j.host}:${j.block}`);
    if (r) store.showRemote(r.host, r.session.session_id, r.term);
  }

  /** The conversation is at it, so the lists have it from here on. */
  private arrived(j: Job) {
    if (!j.host) return store.workspaces.some((w) => w.sessions.some((s) => s.id === j.id));
    const term = j.block && store.remoteOf(`rex:${j.host}:${j.block}`)?.term;
    if (!term) return false;
    return (term.state && term.state !== "idle") || /^[\u2800-\u28ff]/.test(term.title) || (term.state === "idle" && Date.now() - j.started! > 20_000);
  }

  private async begin(j: Job) {
    j.started = Date.now();
    this.save();
    try {
      if (!j.host) await store.handOut(j.id, j.cwd, j.title, j.text, j.bypass);
      else {
        const host = store.hosts.find((h) => h.label === j.host)!;
        const spaces = store.remotes[j.host].sessions.filter((s) => s.label === j.project);
        const space = spaces.find((s) => s.terms.some((x) => x.cwd === j.cwd)) ?? spaces[0];
        if (!space) throw t("{name} isn't open in Rex there", { name: j.project });
        try {
          j.block = (await workRemote(host.endpoint, space.session_id, j.title, j.cwd, j.id, j.text, j.bypass)).block_id;
          store.pollRemotes();
        } catch (e) {
          // It went to sleep just now: when it is back.
          const r = await rexRemote(host.endpoint).catch(() => null);
          if (r?.online) throw e;
          if (r) store.remotes[j.host] = r;
          delete j.started;
        }
      }
    } catch (e) {
      j.error = String(e);
    }
    this.save();
  }

  private ticks = 0;
  private look() {
    this.now = Date.now();
    if (!store.ready) return;
    for (const h of store.hosts) {
      const r = store.remotes[h.label];
      if (!r?.online || r.past) continue;
      // A space's folder: the one it is named after, else its first tab's. Not on Windows (work.rs).
      const list = r.sessions.flatMap((s): Place[] => {
        const cwds = s.terms.map((x) => x.cwd).filter((c) => c.startsWith("/"));
        const cwd = cwds.find((c) => base(c) === s.label) ?? cwds[0];
        return cwd ? [{ host: h.label, project: s.label, cwd }] : [];
      });
      if (JSON.stringify(list) !== JSON.stringify(this.kept.spaces[h.label])) (this.kept.spaces[h.label] = list), this.save();
    }
    const done = this.kept.jobs.filter((j) => j.started && this.arrived(j));
    if (done.length) {
      for (const j of done) if (!j.host) workText(j.id, null).catch(() => {});
      this.kept.jobs = this.kept.jobs.filter((j) => !done.includes(j));
      this.save();
    }
    for (const j of this.kept.jobs) if (!j.started && !j.error && this.there(j.host) && (j.host || store.rex)) this.begin(j);
    if (this.ticks++ % 2 && this.kept.jobs.some((j) => j.started && !j.host && !j.error)) store.refresh();
  }
  start() {
    this.look();
    setInterval(() => this.look(), 2000);
  }
}

export const work = new Work();
