// Pointer-driven caustic for the Liquid Glass surfaces.
//
// A single delegated listener is cheaper than attaching one to every
// card/popover: on each frame we resolve the element under the cursor,
// store its local coordinates in `--glass-x` / `--glass-y`, and the
// shared `::after` lens layer turns those into a moving highlight.
// Only the hovered surface is touched, so idle cost is zero.

const SURFACES = [
  ".glass-panel",
  ".glass-card",
  ".glass-strong",
  ".glass-popover",
  ".btn",
  ".icon-btn",
  ".nav-item",
  ".tab",
  ".bar-btn",
  ".mode-btn",
  ".seg-btn",
].join(",");

export function startGlassLight(): () => void {
  if (typeof window === "undefined" || typeof document === "undefined") {
    return () => {};
  }
  const transparency = window.matchMedia?.("(prefers-reduced-transparency: reduce)");
  if (transparency?.matches) return () => {};

  let frame = 0;
  let x = -1;
  let y = -1;
  let current: HTMLElement | null = null;

  function clear(el: HTMLElement | null) {
    el?.style.removeProperty("--glass-x");
    el?.style.removeProperty("--glass-y");
  }

  function apply() {
    frame = 0;
    if (x < 0 || y < 0) return;
    const hit = document.elementFromPoint(x, y);
    const next = hit?.closest<HTMLElement>(SURFACES) ?? null;
    if (next !== current) {
      clear(current);
      current = next;
    }
    if (!current) return;
    const rect = current.getBoundingClientRect();
    current.style.setProperty("--glass-x", `${Math.round(x - rect.left)}px`);
    current.style.setProperty("--glass-y", `${Math.round(y - rect.top)}px`);
  }

  function onMove(event: PointerEvent) {
    if (event.pointerType === "touch") return;
    x = event.clientX;
    y = event.clientY;
    if (!frame) frame = requestAnimationFrame(apply);
  }

  function onLeave() {
    x = -1;
    y = -1;
    if (frame) {
      cancelAnimationFrame(frame);
      frame = 0;
    }
    clear(current);
    current = null;
  }

  window.addEventListener("pointermove", onMove, { passive: true });
  document.addEventListener("pointerleave", onLeave);
  window.addEventListener("blur", onLeave);

  return () => {
    if (frame) cancelAnimationFrame(frame);
    clear(current);
    window.removeEventListener("pointermove", onMove);
    document.removeEventListener("pointerleave", onLeave);
    window.removeEventListener("blur", onLeave);
  };
}
