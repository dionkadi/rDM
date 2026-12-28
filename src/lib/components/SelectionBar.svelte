<script lang="ts">
  import { createEventDispatcher, tick } from "svelte";
  import type { ToolInfo } from "../types";
  import { downloads } from "../stores/downloads";
  import { clearSelection, hasSelection, selectedIds } from "../stores/ui";
  import { fmtBytes } from "../utils/formatters";
  import { materialize } from "../utils/transitions";
  import Icon from "./Icon.svelte";

  export let ffmpegState: ToolInfo | null = null;

  const dispatch = createEventDispatcher<{
    action: { type: string; ids: string[]; limit?: number | null };
  }>();

  let showLimitInput = false;
  let bulkLimit = "";
  let limitEl: HTMLInputElement | null = null;

  $: count = $selectedIds.size;
  $: selectedRows = $downloads.filter((d) => $selectedIds.has(d.id));
  $: activeCount = selectedRows.filter(
    (d) => d.status === "downloading" || d.status === "connecting",
  ).length;
  $: downloaded = selectedRows.reduce((sum, d) => sum + (d.downloaded || 0), 0);
  $: total = selectedRows.reduce((sum, d) => sum + (d.totalSize || 0), 0);
  $: allFinished =
    selectedRows.length === 2 && selectedRows.every((d) => d.status === "completed");
  $: mergeDisabled = !allFinished || ffmpegState?.path === null;
  $: mergeTitle = !allFinished
    ? "Select exactly two finished downloads to merge a DASH video + audio pair"
    : ffmpegState?.path === null
      ? "Merging needs ffmpeg, which was not found on PATH"
      : "Merge the two into one playable file (ffmpeg stream copy)";

  function fire(type: string, extra: Record<string, unknown> = {}) {
    const ids = Array.from($selectedIds);
    if (ids.length === 0) return;
    dispatch("action", { type, ids, ...extra });
  }

  async function openLimit() {
    showLimitInput = true;
    bulkLimit = "";
    await tick();
    limitEl?.focus();
  }

  function closeLimit() {
    showLimitInput = false;
    bulkLimit = "";
  }

  function applyBulkLimit() {
    const raw = bulkLimit.trim();
    let limit: number | null = null;
    if (raw !== "") {
      const mb = Number(raw);
      if (!Number.isFinite(mb) || mb < 0) return;
      limit = mb === 0 ? null : Math.round(mb * 1024 * 1024);
    }
    fire("set-limit", { limit });
    closeLimit();
  }
</script>

