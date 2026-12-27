/** Toggle the native `inert` attribute. Svelte's attribute handling is
 *  version-sensitive for this newer boolean attribute, so set it directly. */
export function inert(node: HTMLElement, value: boolean) {
  function apply(on: boolean) {
    if (on) node.setAttribute("inert", "");
    else node.removeAttribute("inert");
  }
  apply(value);
  return { update: apply };
}
