<!-- A row of pills, one of them picked. -->
<script lang="ts" generics="T extends string">
  interface Props {
    value: T | null;
    options: readonly { value: T; label: string; disabled?: boolean; title?: string }[];
    ariaLabel: string;
    onchange: (value: T) => void;
  }
  let { value, options, ariaLabel, onchange }: Props = $props();
</script>

<div class="seg" role="radiogroup" aria-label={ariaLabel}>
  {#each options as o (o.value)}
    <button
      type="button"
      role="radio"
      aria-checked={o.value === value}
      class:on={o.value === value}
      disabled={o.disabled}
      title={o.title}
      onclick={() => o.value !== value && onchange(o.value)}>{o.label}</button
    >
  {/each}
</div>

<style>
  .seg {
    display: inline-flex;
    flex-wrap: wrap;
    width: fit-content;
    max-width: 100%;
    padding: 2px;
    border-radius: 9px;
    background: var(--surface-container-lowest);
    box-shadow: inset 0 0 0 1px var(--hair);
  }
  button {
    height: 26px;
    padding: 0 11px;
    border-radius: 7px;
    font-size: 12.5px;
    font-weight: 600;
    color: var(--outline);
    transition: background-color 0.12s, color 0.12s;
  }
  button:hover:not([disabled]):not(.on) {
    color: var(--on-surface-variant);
  }
  button.on {
    color: var(--on-surface);
    background: var(--surface-container-highest);
  }
  button[disabled] {
    opacity: 0.4;
    cursor: default;
  }
</style>
