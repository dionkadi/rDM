// Focus management for modal sheets: move focus in, keep Tab inside, and
// restore the opener when the sheet closes.
const FOCUSABLE =
  'a[href], button:not([disabled]), input:not([disabled]), ' +
  'select:not([disabled]), textarea:not([disabled]), ' +
  '[tabindex]:not([tabindex="-1"])';

export function focusTrap(node: HTMLElement) {
  const previous = document.activeElement as HTMLElement | null;
  const focusables = () =>
    Array.from(node.querySelectorAll<HTMLElement>(FOCUSABLE)).filter(
      (el) =>
        !el.hasAttribute("disabled") &&
        // `tabindex="-1"` elements are programmatically focusable but
        // not part of the Tab order (e.g. listbox options navigated
        // with aria-activedescendant).
        el.tabIndex >= 0 &&
        // A collapsed section (`inert` / aria-hidden ancestor) must not
        // contribute hidden fields to the tab ring.
        !el.closest('[aria-hidden="true"], [inert]'),
    );

  const preferred = node.querySelector<HTMLElement>("[data-autofocus]");
  (preferred ?? focusables()[0])?.focus();

  function onKeydown(e: KeyboardEvent) {
    if (e.key !== "Tab") return;
    const items = focusables();
    if (items.length === 0) {
      e.preventDefault();
      return;
    }
    const first = items[0];
    const last = items[items.length - 1];
    const active = document.activeElement as HTMLElement | null;
    if (!active || !items.includes(active)) {
      // Focus could be on an element that just became hidden (a
      // collapsed section, a disabled button). Pull it back into the
      // dialog instead of letting Tab escape to the page.
      e.preventDefault();
      (e.shiftKey ? last : first).focus();
      return;
    }
    if (e.shiftKey && document.activeElement === first) {
      e.preventDefault();
      last.focus();
    } else if (!e.shiftKey && document.activeElement === last) {
      e.preventDefault();
      first.focus();
    }
  }

  node.addEventListener("keydown", onKeydown);
  return {
    destroy() {
      node.removeEventListener("keydown", onKeydown);
      if (previous && document.contains(previous)) previous.focus();
    },
  };
}
