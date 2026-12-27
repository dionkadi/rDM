import { cubicOut } from "svelte/easing";

export interface MaterializeParams {
  duration?: number;
  y?: number;
  blur?: number;
  scale?: number;
}

/** Glass material arriving: opacity, a small scale change and a blur
 *  cross-fade. Under reduced motion only the opacity cross-fade remains. */
export function materialize(_node: HTMLElement, params: MaterializeParams = {}) {
  const reduce =
    typeof window !== "undefined" &&
    window.matchMedia("(prefers-reduced-motion: reduce)").matches;
  const duration = params.duration ?? 300;
  const y = params.y ?? 0;
  const blur = params.blur ?? 10;
  const scale = params.scale ?? 0.965;

  return {
    duration: reduce ? 150 : duration,
    easing: cubicOut,
    css: (t: number, u: number) =>
      reduce
        ? `opacity:${t};`
        : `opacity:${t}; transform: translate3d(0, ${u * y}px, 0) scale(${scale + (1 - scale) * t}); filter: blur(${u * blur}px);`,
  };
}
