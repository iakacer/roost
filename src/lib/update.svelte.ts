// A newer Roost: once a day GitHub is asked for the latest release (nothing else is sent), unless
// Settings > General turns it off. The answer is kept, so a restart doesn't ask again.
import { prefs } from "./prefs.svelte";

export const RELEASES = "https://github.com/iakacer/roost/releases/latest";
const API = "https://api.github.com/repos/iakacer/roost/releases/latest";
const DAY = 86_400_000;

export const update = $state({ latest: localStorage.getItem("latest") ?? "" });

export async function checkUpdate() {
  if (!prefs.p.updates || Date.now() - Number(localStorage.getItem("latestAt") ?? 0) < DAY) return;
  try {
    const r = await fetch(API, { headers: { Accept: "application/vnd.github+json" } });
    if (!r.ok) return;
    update.latest = String((await r.json()).tag_name ?? "").replace(/^v/, "");
    localStorage.setItem("latest", update.latest);
    localStorage.setItem("latestAt", String(Date.now()));
  } catch {
    /* offline: next time */
  }
}

/** A later Roost than `version` is out (and the person wants to hear about it). */
export const available = (version: string) => Boolean(prefs.p.updates && version && newer(update.latest, version));

/** `a` is a later version than `b` (1.10.0 > 1.9.2). */
function newer(a: string, b: string) {
  const x = a.split(".").map(Number), y = b.split(".").map(Number);
  for (let i = 0; i < 3; i++) if ((x[i] || 0) !== (y[i] || 0)) return (x[i] || 0) > (y[i] || 0);
  return false;
}
