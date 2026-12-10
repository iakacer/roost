// Mods: folders in Roost's mods folder that add themes, sounds and menu commands (mods.rs reads
// them; the format is in docs/mods.md). Each can be turned off in Settings > Mods; one that runs
// commands starts off, until the person has seen what it runs.
import { invoke } from "@tauri-apps/api/core";

export type ModTheme = { id: string; name: string; bg: string; panel: string; raised: string; line: string; line2: string; fg: string; fg2: string; fg3: string };
export type ModCommand = { id: string; label: string; in: ("conversation" | "workspace")[]; run: string[] };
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
};
/** Where a command was picked, filled into its {cwd}, {id}, {title} and {name}. */
export type ModVars = Record<string, string>;

class Mods {
  list = $state<Mod[]>([]);
  dir = $state("");
  /** On or off, as the person set it; unset: on, unless it runs commands. */
  on = $state<Record<string, boolean>>(JSON.parse(localStorage.getItem("modsOn") ?? "{}"));
  private sounds = new Map<string, Promise<ArrayBuffer>>();

  async load() {
    const r = await invoke<{ dir: string; mods: Mod[] }>("mods_list");
    this.list = r.mods;
    this.dir = r.dir;
    this.sounds.clear();
  }

  enabled(m: Mod) {
    return !m.error && (this.on[m.id] ?? !m.commands.length);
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

  openFolder() {
    return invoke("mods_open_folder").then(() => this.load());
  }
}
export const mods = new Mods();
