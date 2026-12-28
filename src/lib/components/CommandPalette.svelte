<script lang="ts">
  import { createEventDispatcher, tick } from "svelte";
  import { fade } from "svelte/transition";
  import { showCommandPalette } from "../stores/ui";
  import { downloads } from "../stores/downloads";
  import { fuzzySearch } from "../utils/fuzzySearch";
  import { fmtBytes } from "../utils/formatters";
  import { focusTrap } from "../utils/focusTrap";
  import { materialize } from "../utils/transitions";
  import { STATUS_LABELS, statusTone } from "../utils/status";
  import Icon from "./Icon.svelte";
  import FileBadge from "./FileBadge.svelte";

  const dispatch = createEventDispatcher<{
    action: { type: string; mode?: string };
    "select-download": { id: string };
  }>();

  interface Command {
    id: string;
    title: string;
    hint?: string;
    category: string;
    icon: string;
    run: () => void;
    closeAfter: boolean;
  }

  let query = "";
  let selectedIndex = 0;
  let mode: "command" | "download" = "command";
  let inputEl: HTMLInputElement | null = null;
  let wasOpen = false;

  function command(id: string, title: string, category: string, icon: string, type: string, extra: Record<string, string> = {}): Command {
    return {
      id,
      title,
      category,
      icon,
      closeAfter: true,
      run: () => dispatch("action", { type, ...extra }),
    };
  }

  function getCommands(): Command[] {
    const list: Command[] = [
      command("add", "Add download", "Actions", "plus", "add"),
      {
        id: "search-downloads",
        title: "Search downloads…",
        category: "Navigation",
        icon: "search",
        closeAfter: false,
        run: () => setMode("download"),
      },
      command("pause-all", "Pause all", "Actions", "pause", "pause-all"),
      command("resume-all", "Resume all", "Actions", "play", "resume-all"),
      command("clear-completed", "Remove all completed", "Cleanup", "broom", "clear-completed"),
      command("settings", "Open settings", "Navigation", "settings", "settings"),
      command("proxy-none", "Proxy: disable", "Network", "globe", "set-proxy", { mode: "none" }),
      command("proxy-system", "Proxy: use system", "Network", "bridge", "set-proxy", { mode: "system" }),
      command("proxy-manual", "Proxy: manual…", "Network", "sliders", "set-proxy", { mode: "manual" }),
    ];
    return list;
  }

  $: commands = getCommands();
  $: commandResults = fuzzySearch(
    commands.map((c) => ({ ...c, searchText: `${c.title} ${c.category}` })),
    query,
    ["searchText"],
    12,
  );
  $: downloadResults =
    mode === "download" ? fuzzySearch($downloads, query, ["filename", "url"], 8) : [];
  $: resultLength = mode === "command" ? commandResults.length : downloadResults.length;
  $: activeResultId =
    resultLength > 0 && selectedIndex >= 0 && selectedIndex < resultLength
      ? `palette-result-${mode}-${selectedIndex}`
      : undefined;

  $: if (selectedIndex >= resultLength) {
    selectedIndex = Math.max(0, resultLength - 1);
  }

  $: if ($showCommandPalette && !wasOpen) {
    wasOpen = true;
    query = "";
    selectedIndex = 0;
    mode = "command";
    tick().then(() => inputEl?.focus());
  } else if (!$showCommandPalette && wasOpen) {
    wasOpen = false;
  }

  function close() {
    showCommandPalette.set(false);
    query = "";
    selectedIndex = 0;
    mode = "command";
  }

  function setMode(next: "command" | "download") {
    mode = next;
    query = "";
    selectedIndex = 0;
    tick().then(() => inputEl?.focus());
  }

  function activate() {
    if (mode === "command") {
      const result = commandResults[selectedIndex];
      if (!result) return;
      result.item.run();
      if (result.item.closeAfter) close();
      else query = "";
    } else {
      const result = downloadResults[selectedIndex];
      if (!result) return;
      dispatch("select-download", { id: result.item.id });
      close();
    }
  }

  function handleKeydown(e: KeyboardEvent) {
    if (e.key === "Escape") {
      e.preventDefault();
      e.stopPropagation();
      if (mode === "download") {
        setMode("command");
      } else {
        close();
      }
    } else if (e.key === "ArrowDown") {
      e.preventDefault();
      if (resultLength > 0) selectedIndex = Math.min(selectedIndex + 1, resultLength - 1);
    } else if (e.key === "ArrowUp") {
      e.preventDefault();
      selectedIndex = Math.max(selectedIndex - 1, 0);
    } else if (e.key === "Enter") {
      e.preventDefault();
      activate();
    }
  }
</script>

