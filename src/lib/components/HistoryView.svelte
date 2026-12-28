<script lang="ts">
  import { createEventDispatcher } from "svelte";
  import type { HistoryEntry } from "../types";
  import EmptyState from "./EmptyState.svelte";
  import FileBadge from "./FileBadge.svelte";
  import Icon from "./Icon.svelte";
  import { fmtBytes } from "../utils/formatters";

  export let entries: HistoryEntry[] = [];
  export let total: number = 0;
  export let loading: boolean = false;
  export let error: string | null = null;
  export let query: string = "";

  const dispatch = createEventDispatcher<{
    redownload: { entry: HistoryEntry };
    refresh: void;
    clearsearch: void;
  }>();

  function formatFinished(iso: string | null): string {
    if (!iso) return "Unknown time";
    const date = new Date(iso);
    if (Number.isNaN(date.getTime())) return iso;
    return date.toLocaleString(undefined, {
      year: "numeric",
      month: "short",
      day: "numeric",
      hour: "2-digit",
      minute: "2-digit",
    });
  }

  function hostOf(url: string): string {
    try {
      const parsed = new URL(url);
      return parsed.protocol === "file:" ? "Imported local file" : parsed.hostname.replace(/^www\./, "");
    } catch {
      return "";
    }
  }
</script>

<section class="history" aria-labelledby="history-title">
  <header class="history-head">
    <div class="history-title">
      <h2 id="history-title">Download history</h2>
      <span class="history-count numeric">
        {query && entries.length !== total ? `${entries.length} / ${total}` : total}
      </span>
    </div>
    <button
      class="btn btn-ghost btn-sm"
      type="button"
      disabled={loading}
      on:click={() => dispatch("refresh")}
    >
      <Icon name="refresh" size={14} />
      <span>{loading ? "Refreshing…" : "Refresh"}</span>
    </button>
  </header>

  {#if error}
    <div class="history-error glass-card" role="alert">
      <Icon name="alert" size={16} />
      <span class="history-error-copy">Couldn't load history: {error}</span>
      <button class="btn btn-ghost btn-sm" type="button" on:click={() => dispatch("refresh")}>
        Retry
      </button>
    </div>
  {:else if loading && entries.length === 0}
    <div class="history-loading glass-card" role="status" aria-live="polite">
      <Icon name="clock" size={18} />
      <span>Loading history…</span>
    </div>
  {:else if entries.length === 0}
    <EmptyState
      icon="clock"
      title={query ? "No history matches" : "No history yet"}
      message={query
        ? `No completed downloads match “${query}”.`
        : "Completed downloads are recorded here, even after you remove them from the queue."}
      primaryLabel={query ? "Clear search" : ""}
      primaryIcon="x"
      onPrimary={query ? () => dispatch("clearsearch") : null}
    />
  {:else}
    <ol class="history-list" aria-label="Completed downloads">
      {#each entries as entry (entry.id)}
        <li class="history-row glass-card">
          <FileBadge filename={entry.filename} url={entry.url} size={36} />
          <div class="history-copy">
            <span class="history-name" title={entry.filename}>{entry.filename}</span>
            <span class="history-meta">
              {#if hostOf(entry.url)}<span class="history-host">{hostOf(entry.url)}</span>{/if}
              <span aria-hidden="true">·</span>
              <span>{formatFinished(entry.finishedAt)}</span>
              {#if entry.size != null}
                <span aria-hidden="true">·</span>
                <span class="numeric">{fmtBytes(entry.size)}</span>
              {/if}
              {#if entry.category}
                <span class="pill">{entry.category}</span>
              {/if}
              {#if entry.checksumOk === false}
                <span class="pill warning">checksum failed</span>
              {:else if entry.checksumOk === true}
                <span class="pill">checksum ok</span>
              {/if}
            </span>
          </div>
          <button
            class="btn btn-ghost btn-sm again"
            type="button"
            aria-label={`Download ${entry.filename} again`}
            title="Download again"
            on:click={() => dispatch("redownload", { entry })}
          >
            <Icon name="refresh" size={14} />
            <span>Again</span>
          </button>
        </li>
      {/each}
    </ol>
  {/if}
</section>

<style>
  .history {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  .history-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    padding: 2px 2px 2px 4px;
  }

  .history-title {
    display: flex;
    align-items: baseline;
    gap: 8px;
  }

  .history-title h2 {
    font-size: var(--text-xl);
    letter-spacing: -0.02em;
  }

  .history-count {
    color: var(--text-tertiary);
    font-size: var(--text-xs);
    font-weight: 600;
  }

  .history-list {
    display: flex;
    flex-direction: column;
    gap: 8px;
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .history-row {
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 12px 14px;
    border-radius: var(--radius-card);
    transition:
      background var(--duration-base) var(--ease-out),
      border-color var(--duration-base) var(--ease-out),
      box-shadow var(--duration-base) var(--ease-out),
      transform var(--duration-base) var(--ease-liquid);
  }

  .history-row:hover {
    border-color: var(--glass-border-strong);
    background: var(--glass-sheen), var(--glass-2);
    transform: translateY(-1px);
  }

  .history-copy {
    display: flex;
    flex-direction: column;
    gap: 3px;
    flex: 1;
    min-width: 0;
  }

  .history-name {
    overflow: hidden;
    color: var(--text-primary);
    font-size: var(--text-md);
    font-weight: 600;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .history-meta {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 5px;
    color: var(--text-tertiary);
    font-size: var(--text-xs);
  }

  .history-host {
    color: var(--text-secondary);
  }

  .again {
    flex: none;
  }

  .history-error,
  .history-loading {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 14px 16px;
    border-radius: var(--radius-card);
    color: var(--text-secondary);
    font-size: var(--text-sm);
  }

  .history-error-copy {
    flex: 1;
    min-width: 0;
  }
</style>
