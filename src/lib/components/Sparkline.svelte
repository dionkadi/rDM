<script lang="ts">
  import { onDestroy, onMount } from "svelte";

  export let speed: number = 0;
  export let height: number = 58;

  const MAX_POINTS = 48;
  const W = 240;
  const H = 64;
  let samples: number[] = new Array(24).fill(0);
  let timer: ReturnType<typeof setInterval> | null = null;

  function sample() {
    samples = [...samples.slice(1 - MAX_POINTS), Math.max(0, speed)];
  }

  $: max = Math.max(1, ...samples) * 1.15;
  $: points = samples.map((value, i) => ({
    x: samples.length <= 1 ? W : (i / (samples.length - 1)) * W,
    y: H - 7 - (value / max) * (H - 16),
  }));
  $: linePath = points
    .map((p, i) => `${i === 0 ? "M" : "L"}${p.x.toFixed(2)} ${p.y.toFixed(2)}`)
    .join(" ");
  $: areaPath =
    points.length > 0
      ? `${linePath} L${points[points.length - 1].x.toFixed(2)} ${H} L${points[0].x.toFixed(2)} ${H} Z`
      : "";

  onMount(() => {
    sample();
    timer = setInterval(sample, 1000);
  });

  onDestroy(() => {
    if (timer) clearInterval(timer);
  });
</script>

<svg
  class="spark"
  viewBox="0 0 {W} {H}"
  preserveAspectRatio="none"
  style:height={`${height}px`}
  role="img"
  aria-label="Recent download speed"
>
  <defs>
    <linearGradient id="spark-area" x1="0" y1="0" x2="0" y2="1">
      <stop offset="0%" style="stop-color: var(--accent); stop-opacity: 0.32" />
      <stop offset="100%" style="stop-color: var(--accent); stop-opacity: 0" />
    </linearGradient>
  </defs>
  <line
    x1="0"
    y1={H - 7}
    x2={W}
    y2={H - 7}
    style="stroke: var(--divider); stroke-width: 1"
    vector-effect="non-scaling-stroke"
  />
  {#if areaPath}
    <path d={areaPath} fill="url(#spark-area)" />
    <path
      class="spark-line"
      d={linePath}
      fill="none"
      style="stroke: var(--accent); stroke-width: 1.8; stroke-linecap: round; stroke-linejoin: round"
      vector-effect="non-scaling-stroke"
    />
  {/if}
</svg>

<style>
  .spark {
    display: block;
    width: 100%;
    overflow: visible;
  }

  .spark-line {
    filter: drop-shadow(0 0 5px var(--accent-glow));
  }
</style>
