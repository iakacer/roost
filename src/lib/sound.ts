// Roost's two sounds, made on the spot (no audio files): a conversation finished, or Claude needs
// an answer (permission, a question). Soft sine notes with a quick fade, quiet next to other apps.
let ctx: AudioContext | null = null;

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
  const t0 = ctx.currentTime + 0.02;
  for (const [freq, at] of NOTES[kind]) {
    const osc = ctx.createOscillator();
    const gain = ctx.createGain();
    osc.type = "sine";
    osc.frequency.value = freq;
    gain.gain.setValueAtTime(0, t0 + at);
    gain.gain.linearRampToValueAtTime(0.16, t0 + at + 0.01);
    gain.gain.exponentialRampToValueAtTime(0.001, t0 + at + 0.45);
    osc.connect(gain).connect(ctx.destination);
    osc.start(t0 + at);
    osc.stop(t0 + at + 0.5);
  }
}
