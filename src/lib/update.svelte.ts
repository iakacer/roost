// A newer Roost: GitHub is asked for the latest release (nothing else is sent) when Roost starts
// and every hour, unless Settings > About Roost turns it off; "Check for updates" there asks at
// once. The answer is kept, so a restart within the hour doesn't ask again.
import { prefs } from "./prefs.svelte";
import { updateInstall } from "./api";

export const RELEASES = "https://github.com/iakacer/roost/releases/latest";
const API = "https://api.github.com/repos/iakacer/roost/releases/latest";
const HOUR = 3_600_000;

export const update = $state({
  latest: localStorage.getItem("latest") ?? "",
  /** When GitHub last answered (ms). */
  checkedAt: Number(localStorage.getItem("latestAt") ?? 0),
  checking: false,
  /** The last check couldn't reach GitHub. */
  failed: false,
  /** Install once no conversation is working or waiting for an answer. */
  pending: false,
  installing: false,
});
/** Roost installs itself only on Windows (update.rs); elsewhere the release page opens. */
export const canInstall = navigator.userAgent.includes("Windows");

/** Download the newest installer, check it against GitHub's SHA-256, then Roost quits, it
 *  installs, and the new Roost starts. */
export async function installUpdate() {
  update.pending = false;
  update.installing = true;
  try {
    const r = await fetch(API, { headers: { Accept: "application/vnd.github+json" } });
    if (!r.ok) throw new Error(`GitHub: ${r.status}`);
    const j = await r.json();
    const a = (j.assets ?? []).find((x: any) => /_x64-setup\.exe$/.test(x.name));
    if (!a?.digest) throw new Error("no installer in the release");
    await updateInstall(a.browser_download_url, a.digest, String(j.tag_name).replace(/^v/, ""));
    setTimeout(() => (update.installing = false), 15_000); // still here: something stopped it
  } catch (e) {
    update.installing = false;
    throw e;
  }
}

/** Ask GitHub now (`force`: the button), or, when checking is on, if the last answer is over an
 *  hour old. */
export async function checkUpdate(force = false) {
  if (update.checking || (!force && (!prefs.p.updates || Date.now() - update.checkedAt < HOUR))) return;
  update.checking = true;
  try {
    const r = await fetch(API, { headers: { Accept: "application/vnd.github+json" } });
    if (!r.ok) throw new Error(String(r.status));
    update.latest = String((await r.json()).tag_name ?? "").replace(/^v/, "");
    update.checkedAt = Date.now();
    update.failed = false;
    localStorage.setItem("latest", update.latest);
    localStorage.setItem("latestAt", String(update.checkedAt));
  } catch {
    update.failed = true; // offline: next time
  } finally {
    update.checking = false;
  }
}

/** Check now and then every hour, for as long as Roost runs (each one skips itself when off). */
export function watchUpdates() {
  checkUpdate();
  setInterval(() => checkUpdate(), HOUR / 4);
}

/** A later Roost than `version` is out. */
export const available = (version: string) => Boolean(version && newer(update.latest, version));

/** `a` is a later version than `b` (1.10.0 > 1.9.2). */
function newer(a: string, b: string) {
  const x = a.split(".").map(Number), y = b.split(".").map(Number);
  for (let i = 0; i < 3; i++) if ((x[i] || 0) !== (y[i] || 0)) return (x[i] || 0) > (y[i] || 0);
  return false;
}
