<script lang="ts">
  import { onDestroy, onMount } from "svelte";
  import { get } from "svelte/store";
  import BrandMark from "./BrandMark.svelte";
  import Icon from "./Icon.svelte";
  import * as api from "../api";
  import {
    activeFilter,
    clearSelection,
    demoMode,
    extensionStatus,
    FILTER_LABELS,
    type FilterKey,
  } from "../stores/ui";
  import { scopedCounts, smartFolders } from "../stores/downloads";

  const NAV: Array<{ key: FilterKey; icon: string }> = [
    { key: "all", icon: "layers" },
    { key: "active", icon: "activity" },
    { key: "queued", icon: "clock" },
    { key: "paused", icon: "pause" },
    { key: "completed", icon: "check-circle" },
    { key: "error", icon: "alert" },
  ];

  const CATEGORIES: Array<{ key: FilterKey; icon: string }> = [
    { key: "video", icon: "film" },
    { key: "audio", icon: "music" },
    { key: "archive", icon: "archive" },
    { key: "document", icon: "file-text" },
    { key: "image", icon: "image" },
    { key: "binary", icon: "package" },
  ];

  let probeTimer: ReturnType<typeof setInterval> | null = null;

  $: countFor = (key: FilterKey): number => {
    switch (key) {
      case "all":
        return $scopedCounts.all;
      case "active":
        return $scopedCounts.active;
      case "queued":
        return $scopedCounts.queued;
      case "paused":
        return $scopedCounts.paused;
      case "completed":
        return $scopedCounts.completed;
      case "error":
        return $scopedCounts.errored;
      default:
        return $smartFolders[key]?.count ?? 0;
    }
  };

  $: categories = CATEGORIES.map((c) => ({ ...c, count: countFor(c.key) })).filter(
    (c) => c.count > 0,
  );

  async function refreshBridge() {
    if (get(demoMode)) return;
    try {
      const probe = await api.probeNativeHost();
      extensionStatus.update((s) => ({
        ...s,
        kind: probe.bound ? "ok" : "offline",
        label: probe.bound ? "Ready" : "Offline",
        port: probe.port,
        lastActivity:
          probe.lastEventUnix > 0
            ? new Date(probe.lastEventUnix * 1000).toLocaleString()
            : "Waiting for a capture",
        lastError: null,
      }));
    } catch (e) {
      extensionStatus.update((s) => ({
        ...s,
        kind: "error",
        label: "Unavailable",
        lastError: String(e),
      }));
    }
  }

  onMount(() => {
    void refreshBridge();
    probeTimer = setInterval(refreshBridge, 5000);
  });

  onDestroy(() => {
    if (probeTimer) clearInterval(probeTimer);
  });
</script>

