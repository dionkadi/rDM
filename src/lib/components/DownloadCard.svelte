<script lang="ts">
  import { createEventDispatcher, tick } from "svelte";
  import type { Download } from "../types";
  import { speedMap } from "../stores/downloads";
  import { fmtBytes, fmtDuration, fmtPercent, fmtRate, extOf } from "../utils/formatters";
  import { canPause, canResume, isActiveStatus, STATUS_LABELS, statusTone } from "../utils/status";
  import { inert } from "../utils/inert";
  import FileBadge from "./FileBadge.svelte";
  import ProgressMeter from "./ProgressMeter.svelte";
  import ActionMenu, { type MenuItem } from "./ActionMenu.svelte";
  import Icon from "./Icon.svelte";

  export let download: Download;
  export let selected: boolean = false;

  const dispatch = createEventDispatcher<{
    action: {
      type: string;
      id: string;
      limit?: number | null;
      priority?: number;
    };
    select: { id: string; shift: boolean; ctrlOrMeta: boolean };
  }>();

  const PRIORITIES = [
    { value: 0, label: "Low" },
    { value: 1, label: "Normal" },
    { value: 2, label: "High" },
  ];
  const MAX_SEGMENT_CELLS = 48;

  interface SegmentCell {
    pct: number;
    active: boolean;
  }

  let expanded = false;
  let menuOpen = false;
  let menuTrigger: HTMLButtonElement | null = null;
  let editingLimit = false;
  let limitInput = "";
  let limitEl: HTMLInputElement | null = null;

  $: speed = $speedMap[download.id] || 0;
  $: pctNum = download.totalSize ? (download.downloaded / download.totalSize) * 100 : 0;
  $: pct = fmtPercent(download.downloaded, download.totalSize);
  $: eta = computeEta(download, speed);
  $: active = isActiveStatus(download.status);
  $: tone = statusTone(download.status);
  $: label = STATUS_LABELS[download.status] ?? download.status;
  $: liveStreams = download.segmentProgress
    ? download.segmentProgress.active
    : download.chunks.length;
  $: metaLine = buildMeta(download);
  $: stats = buildStats(download, speed, pct, eta, liveStreams);
  $: segmentCells = buildSegmentCells(download);
  $: menuItems = buildMenu(download);
  $: limitLabel = formatLimit(download.speedLimit);
  $: finishedLabel = download.finishedAt ? formatDate(download.finishedAt) : "";
  $: detailsId = `download-details-${download.id}`;

  function hostOf(url: string): string {
    try {
      return new URL(url).hostname.replace(/^www\./, "");
    } catch {
      return "";
    }
  }

  function buildMeta(d: Download): string {
    const host = hostOf(d.url);
    const bits: string[] = [];
    if (host) bits.push(host);
    if (d.media === "hls") bits.push("HLS stream");
    const ext = extOf(d.filename || d.url);
    if (ext) bits.push(`.${ext}`);
    return bits.join(" · ");
  }

  function buildSizeLabel(d: Download): string {
    if (d.status === "completed") return fmtBytes(d.totalSize || d.downloaded);
    if (!d.totalSize) return `${fmtBytes(d.downloaded)} / unknown`;
    const a = fmtBytes(d.downloaded).split(" ");
    const b = fmtBytes(d.totalSize).split(" ");
    return a[1] === b[1] ? `${a[0]} / ${b.join(" ")}` : `${a.join(" ")} / ${b.join(" ")}`;
  }

  function computeEta(d: Download, s: number): string | null {
    if (!d.totalSize || s <= 0) return null;
    const remaining = d.totalSize - d.downloaded;
    if (remaining <= 0) return "done";
    return fmtDuration(Math.round(remaining / s));
  }

  function buildStats(
    d: Download,
    s: number,
    percent: string,
    timeLeft: string | null,
    connections: number,
  ): string[] {
    if (isActiveStatus(d.status)) {
      const bits: string[] = [];
      if (d.totalSize) bits.push(percent);
      bits.push(buildSizeLabel(d));
      if (s > 0) bits.push(fmtRate(s));
      if (timeLeft && timeLeft !== "done") bits.push(`ETA ${timeLeft}`);
      if (connections > 1) bits.push(`${connections} connections`);
      return bits;
    }
    if (d.status === "completed") {
      return [buildSizeLabel(d), d.finishedAt ? `Finished ${formatDate(d.finishedAt)}` : ""].filter(Boolean);
    }
    if (d.status === "paused") {
      return d.totalSize ? [percent, buildSizeLabel(d)] : [buildSizeLabel(d)];
    }
    if (d.status === "queued") return [buildSizeLabel(d), "Waiting for a slot"];
    if (d.status === "scheduled") return [buildSizeLabel(d), "Waiting for the schedule"];
    if (d.status === "connecting") return [buildSizeLabel(d), "Connecting to server"];
    return [buildSizeLabel(d)];
  }

  function formatDate(iso: string): string {
    try {
      return new Date(iso).toLocaleString(undefined, {
        month: "short",
        day: "numeric",
        hour: "2-digit",
        minute: "2-digit",
      });
    } catch {
      return "";
    }
  }

  function formatLimit(bytes: number | null): string {
    if (bytes == null || bytes <= 0) return "No limit";
    const mb = bytes / (1024 * 1024);
    return `${Number(mb.toFixed(mb < 10 ? 1 : 0))} MB/s`;
  }

  function buildSegmentCells(d: Download): SegmentCell[] {
    const sp = d.segmentProgress;
    if (!sp || sp.total <= 0) return [];
    const cells = Math.min(sp.total, MAX_SEGMENT_CELLS);
    const per = sp.total / cells;
    const activeEnd = sp.done + sp.active;
    const out: SegmentCell[] = [];
    for (let i = 0; i < cells; i++) {
      const from = Math.floor(i * per);
      const to = Math.max(from + 1, Math.floor((i + 1) * per));
      const count = to - from;
      const done = Math.min(count, Math.max(0, sp.done - from));
      out.push({
        pct: (done / count) * 100,
        active: sp.active > 0 && from >= sp.done && from < activeEnd,
      });
    }
    return out;
  }

  function buildMenu(d: Download): MenuItem[] {
    const items: MenuItem[] = [];
    if (canPause(d.status)) {
      items.push({
        label: "Pause",
        icon: "pause",
        action: () => dispatch("action", { type: "pause", id: d.id }),
      });
    }
    if (canResume(d.status)) {
      items.push({
        label: "Resume",
        icon: "play",
        action: () => dispatch("action", { type: "resume", id: d.id }),
      });
    }
    if (d.status !== "completed" && d.status !== "canceled") {
      items.push({
        label: "Cancel transfer",
        icon: "x",
        danger: true,
        action: () => dispatch("action", { type: "cancel", id: d.id }),
      });
    }
    items.push({ separator: true, label: "" });
    items.push({
      label: "Copy link",
      icon: "link",
      action: () => dispatch("action", { type: "copy-link", id: d.id }),
    });
    if (d.savePath) {
      items.push({
        label: "Copy path",
        icon: "copy",
        action: () => dispatch("action", { type: "copy-path", id: d.id }),
      });
    }
    items.push({
      label: "Auth & headers…",
      icon: "key",
      action: () => dispatch("action", { type: "auth", id: d.id }),
    });
    items.push({
      label: "Open in browser",
      icon: "external-link",
      action: () => window.open(d.url, "_blank", "noopener,noreferrer"),
    });
    if (d.savePath) {
      if (d.status === "completed") {
        items.push({
          label: "Open file",
          icon: "external-link",
          action: () => dispatch("action", { type: "open-file", id: d.id }),
        });
      }
      items.push({
        label: "Show in folder",
        icon: "folder",
        action: () => dispatch("action", { type: "open-folder", id: d.id }),
      });
    }
    items.push({ separator: true, label: "" });
    items.push({
      label: "Move to Trash",
      icon: "trash",
      action: () => dispatch("action", { type: "trash", id: d.id }),
    });
    items.push({
      label: "Remove from list (keep file)",
      icon: "x",
      danger: true,
      action: () => dispatch("action", { type: "remove", id: d.id }),
    });
    return items;
  }

  function toggleExpand() {
    expanded = !expanded;
  }

  function onCheck(e: MouseEvent) {
    dispatch("select", {
      id: download.id,
      shift: e.shiftKey,
      ctrlOrMeta: e.shiftKey ? false : true,
    });
  }

  function setPriority(priority: number) {
    dispatch("action", { type: "set-priority", id: download.id, priority });
  }

  async function openLimit() {
    editingLimit = true;
    limitInput =
      download.speedLimit != null
        ? String(Math.round((download.speedLimit / (1024 * 1024)) * 10) / 10)
        : "";
    await tick();
    limitEl?.focus();
    limitEl?.select();
  }

  function commitLimit() {
    const raw = limitInput.trim();
    let limit: number | null = null;
    if (raw !== "") {
      const mb = Number(raw);
      if (!Number.isFinite(mb) || mb < 0) {
        editingLimit = false;
        return;
      }
      limit = mb === 0 ? null : Math.round(mb * 1024 * 1024);
    }
    dispatch("action", { type: "set-limit", id: download.id, limit });
    editingLimit = false;
  }

  function cancelLimit() {
    editingLimit = false;
  }
