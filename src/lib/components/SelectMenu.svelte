<script context="module" lang="ts">
  export interface SelectOption {
    value: string;
    label: string;
    hint?: string;
    disabled?: boolean;
  }
  let selectSequence = 0;
</script>

<script lang="ts">
  import { createEventDispatcher, tick } from "svelte";
  import { portal } from "../utils/portal";
  import { popover } from "../utils/popover";
  import Icon from "./Icon.svelte";

  export let value: string = "";
  export let options: SelectOption[] = [];
  export let ariaLabel: string = "Choose an option";
  export let placeholder: string = "Select…";
  export let align: "start" | "end" = "start";
  export let size: "md" | "sm" = "md";
  export let disabled: boolean = false;

  const dispatch = createEventDispatcher<{ change: string }>();
  const uid = ++selectSequence;
  let triggerEl: HTMLButtonElement | null = null;
  let open = false;
  let activeIndex = 0;

  $: selected = options.find((o) => o.value === value) ?? null;
  $: activeOption =
    open && activeIndex >= 0 && activeIndex < options.length
      ? options[activeIndex]
      : null;
  $: activeId = activeOption ? `${uid}-option-${activeIndex}` : undefined;

  function setActiveFromSelected() {
    const index = options.findIndex((o) => o.value === value && !o.disabled);
    activeIndex = index >= 0 ? index : nextEnabled(0, 1, -1);
  }

  function nextEnabled(from: number, dir: 1 | -1, skip = from): number {
    const n = options.length;
    if (n === 0) return 0;
    let i = from;
    for (let step = 0; step < n; step++) {
      if (!options[i].disabled && i !== skip) return i;
      i = (i + dir + n) % n;
    }
    return Math.max(0, Math.min(n - 1, from));
  }

  function openMenu(initial?: "first" | "last" | "selected") {
    if (disabled || open) return;
    if (initial === "first") activeIndex = nextEnabled(0, 1, -1);
    else if (initial === "last") activeIndex = nextEnabled(options.length - 1, -1, -1);
    else setActiveFromSelected();
    open = true;
    tick().then(() => {
      document
        .getElementById(`${uid}-option-${activeIndex}`)
        ?.scrollIntoView({ block: "nearest" });
    });
  }

  function close(refocus = false) {
    if (!open) return;
    open = false;
    if (refocus) triggerEl?.focus();
  }

  function choose(opt: SelectOption) {
    if (opt.disabled) return;
    if (opt.value !== value) dispatch("change", opt.value);
    close(true);
  }

  function moveActive(dir: 1 | -1) {
    if (options.length === 0) return;
    const next = nextEnabled(activeIndex, dir, -1);
    activeIndex = next;
    tick().then(() => {
      document
        .getElementById(`${uid}-option-${activeIndex}`)
        ?.scrollIntoView({ block: "nearest" });
    });
  }

  function onTriggerKeydown(e: KeyboardEvent) {
    if (disabled) return;
    if (!open) {
      if (e.key === "ArrowDown") {
        e.preventDefault();
        openMenu("selected");
      } else if (e.key === "ArrowUp") {
        e.preventDefault();
        openMenu("last");
      }
      return;
    }

    if (e.key === "ArrowDown") {
      e.preventDefault();
      moveActive(1);
    } else if (e.key === "ArrowUp") {
      e.preventDefault();
      moveActive(-1);
    } else if (e.key === "Home") {
      e.preventDefault();
      activeIndex = nextEnabled(0, 1, -1);
    } else if (e.key === "End") {
      e.preventDefault();
      activeIndex = nextEnabled(options.length - 1, -1, -1);
    } else if (e.key === "Enter" || e.key === " ") {
      e.preventDefault();
      if (activeOption) choose(activeOption);
    } else if (e.key === "Tab") {
      close(false);
    }
  }
</script>

<button
  class="select-trigger"
  class:sm={size === "sm"}
  type="button"
  role="combobox"
  bind:this={triggerEl}
  aria-haspopup="listbox"
  aria-expanded={open}
  aria-controls={open ? `${uid}-listbox` : undefined}
  aria-activedescendant={open ? activeId : undefined}
  aria-label={ariaLabel}
  disabled={disabled}
  on:click={() => (open ? close(false) : openMenu("selected"))}
  on:keydown={onTriggerKeydown}
