// Roost's two sounds: a conversation finished, or Claude needs an answer (permission, a
// question). Its own are files in static/sounds; if one can't play, two soft sine notes stand in.
// A mod can bring its own two (Settings > Notifications > Sound set).
import { prefs } from "./prefs.svelte";
import { mods } from "./mods.svelte";

let ctx: AudioContext | null = null;
const decoded = new Map<ArrayBuffer, Promise<AudioBuffer>>();

/** The page may only start sound after the person has clicked or typed once: get ready then. */
export function readySound() {
  const wake = () => {
    ctx ??= new AudioContext();
    if (ctx.state === "suspended") ctx.resume();
  };
  addEventListener("pointerdown", wake, { capture: true });
  addEventListener("keydown", wake, { capture: true });
}

const NOTES = {
  done: [[659.25, 0], [880, 0.11]], // E5 then A5: done, rising
  input: [[784, 0], [784, 0.16]], // G5 twice: your turn
} as const;

let last = 0;

/** Play one; several at once (a few conversations finishing together) sound once. */
export function chime(kind: keyof typeof NOTES) {
  const now = Date.now();
  if (now - last < 1500) return;
  last = now;
  ctx ??= new AudioContext();
  if (ctx.state === "suspended") ctx.resume();
  const file = (prefs.p.soundSet && mods.soundOf(prefs.p.soundSet, kind)) || own(kind);
  play(file).catch(() => notes(kind));
}

/** Roost's own sound files, fetched once. */
const OWN = { done: "/sounds/finished.wav", input: "/sounds/needs-attention.wav" } as const;
const owned = new Map<string, Promise<ArrayBuffer>>();
function own(kind: keyof typeof NOTES) {
  if (!owned.has(kind)) {
    const p = fetch(OWN[kind]).then((r) => (r.ok ? r.arrayBuffer() : Promise.reject(r.status)));
    p.catch(() => owned.delete(kind)); // try again next time
    owned.set(kind, p);
  }
  return owned.get(kind)!;
}

/** A sound file (any format the webview plays: wav, mp3, ogg …). */
async function play(file: Promise<ArrayBuffer>) {
  const c = ctx!;
  const bytes = await file;
  if (!decoded.has(bytes)) decoded.set(bytes, c.decodeAudioData(bytes.slice(0)));
  const src = c.createBufferSource();
  src.buffer = await decoded.get(bytes)!;
  src.connect(c.destination);
  src.start();
}

function notes(kind: keyof typeof NOTES) {
  const c = ctx!;
  const t0 = c.currentTime + 0.02;
  for (const [freq, at] of NOTES[kind]) {
    const osc = c.createOscillator();
    const gain = c.createGain();
    osc.type = "sine";
    osc.frequency.value = freq;
    gain.gain.setValueAtTime(0, t0 + at);
    gain.gain.linearRampToValueAtTime(0.16, t0 + at + 0.01);
    gain.gain.exponentialRampToValueAtTime(0.001, t0 + at + 0.45);
    osc.connect(gain).connect(c.destination);
    osc.start(t0 + at);
    osc.stop(t0 + at + 0.5);
  }
}
