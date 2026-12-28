<script lang="ts">
  import Icon from "./Icon.svelte";

  export let icon: string = "inbox";
  export let title: string = "";
  export let message: string = "";
  export let hints: Array<{ key: string; label: string }> = [];
  export let primaryLabel: string = "";
  export let primaryIcon: string = "plus";
  export let onPrimary: (() => void) | null = null;
  export let secondaryLabel: string = "";
  export let onSecondary: (() => void) | null = null;
</script>

<section class="empty glass-card">
  <div class="visual" aria-hidden="true">
    <span class="halo halo-one"></span>
    <span class="halo halo-two"></span>
    <span class="orb"><Icon name={icon} size={30} stroke={1.6} /></span>
  </div>
  <h2>{title}</h2>
  {#if message}<p class="message">{message}</p>{/if}
  {#if primaryLabel && onPrimary}
    <div class="buttons">
      <button class="btn btn-primary" type="button" on:click={onPrimary}>
        <Icon name={primaryIcon} size={15} stroke={2.1} />
        {primaryLabel}
      </button>
      {#if secondaryLabel && onSecondary}
        <button class="btn btn-ghost" type="button" on:click={onSecondary}>{secondaryLabel}</button>
      {/if}
    </div>
  {/if}
  {#if hints.length > 0}
    <div class="hints">
      {#each hints as hint}
        <span class="hint-item"><kbd>{hint.key}</kbd>{hint.label}</span>
      {/each}
    </div>
  {/if}
</section>

<style>
  .empty {
    display: flex;
    flex-direction: column;
    align-items: center;
    padding: 44px 24px 40px;
    border-radius: var(--radius-card);
    text-align: center;
  }

  .visual {
    position: relative;
    display: grid;
    place-items: center;
    width: 118px;
    height: 104px;
    margin-bottom: 12px;
  }

  .halo {
    position: absolute;
    border-radius: 50%;
    border: 1px solid var(--glass-border);
    background: radial-gradient(
      120% 120% at 30% 0%,
      var(--control-highlight),
      transparent 55%
    );
    box-shadow: inset 0 1px 0 var(--control-highlight);
  }

  .halo-one {
    width: 104px;
    height: 104px;
    opacity: 0.65;
  }

  .halo-two {
    width: 78px;
    height: 78px;
    opacity: 0.85;
  }

  .orb {
    position: relative;
    display: grid;
    place-items: center;
    width: 54px;
    height: 54px;
    border-radius: 18px;
    color: var(--accent);
    background:
      radial-gradient(120% 120% at 20% 0%, rgba(255, 255, 255, 0.5), transparent 45%),
      var(--glass-sheen),
      var(--accent-soft);
    border: 1px solid var(--glass-border);
    box-shadow:
      inset 0 1px 0 rgba(255, 255, 255, 0.35),
      inset 0 -1px 0 rgba(0, 0, 0, 0.16),
      0 18px 36px -22px var(--accent-glow);
  }

  h2 {
    font-size: var(--text-2xl);
  }

  .message {
    max-width: 420px;
    margin-top: 7px;
    color: var(--text-secondary);
    font-size: var(--text-sm);
    line-height: 1.55;
  }

  .buttons {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-wrap: wrap;
    justify-content: center;
    margin-top: 18px;
  }

  .hints {
    display: flex;
    align-items: center;
    gap: 16px;
    flex-wrap: wrap;
    justify-content: center;
    margin-top: 24px;
    color: var(--text-tertiary);
    font-size: var(--text-2xs);
  }

  .hint-item {
    display: inline-flex;
    align-items: center;
    gap: 6px;
  }

  kbd {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    min-width: 24px;
    height: 22px;
    padding: 0 7px;
    border: 1px solid var(--control-border);
    border-radius: 7px;
    background: var(--control-sheen), var(--control-bg);
    color: var(--text-secondary);
    font-family: var(--font-ui);
    font-size: var(--text-2xs);
    font-weight: 600;
    box-shadow: inset 0 1px 0 var(--control-highlight);
  }
</style>
