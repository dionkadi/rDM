/** Move a floating layer to <body> so backdrop-filter ancestors cannot
 *  become its containing block (which would clip fixed-position menus). */
export function portal(node: HTMLElement) {
  document.body.appendChild(node);
  return {
    destroy() {
      node.remove();
    },
  };
}
