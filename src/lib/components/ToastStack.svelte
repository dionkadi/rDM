<script lang="ts">
  import { toasts, dismissToast } from "../stores/ui";
  import { materialize } from "../utils/transitions";
  import Icon from "./Icon.svelte";

  const ICONS: Record<string, string> = {
    success: "check-circle",
    error: "alert",
    warning: "alert",
    info: "info",
  };

  function handleAction(t: typeof $toasts[number]) {
    if (!t.action) return;
    t.action.handler();
    dismissToast(t.id);
  }
</script>

<div class="toast-stack" role="region" aria-label="Notifications" aria-live="polite">
  {#each $toasts as t (t.id)}
    <div
      class="toast glass-popover {t.kind}"
      transition:materialize={{ y: -10, duration: 260, scale: 0.98 }}
    >
      <span class="icon-wrap"><Icon name={ICONS[t.kind] ?? "info"} size={16} /></span>
      <div class="body">
        <div class="title">{t.title}</div>
        {#if t.message}<div class="message">{t.message}</div>{/if}
      </div>
      {#if t.action}
        <button class="action" type="button" on:click={() => handleAction(t)}>{t.action.label}</button>
      {/if}
      <button class="close" type="button" aria-label="Dismiss notification" on:click={() => dismissToast(t.id)}>
        <Icon name="x" size={13} stroke={2.2} />
      </button>
    </div>
  {/each}
</div>

<style>
  .toast-stack {
    position: fixed;
    top: 106px;
    right: 22px;
    z-index: var(--z-toast);
    display: flex;
    flex-direction: column;
    gap: 8px;
    width: min(360px, calc(100vw - 32px));
    pointer-events: none;
  }

  .toast {
    display: flex;
    align-items: flex-start;
    gap: 10px;
    padding: 11px 11px 11px 12px;
    border-radius: 18px;
    transform-origin: top right;
    pointer-events: auto;
  }

  .icon-wrap {
    display: grid;
    place-items: center;
    flex: none;
    width: 28px;
    height: 28px;
    border-radius: 10px;
    border: 1px solid var(--control-border);
    background: var(--info-soft);
    color: var(--info);
    box-shadow: inset 0 1px 0 rgba(255, 255, 255, 0.18);
  }

  .toast.success .icon-wrap {
    background: var(--success-soft);
    color: var(--success);
  }

  .toast.error .icon-wrap {
    background: var(--danger-soft);
    color: var(--danger);
  }

  .toast.warning .icon-wrap {
    background: var(--warning-soft);
    color: var(--warning);
  }

  .body {
    flex: 1;
    min-width: 0;
    padding-top: 1px;
  }

  .title {
    color: var(--text-primary);
    font-size: var(--text-sm);
    font-weight: 600;
    line-height: 1.3;
  }

  .message {
    margin-top: 2px;
    color: var(--text-secondary);
    font-size: var(--text-xs);
    line-height: 1.4;
    overflow-wrap: anywhere;
  }

  .action {
    flex: none;
    align-self: center;
    height: 26px;
    padding: 0 8px;
    border: 0;
    border-radius: 999px;
    background: var(--accent-soft);
    color: var(--accent);
    font-size: var(--text-xs);
    font-weight: 600;
  }

  .action:hover {
    background: var(--accent-soft-strong);
  }

  .close {
    display: grid;
    place-items: center;
    flex: none;
    width: 24px;
    height: 24px;
    padding: 0;
    border: 0;
    border-radius: 50%;
    background: transparent;
    color: var(--text-tertiary);
  }

  .close:hover {
    background: var(--control-bg);
    color: var(--text-primary);
  }

  @media (max-width: 760px) {
    .toast-stack {
      top: 84px;
      left: 12px;
      right: 12px;
      width: auto;
    }
  }
</style>