{#if $hasSelection}
  <div
    class="bar glass-popover"
    role="toolbar"
    aria-label={`Bulk actions for ${count} selected downloads`}
    transition:materialize={{ y: 18, duration: 300, scale: 0.97 }}
  >
    <div class="summary">
      <button
        class="x"
        type="button"
        aria-label="Clear selection"
        title="Clear selection (Esc)"
        on:click={clearSelection}
      >
        <Icon name="x" size={14} stroke={2.2} />
      </button>
      <span class="count"><strong class="numeric">{count}</strong> selected</span>
      <span class="sep" aria-hidden="true"></span>
      <span class="stat">
        <span class="active-dot" class:on={activeCount > 0}></span>
        <span class="numeric">{activeCount}</span> active
      </span>
      <span class="stat numeric">
        {fmtBytes(downloaded)}{total > 0 ? ` / ${fmtBytes(total)}` : ""}
      </span>
    </div>

    <div class="actions">
      <button class="bar-btn" type="button" title="Pause selected" on:click={() => fire("pause")}>
        <Icon name="pause" size={14} />
        <span>Pause</span>
      </button>
      <button class="bar-btn accent" type="button" title="Resume selected" on:click={() => fire("resume")}>
        <Icon name="play" size={14} />
        <span>Resume</span>
      </button>

      {#if showLimitInput}
        <div class="limit-edit">
          <input
            bind:this={limitEl}
            class="limit-input numeric"
            type="text"
            inputmode="decimal"
            bind:value={bulkLimit}
            placeholder="MB/s"
            aria-label="Speed limit in MB per second"
            on:keydown={(e) => {
              if (e.key === "Enter") {
                e.preventDefault();
                applyBulkLimit();
              } else if (e.key === "Escape") {
                e.stopPropagation();
                closeLimit();
              }
            }}
          />
          <button class="mini-action" type="button" aria-label="Apply speed limit" title="Apply" on:click={applyBulkLimit}>
            <Icon name="check" size={14} stroke={2.2} />
          </button>
          <button class="mini-action" type="button" aria-label="Cancel speed limit" title="Cancel" on:click={closeLimit}>
            <Icon name="x" size={13} stroke={2.2} />
          </button>
        </div>
      {:else}
        <button class="bar-btn" type="button" title="Set a speed limit for the selection" on:click={openLimit}>
          <Icon name="sliders" size={14} />
          <span>Limit</span>
        </button>
      {/if}

      <button
        class="bar-btn"
        type="button"
        disabled={mergeDisabled}
        title={mergeTitle}
        on:click={() => fire("merge")}
      >
        <Icon name="layers" size={14} />
        <span>Merge</span>
      </button>
      <button class="bar-btn" type="button" title="Move selected files to Trash" on:click={() => fire("trash")}>
        <Icon name="trash" size={14} />
        <span>Trash</span>
      </button>
      <button class="bar-btn danger" type="button" title="Remove selected from the list" on:click={() => fire("remove")}>
        <Icon name="x" size={14} />
        <span>Remove</span>
      </button>
    </div>
  </div>
{/if}

<style>
  .bar {
    position: fixed;
    left: 50%;
    bottom: 18px;
    z-index: var(--z-overlay);
    display: flex;
    align-items: center;
    gap: 14px;
    flex-wrap: wrap;
    max-width: calc(100vw - 24px);
    padding: 7px 9px 7px 11px;
    border-radius: 26px;
    translate: -50% 0;
  }

  .summary {
    display: flex;
    align-items: center;
    gap: 9px;
    flex: 1 1 auto;
    min-width: max-content;
    color: var(--text-secondary);
    font-size: var(--text-sm);
    white-space: nowrap;
  }

  .x {
    position: relative;
    isolation: isolate;
    display: grid;
    place-items: center;
    width: 26px;
    height: 26px;
    padding: 0;
    border: 0;
    border-radius: 50%;
    background: var(--control-sheen), var(--control-bg);
    color: var(--text-secondary);
    box-shadow: inset 0 1px 0 var(--control-highlight);
    transition:
      background var(--duration-fast) var(--ease-out),
      color var(--duration-fast) var(--ease-out),
      transform var(--duration-base) var(--ease-liquid);
  }

  .x:hover {
    background: var(--control-sheen), var(--control-bg-hover);
    color: var(--text-primary);
  }

  .x:active {
    transform: scale(0.92);
  }

  .count {
    color: var(--text-primary);
  }

  .count strong {
    font-weight: 700;
  }

  .sep {
    width: 1px;
    height: 16px;
    background: var(--divider-strong);
  }

  .stat {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    color: var(--text-tertiary);
  }

  .active-dot {
    width: 6px;
    height: 6px;
    border-radius: 50%;
    background: var(--text-tertiary);
  }

  .active-dot.on {
    background: var(--accent);
    box-shadow: 0 0 0 3px var(--accent-soft);
  }

  .actions {
    display: flex;
    align-items: center;
    gap: 2px;
    flex-wrap: wrap;
    justify-content: flex-end;
  }

  .bar-btn {
    position: relative;
    isolation: isolate;
    display: inline-flex;
    align-items: center;
    gap: 6px;
    height: 30px;
    padding: 0 9px;
    border: 1px solid transparent;
    border-radius: 999px;
    background: transparent;
    color: var(--text-secondary);
    font-size: var(--text-sm);
    font-weight: 500;
    white-space: nowrap;
    transition:
      background var(--duration-fast) var(--ease-out),
      color var(--duration-fast) var(--ease-out),
      box-shadow var(--duration-fast) var(--ease-out),
      transform var(--duration-fast) var(--ease-out);
  }

  .bar-btn:hover:not(:disabled) {
    background: var(--control-sheen), var(--control-bg);
    color: var(--text-primary);
    box-shadow: inset 0 1px 0 var(--control-highlight);
  }

  .bar-btn:active:not(:disabled) {
    transform: scale(0.95);
  }

  .bar-btn.accent {
    background:
      radial-gradient(130% 160% at 20% 0%, var(--accent-soft-strong), transparent 62%),
      var(--glass-sheen), var(--control-bg);
    color: var(--accent);
    box-shadow: inset 0 1px 0 var(--control-highlight),
      0 6px 16px -12px var(--accent-glow);
  }

  .bar-btn.accent:hover:not(:disabled) {
    background:
      radial-gradient(130% 160% at 20% 0%, var(--accent-soft-strong), transparent 62%),
      var(--glass-sheen), var(--control-bg-hover);
    color: var(--accent);
  }

  .bar-btn.danger {
    color: var(--danger);
  }

  .bar-btn.danger:hover:not(:disabled) {
    background: var(--danger-soft);
    color: var(--danger);
  }

  .bar-btn:disabled {
    opacity: 0.38;
  }

  .limit-edit {
    display: inline-flex;
    align-items: center;
    gap: 3px;
    height: 30px;
    padding: 0 4px 0 10px;
    border: 1px solid var(--focus-ring);
    border-radius: var(--radius-pill);
    background: var(--field-bg-focus);
    box-shadow: 0 0 0 3px var(--focus-soft);
  }

  .limit-input {
    width: 64px;
    padding: 0;
    border: 0;
    background: transparent;
    color: var(--text-primary);
    font-size: var(--text-xs);
    outline: none;
  }

  .limit-input::placeholder {
    color: var(--text-tertiary);
  }

  .mini-action {
    display: grid;
    place-items: center;
    width: 24px;
    height: 24px;
    padding: 0;
    border: 0;
    border-radius: 50%;
    background: transparent;
    color: var(--text-secondary);
  }

  .mini-action:hover {
    background: var(--control-bg-hover);
    color: var(--text-primary);
  }

  @media (max-width: 760px) {
    .bar {
      left: 12px;
      right: 12px;
      bottom: 12px;
      max-width: none;
      translate: none;
    }

    .summary {
      flex-basis: 100%;
    }

    .actions {
      justify-content: flex-start;
    }
  }
</style>
