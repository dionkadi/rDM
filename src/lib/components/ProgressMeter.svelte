<script lang="ts">
  import type { ChunkState, DownloadStatus, SegmentProgress } from "../types";

  export let progress: number = 0;
  export let status: DownloadStatus = "queued";
  export let chunks: ChunkState[] = [];
  export let segmentProgress: SegmentProgress | null = null;
  export let height: number = 8;

  $: hasSegments = chunks.length > 1;
  $: fillPct = Math.min(100, Math.max(0, progress));
  $: activePct =
    segmentProgress && segmentProgress.total > 0 && segmentProgress.active > 0
      ? Math.min(
          100 - fillPct,
          Math.max(1.5, (segmentProgress.active / segmentProgress.total) * 100),
        )
      : 0;

  $: tickPositions = (() => {
    if (!hasSegments) return [] as number[];
    const finite = chunks.filter(
      (c) => Number.isFinite(c.end) && c.end < Number.MAX_SAFE_INTEGER,
    );
    if (finite.length < 2) return [] as number[];
    const total = Math.max(...finite.map((c) => c.end + 1));
    if (!total) return [] as number[];
    const raw = finite
      .slice(0, -1)
      .map((c) => Math.min(99.5, Math.max(0.5, ((c.end + 1) / total) * 100)));
    const step = Math.ceil(raw.length / 16);
    return step > 1 ? raw.filter((_, i) => i % step === 0) : raw;
  })();
</script>

<div
  class="meter"
  class:live={status === "downloading" || status === "connecting"}
  style:height={`${height}px`}
  role="progressbar"
  aria-valuenow={Math.round(progress)}
  aria-valuemin="0"
  aria-valuemax="100"
  aria-label="Download progress"
>
  <div class="fill status-{status}" style:width={`${fillPct}%`}>
    <span class="sheen"></span>
  </div>
  {#if hasSegments}
    {#each tickPositions as t}
      <span class="tick" style:left={`${t}%`}></span>
    {/each}
  {/if}
  {#if activePct > 0}
    <div class="inflight" style:left={`${fillPct}%`} style:width={`${activePct}%`}></div>
  {/if}
</div>

<style>
  .meter {
    position: relative;
    width: 100%;
    border-radius: var(--radius-pill);
    background:
      linear-gradient(180deg, rgba(0, 0, 0, 0.14), transparent 55%),
      var(--track);
    box-shadow:
      inset 0 1px 2px rgba(0, 0, 0, 0.26),
      inset 0 -1px 0 rgba(255, 255, 255, 0.08),
      0 0 0 1px rgba(255, 255, 255, 0.035);
    overflow: hidden;
  }

  .fill {
    position: relative;
    height: 100%;
    min-width: 0;
    border-radius: inherit;
    background: linear-gradient(90deg, var(--accent-strong), var(--accent));
    box-shadow: inset 0 1px 0 rgba(255, 255, 255, 0.4),
      inset 0 -1px 1px rgba(0, 0, 0, 0.16);
    transition: width 320ms var(--ease-spring);
  }

  .meter.live .fill {
    box-shadow: inset 0 1px 0 rgba(255, 255, 255, 0.45),
      inset 0 -1px 1px rgba(0, 0, 0, 0.16),
      0 0 16px -4px var(--accent-glow);
  }

  .fill.status-completed {
    background: linear-gradient(90deg, var(--success), var(--success));
    opacity: 0.78;
  }

  .fill.status-error,
  .fill.status-canceled {
    background: linear-gradient(90deg, var(--danger), var(--danger));
    opacity: 0.72;
  }

  .fill.status-paused {
    background: linear-gradient(90deg, var(--text-tertiary), var(--text-secondary));
    opacity: 0.75;
  }

  .fill.status-queued,
  .fill.status-scheduled {
    background: linear-gradient(90deg, var(--warning), var(--warning));
    opacity: 0.7;
  }

  .sheen {
    position: absolute;
    inset: 0;
    background: linear-gradient(
      180deg,
      rgba(255, 255, 255, 0.42) 0%,
      rgba(255, 255, 255, 0) 48%
    );
    pointer-events: none;
  }

  .meter.live .sheen {
    background:
      linear-gradient(
        110deg,
        transparent 34%,
        rgba(255, 255, 255, 0.55) 50%,
        transparent 66%
      ),
      linear-gradient(
        180deg,
        rgba(255, 255, 255, 0.42) 0%,
        rgba(255, 255, 255, 0) 48%
      );
    background-size: 220% 100%, 100% 100%;
    animation: meter-glint 2.8s linear infinite;
  }

  @keyframes meter-glint {
    from {
      background-position: 180% 0, 0 0;
    }
    to {
      background-position: -80% 0, 0 0;
    }
  }

  .tick {
    position: absolute;
    top: 0;
    bottom: 0;
    width: 1.5px;
    background: var(--glass-strong);
    opacity: 0.8;
    pointer-events: none;
  }

  .inflight {
    position: absolute;
    top: 0;
    bottom: 0;
    border-radius: var(--radius-pill);
    background: linear-gradient(180deg, var(--accent), var(--accent-strong));
    opacity: 0.38;
    box-shadow: inset 0 1px 0 rgba(255, 255, 255, 0.35);
    transition:
      left 320ms var(--ease-spring),
      width 320ms var(--ease-spring);
  }
</style>
