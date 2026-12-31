// Work handed out in "Your turn": written there, it starts by itself in a new conversation of a
// project, on this computer or on another Rex host, and leaves the screen as it is. Until that
// conversation shows up in the lists by itself (turn.svelte.ts), this keeps track of it: a host
// that is asleep gets its work when it is back, and what didn't start says so.
//
// On this computer it stays known after that: once Claude has finished, git says what was left
// uncommitted or unpushed, and if the person asked for it, another Claude compares the work with
// the request (work.rs). Not right: it goes back to the conversation by itself, once.
import { rexRemote, workCheck, workGit, workRemote, workText, type WorkGit } from "./api";
import { store } from "./store.svelte";
import { LANGS, lang, t } from "./i18n.svelte";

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
  /** Have another Claude check it once it is finished. */
  check?: boolean;
  /** The project's repository before it began. */
  git?: WorkGit | null;
  started?: number;
  /** Its terminal on the other host. */
  block?: string;
  error?: string;
};
/** Handed out on this computer and begun. */
export type Given = Pick<Job, "id" | "project" | "cwd" | "title" | "text" | "check" | "git"> & {
  t: number;
  /** checking: another Claude looks at it. ok, bad: what it said. back: it was bad, and the
   *  conversation knows. failed: it couldn't look. */
  stage?: "checking" | "ok" | "bad" | "back" | "failed";
  /** The message it finished with, when last looked at. */
  seen?: string;
  /** What the check said, what has to be put right, and what it cost. */
  say?: string;
  tell?: string;
  tokens?: number;
  /** Left uncommitted, and unpushed, when it finished. */
  files?: string[];
  commits?: string[];
  looked?: number;
};
/** Where work can go. */
export type Place = { host?: string; project: string; cwd: string };
type Kept = { jobs: Job[]; given: Given[]; draft: string; place: string; spaces: Record<string, Place[]> };

/** Claude is up and at work within this time, or something is in its way. */
const SOON = 45_000;
/** Finished this long: nothing more comes. */
const STILL = 8_000;
/** What fits a program's command line on Windows. */
export const LONGEST = 30_000;

export const placeKey = (p: Place) => [p.host ?? "", p.project, p.cwd].join("\n");
const base = (p: string) => p.split(/[\\/]/).filter(Boolean).pop() ?? p;

class Work {
  private kept = $state<Kept>({ jobs: [], given: [], draft: "", place: "", spaces: {}, ...JSON.parse(localStorage.getItem("work") ?? "{}") });
  private now = $state(Date.now());

