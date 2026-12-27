export interface PopoverOptions {
  trigger: HTMLElement | null;
  align?: "start" | "end";
  gap?: number;
  padding?: number;
  maxHeight?: number;
  /** Pointer dismissal. Escape is handled here too so both trigger- and
   *  focus-based menus share one keyboard path. */
  onDismiss?: () => void;
}

/** Fixed positioning + outside dismissal for a portaled floating layer.
 *  The trigger keeps focus for select-style controls; menus can move focus
 *  themselves. */
export function popover(node: HTMLElement, options: PopoverOptions) {
  let opts = options;
  let raf = 0;

  function place() {
    const trigger = opts.trigger;
    if (!trigger) return;
    const rect = trigger.getBoundingClientRect();
    const vw = window.innerWidth;
    const vh = window.innerHeight;
    const pad = opts.padding ?? 8;
    const gap = opts.gap ?? 8;

    node.style.position = "fixed";
    const menuW = Math.max(node.offsetWidth, 160);
    let left = opts.align === "start" ? rect.left : rect.right - menuW;
    left = Math.max(pad, Math.min(left, vw - menuW - pad));

    const spaceBelow = vh - rect.bottom - gap - pad;
    const spaceAbove = rect.top - gap - pad;
    const naturalH = node.scrollHeight || node.offsetHeight || 0;
    const down = naturalH <= spaceBelow || spaceBelow >= spaceAbove;
    const available = Math.max(120, down ? spaceBelow : spaceAbove);
    const maxH = Math.min(available, opts.maxHeight ?? 380);
    node.style.maxHeight = `${maxH}px`;
    node.style.overflowY = "auto";
    const height = Math.min(naturalH || maxH, maxH);
    let top = down ? rect.bottom + gap : rect.top - gap - height;
    top = Math.max(pad, Math.min(top, vh - height - pad));

    node.style.left = `${left}px`;
    node.style.top = `${top}px`;
    node.dataset.placement = down ? "down" : "up";
    node.style.setProperty(
      "--popover-origin-x",
      `${Math.max(14, Math.min(rect.left + rect.width / 2 - left, menuW - 14))}px`,
    );
  }

  function schedule() {
    if (raf) return;
    raf = requestAnimationFrame(() => {
      raf = 0;
      place();
    });
  }

  function onPointerDown(e: PointerEvent) {
    const target = e.target as Node | null;
    if (!target) return;
    if (node.contains(target) || opts.trigger?.contains(target)) return;
    opts.onDismiss?.();
  }

  function onKeydown(e: KeyboardEvent) {
    if (e.key !== "Escape") return;
    e.preventDefault();
    e.stopPropagation();
    opts.onDismiss?.();
    opts.trigger?.focus();
  }

  place();
  window.addEventListener("resize", schedule);
  window.addEventListener("scroll", schedule, true);
  document.addEventListener("pointerdown", onPointerDown, true);
  document.addEventListener("keydown", onKeydown, true);

  return {
    update(next: PopoverOptions) {
      opts = next;
      schedule();
    },
    destroy() {
      if (raf) cancelAnimationFrame(raf);
      window.removeEventListener("resize", schedule);
      window.removeEventListener("scroll", schedule, true);
      document.removeEventListener("pointerdown", onPointerDown, true);
      document.removeEventListener("keydown", onKeydown, true);
    },
  };
}
