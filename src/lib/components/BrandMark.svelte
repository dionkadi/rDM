<script lang="ts">
  export let size: number = 38;
</script>

<span
  class="brand-mark"
  style="--mark-size: {size}px"
  aria-hidden="true"
>
  <svg viewBox="0 0 32 32" fill="none">
    <path
      d="M16 7.5v12.2m0 0-4.9-4.9m4.9 4.9 4.9-4.9"
      stroke="currentColor"
      stroke-width="2.7"
      stroke-linecap="round"
      stroke-linejoin="round"
    />
    <path
      d="M8 25h16"
      stroke="currentColor"
      stroke-width="2.7"
      stroke-linecap="round"
    />
  </svg>
</span>

<style>
  .brand-mark {
    display: grid;
    place-items: center;
    flex: none;
    width: var(--mark-size);
    height: var(--mark-size);
    border-radius: calc(var(--mark-size) * 0.29);
    color: #041321;
    background:
      radial-gradient(120% 120% at 18% 0%, rgba(255, 255, 255, 0.8) 0%, rgba(255, 255, 255, 0) 42%),
      linear-gradient(145deg, #a5efff 0%, #6f9bff 48%, #ad7dff 100%);
    box-shadow:
      inset 0 1px 0 rgba(255, 255, 255, 0.75),
      inset 0 -2px 4px rgba(20, 40, 110, 0.24),
      0 10px 24px -10px rgba(78, 136, 255, 0.8);
  }

  .brand-mark svg {
    width: 74%;
    height: 74%;
  }
</style>
