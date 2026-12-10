// Mods: folders in Roost's mods folder that add themes, sounds, menu commands and panels (mods.rs
// reads them; the format is in docs/mods.md). Each can be turned off in Settings > Mods; one that
// runs commands or shows a panel starts off, until the person has seen what it does.
import { invoke } from "@tauri-apps/api/core";

export type ModTheme = { id: string; name: string; bg: string; panel: string; raised: string; line: string; line2: string; fg: string; fg2: string; fg3: string };
export type ModCommand = { id: string; label: string; in: ("conversation" | "workspace")[]; run: string[] };
export type ModPanel = { id: string; title: string; entry: string };
/** Run one of its commands when a conversation finishes ("done") or needs an answer ("input"). */
export type ModHook = { on: ("done" | "input")[]; command: string };
export type Mod = {
  id: string;
  name: string;
  version: string;
  description: string;
  author: string;
  error: string | null;
  themes: ModTheme[];
  sounds: { done: string | null; input: string | null };
  commands: ModCommand[];
  panels: ModPanel[];
  hooks: ModHook[];
  /** Granted to its panels: "conversations" (the list, events, opening one). */
  permissions: string[];
};
/** Where a command was picked, filled into its {cwd}, {id}, {title} and {name}. */
export type ModVars = Record<string, string>;

class Mods {
  list = $state<Mod[]>([]);
  dir = $state("");
  /** On or off, as the person set it; unset: on, unless it runs commands. */
  on = $state<Record<string, boolean>>(JSON.parse(localStorage.getItem("modsOn") ?? "{}"));
  private sounds = new Map<string, Promise<ArrayBuffer>>();
  /** The panel in the right-hand column instead of Files and Git: `<mod>/<panel>`, or "". */
  shown = $state(localStorage.getItem("modPanel") ?? "");

  async load() {
    const r = await invoke<{ dir: string; mods: Mod[] }>("mods_list");
    this.list = r.mods;
    this.dir = r.dir;
    this.sounds.clear();
  }

  enabled(m: Mod) {
    return !m.error && (this.on[m.id] ?? !(m.commands.length || m.panels.length));
  }
  get active() {
    return this.list.filter((m) => this.enabled(m));
  }
  setOn(id: string, on: boolean) {
    this.on[id] = on;
    localStorage.setItem("modsOn", JSON.stringify(this.on));
  }

  /** Themes from mods that are on, keyed `mod:<mod>:<theme>` (prefs.theme holds the key). */
  get themes(): [string, ModTheme][] {
    return this.active.flatMap((m) => m.themes.map((t): [string, ModTheme] => [`mod:${m.id}:${t.id}`, t]));
  }
  theme(key: string) {
    return this.themes.find(([k]) => k === key)?.[1];
  }

  /** Mods that are on and bring sounds. */
  get soundSets() {
    return this.active.filter((m) => m.sounds.done || m.sounds.input);
  }
  /** A sound of a mod that is on, as bytes; null: none (play Roost's own). */
  soundOf(id: string, kind: "done" | "input"): Promise<ArrayBuffer> | null {
    const file = this.active.find((m) => m.id === id)?.sounds[kind];
    if (!file) return null;
    const key = `${id}/${kind}`;
    if (!this.sounds.has(key)) this.sounds.set(key, invoke<ArrayBuffer>("mod_file", { id, file }));
    return this.sounds.get(key)!;
  }

  /** The commands of mods that are on, for one menu (menus.ts). */
  commands(menu: "conversation" | "workspace") {
    return this.active.flatMap((m) => m.commands.filter((c) => c.in.includes(menu)).map((c) => ({ mod: m, command: c })));
  }
  /** Run one, as its mod.json has it (mods.rs checks that again). */
  run(mod: string, command: string, vars: ModVars) {
    return invoke<void>("mod_run", { id: mod, command, vars });
  }

  /** The panels of mods that are on. */
  get panels() {
    return this.active.flatMap((m) => m.panels.map((p) => ({ key: `${m.id}/${p.id}`, mod: m, panel: p })));
  }
  /** The one shown, if its mod is still on. */
  get panel() {
    return this.panels.find((p) => p.key === this.shown);
  }
  show(key: string) {
    localStorage.setItem("modPanel", (this.shown = key));
  }
  /** Where a mod's file is served (mods.rs `serve`). */
  url(mod: string, file: string) {
    const path = [mod, ...file.split("/")].map(encodeURIComponent).join("/");
    return navigator.userAgent.includes("Windows") ? `http://roostmod.localhost/${path}` : `roostmod://localhost/${path}`;
  }

  /** A conversation finished or needs an answer (events.ts): run the hooks of mods that are on. */
  fire(e: { kind: "done" | "input"; id: string; title: string; cwd: string }, onError: (msg: string) => void) {
    for (const m of this.active)
      for (const h of m.hooks)
        if (h.on.includes(e.kind))
          this.run(m.id, h.command, { id: e.id, title: e.title, cwd: e.cwd, event: e.kind }).catch((err) => onError(`${m.name}: ${err}`));
  }

  openFolder() {
    return invoke("mods_open_folder").then(() => this.load());
  }
}
export const mods = new Mods();
