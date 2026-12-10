// What happens to conversations that other parts of Roost react to: the sound, the note beside
// the sidebar (+page.svelte), and later mods. One place emits; anyone can listen.

/** A conversation finished its work, or Claude needs an answer (a permission, a question). */
export type RoostEvent = { kind: "done" | "input"; id: string; title: string; cwd: string };

const listeners = new Set<(e: RoostEvent) => void>();

/** Listen; the function returned stops listening. */
export function onEvent(f: (e: RoostEvent) => void) {
  listeners.add(f);
  return () => void listeners.delete(f);
}

export function emit(e: RoostEvent) {
  for (const f of listeners) f(e);
}
