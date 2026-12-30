// Appearance: the person's choices, saved in localStorage and applied as CSS variables on the
// page (see app.css), as the webview's zoom, and as the terminal's font and colours. Each option
// is one entry here; components read the variables, so none of them needs to know about this.
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { invoke } from "@tauri-apps/api/core";
import { mods } from "./mods.svelte";

/** Colour sets (names in English: the page translates them), all dark (Claude's terminal colours are made for a dark background). */
export const THEMES = {
  graphite: { name: "Graphite", bg: "#111113", panel: "#18181b", raised: "#222226", line: "#27272c", line2: "#34343a", fg: "#e7e7ea", fg2: "#a3a3ad", fg3: "#6b6b75" },
  ink: { name: "Ink", bg: "#0d1016", panel: "#141922", raised: "#1d2330", line: "#232a37", line2: "#303a4a", fg: "#e4e8f0", fg2: "#9ea7b8", fg3: "#667085" },
  moss: { name: "Moss", bg: "#0f120f", panel: "#151a15", raised: "#1e241e", line: "#252c25", line2: "#313a31", fg: "#e3eae2", fg2: "#a1ab9f", fg3: "#6a7468" },
  ember: { name: "Ember", bg: "#131110", panel: "#1a1715", raised: "#24201d", line: "#2c2724", line2: "#39332e", fg: "#ece6e0", fg2: "#aca39b", fg3: "#756c65" },
  black: { name: "Black", bg: "#000000", panel: "#0a0a0b", raised: "#17171a", line: "#1d1d20", line2: "#2a2a2e", fg: "#ececee", fg2: "#a0a0a8", fg3: "#66666e" },
} as const;
export type Theme = keyof typeof THEMES;

export const ACCENTS = ["#8b95ff", "#5aa6ff", "#3fc1c9", "#4cc47a", "#e0a03c", "#f07b5a", "#e070b8"] as const;
export const ZOOMS = [0.9, 1, 1.1, 1.25] as const;
export const RADII = { 0: ["Square", 3, 2], 1: ["Small", 6, 4], 2: ["Medium", 10, 6], 3: ["Large", 14, 9] } as const;
export const DENSITY = { 0: ["Compact", 3], 1: ["Standard", 5], 2: ["Roomy", 7] } as const;
/** How a workspace shows in the sidebar: a folder, its first letter (outlined, tinted or in colour), or just its name. */
export const WS_ICONS = [["folder", "Folder"], ["letter", "Letter"], ["tint", "Tinted"], ["color", "Colour"], ["none", "No icon"]] as const;
export type WsIcon = (typeof WS_ICONS)[number][0];
export const TERM_FONTS = ["MonaspaceArgon NF", "Cascadia Mono", "Cascadia Code", "JetBrains Mono", "Fira Code", "Consolas"];

const DEFAULTS = {
  /** The interface language (i18n.svelte.ts). */
  lang: "en" as string,
  /** A built-in theme, or a mod's: `mod:<mod>:<theme>` (mods.svelte.ts). */
  theme: "graphite" as string,
  accent: ACCENTS[0] as string,
  zoom: 1,
  radius: 2 as keyof typeof RADII,
  density: 1 as keyof typeof DENSITY,
  sidebar: 280,
  sideHidden: false,
  termFont: "MonaspaceArgon NF",
  termSize: 14,
  wsIcon: "folder" as WsIcon,
  /** Background colours picked by right-click in the sidebar: `host:<label>` (a Rex host's
   *  block), `ws:<folder>` (a workspace), `space:<host>:<name>` (a Rex space on that host). */
  tints: {} as Record<string, string>,
  /** The sidebar's order: "recent" (the latest conversation first) or "custom" (`order`). */
  sort: "recent" as "recent" | "custom",
  /** The custom order, kept while "recent" is on, by the same keys as `tints`. Each list (hosts,
   *  a host's spaces, workspaces, a repository's worktrees) sorts by it; one not in it comes first. */
  order: [] as string[],
  /** Chat: the model and effort Claude Code starts with ("": its own setting). */
  chatModel: "",
  chatEffort: "",
  /** Sidebar extras that can be turned off. */
  times: true,
  subs: true,
  /** The empty circle of a hibernated conversation in the sidebar. */
  asleepDots: true,
  statusBar: true,
  /** A sound when a conversation finishes and when Claude needs an answer (sound.ts). */
  sounds: "all" as "all" | "input" | "off",
  /** Whose sounds: "" Roost's own, else a mod's (its id). */
  soundSet: "",
  /** A short note beside the sidebar for the same moments (+page.svelte). */
  notes: true,
  /** Which moments get a note: both, or only when Claude needs an answer. */
  noteKinds: "all" as "all" | "input",
  /** How long a note stays, in seconds; 0: until it is opened or closed. */
  noteSecs: 3,
  /** Measure what Roost, Rex and Claude Code use (usage.svelte.ts), shown in the status bar. */
  usage: true,
  /** A system notification for the same moments, while Roost isn't in front. */
  osNotes: true,
  /** "Your turn": Claude Haiku sorts what conversations ended with and sums it up (turn.svelte.ts). */
  turnSort: true,
  /** Ask GitHub once a day for a newer Roost (update.svelte.ts). */
  updates: true,
};
type Prefs = typeof DEFAULTS;

class Store {
  p = $state<Prefs>({ ...DEFAULTS, ...JSON.parse(localStorage.getItem("prefs") ?? "{}") });

  set<K extends keyof Prefs>(k: K, v: Prefs[K]) {
    this.p[k] = v;
    localStorage.setItem("prefs", JSON.stringify(this.p));
  }
  reset() {
    this.p = { ...DEFAULTS };
    localStorage.removeItem("prefs");
  }

  get colors() {
    return THEMES[this.p.theme as Theme] ?? mods.theme(this.p.theme) ?? THEMES.graphite;
  }
  /** The terminal's font, with fallbacks for missing glyphs. */
  get termFamily() {
    return `'${this.p.termFont}', 'Cascadia Mono', Consolas, monospace`;
  }
}
export const prefs = new Store();

/** Keep the page in step with the choices. Call once, at start. */
export function applyPrefs() {
  $effect.root(() => {
    $effect(() => {
      const p = prefs.p;
      const c = prefs.colors;
      const vars: Record<string, string> = {
        "--bg": c.bg, "--panel": c.panel, "--raised": c.raised, "--line": c.line, "--line-2": c.line2,
        "--fg": c.fg, "--fg-2": c.fg2, "--fg-3": c.fg3, "--accent": p.accent,
        "--radius": `${RADII[p.radius][1]}px`, "--r-sm": `${RADII[p.radius][2]}px`,
        "--row-y": `${DENSITY[p.density][1]}px`, "--side-w": `${p.sidebar}px`,
      };
      const s = document.documentElement.style;
      for (const [k, v] of Object.entries(vars)) s.setProperty(k, v);
    });
    $effect(() => {
      getCurrentWebview().setZoom(prefs.p.zoom).catch(() => {});
    });
    // The language also goes to a file, for the screen Rex tabs show while Claude sleeps (hold.rs).
    $effect(() => {
      document.documentElement.lang = prefs.p.lang;
      invoke("set_lang", { lang: prefs.p.lang }).catch(() => {});
    });
  });
}
