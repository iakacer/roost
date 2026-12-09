// Dragging a splitter: the size follows the pointer once per frame, and terminals refit only
// when the drag ends (refitting each frame makes Claude redraw its whole screen every time).

/** Call from a splitter's pointerdown: `move` gets the pointer once per frame, `done` at the end. */
export function drag(e: PointerEvent, move: (m: PointerEvent) => void, done?: () => void) {
  const bar = e.currentTarget as HTMLElement;
  bar.setPointerCapture(e.pointerId);
  e.preventDefault();
  document.body.classList.add("dragging");
  bar.classList.add("active");
  let frame = 0;
  let last = e;
  const onMove = (m: PointerEvent) => {
    last = m;
    frame ||= requestAnimationFrame(() => {
      frame = 0;
      move(last);
    });
  };
  const onUp = () => {
    bar.removeEventListener("pointermove", onMove);
    cancelAnimationFrame(frame);
    move(last);
    document.body.classList.remove("dragging");
    bar.classList.remove("active");
    done?.();
    window.dispatchEvent(new Event("roost-relayout"));
  };
  bar.addEventListener("pointermove", onMove);
  bar.addEventListener("pointerup", onUp, { once: true });
}

/** A drag is going on: terminals wait for it to end before they refit. */
export const dragging = () => document.body.classList.contains("dragging");