</script>

<article
  class="card glass-card"
  class:selected
  class:expanded
  class:active={active}
  class:error={download.status === "error"}
>
  <div class="row-main">
    <button
      class="check"
      type="button"
      role="checkbox"
      aria-checked={selected}
      aria-label={`Select ${download.filename || download.url}`}
      on:click|stopPropagation={onCheck}
    >
      {#if selected}<Icon name="check" size={13} stroke={2.4} />{/if}
    </button>

    <button
      class="summary"
      type="button"
      aria-expanded={expanded}
      aria-controls={detailsId}
      aria-keyshortcuts="Alt+ArrowUp Alt+ArrowDown"
      on:click={toggleExpand}
    >
      <FileBadge filename={download.filename} url={download.url} size={44} />
      <span class="copy">
        <span class="name" title={download.filename || download.url}>
          {download.filename || download.url}
        </span>
        <span class="meta">
          <span class="status-pill tone-{tone}">
            <span class="dot" class:pulse={active}></span>
            {label}
          </span>
          {#if metaLine}
            <span class="meta-text">{metaLine}</span>
          {/if}
        </span>
      </span>
    </button>

    <div class="actions">
      {#if canPause(download.status)}
        <button
          class="icon-btn sm primary-action"
          type="button"
          aria-label="Pause download"
          title="Pause"
          on:click={() => dispatch("action", { type: "pause", id: download.id })}
        >
          <Icon name="pause" size={15} />
        </button>
      {:else if canResume(download.status)}
        <button
          class="icon-btn sm primary-action"
          type="button"
          aria-label="Resume download"
          title="Resume"
          on:click={() => dispatch("action", { type: "resume", id: download.id })}
        >
          <Icon name="play" size={15} />
        </button>
      {:else if download.status === "completed" && download.savePath}
        <button
          class="icon-btn sm primary-action"
          type="button"
          aria-label="Open file"
          title="Open file"
          on:click={() => dispatch("action", { type: "open-file", id: download.id })}
        >
          <Icon name="external-link" size={15} />
        </button>
      {/if}

      <button
        class="icon-btn sm plain"
        type="button"
        bind:this={menuTrigger}
        aria-label="More actions"
        aria-haspopup="menu"
        aria-expanded={menuOpen}
        title="More actions"
        on:click={() => (menuOpen = !menuOpen)}
      >
        <Icon name="more" size={17} />
      </button>

      <button
        class="icon-btn sm plain expand-btn"
        type="button"
        aria-label={expanded ? "Collapse details" : "Expand details"}
        aria-expanded={expanded}
        aria-controls={detailsId}
        title={expanded ? "Collapse details" : "Expand details"}
        on:click={toggleExpand}
      >
        <span class="chevron" class:open={expanded}><Icon name="chevron-down" size={16} /></span>
      </button>
    </div>
  </div>

  <div class="progress-row">
    <div class="meter-wrap">
      <ProgressMeter
        progress={pctNum}
        status={download.status}
        chunks={download.chunks}
        segmentProgress={download.segmentProgress ?? null}
        height={8}
      />
    </div>
    <div class="stats">
      {#each stats as stat, i}
        {#if i > 0}<span class="stat-sep" aria-hidden="true">·</span>{/if}
        <span class:strong={i === 0 && active}>{stat}</span>
      {/each}
    </div>
  </div>

  {#if download.error && download.status === "error"}
    <div class="error-line">
      <Icon name="alert" size={14} />
      <span title={download.error}>{download.error}</span>
    </div>
  {/if}

  <div class="details-wrap" class:open={expanded} id={detailsId} aria-hidden={!expanded}>
    <div class="details-clip">
      <div class="details" use:inert={!expanded}>
        <div class="detail-controls">
          <div class="control">
            <span class="control-label">Priority</span>
            <div class="segmented" role="group" aria-label="Download priority">
              {#each PRIORITIES as p}
                <button
                  class="seg-btn"
                  class:active={(download.priority ?? 1) === p.value}
                  type="button"
                  aria-pressed={(download.priority ?? 1) === p.value}
                  on:click={() => setPriority(p.value)}
                >
                  {p.label}
                </button>
              {/each}
            </div>
          </div>

          <div class="control">
            <span class="control-label">Speed limit</span>
            {#if editingLimit}
              <form class="limit-edit" on:submit|preventDefault={commitLimit}>
                <input
                  bind:this={limitEl}
                  class="limit-input numeric"
                  type="text"
                  inputmode="decimal"
                  bind:value={limitInput}
                  aria-label="Speed limit in MB per second"
                  placeholder="No limit"
                  on:keydown={(e) => {
                    if (e.key === "Escape") {
                      e.stopPropagation();
                      cancelLimit();
                    }
                  }}
                />
                <span class="unit">MB/s</span>
                <button class="mini-icon" type="submit" aria-label="Apply speed limit" title="Apply">
                  <Icon name="check" size={14} stroke={2.2} />
                </button>
                <button class="mini-icon" type="button" aria-label="Cancel speed limit edit" title="Cancel" on:click={cancelLimit}>
                  <Icon name="x" size={13} stroke={2.2} />
                </button>
              </form>
            {:else}
              <button
                class="limit-button"
                class:limited={download.speedLimit != null}
                type="button"
                on:click={openLimit}
                title="Set a speed limit for this download"
              >
                <Icon name="sliders" size={13} />
                {limitLabel}
              </button>
            {/if}
          </div>
        </div>

        {#if download.segmentProgress}
          {@const sp = download.segmentProgress}
          <div class="detail-section">
            <div class="section-head">
              <span>Segments</span>
              <span class="count numeric">{sp.done.toLocaleString()} / {sp.total.toLocaleString()}</span>
              {#if sp.active > 0}
                <span class="note">{sp.active} in flight</span>
              {:else if sp.done >= sp.total}
                <span class="note">all written</span>
              {/if}
            </div>
            <div class="seg-map" aria-hidden="true">
              {#each segmentCells as cell}
                <span class="seg-cell" class:active={cell.active}>
                  <i style:width={`${cell.pct}%`}></i>
                </span>
              {/each}
            </div>
            <p class="hint">Fetched concurrently, written in playlist order. Tinted cells are in flight.</p>
          </div>
        {:else}
          <div class="detail-section">
            <div class="section-head">
              <span>Connections</span>
              <span class="count numeric">{download.chunks.length}</span>
            </div>
            {#if download.chunks.length > 0}
              <div class="chunks">
                {#each download.chunks as chunk}
                  {@const isOpenEnded = !Number.isFinite(chunk.end) || chunk.end > Number.MAX_SAFE_INTEGER}
                  {@const size = isOpenEnded ? 0 : chunk.end - chunk.start + 1}
                  {@const chunkPct = isOpenEnded ? 0 : (chunk.downloaded / size) * 100}
                  <div class="chunk">
                    <div class="chunk-head">
                      <span>#{chunk.index}</span>
                      <span class="numeric">
                        {fmtBytes(chunk.downloaded)}{#if isOpenEnded}
                          <span class="open-hint">· unknown total</span>
                        {:else}
                          / {fmtBytes(size)}
                        {/if}
                      </span>
                    </div>
                    <div class="chunk-bar">
                      <div class="chunk-fill" style:width={`${chunkPct}%`}></div>
                    </div>
                  </div>
                {/each}
              </div>
            {:else}
              <p class="hint">Single-connection transfer. No range segments were allocated.</p>
            {/if}
          </div>
        {/if}

        <div class="info-grid">
          <div class="info wide">
            <span class="k">URL</span>
            <span class="v mono">{download.url}</span>
          </div>
          <div class="info">
            <span class="k">Started</span>
            <span class="v">{new Date(download.createdAt).toLocaleString()}</span>
          </div>
          {#if finishedLabel}
            <div class="info">
              <span class="k">Finished</span>
              <span class="v">{finishedLabel}</span>
            </div>
          {/if}
          {#if download.contentType}
            <div class="info">
              <span class="k">Content type</span>
              <span class="v mono">{download.contentType}</span>
            </div>
          {/if}
          {#if download.checksum}
            <div class="info">
              <span class="k">Checksum</span>
              <span class="v mono">{download.checksum.algorithm}: {download.checksum.expected}</span>
            </div>
          {/if}
          {#if download.proxy}
            <div class="info">
              <span class="k">Proxy</span>
              <span class="v mono">{download.proxy}</span>
            </div>
          {/if}
          {#if download.savePath}
            <div class="info wide">
              <span class="k">Save path</span>
              <span class="v mono">{download.savePath}</span>
            </div>
          {/if}
        </div>

        {#if download.error && download.status === "error"}
          <div class="error-strip">
            <Icon name="alert" size={15} />
            <span>{download.error}</span>
          </div>
        {/if}
      </div>
    </div>
  </div>
</article>

<ActionMenu
  items={menuItems}
  trigger={menuTrigger}
  open={menuOpen}
  align="end"
  on:close={() => (menuOpen = false)}
/>

<style>
  .card {
    padding: 14px 16px 13px;
    border-radius: var(--radius-card);
    transform: translateY(0);
    transition:
      background var(--duration-base) var(--ease-out),
      border-color var(--duration-base) var(--ease-out),
      box-shadow var(--duration-base) var(--ease-out),
      transform var(--duration-base) var(--ease-liquid);
  }

  .card:hover {
    border-color: var(--glass-border-strong);
    background: var(--glass-sheen), var(--glass-2);
    transform: translateY(-1px);
  }

  .card.selected {
    border-color: var(--selection-border);
    background: var(--glass-sheen), var(--selection-bg), var(--glass-2);
    box-shadow:
      var(--glass-inset),
      0 0 0 1px var(--selection-border),
      0 18px 44px -28px var(--accent-glow),
      var(--glass-shadow);
  }

  .card.expanded {
    border-color: var(--glass-border-strong);
    background: var(--glass-sheen), var(--glass-2);
  }

  .row-main {
    display: flex;
    align-items: center;
    gap: 10px;
    min-width: 0;
  }

  .check {
    display: grid;
    place-items: center;
    flex: none;
    width: 22px;
    height: 22px;
    padding: 0;
    border: 1px solid var(--control-border);
    border-radius: 7px;
    background: var(--control-sheen), transparent;
    color: transparent;
    box-shadow: inset 0 1px 0 var(--control-highlight);
    transition:
      background var(--duration-fast) var(--ease-out),
      border-color var(--duration-fast) var(--ease-out),
      color var(--duration-fast) var(--ease-out),
      box-shadow var(--duration-fast) var(--ease-out),
      transform var(--duration-fast) var(--ease-out);
  }

  .check:hover {
    border-color: var(--control-border-hover);
    background: var(--control-bg);
  }

  .check:active {
    transform: scale(0.88);
  }

  .check[aria-checked="true"] {
    border-color: transparent;
    background:
      linear-gradient(
        180deg,
        rgba(255, 255, 255, 0.34) 0%,
        rgba(255, 255, 255, 0) 60%
      ),
      linear-gradient(180deg, var(--accent-top), var(--accent-bottom));
    color: var(--accent-contrast);
    box-shadow: inset 0 1px 0 rgba(255, 255, 255, 0.5),
      0 4px 12px -4px var(--accent-glow);
  }

  .summary {
    display: flex;
    align-items: center;
    gap: 12px;
    flex: 1;
    min-width: 0;
    margin: -4px -6px;
    padding: 4px 6px;
    border: 0;
    border-radius: 16px;
    background: transparent;
    text-align: left;
    transition:
      background var(--duration-fast) var(--ease-out),
      box-shadow var(--duration-fast) var(--ease-out);
  }

  .summary:hover {
    background: var(--control-sheen), var(--control-bg);
    box-shadow: inset 0 1px 0 var(--control-highlight);
  }

  .summary:active {
    background: var(--control-bg-hover);
  }

  .copy {
    display: flex;
    flex-direction: column;
    gap: 4px;
    flex: 1;
    min-width: 0;
  }

  .name {
    color: var(--text-primary);
    font-size: var(--text-md);
    font-weight: 600;
    line-height: 1.35;
    letter-spacing: -0.008em;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .meta {
    display: flex;
    align-items: center;
    gap: 8px;
    min-width: 0;
    color: var(--text-tertiary);
    font-size: var(--text-xs);
    line-height: 1.25;
  }

  .meta-text {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .status-pill {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    flex: none;
    padding: 2px 8px;
    border: 1px solid transparent;
    border-radius: var(--radius-pill);
    background: var(--control-sheen), var(--control-bg);
    color: var(--text-secondary);
    font-size: var(--text-2xs);
    font-weight: 600;
    white-space: nowrap;
    box-shadow: inset 0 1px 0 rgba(255, 255, 255, 0.14);
  }

  .status-pill .dot {
    width: 5px;
    height: 5px;
    border-radius: 50%;
    background: currentColor;
  }

  .status-pill .dot.pulse {
    animation: pulse-dot 2.2s ease-in-out infinite;
  }

  .status-pill.tone-active {
    background: var(--accent-soft);
    color: var(--accent);
  }

  .status-pill.tone-success {
    background: var(--success-soft);
    color: var(--success);
  }

  .status-pill.tone-warning {
    background: var(--warning-soft);
    color: var(--warning);
  }

  .status-pill.tone-danger {
    background: var(--danger-soft);
    color: var(--danger);
  }

  .status-pill.tone-info {
    background: var(--info-soft);
    color: var(--info);
  }

  .status-pill.tone-neutral {
    color: var(--text-secondary);
  }

  .actions {
    display: flex;
    align-items: center;
    gap: 2px;
    flex: none;
  }

  .primary-action {
    border-color: var(--glass-border);
    background:
      radial-gradient(120% 130% at 30% 0%, var(--accent-soft-strong), transparent 62%),
      var(--glass-sheen), var(--control-bg);
    color: var(--accent);
    box-shadow: inset 0 1px 0 var(--control-highlight),
      0 8px 18px -12px var(--accent-glow);
  }

  .primary-action:hover:not(:disabled) {
    border-color: var(--glass-border-strong);
    background:
      radial-gradient(120% 130% at 30% 0%, var(--accent-soft-strong), transparent 62%),
      var(--glass-sheen), var(--control-bg-hover);
    color: var(--accent);
  }

  .expand-btn .chevron {
    display: grid;
    place-items: center;
    transition: transform var(--duration-base) var(--ease-spring);
  }

  .expand-btn .chevron.open {
    transform: rotate(180deg);
  }

  .progress-row {
    display: flex;
    align-items: center;
    gap: 12px;
    flex-wrap: wrap;
    margin-top: 9px;
    padding-left: 32px;
  }

  .meter-wrap {
    flex: 1 1 180px;
    min-width: 110px;
  }

  .stats {
    display: flex;
    align-items: center;
    gap: 6px;
    flex-wrap: wrap;
    justify-content: flex-end;
    color: var(--text-tertiary);
    font-size: var(--text-xs);
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
  }

  .stats .strong {
    color: var(--text-primary);
    font-weight: 600;
  }

  .stat-sep {
    color: var(--text-quiet);
  }

  .error-line {
    display: flex;
    align-items: flex-start;
    gap: 7px;
    margin: 9px 0 0 32px;
    color: var(--danger);
    font-size: var(--text-sm);
    line-height: 1.4;
  }

  .error-line span {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .details-wrap {
    display: grid;
    grid-template-rows: 0fr;
    opacity: 0;
    transition:
      grid-template-rows var(--duration-slow) var(--ease-spring),
      opacity var(--duration-base) var(--ease-out);
  }

  .details-wrap.open {
    grid-template-rows: 1fr;
    opacity: 1;
  }

  .details-clip {
    overflow: hidden;
  }

  .details {
    margin-top: 13px;
    padding-top: 13px;
    border-top: 1px solid var(--divider);
  }

  .detail-controls {
    display: flex;
    align-items: flex-end;
    gap: 20px;
    flex-wrap: wrap;
  }

  .control {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .control-label {
    color: var(--text-tertiary);
    font-size: var(--text-xs);
    font-weight: 600;
  }

  .segmented {
    display: inline-flex;
    align-items: center;
    gap: 2px;
    padding: 3px;
    border: 1px solid var(--control-border);
    border-radius: var(--radius-pill);
    background: var(--control-bg);
  }

  .seg-btn {
    height: 26px;
    padding: 0 11px;
    border: 0;
    border-radius: var(--radius-pill);
    background: transparent;
    color: var(--text-secondary);
    font-size: var(--text-xs);
    font-weight: 600;
    transition:
      background var(--duration-fast) var(--ease-out),
      color var(--duration-fast) var(--ease-out);
  }

  .seg-btn:hover {
    color: var(--text-primary);
  }

  .seg-btn.active {
    background: var(--accent-soft-strong);
    color: var(--accent);
  }

  .limit-button {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    height: 34px;
    padding: 0 12px;
    border: 1px solid var(--control-border);
    border-radius: var(--radius-pill);
    background: var(--control-bg);
    color: var(--text-secondary);
    font-size: var(--text-xs);
    font-weight: 600;
    transition:
      background var(--duration-fast) var(--ease-out),
      border-color var(--duration-fast) var(--ease-out),
      color var(--duration-fast) var(--ease-out);
  }

  .limit-button:hover {
    border-color: var(--control-border-hover);
    background: var(--control-bg-hover);
    color: var(--text-primary);
  }

  .limit-button.limited {
    background: var(--warning-soft);
    color: var(--warning);
    border-color: transparent;
  }

  .limit-edit {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    height: 34px;
    padding: 0 5px 0 11px;
    border: 1px solid var(--focus-ring);
    border-radius: var(--radius-pill);
    background: var(--field-bg-focus);
    box-shadow: 0 0 0 4px var(--focus-soft);
  }

  .limit-input {
    width: 60px;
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

  .unit {
    color: var(--text-tertiary);
    font-size: var(--text-2xs);
  }

  .mini-icon {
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

  .mini-icon:hover {
    background: var(--control-bg-hover);
    color: var(--text-primary);
  }

  .detail-section {
    margin-top: 16px;
  }

  .section-head {
    display: flex;
    align-items: center;
    gap: 8px;
    color: var(--text-secondary);
    font-size: var(--text-xs);
    font-weight: 600;
  }

  .section-head .count {
    color: var(--text-primary);
    font-size: var(--text-2xs);
    font-weight: 500;
  }

  .section-head .note {
    color: var(--accent);
    font-size: var(--text-2xs);
    font-weight: 500;
  }

  .seg-map {
    display: flex;
    gap: 3px;
    height: 12px;
    margin-top: 9px;
  }

  .seg-cell {
    flex: 1 1 0;
    min-width: 0;
    border-radius: 4px;
    background: var(--track);
    overflow: hidden;
  }

  .seg-cell i {
    display: block;
    height: 100%;
    border-radius: inherit;
    background: linear-gradient(90deg, var(--accent-strong), var(--accent));
    transition: width var(--duration-base) var(--ease-out);
  }

  .seg-cell.active {
    background: var(--accent-soft);
  }

  .chunks {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(175px, 1fr));
    gap: 8px;
    margin-top: 9px;
  }

  .chunk {
    padding: 8px 10px;
    border: 1px solid var(--divider);
    border-radius: 13px;
    background: var(--control-bg);
  }

  .chunk-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    color: var(--text-tertiary);
    font-size: var(--text-2xs);
    margin-bottom: 6px;
    white-space: nowrap;
  }

  .open-hint {
    color: var(--text-quiet);
    font-style: italic;
  }

  .chunk-bar {
    height: 4px;
    border-radius: var(--radius-pill);
    background: var(--track);
    overflow: hidden;
  }

  .chunk-fill {
    height: 100%;
    border-radius: inherit;
    background: var(--accent);
    transition: width var(--duration-base) var(--ease-out);
  }

  .info-grid {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(210px, 1fr));
    gap: 10px 18px;
    margin-top: 16px;
  }

  .info {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }

  .info.wide {
    grid-column: 1 / -1;
  }

  .info .k {
    color: var(--text-tertiary);
    font-size: var(--text-2xs);
    font-weight: 600;
  }

  .info .v {
    color: var(--text-secondary);
    font-size: var(--text-sm);
    overflow-wrap: anywhere;
  }

  .info .v.mono {
    font-size: var(--text-xs);
    line-height: 1.45;
  }

  .error-strip {
    display: flex;
    align-items: flex-start;
    gap: 8px;
    margin-top: 14px;
    padding: 10px 12px;
    border-radius: 14px;
    background: var(--danger-soft);
    color: var(--danger);
    font-size: var(--text-sm);
    line-height: 1.45;
  }

  .hint {
    margin-top: 7px;
  }

  @keyframes pulse-dot {
    0%,
    100% {
      opacity: 1;
    }
    50% {
      opacity: 0.35;
    }
  }

  @media (max-width: 760px) {
    .card {
      padding: 13px 14px 12px;
    }

    .progress-row,
    .error-line {
      padding-left: 0;
      margin-left: 0;
    }

    .stats {
      justify-content: flex-start;
    }
  }

  @media (max-width: 560px) {
    .actions {
      gap: 0;
    }

    .actions .icon-btn {
      width: 30px;
      height: 30px;
    }

    .meta-text {
      display: none;
    }
  }
</style>