>
  <span class="value" class:placeholder={!selected}>
    {selected?.label ?? placeholder}
  </span>
  <Icon name="chevron-down" size={14} />
</button>

{#if open}
  <div
    class="select-popup glass-popover"
    id={`${uid}-listbox`}
    role="listbox"
    aria-label={ariaLabel}
    tabindex="-1"
    use:portal
    use:popover={{ trigger: triggerEl, align, maxHeight: 300, onDismiss: () => close(false) }}
  >
    {#each options as opt, i (opt.value)}
      <button
        class="option"
        class:active={i === activeIndex}
        class:selected={opt.value === value}
        id={`${uid}-option-${i}`}
        type="button"
        role="option"
        aria-selected={opt.value === value}
        disabled={opt.disabled}
        tabindex="-1"
        on:mouseenter={() => (activeIndex = opt.disabled ? activeIndex : i)}
        on:click={() => choose(opt)}
      >
        <span class="copy">
          <span class="option-label">{opt.label}</span>
          {#if opt.hint}<span class="option-hint">{opt.hint}</span>{/if}
        </span>
        {#if opt.value === value}
          <Icon name="check" size={15} />
        {/if}
      </button>
    {/each}
  </div>
{/if}

<style>
  .select-trigger {
    display: inline-flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    width: 100%;
    height: 44px;
    min-width: 0;
    padding: 0 12px 0 14px;
    border: 1px solid var(--field-border);
    border-radius: var(--radius-control);
    background: var(--field-bg);
    color: var(--text-primary);
    font-size: var(--text-sm);
    font-weight: 500;
    text-align: left;
    outline: none;
    box-shadow: var(--field-inset);
    transition:
      background var(--duration-fast) var(--ease-out),
      border-color var(--duration-fast) var(--ease-out),
      box-shadow var(--duration-fast) var(--ease-out);
  }

  .select-trigger.sm {
    height: 36px;
    padding: 0 10px 0 12px;
    border-radius: 12px;
    font-size: var(--text-sm);
  }

  .select-trigger:hover:not(:disabled) {
    border-color: var(--control-border-hover);
    background: var(--field-bg-focus);
    box-shadow: var(--field-inset);
  }

  .select-trigger:focus-visible,
  .select-trigger[aria-expanded="true"] {
    border-color: var(--focus-ring);
    background: var(--field-bg-focus);
    box-shadow: var(--field-inset), 0 0 0 4px var(--focus-soft),
      0 0 24px -10px var(--accent-glow);
  }

  .select-trigger:disabled {
    opacity: 0.45;
  }

  .value {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .value.placeholder {
    color: var(--text-tertiary);
  }

  .select-trigger :global(.icon) {
    color: var(--text-tertiary);
    transition: transform var(--duration-base) var(--ease-spring);
  }

  .select-trigger[aria-expanded="true"] :global(.icon) {
    transform: rotate(180deg);
  }

  .select-popup {
    min-width: 190px;
    max-width: min(380px, calc(100vw - 16px));
    padding: 6px;
    border-radius: 18px;
    display: flex;
    flex-direction: column;
    gap: 1px;
    transform-origin: top left;
  }

  .option {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    width: 100%;
    min-height: 40px;
    padding: 7px 10px;
    border: 0;
    border-radius: 12px;
    background: transparent;
    color: var(--text-primary);
    text-align: left;
    transition: background var(--duration-fast) var(--ease-out);
  }

  .option:hover,
  .option.active {
    background: var(--control-sheen), var(--control-bg-hover);
    box-shadow: inset 0 1px 0 var(--control-highlight);
  }

  .option.selected {
    color: var(--accent);
    background:
      radial-gradient(130% 160% at 12% 0%, var(--accent-soft-strong), transparent 62%),
      var(--control-sheen), var(--control-bg-hover);
  }

  .option:disabled {
    opacity: 0.38;
  }

  .option :global(.icon) {
    color: var(--accent);
  }

  .copy {
    display: flex;
    flex-direction: column;
    gap: 1px;
    min-width: 0;
  }

  .option-label {
    font-size: var(--text-sm);
    font-weight: 500;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .option-hint {
    color: var(--text-tertiary);
    font-size: var(--text-xs);
    line-height: 1.3;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
</style>
