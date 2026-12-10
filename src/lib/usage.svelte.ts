// What Roost's own work uses on this machine (usage.rs): Roost, the Rex server, Claude Code.
// Rust measures every 5 s and keeps two hours; this pulls what is new while measuring is on.
import { invoke } from "@tauri-apps/api/core";

export type Group = { mem: number; cpu: number; n: number };
export type Sample = { t: number; roost: Group; rex: Group; claude: Group; used: number; total: number };
export const GROUPS = [
  ["roost", "Roost"],
  ["rex", "Rex"],
  ["claude", "Claude Code"],
] as const;
/** Series colours, in this order (checked for colour blindness and contrast on the dark themes). */
export const COLORS = { roost: "#338ced", rex: "#e76624", claude: "#00a888" } as const;

export const usage = $state({ samples: [] as Sample[] });
let timer: ReturnType<typeof setInterval> | undefined;

/** Start or stop measuring (prefs.usage). */
export function watchUsage(on: boolean) {
  invoke("usage_on", { on }).catch(() => {});
  clearInterval(timer);
  if (!on) return;
  const pull = async () => {
    const more = await invoke<Sample[]>("usage", { since: usage.samples.at(-1)?.t ?? 0 }).catch(() => []);
    if (more.length) usage.samples = [...usage.samples, ...more].slice(-1440);
  };
  pull();
  timer = setInterval(pull, 5000);
}

export const sum = (s: Sample) => s.roost.mem + s.rex.mem + s.claude.mem;
export const cpuSum = (s: Sample) => s.roost.cpu + s.rex.cpu + s.claude.cpu;
/** 512 MB, 1.4 GB. */
export const bytes = (n: number) => (n >= 1073741824 ? `${(n / 1073741824).toFixed(1)} GB` : `${Math.round(n / 1048576)} MB`);
export const pct = (n: number) => `${n < 10 ? n.toFixed(1) : Math.round(n)}%`;
