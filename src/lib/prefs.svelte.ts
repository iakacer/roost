// Appearance: the person's choices, saved in localStorage and applied as CSS variables on the
// page (see app.css), as the webview's zoom, and as the terminal's font and colours. Each option
// is one entry here; components read the variables, so none of them needs to know about this.
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { invoke } from "@tauri-apps/api/core";
import { mods } from "./mods.svelte";

/** Colour sets (names in English: the page translates them), all dark (Claude's terminal colours are
 *  made for a dark background): neutral greys with a cast of their own. fg3 is for small print: at
 *  least 4.5 to 1 on bg, panel and raised, so keep that when you change one. */
export const THEMES = {
  graphite: { name: "Graphite", bg: "#101011", panel: "#1a1a1b", raised: "#272729", line: "#2b2b2e", line2: "#3d3d41", fg: "#ededee", fg2: "#aeaeb2", fg3: "#8f8f94" },
  ink: { name: "Ink", bg: "#0b0e14", panel: "#151a24", raised: "#212938", line: "#262e3d", line2: "#374257", fg: "#e6eaf2", fg2: "#a8b1c2", fg3: "#8893a8" },
  moss: { name: "Moss", bg: "#0c0f0c", panel: "#161b16", raised: "#232a23", line: "#272f27", line2: "#394339", fg: "#e6ece5", fg2: "#a9b3a7", fg3: "#8a9587" },
  ember: { name: "Ember", bg: "#100e0d", panel: "#1c1816", raised: "#2a2521", line: "#2f2925", line2: "#443b35", fg: "#eee8e2", fg2: "#b4aba3", fg3: "#978c82" },
  black: { name: "Black", bg: "#000000", panel: "#0e0e0f", raised: "#1c1c1e", line: "#202023", line2: "#333337", fg: "#eeeeef", fg2: "#a9a9ae", fg3: "#85858b" },
} as const;
export type Theme = keyof typeof THEMES;

/** Colours to give a computer or a folder (tints), and the ones the accent can have besides "", the
 *  theme's own text colour. */
export const HUES = ["#8b95ff", "#5aa6ff", "#3fc1c9", "#4cc47a", "#e0a03c", "#f07b5a", "#e070b8"] as const;
export const ZOOMS = [0.9, 1, 1.1, 1.25] as const;
/** Corners of a pane, and of what lies 4 px inside one: the inner radius is the outer less the gap. */
export const RADII = { 0: ["Square", 2, 2], 1: ["Small", 8, 4], 2: ["Medium", 10, 6], 3: ["Large", 14, 10] } as const;
/** Height of a line in a list. */
export const DENSITY = { 0: ["Compact", 24], 1: ["Standard", 28], 2: ["Roomy", 32] } as const;
/** How a workspace shows in the sidebar: a folder, its first letter (outlined, tinted or in colour), or just its name. */
export const WS_ICONS = [["folder", "Folder"], ["letter", "Letter"], ["tint", "Tinted"], ["color", "Colour"], ["none", "No icon"]] as const;
export type WsIcon = (typeof WS_ICONS)[number][0];
export const TERM_FONTS = ["MonaspaceArgon NF", "Cascadia Mono", "Cascadia Code", "JetBrains Mono", "Fira Code", "Consolas"];
export const TERM_SIZES = [11, 12, 13, 14, 15, 16, 17, 18, 19, 20] as const;

const DEFAULTS = {
  /** The interface language (i18n.svelte.ts). */
  lang: "en" as string,
  /** A built-in theme, or a mod's: `mod:<mod>:<theme>` (mods.svelte.ts). */
  theme: "graphite" as string,
  /** "": the theme's own text colour, else one of HUES or any other. */
  accent: "",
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
  asleepDots: false,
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
  /** Ask GitHub every hour for a newer Roost (update.svelte.ts). */
  updates: true,
  /** Which look these were saved with (see saved()). */
  look: 2,
};
type Prefs = typeof DEFAULTS;
/** What "Reset appearance" sets back: the choices on that page of Settings, nothing else. */
const LOOK = ["theme", "accent", "zoom", "radius", "statusBar", "termFont", "termSize"] as const;

/** The saved choices. Until 0.33 everything had a violet accent and every hibernated conversation an
 *  empty circle; both were defaults, saved along with any other choice, so they move on once. */
function saved(): Partial<Prefs> {
  const p = JSON.parse(localStorage.getItem("prefs") ?? "{}");
  if (p.look) return p;
  if (p.accent === "#8b95ff") delete p.accent;
  delete p.asleepDots;
  return p;
}

class Store {
  p = $state<Prefs>({ ...DEFAULTS, ...saved() });

  set<K extends keyof Prefs>(k: K, v: Prefs[K]) {
    this.p[k] = v;
    localStorage.setItem("prefs", JSON.stringify(this.p));
  }
  reset() {
    for (const k of LOOK) this.set(k, DEFAULTS[k]);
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
        "--fg": c.fg, "--fg-2": c.fg2, "--fg-3": c.fg3, "--accent": p.accent || c.fg,
        "--radius": `${RADII[p.radius][1]}px`, "--r-sm": `${RADII[p.radius][2]}px`,
        "--row": `${DENSITY[p.density][1]}px`, "--side-w": `${p.sidebar}px`, "--mono": prefs.termFamily,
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
