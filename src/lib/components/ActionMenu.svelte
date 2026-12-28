<script context="module" lang="ts">
  export interface MenuItem {
    label: string;
    icon?: string;
    shortcut?: string;
    danger?: boolean;
    disabled?: boolean;
    separator?: boolean;
    action?: () => void;
  }
  let menuSequence = 0;
</script>

<script lang="ts">
  import { createEventDispatcher, tick } from "svelte";
  import { portal } from "../utils/portal";
  import { popover } from "../utils/popover";
  import { materialize } from "../utils/transitions";
  import Icon from "./Icon.svelte";

  export let items: MenuItem[] = [];
  export let trigger: HTMLElement | null = null;
  export let open: boolean = false;
  export let align: "start" | "end" = "end";

  const dispatch = createEventDispatcher<{ close: void }>();
  const uid = ++menuSequence;
  let menuEl: HTMLDivElement | null = null;
  let wasOpen = false;

  function close(refocus = true) {
    dispatch("close");
    if (refocus) trigger?.focus();
  }

  function focusableItems(): HTMLButtonElement[] {
    return menuEl
      ? Array.from(
          menuEl.querySelectorAll<HTMLButtonElement>(
            'button[role="menuitem"]:not([disabled])',
          ),
        )
      : [];
  }

  function focusFirst() {
    const first = focusableItems()[0];
    (first ?? menuEl)?.focus();
  }

  function moveFocus(direction: 1 | -1) {
    const all = focusableItems();
    if (all.length === 0) return;
    const current = all.indexOf(document.activeElement as HTMLButtonElement);
    const next =
      current < 0
        ? direction > 0
          ? 0
          : all.length - 1
        : (current + direction + all.length) % all.length;
    all[next]?.focus();
  }

  function run(item: MenuItem) {
    if (item.disabled || item.separator) return;
    item.action?.();
    close(true);
  }

  function onWindowKeydown(e: KeyboardEvent) {
    if (!open) return;
    if (e.key === "Escape") {
      e.preventDefault();
      e.stopPropagation();
      close(true);
      return;
    }
    if (e.key === "Tab") {
      close(true);
      return;
    }
    if (e.key === "ArrowDown") {
      e.preventDefault();
      moveFocus(1);
    } else if (e.key === "ArrowUp") {
      e.preventDefault();
      moveFocus(-1);
    } else if (e.key === "Home") {
      e.preventDefault();
      focusableItems()[0]?.focus();
    } else if (e.key === "End") {
      e.preventDefault();
      const all = focusableItems();
      all[all.length - 1]?.focus();
    }
  }

  $: if (open && !wasOpen) {
    wasOpen = true;
    tick().then(focusFirst);
  } else if (!open && wasOpen) {
    wasOpen = false;
  }
</script>

<svelte:window on:keydown={onWindowKeydown} />

{#if open}
  <div
    class="menu glass-popover"
    bind:this={menuEl}
    id={`action-menu-${uid}`}
    role="menu"
    tabindex="-1"
    use:portal
    use:popover={{ trigger, align, maxHeight: 430, onDismiss: () => close(false) }}
    transition:materialize={{ y: -4, duration: 160, blur: 0, scale: 1 }}
  >
    {#each items as item, i (i)}
      {#if item.separator}
        <div class="separator" role="separator"></div>
      {:else}
        <button
          class="item"
          class:danger={item.danger}
          type="button"
          role="menuitem"
          disabled={item.disabled}
          on:click={() => run(item)}
        >
          {#if item.icon}
            <Icon name={item.icon} size={16} />
          {/if}
          <span class="label">{item.label}</span>
          {#if item.shortcut}
            <span class="shortcut">{item.shortcut}</span>
          {/if}
        </button>
      {/if}
    {/each}
  </div>
{/if}

<style>
  .menu {
    min-width: 224px;
    padding: 6px;
    border-radius: 18px;
    display: flex;
    flex-direction: column;
    gap: 1px;
    outline: none;
    transform-origin: top right;
  }

  .item {
    position: relative;
    isolation: isolate;
    display: flex;
    align-items: center;
    gap: 10px;
    width: 100%;
    min-height: 36px;
    padding: 0 10px;
    border: 0;
    border-radius: 11px;
    background: transparent;
    color: var(--text-primary);
    font-size: var(--text-md);
    font-weight: 500;
    text-align: left;
    transition:
      background var(--duration-fast) var(--ease-out),
      color var(--duration-fast) var(--ease-out),
      box-shadow var(--duration-fast) var(--ease-out);
  }

  .item :global(.icon) {
    color: var(--text-secondary);
  }

  .item:hover,
  .item:focus-visible {
    background: var(--control-sheen), var(--control-bg-hover);
    outline: none;
    box-shadow: inset 0 1px 0 var(--control-highlight);
  }

  .item:focus-visible {
    box-shadow: inset 0 1px 0 var(--control-highlight),
      inset 0 0 0 1px var(--glass-border-strong);
  }

  .item.danger {
    color: var(--danger);
  }

  .item.danger :global(.icon) {
    color: var(--danger);
  }

  .item.danger:hover,
  .item.danger:focus-visible {
    background: var(--danger-soft);
  }

  .item:disabled {
    opacity: 0.38;
  }

  .label {
    flex: 1;
    min-width: 0;
  }

  .shortcut {
    color: var(--text-tertiary);
    font-size: var(--text-xs);
    font-variant-numeric: tabular-nums;
  }

  .separator {
    height: 1px;
    margin: 4px 8px;
    background: var(--divider);
  }
</style>