<aside class="sidebar glass-panel" aria-label="Library navigation">
  <div class="brand">
    <BrandMark size={40} />
    <div class="brand-copy">
      <span class="brand-name">DM</span>
      <span class="brand-sub">Download Manager</span>
    </div>
  </div>

  <div class="nav-scroll">
    <nav class="group" aria-label="Download states">
      <span class="group-label">Library</span>
      {#each NAV as item}
        <button
          class="nav-item"
          class:active={$activeFilter === item.key}
          type="button"
          aria-pressed={$activeFilter === item.key}
          title={`${FILTER_LABELS[item.key]}${countFor(item.key) > 0 ? ` · ${countFor(item.key)}` : ""}`}
          on:click={() => activeFilter.set(item.key)}
        >
          <span class="nav-icon"><Icon name={item.icon} size={18} /></span>
          <span class="label">{FILTER_LABELS[item.key]}</span>
          {#if countFor(item.key) > 0}
            <span class="count numeric">{countFor(item.key)}</span>
          {/if}
        </button>
      {/each}
    </nav>

    {#if categories.length > 0}
      <nav class="group" aria-label="File categories">
        <span class="group-label">Categories</span>
        {#each categories as item}
          <button
            class="nav-item"
            class:active={$activeFilter === item.key}
            type="button"
            aria-pressed={$activeFilter === item.key}
            title={`${FILTER_LABELS[item.key]} · ${item.count}`}
            on:click={() => activeFilter.set(item.key)}
          >
            <span class="nav-icon"><Icon name={item.icon} size={18} /></span>
            <span class="label">{FILTER_LABELS[item.key]}</span>
            <span class="count numeric">{item.count}</span>
          </button>
        {/each}
      </nav>
    {/if}

    <nav class="group" aria-label="Archive">
      <span class="group-label">Archive</span>
      <button
        class="nav-item"
        class:active={$activeFilter === "history"}
        type="button"
        aria-pressed={$activeFilter === "history"}
        title="Completed downloads you can download again"
        on:click={() => {
          activeFilter.set("history");
          clearSelection();
        }}
      >
        <span class="nav-icon"><Icon name="clock" size={18} /></span>
        <span class="label">History</span>
      </button>
    </nav>
  </div>

  <div class="bridge" title={$demoMode ? "Preview data — no desktop bridge" : $extensionStatus.lastError ?? $extensionStatus.lastActivity}>
    <span
      class="bridge-dot"
      class:ok={!$demoMode && $extensionStatus.kind === "ok"}
      class:error={!$demoMode && $extensionStatus.kind === "error"}
      class:offline={!$demoMode && $extensionStatus.kind === "offline"}
    ></span>
    <div class="bridge-copy">
      <span class="bridge-title">Browser bridge</span>
      <span class="bridge-state">
        {$demoMode ? "Preview mode" : $extensionStatus.label}
      </span>
    </div>
    <span class="bridge-port mono" aria-hidden="true">
      {$demoMode ? "demo" : $extensionStatus.port}
    </span>
  </div>
</aside>

<style>
  .sidebar {
    display: flex;
    flex-direction: column;
    width: 100%;
    height: 100%;
    padding: 18px 12px 14px;
    border-radius: var(--radius-panel);
    overflow: hidden;
  }

  .brand {
    display: flex;
    align-items: center;
    gap: 11px;
    padding: 4px 10px 18px;
  }

  .brand-copy {
    display: flex;
    flex-direction: column;
    min-width: 0;
    line-height: 1.15;
  }

  .brand-name {
    font-family: var(--font-display);
    font-size: var(--text-xl);
    font-weight: 600;
    letter-spacing: -0.03em;
  }

  .brand-sub {
    margin-top: 3px;
    color: var(--text-tertiary);
    font-size: var(--text-xs);
    white-space: nowrap;
  }

  .nav-scroll {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    padding: 2px 0 8px;
    overscroll-behavior: contain;
  }

  .group {
    display: flex;
    flex-direction: column;
    gap: 2px;
    margin-bottom: 16px;
  }

  .group-label {
    padding: 0 12px 6px;
    color: var(--text-tertiary);
    font-size: var(--text-2xs);
    font-weight: 600;
    letter-spacing: 0.04em;
    text-transform: uppercase;
  }

  .nav-item {
    position: relative;
    isolation: isolate;
    display: flex;
    align-items: center;
    gap: 10px;
    width: 100%;
    min-height: 38px;
    padding: 0 11px;
    border: 1px solid transparent;
    border-radius: 13px;
    background: transparent;
    color: var(--text-secondary);
    font-size: var(--text-md);
    font-weight: 500;
    text-align: left;
    transition:
      background var(--duration-fast) var(--ease-out),
      border-color var(--duration-fast) var(--ease-out),
      color var(--duration-fast) var(--ease-out),
      box-shadow var(--duration-fast) var(--ease-out),
      transform var(--duration-base) var(--ease-liquid);
  }

  .nav-item::after {
    content: "";
    position: absolute;
    inset: 0;
    z-index: -1;
    border-radius: inherit;
    background: radial-gradient(
      120px circle at var(--glass-x, 50%) var(--glass-y, 50%),
      rgba(255, 255, 255, 0.22),
      transparent 70%
    );
    opacity: 0;
    pointer-events: none;
    transition: opacity var(--duration-fast) var(--ease-out);
  }

  .nav-item:hover::after {
    opacity: 1;
  }

  .nav-item:hover {
    background: var(--control-bg);
    color: var(--text-primary);
    box-shadow: inset 0 1px 0 var(--control-highlight);
  }

  .nav-item:active {
    transform: scale(0.985);
  }

  .nav-item.active {
    border-color: var(--glass-border);
    background:
      radial-gradient(130% 170% at 8% 0%, var(--accent-soft-strong), transparent 58%),
      var(--glass-sheen), var(--control-bg-hover);
    color: var(--text-primary);
    box-shadow: inset 0 1px 0 var(--control-highlight),
      0 10px 24px -16px var(--accent-glow),
      0 0 0 0.5px rgba(255, 255, 255, 0.08);
  }

  .nav-icon {
    display: grid;
    place-items: center;
    width: 20px;
    color: var(--text-tertiary);
    transition: color var(--duration-fast) var(--ease-out);
  }

  .nav-item:hover .nav-icon {
    color: var(--text-secondary);
  }

  .nav-item.active .nav-icon {
    color: var(--accent);
  }

  .label {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .count {
    color: var(--text-tertiary);
    font-size: var(--text-xs);
    font-weight: 600;
  }

  .nav-item.active .count {
    color: var(--accent);
  }

  .bridge {
    display: flex;
    align-items: center;
    gap: 9px;
    margin-top: auto;
    padding: 11px 10px;
    border: 1px solid var(--glass-border);
    border-radius: 16px;
    background: var(--glass-sheen), var(--control-bg);
    box-shadow: inset 0 1px 0 var(--control-highlight),
      0 14px 30px -22px rgba(0, 0, 0, 0.5);
  }

  .bridge-dot {
    width: 8px;
    height: 8px;
    flex: none;
    border-radius: 50%;
    background: var(--text-tertiary);
    box-shadow: 0 0 0 3px var(--control-bg);
  }

  .bridge-dot.ok {
    background: var(--success);
    box-shadow: 0 0 0 3px var(--success-soft);
  }

  .bridge-dot.offline {
    background: var(--warning);
    box-shadow: 0 0 0 3px var(--warning-soft);
  }

  .bridge-dot.error {
    background: var(--danger);
    box-shadow: 0 0 0 3px var(--danger-soft);
  }

  .bridge-copy {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-width: 0;
    line-height: 1.2;
  }

  .bridge-title {
    color: var(--text-secondary);
    font-size: var(--text-xs);
    font-weight: 600;
  }

  .bridge-state {
    margin-top: 2px;
    color: var(--text-tertiary);
    font-size: var(--text-xs);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .bridge-port {
    color: var(--text-quiet);
    font-size: var(--text-2xs);
    letter-spacing: 0.01em;
  }

  @media (max-width: 1040px) {
    .sidebar {
      align-items: center;
      padding: 16px 9px 12px;
    }

    .brand {
      justify-content: center;
      padding: 2px 0 16px;
    }

    .brand-copy,
    .group-label,
    .label,
    .count,
    .bridge-copy,
    .bridge-port {
      display: none;
    }

    .nav-scroll {
      width: 100%;
    }

    .group {
      align-items: center;
    }

    .nav-item {
      justify-content: center;
      width: 44px;
      padding: 0;
    }

    .bridge {
      width: 44px;
      justify-content: center;
      padding: 13px 0;
    }
  }
</style>
