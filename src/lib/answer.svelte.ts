// What the person answered in "Your turn", on its way into the conversation, on this computer or
// another Rex host. One that is asleep wakes on it, one that is at work gets it once it is free,
// and a host that is away gets it when it is back. It is gone from here once Claude is at it; what
// couldn't be delivered says so, and is never sent twice by itself.
import { rexKeys, rexRemote, workRemote, workText, type RemoteTerm } from "./api";
import { store, tabAsleep } from "./store.svelte";
import { t } from "./i18n.svelte";

export type Answer = {
  /** The entry it answers (turn.svelte.ts). */
  id: string;
  key: string;
  /** The conversation's own id, if known (on another host the key names its tab). */
  conv?: string;
  cwd: string;
  title: string;
  project: string;
  host?: string;
  /** As written, and as Claude gets it. */
  said: string;
  text: string;
  t: number;
  /** The person's last message there before this one, as Claude's report has it. */
  asked: string;
  woke?: number;
  sent?: number;
  /** Its new tab on the other host, when the old one was closed. */
  block?: string;
  error?: string;
};

/** Time to take it back. */
const HOLD = 3000;
/** Claude is at it within this time, or it didn't arrive. */
const SOON = 60_000;
/** What fits a program's command line on Windows: one asleep gets it that way. */
const LONGEST = 30_000;

const claudeIn = (x: RemoteTerm) => Boolean(x.state) || x.program === "claude" || /^[✳\u2800-\u28ff]/.test(x.title);
const busyIn = (x: RemoteTerm) => x.state === "working" || (!x.state && /^[\u2800-\u28ff]/.test(x.title));

class Answers {
  private list = $state<Answer[]>(JSON.parse(localStorage.getItem("answers") ?? "[]"));
  private now = $state(Date.now());
  /** When the person last wrote there, by Claude's report (from turn.svelte.ts). */
  asked: (key: string, conv?: string) => string = () => "";
  private looking = false;

  constructor() {
    // Cut off while it was being sent: it may have arrived.
    for (const a of this.list) if (a.sent === 0) a.error ??= t("It may not have arrived");
  }
  private save() {
    localStorage.setItem("answers", JSON.stringify(this.list));
  }

  stopped = $derived(this.list.filter((a) => a.error));
  waiting = $derived(this.list.filter((a) => !a.error));
  /** Not on its way yet. */
  open = (a: Answer) => a.sent === undefined && !a.woke;
  fresh = (a: Answer) => this.now - a.t < HOLD;

  add(a: Omit<Answer, "t" | "asked">) {
    this.list.push({ ...a, t: Date.now(), asked: this.asked(a.key, a.conv) });
    this.now = Date.now();
    this.save();
  }
  drop(a: Answer) {
    this.list = this.list.filter((x) => x.id !== a.id || x.t !== a.t);
    if (!a.host) workText(a.key, null).catch(() => {});
    this.save();
  }
  retry(a: Answer) {
    delete a.error;
    delete a.sent;
    delete a.woke;
    delete a.block;
    a.asked = this.asked(a.key, a.conv);
    a.t = Date.now() - HOLD;
    this.save();
    this.look();
  }

  private arrived(a: Answer) {
    if (this.asked(a.key, a.conv) !== a.asked) return true;
    if (!a.host) return ["working", "blocked"].includes(store.statusOf(a.key));
    const x = store.remoteOf(a.block ? `rex:${a.host}:${a.block}` : a.key)?.term;
    return Boolean(x && (busyIn(x) || x.state === "blocked"));
  }

  /** True: sent. False: not now. Throws what is in the way. */
  private async here(a: Answer) {
    if (!store.rex || store.rex.coming) return false; // where it runs isn't known yet
    const s = store.statusOf(a.key);
    if (s === "working" || s === "starting" || s === "blocked") return false;
    if (store.runs[a.key]?.draft) throw t("Something unsent is typed in this conversation");
    if (s !== "asleep") {
      if (await store.tell(a.key, a.cwd, a.text)) return true;
    } else if (!store.bg[a.key]) {
      if (a.text.length > LONGEST) throw t("Too long");
      await store.wakeWith(a.key, a.cwd, a.title, a.text);
      return true;
    }
    throw t("It can't be sent from here: open the conversation");
  }
  private async there(a: Answer) {
    const host = store.hosts.find((h) => h.label === a.host);
    if (!host || !store.remotes[a.host!]?.online) return false;
    // As it is this moment: keys for Claude must never reach the shell it left behind.
    const now = await rexRemote(host.endpoint).catch(() => null);
    if (!now?.online) return false;
    const block = a.key.slice(`rex:${a.host}:`.length);
    const space = now.sessions.find((s) => s.terms.some((x) => x.block_id === block));
    const term = space?.terms.find((x) => x.block_id === block);
    if (term && tabAsleep(term)) {
      // Enter resumes it, as on its screen; then it can take the answer.
      if (!a.woke) {
        a.woke = Date.now();
        this.save();
        await rexKeys(host.endpoint, space!.session_id, block, "\r");
      } else if (Date.now() - a.woke > SOON) throw t("It didn't wake up");
      return false;
    }
    if (term && claudeIn(term)) {
      if (busyIn(term) || term.state === "blocked") return false;
      if (a.woke && Date.now() - a.woke < 4000) return false;
      const keys = (d: string) => rexKeys(host.endpoint, space!.session_id, block, d);
      a.sent = 0;
      this.save();
      await keys(`\x1b[200~${a.text}\x1b[201~`);
      await new Promise((done) => setTimeout(done, 500));
      await keys("\r");
      return true;
    }
    // Its tab is closed, or Claude has left it: a new one resumes the conversation on the answer.
    const into = space ?? now.sessions.find((s) => s.terms.some((x) => x.cwd === a.cwd)) ?? now.sessions.find((s) => s.label === a.project);
    if (!a.conv || !a.cwd.startsWith("/")) throw t("Its tab is closed");
    if (!into) throw t("{name} isn't open in Rex there", { name: a.project });
    a.sent = 0;
    this.save();
    a.block = (await workRemote(host.endpoint, into.session_id, a.title, a.cwd, a.conv, a.text, false, true)).block_id;
    store.pollRemotes();
    return true;
  }

  private async look() {
    if (!this.list.length || this.looking || !store.ready) return;
    this.now = Date.now();
    this.looking = true;
    const first = new Set<string>();
    for (const a of [...this.list]) {
      // One at a time into the same conversation.
      if (a.error || first.has(a.key)) continue;
      first.add(a.key);
      if (a.sent) {
        if (this.arrived(a)) this.drop(a);
        else if (Date.now() - a.sent > SOON) a.error = t("It may not have arrived");
      } else if (Date.now() - a.t >= HOLD) {
        try {
          if (await (a.host ? this.there(a) : this.here(a))) a.sent = Date.now();
        } catch (e) {
          a.error = String(e);
        }
      } else continue;
      this.save();
    }
    this.looking = false;
  }
  start() {
    setInterval(() => this.look(), 1000);
  }
}

export const answers = new Answers();
