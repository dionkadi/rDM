<script lang="ts">
  import { createEventDispatcher, onMount } from "svelte";
  import { tick } from "svelte";
  import Icon from "./Icon.svelte";
  import {
    activeFilter,
    demoMode,
    openSettings,
    searchQuery,
  } from "../stores/ui";

  export let title: string = "All downloads";
  export let subtitle: string = "";
  export let searchPlaceholder: string = "Search downloads";

  const dispatch = createEventDispatcher<{ add: void }>();
  let searchEl: HTMLInputElement | null = null;
  let isMac = false;

  onMount(() => {
    isMac = /Mac|iPhone|iPad/i.test(navigator.platform);
  });

  export async function focusSearch() {
    await tick();
    searchEl?.focus();
    searchEl?.select();
  }

  function onSearchInput() {
    // Search is a library-wide action. If the user starts typing while a
    // status/category filter is active, widen to all so results aren't
    // silently hidden behind the filter.
    if ($searchQuery.trim() && $activeFilter !== "all" && $activeFilter !== "history") {
      activeFilter.set("all");
    }
  }

  function clearSearch() {
    searchQuery.set("");
    searchEl?.focus();
  }
</script>

<header class="topbar glass-panel">
  <div class="heading">
    <div class="title-line">
      <h1>{title}</h1>
      {#if $demoMode}
        <span class="pill warning">Preview data</span>
      {/if}
    </div>
    {#if subtitle}
      <p class="subtitle">{subtitle}</p>
    {/if}
  </div>

  <div class="actions">
    <label class="search">
      <span class="search-icon"><Icon name="search" size={17} /></span>
      <span class="sr-only">{searchPlaceholder}</span>
      <input
        bind:this={searchEl}
        type="text"
        bind:value={$searchQuery}
        on:input={onSearchInput}
        on:keydown={(e) => {
          if (e.key === "Escape" && $searchQuery) {
            e.stopPropagation();
            clearSearch();
          }
        }}
        placeholder={searchPlaceholder}
        autocomplete="off"
        spellcheck="false"
        aria-keyshortcuts="/"
      />
      {#if $searchQuery}
        <button
          class="search-clear"
          type="button"
          aria-label="Clear search"
          on:click={clearSearch}
        >
          <Icon name="x" size={13} stroke={2.1} />
        </button>
      {:else}
        <kbd class="search-key">/</kbd>
      {/if}
    </label>

    <button
      class="btn btn-primary add-btn"
      type="button"
      on:click={() => dispatch("add")}
    >
      <Icon name="plus" size={16} stroke={2.2} />
      <span>Add download</span>
    </button>

    <button
      class="icon-btn settings-btn"
      type="button"
      aria-label="Open settings"
      title={isMac ? "Settings (⌘,)" : "Settings (Ctrl+,)"}
      on:click={() => openSettings("general")}
    >
      <Icon name="settings" size={18} />
    </button>
  </div>
</header>

<style>
  .topbar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 18px;
    flex: none;
    padding: 18px 22px;
    border-radius: var(--radius-panel);
  }

  .heading {
    min-width: 0;
  }

  .title-line {
    display: flex;
    align-items: center;
    gap: 10px;
    min-width: 0;
  }

  .title-line h1 {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .subtitle {
    margin-top: 4px;
    color: var(--text-secondary);
    font-size: var(--text-sm);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .actions {
    display: flex;
    align-items: center;
    gap: 9px;
    flex: none;
  }

  .search {
    display: flex;
    align-items: center;
    gap: 8px;
    width: clamp(180px, 22vw, 280px);
    height: 42px;
    padding: 0 11px 0 13px;
    border: 1px solid var(--field-border);
    border-radius: var(--radius-pill);
    background: var(--field-bg);
    color: var(--text-tertiary);
    box-shadow: var(--field-inset);
    transition:
      background var(--duration-fast) var(--ease-out),
      border-color var(--duration-fast) var(--ease-out),
      box-shadow var(--duration-fast) var(--ease-out);
  }

  .search:hover {
    border-color: var(--control-border-hover);
    background: var(--field-bg-focus);
    box-shadow: var(--field-inset);
  }

  .search:focus-within {
    border-color: var(--focus-ring);
    background: var(--field-bg-focus);
    box-shadow: var(--field-inset), 0 0 0 4px var(--focus-soft),
      0 0 24px -10px var(--accent-glow);
  }

  .search:focus-within .search-icon {
    color: var(--accent);
  }

  .search-icon {
    display: grid;
    place-items: center;
    color: var(--text-tertiary);
    transition: color var(--duration-fast) var(--ease-out);
  }

  .search input {
    flex: 1;
    min-width: 0;
    height: 100%;
    padding: 0;
    border: 0;
    background: transparent;
    color: var(--text-primary);
    font-size: var(--text-md);
    outline: none;
  }

  .search input::placeholder {
    color: var(--text-tertiary);
  }

  .search-key {
    flex: none;
    min-width: 22px;
    padding: 2px 6px;
    border: 1px solid var(--control-border);
    border-radius: 7px;
    background: var(--control-sheen), var(--control-bg);
    color: var(--text-tertiary);
    font-family: var(--font-mono);
    font-size: var(--text-2xs);
    line-height: 1.35;
    text-align: center;
    box-shadow: inset 0 1px 0 var(--control-highlight);
  }

  .search-clear {
    display: grid;
    place-items: center;
    width: 24px;
    height: 24px;
    flex: none;
    padding: 0;
    border: 0;
    border-radius: 50%;
    background: var(--control-bg);
    color: var(--text-secondary);
  }

  .search-clear:hover {
    background: var(--control-bg-hover);
    color: var(--text-primary);
  }

  .add-btn {
    height: 42px;
    padding: 0 17px;
  }

  .settings-btn {
    width: 42px;
    height: 42px;
  }

  @media (max-width: 1120px) {
    .add-btn span {
      display: none;
    }

    .add-btn {
      width: 42px;
      padding: 0;
    }

    .topbar {
      gap: 12px;
      padding: 16px 18px;
    }
  }

  @media (max-width: 820px) {
    .topbar {
      flex-wrap: wrap;
    }

    .heading {
      flex: 1 1 200px;
    }

    .actions {
      flex: 1 1 100%;
    }

    .search {
      flex: 1;
      width: auto;
    }
  }
</style>
