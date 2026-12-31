// What is to be done some day and has no conversation yet: written in the box on top of "Your
// turn", or left there by Claude (`roost todo`). Each is a small file (todo.rs) on the computer it
// was written on, so it costs no conversation a token. One written on another host is read along
// with Claude's reports there; changing it here takes it over to this computer.
import { todoDrop, todoSave, folderKey, type Todo } from "./api";
import { store } from "./store.svelte";
import { work, type Place } from "./work.svelte";

/** `far`: the other Rex host its file is on. */
export type Item = Todo & { far?: string };
type Kept = {
  /** What was last read on other hosts: it stays while they are away. */
  far: Record<string, Todo[]>;
  /** Taken over or done with, and still to be cleared away there: by id, the host. */
  gone: Record<string, string>;
};

class Todos {
  private kept = $state<Kept>({ far: {}, gone: {}, ...JSON.parse(localStorage.getItem("todos") ?? "{}") });
  private here = $state.raw<Todo[]>([]);
  /** The one that is open for changes in the list (its entry's id, turn.svelte.ts). */
  editing = $state("");
  /** When something was last changed here: what was read before that is old. */
  private changed = 0;

  private save() {
    localStorage.setItem("todos", JSON.stringify(this.kept));
  }

  list = $derived<Item[]>([
    ...this.here,
    ...Object.entries(this.kept.far).flatMap(([far, list]) => list.filter((x) => !(x.id in this.kept.gone)).map((x) => ({ ...x, host: far, far }))),
  ]);

  /** Read (since `asked`) on `host`, or here. */
  read(host: string, list: Todo[], asked: number) {
    if (!host) {
      if (asked >= this.changed && JSON.stringify(list) !== JSON.stringify(this.here)) this.here = list;
      return;
    }
    const was = JSON.stringify(this.kept);
    if (list.length || this.kept.far[host]) this.kept.far[host] = list;
    for (const [id, at] of Object.entries(this.kept.gone)) {
      if (at !== host) continue;
      if (list.some((x) => x.id === id)) this.clear(host, id);
      else if (asked >= this.changed) delete this.kept.gone[id];
    }
    if (JSON.stringify(this.kept) !== was) this.save();
  }
  private clear(host: string, id: string) {
    const h = store.hosts.find((x) => x.label === host);
    if (h) todoDrop(h.endpoint, id).catch(() => {}); // away: when it is read again
  }

  /** The project it belongs to: Claude names only the folder. */
  place(x: Todo): Place {
    const host = x.host ?? undefined, cwd = x.cwd;
    if (x.project) return { host, project: x.project, cwd };
    const at = folderKey(cwd), all = work.places.find((g) => g.host === (host ?? ""))?.list ?? [];
    const over = all.filter((p) => (at + "\\").startsWith(folderKey(p.cwd) + "\\")).sort((a, b) => b.cwd.length - a.cwd.length)[0];
    return over ?? { host, project: cwd.split(/[\\/]/).filter(Boolean).pop() ?? cwd, cwd };
  }

  add(text: string, p: Place) {
    this.write({ id: crypto.randomUUID(), at: new Date().toISOString(), cwd: p.cwd, by: null, from: null, host: p.host ?? null, project: p.project, text: text.trim() });
  }
  change(x: Item, to: Partial<Pick<Todo, "text" | "by" | "cwd" | "host" | "project">>) {
    const { far, ...own } = x;
    if (far) this.leave(far, x.id);
    this.write({ ...own, ...to });
  }
  private write(x: Todo) {
    this.changed = Date.now();
    this.here = [...this.here.filter((y) => y.id !== x.id), x];
    todoSave(x).catch((e) => (store.error = String(e)));
  }
  drop(x: Item) {
    this.changed = Date.now();
    if (x.far) return this.leave(x.far, x.id);
    this.here = this.here.filter((y) => y.id !== x.id);
    todoDrop(undefined, x.id).catch((e) => (store.error = String(e)));
  }
  private leave(host: string, id: string) {
    this.changed = Date.now();
    this.kept.gone[id] = host;
    this.save();
    this.clear(host, id);
  }
}

export const todos = new Todos();