{#if $showCommandPalette}
  <div class="scrim" transition:fade={{ duration: 150 }} role="presentation" on:click={close}></div>
  <div
    class="palette glass-strong"
    role="dialog"
    aria-modal="true"
    aria-label="Command palette"
    use:focusTrap
    transition:materialize={{ y: -12, duration: 280 }}
  >
    <div class="search-row">
      <span class="search-icon"><Icon name="search" size={20} /></span>
      <input
        bind:this={inputEl}
        data-autofocus
        type="text"
        bind:value={query}
        on:keydown={handleKeydown}
        on:input={() => (selectedIndex = 0)}
        placeholder={mode === "command" ? "Type a command or search…" : "Search downloads…"}
        aria-label={mode === "command" ? "Type a command" : "Search downloads"}
        role="combobox"
        aria-autocomplete="list"
        aria-expanded="true"
        aria-haspopup="listbox"
        aria-controls="palette-results"
        aria-activedescendant={activeResultId}
        autocomplete="off"
        spellcheck="false"
      />
      <kbd class="esc">esc</kbd>
    </div>

    <div class="mode-row">
      <div class="modes" role="group" aria-label="Palette mode">
        <button
          class="mode-btn"
          class:active={mode === "command"}
          type="button"
          aria-pressed={mode === "command"}
          on:click={() => setMode("command")}
        >
          Commands
        </button>
        <button
          class="mode-btn"
          class:active={mode === "download"}
          type="button"
          aria-pressed={mode === "download"}
          on:click={() => setMode("download")}
        >
          Downloads
        </button>
      </div>
      <span class="mode-hint">
        {#if query}
          {resultLength} result{resultLength === 1 ? "" : "s"}
        {:else}
          {mode === "command" ? "Jump to an action" : "Find a download in your library"}
        {/if}
      </span>
    </div>

    <div
      class="results"
      id="palette-results"
      role="listbox"
      aria-label={mode === "command" ? "Commands" : "Downloads"}
    >
      {#if mode === "command"}
        {#each commandResults as result, i (result.item.id)}
          <button
            class="result"
            class:selected={i === selectedIndex}
            id={`palette-result-command-${i}`}
            type="button"
            role="option"
            aria-selected={i === selectedIndex}
            tabindex="-1"
            on:click={() => {
              result.item.run();
              if (result.item.closeAfter) close();
              else query = "";
            }}
            on:mouseenter={() => (selectedIndex = i)}
          >
            <span class="result-icon"><Icon name={result.item.icon} size={17} /></span>
            <span class="result-copy">
              <span class="result-title">{result.item.title}</span>
              <span class="result-meta">{result.item.category}</span>
            </span>
          </button>
        {/each}
        {#if commandResults.length === 0}
          <div class="empty">No commands match “{query}”.</div>
        {/if}
      {:else}
        {#each downloadResults as result, i (result.item.id)}
          <button
            class="result download-result"
            class:selected={i === selectedIndex}
            id={`palette-result-download-${i}`}
            type="button"
            role="option"
            aria-selected={i === selectedIndex}
            tabindex="-1"
            on:click={() => {
              dispatch("select-download", { id: result.item.id });
              close();
            }}
            on:mouseenter={() => (selectedIndex = i)}
          >
            <FileBadge filename={result.item.filename} url={result.item.url} size={34} />
            <span class="result-copy">
              <span class="result-title">{result.item.filename || result.item.url}</span>
              <span class="result-meta">{result.item.url}</span>
            </span>
            <span class="download-meta">
              <span class="status-pill tone-{statusTone(result.item.status)}">
                <span class="dot"></span>
                {STATUS_LABELS[result.item.status] ?? result.item.status}
              </span>
              <span class="size numeric">{fmtBytes(result.item.totalSize)}</span>
            </span>
          </button>
        {/each}
        {#if downloadResults.length === 0}
          <div class="empty">No downloads match “{query}”.</div>
        {/if}
      {/if}
    </div>

    <div class="footer">
      <span><kbd>↑</kbd><kbd>↓</kbd> navigate</span>
      <span><kbd>↵</kbd> select</span>
      <span><kbd>tab</kbd> move focus</span>
      <span><kbd>esc</kbd> close</span>
    </div>
  </div>
{/if}

<style>
  .palette {
    position: fixed;
    top: 13%;
    left: 50%;
    z-index: calc(var(--z-modal) + 1);
    width: min(660px, calc(100vw - 32px));
    max-height: min(72vh, 640px);
    display: flex;
    flex-direction: column;
    border-radius: 26px;
    overflow: hidden;
    transform-origin: top center;
    translate: -50% 0;
  }

  .search-row {
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 17px 18px 15px;
    border-bottom: 1px solid var(--divider);
  }

  .search-icon {
    display: grid;
    place-items: center;
    color: var(--text-tertiary);
  }

  .search-row input {
    flex: 1;
    min-width: 0;
    height: 30px;
    padding: 0;
    border: 0;
    background: transparent;
    color: var(--text-primary);
    font-family: var(--font-display);
    font-size: var(--text-xl);
    font-weight: 500;
    letter-spacing: -0.015em;
    outline: none;
  }

  .search-row input::placeholder {
    color: var(--text-tertiary);
    font-weight: 400;
  }

  .esc {
    flex: none;
    padding: 3px 7px;
    border: 1px solid var(--control-border);
    border-radius: 8px;
    background: var(--control-bg);
    color: var(--text-tertiary);
    font-size: var(--text-2xs);
  }

  .mode-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    padding: 10px 18px 8px;
  }

  .modes {
    display: inline-flex;
    align-items: center;
    gap: 2px;
    padding: 3px;
    border: 1px solid var(--control-border);
    border-radius: var(--radius-pill);
    background: var(--control-bg);
  }

  .mode-btn {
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

  .mode-btn:hover {
    color: var(--text-primary);
  }

  .mode-btn.active {
    background:
      radial-gradient(120% 150% at 30% 0%, var(--accent-soft-strong), transparent 70%),
      var(--glass-sheen), var(--control-bg);
    color: var(--accent);
    box-shadow: inset 0 1px 0 var(--control-highlight);
  }

  .mode-hint {
    color: var(--text-tertiary);
    font-size: var(--text-xs);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .results {
    flex: 1;
    min-height: 0;
    max-height: 50vh;
    overflow-y: auto;
    overscroll-behavior: contain;
    padding: 4px 8px 8px;
  }

  .result {
    position: relative;
    isolation: isolate;
    display: flex;
    align-items: center;
    gap: 11px;
    width: 100%;
    min-height: 54px;
    padding: 8px 10px;
    border: 1px solid transparent;
    border-radius: 15px;
    background: transparent;
    color: var(--text-primary);
    text-align: left;
    transition:
      background var(--duration-fast) var(--ease-out),
      border-color var(--duration-fast) var(--ease-out),
      box-shadow var(--duration-fast) var(--ease-out);
  }

  .result:hover,
  .result.selected {
    background: var(--control-sheen), var(--control-bg-hover);
  }

  .result.selected {
    border-color: var(--glass-border);
    background:
      radial-gradient(130% 160% at 8% 0%, var(--accent-soft-strong), transparent 60%),
      var(--glass-sheen), var(--control-bg-hover);
    box-shadow: inset 0 1px 0 var(--control-highlight),
      0 10px 24px -18px var(--accent-glow);
  }

  .result-icon {
    display: grid;
    place-items: center;
    flex: none;
    width: 34px;
    height: 34px;
    border-radius: 11px;
    background: var(--glass-sheen), var(--control-bg);
    color: var(--text-secondary);
    box-shadow: inset 0 1px 0 var(--control-highlight);
  }

  .result-copy {
    display: flex;
    flex-direction: column;
    gap: 2px;
    flex: 1;
    min-width: 0;
  }

  .result-title {
    color: var(--text-primary);
    font-size: var(--text-md);
    font-weight: 500;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .result-meta {
    color: var(--text-tertiary);
    font-size: var(--text-xs);
    line-height: 1.35;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .download-meta {
    display: flex;
    align-items: center;
    gap: 8px;
    flex: none;
  }

  .status-pill {
    display: inline-flex;
    align-items: center;
    gap: 5px;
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

  .size {
    color: var(--text-tertiary);
    font-size: var(--text-xs);
    white-space: nowrap;
  }

  .empty {
    padding: 34px 16px;
    color: var(--text-tertiary);
    font-size: var(--text-sm);
    text-align: center;
  }

  .footer {
    display: flex;
    align-items: center;
    gap: 15px;
    flex-wrap: wrap;
    padding: 10px 18px;
    border-top: 1px solid var(--divider);
    color: var(--text-tertiary);
    font-size: var(--text-xs);
  }

  .footer kbd {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    min-width: 20px;
    height: 20px;
    margin-right: 3px;
    padding: 0 5px;
    border: 1px solid var(--control-border);
    border-radius: 6px;
    background: var(--control-bg);
    color: var(--text-secondary);
    font-family: var(--font-ui);
    font-size: var(--text-2xs);
  }

  @media (max-width: 620px) {
    .palette {
      top: 8%;
    }

    .mode-hint {
      display: none;
    }

    .download-meta .status-pill {
      display: none;
    }

    .footer {
      gap: 10px;
    }
  }
</style>
