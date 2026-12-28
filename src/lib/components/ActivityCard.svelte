<script lang="ts">
  import { onDestroy, onMount } from "svelte";
  import { aggregateSpeed, counts, totalDownloaded } from "../stores/downloads";
  import { globalSpeedLimitLabel } from "../stores/ui";
  import { settings, speedLimitLabel } from "../stores/settings";
  import {
    currentMinuteOfDay,
    effectiveGlobalLimit,
    scheduleCovers,
  } from "../utils/schedule";
  import { fmtBytes, fmtRate } from "../utils/formatters";
  import Sparkline from "./Sparkline.svelte";

  let nowMinute = currentMinuteOfDay();
  let clock: ReturnType<typeof setInterval> | null = null;
  onMount(() => {
    clock = setInterval(() => {
      nowMinute = currentMinuteOfDay();
    }, 30_000);
  });
  onDestroy(() => {
    if (clock) clearInterval(clock);
  });

  $: windows = $settings?.bandwidthSchedules ?? [];
  $: effectiveLimit = $settings
    ? effectiveGlobalLimit($settings.speedLimitGlobal, windows, nowMinute)
    : null;
  $: speedLimitText = $settings ? speedLimitLabel(effectiveLimit) : $globalSpeedLimitLabel;
  $: scheduledNow = windows.some((w) => scheduleCovers(w, nowMinute));
</script>

<section class="activity glass-card" aria-label="Transfer activity">
  <div class="head">
    <div class="label-row">
      <span class="live-dot" class:on={$counts.active > 0}></span>
      <span class="label">Activity</span>
    </div>
    <span class="pill" class:accent={$counts.active > 0}>
      <span class="pill-dot"></span>
      {$counts.active > 0 ? "Live" : "Quiet"}
    </span>
  </div>

  <div class="signal">
    <div class="speed-copy">
      <div class="speed numeric">
        {#if $counts.active > 0}
          {fmtRate($aggregateSpeed)}
        {:else}
          Idle
        {/if}
      </div>
      <p
        class="summary"
        role="status"
        aria-live="polite"
        aria-atomic="true"
        aria-busy={$counts.active > 0}
      >
        {#if $counts.active > 0}
          {$counts.active} active{$counts.queued > 0 ? ` · ${$counts.queued} waiting` : ""}
        {:else if $counts.queued > 0}
          {$counts.queued} waiting for a slot
        {:else}
          Nothing on the wire
        {/if}
      </p>
    </div>
    <div class="chart">
      {#if $counts.active > 0}
        <Sparkline speed={$aggregateSpeed} height={44} />
      {:else}
        <div class="calm" aria-hidden="true">
          <span></span>
          <span></span>
          <span></span>
          <span></span>
          <span></span>
          <span></span>
          <span></span>
        </div>
      {/if}
    </div>
  </div>

  <div class="metrics">
    <div class="metric">
      <span class="k">Downloaded</span>
      <span class="v numeric">{fmtBytes($totalDownloaded)}</span>
    </div>
    <div class="metric">
      <span class="k">Speed limit</span>
      <span
        class="v numeric"
        title={scheduledNow ? "A bandwidth schedule window is active" : undefined}
      >
        {speedLimitText}{#if scheduledNow}<span class="scheduled-tag">{" · scheduled"}</span>{/if}
      </span>
    </div>
    <div class="metric">
      <span class="k">Completed</span>
      <span class="v numeric">{$counts.completed}</span>
    </div>
  </div>
</section>

<style>
  .activity {
    display: flex;
    flex-direction: column;
    min-width: 0;
    padding: 16px 18px 14px;
    border-radius: var(--radius-card);
    overflow: hidden;
  }

  .head {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: 10px;
  }

  .label-row {
    display: flex;
    align-items: center;
    gap: 7px;
  }

  .label {
    color: var(--text-secondary);
    font-size: var(--text-xs);
    font-weight: 600;
  }

  .live-dot {
    width: 7px;
    height: 7px;
    border-radius: 50%;
    background: var(--text-tertiary);
  }

  .live-dot.on {
    background: var(--accent);
    box-shadow: 0 0 0 4px var(--accent-soft);
    animation: breathe 2.4s ease-in-out infinite;
  }

  .speed {
    font-family: var(--font-display);
    font-size: var(--text-display);
    font-weight: 600;
    line-height: 1;
    letter-spacing: -0.035em;
    color: var(--text-primary);
  }

  .summary {
    margin-top: 5px;
    color: var(--text-tertiary);
    font-size: var(--text-xs);
    line-height: 1.4;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .head .pill {
    flex: none;
  }

  .pill-dot {
    width: 5px;
    height: 5px;
    border-radius: 50%;
    background: currentColor;
  }

  .signal {
    display: flex;
    align-items: center;
    gap: 12px;
    margin: 7px 0 6px;
    min-width: 0;
  }

  .speed-copy {
    flex: none;
    min-width: 0;
  }

  .chart {
    flex: 1 1 80px;
    height: 44px;
    min-width: 0;
  }

  .calm {
    display: flex;
    align-items: center;
    gap: 4px;
    height: 100%;
    padding: 0 2px;
    opacity: 0.55;
  }

  .calm span {
    flex: 1;
    height: 3px;
    border-radius: 99px;
    background: var(--track);
  }

  .calm span:nth-child(2n) {
    height: 7px;
    opacity: 0.7;
  }

  .calm span:nth-child(3n) {
    height: 11px;
    opacity: 0.55;
  }

  .metrics {
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    gap: 8px;
    margin-top: 2px;
    padding-top: 10px;
    border-top: 1px solid var(--divider);
  }

  .metric {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }

  .metric .k {
    color: var(--text-tertiary);
    font-size: var(--text-2xs);
    white-space: nowrap;
  }

  .metric .v {
    color: var(--text-primary);
    font-size: var(--text-sm);
    font-weight: 600;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .scheduled-tag {
    color: var(--accent);
    font-size: var(--text-2xs);
    font-weight: 600;
  }

  @keyframes breathe {
    0%,
    100% {
      opacity: 1;
      transform: scale(1);
    }
    50% {
      opacity: 0.5;
      transform: scale(0.86);
    }
  }
</style>