  constructor() {
    // Cut off while starting: again (see Job.id).
    for (const j of this.kept.jobs) if (!j.block && !j.error) delete j.started;
    for (const g of this.kept.given) if (g.stage === "checking") (delete g.stage, delete g.seen);
    this.kept.given = this.kept.given.filter((g) => g.t > Date.now() - 14 * 86_400_000);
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
  /** Is that computer there now? This one too: after a boot, Rex takes a moment. */
  there = (host?: string) => (host ? Boolean(store.remotes[host]?.online) : !store.rex?.coming);

  /** Didn't start, or not yet: something may ask there first (is this folder trusted, say). */
  private stuck = (j: Job) => Boolean(j.error) || (Boolean(j.started) && this.there(j.host) && this.now - j.started! > SOON);
  stopped = $derived(this.kept.jobs.filter(this.stuck));
  waiting = $derived(this.kept.jobs.filter((j) => !this.stuck(j)));

  /** False: too long to hand out. */
  hand(text: string, p: Place, bypass: boolean, check: boolean) {
    text = text.trim();
    if (text.length > LONGEST) return false;
    const title = text.split("\n")[0].replace(/^[-\s]+/, "").slice(0, 60).trim() || "Claude";
    this.kept.jobs.push({ id: crypto.randomUUID(), ...p, title, text, bypass, check: check && !p.host });
    this.save();
    this.look();
    return true;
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
      if (!j.host) {
        j.git ??= await workGit(j.cwd).catch(() => null);
        await store.handOut(j.id, j.cwd, j.title, j.text, j.bypass);
      }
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

  /** Another Claude looks at these now. */
  checking = $derived(this.kept.given.filter((g) => g.stage === "checking"));
  /** Not right, and the conversation couldn't be told by itself. */
  returned = $derived(this.kept.given.filter((g) => g.stage === "bad" && this.same(g, g.seen)));
  /** What is known about finished work, for its card. */
  given = (id: string) => this.kept.given.find((g) => g.id === id);

  /** What has finished now (from turn.svelte.ts): `stamp` its last message, written `at`. */
  finished(list: { key: string; stamp: string; at: number }[]) {
    for (const e of list) {
      const g = this.given(e.key);
      if (!g || Date.now() - e.at < STILL) continue;
      if (g.seen !== e.stamp) {
        g.seen = e.stamp;
        // Gone on since its check: what that said is about something older.
        if (g.stage !== "back") delete g.stage;
        this.see(g, e.stamp);
      } else if ((g.files?.length || g.commits?.length) && Date.now() - g.looked! > 60_000) this.left(g);
    }
  }
  /** What of it is not committed, and not pushed: what others changed there later doesn't count. */
  private async left(g: Given, first = false) {
    if (!g.git) return;
    g.looked = Date.now();
    const now = await workGit(g.cwd, g.git.head).catch(() => null);
    if (!now) return;
    g.files = first ? now.dirty.filter((f) => !g.git!.dirty.includes(f)) : g.files?.filter((f) => now.dirty.includes(f));
    g.commits = first ? now.unpushed : g.commits?.filter((c) => now.unpushed.includes(c));
    this.save();
  }
  /** One at a time. */
  private queue = Promise.resolve();
  private async see(g: Given, stamp: string) {
    if (g.check) g.stage = "checking";
    this.save();
    await this.left(g, true);
    if (g.check) this.queue = this.queue.then(() => this.verify(g, stamp));
  }
  /** Finished as it was, and nobody has written to it. */
  private same(g: Given, stamp?: string) {
    const said = store.workspaces.flatMap((w) => w.sessions).find((s) => s.id === g.id)?.said;
    return g.seen === stamp && said === stamp && !["working", "starting", "blocked"].includes(store.statusOf(g.id));
  }
  private async verify(g: Given, stamp: string) {
    if (!g.check || !this.same(g, stamp)) return this.unsee(g, stamp);
    try {
      const v = await workCheck(g.id, g.cwd, g.text, g.git?.head, g.files ?? [], LANGS[lang()]);
      if (!this.same(g, stamp)) return this.unsee(g, stamp);
      Object.assign(g, { check: false, text: "", say: v.say, tell: v.tell || v.say, tokens: v.tokens });
      if (v.ok) g.stage = "ok";
      else if (!(await this.sendBack(g))) g.stage = "bad";
    } catch (e) {
      Object.assign(g, { stage: "failed", say: String(e) });
    }
    this.save();
  }
  /** Claude is at it again: its next last message brings the check back (`seen` stays, the lists may
   *  still have the old one for a while). Else at the next look. */
  private unsee(g: Given, stamp: string) {
    if (g.stage === "checking" && g.seen === stamp) {
      delete g.stage;
      if (!["working", "starting", "blocked"].includes(store.statusOf(g.id))) delete g.seen;
    }
    this.save();
  }
  private words = (g: Given) => t("Roost had a second Claude compare this with the request. Not right yet:") + `\n\n${g.tell}\n\n` + t("Put it right. If a point is wrong, say why instead.");
  /** Tell the conversation what is not right. False: it can't be told now. */
  async sendBack(g: Given) {
    const ok = await store.tell(g.id, g.cwd, this.words(g)).catch(() => false);
    if (ok) g.stage = "back";
    this.save();
    return ok;
  }
  /** The person does it: into the conversation, or if it can't take it now, onto the clipboard. */
  async sendBackNow(g: Given) {
    if (await this.sendBack(g)) return;
    await navigator.clipboard.writeText(this.words(g)).catch(() => {});
    store.show(g.id, g.cwd, g.title);
    store.error = t("It can't be sent right now. It is copied: paste it into the conversation.");
  }
  checkAgain(g: Given) {
    g.check = true;
    delete g.seen;
    this.save();
  }
  /** Fine as it is. */
  accept(g: Given) {
    delete g.stage;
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
      for (const j of done) {
        if (j.host) continue;
        workText(j.id, null).catch(() => {});
        if (j.check || j.git) this.kept.given.push({ id: j.id, project: j.project, cwd: j.cwd, title: j.title, text: j.check ? j.text : "", check: j.check, git: j.git, t: Date.now() });
      }
      this.kept.jobs = this.kept.jobs.filter((j) => !done.includes(j));
      this.save();
    }
    for (const j of this.kept.jobs) if (!j.started && !j.error && this.there(j.host) && (j.host || (store.rex && !store.rex.coming))) this.begin(j);
    if (this.ticks++ % 2 && this.kept.jobs.some((j) => j.started && !j.host && !j.error)) store.refresh();
  }
  start() {
    this.look();
    setInterval(() => this.look(), 2000);
  }
}

export const work = new Work();
